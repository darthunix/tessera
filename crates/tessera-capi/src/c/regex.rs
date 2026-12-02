//! The entry points of regular expressions, declared in
//! `include/tessera/text.h`: `regexp_replace(text, text, text)` computed
//! by the crate `pg-regex` over one word of 64 rows of a mask, each string
//! read in place as the text entry points read it ([`super::text`]), a
//! compressed or external one left to the caller.
//!
//! A pattern and its replacement are compiled once into a [`TessRegex`],
//! the one value an entry point of this library gives the caller to keep:
//! memory of Rust's allocator, which the caller owns until it hands the
//! value to [`tess_regex_free`]. A word is then computed in two calls.
//! [`tess_text_regexp_find`] puts the answer of each string into the
//! compiled value and gives the bytes of all the results, so that the
//! caller can give a buffer of that size, and [`tess_text_regexp_write`]
//! writes the results into it one after another. Neither call takes
//! memory when it succeeds: the strings of a word are gathered on the
//! stack, the answers lie in the compiled value between the two calls, and
//! the scratch area and the buffer are the caller's; a failure makes its
//! message, as every entry point does.

use std::ffi::c_char;
use std::mem::MaybeUninit;
use std::{ptr, str};

use anyhow::{Context, Result};
use pg_regex::{Captures, Regex, Replacement};
use tessera_core::{check_rows, ones};
use tessera_kernels::text::{Strings, Text};

use super::mask::Mask;
use super::source::{output, selection, slots};
use super::status::{Code, Status, guard};
use super::table::{output as place, slots as initialized};
use super::text::{self, TextArg, with_column};

/// The rows of a word of a mask, the most strings a call computes.
const WORD: usize = 64;

/// The most bytes of a pattern or a replacement that a call compiles, so
/// that compiling stays within a bound of the call: the crate refuses a
/// pattern past 1 000 characters anyway, and reads a replacement of any
/// length.
const LONGEST: usize = 4_000;

/// `TessRegex`, opaque to C: a pattern and a replacement compiled by
/// [`tess_regex_compile`], and the room of the answers of one word's
/// strings, which [`tess_text_regexp_find`] fills and
/// [`tess_text_regexp_write`] reads.
pub struct TessRegex {
    regex: Regex,
    replacement: Replacement,
    answers: [Captures; WORD],
}

impl TessRegex {
    /// `pattern` and `replacement` compiled, or `None` when either is
    /// longer than [`LONGEST`] or not UTF-8, or the crate refuses the
    /// pattern.
    fn compile(pattern: &[u8], replacement: &[u8]) -> Option<Box<TessRegex>> {
        if pattern.len().max(replacement.len()) > LONGEST {
            return None;
        }
        let pattern = str::from_utf8(pattern).ok()?;
        let replacement = str::from_utf8(replacement).ok()?;
        Some(Box::new(TessRegex {
            regex: Regex::new(pattern).ok()?,
            replacement: Replacement::new(replacement),
            answers: [Captures::default(); WORD],
        }))
    }

    /// The bytes the value holds: the crate's compiled pattern and
    /// replacement, and the value itself, its room of answers among them.
    fn memory(&self) -> usize {
        self.regex.memory_usage() + self.replacement.memory_usage() + size_of::<TessRegex>()
    }
}

/// The strings in place of the selected rows of word `word` of a column,
/// into `strings` in the order of their rows; the word's rows without
/// NULL, those of them whose string is not in place, and the count of
/// the strings gathered.
#[inline(always)]
fn gather<'a>(
    source: &'a impl Strings,
    word: usize,
    selected: u64,
    strings: &mut [&'a [u8]; WORD],
) -> (u64, u64, usize) {
    let (mut present, mut other, mut count) = (0, 0, 0);
    for bit in ones(selected) {
        match source.get(word * WORD + bit) {
            Text::Null => continue,
            Text::Bytes(string) => {
                strings[count] = string;
                count += 1;
            }
            Text::Other => other |= 1 << bit,
        }
        present |= 1 << bit;
    }
    (present, other, count)
}

/// [`tess_text_regexp_find`] over a column of either form: the masks of
/// [`gather`] and the bytes of the results.
fn find(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    scratch: &mut [u64],
) -> Result<(u64, u64, usize)> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let (strings, answers) = (&strings[..count], &mut compiled.answers[..count]);
    compiled.regex.find_batch(strings, scratch, answers)?;
    let length = compiled.replacement.length(strings, answers)?;
    Ok((present, other, length))
}

/// [`tess_text_regexp_write`] over a column of either form.
fn write(
    compiled: &TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    buffer: &mut [u8],
    ends: &mut [MaybeUninit<usize>],
) -> Result<()> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let mut written = [0; WORD];
    compiled.replacement.write(
        &strings[..count],
        &compiled.answers[..count],
        buffer,
        &mut written[..count],
    )?;
    for (bit, end) in ones(present & !other).zip(written) {
        ends[bit].write(end);
    }
    Ok(())
}

/// `tess_regex_compile`: `pattern` and `replacement`, of `pattern_len` and
/// `replacement_len` bytes, compiled into `*regex`, which the caller owns
/// until it gives it to [`tess_regex_free`], and the bytes the value holds
/// into `*memory`; a null `*regex` and a `*memory` of 0 when either is
/// longer than 4 000 bytes or is not UTF-8, or the crate refuses the
/// pattern. The only entry point that allocates, through Rust's
/// allocator, which aborts the process when memory runs out; the bound of
/// 4 000 bytes and the crate's limits bound what compiling asks.
///
/// # Safety
///
/// `pattern` and `replacement` must point to as many bytes as their
/// lengths say, or be anything for a length of 0, and `regex` and `memory`
/// to writable places; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_regex_compile(
    pattern: *const c_char,
    pattern_len: usize,
    replacement: *const c_char,
    replacement_len: usize,
    regex: *mut *mut TessRegex,
    memory: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let regex = place(regex, "compiled pattern")?;
            let memory = place(memory, "memory")?;
            let pattern = text::bytes(pattern, pattern_len)?;
            let replacement = text::bytes(replacement, replacement_len)?;
            let compiled = TessRegex::compile(pattern, replacement);
            // No step can fail past the compiling, so the value never leaks.
            memory.write(compiled.as_ref().map_or(0, |compiled| compiled.memory()));
            regex.write(compiled.map_or(ptr::null_mut(), Box::into_raw));
            Ok(())
        })
    }
}

/// `tess_regex_free`: frees a value of [`tess_regex_compile`]; null does
/// nothing.
///
/// # Safety
///
/// `regex` must be null or a value of [`tess_regex_compile`] not freed
/// yet, which nothing accesses after the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_regex_free(regex: *mut TessRegex) {
    if !regex.is_null() {
        // SAFETY: the caller's contract: a box of `tess_regex_compile`,
        // freed once. Dropping it frees memory alone, which cannot panic.
        drop(unsafe { Box::from_raw(regex) });
    }
}

/// `tess_text_regexp_find`: the answers of the strings of word `word` of
/// `rows`, its rows `64 * word` to `64 * word + 63`, put into `regex`, and
/// the bytes of all their results into `*length`. Word `word` of
/// `non_nulls` gets the selected rows without NULL, and that of `rest`
/// those of them whose string is not in place, whose answers are not
/// found; the other words of both masks are left as they were. A string
/// in place is read as the text entry points read it, and a call that
/// succeeds takes no memory.
///
/// A word past the mask, or a scratch area shorter than the crate's
/// `Regex::scratch_words` of the longest string in place, fails the call,
/// which then writes nothing.
///
/// # Safety
///
/// `regex` must be a value of [`tess_regex_compile`]; `column` a valid
/// argument of `rows`' row count, a column of either form, as the text
/// entry points take it; `rows` point to a valid mask, `non_nulls` and
/// `rest` to valid masks, `scratch` to `scratch_words` initialized words,
/// of any value, and `length` to a writable place, none of them, nor
/// `regex`, accessed by anything else for the call; `status` as for every
/// entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_find(
    regex: *mut TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    scratch: *mut u64,
    scratch_words: usize,
    length: *mut usize,
    non_nulls: *mut Mask,
    rest: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let compiled = regex.as_mut().context("a null compiled pattern")?;
            let rows = selection(rows)?;
            let word = word as usize;
            let selected = rows.get_word(word).context("a word past the row mask")?;
            let column = text::column(column, rows.nrows())?;
            let scratch = initialized(scratch, scratch_words, "scratch area")?;
            let length = place(length, "length")?;
            let (mut non_nulls, mut rest) = (output(non_nulls)?, output(rest)?);
            check_rows(
                rows.nrows(),
                &[non_nulls.as_view().nrows(), rest.as_view().nrows()],
            )?;
            let (present, other, total) = with_column!(column, |source| find(
                compiled, source, word, selected, scratch
            ))?;
            // The masks have the selection's words, and the bits are of
            // selected rows: neither word can fail.
            non_nulls.set_word(word, present)?;
            rest.set_word(word, other)?;
            length.write(total);
            Ok(())
        })
    }
}

/// `tess_text_regexp_write`: the results of the rows the last
/// [`tess_text_regexp_find`] of `regex` found, with the same `column`,
/// `rows` and `word`, written one after another into `buffer`, and the end
/// of each, in bytes from the buffer's start, into `ends[i]`, `i` the
/// row's place in the word; the slots of the other rows are left as they
/// were. A call that succeeds takes no memory.
///
/// A word past the mask, or a buffer shorter than the length the find
/// gave, fails the call, which then writes nothing.
///
/// # Safety
///
/// As for [`tess_text_regexp_find`] of `regex`, `column` and `rows`, which
/// are not changed since; `buffer` must point to `buffer_len` initialized
/// bytes, of any value, and `ends` to 64 writable slots, none of them
/// accessed by anything else for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_write(
    regex: *const TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    buffer: *mut u8,
    buffer_len: usize,
    ends: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let compiled = regex.as_ref().context("a null compiled pattern")?;
            let rows = selection(rows)?;
            let word = word as usize;
            let selected = rows.get_word(word).context("a word past the row mask")?;
            let column = text::column(column, rows.nrows())?;
            let buffer = initialized(buffer, buffer_len, "buffer")?;
            let ends = slots(ends, WORD)?;
            with_column!(column, |source| write(
                compiled, source, word, selected, buffer, ends
            ))
        })
    }
}
