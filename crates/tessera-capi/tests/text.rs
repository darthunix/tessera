//! The text entry points called with raw pointers, as C calls them:
//! strings of both varlena headers, a compressed one left in the rest, the
//! error of a negative substring length; and every entry point over both
//! forms of the same strings, a column of `Datum` values and a column in
//! the bytes form, compared by a property test and, under Miri, which is
//! too slow for it, by fixed cases of every entry point. The entry points
//! of regular expressions, of a replacement, a filter and a match, over a
//! word of both forms, with regard to case and without it, and by the
//! classes of a collation, against the crate `pg-regex` called directly,
//! with patterns and tables small enough for Miri, and the flags and
//! descriptions of a collation their compiling refuses.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test reports a failure by panicking"
)]

use std::alloc::{Layout, alloc, dealloc};
use std::ptr::{self, NonNull};

use pg_regex::{CallError, Captures, Cases, Class, Classes, Options, Regex, Replacement};
use proptest::prelude::*;
use tessera_capi::c::{
    BytesColumn, Code, DatumColumn, Mask, REGEX_CASE_INSENSITIVE, REGEX_CASES_MAX,
    REGEX_CLASS_ROWS_MAX, REGEX_CLASSES, REGEX_CLASSES_ASCII, RegexCollation, Status, TessRegex,
    TextArg, tess_regex_compile, tess_regex_compile_filter, tess_regex_free, tess_text_compare,
    tess_text_lengths, tess_text_like, tess_text_pieces, tess_text_regexp_filter,
    tess_text_regexp_find, tess_text_regexp_find_from, tess_text_regexp_match,
    tess_text_regexp_write, tess_text_regexp_write_from, tess_text_sort_words,
    tess_text_starts_with,
};
use tessera_kernels::varlena;
use tessera_testing::{property, words};

mod support;
use support::{unset, unset2};

/// Varlenas kept at stable addresses, each in words so that a 4-byte
/// header is aligned. They are kept as raw pointers, freed on drop: a
/// `Box` moved after its address was taken would, under Miri's rules of
/// borrows, make that address invalid.
struct Strings(Vec<*mut [u64]>);

impl Strings {
    fn add(&mut self, bytes: &[u8]) -> u64 {
        let mut words = vec![0_u64; bytes.len().div_ceil(8)].into_boxed_slice();
        // SAFETY: the words hold at least as many bytes as the string.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), words.as_mut_ptr().cast(), bytes.len()) };
        let words = Box::into_raw(words);
        self.0.push(words);
        words.cast::<u64>().expose_provenance() as u64
    }

    /// A string with a 1-byte header, as a table stores a short one.
    fn short(&mut self, text: &str) -> u64 {
        self.short_bytes(text.as_bytes())
    }

    fn short_bytes(&mut self, text: &[u8]) -> u64 {
        assert!(text.len() < 127, "a 1-byte header holds up to 126 bytes");
        let mut bytes = vec![varlena::short_header(text.len() + 1)];
        bytes.extend_from_slice(text);
        self.add(&bytes)
    }

    /// A string with a 4-byte header.
    fn long(&mut self, text: &str) -> u64 {
        self.long_bytes(text.as_bytes())
    }

    fn long_bytes(&mut self, text: &[u8]) -> u64 {
        let mut bytes = varlena::long_header(text.len() + 4).to_vec();
        bytes.extend_from_slice(text);
        self.add(&bytes)
    }

    /// A header of a compressed value: never read in place.
    fn compressed(&mut self) -> u64 {
        self.add(&varlena::compressed_header(12))
    }
}

impl Drop for Strings {
    fn drop(&mut self) {
        for words in self.0.drain(..) {
            // SAFETY: each pointer came from `Box::into_raw` and is freed once.
            drop(unsafe { Box::from_raw(words) });
        }
    }
}

fn column(values: &[u64], isnull: &[bool]) -> DatumColumn {
    DatumColumn {
        struct_size: size_of::<DatumColumn>(),
        values: values.as_ptr(),
        isnull: isnull.as_ptr(),
        nrows: values.len() as i32,
        ..DatumColumn::EMPTY
    }
}

/// A column as an argument.
fn arg(column: &DatumColumn) -> TextArg {
    TextArg {
        column,
        scalar: 0,
        bytes: ptr::null(),
    }
}

fn mask(nrows: usize, words: &mut [u64]) -> Mask {
    Mask {
        nrows: nrows as i32,
        bits: words.as_mut_ptr(),
    }
}

/// A bpchar column against a scalar with a trailing space, on either side,
/// equal and not equal: values that differ in their trailing spaces
/// alone are equal, a NULL leaves the rows, a compressed value goes to the
/// rest, as the generic comparison of both strings row by row.
#[test]
fn a_bpchar_scalar_on_either_side() {
    let mut strings = Strings(Vec::new());
    let values = vec![
        strings.short("ab"),
        strings.short("ab  "),
        strings.short("a"),
        strings.compressed(),
        0,
        strings.short("ab c"),
    ];
    let isnull = [false, false, false, false, true, false];
    let source = column(&values, &isnull);
    let scalar = TextArg {
        column: ptr::null(),
        scalar: strings.short("ab "),
        bytes: ptr::null(),
    };
    let values_arg = arg(&source);
    for (equal, kept) in [(true, 0b00_0011_u64), (false, 0b10_0100)] {
        for scalar_left in [false, true] {
            let (left, right) = if scalar_left {
                (&scalar, &values_arg)
            } else {
                (&values_arg, &scalar)
            };
            let (mut rows, mut rest) = ([0b11_1111_u64], [0_u64]);
            let mut status = Status::new();
            // SAFETY: local columns, masks and status.
            let code = unsafe {
                tess_text_compare(
                    equal,
                    true,
                    left,
                    right,
                    &mut mask(6, &mut rows),
                    &mut mask(6, &mut rest),
                    &raw mut status,
                )
            };
            assert_eq!(code, Code::Ok, "{}", status.message());
            assert_eq!(
                (rows[0], rest[0]),
                (kept, 0b00_1000),
                "equal {equal}, scalar on the left {scalar_left}"
            );
        }
    }
}

#[test]
fn comparisons_patterns_and_the_rest() {
    let mut strings = Strings(Vec::new());
    let values = vec![
        strings.short("abc"),
        strings.long("abc"),
        strings.short("abd"),
        strings.compressed(),
        0,
    ];
    let isnull = [false, false, false, false, true];
    let source = column(&values, &isnull);
    let scalar = TextArg {
        column: ptr::null(),
        scalar: strings.long("abc"),
        bytes: ptr::null(),
    };
    let left = arg(&source);
    let (mut rows, mut rest) = ([0b1_1111_u64], [0_u64]);
    let mut status = Status::new();
    // SAFETY: local columns, masks and status.
    let code = unsafe {
        tess_text_compare(
            true,
            false,
            &raw const left,
            &raw const scalar,
            &mut mask(5, &mut rows),
            &mut mask(5, &mut rest),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert_eq!((rows[0], rest[0]), (0b0011, 0b1000));
    // LIKE of pieces, a pattern it does not take; the flag comes unset, as
    // C's variable does.
    let (mut rows, mut rest) = ([0b1_1111_u64], [0_u64]);
    let pattern = b"a%c";
    // SAFETY: as above; the pattern is a local byte string.
    let simple = unsafe {
        unset(|simple| {
            tess_text_like(
                &raw const left,
                pattern.as_ptr().cast(),
                pattern.len(),
                false,
                &mut mask(5, &mut rows),
                &mut mask(5, &mut rest),
                simple,
                &raw mut status,
            )
        })
    };
    assert!(simple);
    assert_eq!((rows[0], rest[0]), (0b0011, 0b1000));
    let underscore = b"a_c";
    let mut untouched = [0b1_1111_u64];
    // SAFETY: as above.
    let simple = unsafe {
        unset(|simple| {
            tess_text_like(
                &raw const left,
                underscore.as_ptr().cast(),
                underscore.len(),
                false,
                &mut mask(5, &mut untouched),
                &mut mask(5, &mut rest),
                simple,
                &raw mut status,
            )
        })
    };
    assert!(!simple);
    assert_eq!(untouched[0], 0b1_1111);
    let prefix = b"ab";
    let (mut rows, mut rest) = ([0b1_1111_u64], [0_u64]);
    // SAFETY: as above.
    let code = unsafe {
        tess_text_starts_with(
            &raw const left,
            prefix.as_ptr().cast(),
            prefix.len(),
            &mut mask(5, &mut rows),
            &mut mask(5, &mut rest),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::Ok);
    assert_eq!((rows[0], rest[0]), (0b0111, 0b1000));
}

#[test]
fn lengths_and_pieces_by_characters() {
    let mut strings = Strings(Vec::new());
    let values = vec![strings.short("héllo  "), strings.compressed()];
    let isnull = [false, false];
    let source = column(&values, &isnull);
    let source = arg(&source);
    let rows = [0b11_u64];
    let mut lengths = [0_i32; 2];
    let (mut present, mut rest) = ([0_u64], [0_u64]);
    let mut status = Status::new();
    // SAFETY: local columns, masks, buffers and status.
    let code = unsafe {
        tess_text_lengths(
            1,
            1,
            &raw const source,
            &mask(2, &mut rows.clone()),
            lengths.as_mut_ptr(),
            &mut mask(2, &mut present),
            &mut mask(2, &mut rest),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert_eq!((lengths[0], present[0], rest[0]), (5, 0b11, 0b10));
    // A compressed value's sort word is left to the caller, in the rest.
    let worded = sort_words(&source, &Rows::of(&[true, true]));
    assert_eq!(worded.code, Code::Ok, "{}", worded.message);
    assert_eq!((worded.masks[0][0], worded.masks[1][0]), (0b11, 0b10));
    assert_eq!(worded.words[1], UNTOUCHED_WORD);
    let (mut starts, mut sizes) = ([0_i32; 2], [0_i32; 2]);
    // SAFETY: as above.
    let code = unsafe {
        tess_text_pieces(
            0,
            2,
            3,
            true,
            1,
            &raw const source,
            &mask(2, &mut rows.clone()),
            starts.as_mut_ptr(),
            sizes.as_mut_ptr(),
            &mut mask(2, &mut present),
            &mut mask(2, &mut rest),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::Ok);
    // "éll": from byte 1, 4 bytes.
    assert_eq!((starts[0], sizes[0], rest[0]), (1, 4, 0b10));
    // A negative length fails at the first row without NULL.
    // SAFETY: as above.
    let code = unsafe {
        tess_text_pieces(
            0,
            1,
            -1,
            true,
            1,
            &raw const source,
            &mask(2, &mut rows.clone()),
            starts.as_mut_ptr(),
            sizes.as_mut_ptr(),
            &mut mask(2, &mut present),
            &mut mask(2, &mut rest),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::DataException);
    assert_eq!(
        (status.sqlstate(), status.message()),
        (
            "22011".to_owned(),
            "negative substring length not allowed".to_owned()
        )
    );
}

/// One string column in both forms: varlenas behind `Datum`s, and the
/// bytes form with each value in an allocation of its own, so that Miri
/// sees a read past a value's end. A row not selected holds, in the bytes
/// form, a null pointer and the largest length, and a `NULL` row a null
/// pointer, which no kernel may follow; an empty value a dangling one, as
/// the form allows any pointer but null for it. The values are kept as raw
/// pointers, freed on drop, as [`Strings`] keeps its own.
struct Forms {
    _varlenas: Strings,
    values: Vec<u64>,
    isnull: Vec<bool>,
    buffers: Vec<*mut [u8]>,
    data: Vec<*const u8>,
    lengths: Vec<u32>,
    bytes_isnull: Vec<bool>,
}

impl Forms {
    fn new(strings: &[Option<Vec<u8>>], long: &[bool], selected: &[bool]) -> Self {
        let mut varlenas = Strings(Vec::new());
        let mut forms = Forms {
            _varlenas: Strings(Vec::new()),
            values: Vec::new(),
            isnull: Vec::new(),
            buffers: Vec::new(),
            data: Vec::new(),
            lengths: Vec::new(),
            bytes_isnull: Vec::new(),
        };
        for (row, string) in strings.iter().enumerate() {
            let asked = selected[row];
            forms.isnull.push(string.is_none());
            forms.bytes_isnull.push(asked && string.is_none());
            let Some(string) = string else {
                forms.values.push(0);
                forms.data.push(ptr::null());
                forms.lengths.push(if asked { 0 } else { u32::MAX });
                continue;
            };
            forms.values.push(if long[row] || string.len() >= 127 {
                varlenas.long_bytes(string)
            } else {
                varlenas.short_bytes(string)
            });
            if !asked {
                forms.data.push(ptr::null());
                forms.lengths.push(u32::MAX);
            } else if string.is_empty() {
                forms.data.push(NonNull::<u8>::dangling().as_ptr());
                forms.lengths.push(0);
            } else {
                let buffer = Box::into_raw(string.clone().into_boxed_slice());
                forms.data.push(buffer.cast::<u8>());
                forms.lengths.push(string.len() as u32);
                forms.buffers.push(buffer);
            }
        }
        forms._varlenas = varlenas;
        forms
    }

    fn datums(&self) -> DatumColumn {
        column(&self.values, &self.isnull)
    }

    fn bytes(&self) -> BytesColumn {
        BytesColumn {
            nrows: self.values.len() as i32,
            isnull: self.bytes_isnull.as_ptr(),
            data: self.data.as_ptr(),
            lengths: self.lengths.as_ptr(),
            ..BytesColumn::EMPTY
        }
    }
}

impl Drop for Forms {
    fn drop(&mut self) {
        for buffer in self.buffers.drain(..) {
            // SAFETY: each pointer came from `Box::into_raw` and is freed once.
            drop(unsafe { Box::from_raw(buffer) });
        }
    }
}

/// An argument of either form.
fn arg_of(datums: &DatumColumn, bytes: &BytesColumn, as_bytes: bool) -> TextArg {
    if as_bytes {
        TextArg {
            column: ptr::null(),
            scalar: 0,
            bytes,
        }
    } else {
        arg(datums)
    }
}

/// What a call wrote: its code and status, and its outputs, the slots of
/// rows not selected among them, filled before the call.
#[derive(Debug, PartialEq)]
struct Outcome {
    code: Code,
    sqlstate: String,
    message: String,
    masks: Vec<Vec<u64>>,
    slots: Vec<Vec<i32>>,
    words: Vec<i64>,
}

/// A slot of a row not selected before a call, which it must keep.
const UNTOUCHED: i32 = i32::MIN + 7;

/// A selection of `nrows` rows, as its words.
struct Rows {
    nrows: usize,
    words: Vec<u64>,
}

impl Rows {
    fn of(selected: &[bool]) -> Self {
        Rows {
            nrows: selected.len(),
            words: words(selected),
        }
    }

    /// An output mask before a call: every row set, so that a call must
    /// clear the rows it does not set.
    fn full(&self) -> Vec<u64> {
        words(&vec![true; self.nrows])
    }
}

fn compare(equal: bool, bpchar: bool, left: &TextArg, right: &TextArg, rows: &Rows) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let (mut kept, mut rest) = (rows.to_vec(), full.clone());
    let mut status = Status::new();
    // SAFETY: local arguments, masks and status.
    let code = unsafe {
        tess_text_compare(
            equal,
            bpchar,
            left,
            right,
            &mut mask(nrows, &mut kept),
            &mut mask(nrows, &mut rest),
            &raw mut status,
        )
    };
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![kept, rest],
        slots: Vec::new(),
        words: Vec::new(),
    }
}

fn starts_with(column: &TextArg, prefix: &[u8], rows: &Rows) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let (mut kept, mut rest) = (rows.to_vec(), full.clone());
    let mut status = Status::new();
    // SAFETY: local arguments, masks, prefix and status.
    let code = unsafe {
        tess_text_starts_with(
            column,
            prefix.as_ptr().cast(),
            prefix.len(),
            &mut mask(nrows, &mut kept),
            &mut mask(nrows, &mut rest),
            &raw mut status,
        )
    };
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![kept, rest],
        slots: Vec::new(),
        words: Vec::new(),
    }
}

fn like(column: &TextArg, pattern: &[u8], negate: bool, rows: &Rows) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let (mut kept, mut rest) = (rows.to_vec(), full.clone());
    let mut simple = false;
    let mut status = Status::new();
    // SAFETY: local arguments, masks, pattern, flag and status.
    let code = unsafe {
        tess_text_like(
            column,
            pattern.as_ptr().cast(),
            pattern.len(),
            negate,
            &mut mask(nrows, &mut kept),
            &mut mask(nrows, &mut rest),
            &raw mut simple,
            &raw mut status,
        )
    };
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![kept, rest, vec![u64::from(simple)]],
        slots: Vec::new(),
        words: Vec::new(),
    }
}

fn lengths(length: i32, chars: i32, column: &TextArg, rows: &Rows) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let mut values = vec![UNTOUCHED; nrows];
    let (mut present, mut rest) = (full.clone(), full.clone());
    let mut status = Status::new();
    // SAFETY: local arguments, masks, slots and status.
    let code = unsafe {
        tess_text_lengths(
            length,
            chars,
            column,
            &mask(nrows, &mut rows.to_vec()),
            values.as_mut_ptr(),
            &mut mask(nrows, &mut present),
            &mut mask(nrows, &mut rest),
            &raw mut status,
        )
    };
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![present, rest],
        slots: vec![values],
        words: Vec::new(),
    }
}

fn pieces(
    piece: i32,
    first: i32,
    second: i32,
    has_second: bool,
    chars: i32,
    column: &TextArg,
    rows: &Rows,
) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let (mut starts, mut sizes) = (vec![UNTOUCHED; nrows], vec![UNTOUCHED; nrows]);
    let (mut present, mut rest) = (full.clone(), full.clone());
    let mut status = Status::new();
    // SAFETY: local arguments, masks, slots and status.
    let code = unsafe {
        tess_text_pieces(
            piece,
            first,
            second,
            has_second,
            chars,
            column,
            &mask(nrows, &mut rows.to_vec()),
            starts.as_mut_ptr(),
            sizes.as_mut_ptr(),
            &mut mask(nrows, &mut present),
            &mut mask(nrows, &mut rest),
            &raw mut status,
        )
    };
    if code != Code::Ok {
        // A failure leaves its outputs unspecified.
        return Outcome {
            code,
            sqlstate: status.sqlstate(),
            message: status.message(),
            masks: Vec::new(),
            slots: Vec::new(),
            words: Vec::new(),
        };
    }
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![present, rest],
        slots: vec![starts, sizes],
        words: Vec::new(),
    }
}

/// A word of a row not selected before a call, which it must keep.
const UNTOUCHED_WORD: i64 = i64::MIN + 7;

fn sort_words(column: &TextArg, rows: &Rows) -> Outcome {
    let full = rows.full();
    let (nrows, rows) = (rows.nrows, &rows.words[..]);
    let mut words = vec![UNTOUCHED_WORD; nrows];
    let (mut present, mut rest) = (full.clone(), full.clone());
    let mut status = Status::new();
    // SAFETY: local arguments, masks, slots and status.
    let code = unsafe {
        tess_text_sort_words(
            column,
            &mask(nrows, &mut rows.to_vec()),
            words.as_mut_ptr(),
            &mut mask(nrows, &mut present),
            &mut mask(nrows, &mut rest),
            &raw mut status,
        )
    };
    Outcome {
        code,
        sqlstate: status.sqlstate(),
        message: status.message(),
        masks: vec![present, rest],
        slots: Vec::new(),
        words,
    }
}

/// Whether every slot of a row not selected kept its value.
fn untouched(outcome: &Outcome, selected: &[bool]) -> bool {
    let words = outcome
        .words
        .iter()
        .zip(selected)
        .all(|(&word, &asked)| asked || word == UNTOUCHED_WORD);
    words
        && outcome.slots.iter().all(|slots| {
            slots
                .iter()
                .zip(selected)
                .all(|(&slot, &asked)| asked || slot == UNTOUCHED)
        })
}

fn concat(pieces: Vec<&'static str>) -> Vec<u8> {
    pieces.concat().into_bytes()
}

/// Strings of ASCII, two- and three-byte characters, spaces and `%`; some
/// past 126 bytes, which only a 4-byte header holds, but under Miri, which
/// runs each case slowly and takes both headers by `Case::long`.
fn text() -> impl Strategy<Value = Vec<u8>> {
    let piece = prop_oneof![
        Just("a"),
        Just("b"),
        Just(" "),
        Just("é"),
        Just("€"),
        Just("%")
    ];
    let long = if cfg!(miri) { 0 } else { 1 };
    prop_oneof![
        8 => prop::collection::vec(piece.clone(), 0..12).prop_map(concat),
        long => prop::collection::vec(piece, 100..140).prop_map(concat),
    ]
}

/// A pattern of literals and `%`, as the kernels' matcher takes it.
fn pattern() -> impl Strategy<Value = Vec<u8>> {
    let literal = prop_oneof![Just(""), Just("a"), Just("é"), Just("b a"), Just("€ ")];
    prop::collection::vec(literal, 1..4).prop_map(|pieces| pieces.join("%").into_bytes())
}

#[derive(Debug, Clone)]
struct Case {
    strings: Vec<Option<Vec<u8>>>,
    others: Vec<Option<Vec<u8>>>,
    long: Vec<bool>,
    selected: Vec<bool>,
    scalar: Vec<u8>,
    pattern: Vec<u8>,
    first: i32,
    second: i32,
}

fn cases() -> impl Strategy<Value = Case> {
    // Past two words of rows; under Miri past one.
    let most: usize = if cfg!(miri) { 66 } else { 130 };
    (0..=most).prop_flat_map(|nrows| {
        let strings = || prop::collection::vec(prop::option::weighted(0.85, text()), nrows);
        let flags = || prop::collection::vec(any::<bool>(), nrows);
        (
            strings(),
            strings(),
            flags(),
            flags(),
            text(),
            pattern(),
            -3..12_i32,
            -3..12_i32,
        )
            .prop_map(
                |(strings, others, long, selected, scalar, pattern, first, second)| Case {
                    strings,
                    others,
                    long,
                    selected,
                    scalar,
                    pattern,
                    first,
                    second,
                },
            )
    })
}

/// Each entry point gives over the bytes form of a column what it gives
/// over its `Datum` values, an argument of each form beside one of the
/// other among them, and keeps the slots of the rows not selected. Too
/// slow for Miri, which runs the fixed cases below.
#[test]
#[cfg_attr(miri, ignore = "a hundred calls a case")]
fn every_function_reads_both_forms_alike() {
    property(cases(), |case| -> Result<(), String> {
        let rows = Rows::of(&case.selected);
        let (one, two) = (
            Forms::new(&case.strings, &case.long, &case.selected),
            Forms::new(&case.others, &case.long, &case.selected),
        );
        let (one_datums, one_bytes, two_datums, two_bytes) =
            (one.datums(), one.bytes(), two.datums(), two.bytes());
        let column = |as_bytes| arg_of(&one_datums, &one_bytes, as_bytes);
        let other = |as_bytes| arg_of(&two_datums, &two_bytes, as_bytes);
        let mut scalars = Strings(Vec::new());
        let scalar = TextArg {
            column: ptr::null(),
            scalar: scalars.long_bytes(&case.scalar),
            bytes: ptr::null(),
        };
        let same = |what: &str, datums: Outcome, bytes: Outcome| -> Result<(), String> {
            // A failure the strings make, never one of the call's arguments.
            if !matches!(datums.code, Code::Ok | Code::DataException) {
                return Err(format!("{what}: {datums:?}"));
            }
            if datums != bytes {
                return Err(format!(
                    "{what}: {datums:?} over Datums, {bytes:?} over bytes"
                ));
            }
            if !untouched(&bytes, &case.selected) {
                return Err(format!("{what}: a row not selected was written"));
            }
            Ok(())
        };
        for (equal, bpchar) in [(true, false), (false, false), (true, true), (false, true)] {
            let what = format!("compare equal {equal} bpchar {bpchar}");
            same(
                &what,
                compare(equal, bpchar, &column(false), &scalar, &rows),
                compare(equal, bpchar, &column(true), &scalar, &rows),
            )?;
            same(
                &what,
                compare(equal, bpchar, &scalar, &column(false), &rows),
                compare(equal, bpchar, &scalar, &column(true), &rows),
            )?;
            for (left, right) in [(true, true), (true, false), (false, true)] {
                same(
                    &format!("{what}, columns of bytes {left} and {right}"),
                    compare(equal, bpchar, &column(false), &other(false), &rows),
                    compare(equal, bpchar, &column(left), &other(right), &rows),
                )?;
            }
        }
        same(
            "starts_with",
            starts_with(&column(false), &case.scalar, &rows),
            starts_with(&column(true), &case.scalar, &rows),
        )?;
        for negate in [false, true] {
            same(
                &format!("like negate {negate}"),
                like(&column(false), &case.pattern, negate, &rows),
                like(&column(true), &case.pattern, negate, &rows),
            )?;
        }
        for length in 0..3 {
            for chars in 0..2 {
                same(
                    &format!("lengths {length} chars {chars}"),
                    lengths(length, chars, &column(false), &rows),
                    lengths(length, chars, &column(true), &rows),
                )?;
            }
        }
        same(
            "sort words",
            sort_words(&column(false), &rows),
            sort_words(&column(true), &rows),
        )?;
        for piece in 0..6 {
            for has_second in [false, true] {
                for chars in 0..2 {
                    let at = |as_bytes| {
                        pieces(
                            piece,
                            case.first,
                            case.second,
                            has_second,
                            chars,
                            &column(as_bytes),
                            &rows,
                        )
                    };
                    same(
                        &format!("piece {piece} second {has_second} chars {chars}"),
                        at(false),
                        at(true),
                    )?;
                }
            }
        }
        Ok(())
    });
}

/// The bytes form over a sparse selection, as Miri reads it: the rows
/// selected are a `NULL` row, an empty string and two strings in words
/// apart; every other row holds a null pointer and the largest length;
/// the results of every entry point are the strings'.
#[test]
fn a_bytes_column_s_rows_not_selected_are_never_read() {
    let nrows = 130;
    let mut strings: Vec<Option<Vec<u8>>> = vec![Some(b"never".to_vec()); nrows];
    strings[1] = Some("héllo".as_bytes().to_vec());
    strings[64] = None;
    strings[70] = Some(Vec::new());
    strings[129] = Some(b"ab  ".to_vec());
    let mut selected = vec![false; nrows];
    for row in [1, 64, 70, 129] {
        selected[row] = true;
    }
    let forms = Forms::new(&strings, &vec![false; nrows], &selected);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let column = arg_of(&datums, &bytes, true);
    let rows = Rows::of(&selected);
    let counted = lengths(0, 1, &column, &rows);
    assert_eq!(counted.code, Code::Ok, "{}", counted.message);
    assert!(untouched(&counted, &selected));
    assert_eq!(
        [1, 70, 129].map(|row| counted.slots[0][row]),
        [5, 0, 4],
        "the characters of the strings selected"
    );
    assert_eq!(
        counted.masks[0],
        words(&{
            let mut present = selected.clone();
            present[64] = false;
            present
        })
    );
    let started = starts_with(&column, b"h", &rows);
    assert_eq!(started.code, Code::Ok, "{}", started.message);
    assert_eq!(
        started.masks[0],
        words(&{
            let mut kept = vec![false; nrows];
            kept[1] = true;
            kept
        })
    );
    // LIKE of pieces, and NOT LIKE: the empty string matches only `%`.
    for (pattern, negate, kept) in [
        (&b"%l%o"[..], false, vec![1]),
        (&b"%"[..], false, vec![1, 70, 129]),
        (&b"a%"[..], true, vec![1, 70]),
    ] {
        let matched = like(&column, pattern, negate, &rows);
        assert_eq!(matched.code, Code::Ok, "{}", matched.message);
        assert_eq!(matched.masks[2], vec![1], "the kernels take the pattern");
        assert_eq!(
            matched.masks[0],
            words(&{
                let mut rows = vec![false; nrows];
                for row in kept {
                    rows[row] = true;
                }
                rows
            })
        );
    }
    // The sort words: the strings' starts, the NULL row and the rows not
    // selected left.
    let worded = sort_words(&column, &rows);
    assert_eq!(worded.code, Code::Ok, "{}", worded.message);
    assert!(untouched(&worded, &selected));
    let word = |bytes: &[u8]| {
        let mut first = [0_u8; 8];
        first[..bytes.len().min(8)].copy_from_slice(&bytes[..bytes.len().min(8)]);
        (u64::from_be_bytes(first) ^ (1 << 63)) as i64
    };
    assert_eq!(
        [1, 70, 129].map(|row| worded.words[row]),
        [word("héllo".as_bytes()), word(b""), word(b"ab  ")]
    );
    assert_eq!(
        worded.words[64], UNTOUCHED_WORD,
        "a NULL row's word is not written"
    );
    let mut scalars = Strings(Vec::new());
    let scalar = TextArg {
        column: ptr::null(),
        scalar: scalars.short("ab"),
        bytes: ptr::null(),
    };
    // Beside a column of Datum values of the same strings, a bytes column
    // on either side.
    let datum_arg = arg(&datums);
    for (left, right) in [(&column, &datum_arg), (&datum_arg, &column)] {
        let equal = compare(true, false, left, right, &rows);
        assert_eq!(equal.code, Code::Ok, "{}", equal.message);
        assert_eq!(
            equal.masks[0],
            words(&{
                let mut kept = selected.clone();
                kept[64] = false;
                kept
            })
        );
    }
    let equal = compare(true, true, &column, &scalar, &rows);
    assert_eq!(
        equal.masks[0],
        words(&{
            let mut kept = vec![false; nrows];
            kept[129] = true;
            kept
        })
    );
    let trimmed = pieces(3, 0, 0, false, 1, &column, &rows);
    assert_eq!(trimmed.code, Code::Ok);
    assert!(untouched(&trimmed, &selected));
    assert_eq!(
        [1, 70, 129].map(|row| (trimmed.slots[0][row], trimmed.slots[1][row])),
        [(0, 6), (0, 0), (0, 2)]
    );
}

/// An argument of two columns, a bytes column of another row count, and a
/// scalar where a column is due are refused, as a column of `Datum` values
/// is.
#[test]
fn a_bytes_column_that_does_not_fit_is_refused() {
    let nrows = 3;
    let strings = vec![Some(b"a".to_vec()), None, Some(b"bc".to_vec())];
    let selected = vec![true; nrows];
    let forms = Forms::new(&strings, &[false; 3], &selected);
    let (datums, mut bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&selected);
    let both = TextArg {
        column: &datums,
        scalar: 0,
        bytes: &bytes,
    };
    assert_eq!(lengths(2, 0, &both, &rows).code, Code::InvalidArgument);
    let mut scalars = Strings(Vec::new());
    let scalar = TextArg {
        column: ptr::null(),
        scalar: scalars.short("a"),
        bytes: ptr::null(),
    };
    assert_eq!(lengths(2, 0, &scalar, &rows).code, Code::InvalidArgument);
    bytes.nrows = 2;
    let short = arg_of(&datums, &bytes, true);
    assert_eq!(lengths(2, 0, &short, &rows).code, Code::InvalidArgument);
    assert_eq!(
        compare(true, false, &short, &arg(&datums), &rows).code,
        Code::InvalidArgument
    );
    bytes.nrows = 3;
    bytes.struct_size = BytesColumn::MIN_SIZE - 8;
    let small = arg_of(&datums, &bytes, true);
    assert_eq!(lengths(2, 0, &small, &rows).code, Code::InvalidArgument);
}

/// A value of `tess_regex_compile`, freed on drop.
struct Compiled(*mut TessRegex);

impl Drop for Compiled {
    fn drop(&mut self) {
        // SAFETY: a value of `tess_regex_compile`, or null, freed once.
        unsafe { tess_regex_free(self.0) };
    }
}

/// The bytes a compiled value holds beside the crate's pattern and
/// replacement: the value and its room of 64 answers, on the heap.
fn value_size() -> usize {
    size_of::<TessRegex>() + 64 * size_of::<Captures>()
}

/// `tess_regex_compile` of a pattern and a replacement: the value and the
/// memory it reports, both handed unset, as C's variables are.
fn compile(pattern: &[u8], replacement: &[u8]) -> (Compiled, usize) {
    compile_as(pattern, Some(replacement), 0, ptr::null())
}

/// `tess_regex_compile_filter` of a pattern, as [`compile`] calls
/// `tess_regex_compile`.
fn compile_filter(pattern: &[u8]) -> (Compiled, usize) {
    compile_as(pattern, None, 0, ptr::null())
}

/// `tess_regex_compile` of a pattern and a replacement, or without one
/// `tess_regex_compile_filter` of the pattern, given `flags` and
/// `collation`, into the places `regex` and `memory`: the call's code and
/// message.
fn compile_call(
    pattern: &[u8],
    replacement: Option<&[u8]>,
    flags: u32,
    collation: *const RegexCollation,
    regex: *mut *mut TessRegex,
    memory: *mut usize,
) -> (Code, String) {
    let mut status = Status::new();
    // SAFETY: local byte strings, places and status; a description of the
    // caller's, or one the call must not read.
    let code = unsafe {
        match replacement {
            Some(replacement) => tess_regex_compile(
                pattern.as_ptr().cast(),
                pattern.len(),
                replacement.as_ptr().cast(),
                replacement.len(),
                flags,
                collation,
                regex,
                memory,
                &raw mut status,
            ),
            None => tess_regex_compile_filter(
                pattern.as_ptr().cast(),
                pattern.len(),
                flags,
                collation,
                regex,
                memory,
                &raw mut status,
            ),
        }
    };
    (code, status.message())
}

/// [`compile_call`] that succeeds: the value and the memory it reports,
/// both handed unset, as C's variables are.
fn compile_as(
    pattern: &[u8],
    replacement: Option<&[u8]>,
    flags: u32,
    collation: *const RegexCollation,
) -> (Compiled, usize) {
    let (regex, memory) = unset2(|regex, memory| {
        compile_call(pattern, replacement, flags, collation, regex, memory).0
    });
    (Compiled(regex), memory)
}

/// A first word of a mask before a call over its second, which the call
/// must keep.
const UNTOUCHED_MASK: u64 = 0x5a5a_a5a5_0f0f_f0f0;

/// A slot of `ends` before a write, which the slots of rows it does not
/// write keep.
const UNTOUCHED_END: usize = usize::MAX - 7;

/// What a find of a word gave: its code and message, the length, and its
/// masks, their first words filled before the call with
/// [`UNTOUCHED_MASK`].
struct Found {
    code: Code,
    message: String,
    length: usize,
    non_nulls: Vec<u64>,
    rest: Vec<u64>,
    unfinished: Vec<u64>,
    given_up: Vec<u64>,
}

impl Found {
    /// The rows of `rows` the find answered, the rows its write takes: in
    /// `non_nulls` but in none of `rest`, `unfinished` and `given_up`.
    fn answered(&self, rows: &Rows) -> Rows {
        let words = rows.words.iter().enumerate();
        Rows {
            nrows: rows.nrows,
            words: words
                .map(|(word, &selected)| {
                    let left = self.rest[word] | self.unfinished[word] | self.given_up[word];
                    selected & self.non_nulls[word] & !left
                })
                .collect(),
        }
    }
}

/// `tess_text_regexp_find` of word `word` with no bound of its steps, as
/// [`regexp_find_within`].
fn regexp_find(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    scratch_words: usize,
) -> Found {
    regexp_find_within(compiled, column, rows, word, scratch_words, usize::MAX)
}

/// `tess_text_regexp_find` of word `word` within `budget` steps, a scratch
/// area of `scratch_words` words and `length` as given, filled with a
/// value of no meaning.
fn regexp_find_within(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    scratch_words: usize,
    budget: usize,
) -> Found {
    let mut scratch = vec![u64::MAX; scratch_words];
    let mut length = usize::MAX;
    let (mut non_nulls, mut rest) = (rows.full(), rows.full());
    let (mut unfinished, mut given_up) = (rows.full(), rows.full());
    non_nulls[0] = UNTOUCHED_MASK & rows.full()[0];
    rest[0] = UNTOUCHED_MASK & rows.full()[0];
    unfinished[0] = UNTOUCHED_MASK & rows.full()[0];
    given_up[0] = UNTOUCHED_MASK & rows.full()[0];
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, masks, scratch area and
    // status.
    let code = unsafe {
        tess_text_regexp_find(
            compiled.0,
            column,
            &mask(rows.nrows, &mut rows.words.clone()),
            word,
            scratch.as_mut_ptr(),
            scratch.len(),
            budget,
            &raw mut length,
            &mut mask(rows.nrows, &mut non_nulls),
            &mut mask(rows.nrows, &mut rest),
            &mut mask(rows.nrows, &mut unfinished),
            &mut mask(rows.nrows, &mut given_up),
            &raw mut status,
        )
    };
    Found {
        code,
        message: status.message(),
        length,
        non_nulls,
        rest,
        unfinished,
        given_up,
    }
}

/// `tess_text_regexp_write` of the rows `rows` of word `word`, within
/// `budget` steps, given `length`, into a buffer of `buffer_len` bytes of
/// 0xAA: its code and message, the buffer and `ends`, filled with
/// [`UNTOUCHED_END`] before the call.
fn regexp_write(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    budget: usize,
    length: usize,
    buffer_len: usize,
) -> (Code, String, Vec<u8>, [usize; 64]) {
    let mut buffer = vec![0xAA_u8; buffer_len];
    let mut ends = [UNTOUCHED_END; 64];
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, mask, buffer, slots and
    // status.
    let code = unsafe {
        tess_text_regexp_write(
            compiled.0,
            column,
            &mask(rows.nrows, &mut rows.words.clone()),
            word,
            budget,
            length,
            buffer.as_mut_ptr(),
            buffer.len(),
            ends.as_mut_ptr(),
            &raw mut status,
        )
    };
    (code, status.message(), buffer, ends)
}

/// `tess_text_regexp_find_from` of word `word` from the character `start`
/// for match `n`, or every match for 0, within `budget` steps, with a
/// scratch area of `scratch_words` words filled with a value of no
/// meaning, and masks of `mask_rows` rows, as [`regexp_find_within`] calls
/// the find.
#[allow(clippy::too_many_arguments, reason = "the entry point's arguments")]
fn regexp_find_from(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    (start, n): (usize, usize),
    scratch_words: usize,
    budget: usize,
    mask_rows: usize,
) -> Found {
    let mut scratch = vec![u64::MAX; scratch_words];
    let mut length = usize::MAX;
    let before = || {
        let mut words = rows.full();
        words[0] &= UNTOUCHED_MASK;
        words
    };
    let (mut non_nulls, mut rest) = (before(), before());
    let (mut unfinished, mut given_up) = (before(), before());
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, masks, scratch area and
    // status.
    let code = unsafe {
        tess_text_regexp_find_from(
            compiled.0,
            column,
            &mask(rows.nrows, &mut rows.words.clone()),
            word,
            start,
            n,
            scratch.as_mut_ptr(),
            scratch.len(),
            budget,
            &raw mut length,
            &mut mask(mask_rows, &mut non_nulls),
            &mut mask(mask_rows, &mut rest),
            &mut mask(mask_rows, &mut unfinished),
            &mut mask(mask_rows, &mut given_up),
            &raw mut status,
        )
    };
    Found {
        code,
        message: status.message(),
        length,
        non_nulls,
        rest,
        unfinished,
        given_up,
    }
}

/// Bytes of 0xAA past the buffer a write from a start is given, which it
/// must leave alone.
const GUARD: usize = 16;

/// `tess_text_regexp_write_from` of the rows `rows` of word `word` from
/// the character `start` for match `n`, within `budget` steps, given
/// `length`, with a scratch area of `scratch_words` words filled with a
/// value of no meaning, into a buffer of `buffer_len` bytes of 0xAA
/// followed by [`GUARD`] more: its code and message, the buffer with the
/// guard, and `ends`, filled with [`UNTOUCHED_END`] before the call.
#[allow(clippy::too_many_arguments, reason = "the entry point's arguments")]
fn regexp_write_from(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    (start, n): (usize, usize),
    scratch_words: usize,
    budget: usize,
    length: usize,
    buffer_len: usize,
) -> (Code, String, Vec<u8>, [usize; 64]) {
    let mut scratch = vec![u64::MAX; scratch_words];
    let mut buffer = vec![0xAA_u8; buffer_len + GUARD];
    let mut ends = [UNTOUCHED_END; 64];
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, mask, scratch area,
    // buffer, slots and status.
    let code = unsafe {
        tess_text_regexp_write_from(
            compiled.0,
            column,
            &mask(rows.nrows, &mut rows.words.clone()),
            word,
            start,
            n,
            scratch.as_mut_ptr(),
            scratch.len(),
            budget,
            length,
            buffer.as_mut_ptr(),
            buffer_len,
            ends.as_mut_ptr(),
            &raw mut status,
        )
    };
    (code, status.message(), buffer, ends)
}

/// The steps a find from the character `start` for the first match takes
/// for a string, as a find over it alone, by the crate called directly:
/// those of its search, by the crate's search of the first match of a
/// batch from a start, and those of its sizing.
fn first_steps(
    regex: &Regex,
    replacement: &Replacement,
    string: &[u8],
    start: usize,
) -> (u64, u64) {
    let mut scratch = vec![0; Regex::scratch_words(string.len())];
    let mut answer = [Captures::default()];
    let mut budget = u64::MAX;
    let found = regex.find_batch_from(&[string], start, &mut scratch, &mut answer, &mut budget);
    assert_eq!(found, Ok(1));
    let searched = u64::MAX - budget;
    replacement.length(&[string], &answer, &mut budget).unwrap();
    (searched, u64::MAX - budget - searched)
}

/// The result of `regexp_replace` of a string from its character `start`
/// for match `n`, or every match for 0, by the crate called directly, and
/// the steps of its search and sizing, which a find from a start is
/// charged for it, the first match found as [`first_steps`] finds it;
/// `None` for a string the crate gives up.
fn replaced_from(
    regex: &Regex,
    replacement: &Replacement,
    string: &[u8],
    (start, n): (usize, usize),
) -> Option<(Vec<u8>, u64)> {
    let mut scratch = vec![0; Regex::scratch_words(string.len())];
    let mut budget = u64::MAX;
    let mut out = Vec::new();
    let given_up = |error| {
        assert_eq!(error, CallError::GaveUp);
        None
    };
    if n == 1 {
        let (searched, sized) = first_steps(regex, replacement, string, start);
        let mut matches = regex.matches(string, start, &mut scratch, &mut budget);
        let answer = [matches.next_match().unwrap().unwrap_or_default()];
        let (length, _) = replacement
            .length(&[string], &answer, &mut { u64::MAX })
            .unwrap();
        out.resize(length, 0);
        replacement
            .write(&[string], &answer, length, &mut out, &mut [0], &mut {
                u64::MAX
            })
            .unwrap();
        return Some((out, searched + sized));
    }
    if n == 0 {
        let piece = |piece: &[u8]| out.extend_from_slice(piece);
        if let Err(error) =
            replacement.replace_every(regex, string, start, &mut scratch, &mut budget, piece)
        {
            return given_up(error);
        }
        return Some((out, u64::MAX - budget));
    }
    let mut matches = regex.matches(string, start, &mut scratch, &mut budget);
    let mut answer = Captures::default();
    for _ in 0..n {
        match matches.next_match() {
            Ok(Some(found)) => answer = found,
            Ok(None) => {
                answer = Captures::default();
                break;
            }
            Err(error) => return given_up(error),
        }
    }
    let (length, _) = replacement
        .length(&[string], &[answer], &mut budget)
        .unwrap();
    out.resize(length, 0);
    replacement
        .write(&[string], &[answer], length, &mut out, &mut [0], &mut {
            u64::MAX
        })
        .unwrap();
    Some((out, u64::MAX - budget))
}

/// The result of `regexp_replace` of a string by the crate called
/// directly, a string at a time.
fn replaced(regex: &Regex, replacement: &Replacement, string: &[u8]) -> Vec<u8> {
    let mut scratch = vec![0; Regex::scratch_words(string.len())];
    let answer = [regex.find(string, &mut scratch, &mut { u64::MAX }).unwrap()];
    let (length, _) = replacement
        .length(&[string], &answer, &mut { u64::MAX })
        .unwrap();
    let mut out = vec![0; length];
    replacement
        .write(&[string], &answer, length, &mut out, &mut [0], &mut {
            u64::MAX
        })
        .unwrap();
    out
}

/// A mask of 128 rows of URLs, a column of `Datum` values of both headers
/// with a compressed value and the same strings in the bytes form: rows
/// not selected, `NULL` rows, strings that match the patterns of the
/// tests, an empty one, one that matches none of them. The calls read its
/// second word.
struct Urls {
    /// The strings of its rows, row `r` holding `samples[r % samples.len()]`.
    samples: &'static [&'static [u8]],
    strings: Vec<Option<Vec<u8>>>,
    selected: Vec<bool>,
    forms: Forms,
    /// The values of the column of `Datum`s, the compressed one among them.
    values: Vec<u64>,
    _compressed: Strings,
}

/// The row of [`Urls`] compressed among the `Datum`s, a string in the
/// bytes form.
const COMPRESSED: usize = 70;

/// The strings of [`Urls`], row `r` holding `SAMPLES[r % 6]`.
const SAMPLES: [&[u8]; 6] = [
    b"http://www.example.com/a",
    b"ftp://x/",
    b"",
    "https://h\u{e9}llo.org/path".as_bytes(),
    b"https://www./",
    b"http://z.ru/a/b?c",
];

impl Urls {
    fn new() -> Self {
        Urls::of(&SAMPLES)
    }

    /// The mask of [`Urls`] over other strings, row `r` holding
    /// `samples[r % samples.len()]`.
    fn of(samples: &'static [&'static [u8]]) -> Self {
        let nrows = 128;
        let strings: Vec<Option<Vec<u8>>> = (0..nrows)
            .map(|row| (row % 11 != 1).then(|| samples[row % samples.len()].to_vec()))
            .collect();
        let selected: Vec<bool> = (0..nrows).map(|row| row < 64 || row % 7 != 3).collect();
        let long: Vec<bool> = (0..nrows).map(|row| row % 2 == 1).collect();
        let forms = Forms::new(&strings, &long, &selected);
        assert!(selected[COMPRESSED] && strings[COMPRESSED].is_some());
        let mut compressed = Strings(Vec::new());
        let mut values = forms.values.clone();
        values[COMPRESSED] = compressed.compressed();
        Urls {
            samples,
            strings,
            selected,
            forms,
            values,
            _compressed: compressed,
        }
    }

    fn datums(&self) -> DatumColumn {
        column(&self.values, &self.forms.isnull)
    }

    /// The second word's selected rows without `NULL`, the rows of them
    /// not in place in a form, and the strings of the others, each with
    /// its place in the word.
    fn second_word(&self, as_bytes: bool) -> (u64, u64, Vec<(usize, &[u8])>) {
        let (mut present, mut other, mut strings) = (0, 0, Vec::new());
        for place in 0..64 {
            let row = 64 + place;
            let Some(string) = self.strings[row].as_deref().filter(|_| self.selected[row]) else {
                continue;
            };
            present |= 1 << place;
            if row == COMPRESSED && !as_bytes {
                other |= 1 << place;
            } else {
                strings.push((place, string));
            }
        }
        (present, other, strings)
    }
}

/// Query 29's pattern by `\1`, or under Miri, which takes minutes to
/// compile it, one of a smaller automaton, over the second word of
/// [`Urls`], as [`found_and_written`] checks it. The memory reported is
/// the crate's.
#[test]
fn a_word_of_regexp_replace_found_and_written() {
    let pattern = q29();
    let replacement = r"\1";
    let urls = Urls::new();
    let (compiled, memory) = compile(pattern.as_bytes(), replacement.as_bytes());
    assert!(!compiled.0.is_null());
    let regex = Regex::new(pattern).unwrap();
    let replacement = Replacement::new(replacement);
    assert_eq!(
        memory,
        regex.memory_usage() + replacement.memory_usage() + value_size()
    );
    found_and_written(&urls, &compiled, &regex, &replacement);
}

/// The second word of `urls` in both forms found and written by
/// `compiled`: each result is that of `regex` and `replacement`, the
/// crate called directly, at its row's place in `ends`, the compressed
/// value is in `rest`, and the first word of the masks, the slots of the
/// other rows and the first word's strings are left alone.
fn found_and_written(urls: &Urls, compiled: &Compiled, regex: &Regex, replacement: &Replacement) {
    let (datums, bytes) = (urls.datums(), urls.forms.bytes());
    let rows = Rows::of(&urls.selected);
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let found = regexp_find(compiled, &column, &rows, 1, Regex::scratch_words(64));
        assert_eq!(found.code, Code::Ok, "{}", found.message);
        let (present, other, strings) = urls.second_word(as_bytes);
        let results: Vec<(usize, Vec<u8>)> = strings
            .iter()
            .map(|&(place, string)| (place, replaced(regex, replacement, string)))
            .collect();
        assert_eq!(found.non_nulls, [UNTOUCHED_MASK, present]);
        assert_eq!(found.rest, [UNTOUCHED_MASK, other], "bytes form {as_bytes}");
        assert_eq!(found.unfinished, [UNTOUCHED_MASK, 0]);
        let length: usize = results.iter().map(|(_, result)| result.len()).sum();
        assert_eq!(found.length, length);
        let answered = found.answered(&rows);
        assert_eq!(answered.words[1], present & !other);
        let (code, message, buffer, ends) =
            regexp_write(compiled, &column, &answered, 1, usize::MAX, length, length);
        assert_eq!(code, Code::Ok, "{message}");
        let mut start = 0;
        for (place, result) in &results {
            assert_eq!(
                &buffer[start..ends[*place]],
                &result[..],
                "row {}",
                64 + place
            );
            start = ends[*place];
        }
        assert_eq!(start, length);
        let written: Vec<usize> = results.iter().map(|&(place, _)| place).collect();
        for (place, &end) in ends.iter().enumerate() {
            assert!(
                written.contains(&place) || end == UNTOUCHED_END,
                "slot {place}"
            );
        }
    }
}

/// A pattern the crate refuses, a pattern and a replacement that are not
/// UTF-8: a null value and no memory, and the call succeeds; the free of
/// null does nothing.
#[test]
fn regexp_patterns_refused() {
    for (pattern, replacement) in [
        (&b"^*"[..], &b"x"[..]),
        (&b"(a)\\1"[..], &b""[..]),
        (&b"\xff"[..], &b"x"[..]),
        (&b"a"[..], &b"\xc3"[..]),
        (&b"a"[..], &[b'x'; 4_001][..]),
        (&[b'a'; 4_001][..], &b"x"[..]),
    ] {
        let (compiled, memory) = compile(pattern, replacement);
        assert!(compiled.0.is_null(), "{pattern:?} {replacement:?}");
        assert_eq!(memory, 0);
    }
    // A replacement of 4 000 bytes, the longest compiled.
    let (compiled, memory) = compile(b"a", &[b'x'; 4_000]);
    assert!(!compiled.0.is_null());
    assert!(memory > 4_000);
    // SAFETY: null is allowed.
    unsafe { tess_regex_free(ptr::null_mut()) };
}

/// A scratch area too short for the longest string in place, a buffer
/// shorter than the length found, a word past the mask and masks of
/// another row count fail the call, which writes nothing; a NULL row and a
/// row not selected need no room.
#[test]
fn regexp_with_too_little_room() {
    let long = "b".repeat(70);
    let strings = vec![
        Some(format!("a{long}c").into_bytes()),
        None,
        Some(b"abc".to_vec()),
        Some("x".repeat(200).into_bytes()),
    ];
    let selected = [true, true, true, false];
    let forms = Forms::new(&strings, &[false; 4], &selected);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&selected);
    let (compiled, _) = compile(b"b+", br"<\&>");
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        // The longest string in place has 72 bytes: two words.
        let short = regexp_find(&compiled, &column, &rows, 0, 1);
        assert_eq!(short.code, Code::InvalidArgument);
        assert!(short.message.contains("scratch"), "{}", short.message);
        assert_eq!(short.length, usize::MAX);
        for mask in [
            &short.non_nulls,
            &short.rest,
            &short.unfinished,
            &short.given_up,
        ] {
            assert_eq!(mask[..], [UNTOUCHED_MASK & 0b1111]);
        }
        let found = regexp_find(&compiled, &column, &rows, 0, 2);
        assert_eq!(found.code, Code::Ok, "{}", found.message);
        assert_eq!((found.non_nulls[0], found.rest[0]), (0b101, 0));
        assert_eq!(found.length, 74 + 5);
        let answered = found.answered(&rows);
        let write = |word, length, buffer_len| {
            regexp_write(
                &compiled,
                &column,
                &answered,
                word,
                usize::MAX,
                length,
                buffer_len,
            )
        };
        let (code, message, buffer, ends) = write(0, found.length, found.length - 1);
        assert_eq!(code, Code::InvalidArgument);
        assert!(message.contains("buffer"), "{message}");
        assert!(buffer.iter().all(|&byte| byte == 0xAA));
        assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
        let (code, message, buffer, ends) = write(0, found.length, found.length);
        assert_eq!(code, Code::Ok, "{message}");
        assert_eq!(&buffer[..ends[0]], format!("a<{long}>c").as_bytes());
        assert_eq!(&buffer[ends[0]..ends[2]], b"a<b>c");
        assert_eq!((ends[1], ends[3]), (UNTOUCHED_END, UNTOUCHED_END));
        // Word 1 of a mask of 4 rows.
        let past = regexp_find(&compiled, &column, &rows, 1, 2);
        assert_eq!(past.code, Code::InvalidArgument);
        assert_eq!(past.length, usize::MAX);
        let (code, _, _, ends) = write(1, found.length, found.length);
        assert_eq!(code, Code::InvalidArgument);
        assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
        // A null compiled value, what a refused pattern gives.
        let null = Compiled(ptr::null_mut());
        let nothing = regexp_find(&null, &column, &rows, 0, 2);
        assert_eq!(nothing.code, Code::InvalidArgument);
        assert_eq!(nothing.length, usize::MAX);
        assert_eq!(nothing.non_nulls, [UNTOUCHED_MASK & 0b1111]);
        let (code, _, buffer, ends) = regexp_write(
            &null,
            &column,
            &answered,
            0,
            usize::MAX,
            found.length,
            found.length,
        );
        assert_eq!(code, Code::InvalidArgument);
        assert!(buffer.iter().all(|&byte| byte == 0xAA));
        assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
    }
    // Result masks of 3 rows for a selection of 4.
    let column = arg_of(&datums, &bytes, true);
    let (mut non_nulls, mut rest) = ([0_u64], [0_u64]);
    let (mut unfinished, mut given_up) = ([0_u64], [0_u64]);
    let mut scratch = [0_u64; 2];
    let mut length = usize::MAX;
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, masks, scratch area and
    // status.
    let code = unsafe {
        tess_text_regexp_find(
            compiled.0,
            &column,
            &mask(4, &mut rows.words.clone()),
            0,
            scratch.as_mut_ptr(),
            scratch.len(),
            usize::MAX,
            &raw mut length,
            &mut mask(3, &mut non_nulls),
            &mut mask(3, &mut rest),
            &mut mask(3, &mut unfinished),
            &mut mask(3, &mut given_up),
            &raw mut status,
        )
    };
    assert_eq!(code, Code::InvalidArgument);
    assert_eq!(length, usize::MAX);
}

/// A pieces count before a match, which a failed call must keep.
const UNTOUCHED_PIECES: u32 = u32::MAX - 7;

/// What a filter or a match of a word gave: its code and message; the
/// mask a filter narrows, the selection, or the mask of the rows a match
/// matched, its first word [`UNTOUCHED_MASK`] before the call; `rest`,
/// `unfinished` and `given_up`, their first words the same; and of a match
/// the pieces and the bounds, [`UNTOUCHED_PIECES`] and [`UNTOUCHED_END`]
/// before the call.
struct Searched {
    code: Code,
    message: String,
    rows: Vec<u64>,
    rest: Vec<u64>,
    unfinished: Vec<u64>,
    given_up: Vec<u64>,
    pieces: u32,
    bounds: Vec<usize>,
}

/// `rest` before a call over the second word: every row set, its first
/// word [`UNTOUCHED_MASK`].
fn rest_before(rows: &Rows) -> Vec<u64> {
    let mut rest = rows.full();
    rest[0] &= UNTOUCHED_MASK;
    rest
}

/// `tess_text_regexp_filter` with no bound of its steps, as
/// [`regexp_filter_within`].
fn regexp_filter(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    negate: bool,
    scratch_words: usize,
    rest_rows: usize,
) -> Searched {
    regexp_filter_within(
        compiled,
        column,
        rows,
        word,
        negate,
        scratch_words,
        rest_rows,
        usize::MAX,
    )
}

/// `tess_text_regexp_filter` of word `word` of `rows`, `negate`, within
/// `budget` steps, with a scratch area of `scratch_words` words filled
/// with a value of no meaning, and masks of `rest_rows` rows for `rest`,
/// `unfinished` and `given_up`.
#[allow(clippy::too_many_arguments, reason = "the entry point's arguments")]
fn regexp_filter_within(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    negate: bool,
    scratch_words: usize,
    rest_rows: usize,
    budget: usize,
) -> Searched {
    let mut scratch = vec![u64::MAX; scratch_words];
    let mut selection = rows.words.clone();
    let (mut rest, mut unfinished) = (rest_before(rows), rest_before(rows));
    let mut given_up = rest_before(rows);
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, masks, scratch area and
    // status.
    let code = unsafe {
        tess_text_regexp_filter(
            compiled.0,
            column,
            negate,
            &mut mask(rows.nrows, &mut selection),
            word,
            scratch.as_mut_ptr(),
            scratch.len(),
            budget,
            &mut mask(rest_rows, &mut rest),
            &mut mask(rest_rows, &mut unfinished),
            &mut mask(rest_rows, &mut given_up),
            &raw mut status,
        )
    };
    Searched {
        code,
        message: status.message(),
        rows: selection,
        rest,
        unfinished,
        given_up,
        pieces: UNTOUCHED_PIECES,
        bounds: Vec::new(),
    }
}

/// `tess_text_regexp_match` with no bound of its steps, as
/// [`regexp_match_within`].
fn regexp_match(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    scratch_words: usize,
    bounds_len: usize,
    mask_rows: usize,
) -> Searched {
    regexp_match_within(
        compiled,
        column,
        rows,
        word,
        scratch_words,
        bounds_len,
        mask_rows,
        usize::MAX,
    )
}

/// `tess_text_regexp_match` of word `word` of `rows` within `budget`
/// steps, with a scratch area of `scratch_words` words, `bounds_len` slots
/// of bounds, and masks of `mask_rows` rows for `matched`, `rest`,
/// `unfinished` and `given_up`.
#[allow(clippy::too_many_arguments, reason = "the entry point's arguments")]
fn regexp_match_within(
    compiled: &Compiled,
    column: &TextArg,
    rows: &Rows,
    word: u32,
    scratch_words: usize,
    bounds_len: usize,
    mask_rows: usize,
    budget: usize,
) -> Searched {
    let mut scratch = vec![u64::MAX; scratch_words];
    let mut bounds = vec![UNTOUCHED_END; bounds_len];
    let mut pieces = UNTOUCHED_PIECES;
    let (mut matched, mut rest) = (rest_before(rows), rest_before(rows));
    let (mut unfinished, mut given_up) = (rest_before(rows), rest_before(rows));
    let mut status = Status::new();
    // SAFETY: a compiled value, local arguments, masks, scratch area,
    // slots and status.
    let code = unsafe {
        tess_text_regexp_match(
            compiled.0,
            column,
            &mask(rows.nrows, &mut rows.words.clone()),
            word,
            scratch.as_mut_ptr(),
            scratch.len(),
            budget,
            bounds.as_mut_ptr(),
            bounds.len(),
            &raw mut pieces,
            &mut mask(mask_rows, &mut matched),
            &mut mask(mask_rows, &mut rest),
            &mut mask(mask_rows, &mut unfinished),
            &mut mask(mask_rows, &mut given_up),
            &raw mut status,
        )
    };
    Searched {
        code,
        message: status.message(),
        rows: matched,
        rest,
        unfinished,
        given_up,
        pieces,
        bounds,
    }
}

/// The bounds of the pieces of a match of each of `samples` by the crate
/// called directly, once a string, as Miri is slow: the match for a
/// pattern without groups, else each group's; none without a match.
fn pieces_of(regex: &Regex, samples: &[&[u8]]) -> Vec<Option<Vec<(usize, usize)>>> {
    let mut scratch = [0; Regex::scratch_words(64)];
    samples
        .iter()
        .map(|string| {
            let answer = regex.find(string, &mut scratch, &mut { u64::MAX }).unwrap();
            answer.matched().unwrap().then(|| {
                let first = usize::from(regex.groups() > 0);
                (first..=regex.groups())
                    .map(|index| {
                        let range = answer.get(index).unwrap();
                        (range.start, range.end)
                    })
                    .collect()
            })
        })
        .collect()
}

/// The answer of [`pieces_of`] for one of the samples of `urls`.
fn answer_of<'a>(
    answers: &'a [Option<Vec<(usize, usize)>>],
    urls: &Urls,
    string: &[u8],
) -> &'a Option<Vec<(usize, usize)>> {
    &answers[urls
        .samples
        .iter()
        .position(|&sample| sample == string)
        .unwrap()]
}

/// Over the second word of [`Urls`] in both forms: Q29's pattern and
/// `^https?://(www\.)?[a-z]+`, whose quantified group only a filter
/// takes, compiled for a filter, filtered and filtered negated, as
/// [`filtered`] checks them; and Q29's pattern, one of three groups and
/// one without groups, compiled with an empty replacement, matched, as
/// [`matched`] checks them. Under Miri, which takes minutes to compile
/// Q29's pattern, one of a smaller automaton stands for it. The memory
/// reported is the crate's.
#[test]
fn a_word_filtered_and_matched() {
    let urls = Urls::new();
    let empty = Replacement::new("").memory_usage() + value_size();
    for pattern in [q29(), r"^https?://(www\.)?[a-z]+"] {
        let (compiled, memory) = compile_filter(pattern.as_bytes());
        assert!(!compiled.0.is_null(), "{pattern}");
        let regex = Regex::new_without_groups(pattern).unwrap();
        assert_eq!(memory, regex.memory_usage() + empty);
        let answers = pieces_of(&regex, urls.samples);
        let matches: Vec<bool> = answers.iter().map(Option::is_some).collect();
        filtered(&urls, &compiled, &matches, pattern);
    }
    // Three groups, the last empty for some strings; `(.*)$` or `([^/]*)`
    // in its place would take Miri more than a minute to compile.
    for pattern in [q29(), r"^([a-z]+)://([a-z.]+)/([a-z]*)", r"[a-z]+\.[a-z]+"] {
        let (compiled, memory) = compile(pattern.as_bytes(), b"");
        assert!(!compiled.0.is_null(), "{pattern}");
        let regex = Regex::new(pattern).unwrap();
        assert_eq!(memory, regex.memory_usage() + empty);
        matched(&urls, &compiled, &regex, pattern);
    }
}

/// The second word of `urls` in both forms filtered by `compiled`, a
/// filter of `pattern`, and filtered negated: a filter keeps the rows
/// whose sample `matches` marks, some but not all, or, negated, the
/// others; the compressed value is in `rest`, and the first words of the
/// masks are left alone.
fn filtered(urls: &Urls, compiled: &Compiled, matches: &[bool], pattern: &str) {
    let (datums, bytes) = (urls.datums(), urls.forms.bytes());
    let rows = Rows::of(&urls.selected);
    let sample = |string| urls.samples.iter().position(|&sample| sample == string);
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let (present, other, strings) = urls.second_word(as_bytes);
        let matching = strings
            .iter()
            .filter(|&&(_, string)| matches[sample(string).unwrap()])
            .fold(0_u64, |rows, (place, _)| rows | 1 << place);
        assert!(matching != 0 && matching != present & !other, "{pattern}");
        for negate in [false, true] {
            let kept = if negate {
                present & !other & !matching
            } else {
                matching
            };
            let filtered = regexp_filter(compiled, &column, &rows, 1, negate, 2, 128);
            assert_eq!(filtered.code, Code::Ok, "{}", filtered.message);
            assert_eq!(filtered.rows, [rows.words[0], kept], "{pattern} {negate}");
            assert_eq!(
                filtered.rest,
                [UNTOUCHED_MASK, other],
                "bytes form {as_bytes}"
            );
        }
    }
}

/// The second word of `urls` in both forms matched by `compiled`, of
/// `pattern` with an empty replacement, into bounds of 32 pieces as the C
/// step gives: the rows that match, the pieces, and the bounds of
/// `regex`, the crate called directly, at the slots the spec draws,
/// `2 * (p * i + k)` and the next; the compressed value is in `rest`, and
/// the first words of the masks and every other slot are left alone.
fn matched(urls: &Urls, compiled: &Compiled, regex: &Regex, pattern: &str) {
    let (datums, bytes) = (urls.datums(), urls.forms.bytes());
    let rows = Rows::of(&urls.selected);
    let pieces = regex.groups().max(1);
    let answers = pieces_of(regex, urls.samples);
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let (_, other, strings) = urls.second_word(as_bytes);
        let matched = regexp_match(compiled, &column, &rows, 1, 2, 128 * 32, 128);
        assert_eq!(matched.code, Code::Ok, "{}", matched.message);
        assert_eq!(matched.pieces as usize, pieces);
        assert_eq!(
            matched.rest,
            [UNTOUCHED_MASK, other],
            "bytes form {as_bytes}"
        );
        let mut expected = vec![UNTOUCHED_END; 128 * 32];
        let mut matching = 0_u64;
        for (place, string) in strings {
            let Some(bounds) = answer_of(&answers, urls, string) else {
                continue;
            };
            matching |= 1 << place;
            for (piece, &(start, end)) in bounds.iter().enumerate() {
                expected[2 * (pieces * place + piece)] = start;
                expected[2 * (pieces * place + piece) + 1] = end;
            }
        }
        assert!(matching != 0, "{pattern}");
        assert_eq!(matched.rows, [UNTOUCHED_MASK, matching], "{pattern}");
        assert_eq!(matched.bounds, expected, "{pattern}");
    }
}

/// A scratch area too short for the longest string in place, an array of
/// bounds too short for the pattern's pieces, a word past the mask, a null
/// compiled value and masks of another row count fail a filter and a
/// match, which write nothing; a NULL row and a row not selected need no
/// room, and an array of `128 * p` slots is enough.
#[test]
fn regexp_filter_and_match_with_too_little_room() {
    let long = "b".repeat(70);
    let strings = vec![
        Some(format!("a{long}c").into_bytes()),
        None,
        Some(b"abc".to_vec()),
        Some("x".repeat(200).into_bytes()),
    ];
    let selected = [true, true, true, false];
    let forms = Forms::new(&strings, &[false; 4], &selected);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&selected);
    let (filter, _) = compile_filter(b"(b)+c");
    let (pieces, _) = compile(b"(b+)(c)", b"");
    let null = Compiled(ptr::null_mut());
    let rest = [UNTOUCHED_MASK & 0b1111];
    let nothing = vec![UNTOUCHED_END; 256];
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        // The longest string in place has 72 bytes: two words.
        for (compiled, word, scratch, mask_rows, what) in [
            (&filter, 0, 1, 4, "scratch"),
            (&filter, 1, 2, 4, "past"),
            (&null, 0, 2, 4, "null"),
            (&filter, 0, 2, 3, "row counts"),
        ] {
            for negate in [false, true] {
                let failed =
                    regexp_filter(compiled, &column, &rows, word, negate, scratch, mask_rows);
                assert_eq!(failed.code, Code::InvalidArgument, "{what}");
                assert!(failed.message.contains(what), "{}", failed.message);
                assert_eq!(
                    (&failed.rows[..], &failed.rest[..]),
                    (&rows.words[..], &rest[..])
                );
                assert_eq!(
                    (&failed.unfinished[..], &failed.given_up[..]),
                    (&rest[..], &rest[..])
                );
            }
        }
        let filtered = regexp_filter(&filter, &column, &rows, 0, false, 2, 4);
        assert_eq!(filtered.code, Code::Ok, "{}", filtered.message);
        assert_eq!((filtered.rows[0], filtered.rest[0]), (0b101, 0));
        let negated = regexp_filter(&filter, &column, &rows, 0, true, 2, 4);
        assert_eq!((negated.rows[0], negated.rest[0]), (0, 0));
        for (compiled, word, scratch, bounds, mask_rows, what) in [
            (&pieces, 0, 1, 256, 4, "scratch"),
            (&pieces, 0, 2, 255, 4, "bounds"),
            (&pieces, 1, 2, 256, 4, "past"),
            (&null, 0, 2, 256, 4, "null"),
            (&pieces, 0, 2, 256, 3, "row counts"),
        ] {
            let failed = regexp_match(compiled, &column, &rows, word, scratch, bounds, mask_rows);
            assert_eq!(failed.code, Code::InvalidArgument, "{what}");
            assert!(failed.message.contains(what), "{}", failed.message);
            assert_eq!((&failed.rows[..], &failed.rest[..]), (&rest[..], &rest[..]));
            assert_eq!(
                (&failed.unfinished[..], &failed.given_up[..]),
                (&rest[..], &rest[..])
            );
            assert_eq!(failed.pieces, UNTOUCHED_PIECES);
            assert_eq!(failed.bounds, nothing[..bounds]);
        }
        let matched = regexp_match(&pieces, &column, &rows, 0, 2, 256, 4);
        assert_eq!(matched.code, Code::Ok, "{}", matched.message);
        assert_eq!(
            (matched.rows[0], matched.rest[0], matched.pieces),
            (0b101, 0, 2)
        );
        let mut expected = nothing.clone();
        expected[..4].copy_from_slice(&[1, 71, 71, 72]);
        expected[8..12].copy_from_slice(&[1, 2, 2, 3]);
        assert_eq!(matched.bounds, expected);
    }
}

/// A back reference, a pattern that is not UTF-8 and one past 4 000
/// bytes, compiled for a filter: a null value and no memory, and the call
/// succeeds. A group that captures under `|` is refused by
/// `tess_regex_compile` and taken for a filter.
#[test]
fn regexp_filter_patterns_refused() {
    for pattern in [&br"(a)\1"[..], &b"a\xff"[..], &[b'a'; 4_001][..]] {
        let (compiled, memory) = compile_filter(pattern);
        assert!(compiled.0.is_null(), "{pattern:?}");
        assert_eq!(memory, 0);
    }
    let (compiled, memory) = compile(b"(a)|b", b"");
    assert!(compiled.0.is_null() && memory == 0);
    let (compiled, memory) = compile_filter(b"(a)|b");
    assert!(!compiled.0.is_null() && memory > 0);
}

/// The rows of a table of cases, as `Cases` takes them: those of `C`,
/// where an ASCII letter has two cases and `É`, `é`, `İ` and `ı` are
/// their own cases alone; or, `turkish`, those with `é` paired with `É`,
/// and `i` with `İ` and `I` with `ı`, as a Turkish collation pairs them.
fn case_table(turkish: bool) -> Vec<(char, char, char)> {
    let ascii = ('\0'..='\u{7f}').map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()));
    let beyond = if turkish {
        [
            ('É', 'é', 'É'),
            ('é', 'é', 'É'),
            ('İ', 'i', 'İ'),
            ('ı', 'ı', 'I'),
        ]
    } else {
        ['É', 'é', 'İ', 'ı'].map(|c| (c, c, c))
    };
    let mut rows: Vec<_> = ascii.chain(beyond).collect();
    if turkish {
        rows[usize::from(b'I')] = ('I', 'ı', 'I');
        rows[usize::from(b'i')] = ('i', 'i', 'İ');
    }
    rows
}

/// The rows of a table of cases as C lays them out, three `uint32` a row.
fn c_rows(rows: &[(char, char, char)]) -> Vec<[u32; 3]> {
    rows.iter()
        .map(|&(c, lower, upper)| [c, lower, upper].map(u32::from))
        .collect()
}

/// A description of a collation over `rows`, as C fills it.
fn collation(rows: &[[u32; 3]]) -> RegexCollation {
    RegexCollation {
        struct_size: size_of::<RegexCollation>(),
        cases: rows.as_ptr(),
        ncases: rows.len(),
        classes: ptr::null(),
        nclasses: 0,
        given: 0,
    }
}

/// Addresses of both cases, a word's rows holding them as [`Urls`] holds
/// its own: an `I` and no `i`, an `é`, none, an `İ`, an `É`, and an `i`.
const CASES: [&[u8]; 6] = [
    b"HTTP://WWW.Example.COM/I",
    "https://caf\u{e9}.fr/".as_bytes(),
    b"",
    "Https://\u{130}stanbul.tr/".as_bytes(),
    "ftp://x/\u{c9}".as_bytes(),
    b"http://web.ru/i",
];

/// With the flag, by the table of `C` and by a Turkish one, over the
/// second word of [`Urls`] of [`CASES`] in both forms: Q29's pattern in
/// capitals by `\1` found and written, and matched with an empty
/// replacement, each answer that of the crate compiled by the same table
/// without regard to case, as [`found_and_written`] and [`matched`] check
/// it, and the memory reported the crate's; and
/// `^HTTPS?://(WWW\.)?[A-Z]+`, `É` and `i` compiled for a filter,
/// filtered and filtered negated, as [`filtered`] checks it, the samples
/// kept those the crate keeps by each table, which differ for `É` and
/// `i`. Under Miri a smaller Q29 stands for it, as above, and the table of
/// `C` reads `É` and `i` alone.
#[test]
fn a_word_without_regard_to_case() {
    let urls = Urls::of(&CASES);
    let q29 = q29().to_ascii_uppercase();
    let replacement = Replacement::new(r"\1");
    let empty = Replacement::new("").memory_usage() + value_size();
    // The samples each filter keeps, by the table of `C` and the Turkish:
    // the crate's answers, as Miri takes half a minute to compile some.
    let kept: [(&str, [&[usize]; 2]); 3] = [
        (r"^HTTPS?://(WWW\.)?[A-Z]+", [&[0, 1, 5], &[0, 1, 5]]),
        ("É", [&[4], &[1, 4]]),
        ("i", [&[0, 5], &[3, 5]]),
    ];
    for (turkish, table) in [false, true].map(|turkish| (turkish, case_table(turkish))) {
        let rows = c_rows(&table);
        let collation = collation(&rows);
        let flag = REGEX_CASE_INSENSITIVE;
        // Under Miri, which takes minutes over all of it, the table of `C`
        // reads only the filters whose samples differ by the table; the
        // Turkish one reads all.
        let all = turkish || !cfg!(miri);
        for (pattern, [c, turkish_kept]) in kept {
            let kept = if turkish { turkish_kept } else { c };
            if !all && c == turkish_kept {
                continue;
            }
            let matches: Vec<bool> = (0..CASES.len()).map(|at| kept.contains(&at)).collect();
            let (compiled, _) = compile_as(pattern.as_bytes(), None, flag, &collation);
            filtered(&urls, &compiled, &matches, pattern);
        }
        if !all {
            continue;
        }
        let options = Options::new().case_insensitive(Cases::new(&table).unwrap());
        let regex = Regex::with_options(&q29, options).unwrap();
        // Read with regard to case, `http` would not match `HTTP`; Miri's
        // pattern leaves the path after its match.
        assert!(replaced(&regex, &replacement, CASES[5]).starts_with(b"web.ru"));
        let (compiled, memory) = compile_as(q29.as_bytes(), Some(br"\1"), flag, &collation);
        assert!(!compiled.0.is_null());
        let held = regex.memory_usage() + value_size();
        assert_eq!(memory, held + replacement.memory_usage());
        found_and_written(&urls, &compiled, &regex, &replacement);
        let (compiled, memory) = compile_as(q29.as_bytes(), Some(b""), flag, &collation);
        assert_eq!(memory, regex.memory_usage() + empty);
        matched(&urls, &compiled, &regex, &q29);
    }
}

/// A bit of the flags other than the three defined; with the bit, no
/// description, one not aligned, one too short, also a lone size, whose
/// fields after it a read would show under Miri, a count past the most
/// over a table of the most, which a read of a row past it would show, a
/// count of one with no table, a table not aligned, one out of order and
/// one that holds a surrogate or a value past Unicode: each fails the
/// call, compiling and for a filter, with a status, and the places of the
/// value and the memory are left as they were; nothing is allocated past
/// the call, as Miri's check of leaks shows. Faults two at a time fail
/// on the one checked first: the flag before the description, the size
/// before the count, the count before the table, a value before the
/// order. With the bit, a table that lacks a
/// character of the pattern, and a null one of no rows: refused, a null
/// value and no memory, and the call succeeds. A table of the most rows
/// is taken, and without the bit a description that cannot be read is
/// not read.
#[test]
fn a_flag_or_a_table_refused() {
    let flag = REGEX_CASE_INSENSITIVE;
    let rows = c_rows(&case_table(false));
    let ascii = collation(&rows);
    let most: Vec<[u32; 3]> = (0..REGEX_CASES_MAX as u32).map(|c| [c; 3]).collect();
    let past = RegexCollation {
        ncases: REGEX_CASES_MAX + 1,
        ..collation(&most[..REGEX_CASES_MAX])
    };
    let short = RegexCollation {
        struct_size: RegexCollation::MIN_SIZE - 1,
        ..collation(&rows)
    };
    let no_table = RegexCollation {
        cases: ptr::null(),
        ncases: 1,
        ..collation(&rows)
    };
    let short_past = RegexCollation {
        struct_size: RegexCollation::MIN_SIZE - 1,
        ..past
    };
    let past_no_table = RegexCollation {
        cases: ptr::null(),
        ..past
    };
    // A table one byte past its rows' start, read nowhere.
    let skewed_table = RegexCollation {
        cases: rows.as_ptr().cast::<u8>().wrapping_add(1).cast(),
        ncases: rows.len() - 1,
        ..collation(&rows)
    };
    // A description four bytes into words, and one of a size alone.
    let words = [0_u64; 4];
    let skewed = words.as_ptr().cast::<u8>().wrapping_add(4).cast();
    let size_alone = 8_usize;
    let mut disorder = rows.clone();
    disorder.swap(65, 66);
    let mut surrogate = rows.clone();
    surrogate[97][2] = 0xD800;
    let mut beyond = rows.clone();
    beyond[127][0] = 0x11_0000;
    let mut both = surrogate.clone();
    both.swap(65, 66);
    let (disorder, surrogate, beyond, both) = (
        collation(&disorder),
        collation(&surrogate),
        collation(&beyond),
        collation(&both),
    );
    // A dangling pointer, misaligned for the description.
    let unread = ptr::without_provenance::<RegexCollation>(1);
    for (flags, collation, what) in [
        (0x8, &raw const ascii, "unknown flag"),
        (flag | 0x8000_0000, &raw const ascii, "unknown flag"),
        (0x8, ptr::null(), "unknown flag"),
        (0x8, unread, "unknown flag"),
        (flag, ptr::null(), "null description"),
        (flag, skewed, "description of a collation not aligned"),
        (flag, &raw const short, "smaller"),
        (flag, (&raw const size_alone).cast(), "smaller"),
        (flag, &raw const short_past, "smaller"),
        (flag, &raw const past, "4129 cases"),
        (flag, &raw const past_no_table, "4129 cases"),
        (flag, &raw const no_table, "null table"),
        (flag, &raw const skewed_table, "table of cases not aligned"),
        (flag, &raw const disorder, "out of order"),
        (flag, &raw const surrogate, "not a character"),
        (flag, &raw const beyond, "not a character"),
        (flag, &raw const both, "not a character"),
    ] {
        for replacement in [Some(&b"x"[..]), None] {
            let (mut regex, mut memory) = (ptr::dangling_mut(), usize::MAX - 7);
            let (code, message) =
                compile_call(b"a", replacement, flags, collation, &mut regex, &mut memory);
            assert_eq!(code, Code::InvalidArgument, "{what}");
            assert!(message.contains(what), "{message}");
            assert_eq!((regex, memory), (ptr::dangling_mut(), usize::MAX - 7));
        }
    }
    let most = collation(&most);
    let none = RegexCollation {
        cases: ptr::null(),
        ..collation(&[])
    };
    // Miri takes most of a minute to compile by 4 128 rows; the count
    // past them, the read it watches, is checked above.
    let most = if cfg!(miri) {
        None
    } else {
        Some(&raw const most)
    };
    for replacement in [Some(&b"x"[..]), None] {
        for (pattern, flags, collation, taken) in [
            ("ß", flag, Some(&raw const ascii), false),
            ("a", flag, most, true),
            ("a", flag, Some(&raw const none), false),
            ("a", 0, Some(unread), true),
        ] {
            let Some(collation) = collation else {
                continue;
            };
            let (compiled, memory) = compile_as(pattern.as_bytes(), replacement, flags, collation);
            assert_eq!(!compiled.0.is_null(), taken, "{pattern}");
            assert_eq!(memory > 0, taken, "{pattern}");
        }
    }
}

/// The classes of a row of a table of classes by their codes, 0,
/// `TESS_REGEX_CLASS_ALNUM`, to 8, `TESS_REGEX_CLASS_UPPER`, as the spec
/// of regexp-functions numbers them.
const CLASS_CODES: [Class; 9] = [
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

/// The ranges of each class by its code: those of `C`, of ASCII alone,
/// or, `wide`, with `é` a lower case letter, `٣` a digit and U+00A0 a
/// space besides, as a collation of Unicode holds them.
fn class_ranges(wide: bool) -> [Vec<(char, char)>; 9] {
    let ascii: [fn(&char) -> bool; 9] = [
        char::is_ascii_alphanumeric,
        char::is_ascii_alphabetic,
        char::is_ascii_digit,
        char::is_ascii_graphic,
        char::is_ascii_lowercase,
        |&c| c.is_ascii_graphic() || c == ' ',
        char::is_ascii_punctuation,
        |&c| matches!(c, '\t'..='\r' | ' '),
        char::is_ascii_uppercase,
    ];
    let beyond: [&[char]; 9] = [
        &['é', '٣'],
        &['é'],
        &['٣'],
        &['é', '٣'],
        &['é'],
        &['\u{a0}', 'é', '٣'],
        &[],
        &['\u{a0}'],
        &[],
    ];
    std::array::from_fn(|code| {
        let wide = beyond[code].iter().copied().filter(|_| wide);
        ('\u{1}'..='\u{7f}').filter(ascii[code]).chain(wide).fold(
            Vec::new(),
            |mut ranges: Vec<(char, char)>, c| {
                match ranges.last_mut() {
                    Some((_, last)) if u32::from(*last) + 1 == u32::from(c) => *last = c,
                    _ => ranges.push((c, c)),
                }
                ranges
            },
        )
    })
}

/// The rows of a table of classes of `ranges` as C lays them out, a
/// class, the first and the last character of a range, three `uint32` a
/// row.
fn class_rows(ranges: &[Vec<(char, char)>; 9]) -> Vec<[u32; 3]> {
    (0_u32..)
        .zip(ranges)
        .flat_map(|(code, ranges)| {
            ranges
                .iter()
                .map(move |&(first, last)| [code, first.into(), last.into()])
        })
        .collect()
}

/// The crate's classes of `ranges`, the nine given.
fn crate_classes(ranges: &[Vec<(char, char)>; 9]) -> Classes<'_> {
    CLASS_CODES
        .into_iter()
        .zip(ranges)
        .fold(Classes::new(), |classes, (class, ranges)| {
            classes.with(class, ranges).unwrap()
        })
}

/// A description of a collation over the rows of cases `cases` and the
/// rows of classes `rows`, the nine classes given, as C fills it.
fn with_classes(cases: &[[u32; 3]], rows: &[[u32; 3]]) -> RegexCollation {
    RegexCollation {
        classes: rows.as_ptr(),
        nclasses: rows.len(),
        given: 0x1ff,
        ..collation(cases)
    }
}

/// A description of a collation in an allocation of `size` bytes alone,
/// fewer than its whole, the first `size` bytes of another, so that Miri
/// sees any read past them; freed on drop.
struct Allocated {
    bytes: NonNull<u8>,
    layout: Layout,
}

impl Allocated {
    fn new(description: &RegexCollation, size: usize) -> Allocated {
        assert!(size <= size_of::<RegexCollation>());
        let layout = Layout::from_size_align(size, align_of::<RegexCollation>()).unwrap();
        // SAFETY: a layout of more than 0 bytes.
        let bytes = NonNull::new(unsafe { alloc(layout) }).unwrap();
        // SAFETY: both hold at least `size` bytes, and do not overlap.
        unsafe {
            ptr::copy_nonoverlapping(
                ptr::from_ref(description).cast::<u8>(),
                bytes.as_ptr(),
                size,
            );
        }
        Allocated { bytes, layout }
    }

    fn get(&self) -> *const RegexCollation {
        self.bytes.as_ptr().cast()
    }
}

impl Drop for Allocated {
    fn drop(&mut self) {
        // SAFETY: allocated by `new` with this layout, freed once.
        unsafe { dealloc(self.bytes.as_ptr(), self.layout) };
    }
}

/// Addresses and words a word's rows hold as [`Urls`] holds its own: one
/// of ASCII with a digit; one with an `é` and a space; none; one with a
/// `٣` and a no-break space; one in capitals with digits; and digits after
/// a sign.
const CLASSY: [&[u8]; 6] = [
    b"http://www.example.com/a1",
    "https://caf\u{e9}.fr/x y".as_bytes(),
    b"",
    "ftp://\u{663}\u{a0}z/".as_bytes(),
    b"HTTP://X.ORG/2024",
    b"#42",
];

/// With the bit, by the classes of `C` and by those that hold `é`, `٣`
/// and U+00A0 too, each in a description of its size through `given`,
/// which says so and is allocated to it alone, and in one of its whole
/// size, over the second word of [`Urls`] of [`CLASSY`] in both forms:
/// `\d+`, `[\w.-]+`, `^(\w+)://([^/]+)/` and, with the flag of case too,
/// `([[:upper:]]+)` found and written by `\2`, and matched with an empty
/// replacement, each answer that of the crate compiled by the same
/// classes, as [`found_and_written`] and [`matched`] check it, and the
/// memory reported the crate's; and `\s` and `[[:upper:]]`, and with the
/// flag of case too `[[:upper:]]`, compiled for a filter, filtered and
/// filtered negated, as [`filtered`] checks it, the samples kept those the
/// crate keeps, which differ by the classes for `\s`, and for
/// `[[:upper:]]` those with a capital, or with the flag of case a letter
/// of either case. Under Miri, which takes minutes to compile each pattern
/// with classes, the classes of `C` in the description of 44 bytes alone,
/// read with the bit by `\d+` found and written, and with both bits by
/// `[[:upper:]]` filtered.
#[test]
fn a_word_with_classes() {
    let urls = Urls::of(&CLASSY);
    let replacement = Replacement::new(r"\2");
    let empty = Replacement::new("").memory_usage() + value_size();
    let case_rows = case_table(false);
    let cases = c_rows(&case_rows);
    let letters = [true, true, false, true, true, false];
    let capitals = [false, false, false, false, true, false];
    let both = REGEX_CLASSES | REGEX_CASE_INSENSITIVE;
    for wide in [false, true] {
        let ranges = class_ranges(wide);
        let rows = class_rows(&ranges);
        let whole = with_classes(&cases, &rows);
        let exact = Allocated::new(
            &RegexCollation {
                struct_size: RegexCollation::CLASSES_SIZE,
                ..whole
            },
            RegexCollation::CLASSES_SIZE,
        );
        let classes = Options::new().classes(crate_classes(&ranges));
        let folded = classes.case_insensitive(Cases::new(&case_rows).unwrap());
        let spaces = [false, true, false, wide, false, false];
        for (exact, collation) in [(true, exact.get()), (false, &raw const whole)] {
            if cfg!(miri) && (wide || !exact) {
                continue;
            }
            for (pattern, flags, options, miri) in [
                (r"\d+", REGEX_CLASSES, classes, true),
                (r"[\w.-]+", REGEX_CLASSES, classes, false),
                (r"^(\w+)://([^/]+)/", REGEX_CLASSES, classes, false),
                ("([[:upper:]]+)", both, folded, false),
            ] {
                if cfg!(miri) && !miri {
                    continue;
                }
                let regex = Regex::with_options(pattern, options).unwrap();
                let bytes = pattern.as_bytes();
                let (compiled, memory) = compile_as(bytes, Some(br"\2"), flags, collation);
                let held = regex.memory_usage() + value_size();
                assert_eq!(memory, held + replacement.memory_usage(), "{pattern}");
                found_and_written(&urls, &compiled, &regex, &replacement);
                if cfg!(miri) {
                    continue;
                }
                let (compiled, memory) = compile_as(bytes, Some(b""), flags, collation);
                assert_eq!(memory, regex.memory_usage() + empty, "{pattern}");
                matched(&urls, &compiled, &regex, pattern);
            }
            for (pattern, flags, options, kept, miri) in [
                (r"\s", REGEX_CLASSES, classes, spaces, false),
                ("[[:upper:]]", REGEX_CLASSES, classes, capitals, false),
                ("[[:upper:]]", both, folded, letters, true),
            ] {
                if cfg!(miri) && !miri {
                    continue;
                }
                let regex = Regex::with_options(pattern, options.without_groups(true)).unwrap();
                let (compiled, memory) = compile_as(pattern.as_bytes(), None, flags, collation);
                assert_eq!(memory, regex.memory_usage() + empty, "{pattern}");
                let matches: Vec<bool> = pieces_of(&regex, urls.samples)
                    .iter()
                    .map(Option::is_some)
                    .collect();
                assert_eq!(matches, kept, "{pattern}");
                filtered(&urls, &compiled, &matches, pattern);
            }
        }
    }
}

/// With the bit, also with the flag of case, compiling and for a filter:
/// no description, one of the size before the classes allocated to it
/// alone, whose fields after it a read would show under Miri, one a byte
/// short of `given`, a bit of `given` past the nine classes, a count past
/// the most over a table of the most, which a read of a row past it would
/// show, a count of one with no table, a table not aligned to 4 bytes,
/// rows of the classes 9, 32 and `UINT32_MAX`, which a shift by them
/// would show in a build with checks of overflow, a row of a class
/// `given` does not hold, a row whose first character is after its last,
/// rows that hold a surrogate or a value past Unicode, rows out of order
/// by their class and by their first character, and two ranges of a class
/// that overlap: each fails the call with a status, and the places of the
/// value and the memory are left as they were; nothing is allocated past
/// the call, as Miri's check of leaks shows. Faults two at a time fail on
/// the one checked first: the size before `given`, `given` before the
/// count, the count before the table, a row's class before its range, a
/// range before the order; and with the flag of case, a case's value and
/// the count of cases before `given` and a class row, a class row before
/// the order of cases, and the order of cases before that of classes.
/// With the bit of `alnum` over ASCII alone too: `given` without `alnum`,
/// before the rows, though its rows are there, and a row of `alnum` past
/// U+007F fail the call, and so does that bit without the bit of classes,
/// also with the flag of case, and with no description, failing by the
/// bit before the description is read. With the bit, a table that does not give a
/// class the pattern names: refused, a null value and no memory, and the
/// call succeeds; a table of no rows, null, with the nine given, and one
/// of the most rows are taken. With both bits, `\w+`, which reads `alnum`
/// past ASCII, is refused, and `\yx\y` and `\y\d+`, whose `digit` is
/// whole, taken.
#[test]
fn classes_refused() {
    let flag = REGEX_CLASSES;
    let ranges = class_ranges(false);
    let rows = class_rows(&ranges);
    let c = with_classes(&[], &rows);
    let short = Allocated::new(
        &RegexCollation {
            struct_size: RegexCollation::MIN_SIZE,
            ..with_classes(&[], &rows)
        },
        RegexCollation::MIN_SIZE,
    );
    let below = RegexCollation {
        struct_size: RegexCollation::CLASSES_SIZE - 1,
        ..with_classes(&[], &rows)
    };
    let given = |given| RegexCollation {
        given,
        ..with_classes(&[], &rows)
    };
    let tenth = given(0x3ff);
    let top = given(0x8000_01ff);
    let most = vec![[0_u32; 3]; REGEX_CLASS_ROWS_MAX];
    let past = RegexCollation {
        nclasses: REGEX_CLASS_ROWS_MAX + 1,
        ..with_classes(&[], &most)
    };
    let below_tenth = RegexCollation {
        given: 0x3ff,
        ..below
    };
    let tenth_past = RegexCollation {
        given: 0x3ff,
        ..with_classes(&[], &most)
    };
    let tenth_past = RegexCollation {
        nclasses: REGEX_CLASS_ROWS_MAX + 1,
        ..tenth_past
    };
    let no_table = RegexCollation {
        classes: ptr::null(),
        nclasses: 1,
        ..with_classes(&[], &rows)
    };
    let past_no_table = RegexCollation {
        classes: ptr::null(),
        ..past
    };
    // A table one byte past its rows' start, read nowhere.
    let skewed = RegexCollation {
        classes: rows.as_ptr().cast::<u8>().wrapping_add(1).cast(),
        nclasses: rows.len() - 1,
        ..with_classes(&[], &rows)
    };
    // Rows 0 to 2 are `alnum`, `0` to `9`, `A` to `Z` and `a` to `z`;
    // rows 3 and 4 `alpha`; row 5 `digit`, `0` to `9`.
    assert_eq!(rows[5], [2, 0x30, 0x39]);
    let changed = |row: usize, values: [u32; 3]| {
        let mut changed = rows.clone();
        changed[row] = values;
        changed
    };
    let ninth = changed(5, [9, 0x30, 0x39]);
    let past_32 = changed(5, [32, 0x30, 0x39]);
    let most_class = changed(5, [u32::MAX, 0x30, 0x39]);
    let reversed = changed(5, [2, 0x39, 0x30]);
    let surrogate = changed(5, [2, 0xD800, 0xD800]);
    let beyond = changed(5, [2, 0x30, 0x11_0000]);
    let overlap = changed(1, [0, 0x39, 0x5A]);
    let mut disorder = rows.clone();
    disorder.swap(2, 3);
    let mut unsorted = rows.clone();
    unsorted.swap(0, 1);
    let class_and_range = changed(5, [9, 0xD800, 0xD800]);
    let mut range_and_order = surrogate.clone();
    range_and_order.swap(0, 1);
    let tables = [
        ninth,
        past_32,
        most_class,
        reversed,
        surrogate,
        beyond,
        overlap,
        disorder,
        unsorted,
        class_and_range,
        range_and_order,
    ];
    let [
        ninth,
        past_32,
        most_class,
        reversed,
        surrogate,
        beyond,
        overlap,
        disorder,
        unsorted,
        class_and_range,
        range_and_order,
    ] = tables.each_ref().map(|table| with_classes(&[], table));
    // The class of `digit`, which `\d` names, not given, with its rows and
    // without them.
    let no_digit = given(0x1ff & !(1 << 2));
    let other_rows: Vec<[u32; 3]> = rows.iter().copied().filter(|row| row[0] != 2).collect();
    let other = RegexCollation {
        given: 0x1ff & !(1 << 2),
        ..with_classes(&[], &other_rows)
    };
    let both = REGEX_CLASSES | REGEX_CASE_INSENSITIVE;
    // Faults in both tables, with both bits: `a` with a surrogate for its
    // upper case, a count of cases past the most, and `A` and `B` swapped.
    let cases = c_rows(&case_table(false));
    let mut case_surrogate = cases.clone();
    case_surrogate[97] = [0x61, 0x61, 0xD800];
    let most_cases = vec![[0_u32; 3]; REGEX_CASES_MAX];
    let mut case_disorder = cases.clone();
    case_disorder.swap(65, 66);
    let in_both = |cases: &[[u32; 3]], classes: &[[u32; 3]], given| RegexCollation {
        given,
        ..with_classes(cases, classes)
    };
    let value_and_given = in_both(&case_surrogate, &rows, 0x3ff);
    let count_and_given = RegexCollation {
        ncases: REGEX_CASES_MAX + 1,
        ..in_both(&most_cases, &rows, 0x3ff)
    };
    // The rows of the class 9, and of classes out of order.
    let (class_nine, class_disorder) = (&tables[0], &tables[7]);
    let order_and_class = in_both(&case_disorder, class_nine, 0x1ff);
    let order_and_order = in_both(&case_disorder, class_disorder, 0x1ff);
    let value_and_class = in_both(&case_surrogate, class_nine, 0x1ff);
    // `alnum` over ASCII alone: not given, and a row of it to `é`.
    let ascii = REGEX_CLASSES | REGEX_CLASSES_ASCII;
    let no_alnum = given(0x1ff & !1);
    let alnum_past = changed(2, [0, 0x61, 0xE9]);
    let alnum_past = with_classes(&[], &alnum_past);
    for (flags, collation, what) in [
        (
            REGEX_CLASSES_ASCII,
            &raw const c,
            "alnum over ASCII alone without the classes",
        ),
        (
            REGEX_CLASSES_ASCII | REGEX_CASE_INSENSITIVE,
            &raw const c,
            "alnum over ASCII alone without the classes",
        ),
        (
            REGEX_CLASSES_ASCII,
            ptr::null(),
            "alnum over ASCII alone without the classes",
        ),
        (ascii, &raw const no_alnum, "alnum over ASCII alone, which"),
        (ascii, &raw const alnum_past, "alnum past U+007F"),
        (both, &raw const value_and_given, "not a character"),
        (both, &raw const count_and_given, "4129 cases"),
        (both, &raw const order_and_class, "the class 9,"),
        (
            both,
            &raw const order_and_order,
            "table of cases out of order",
        ),
        (both, &raw const value_and_class, "not a character"),
        (flag, ptr::null(), "null description"),
        (both, ptr::null(), "null description"),
        (flag, short.get(), "smaller"),
        (both, short.get(), "smaller"),
        (flag, &raw const below, "smaller"),
        (flag, &raw const below_tenth, "smaller"),
        (flag, &raw const tenth, "past the nine"),
        (flag, &raw const top, "past the nine"),
        (flag, &raw const tenth_past, "past the nine"),
        (flag, &raw const past, "36865 rows of classes"),
        (flag, &raw const past_no_table, "36865 rows of classes"),
        (flag, &raw const no_table, "null table of classes"),
        (flag, &raw const skewed, "table of classes not aligned"),
        (flag, &raw const ninth, "the class 9,"),
        (flag, &raw const past_32, "the class 32,"),
        (flag, &raw const most_class, "the class 4294967295,"),
        (flag, &raw const no_digit, "the class 2,"),
        (flag, &raw const class_and_range, "the class 9,"),
        (flag, &raw const reversed, "not a range"),
        (flag, &raw const surrogate, "not a range"),
        (flag, &raw const beyond, "not a range"),
        (flag, &raw const range_and_order, "not a range"),
        (flag, &raw const overlap, "ranges of a class out of order"),
        (flag, &raw const unsorted, "ranges of a class out of order"),
        (flag, &raw const disorder, "rows of classes out of order"),
    ] {
        for replacement in [Some(&b"x"[..]), None] {
            let (mut regex, mut memory) = (ptr::dangling_mut(), usize::MAX - 7);
            let (code, message) =
                compile_call(b"a", replacement, flags, collation, &mut regex, &mut memory);
            assert_eq!(code, Code::InvalidArgument, "{what}");
            assert!(message.contains(what), "{what}: {message}");
            assert_eq!((regex, memory), (ptr::dangling_mut(), usize::MAX - 7));
        }
    }
    // The nine classes, each of 4 096 ranges of one character apart.
    let most: Vec<[u32; 3]> = (0..REGEX_CLASS_ROWS_MAX as u32)
        .map(|row| {
            [
                row / 4_096,
                0x20 + 2 * (row % 4_096),
                0x20 + 2 * (row % 4_096),
            ]
        })
        .collect();
    let most = with_classes(&[], &most);
    let none = RegexCollation {
        classes: ptr::null(),
        nclasses: 0,
        ..with_classes(&[], &[])
    };
    // Miri takes long to read 36 864 rows; the count past them, the read
    // it watches, is checked above.
    let most = (!cfg!(miri)).then_some(&raw const most);
    for replacement in [Some(&b"x"[..]), None] {
        for (pattern, collation, taken) in [
            (r"\d", Some(&raw const other), false),
            (r"[[:digit:]]", Some(&raw const other), false),
            (r"\w", Some(&raw const other), true),
            (r"\w\d", Some(&raw const c), true),
            (r"\d", Some(&raw const none), true),
            (r"\d", most, true),
        ] {
            let Some(collation) = collation else {
                continue;
            };
            let (compiled, memory) = compile_as(pattern.as_bytes(), replacement, flag, collation);
            assert_eq!(!compiled.0.is_null(), taken, "{pattern}");
            assert_eq!(memory > 0, taken, "{pattern}");
        }
        for (pattern, taken) in [(r"\w+", false), (r"\yx\y", true), (r"\y\d+", true)] {
            let (compiled, memory) =
                compile_as(pattern.as_bytes(), replacement, ascii, &raw const c);
            assert_eq!(!compiled.0.is_null(), taken, "{pattern} over ASCII alone");
            assert_eq!(memory > 0, taken, "{pattern} over ASCII alone");
        }
    }
}

/// Without the bit, with no description and, with the flag of case, with
/// a description of the size before the classes allocated to it alone,
/// whose fields after it a read would show under Miri, and with one of
/// its whole size whose fields of classes no call may take, a dangling
/// table, a count past the most and every bit of `given`, as C fills a
/// description it gives the cases alone: `\d` and `[[:alpha:]]`, whose
/// classes depend on the collation, are refused, a null value and no
/// memory, and the call succeeds; `[[:xdigit:]]`, which does not, is
/// compiled, as the crate compiles it; compiling and for a filter.
#[test]
fn without_the_bit() {
    let case_rows = case_table(false);
    let cases = c_rows(&case_rows);
    let short = Allocated::new(
        &RegexCollation {
            struct_size: RegexCollation::MIN_SIZE,
            ..collation(&cases)
        },
        RegexCollation::MIN_SIZE,
    );
    let garbage = RegexCollation {
        classes: ptr::without_provenance(1),
        nclasses: usize::MAX,
        given: u32::MAX,
        ..collation(&cases)
    };
    let folded = Options::new().case_insensitive(Cases::new(&case_rows).unwrap());
    let empty = Replacement::new("").memory_usage() + value_size();
    for (flags, collation, options) in [
        (0, ptr::null(), Options::new()),
        (REGEX_CASE_INSENSITIVE, short.get(), folded),
        (REGEX_CASE_INSENSITIVE, &raw const garbage, folded),
    ] {
        for without_groups in [false, true] {
            let replacement = (!without_groups).then_some(&b""[..]);
            for (pattern, taken) in [
                (r"\d", false),
                ("[[:alpha:]]", false),
                ("[[:xdigit:]]", true),
            ] {
                let (compiled, memory) =
                    compile_as(pattern.as_bytes(), replacement, flags, collation);
                assert_eq!(!compiled.0.is_null(), taken, "{pattern}");
                let regex = Regex::with_options(pattern, options.without_groups(without_groups));
                assert_eq!(regex.is_ok(), taken, "{pattern}");
                let held = regex.map_or(0, |regex| regex.memory_usage() + empty);
                assert_eq!(memory, held, "{pattern}");
            }
        }
    }
}

/// Five of Q29's addresses, a word of rows all in place.
const ADDRESSES: [&[u8]; 5] = [
    b"http://www.example.com/a",
    b"https://www.site1.ru/path/2",
    b"http://z.ru/a/b?c",
    b"ftp://abc.org/x",
    b"https://x.com/",
];

/// The steps of the crate's search of each string alone, and of the
/// sizing of its result by `replacement`, if any: what a call over them
/// is charged for each.
fn steps_of(
    regex: &Regex,
    replacement: Option<&Replacement>,
    strings: &[&[u8]],
) -> (Vec<u64>, Vec<u64>) {
    let mut scratch = [0; Regex::scratch_words(64)];
    strings
        .iter()
        .map(|&string| {
            let mut budget = u64::MAX;
            let answer = regex.find(string, &mut scratch, &mut budget).unwrap();
            let search = u64::MAX - budget;
            let mut budget = u64::MAX;
            if let Some(replacement) = replacement {
                replacement
                    .length(&[string], &[answer], &mut budget)
                    .unwrap();
            }
            (search, u64::MAX - budget)
        })
        .unzip()
}

/// Q29's pattern, or under Miri, which takes minutes to compile it, one
/// of a smaller automaton, as above.
fn q29() -> &'static str {
    if cfg!(miri) {
        r"^https?://([a-z.]+)/"
    } else {
        r"^https?://(?:www\.)?([^/]+)/.*$"
    }
}

/// A filter, also negated, a match, and a find of `regexp_replace` by
/// `\1` and its write, over [`ADDRESSES`] in both forms, with a budget
/// that ends inside the word's third string: in the search for a filter
/// and a match, the first two strings' steps and one; in the sizing for a
/// find, after the searches of the five. The rows from the third on are
/// set in `unfinished` and get no answer, the first two get the crate's,
/// and a call again from the third row, within a budget of exactly its
/// strings' steps, gives the rest theirs: a find and its write as pairs
/// over a word in two calls, each write given the rows its find answered
/// and the length it found, within the find's budget. And over the word of
/// [`PHOTOS`], whose rows given up lie among rows answered, the find and
/// its write, within no bound and within the budgets that end in the
/// sizing of `an photo` and of `x y` ([`photos_found_and_written`]), and
/// the filter, also negated, and the match with no bound
/// ([`photos_filtered_and_matched`]), by an `alnum` that holds `é` and by
/// one given over ASCII alone, with both bits.
#[test]
fn regexp_calls_within_a_budget() {
    let q29 = q29();
    let strings: Vec<Option<Vec<u8>>> = ADDRESSES.iter().map(|s| Some(s.to_vec())).collect();
    let forms = Forms::new(&strings, &[false, true, false, true, false], &[true; 5]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&[true; 5]);
    let (first_two, from_third) = (0b00011_u64, 0b11100_u64);
    let third_on = Rows {
        nrows: 5,
        words: vec![from_third],
    };
    let filter_regex = Regex::new_without_groups(q29).unwrap();
    let (filter_steps, _) = steps_of(&filter_regex, None, &ADDRESSES);
    let match_regex = Regex::new(q29).unwrap();
    let (match_steps, _) = steps_of(&match_regex, None, &ADDRESSES);
    let replacement = Replacement::new(r"\1");
    let (searches, sizings) = steps_of(&match_regex, Some(&replacement), &ADDRESSES);
    let (filter, _) = compile_filter(q29.as_bytes());
    let (matcher, _) = compile(q29.as_bytes(), b"");
    let (replacer, _) = compile(q29.as_bytes(), br"\1");
    let results: Vec<Vec<u8>> = ADDRESSES
        .iter()
        .map(|string| replaced(&match_regex, &replacement, string))
        .collect();
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let budget = (filter_steps[0] + filter_steps[1] + 1) as usize;
        let rest_budget = filter_steps[2..].iter().sum::<u64>() as usize;
        for negate in [false, true] {
            let whole = regexp_filter(&filter, &column, &rows, 0, negate, 1, 5);
            let first = regexp_filter_within(&filter, &column, &rows, 0, negate, 1, 5, budget);
            assert_eq!(first.code, Code::Ok, "{}", first.message);
            assert_eq!(
                (first.rows[0], first.rest[0], first.unfinished[0]),
                (whole.rows[0] & first_two, 0, from_third),
                "{negate}"
            );
            let rest =
                regexp_filter_within(&filter, &column, &third_on, 0, negate, 1, 5, rest_budget);
            assert_eq!(
                (rest.rows[0], rest.unfinished[0]),
                (whole.rows[0] & from_third, 0)
            );
        }
        let budget = (match_steps[0] + match_steps[1] + 1) as usize;
        let rest_budget = match_steps[2..].iter().sum::<u64>() as usize;
        let whole = regexp_match(&matcher, &column, &rows, 0, 1, 128, 5);
        assert!(whole.rows[0] & first_two != 0 && whole.rows[0] & from_third != 0);
        let first = regexp_match_within(&matcher, &column, &rows, 0, 1, 128, 5, budget);
        assert_eq!(first.code, Code::Ok, "{}", first.message);
        assert_eq!(
            (first.rows[0], first.rest[0], first.unfinished[0]),
            (whole.rows[0] & first_two, 0, from_third)
        );
        assert_eq!(first.bounds[..4], whole.bounds[..4]);
        assert!(first.bounds[4..].iter().all(|&slot| slot == UNTOUCHED_END));
        let rest = regexp_match_within(&matcher, &column, &third_on, 0, 1, 128, 5, rest_budget);
        assert_eq!(
            (rest.rows[0], rest.unfinished[0]),
            (whole.rows[0] & from_third, 0)
        );
        assert_eq!(rest.bounds[4..10], whole.bounds[4..10]);
        // The find of each pair, then its write within the find's budget.
        let budget = (searches.iter().sum::<u64>() + sizings[0] + sizings[1] + 1) as usize;
        let rest_budget =
            (searches[2..].iter().sum::<u64>() + sizings[2..].iter().sum::<u64>()) as usize;
        for (rows, budget, answered) in [
            (&rows, budget, first_two),
            (&third_on, rest_budget, from_third),
        ] {
            let found = regexp_find_within(&replacer, &column, rows, 0, 1, budget);
            assert_eq!(found.code, Code::Ok, "{}", found.message);
            assert_eq!(
                (found.non_nulls[0], found.rest[0], found.unfinished[0]),
                (rows.words[0], 0, rows.words[0] & !answered)
            );
            let expected: Vec<u8> = tessera_core::ones(answered)
                .flat_map(|row| results[row].clone())
                .collect();
            assert_eq!(found.length, expected.len());
            let pair = found.answered(rows);
            assert_eq!(pair.words, [answered]);
            let (code, message, buffer, ends) = regexp_write(
                &replacer,
                &column,
                &pair,
                0,
                budget,
                found.length,
                found.length,
            );
            assert_eq!(code, Code::Ok, "{message}");
            assert_eq!(buffer, expected);
            let mut start = 0;
            for (row, &end) in ends.iter().enumerate().take(5) {
                if answered >> row & 1 == 0 {
                    assert_eq!(end, UNTOUCHED_END);
                    continue;
                }
                assert_eq!(&buffer[start..end], &results[row][..], "row {row}");
                start = end;
            }
        }
    }
    for ascii in [false, true] {
        let photos = Photos::new(ascii);
        photos_found_and_written(&photos, None);
        photos_filtered_and_matched(&photos);
    }
}

/// The rows of the word of `photo`: rows of strings with `é` and `photo`
/// that the crate gives up, before, between and after rows it answers,
/// whose groups lie at different places, `фото`, past ASCII without
/// `photo`, which it may answer with no match or give up, `NULL`, and a
/// compressed value among the `Datum`s, `photo` in the bytes form.
const PHOTOS: [Option<&str>; 8] = [
    Some("\u{e9} photo"),
    Some("photo x"),
    Some("x y"),
    Some("\u{e9} photo \u{e9}"),
    Some("an photo"),
    Some("\u{444}\u{43e}\u{442}\u{43e}"),
    None,
    Some("photo"),
];

/// The row of [`PHOTOS`] compressed among the `Datum`s.
const PHOTO_COMPRESSED: usize = 7;

/// The word of [`PHOTOS`] in both forms, and the pattern `\y(ph)oto\y`
/// compiled by classes whose `alnum` holds `é`, or, `ascii`, by the
/// classes of `C` with both bits, `alnum` given over ASCII alone, a table
/// of a few rows that the compiling only checks, as the automata of a
/// bound read the bytes of a word of ASCII: for a filter, with an empty
/// replacement and with `<\1>`; and the crate's patterns of the same.
struct Photos {
    forms: Forms,
    values: Vec<u64>,
    _compressed: Strings,
    filter: Compiled,
    matcher: Compiled,
    replacer: Compiled,
    test: Regex,
    regex: Regex,
    replacement: Replacement,
}

impl Photos {
    fn new(ascii: bool) -> Self {
        let strings: Vec<Option<Vec<u8>>> = PHOTOS
            .iter()
            .map(|string| string.map(|string| string.as_bytes().to_vec()))
            .collect();
        let forms = Forms::new(
            &strings,
            &[false, true, false, true, false, true, false, false],
            &[true; 8],
        );
        let mut compressed = Strings(Vec::new());
        let mut values = forms.values.clone();
        values[PHOTO_COMPRESSED] = compressed.compressed();
        let ranges = class_ranges(!ascii);
        let rows = class_rows(&ranges);
        let collation = with_classes(&[], &rows);
        let flags = REGEX_CLASSES | if ascii { REGEX_CLASSES_ASCII } else { 0 };
        let pattern = br"\y(ph)oto\y";
        let (filter, _) = compile_as(pattern, None, flags, &raw const collation);
        let (matcher, _) = compile_as(pattern, Some(b""), flags, &raw const collation);
        let (replacer, _) = compile_as(pattern, Some(br"<\1>"), flags, &raw const collation);
        let mut classes = crate_classes(&ranges);
        if ascii {
            classes = classes.with_ascii(Class::Alnum, &ranges[0]).unwrap();
        }
        let options = Options::new().classes(classes);
        let pattern = r"\y(ph)oto\y";
        Photos {
            forms,
            values,
            _compressed: compressed,
            filter,
            matcher,
            replacer,
            test: Regex::with_options(pattern, options.without_groups(true)).unwrap(),
            regex: Regex::with_options(pattern, options).unwrap(),
            replacement: Replacement::new(r"<\1>"),
        }
    }

    fn datums(&self) -> DatumColumn {
        column(&self.values, &self.forms.isnull)
    }

    /// The rows whose string is in place in a form, in their order.
    fn in_place(as_bytes: bool) -> Vec<usize> {
        (0..PHOTOS.len())
            .filter(|&row| PHOTOS[row].is_some() && (as_bytes || row != PHOTO_COMPRESSED))
            .collect()
    }
}

/// What the crate does with a string alone, called directly: the steps
/// of its search, from `(start, n)` as a find from a start searches it or,
/// with none, as the find of today does, and, for a string it does not
/// give up, the steps of its sizing and its result. For every match, `n`
/// of 0, every step is the search's, as its search and its sizing go
/// together.
type Work = (u64, Option<(u64, Vec<u8>)>);

fn work_of(regex: &Regex, replacement: &Replacement, string: &[u8], from: (usize, usize)) -> Work {
    let (start, n) = from;
    let mut scratch = vec![0; Regex::scratch_words(string.len())];
    let mut budget = u64::MAX;
    let answer = match n {
        0 => {
            let mut out = Vec::new();
            let piece = |piece: &[u8]| out.extend_from_slice(piece);
            let replaced =
                replacement.replace_every(regex, string, start, &mut scratch, &mut budget, piece);
            return (u64::MAX - budget, replaced.ok().map(|()| (0, out)));
        }
        1 => {
            let mut answer = [Captures::default()];
            let found =
                regex.find_batch_from(&[string], start, &mut scratch, &mut answer, &mut budget);
            assert_eq!(found, Ok(1));
            answer[0]
        }
        _ => {
            let mut matches = regex.matches(string, start, &mut scratch, &mut budget);
            let mut answer = Captures::default();
            for _ in 0..n {
                match matches.next_match() {
                    Ok(Some(found)) => answer = found,
                    Ok(None) => {
                        answer = Captures::default();
                        break;
                    }
                    Err(error) => {
                        assert_eq!(error, CallError::GaveUp);
                        return (u64::MAX - budget, None);
                    }
                }
            }
            answer
        }
    };
    let searched = u64::MAX - budget;
    if answer.matched().is_err() {
        return (searched, None);
    }
    let mut sizing = u64::MAX;
    let (length, _) = replacement
        .length(&[string], &[answer], &mut sizing)
        .unwrap();
    let mut out = vec![0; length];
    replacement
        .write(&[string], &[answer], length, &mut out, &mut [0], &mut {
            u64::MAX
        })
        .unwrap();
    (searched, Some((u64::MAX - sizing, out)))
}

/// The steps a call over strings whose work is `works` takes before the
/// work of string `t`, so that a budget of one step more ends in it: the
/// find of today, `n` of none, searches every string and then sizes those
/// kept; the find of the first match from a start, `n` of 1, does so in
/// parts of 1, 1, 2, 4 and on; for any other `n` each string is searched
/// and sized in turn.
fn steps_before(works: &[Work], t: usize, n: Option<usize>) -> u64 {
    let size = |work: &Work| work.1.as_ref().map_or(0, |(size, _)| *size);
    let parts: Vec<(usize, usize)> = match n {
        None => vec![(0, works.len())],
        Some(1) => (0..=6)
            .map(|shift| ((1_usize << shift) / 2, works.len().min(1 << shift)))
            .filter(|&(start, end)| start < end)
            .collect(),
        Some(_) => (0..works.len()).map(|at| (at, at + 1)).collect(),
    };
    let mut steps = 0;
    for (start, end) in parts {
        if t < start {
            break;
        }
        let part = &works[start..end];
        if t >= end {
            steps += part.iter().map(|work| work.0 + size(work)).sum::<u64>();
            continue;
        }
        let searches: u64 = part.iter().map(|work| work.0).sum();
        let kept = &works[start..t];
        steps += if n.is_some_and(|n| n != 1) {
            0
        } else {
            searches + kept.iter().map(size).sum::<u64>()
        };
    }
    steps
}

/// The find of today, or from a start, `(start, n)`, and its write over
/// the word of [`PHOTOS`] in both forms: with no bound of the budget, the
/// rows the crate gives up in `given_up` and the others answered; with a
/// budget that ends in the work of `an photo`, in its sizing where the
/// call searches strings together, the rows from it on not finished; and
/// with one that ends in the work of `x y`, the rows from it on, `é photo
/// é` among them, not finished and none of them given up. The write of
/// the rows answered gives each the crate's result.
fn photos_found_and_written(photos: &Photos, from: Option<(usize, usize)>) {
    let rows = Rows::of(&[true; 8]);
    let (regex, replacement) = (&photos.regex, &photos.replacement);
    let bytes = photos.forms.bytes();
    for as_bytes in [false, true] {
        let datums = photos.datums();
        let column = arg_of(&datums, &bytes, as_bytes);
        let in_place = Photos::in_place(as_bytes);
        let works: Vec<Work> = in_place
            .iter()
            .map(|&row| {
                let string = PHOTOS[row].unwrap().as_bytes();
                work_of(regex, replacement, string, from.unwrap_or((0, 1)))
            })
            .collect();
        let (x_y, an_photo) = (2, 4);
        let n = from.map(|(_, n)| n);
        let budgets = [
            (usize::MAX, in_place.len()),
            (steps_before(&works, an_photo, n) as usize + 1, an_photo),
            (steps_before(&works, x_y, n) as usize + 1, x_y),
        ];
        for (budget, t) in budgets {
            let found = match from {
                None => regexp_find_within(&photos.replacer, &column, &rows, 0, 1, budget),
                Some(from) => {
                    regexp_find_from(&photos.replacer, &column, &rows, 0, from, 1, budget, 8)
                }
            };
            let at = format!("{from:?} within {budget} in bytes {as_bytes}");
            assert_eq!(found.code, Code::Ok, "{at}: {}", found.message);
            let bit = |row: usize| 1_u64 << row;
            let before = &works[..t];
            let given_up: u64 = in_place[..t]
                .iter()
                .zip(before)
                .filter(|(_, work)| work.1.is_none())
                .map(|(&row, _)| bit(row))
                .sum();
            let unfinished: u64 = in_place[t..].iter().map(|&row| bit(row)).sum();
            let rest = if as_bytes { 0 } else { bit(PHOTO_COMPRESSED) };
            assert_eq!(
                (
                    found.non_nulls[0],
                    found.rest[0],
                    found.unfinished[0],
                    found.given_up[0]
                ),
                (0b1011_1111, rest, unfinished, given_up),
                "{at}"
            );
            assert!(
                given_up & bit(0) != 0 && (t < 3 || given_up & bit(3) != 0),
                "{at}"
            );
            let results: Vec<(usize, &[u8])> = in_place[..t]
                .iter()
                .zip(before)
                .filter_map(|(&row, work)| work.1.as_ref().map(|(_, out)| (row, &out[..])))
                .collect();
            let expected: Vec<u8> = results
                .iter()
                .flat_map(|(_, out)| out.iter().copied())
                .collect();
            assert_eq!(found.length, expected.len(), "{at}");
            let answered = found.answered(&rows);
            let (code, message, buffer, ends) = match from {
                None => regexp_write(
                    &photos.replacer,
                    &column,
                    &answered,
                    0,
                    budget,
                    found.length,
                    found.length,
                ),
                Some(from) => regexp_write_from(
                    &photos.replacer,
                    &column,
                    &answered,
                    0,
                    from,
                    1,
                    budget,
                    found.length,
                    found.length,
                ),
            };
            assert_eq!(code, Code::Ok, "{at}: {message}");
            assert_eq!(buffer[..found.length], expected, "{at}");
            let mut start = 0;
            for (row, &end) in ends.iter().enumerate().take(8) {
                match results.iter().find(|(answered, _)| *answered == row) {
                    Some((_, out)) => {
                        assert_eq!(&buffer[start..end], *out, "{at}: row {row}");
                        start = end;
                    }
                    None => assert_eq!(end, UNTOUCHED_END, "{at}: row {row}"),
                }
            }
        }
    }
}

/// The filter, also negated, and the match of the word of [`PHOTOS`] in
/// both forms, with no bound of the budget: the rows the crate gives up
/// in `given_up`, neither kept nor matched nor with bounds written, `фото`
/// among them or answered with no match, and every other row the crate's
/// answer.
fn photos_filtered_and_matched(photos: &Photos) {
    let rows = Rows::of(&[true; 8]);
    let bytes = photos.forms.bytes();
    for as_bytes in [false, true] {
        let datums = photos.datums();
        let column = arg_of(&datums, &bytes, as_bytes);
        let rest = if as_bytes { 0 } else { 1 << PHOTO_COMPRESSED };
        for (regex, compiled) in [
            (&photos.test, &photos.filter),
            (&photos.regex, &photos.matcher),
        ] {
            let mut scratch = [0; Regex::scratch_words(64)];
            let (mut given_up, mut matched) = (0_u64, 0_u64);
            let mut bounds = vec![UNTOUCHED_END; 256];
            for row in Photos::in_place(as_bytes) {
                let string = PHOTOS[row].unwrap().as_bytes();
                match regex.find(string, &mut scratch, &mut { u64::MAX }) {
                    Err(error) => {
                        assert_eq!(error, CallError::GaveUp);
                        given_up |= 1 << row;
                    }
                    Ok(answer) if answer.matched().unwrap() => {
                        matched |= 1 << row;
                        let piece = answer.get(regex.groups()).unwrap();
                        bounds[2 * row] = piece.start;
                        bounds[2 * row + 1] = piece.end;
                    }
                    Ok(_) => {}
                }
            }
            assert!(
                given_up & 0b1001 == 0b1001 && given_up & 0b1_0110 == 0,
                "{given_up:#b}"
            );
            let answered = Photos::in_place(as_bytes)
                .iter()
                .map(|&row| 1_u64 << row)
                .sum::<u64>()
                & !given_up;
            if regex.groups() == 0 {
                for negate in [false, true] {
                    let filtered = regexp_filter(compiled, &column, &rows, 0, negate, 1, 8);
                    assert_eq!(filtered.code, Code::Ok, "{}", filtered.message);
                    let kept = if negate { answered & !matched } else { matched };
                    assert_eq!(
                        (
                            filtered.rows[0],
                            filtered.rest[0],
                            filtered.unfinished[0],
                            filtered.given_up[0]
                        ),
                        (kept, rest, 0, given_up),
                        "{negate} in bytes {as_bytes}"
                    );
                }
                continue;
            }
            let found = regexp_match(compiled, &column, &rows, 0, 1, 256, 8);
            assert_eq!(found.code, Code::Ok, "{}", found.message);
            assert_eq!(
                (
                    found.rows[0],
                    found.rest[0],
                    found.unfinished[0],
                    found.given_up[0],
                    found.pieces
                ),
                (matched, rest, 0, given_up, 1),
                "in bytes {as_bytes}"
            );
            assert_eq!(found.bounds, bounds, "in bytes {as_bytes}");
        }
    }
}

/// The word `photo x`, `an photo`, `x y`, `é photo` of the pattern of
/// [`Photos`], whose last row the crate gives up, in both forms: the find,
/// and the find of the first match from the first character, within a
/// budget that ends in the sizing of `x y` ([`steps_before`]). The sizing
/// over the answers as they lie passes, as it ends before the answer given
/// up: the first two rows are answered, the rows from `x y` on not
/// finished, and none is given up, as a sizing of the answers kept would
/// give.
#[test]
fn a_sizing_that_ends_before_a_row_given_up() {
    let photos = Photos::new(false);
    let samples = ["photo x", "an photo", "x y", "\u{e9} photo"];
    let strings: Vec<Option<Vec<u8>>> = samples
        .iter()
        .map(|string| Some(string.as_bytes().to_vec()))
        .collect();
    let forms = Forms::new(&strings, &[false; 4], &[true; 4]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&[true; 4]);
    let x_y = 2;
    for from in [None, Some((0, 1))] {
        let works: Vec<Work> = samples
            .iter()
            .map(|string| {
                let string = string.as_bytes();
                work_of(
                    &photos.regex,
                    &photos.replacement,
                    string,
                    from.unwrap_or((0, 1)),
                )
            })
            .collect();
        assert!(works[3].1.is_none() && works[..3].iter().all(|work| work.1.is_some()));
        let budget = steps_before(&works, x_y, from.map(|(_, n)| n)) as usize + 1;
        let expected: Vec<u8> = works[..x_y]
            .iter()
            .flat_map(|work| work.1.as_ref().unwrap().1.clone())
            .collect();
        for as_bytes in [false, true] {
            let column = arg_of(&datums, &bytes, as_bytes);
            let found = match from {
                None => regexp_find_within(&photos.replacer, &column, &rows, 0, 1, budget),
                Some(from) => {
                    regexp_find_from(&photos.replacer, &column, &rows, 0, from, 1, budget, 4)
                }
            };
            let at = format!("{from:?} in bytes {as_bytes}");
            assert_eq!(found.code, Code::Ok, "{at}: {}", found.message);
            assert_eq!(
                (
                    found.non_nulls[0],
                    found.rest[0],
                    found.unfinished[0],
                    found.given_up[0]
                ),
                (0b1111, 0, 0b1100, 0),
                "{at}"
            );
            assert_eq!(found.length, expected.len(), "{at}");
        }
    }
}

/// The rows of a word of 64 strings of the pattern of [`Photos`]: `é
/// photo`, which the crate gives up, at the rows 37 and 62, late and apart,
/// and `photo x`, `x y` and `an photo` in turn at the others.
fn word_given_up_late() -> Vec<Option<Vec<u8>>> {
    (0..64)
        .map(|row| {
            let string = match row {
                37 | 62 => "\u{e9} photo",
                _ => ["photo x", "x y", "an photo"][row % 3],
            };
            Some(string.as_bytes().to_vec())
        })
        .collect()
}

/// The word of [`word_given_up_late`], 64 strings, past the 8 the proofs
/// of the outcomes draw, in both forms, with no bound of the budget: the
/// find and its write, the find of the first match from the first
/// character and its write, the filter, also negated, and the match. Each
/// sets the rows 37 and 62 in `given_up`, none in `unfinished` or `rest`,
/// and gives every other row the crate's answer at its row: its result in
/// the write, kept or not by the filter, its bounds by the match.
#[test]
fn a_word_of_64_with_rows_given_up_late() {
    let photos = Photos::new(false);
    let strings = word_given_up_late();
    let forms = Forms::new(&strings, &[false; 64], &[true; 64]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&[true; 64]);
    let given_up: u64 = 1 << 37 | 1 << 62;
    let mut scratch = [0; Regex::scratch_words(64)];
    let (mut matched, mut bounds) = (0_u64, vec![UNTOUCHED_END; 128]);
    let mut results = Vec::new();
    for (row, string) in strings.iter().enumerate() {
        let string = string.as_deref().unwrap();
        let work = work_of(&photos.regex, &photos.replacement, string, (0, 1));
        assert_eq!(work.1.is_none(), given_up >> row & 1 == 1, "row {row}");
        results.push(work.1.map(|(_, out)| out));
        let Ok(answer) = photos.regex.find(string, &mut scratch, &mut { u64::MAX }) else {
            continue;
        };
        if answer.matched().unwrap() {
            matched |= 1 << row;
            let piece = answer.get(photos.regex.groups()).unwrap();
            bounds[2 * row] = piece.start;
            bounds[2 * row + 1] = piece.end;
        }
    }
    let expected: Vec<u8> = results.iter().flatten().flatten().copied().collect();
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        for from in [None, Some((0, 1))] {
            let found = match from {
                None => regexp_find(&photos.replacer, &column, &rows, 0, 1),
                Some(from) => {
                    regexp_find_from(&photos.replacer, &column, &rows, 0, from, 1, usize::MAX, 64)
                }
            };
            let at = format!("{from:?} in bytes {as_bytes}");
            assert_eq!(found.code, Code::Ok, "{at}: {}", found.message);
            assert_eq!(
                (
                    found.non_nulls[0],
                    found.rest[0],
                    found.unfinished[0],
                    found.given_up[0]
                ),
                (u64::MAX, 0, 0, given_up),
                "{at}"
            );
            assert_eq!(found.length, expected.len(), "{at}");
            let answered = found.answered(&rows);
            assert_eq!(answered.words, [!given_up], "{at}");
            let (code, message, buffer, ends) = match from {
                None => regexp_write(
                    &photos.replacer,
                    &column,
                    &answered,
                    0,
                    usize::MAX,
                    found.length,
                    found.length,
                ),
                Some(from) => regexp_write_from(
                    &photos.replacer,
                    &column,
                    &answered,
                    0,
                    from,
                    1,
                    usize::MAX,
                    found.length,
                    found.length,
                ),
            };
            assert_eq!(code, Code::Ok, "{at}: {message}");
            assert_eq!(buffer[..found.length], expected, "{at}");
            let mut start = 0;
            for (row, &end) in ends.iter().enumerate() {
                match &results[row] {
                    Some(out) => {
                        assert_eq!(&buffer[start..end], &out[..], "{at}: row {row}");
                        start = end;
                    }
                    None => assert_eq!(end, UNTOUCHED_END, "{at}: row {row}"),
                }
            }
        }
        for negate in [false, true] {
            let filtered = regexp_filter(&photos.filter, &column, &rows, 0, negate, 1, 64);
            assert_eq!(filtered.code, Code::Ok, "{}", filtered.message);
            let kept = if negate {
                !given_up & !matched
            } else {
                matched
            };
            assert_eq!(
                (
                    filtered.rows[0],
                    filtered.rest[0],
                    filtered.unfinished[0],
                    filtered.given_up[0]
                ),
                (kept, 0, 0, given_up),
                "{negate} in bytes {as_bytes}"
            );
        }
        let found = regexp_match(&photos.matcher, &column, &rows, 0, 1, 128, 64);
        assert_eq!(found.code, Code::Ok, "{}", found.message);
        assert_eq!(
            (
                found.rows[0],
                found.rest[0],
                found.unfinished[0],
                found.given_up[0],
                found.pieces
            ),
            (matched, 0, 0, given_up, 1),
            "in bytes {as_bytes}"
        );
        assert_eq!(found.bounds, bounds, "in bytes {as_bytes}");
    }
}

/// `^x{15}` by ten `\&` over a word of 64 strings of 15 `x`, in both
/// forms, within the steps of the word's searches and one: the searches
/// answer every string, and the sizing runs out in the first, so the call
/// answers none and sets every row in `unfinished`. A call over the first
/// row alone, within the same budget, then answers it, and its write
/// gives the crate's result.
#[test]
fn a_word_s_sizing_past_its_budget() {
    let x = b"x".repeat(15);
    let strings = vec![Some(x.clone()); 64];
    let forms = Forms::new(&strings, &[false; 64], &[true; 64]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&[true; 64]);
    let tens = r"\&".repeat(10);
    let regex = Regex::new(r"^x{15}").unwrap();
    let mut scratch = [0; Regex::scratch_words(15)];
    let mut answers = [Default::default(); 64];
    let haystacks = [&x[..]; 64];
    let mut searched = u64::MAX;
    assert_eq!(
        regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut searched),
        Ok(64)
    );
    let budget = (u64::MAX - searched + 1) as usize;
    let (compiled, _) = compile(br"^x{15}", tens.as_bytes());
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let found = regexp_find_within(&compiled, &column, &rows, 0, 1, budget);
        assert_eq!(found.code, Code::Ok, "{}", found.message);
        assert_eq!(
            (found.non_nulls[0], found.unfinished[0], found.length),
            (u64::MAX, u64::MAX, 0)
        );
        assert_eq!(found.answered(&rows).words, [0]);
        let first = Rows {
            nrows: 64,
            words: vec![1],
        };
        let alone = regexp_find_within(&compiled, &column, &first, 0, 1, budget);
        assert_eq!(
            (alone.non_nulls[0], alone.unfinished[0], alone.length),
            (1, 0, 150)
        );
        let (code, message, buffer, ends) =
            regexp_write(&compiled, &column, &first, 0, budget, 150, 150);
        assert_eq!(code, Code::Ok, "{message}");
        assert_eq!((buffer, ends[0]), (b"x".repeat(150), 150));
        assert!(ends[1..].iter().all(|&end| end == UNTOUCHED_END));
    }
}

/// Strings of digits among letters for the find from a start, multibyte
/// UTF-8 among them: `é1é22`, `ü9€77x`.
const DIGITS: [&[u8]; 6] = [
    b"a1b22c333",
    "\u{e9}1\u{e9}22".as_bytes(),
    b"",
    b"no digits",
    "\u{fc}9\u{20ac}77x".as_bytes(),
    b"12",
];

/// `[0-9]+` by `<\&>` over the second word of [`Urls`] of [`DIGITS`], in
/// both forms, from the characters 0, 1 and 2, the last on a character of
/// two bytes in `é1é22`, and from one far past every string, for the
/// counts 0, 1 and 2, within a budget of exactly the steps of the word's
/// strings: each find answers every row, gives the crate's length and
/// gives up no row, the compressed value is in `rest`, and its write of
/// the rows it answered gives each the crate's result at its row's place
/// in `ends`, within the find's budget, leaving the first word of the
/// masks, the slots of the other rows and the bytes past the buffer
/// alone.
#[test]
fn a_word_found_from_a_start_and_written() {
    let (pattern, replacement) = (r"[0-9]+", r"<\&>");
    let urls = Urls::of(&DIGITS);
    let (datums, bytes) = (urls.datums(), urls.forms.bytes());
    let rows = Rows::of(&urls.selected);
    let (compiled, _) = compile(pattern.as_bytes(), replacement.as_bytes());
    let regex = Regex::new(pattern).unwrap();
    let replacement = Replacement::new(replacement);
    let place_of = |string: &[u8]| DIGITS.iter().position(|&sample| sample == string).unwrap();
    for start in [0, 1, 2, 100] {
        for n in [0, 1, 2] {
            let (results, steps): (Vec<Vec<u8>>, Vec<u64>) = DIGITS
                .iter()
                .map(|string| replaced_from(&regex, &replacement, string, (start, n)).unwrap())
                .unzip();
            for as_bytes in [false, true] {
                let column = arg_of(&datums, &bytes, as_bytes);
                let (present, other, strings) = urls.second_word(as_bytes);
                // Exactly the steps of the word's strings.
                let budget: u64 = strings.iter().map(|&(_, s)| steps[place_of(s)]).sum();
                let (from, words, budget) = ((start, n), Regex::scratch_words(64), budget as usize);
                let found =
                    regexp_find_from(&compiled, &column, &rows, 1, from, words, budget, 128);
                assert_eq!(found.code, Code::Ok, "{}", found.message);
                assert_eq!(found.non_nulls, [UNTOUCHED_MASK, present]);
                assert_eq!(found.rest, [UNTOUCHED_MASK, other]);
                assert_eq!(found.unfinished, [UNTOUCHED_MASK, 0]);
                assert_eq!(found.given_up, [UNTOUCHED_MASK, 0]);
                let length: usize = strings
                    .iter()
                    .map(|&(_, string)| results[place_of(string)].len())
                    .sum();
                assert_eq!(found.length, length, "from {start}, match {n}");
                let answered = found.answered(&rows);
                assert_eq!(answered.words[1], present & !other);
                let (code, message, buffer, ends) = regexp_write_from(
                    &compiled, &column, &answered, 1, from, words, budget, length, length,
                );
                assert_eq!(code, Code::Ok, "{message}");
                let mut end = 0;
                for &(place, string) in &strings {
                    let result = &results[place_of(string)];
                    assert_eq!(&buffer[end..ends[place]], &result[..], "row {}", 64 + place);
                    end = ends[place];
                }
                assert_eq!(end, length);
                assert!(buffer[length..].iter().all(|&byte| byte == 0xAA));
                for (place, &end) in ends.iter().enumerate() {
                    let written = strings.iter().any(|&(at, _)| at == place);
                    assert!(written || end == UNTOUCHED_END, "slot {place}");
                }
            }
        }
    }
    // The crate's results, as PostgreSQL gives them.
    let digits = |start, n| {
        replaced_from(&regex, &replacement, b"a1b22c333", (start, n))
            .unwrap()
            .0
    };
    assert_eq!(digits(0, 0), b"a<1>b<22>c<333>");
    assert_eq!(digits(0, 2), b"a1b<22>c333");
    assert_eq!(digits(3, 1), b"a1b<22>c333");
    assert_eq!(digits(3, 0), b"a1b<22>c<333>");
    assert_eq!(digits(0, 4), b"a1b22c333");
    assert_eq!(digits(9, 0), b"a1b22c333");
    let accents = replaced_from(&regex, &replacement, DIGITS[1], (2, 1));
    assert_eq!(accents.unwrap().0, "\u{e9}1\u{e9}<22>".as_bytes());
}

/// Every match of `x[^y]*z|x` by `-` over a word of short strings and one
/// of 64 `x`, in both forms: each walk from a match of one `x` reads to
/// the end, so the crate gives the long string up, which is set in
/// `given_up` and gets no result, the other rows getting the crate's from
/// the write of the rows the find answered; the second match of each is
/// found, the long string's too. The 64th match of `x` times 64, given
/// up, then of `xy` times 64 and of `xy`: the second row's answer is the
/// first the room keeps, and the write gives `xy` times 63 then `-y`, and
/// `xy` itself, which has one match. Within the steps of giving the first
/// row up and one, the call gives it up and runs out in the second row:
/// the rows not finished count from the second string searched, the
/// first row given up among the strings before it. Then Q29's addresses, from the start
/// and the number of a match, within a budget that ends inside the
/// word's third string, the steps of the first two strings and one, or,
/// for the first match, which searches and then sizes the strings in
/// parts of 1, 1, 2 and on, those and the third's search and one, which
/// end inside the searches of the part of the third and the fourth: the
/// rows from the third on are set in `unfinished` and get no result, and
/// a find from the third row, within a budget of exactly its strings'
/// steps, answers the rest; for the first match a budget of the first
/// string's own steps finishes it alone; each find and its write a pair
/// over the rows of one call, the write within the find's budget. Last,
/// the word of [`PHOTOS`], from the first and the second character for
/// `n` of 0, 1 and 2, its rows given up past ASCII among rows answered
/// ([`photos_found_and_written`]).
#[test]
fn regexp_from_a_start_given_up_and_not_finished() {
    let long = vec![b'x'; 64];
    let samples: [&[u8]; 5] = [b"xaz", b"axb", &long, b"", b"yxy"];
    let strings: Vec<Option<Vec<u8>>> = samples.iter().map(|s| Some(s.to_vec())).collect();
    let forms = Forms::new(&strings, &[false, true, false, true, false], &[true; 5]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&[true; 5]);
    let (late, dash) = (r"x[^y]*z|x", "-");
    let (compiled, _) = compile(late.as_bytes(), dash.as_bytes());
    let (regex, replacement) = (Regex::new(late).unwrap(), Replacement::new(dash));
    for n in [0, 2] {
        let results: Vec<Option<Vec<u8>>> = samples
            .iter()
            .map(|string| replaced_from(&regex, &replacement, string, (0, n)))
            .map(|result| result.map(|(result, _)| result))
            .collect();
        let dropped = u64::from(n == 0) << 2;
        assert_eq!(results[2].is_none(), dropped != 0);
        for as_bytes in [false, true] {
            let column = arg_of(&datums, &bytes, as_bytes);
            let found = regexp_find_from(&compiled, &column, &rows, 0, (0, n), 2, !0, 5);
            assert_eq!(found.code, Code::Ok, "{}", found.message);
            assert_eq!(
                (found.non_nulls[0], found.unfinished[0], found.given_up[0]),
                (0b11111, 0, dropped)
            );
            let expected: Vec<u8> = results.iter().flatten().flatten().copied().collect();
            assert_eq!(found.length, expected.len());
            let answered = found.answered(&rows);
            assert_eq!(answered.words, [0b11111 & !dropped]);
            let (code, message, buffer, ends) = regexp_write_from(
                &compiled,
                &column,
                &answered,
                0,
                (0, n),
                2,
                !0,
                found.length,
                found.length,
            );
            assert_eq!(code, Code::Ok, "{message}");
            assert_eq!(buffer[..found.length], expected);
            assert_eq!(ends[2] == UNTOUCHED_END, dropped != 0);
        }
    }
    let xy = b"xy".repeat(64);
    let strings = vec![Some(long.clone()), Some(xy.clone()), Some(b"xy".to_vec())];
    let forms = Forms::new(&strings, &[false; 3], &[true; 3]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let three = Rows::of(&[true; 3]);
    let mut last = b"xy".repeat(63);
    last.extend_from_slice(b"-y");
    // The steps the 64 `x` take up to their giving up.
    let mut scratch = [0; Regex::scratch_words(64)];
    let mut left = u64::MAX;
    let mut matches = regex.matches(&long, 0, &mut scratch, &mut left);
    let given_up = loop {
        match matches.next_match() {
            Ok(Some(_)) => {}
            other => break other,
        }
    };
    assert_eq!(given_up, Err(CallError::GaveUp));
    let spent = (u64::MAX - left) as usize;
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        let found = regexp_find_from(&compiled, &column, &three, 0, (0, 64), 3, !0, 3);
        assert_eq!(found.code, Code::Ok, "{}", found.message);
        assert_eq!(
            (found.non_nulls[0], found.unfinished[0], found.given_up[0]),
            (0b111, 0, 0b001)
        );
        assert_eq!(found.length, last.len() + 2);
        let answered = found.answered(&three);
        assert_eq!(answered.words, [0b110]);
        let (code, message, buffer, ends) = regexp_write_from(
            &compiled,
            &column,
            &answered,
            0,
            (0, 64),
            3,
            !0,
            found.length,
            found.length,
        );
        assert_eq!(code, Code::Ok, "{message}");
        assert_eq!(&buffer[..ends[1]], &last[..]);
        assert_eq!(
            (&buffer[ends[1]..ends[2]], ends[0]),
            (&b"xy"[..], UNTOUCHED_END)
        );
        let short = regexp_find_from(&compiled, &column, &three, 0, (0, 64), 3, spent + 1, 3);
        assert_eq!(short.code, Code::Ok, "{}", short.message);
        assert_eq!(
            (short.unfinished[0], short.given_up[0], short.length),
            (0b110, 0b001, 0)
        );
        assert_eq!(short.answered(&three).words, [0]);
    }
    let q29 = q29();
    let strings: Vec<Option<Vec<u8>>> = ADDRESSES.iter().map(|s| Some(s.to_vec())).collect();
    let forms = Forms::new(&strings, &[false, true, false, true, false], &[true; 5]);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let (first_two, from_third) = (0b00011_u64, 0b11100_u64);
    let third_on = Rows {
        nrows: 5,
        words: vec![from_third],
    };
    let first: u64 = 0b00001;
    for (pattern, replacement, froms) in [
        (q29, r"\1", [(0, 1), (0, 0), (2, 1)]),
        (r"[a-z]+", r"<\&>", [(3, 2), (3, 0), (3, 1)]),
    ] {
        let (compiled, _) = compile(pattern.as_bytes(), replacement.as_bytes());
        let regex = Regex::new(pattern).unwrap();
        let replacement = Replacement::new(replacement);
        for from in froms {
            let (results, steps): (Vec<Vec<u8>>, Vec<u64>) = ADDRESSES
                .iter()
                .map(|string| replaced_from(&regex, &replacement, string, from).unwrap())
                .unzip();
            let mut cases = vec![(steps[0] + steps[1] + 1, first_two)];
            if from.1 == 1 {
                // The first two strings, each a part of its own, and the
                // search of the third, the first of the next part, and a
                // step, which ends inside the search of the fourth: the
                // part not finished is the last, and the two before it
                // stay finished. And the first string's own steps, which
                // finish it alone.
                let (third, _) = first_steps(&regex, &replacement, ADDRESSES[2], from.0);
                cases = vec![
                    (steps[0] + steps[1] + third + 1, first_two),
                    (steps[0], first),
                ];
            }
            let rest_budget = steps[2..].iter().sum::<u64>();
            cases.push((rest_budget, from_third));
            for as_bytes in [false, true] {
                let column = arg_of(&datums, &bytes, as_bytes);
                for &(budget, answered) in &cases {
                    let (rows, budget) = (
                        if answered == from_third {
                            &third_on
                        } else {
                            &rows
                        },
                        budget as usize,
                    );
                    let found = regexp_find_from(&compiled, &column, rows, 0, from, 1, budget, 5);
                    assert_eq!(found.code, Code::Ok, "{}", found.message);
                    assert_eq!(
                        (found.non_nulls[0], found.unfinished[0], found.given_up[0]),
                        (rows.words[0], rows.words[0] & !answered, 0),
                        "{pattern} from {from:?}"
                    );
                    let expected: Vec<u8> = tessera_core::ones(answered)
                        .flat_map(|row| results[row].clone())
                        .collect();
                    assert_eq!(found.length, expected.len());
                    let pair = found.answered(rows);
                    assert_eq!(pair.words, [answered]);
                    let (code, message, buffer, ends) = regexp_write_from(
                        &compiled,
                        &column,
                        &pair,
                        0,
                        from,
                        1,
                        budget,
                        found.length,
                        found.length,
                    );
                    assert_eq!(code, Code::Ok, "{message}");
                    assert_eq!(buffer[..found.length], expected);
                    let mut start = 0;
                    for (row, &end) in ends.iter().enumerate().take(5) {
                        if answered >> row & 1 == 0 {
                            assert_eq!(end, UNTOUCHED_END);
                            continue;
                        }
                        assert_eq!(&buffer[start..end], &results[row][..], "row {row}");
                        start = end;
                    }
                }
            }
        }
    }
    let photos = Photos::new(false);
    for start in [0, 1] {
        for n in [0, 1, 2] {
            photos_found_and_written(&photos, Some((start, n)));
        }
    }
}

/// `b+` by `<\&>` from a start: a scratch area too short for the longest
/// string in place fails the find and the write, for every match and for
/// the first; a buffer shorter than the length found fails the write; and
/// a write given every match where its find took the first, whose results
/// are longer, fails where they pass the buffer, writing nothing past it.
/// Each failure but the last writes nothing; a word past the mask, a null
/// compiled value and a mask of another row count fail too. A NULL row and
/// a row not selected need no room.
#[test]
fn regexp_from_a_start_with_too_little_room() {
    let long = "b".repeat(70);
    let strings = vec![
        Some(format!("a{long}cb").into_bytes()),
        None,
        Some(b"abcb".to_vec()),
        Some("x".repeat(200).into_bytes()),
    ];
    let selected = [true, true, true, false];
    let forms = Forms::new(&strings, &[false; 4], &selected);
    let (datums, bytes) = (forms.datums(), forms.bytes());
    let rows = Rows::of(&selected);
    let (compiled, _) = compile(b"b+", br"<\&>");
    let untouched = UNTOUCHED_MASK & 0b1111;
    for as_bytes in [false, true] {
        let column = arg_of(&datums, &bytes, as_bytes);
        for (n, length) in [(0, 77 + 8), (1, 75 + 6)] {
            // The longest string in place has 73 bytes: two words.
            let short = regexp_find_from(&compiled, &column, &rows, 0, (0, n), 1, !0, 4);
            assert_eq!(short.code, Code::InvalidArgument);
            assert!(short.message.contains("scratch"), "{}", short.message);
            assert_eq!(short.length, usize::MAX);
            assert_eq!(
                [
                    short.non_nulls,
                    short.rest,
                    short.unfinished,
                    short.given_up
                ],
                [[untouched]; 4]
            );
            let found = regexp_find_from(&compiled, &column, &rows, 0, (0, n), 2, !0, 4);
            assert_eq!(found.code, Code::Ok, "{}", found.message);
            assert_eq!((found.non_nulls[0], found.rest[0]), (0b101, 0));
            assert_eq!(found.length, length);
            let answered = found.answered(&rows);
            let write = |word, words, buffer_len| {
                regexp_write_from(
                    &compiled,
                    &column,
                    &answered,
                    word,
                    (0, n),
                    words,
                    !0,
                    length,
                    buffer_len,
                )
            };
            for (words, buffer_len, what) in [(1, length, "scratch"), (2, length - 1, "buffer")] {
                let (code, message, buffer, ends) = write(0, words, buffer_len);
                assert_eq!(code, Code::InvalidArgument);
                assert!(message.contains(what), "{message}");
                assert!(buffer.iter().all(|&byte| byte == 0xAA));
                assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
            }
            let (code, message, buffer, ends) = write(0, 2, length);
            assert_eq!(code, Code::Ok, "{message}");
            let (first, second) = if n == 0 {
                (format!("a<{long}>c<b>"), "a<b>c<b>")
            } else {
                (format!("a<{long}>cb"), "a<b>cb")
            };
            assert_eq!(&buffer[..ends[0]], first.as_bytes());
            assert_eq!(&buffer[ends[0]..ends[2]], second.as_bytes());
            assert_eq!(
                (ends[1], ends[3], ends[2]),
                (UNTOUCHED_END, UNTOUCHED_END, length)
            );
            assert!(buffer[length..].iter().all(|&byte| byte == 0xAA));
            // Word 1 of a mask of 4 rows.
            let past = regexp_find_from(&compiled, &column, &rows, 1, (0, n), 2, !0, 4);
            assert_eq!(
                (past.code, past.length),
                (Code::InvalidArgument, usize::MAX)
            );
            let (code, _, buffer, ends) = write(1, 2, length);
            assert_eq!(code, Code::InvalidArgument);
            assert!(buffer.iter().all(|&byte| byte == 0xAA));
            assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
            // Masks of 3 rows for a selection of 4.
            let other = regexp_find_from(&compiled, &column, &rows, 0, (0, n), 2, !0, 3);
            assert_eq!(
                (other.code, other.length),
                (Code::InvalidArgument, usize::MAX)
            );
            // A null compiled value, what a refused pattern gives.
            let null = Compiled(ptr::null_mut());
            let nothing = regexp_find_from(&null, &column, &rows, 0, (0, n), 2, !0, 4);
            assert_eq!(
                (nothing.code, nothing.length),
                (Code::InvalidArgument, usize::MAX)
            );
            assert_eq!(nothing.non_nulls, [untouched]);
            let (code, _, buffer, ends) =
                regexp_write_from(&null, &column, &answered, 0, (0, n), 2, !0, length, length);
            assert_eq!(code, Code::InvalidArgument);
            assert!(buffer.iter().all(|&byte| byte == 0xAA));
            assert!(ends.iter().all(|&end| end == UNTOUCHED_END));
        }
        // The find of the first match, the write of every one: its
        // results of 85 bytes pass the buffer of 81.
        let found = regexp_find_from(&compiled, &column, &rows, 0, (0, 1), 2, !0, 4);
        let answered = found.answered(&rows);
        let (code, message, buffer, _) = regexp_write_from(
            &compiled,
            &column,
            &answered,
            0,
            (0, 0),
            2,
            !0,
            found.length,
            found.length,
        );
        assert_eq!(code, Code::InvalidArgument);
        assert!(message.contains("buffer"), "{message}");
        assert!(buffer[found.length..].iter().all(|&byte| byte == 0xAA));
    }
}
