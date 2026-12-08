//! The entry points of regular expressions, declared in
//! `include/tessera/text.h`: `regexp_replace(text, text, text)`, the
//! filters `~`, `!~` and `regexp_like`, and the pieces of
//! `regexp_match`, computed by the crate `pg-regex` over one word of 64
//! rows of a mask, each string read in place as the text entry points
//! read it ([`super::text`]), a compressed or external one left to the
//! caller.
//!
//! A pattern and its replacement are compiled once into a [`TessRegex`],
//! the one value an entry point of this library gives the caller to keep:
//! memory of Rust's allocator, which the caller owns until it hands the
//! value to [`tess_regex_free`]. A filter's pattern is compiled by
//! [`tess_regex_compile_filter`], its groups read as groups that do not
//! capture, and a match's by [`tess_regex_compile`]; both with an empty
//! replacement, which nothing reads. Either reads the pattern with regard
//! to case, or, with the flag [`REGEX_CASE_INSENSITIVE`], without it, by
//! the table of cases of a [`RegexCollation`], and, with the flag
//! [`REGEX_CLASSES`], by the characters of the classes its table of classes
//! gives, each read only while compiling.
//! A word of `regexp_replace` is then computed in two calls.
//! [`tess_text_regexp_find`] puts the answer of
//! each string into the compiled value and gives the bytes of all the
//! results, so that the caller can give a buffer of that size, and
//! [`tess_text_regexp_write`] writes the results into it one after
//! another; with a start and the number of a match, or every match,
//! [`tess_text_regexp_find_from`] and [`tess_text_regexp_write_from`] do
//! the same, the second given the first's arguments, as the compiled
//! value keeps nothing of them. A word of a filter is one call,
//! [`tess_text_regexp_filter`], which narrows the word of the mask, and a
//! word of a match one, [`tess_text_regexp_match`], which gives the
//! bounds of the pieces. Each call works within a budget of the crate's
//! steps that the caller gives, and sets in a mask the rows it did not
//! finish within it, which the caller computes in a new call, a find and
//! its write a pair over the rows of one call. No call over a word takes
//! memory when it succeeds: the strings of a word are gathered on the
//! stack, the answers lie in the compiled value, and the scratch area, the
//! buffer and the bounds are the caller's; a failure makes its message, as
//! every entry point does.

use std::ffi::c_char;
use std::mem::{MaybeUninit, offset_of};
use std::{ptr, slice, str};

use anyhow::{Context, Result, bail, ensure};
use pg_regex::{CallError, Captures, Cases, Class, Classes, Options, Regex, Replacement};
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

/// The bit of the flags of [`tess_regex_compile`] and
/// [`tess_regex_compile_filter`] that compiles a pattern without regard
/// to case (`TESS_REGEX_CASE_INSENSITIVE`).
pub const REGEX_CASE_INSENSITIVE: u32 = 0x1;

/// The bit of the flags of [`tess_regex_compile`] and
/// [`tess_regex_compile_filter`] that compiles a pattern by the classes of
/// the table of classes (`TESS_REGEX_CLASSES`). With
/// [`REGEX_CASE_INSENSITIVE`], the two bits a call takes; every other bit
/// is refused.
pub const REGEX_CLASSES: u32 = 0x2;

/// The most rows of a table of cases (`TESS_REGEX_CASES_MAX`): the
/// characters of a pattern of [`LONGEST`] bytes and the 128 of ASCII.
pub const REGEX_CASES_MAX: usize = LONGEST + 128;

/// The most rows of a table of classes (`TESS_REGEX_CLASS_ROWS_MAX`), of
/// all its classes together: nine times 4 096, the most ranges of a class
/// that Tessera gives the crate.
pub const REGEX_CLASS_ROWS_MAX: usize = 9 * 4_096;

/// The crate's class of each code of a row of classes, by its place: 0,
/// `TESS_REGEX_CLASS_ALNUM`, to 8, `TESS_REGEX_CLASS_UPPER`.
const CLASSES: [Class; 9] = [
    Class::Alnum,
    Class::Alpha,
    Class::Digit,
    Class::Graph,
    Class::Lower,
    Class::Print,
    Class::Punct,
    Class::Space,
    Class::Upper,
];

/// `TessRegexCollation`: the facts of a collation a pattern is compiled
/// by, borrowed for the call. `cases` points to `ncases` rows of a
/// character, its lower case and its upper case, each a Unicode scalar
/// value, the rows ascending strictly by the character; null only for no
/// rows. `classes` points to `nclasses` rows of a class, by its place in
/// the codes, and the first and the last character of a range of it,
/// ascending by the class and then by the first character, the ranges of
/// a class apart; null only for no rows. `given` holds the bit `1 << c` of
/// each class `c` the rows give. Fields after these may come;
/// `struct_size` says which the caller fills.
#[repr(C)]
#[derive(Debug)]
pub struct RegexCollation {
    /// The size the caller allocated, at least [`RegexCollation::MIN_SIZE`],
    /// and with [`REGEX_CLASSES`] [`RegexCollation::CLASSES_SIZE`].
    pub struct_size: usize,
    /// The table of cases.
    pub cases: *const [u32; 3],
    /// Its rows, at most [`REGEX_CASES_MAX`].
    pub ncases: usize,
    /// The table of classes.
    pub classes: *const [u32; 3],
    /// Its rows, at most [`REGEX_CLASS_ROWS_MAX`].
    pub nclasses: usize,
    /// The classes the table gives.
    pub given: u32,
}

impl RegexCollation {
    /// The size through `ncases` (`TESS_REGEX_COLLATION_MIN_SIZE`).
    pub const MIN_SIZE: usize = offset_of!(RegexCollation, ncases) + size_of::<usize>();

    /// The size through `given` (`TESS_REGEX_COLLATION_CLASSES_SIZE`),
    /// short of the padding after it.
    pub const CLASSES_SIZE: usize = offset_of!(RegexCollation, given) + size_of::<u32>();
}

/// The rows of a description's tables that the flags of a call ask for.
#[derive(Default)]
struct Facts {
    /// The rows of cases, with [`REGEX_CASE_INSENSITIVE`].
    cases: Option<Vec<(char, char, char)>>,
    /// The rows of classes, with [`REGEX_CLASSES`].
    classes: Option<ClassRows>,
}

/// The rows of a table of classes, each a class given and a range of
/// characters, not yet checked for their order.
struct ClassRows {
    /// The classes given, a bit a code.
    given: u32,
    /// The code of each row, below 9.
    codes: Vec<usize>,
    /// The range of each row, its first character not after its last.
    ranges: Vec<(char, char)>,
}

/// The rows of the tables that `flags` ask `collation` for: none for no
/// bit, and no description read then, and no field after `ncases` read
/// without [`REGEX_CLASSES`]. Fails, in this order, on another bit, and
/// with a bit on a description that is missing, not aligned or smaller
/// than the fields the bits read; then on the cases, as [`case_rows`]
/// reads them, and on the classes, as [`class_rows`] reads them. The
/// order of the rows of either is left to [`options`], after.
///
/// # Safety
///
/// With a bit, `collation` must be null or point to a description of at
/// least the `struct_size` it holds, whose tables, for counts within their
/// most, point to that many rows.
unsafe fn facts(flags: u32, collation: *const RegexCollation) -> Result<Facts> {
    ensure!(
        flags & !(REGEX_CASE_INSENSITIVE | REGEX_CLASSES) == 0,
        "an unknown flag of a pattern: {flags:#x}"
    );
    if flags == 0 {
        return Ok(Facts::default());
    }
    ensure!(!collation.is_null(), "a null description of a collation");
    ensure!(
        collation.is_aligned(),
        "a description of a collation not aligned"
    );
    let size = if flags & REGEX_CLASSES == 0 {
        RegexCollation::MIN_SIZE
    } else {
        RegexCollation::CLASSES_SIZE
    };
    // Each field read through its own pointer, the size first, as a
    // caller built against older headers fills only what it knows.
    // SAFETY: the caller's contract; the size is the first field.
    let struct_size = unsafe { (&raw const (*collation).struct_size).read() };
    ensure!(
        struct_size >= size,
        "a description of a collation is smaller than its required fields"
    );
    // SAFETY: the caller's contract; `size` covers the fields each reads.
    unsafe {
        Ok(Facts {
            cases: (flags & REGEX_CASE_INSENSITIVE != 0)
                .then(|| case_rows(collation))
                .transpose()?,
            classes: (flags & REGEX_CLASSES != 0)
                .then(|| class_rows(collation))
                .transpose()?,
        })
    }
}

/// The rows of the table of cases of `collation`, as the crate's [`Cases`]
/// take them. Fails, in this order, on a count past [`REGEX_CASES_MAX`],
/// or a table missing or not aligned for a count above 0, all before any
/// row is read, and then on a value of a row that is not a Unicode scalar
/// value. The order of the rows is left to [`Cases::new`], after.
///
/// # Safety
///
/// `collation` must point to a description of at least
/// [`RegexCollation::MIN_SIZE`] bytes, whose `cases`, for an `ncases`
/// within the most, point to that many rows.
unsafe fn case_rows(collation: *const RegexCollation) -> Result<Vec<(char, char, char)>> {
    // SAFETY: the caller's contract.
    let (cases, ncases) = unsafe {
        (
            (&raw const (*collation).cases).read(),
            (&raw const (*collation).ncases).read(),
        )
    };
    ensure!(
        ncases <= REGEX_CASES_MAX,
        "a table of {ncases} cases, past {REGEX_CASES_MAX}"
    );
    if ncases == 0 {
        return Ok(Vec::new());
    }
    ensure!(!cases.is_null(), "a null table of cases");
    ensure!(cases.is_aligned(), "a table of cases not aligned");
    // SAFETY: the caller's contract, the count within the most.
    let rows = unsafe { slice::from_raw_parts(cases, ncases) };
    rows.iter()
        .map(|row| match row.map(char::from_u32) {
            [Some(c), Some(lower), Some(upper)] => Some((c, lower, upper)),
            _ => None,
        })
        .collect::<Option<_>>()
        .context("a case that is not a character of Unicode")
}

/// The rows of the table of classes of `collation`. Fails, in this order,
/// on a bit of `given` past the nine classes, a count past
/// [`REGEX_CLASS_ROWS_MAX`], or a table missing or not aligned for a count
/// above 0, all before any row is read; then on a row of a class `given`
/// does not hold, its class checked against the nine before it is a shift
/// or an index, and on a row that is not a range of Unicode scalar values,
/// a row at a time. The order of the rows is left to [`classes`], after.
///
/// # Safety
///
/// `collation` must point to a description of at least
/// [`RegexCollation::CLASSES_SIZE`] bytes, whose `classes`, for an
/// `nclasses` within the most, point to that many rows.
unsafe fn class_rows(collation: *const RegexCollation) -> Result<ClassRows> {
    // SAFETY: the caller's contract.
    let (table, count, given) = unsafe {
        (
            (&raw const (*collation).classes).read(),
            (&raw const (*collation).nclasses).read(),
            (&raw const (*collation).given).read(),
        )
    };
    ensure!(
        given >> CLASSES.len() == 0,
        "a class given past the nine: {given:#x}"
    );
    ensure!(
        count <= REGEX_CLASS_ROWS_MAX,
        "a table of {count} rows of classes, past {REGEX_CLASS_ROWS_MAX}"
    );
    let rows: &[[u32; 3]] = if count == 0 {
        &[]
    } else {
        ensure!(!table.is_null(), "a null table of classes");
        ensure!(table.is_aligned(), "a table of classes not aligned");
        // SAFETY: the caller's contract, the count within the most.
        unsafe { slice::from_raw_parts(table, count) }
    };
    let mut read = ClassRows {
        given,
        codes: Vec::with_capacity(count),
        ranges: Vec::with_capacity(count),
    };
    for &[class, first, last] in rows {
        let code = usize::try_from(class).unwrap_or(usize::MAX);
        // The class within the nine before it is a shift.
        let held = CLASSES.get(code).is_some_and(|_| given >> code & 1 == 1);
        ensure!(
            held,
            "a row of the class {class}, which given does not hold"
        );
        let range = match (char::from_u32(first), char::from_u32(last)) {
            (Some(first), Some(last)) if first <= last => (first, last),
            _ => bail!("a row of classes that is not a range of characters of Unicode"),
        };
        read.codes.push(code);
        read.ranges.push(range);
    }
    Ok(read)
}

/// The crate's [`Classes`] of `rows`: each class given with its rows'
/// ranges. Fails on rows that do not ascend by their class, or whose
/// ranges of a class do not ascend apart.
fn classes(rows: &ClassRows) -> Result<Classes<'_>> {
    ensure!(rows.codes.is_sorted(), "rows of classes out of order");
    CLASSES
        .iter()
        .enumerate()
        .filter(|&(code, _)| rows.given >> code & 1 == 1)
        .try_fold(Classes::new(), |classes, (code, &class)| {
            let first = rows.codes.partition_point(|&row| row < code);
            let end = rows.codes.partition_point(|&row| row <= code);
            classes.with(class, &rows.ranges[first..end])
        })
        .context("ranges of a class out of order")
}

/// The crate's reading of a pattern: `without_groups` or with its groups,
/// without regard to case by the rows of cases where they are given, and
/// by the classes where they are given. Fails on rows of cases that do not
/// ascend strictly by the character, and as [`classes`] fails.
fn options(without_groups: bool, facts: &Facts) -> Result<Options<'_>> {
    let mut options = Options::new().without_groups(without_groups);
    if let Some(rows) = &facts.cases {
        let cases = Cases::new(rows).context("a table of cases out of order")?;
        options = options.case_insensitive(cases);
    }
    if let Some(rows) = &facts.classes {
        options = options.classes(classes(rows)?);
    }
    Ok(options)
}

/// `TessRegex`, opaque to C: a pattern and a replacement compiled by
/// [`tess_regex_compile`], or a pattern compiled for a filter by
/// [`tess_regex_compile_filter`], and the room of the answers of one word's
/// strings, which [`tess_text_regexp_find`], [`tess_text_regexp_find_from`],
/// [`tess_text_regexp_filter`] and [`tess_text_regexp_match`] fill and
/// [`tess_text_regexp_write`] and [`tess_text_regexp_write_from`] read. A
/// filter and a match compile an empty replacement, which nothing reads.
pub struct TessRegex {
    regex: Regex,
    replacement: Replacement,
    /// The answers of a word's rows, on the heap: some 34 KB, which the
    /// building of the value would otherwise hold in its stack frame.
    answers: Box<[Captures]>,
}

impl TessRegex {
    /// `pattern`, compiled as `options` read it, and `replacement`, or
    /// `None` when either is longer than [`LONGEST`] or not UTF-8, or the
    /// crate refuses the pattern.
    fn compile(pattern: &[u8], replacement: &[u8], options: Options<'_>) -> Option<Box<TessRegex>> {
        if pattern.len().max(replacement.len()) > LONGEST {
            return None;
        }
        let pattern = str::from_utf8(pattern).ok()?;
        let replacement = str::from_utf8(replacement).ok()?;
        Some(Box::new(TessRegex {
            regex: Regex::with_options(pattern, options).ok()?,
            replacement: Replacement::new(replacement),
            answers: vec![Captures::default(); WORD].into_boxed_slice(),
        }))
    }

    /// The bytes the value holds: the crate's compiled pattern and
    /// replacement, and the value itself, its room of answers among them.
    fn memory(&self) -> usize {
        self.regex.memory_usage()
            + self.replacement.memory_usage()
            + size_of::<TessRegex>()
            + size_of_val(&*self.answers)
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

/// The rows of the strings of a word from its `answered`th on, the
/// strings gathered in the order of their rows, `rows`: those a call
/// that answered the first `answered` of them did not finish, none at
/// once where it answered them all.
fn not_finished(rows: u64, answered: usize) -> u64 {
    if answered >= rows.count_ones() as usize {
        return 0;
    }
    ones(rows)
        .nth(answered)
        .map_or(0, |bit| rows & (u64::MAX << bit))
}

/// [`tess_text_regexp_find`] over a column of either form within `budget`
/// steps of the crate: the masks of [`gather`], the rows not finished,
/// and the bytes of the results of the others. The sizing goes on with
/// what the search left of the budget, over the strings it answered.
fn find(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    scratch: &mut [u64],
    mut budget: u64,
) -> Result<(u64, u64, u64, usize)> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let (strings, answers) = (&strings[..count], &mut compiled.answers[..count]);
    let answered = compiled
        .regex
        .find_batch(strings, scratch, answers, &mut budget)?;
    let (length, measured) =
        compiled
            .replacement
            .length(&strings[..answered], &answers[..answered], &mut budget)?;
    Ok((
        present,
        other,
        not_finished(present & !other, measured),
        length,
    ))
}

/// [`tess_text_regexp_write`] over a column of either form: the strings
/// of `selected`, the rows the last find answered, written within
/// `budget` steps from their answers, given the `length` that find found.
#[allow(clippy::too_many_arguments, reason = "the scalars of a C entry point")]
fn write(
    compiled: &TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    mut budget: u64,
    length: usize,
    buffer: &mut [u8],
    ends: &mut [MaybeUninit<usize>],
) -> Result<()> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let (strings, answers) = (&strings[..count], &compiled.answers[..count]);
    let mut written = [0; WORD];
    compiled.replacement.write(
        strings,
        answers,
        length,
        buffer,
        &mut written[..count],
        &mut budget,
    )?;
    for (bit, end) in ones(present & !other).zip(written) {
        ends[bit].write(end);
    }
    Ok(())
}

/// Fails the call where `scratch` is shorter than the crate's
/// `Regex::scratch_words` of the longest of `strings`, before any work.
fn scratch_fits(strings: &[&[u8]], scratch: &[u64]) -> Result<()> {
    let longest = strings.iter().map(|string| string.len()).max();
    ensure!(
        scratch.len() >= Regex::scratch_words(longest.unwrap_or(0)),
        CallError::ScratchTooSmall
    );
    Ok(())
}

/// Match `n` of `haystack`, 1 for the first, searched from its character
/// `start` within `budget`, or no match where the string has fewer; and
/// the bytes of its result, sized within the same budget.
fn nth(
    compiled: &TessRegex,
    haystack: &[u8],
    start: usize,
    n: usize,
    scratch: &mut [u64],
    budget: &mut u64,
) -> Result<(Captures, usize), CallError> {
    let mut matches = compiled.regex.matches(haystack, start, scratch, budget);
    let mut answer = None;
    for _ in 0..n {
        answer = matches.next_match()?;
        if answer.is_none() {
            break;
        }
    }
    let answer = answer.unwrap_or_default();
    match compiled
        .replacement
        .length(&[haystack], &[answer], budget)?
    {
        (bytes, 1) => Ok((answer, bytes)),
        _ => Err(CallError::BudgetSpent),
    }
}

/// The bytes of `haystack` with every match from its character `start` on
/// replaced, counted within `budget`.
fn every(
    compiled: &TessRegex,
    haystack: &[u8],
    start: usize,
    scratch: &mut [u64],
    budget: &mut u64,
) -> Result<usize, CallError> {
    let mut bytes: usize = 0;
    compiled.replacement.replace_every(
        &compiled.regex,
        haystack,
        start,
        scratch,
        budget,
        |piece| bytes = bytes.saturating_add(piece.len()),
    )?;
    Ok(bytes)
}

/// The first match of each of `strings` from its character `start`, by
/// the crate's search of a batch, into the room of `compiled` in their
/// order, and the bytes of their results, sized as [`find`] sizes them,
/// within `budget`: the bytes, and the count of the strings sized, from
/// the first. The strings go in parts of 1, 1, 2, 4 and on, each part as
/// many strings as those before it, each searched and then sized. The
/// first string goes alone: where the budget does not finish it, the
/// call spent the whole budget on that string alone, as where each string
/// is searched and sized in turn. A part the budget does not finish is
/// the last, and its searches, the only work thrown away, are at most as
/// many as the strings finished before it. A first match never passes
/// the string's own budget of work, which holds every walk to an end, so
/// no string is given up.
fn first_from(
    compiled: &mut TessRegex,
    strings: &[&[u8]],
    start: usize,
    scratch: &mut [u64],
    budget: &mut u64,
) -> Result<(usize, usize), CallError> {
    let (regex, replacement) = (&compiled.regex, &compiled.replacement);
    let (mut length, mut sized) = (0_usize, 0);
    // At most 64 strings: parts ending at 1, 2, 4 and on to 64.
    for shift in 0..=WORD.trailing_zeros() {
        let end = strings.len().min(1 << shift);
        if sized == end {
            break;
        }
        // A part not finished leaves nothing of the budget.
        if *budget == 0 {
            break;
        }
        let (part, answers) = (&strings[sized..end], &mut compiled.answers[sized..end]);
        let answered = regex.find_batch_from(part, start, scratch, answers, budget)?;
        let (bytes, done) = replacement.length(&part[..answered], &answers[..answered], budget)?;
        length = length.saturating_add(bytes);
        sized += done;
    }
    Ok((length, sized))
}

/// [`tess_text_regexp_find_from`] over a column of either form within
/// `budget` steps of the crate: the masks of [`gather`], the rows not
/// finished, the rows given up, and the bytes of the results of the
/// others, whose answers go to the compiled value's room in the order of
/// their rows, no match for `n` of 0, which the write searches again. For
/// `n` of 1 the strings are found by [`first_from`]; for any other `n`
/// each string is searched and sized in turn.
#[allow(clippy::too_many_arguments, reason = "the scalars of a C entry point")]
fn find_from(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    start: usize,
    n: usize,
    scratch: &mut [u64],
    mut budget: u64,
) -> Result<(u64, u64, u64, u64, usize)> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let strings = &strings[..count];
    scratch_fits(strings, scratch)?;
    let in_place = present & !other;
    if n == 1 {
        let (length, sized) = first_from(compiled, strings, start, scratch, &mut budget)?;
        return Ok((present, other, not_finished(in_place, sized), 0, length));
    }
    let (mut given_up, mut answered, mut length) = (0, 0, 0_usize);
    for (index, (bit, &haystack)) in ones(in_place).zip(strings).enumerate() {
        let found = if n == 0 {
            every(compiled, haystack, start, scratch, &mut budget)
                .map(|bytes| (Captures::default(), bytes))
        } else {
            nth(compiled, haystack, start, n, scratch, &mut budget)
        };
        match found {
            Ok((answer, bytes)) => {
                compiled.answers[answered] = answer;
                answered += 1;
                length = length.saturating_add(bytes);
            }
            Err(CallError::GaveUp) => given_up |= 1 << bit,
            Err(CallError::BudgetSpent) => {
                let left = not_finished(in_place, index);
                return Ok((present, other, left, given_up, length));
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok((present, other, 0, given_up, length))
}

/// [`tess_text_regexp_write_from`] over a column of either form: the
/// strings of `selected`, the rows the last find from a start answered,
/// written within `budget` steps given the `length` that find found, from
/// their answers for `n` of 1 or more, else by replacing every match
/// again, each piece checked against the buffer as it is copied.
#[allow(clippy::too_many_arguments, reason = "the scalars of a C entry point")]
fn write_from(
    compiled: &TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    start: usize,
    n: usize,
    scratch: &mut [u64],
    mut budget: u64,
    length: usize,
    buffer: &mut [u8],
    ends: &mut [MaybeUninit<usize>],
) -> Result<()> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let strings = &strings[..count];
    scratch_fits(strings, scratch)?;
    let mut written = [0; WORD];
    if n == 0 {
        ensure!(buffer.len() >= length, CallError::BufferTooSmall);
        let mut at = 0;
        for (&haystack, end) in strings.iter().zip(&mut written) {
            let mut fits = true;
            let copy = |piece: &[u8]| match buffer.get_mut(at..at + piece.len()) {
                Some(place) => {
                    place.copy_from_slice(piece);
                    at += piece.len();
                }
                None => fits = false,
            };
            let replacement = &compiled.replacement;
            replacement.replace_every(
                &compiled.regex,
                haystack,
                start,
                scratch,
                &mut budget,
                copy,
            )?;
            ensure!(fits, CallError::BufferTooSmall);
            *end = at;
        }
    } else {
        compiled.replacement.write(
            strings,
            &compiled.answers[..count],
            length,
            buffer,
            &mut written[..count],
            &mut budget,
        )?;
    }
    for (bit, end) in ones(present & !other).zip(written) {
        ends[bit].write(end);
    }
    Ok(())
}

/// The answers of the strings in place of the selected rows of word
/// `word`, found within `budget` steps into the compiled value's room in
/// the order of their rows: the rows of the strings answered, the rows
/// whose string is not in place, and the rows not finished.
fn search(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    scratch: &mut [u64],
    mut budget: u64,
) -> Result<(u64, u64, u64)> {
    let mut strings: [&[u8]; WORD] = [&[]; WORD];
    let (present, other, count) = gather(source, word, selected, &mut strings);
    let answered = compiled.regex.find_batch(
        &strings[..count],
        scratch,
        &mut compiled.answers[..count],
        &mut budget,
    )?;
    let unfinished = not_finished(present & !other, answered);
    Ok((present & !other & !unfinished, other, unfinished))
}

/// [`tess_text_regexp_filter`] over a column of either form: the rows the
/// word keeps, those whose string is not in place, and those not
/// finished within `budget`.
fn filter(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    negate: bool,
    scratch: &mut [u64],
    budget: u64,
) -> Result<(u64, u64, u64)> {
    let (found, other, unfinished) = search(compiled, source, word, selected, scratch, budget)?;
    let mut matched = 0;
    for (bit, answer) in ones(found).zip(&compiled.answers) {
        if answer.matched() {
            matched |= 1 << bit;
        }
    }
    Ok((
        if negate { found & !matched } else { matched },
        other,
        unfinished,
    ))
}

/// [`tess_text_regexp_match`] over a column of either form: the pieces of
/// the pattern, the rows that match, whose bounds go to `bounds`, the rows
/// whose string is not in place, and those not finished within `budget`.
/// Fewer than `128 * pieces` slots of bounds fail the call before it
/// writes any.
fn matches(
    compiled: &mut TessRegex,
    source: &impl Strings,
    word: usize,
    selected: u64,
    scratch: &mut [u64],
    budget: u64,
    bounds: &mut [MaybeUninit<usize>],
) -> Result<(usize, u64, u64, u64)> {
    let groups = compiled.regex.groups();
    let count = groups.max(1);
    ensure!(
        bounds.len() >= 2 * WORD * count,
        "an array of bounds shorter than 128 slots a piece"
    );
    let (found, other, unfinished) = search(compiled, source, word, selected, scratch, budget)?;
    let mut matched = 0;
    for (bit, answer) in ones(found).zip(&compiled.answers) {
        if answer.matched() {
            write_bounds(answer, groups, count, bit, bounds);
            matched |= 1 << bit;
        }
    }
    Ok((count, matched, other, unfinished))
}

/// The bounds of the `pieces` pieces of a match at row `place` of a word,
/// at the slots the spec of `tess_text_regexp_match` draws: piece `k` is
/// the match for a pattern without groups, else group `k + 1`, and a piece
/// without bounds, a group that takes no part, gets `usize::MAX` twice.
fn write_bounds(
    answer: &Captures,
    groups: usize,
    pieces: usize,
    place: usize,
    bounds: &mut [MaybeUninit<usize>],
) {
    for piece in 0..pieces {
        let (start, end) = answer
            .get(piece + usize::from(groups > 0))
            .map_or((usize::MAX, usize::MAX), |range| (range.start, range.end));
        let slot = 2 * (pieces * place + piece);
        bounds[slot].write(start);
        bounds[slot + 1].write(end);
    }
}

/// The body of the entry points that compile: the value `compile` gives
/// into `*regex`, and the bytes it holds into `*memory`, a null value and
/// 0 for a pattern refused.
///
/// # Safety
///
/// `regex` and `memory` must point to writable places, or be null.
unsafe fn give(
    regex: *mut *mut TessRegex,
    memory: *mut usize,
    compile: impl FnOnce() -> Result<Option<Box<TessRegex>>>,
) -> Result<()> {
    let regex = place(regex, "compiled pattern")?;
    let memory = place(memory, "memory")?;
    let compiled = compile()?;
    // No step can fail past the compiling, so the value never leaks.
    // SAFETY: the caller's contract; both places checked above.
    unsafe {
        memory.write(compiled.as_ref().map_or(0, |compiled| compiled.memory()));
        regex.write(compiled.map_or(ptr::null_mut(), Box::into_raw));
    }
    Ok(())
}

/// `tess_regex_compile`: `pattern` and `replacement`, of `pattern_len` and
/// `replacement_len` bytes, compiled into `*regex`, which the caller owns
/// until it gives it to [`tess_regex_free`], and the bytes the value holds
/// into `*memory`; a null `*regex` and a `*memory` of 0 when either is
/// longer than 4 000 bytes or is not UTF-8, or the crate refuses the
/// pattern. With the bit [`REGEX_CASE_INSENSITIVE`] of `flags`, the
/// pattern is read without regard to case by the table of cases of
/// `collation`, and refused where it needs a character the table lacks;
/// with the bit [`REGEX_CLASSES`], by the characters of the classes its
/// table of classes gives, and refused where it names a class `given`
/// lacks; each read only while compiling. Without [`REGEX_CLASSES`] no
/// field after `ncases` is read, and a pattern that names a class whose
/// characters depend on the collation is refused; with no bit,
/// `collation` is not read. The only entry point that allocates, through
/// Rust's allocator, which aborts the process when memory runs out; the
/// bound of 4 000 bytes, those of [`REGEX_CASES_MAX`] and
/// [`REGEX_CLASS_ROWS_MAX`] rows and the crate's limits bound what
/// compiling asks.
///
/// Another bit of `flags`; with a bit a description that is null, not
/// aligned or smaller than [`RegexCollation::MIN_SIZE`], or with
/// [`REGEX_CLASSES`] than [`RegexCollation::CLASSES_SIZE`]; with
/// [`REGEX_CASE_INSENSITIVE`] a count past [`REGEX_CASES_MAX`], a table
/// null or not aligned for a count above 0 or a value that is not a
/// Unicode scalar value; with [`REGEX_CLASSES`] a bit of `given` past the
/// nine classes, a count past [`REGEX_CLASS_ROWS_MAX`], a table null or
/// not aligned for a count above 0, a row of a class `given` does not hold
/// or a row that is not a range of Unicode scalar values; and rows of
/// cases that do not ascend strictly by the character, and rows of
/// classes that do not ascend by the class and then apart within it, fail
/// the call, in this order, which then writes nothing and keeps nothing;
/// no row is read past a count that fails, and a row's class is checked
/// against the nine before it is a shift or an index.
///
/// # Safety
///
/// `pattern` and `replacement` must point to as many bytes as their
/// lengths say, or be anything for a length of 0, and `regex` and `memory`
/// to writable places; with a bit, `collation` must be null or point to a
/// description of at least the `struct_size` it holds, whose `cases`, for
/// an `ncases` of at most [`REGEX_CASES_MAX`], and with [`REGEX_CLASSES`]
/// whose `classes`, for an `nclasses` of at most [`REGEX_CLASS_ROWS_MAX`],
/// point to that many rows when aligned; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_regex_compile(
    pattern: *const c_char,
    pattern_len: usize,
    replacement: *const c_char,
    replacement_len: usize,
    flags: u32,
    collation: *const RegexCollation,
    regex: *mut *mut TessRegex,
    memory: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            give(regex, memory, || {
                let pattern = text::bytes(pattern, pattern_len)?;
                let replacement = text::bytes(replacement, replacement_len)?;
                let facts = facts(flags, collation)?;
                let options = options(false, &facts)?;
                Ok(TessRegex::compile(pattern, replacement, options))
            })
        })
    }
}

/// `tess_regex_compile_filter`: `pattern`, of `pattern_len` bytes,
/// compiled for a filter, its groups read as groups that do not capture
/// (`Options::without_groups`), with an empty replacement, into `*regex`,
/// as [`tess_regex_compile`] compiles a pattern: a value the caller owns
/// until it gives it to [`tess_regex_free`], the bytes it holds in
/// `*memory`, and a null `*regex` and a `*memory` of 0 when the pattern is
/// longer than 4 000 bytes or is not UTF-8, or the crate refuses it. It
/// reads `flags` and `collation`, fails, and allocates as
/// [`tess_regex_compile`] does.
///
/// # Safety
///
/// `pattern` must point to `pattern_len` bytes, or be anything for a
/// length of 0, and `regex` and `memory` to writable places; `collation`
/// as for [`tess_regex_compile`]; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_regex_compile_filter(
    pattern: *const c_char,
    pattern_len: usize,
    flags: u32,
    collation: *const RegexCollation,
    regex: *mut *mut TessRegex,
    memory: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            give(regex, memory, || {
                let pattern = text::bytes(pattern, pattern_len)?;
                let facts = facts(flags, collation)?;
                let options = options(true, &facts)?;
                Ok(TessRegex::compile(pattern, b"", options))
            })
        })
    }
}

/// `tess_regex_free`: frees a value of [`tess_regex_compile`] or of
/// [`tess_regex_compile_filter`]; null does nothing.
///
/// # Safety
///
/// `regex` must be null or a value of [`tess_regex_compile`] or of
/// [`tess_regex_compile_filter`] not freed yet, which nothing accesses
/// after the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_regex_free(regex: *mut TessRegex) {
    if !regex.is_null() {
        // SAFETY: the caller's contract: a box of `tess_regex_compile` or
        // of `tess_regex_compile_filter`, freed once. Dropping it frees
        // memory alone, which cannot panic.
        drop(unsafe { Box::from_raw(regex) });
    }
}

/// `tess_text_regexp_find`: the answers of the strings of word `word` of
/// `rows`, its rows `64 * word` to `64 * word + 63`, put into `regex`
/// within `budget` steps of the crate, and the bytes of their results into
/// `*length`, measured within the same budget. Word `word` of `non_nulls`
/// gets the selected rows without NULL, that of `rest` those of them whose
/// string is not in place, whose answers are not found, and that of
/// `unfinished` the rows whose strings the budget did not let the call
/// answer and measure, the strings from the first such on, whose results
/// are not counted; the other words of the three masks are left as they
/// were. The rows the call answered, the selected rows in `non_nulls` but
/// in neither `rest` nor `unfinished`, are those whose results
/// [`tess_text_regexp_write`] then writes. The call does at most `budget`
/// steps and one unit of the crate's work (see "The budget of a call" at
/// `Regex::find_batch`). A string in place is read as the text entry
/// points read it, and a call that succeeds takes no memory.
///
/// A word past the mask, or a scratch area shorter than the crate's
/// `Regex::scratch_words` of the longest string in place, fails the call,
/// which then writes nothing.
///
/// # Safety
///
/// `regex` must be a value of [`tess_regex_compile`]; `column` a valid
/// argument of `rows`' row count, a column of either form, as the text
/// entry points take it; `rows` point to a valid mask, `non_nulls`,
/// `rest` and `unfinished` to valid masks, `scratch` to `scratch_words`
/// initialized words, of any value, and `length` to a writable place, none
/// of them, nor `regex`, accessed by anything else for the call; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_find(
    regex: *mut TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    scratch: *mut u64,
    scratch_words: usize,
    budget: usize,
    length: *mut usize,
    non_nulls: *mut Mask,
    rest: *mut Mask,
    unfinished: *mut Mask,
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
            let mut unfinished = output(unfinished)?;
            check_rows(
                rows.nrows(),
                &[
                    non_nulls.as_view().nrows(),
                    rest.as_view().nrows(),
                    unfinished.as_view().nrows(),
                ],
            )?;
            let (present, other, left, total) = with_column!(column, |source| find(
                compiled,
                source,
                word,
                selected,
                scratch,
                budget as u64
            ))?;
            // The masks have the selection's words, and the bits are of
            // selected rows: no word can fail.
            non_nulls.set_word(word, present)?;
            rest.set_word(word, other)?;
            unfinished.set_word(word, left)?;
            length.write(total);
            Ok(())
        })
    }
}

/// `tess_text_regexp_write`: the results of `rows`, the rows the last
/// [`tess_text_regexp_find`] of `regex` answered with the same `column`
/// and `word`, written one after another into `buffer` within `budget`
/// steps of the crate, and the end of each, in bytes from the buffer's
/// start, into `ends[i]`, `i` the row's place in the word; the slots of
/// the other rows are left as they were. `length` is the length that find
/// gave, which the buffer must hold: the call checks it before it writes
/// a byte, and each piece against the buffer as it copies it. Given the
/// find's rows, length and budget, the write takes the steps the find's
/// sizing took, and so writes every row. A call that succeeds takes no
/// memory.
///
/// A word past the mask, or a buffer shorter than `length`, fails the
/// call, which then writes nothing. Given other rows, another length or a
/// smaller budget, the call may fail after it has written a part of the
/// results, the buffer then undefined, but never writes past the buffer.
///
/// # Safety
///
/// As for [`tess_text_regexp_find`] of `regex` and `column`, which are not
/// changed since; `rows` must point to a valid mask, `buffer` to
/// `buffer_len` initialized bytes, of any value, and `ends` to 64 writable
/// slots, none of them accessed by anything else for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_write(
    regex: *const TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    budget: usize,
    length: usize,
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
                compiled,
                source,
                word,
                selected,
                budget as u64,
                length,
                buffer,
                ends
            ))
        })
    }
}

/// `tess_text_regexp_find_from`: as [`tess_text_regexp_find`], for the
/// matches of each string searched from its character `start`, a count of
/// the characters before its first search, and of them for match `n`, 1
/// for the first, or for every match for `n` of 0, within `budget` steps
/// of the crate. Of `regexp_replace`, `start` is the function's start less
/// one and `n` its count: every value of either is valid here, so the
/// caller rejects a start below 1 and a negative count before the call,
/// as the core does. The first string is searched and sized before any
/// other, so a call whose lowest row in `unfinished` is the first string
/// it searched has spent its whole budget on that string; a row given up
/// before it took a part of the budget. For `n` of 1 the strings go in
/// parts of 1, 1, 2, 4 and on, each searched together, by the crate's
/// search of the first match of a batch from a start, and then sized
/// together, as the find does, until a part is not finished; for any
/// other `n` each string is searched and sized in turn. For `n` of 1
/// or more the call keeps the answers of the strings it answered in
/// `regex`, in the order of their rows; for 0 it counts each string's
/// length by replacing every match, which the write does again. Word
/// `word` of `given_up` gets the rows whose string passed its own budget
/// of work in the crate (`CallError::GaveUp`), which no budget of a call
/// finishes; their results are not counted, nor are those of the rows in
/// `unfinished`. The rows the call answered, the
/// selected rows in `non_nulls` but in none of `rest`, `unfinished` and
/// `given_up`, are those whose results [`tess_text_regexp_write_from`]
/// then writes.
///
/// A word past the mask, or a scratch area shorter than the crate's
/// `Regex::scratch_words` of the longest string in place, fails the call,
/// which then writes nothing.
///
/// # Safety
///
/// As for [`tess_text_regexp_find`], and `given_up` must point to a valid
/// mask, accessed by nothing else for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_find_from(
    regex: *mut TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    start: usize,
    n: usize,
    scratch: *mut u64,
    scratch_words: usize,
    budget: usize,
    length: *mut usize,
    non_nulls: *mut Mask,
    rest: *mut Mask,
    unfinished: *mut Mask,
    given_up: *mut Mask,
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
            let (mut unfinished, mut given_up) = (output(unfinished)?, output(given_up)?);
            check_rows(
                rows.nrows(),
                &[
                    non_nulls.as_view().nrows(),
                    rest.as_view().nrows(),
                    unfinished.as_view().nrows(),
                    given_up.as_view().nrows(),
                ],
            )?;
            let (present, other, left, dropped, total) = with_column!(column, |source| find_from(
                compiled,
                source,
                word,
                selected,
                start,
                n,
                scratch,
                budget as u64
            ))?;
            // The masks have the selection's words, and the bits are of
            // selected rows: no word can fail.
            non_nulls.set_word(word, present)?;
            rest.set_word(word, other)?;
            unfinished.set_word(word, left)?;
            given_up.set_word(word, dropped)?;
            length.write(total);
            Ok(())
        })
    }
}

/// `tess_text_regexp_write_from`: the results of `rows`, the rows the last
/// [`tess_text_regexp_find_from`] of `regex` answered with the same
/// `column` and `word`, written as [`tess_text_regexp_write`] writes the
/// find's, given the find's `start`, `n` and `budget`, a scratch area as
/// the find's, and the `length` it found: for `n` of 1 or more from the
/// answers the find kept in `regex`, for 0 by replacing every match again
/// over `scratch`. A buffer shorter than `length`, or a scratch area
/// shorter than the crate's `Regex::scratch_words` of the longest string
/// in place, fails the call before it writes a byte, and so does a word
/// past the mask.
///
/// The call trusts its arguments to be the find's, as neither the start
/// nor `n` can be checked against the find's without state kept between
/// the calls. It checks each piece against the buffer as it copies it, so
/// it never writes past the buffer: given other arguments, it fails where
/// their results do not fit the buffer or the budget, the buffer then
/// undefined, and gives results of no meaning where they fit. A call that
/// succeeds takes no memory.
///
/// # Safety
///
/// As for [`tess_text_regexp_write`] of `regex` and `column`, and
/// `scratch` must point to `scratch_words` initialized words, of any
/// value, accessed by nothing else for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_write_from(
    regex: *const TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    start: usize,
    n: usize,
    scratch: *mut u64,
    scratch_words: usize,
    budget: usize,
    length: usize,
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
            let scratch = initialized(scratch, scratch_words, "scratch area")?;
            let buffer = initialized(buffer, buffer_len, "buffer")?;
            let ends = slots(ends, WORD)?;
            with_column!(column, |source| write_from(
                compiled,
                source,
                word,
                selected,
                start,
                n,
                scratch,
                budget as u64,
                length,
                buffer,
                ends
            ))
        })
    }
}

/// `tess_text_regexp_filter`: word `word` of `rows`, its rows `64 * word`
/// to `64 * word + 63`, narrowed to the rows whose string holds a match
/// of `regex`, or, `negate`, holds none, found within `budget` steps of
/// the crate, as [`tess_text_regexp_find`] bounds its search: a row with
/// NULL leaves; a row whose string is not in place leaves and is set in
/// word `word` of `rest`, and a row whose string the budget did not let
/// the call answer, the strings from the first such on, leaves and is set
/// in word `word` of `unfinished`, the other bits of both words cleared.
/// The other words of the three masks are left as they were. A string in
/// place is read as the text entry points read it, its answer put into
/// `regex`, and a call that succeeds takes no memory.
///
/// A word past the mask, or a scratch area shorter than the crate's
/// `Regex::scratch_words` of the longest string in place, fails the call,
/// which then writes nothing.
///
/// # Safety
///
/// `regex` must be a value of [`tess_regex_compile_filter`] or
/// [`tess_regex_compile`]; `column` a valid argument of `rows`' row
/// count, a column of either form, as the text entry points take it;
/// `rows`, `rest` and `unfinished` point to valid masks, and `scratch` to
/// `scratch_words` initialized words, of any value, none of them, nor
/// `regex`, accessed by anything else for the call; `status` as for every
/// entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_filter(
    regex: *mut TessRegex,
    column: *const TextArg,
    negate: bool,
    rows: *mut Mask,
    word: u32,
    scratch: *mut u64,
    scratch_words: usize,
    budget: usize,
    rest: *mut Mask,
    unfinished: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let compiled = regex.as_mut().context("a null compiled pattern")?;
            let mut rows = output(rows)?;
            let word = word as usize;
            let selected = rows
                .as_view()
                .get_word(word)
                .context("a word past the row mask")?;
            let column = text::column(column, rows.as_view().nrows())?;
            let scratch = initialized(scratch, scratch_words, "scratch area")?;
            let (mut rest, mut unfinished) = (output(rest)?, output(unfinished)?);
            check_rows(
                rows.as_view().nrows(),
                &[rest.as_view().nrows(), unfinished.as_view().nrows()],
            )?;
            let (kept, other, left) = with_column!(column, |source| filter(
                compiled,
                source,
                word,
                selected,
                negate,
                scratch,
                budget as u64
            ))?;
            // The masks have the same words, and the bits are of selected
            // rows: no word can fail.
            rows.set_word(word, kept)?;
            rest.set_word(word, other)?;
            unfinished.set_word(word, left)?;
            Ok(())
        })
    }
}

/// `tess_text_regexp_match`: the pieces `regexp_match` returns for the
/// strings of word `word` of `rows`, `regex` a value of
/// [`tess_regex_compile`] with an empty replacement, found within
/// `budget` steps of the crate, as [`tess_text_regexp_find`] bounds its
/// search. `*pieces` gets the pattern's pieces, `p`: its groups, or 1
/// without groups. Word `word` of `matched` gets the selected rows whose
/// string holds a match, that of `rest` those whose string is not in
/// place, and that of `unfinished` those whose string the budget did not
/// let the call answer, the strings from the first such on, which are not
/// in `matched`; the other words of the three masks are left as they
/// were. The bounds of the pieces of the row at place `i` of the word
/// that matched go to `bounds`, at least `128 * p` slots: the start of
/// piece `k` at `2 * (p * i + k)` and its end at the next, both
/// `usize::MAX` for a group that takes no part; the slots of the other
/// rows are left as they were. A string in place is read as the text
/// entry points read it, its answer put into `regex`, and a call that
/// succeeds takes no memory.
///
/// A word past the mask, a scratch area shorter than the crate's
/// `Regex::scratch_words` of the longest string in place, or fewer than
/// `128 * p` slots of bounds fail the call, which then writes nothing.
///
/// # Safety
///
/// `regex` must be a value of [`tess_regex_compile`]; `column` a valid
/// argument of `rows`' row count, a column of either form, as the text
/// entry points take it; `rows` point to a valid mask, `matched`, `rest`
/// and `unfinished` to valid masks, `scratch` to `scratch_words`
/// initialized words, of any value, `bounds` to `bounds_len` writable
/// slots, and `pieces` to a writable place, none of them, nor `regex`,
/// accessed by anything else for the call; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_text_regexp_match(
    regex: *mut TessRegex,
    column: *const TextArg,
    rows: *const Mask,
    word: u32,
    scratch: *mut u64,
    scratch_words: usize,
    budget: usize,
    bounds: *mut usize,
    bounds_len: usize,
    pieces: *mut u32,
    matched: *mut Mask,
    rest: *mut Mask,
    unfinished: *mut Mask,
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
            let bounds = slots(bounds, bounds_len)?;
            let pieces = place(pieces, "pieces")?;
            let (mut matched, mut rest) = (output(matched)?, output(rest)?);
            let mut unfinished = output(unfinished)?;
            check_rows(
                rows.nrows(),
                &[
                    matched.as_view().nrows(),
                    rest.as_view().nrows(),
                    unfinished.as_view().nrows(),
                ],
            )?;
            let (count, matching, other, left) = with_column!(column, |source| matches(
                compiled,
                source,
                word,
                selected,
                scratch,
                budget as u64,
                bounds
            ))?;
            // At most 32 groups.
            pieces.write(count as u32);
            // The masks have the selection's words, and the bits are of
            // selected rows: no word can fail.
            matched.set_word(word, matching)?;
            rest.set_word(word, other)?;
            unfinished.set_word(word, left)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::mem::{MaybeUninit, offset_of};

    use pg_regex::{Captures, Regex};

    use super::{
        REGEX_CASE_INSENSITIVE, REGEX_CASES_MAX, REGEX_CLASS_ROWS_MAX, REGEX_CLASSES,
        RegexCollation, write_bounds,
    };

    /// `TessRegexCollation` as the spec of regexp-functions draws it: 44
    /// bytes through `given`, 48 with the padding after it.
    #[test]
    fn the_description_s_layout_matches_the_header() {
        assert_eq!(size_of::<RegexCollation>(), 48);
        assert_eq!(RegexCollation::MIN_SIZE, 24);
        assert_eq!(RegexCollation::CLASSES_SIZE, 44);
        assert_eq!(
            [
                offset_of!(RegexCollation, struct_size),
                offset_of!(RegexCollation, cases),
                offset_of!(RegexCollation, ncases),
                offset_of!(RegexCollation, classes),
                offset_of!(RegexCollation, nclasses),
                offset_of!(RegexCollation, given),
            ],
            [0, 8, 16, 24, 32, 40]
        );
        assert_eq!((size_of::<[u32; 3]>(), REGEX_CASES_MAX), (12, 4_128));
        assert_eq!(REGEX_CLASS_ROWS_MAX, 36_864);
        assert_eq!((REGEX_CASE_INSENSITIVE, REGEX_CLASSES), (0x1, 0x2));
    }

    /// A piece without bounds, a group that takes no part, which the
    /// crate's forms never give, gets `usize::MAX` at both its slots, and
    /// the slots of the pieces of other rows are left alone.
    #[test]
    fn a_piece_without_bounds_is_marked() {
        let mut scratch = [0; Regex::scratch_words(8)];
        let regex = Regex::new("(b)(c)").unwrap();
        let answer = regex.find(b"abc", &mut scratch, &mut { u64::MAX }).unwrap();
        let mut bounds = [MaybeUninit::new(7); 8];
        write_bounds(&answer, 2, 2, 1, &mut bounds);
        write_bounds(&Captures::default(), 2, 2, 0, &mut bounds[..4]);
        // SAFETY: every slot is initialized.
        let bounds = bounds.map(|slot| unsafe { slot.assume_init() });
        assert_eq!(
            bounds,
            [usize::MAX, usize::MAX, usize::MAX, usize::MAX, 1, 2, 2, 3]
        );
        let mut bounds = [MaybeUninit::new(7); 4];
        let whole = Regex::new("b+")
            .unwrap()
            .find(b"abbc", &mut scratch, &mut { u64::MAX })
            .unwrap();
        write_bounds(&whole, 0, 1, 1, &mut bounds);
        // SAFETY: every slot is initialized.
        assert_eq!(
            bounds.map(|slot| unsafe { slot.assume_init() }),
            [7, 7, 1, 3]
        );
    }
}
