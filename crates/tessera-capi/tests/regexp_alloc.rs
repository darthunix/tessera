//! The find, the write, the find from a start and its write, the filter
//! and the match of a word of regular expressions take no memory, of a
//! pattern compiled with regard to case or without it, and by the classes
//! of a collation: with
//! `--cfg count_allocations` the test links the allocator of
//! `alloc-count`, which counts each thread's allocations; without it, as
//! in the workspace's own runs, the same calls run uncounted. Only
//! compiling a pattern allocates. Under Miri, which counts nothing, the
//! patterns by the classes are left out: they reach no path of reading
//! that the tests of `text.rs` do not, and take minutes to compile there.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use std::ptr;

use tessera_capi::c::{
    BytesColumn, Code, DatumColumn, Mask, REGEX_CASE_INSENSITIVE, REGEX_CLASSES, RegexCollation,
    Status, TessRegex, TextArg, tess_regex_compile, tess_regex_compile_filter, tess_regex_free,
    tess_text_regexp_filter, tess_text_regexp_find, tess_text_regexp_find_from,
    tess_text_regexp_match, tess_text_regexp_write, tess_text_regexp_write_from,
};
use tessera_kernels::varlena;

#[cfg(count_allocations)]
use alloc_count::allocations;

/// No allocation is counted without the allocator of `alloc-count`.
#[cfg(not(count_allocations))]
fn allocations() -> usize {
    0
}

/// Run `call`, a call of an entry point, and check that it allocates
/// nothing.
#[track_caller]
fn quiet<T>(call: impl FnOnce() -> T) -> T {
    let before = allocations();
    let out = call();
    assert_eq!(allocations(), before, "an entry point took memory");
    out
}

/// The strings of the tests, a `NULL` among them; the one at
/// [`COMPRESSED`] is compressed among the `Datum`s.
const STRINGS: [Option<&[u8]>; 5] = [
    Some(b"http://www.example.com/a"),
    None,
    Some(b"ftp://x/"),
    Some(b""),
    Some(b"http://z.ru/"),
];

/// The row of [`STRINGS`] whose `Datum` is the header of a compressed
/// value, never read in place, and whose string the bytes form holds.
const COMPRESSED: usize = 4;

/// Run `body` over the column of [`STRINGS`] as `Datum` values with
/// 1-byte headers, each varlena in words of its own, and in the bytes
/// form, with the rows a call leaves in `rest` in that form.
fn each_form(mut body: impl FnMut(&TextArg, u64)) {
    let nrows = STRINGS.len();
    let isnull = STRINGS.map(|string| string.is_none());
    // Each varlena in words of its own, a 1-byte header before its bytes.
    let varlenas: Vec<Vec<u64>> = STRINGS
        .iter()
        .enumerate()
        .map(|(row, string)| {
            if row == COMPRESSED {
                // A 4-byte header of a compressed value.
                let mut word = [0_u8; 8];
                word[..4].copy_from_slice(&varlena::compressed_header(12));
                return vec![u64::from_ne_bytes(word)];
            }
            let string = string.unwrap_or_default();
            let mut bytes = vec![varlena::short_header(string.len() + 1)];
            bytes.extend_from_slice(string);
            let mut words = vec![0_u64; bytes.len().div_ceil(8)];
            // SAFETY: the words hold at least as many bytes as the varlena.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), words.as_mut_ptr().cast(), bytes.len());
            }
            words
        })
        .collect();
    let values: Vec<u64> = varlenas
        .iter()
        .map(|words| words.as_ptr().expose_provenance() as u64)
        .collect();
    let datums = DatumColumn {
        values: values.as_ptr(),
        isnull: isnull.as_ptr(),
        nrows: nrows as i32,
        ..DatumColumn::EMPTY
    };
    let data = STRINGS.map(|string| string.unwrap_or_default().as_ptr());
    let lengths = STRINGS.map(|string| string.unwrap_or_default().len() as u32);
    let bytes = BytesColumn {
        nrows: nrows as i32,
        isnull: isnull.as_ptr(),
        data: data.as_ptr(),
        lengths: lengths.as_ptr(),
        ..BytesColumn::EMPTY
    };
    body(
        &TextArg {
            column: &datums,
            scalar: 0,
            bytes: ptr::null(),
        },
        1 << COMPRESSED,
    );
    body(
        &TextArg {
            column: ptr::null(),
            scalar: 0,
            bytes: &bytes,
        },
        0,
    );
}

/// The selection of every row of [`STRINGS`].
const ALL: u64 = 0b11111;

/// A slot of bounds or of ends before a call, which the slots of the rows
/// it does not write keep.
const UNTOUCHED: usize = usize::MAX - 7;

/// A mask of the rows of [`STRINGS`] over `words`.
fn mask(words: &mut [u64; 1]) -> Mask {
    Mask {
        nrows: STRINGS.len() as i32,
        bits: words.as_mut_ptr(),
    }
}

/// The classes of `C`'s letters, digits and spaces: `alnum`, `alpha`,
/// `digit`, `space` and `upper`, the codes 0, 1, 2, 7 and 8, by ranges of
/// ASCII; and `alnum` with `é` besides, as a collation of Unicode holds
/// it.
const CLASSES: [[u32; 3]; 9] = [
    [0, 0x30, 0x39],
    [0, 0x41, 0x5A],
    [0, 0x61, 0x7A],
    [1, 0x41, 0x5A],
    [1, 0x61, 0x7A],
    [2, 0x30, 0x39],
    [7, 0x09, 0x0D],
    [7, 0x20, 0x20],
    [8, 0x41, 0x5A],
];
const WIDE_ALNUM: [[u32; 3]; 4] = [
    [0, 0x30, 0x39],
    [0, 0x41, 0x5A],
    [0, 0x61, 0x7A],
    [0, 0xE9, 0xE9],
];

/// A pattern compiled by `tess_regex_compile`, or for a filter by
/// `tess_regex_compile_filter` without a replacement, a value the caller
/// frees, by `flags` and a description of the cases of ASCII under `C`
/// and of the classes of [`CLASSES`].
fn compile(pattern: &str, replacement: Option<&str>, flags: u32) -> *mut TessRegex {
    compile_by(pattern, replacement, flags, &CLASSES, 0b1_1000_0111)
}

/// [`compile`] by the rows of classes `classes`, those `given` gives.
fn compile_by(
    pattern: &str,
    replacement: Option<&str>,
    flags: u32,
    classes: &[[u32; 3]],
    given: u32,
) -> *mut TessRegex {
    let rows: Vec<[u32; 3]> = (0..=0x7f_u8)
        .map(|c| [c, c.to_ascii_lowercase(), c.to_ascii_uppercase()].map(u32::from))
        .collect();
    let collation = RegexCollation {
        struct_size: size_of::<RegexCollation>(),
        cases: rows.as_ptr(),
        ncases: rows.len(),
        classes: classes.as_ptr(),
        nclasses: classes.len(),
        given,
    };
    let mut regex = ptr::null_mut();
    let mut memory = 0;
    let mut status = Status::new();
    // SAFETY: local byte strings, description, places and status.
    let code = unsafe {
        match replacement {
            Some(replacement) => tess_regex_compile(
                pattern.as_ptr().cast(),
                pattern.len(),
                replacement.as_ptr().cast(),
                replacement.len(),
                flags,
                &collation,
                &raw mut regex,
                &raw mut memory,
                &raw mut status,
            ),
            None => tess_regex_compile_filter(
                pattern.as_ptr().cast(),
                pattern.len(),
                flags,
                &collation,
                &raw mut regex,
                &raw mut memory,
                &raw mut status,
            ),
        }
    };
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert!(!regex.is_null());
    regex
}

/// A word of strings in both forms, one compressed among the `Datum`s,
/// found and written by a pattern of groups and a replacement that names
/// them, by the pattern in capitals without regard to case, and by one of
/// `\w` by the classes: neither call allocates.
#[test]
fn a_word_is_found_and_written_without_memory() {
    for (pattern, flags) in [
        (r"^([a-z]+)://([a-z.]+)/", 0),
        (r"^([A-Z]+)://([A-Z.]+)/", REGEX_CASE_INSENSITIVE),
        (r"^(\w+)://([^/]+)/", REGEX_CLASSES),
    ] {
        if cfg!(miri) && flags & REGEX_CLASSES != 0 {
            continue;
        }
        found_and_written(compile(pattern, Some(r"\2 by \1: \&"), flags));
    }
}

/// The calls of [`a_word_is_found_and_written_without_memory`] by
/// `regex`, a value of [`compile`], which they free.
fn found_and_written(regex: *mut TessRegex) {
    let mut status = Status::new();
    each_form(|column, other| {
        let mut selection = [ALL];
        let (mut non_null_words, mut rest_words) = ([0_u64], [0_u64]);
        let (mut unfinished_words, mut given_up_words) = ([0_u64], [0_u64]);
        let mut scratch = [0_u64; 2];
        let mut length = 0;
        // SAFETY: a compiled value, local arguments, masks, scratch area
        // and status.
        let code = quiet(|| unsafe {
            tess_text_regexp_find(
                regex,
                column,
                &mask(&mut selection),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                &raw mut length,
                &mut mask(&mut non_null_words),
                &mut mask(&mut rest_words),
                &mut mask(&mut unfinished_words),
                &mut mask(&mut given_up_words),
                &raw mut status,
            )
        });
        assert_eq!(code, Code::Ok, "{}", status.message());
        assert_eq!(
            (non_null_words[0], rest_words[0], unfinished_words[0]),
            (0b11101, other, 0)
        );
        assert_eq!(given_up_words[0], 0);
        let mut answered = [0b11101 & !other];
        let mut buffer = vec![0_u8; length];
        let mut ends = [UNTOUCHED; 64];
        // SAFETY: as above, with a local buffer and slots.
        let code = quiet(|| unsafe {
            tess_text_regexp_write(
                regex,
                column,
                &mask(&mut answered),
                0,
                usize::MAX,
                length,
                buffer.as_mut_ptr(),
                buffer.len(),
                ends.as_mut_ptr(),
                &raw mut status,
            )
        });
        assert_eq!(code, Code::Ok, "{}", status.message());
        assert_eq!(
            &buffer[..ends[0]],
            b"www.example.com by http: http://www.example.com/a"
        );
        assert_eq!(&buffer[ends[0]..ends[2]], b"x by ftp: ftp://x/");
        assert_eq!(ends[3], ends[2]);
        if other == 0 {
            assert_eq!(&buffer[ends[3]..ends[4]], b"z.ru by http: http://z.ru/");
            assert_eq!(ends[4], length);
        } else {
            assert_eq!((ends[3], ends[4]), (length, UNTOUCHED));
        }
    });
    // SAFETY: a value of `compile`, the caller's, freed once.
    unsafe { tess_regex_free(regex) };
}

/// A word of strings in both forms, one compressed among the `Datum`s,
/// found from a start and written, for every match from the first
/// character, for the second match from the second, and for the first
/// match from the second and from the tenth, by `[a-z]+` and `<\&>`: no
/// call allocates.
#[test]
fn a_word_is_found_from_a_start_and_written_without_memory() {
    let regex = compile("[a-z]+", Some(r"<\&>"), 0);
    let mut status = Status::new();
    each_form(|column, other| {
        for ((start, n), results) in [
            (
                (0, 0),
                [
                    &b"<http>://<www>.<example>.<com>/<a>"[..],
                    b"<ftp>://<x>/",
                    b"",
                    b"<http>://<z>.<ru>/",
                ],
            ),
            (
                (1, 2),
                [
                    b"http://<www>.example.com/a",
                    b"ftp://<x>/",
                    b"",
                    b"http://<z>.ru/",
                ],
            ),
            (
                (1, 1),
                [
                    b"h<ttp>://www.example.com/a",
                    b"f<tp>://x/",
                    b"",
                    b"h<ttp>://z.ru/",
                ],
            ),
            (
                (9, 1),
                [
                    b"http://ww<w>.example.com/a",
                    b"ftp://x/",
                    b"",
                    b"http://z.<ru>/",
                ],
            ),
        ] {
            let mut selection = [ALL];
            let (mut non_null_words, mut rest_words) = ([0_u64], [0_u64]);
            let (mut unfinished_words, mut given_up_words) = ([0_u64], [0_u64]);
            let mut scratch = [0_u64; 2];
            let mut length = 0;
            // SAFETY: a compiled value, local arguments, masks, scratch
            // area and status.
            let code = quiet(|| unsafe {
                tess_text_regexp_find_from(
                    regex,
                    column,
                    &mask(&mut selection),
                    0,
                    start,
                    n,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    usize::MAX,
                    &raw mut length,
                    &mut mask(&mut non_null_words),
                    &mut mask(&mut rest_words),
                    &mut mask(&mut unfinished_words),
                    &mut mask(&mut given_up_words),
                    &raw mut status,
                )
            });
            assert_eq!(code, Code::Ok, "{}", status.message());
            assert_eq!((non_null_words[0], rest_words[0]), (0b11101, other));
            assert_eq!((unfinished_words[0], given_up_words[0]), (0, 0));
            let mut answered = [0b11101 & !other];
            let mut buffer = vec![0_u8; length];
            let mut ends = [UNTOUCHED; 64];
            // SAFETY: as above, with a local buffer and slots.
            let code = quiet(|| unsafe {
                tess_text_regexp_write_from(
                    regex,
                    column,
                    &mask(&mut answered),
                    0,
                    start,
                    n,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    usize::MAX,
                    length,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    ends.as_mut_ptr(),
                    &raw mut status,
                )
            });
            assert_eq!(code, Code::Ok, "{}", status.message());
            assert_eq!(&buffer[..ends[0]], results[0]);
            assert_eq!(&buffer[ends[0]..ends[2]], results[1]);
            assert_eq!(ends[3], ends[2]);
            if other == 0 {
                assert_eq!(&buffer[ends[3]..ends[4]], results[3]);
                assert_eq!(ends[4], length);
            } else {
                assert_eq!((ends[3], ends[4]), (length, UNTOUCHED));
            }
        }
    });
    // SAFETY: the value of the compile above, freed once.
    unsafe { tess_regex_free(regex) };
}

/// A word of strings in both forms, one compressed among the `Datum`s,
/// filtered, also negated, by a pattern with a quantified group that only
/// a filter takes, and matched by a pattern of two groups, by both in
/// capitals without regard to case, by both of `\w` by the classes, and of
/// `[[:upper:]]` by the classes without regard to case: no call
/// allocates.
#[test]
fn a_word_is_filtered_and_matched_without_memory() {
    for (filter, pieces, flags) in [
        (r"^([a-z]+)://(www\.)?[a-z]", r"^([a-z]+)://([a-z.]+)/", 0),
        (
            r"^([A-Z]+)://(WWW\.)?[A-Z]",
            r"^([A-Z]+)://([A-Z.]+)/",
            REGEX_CASE_INSENSITIVE,
        ),
        (r"^(\w+)://(www\.)?\w", r"^(\w+)://([^/]+)/", REGEX_CLASSES),
        (
            r"^([[:upper:]]+)://(WWW\.)?[[:upper:]]",
            r"^([[:upper:]]+)://([^/]+)/",
            REGEX_CLASSES | REGEX_CASE_INSENSITIVE,
        ),
    ] {
        if cfg!(miri) && flags & REGEX_CLASSES != 0 {
            continue;
        }
        filtered_and_matched(
            compile(filter, None, flags),
            compile(pieces, Some(""), flags),
        );
    }
}

/// The calls of [`a_word_is_filtered_and_matched_without_memory`] by
/// `filter` and `pieces`, values of [`compile`], which they free.
fn filtered_and_matched(filter: *mut TessRegex, pieces: *mut TessRegex) {
    let mut status = Status::new();
    each_form(|column, other| {
        let mut scratch = [0_u64; 2];
        // Rows 0, 2 and 4 match, the last unless it is compressed.
        let matching = 0b10101 & !other;
        for (negate, kept) in [(false, matching), (true, 0b01000)] {
            let mut selection = [ALL];
            let (mut rest_words, mut unfinished_words) = ([0_u64], [0_u64]);
            let mut given_up_words = [0_u64];
            // SAFETY: a compiled value, local arguments, masks, scratch
            // area and status.
            let code = quiet(|| unsafe {
                tess_text_regexp_filter(
                    filter,
                    column,
                    negate,
                    &mut mask(&mut selection),
                    0,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    usize::MAX,
                    &mut mask(&mut rest_words),
                    &mut mask(&mut unfinished_words),
                    &mut mask(&mut given_up_words),
                    &raw mut status,
                )
            });
            assert_eq!(code, Code::Ok, "{}", status.message());
            assert_eq!(
                (selection[0], rest_words[0], unfinished_words[0]),
                (kept, other, 0)
            );
            assert_eq!(given_up_words[0], 0);
        }
        let mut selection = [ALL];
        let (mut matched_words, mut rest_words) = ([0_u64], [0_u64]);
        let (mut unfinished_words, mut given_up_words) = ([0_u64], [0_u64]);
        let mut bounds = vec![UNTOUCHED; 128 * 2];
        let mut count = 0;
        // SAFETY: as above, with local slots and a place for the pieces.
        let code = quiet(|| unsafe {
            tess_text_regexp_match(
                pieces,
                column,
                &mask(&mut selection),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                bounds.as_mut_ptr(),
                bounds.len(),
                &raw mut count,
                &mut mask(&mut matched_words),
                &mut mask(&mut rest_words),
                &mut mask(&mut unfinished_words),
                &mut mask(&mut given_up_words),
                &raw mut status,
            )
        });
        assert_eq!(code, Code::Ok, "{}", status.message());
        assert_eq!(
            (matched_words[0], rest_words[0], unfinished_words[0], count),
            (matching, other, 0, 2)
        );
        assert_eq!(given_up_words[0], 0);
        assert_eq!(
            (&bounds[..4], &bounds[8..12]),
            (&[0, 4, 7, 22][..], &[0, 3, 6, 7][..])
        );
        let last = if other == 0 {
            [0, 4, 7, 11]
        } else {
            [UNTOUCHED; 4]
        };
        assert_eq!(bounds[16..20], last);
    });
    // SAFETY: values of `compile`, the caller's, each freed once.
    unsafe {
        tess_regex_free(filter);
        tess_regex_free(pieces);
    }
}

/// A word of rows given up past ASCII, `é photo` and `photo é` among `a
/// photo`, `é x`, which lacks `photo`, and `x`, in the bytes form, found
/// and written, filtered and matched by `\y(ph)oto\y` by an `alnum` that
/// holds `é`: the rows with `é` that the search walks are given up, the
/// others answered, and no call allocates.
#[test]
fn a_word_with_rows_given_up_without_memory() {
    let strings: [&[u8]; 5] = [
        "\u{e9} photo".as_bytes(),
        b"a photo",
        "\u{e9} x".as_bytes(),
        "photo \u{e9}".as_bytes(),
        b"x",
    ];
    let isnull = [false; 5];
    let data = strings.map(<[u8]>::as_ptr);
    let lengths = strings.map(|string| string.len() as u32);
    let bytes = BytesColumn {
        nrows: 5,
        isnull: isnull.as_ptr(),
        data: data.as_ptr(),
        lengths: lengths.as_ptr(),
        ..BytesColumn::EMPTY
    };
    let column = TextArg {
        column: ptr::null(),
        scalar: 0,
        bytes: &bytes,
    };
    let pattern = r"\y(ph)oto\y";
    let by_wide = |replacement| compile_by(pattern, replacement, REGEX_CLASSES, &WIDE_ALNUM, 1);
    let (finder, filter, pieces) = (by_wide(Some(r"<\1>")), by_wide(None), by_wide(Some("")));
    let mut status = Status::new();
    let (given_up, answered) = (0b01001, 0b10110);
    let mut scratch = [0_u64; 1];
    let mut selection = [ALL];
    let (mut non_nulls, mut rest) = ([0_u64], [0_u64]);
    let (mut unfinished, mut gave_up) = ([0_u64], [0_u64]);
    let mut length = 0;
    // SAFETY: a compiled value, local arguments, masks, scratch area and
    // status.
    let code = quiet(|| unsafe {
        tess_text_regexp_find(
            finder,
            &column,
            &mask(&mut selection),
            0,
            scratch.as_mut_ptr(),
            scratch.len(),
            usize::MAX,
            &raw mut length,
            &mut mask(&mut non_nulls),
            &mut mask(&mut rest),
            &mut mask(&mut unfinished),
            &mut mask(&mut gave_up),
            &raw mut status,
        )
    });
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert_eq!(
        (non_nulls[0], rest[0], unfinished[0], gave_up[0]),
        (ALL, 0, 0, given_up)
    );
    let mut rows = [answered];
    let mut buffer = vec![0_u8; length];
    let mut ends = [UNTOUCHED; 64];
    // SAFETY: as above, with a local buffer and slots.
    let code = quiet(|| unsafe {
        tess_text_regexp_write(
            finder,
            &column,
            &mask(&mut rows),
            0,
            usize::MAX,
            length,
            buffer.as_mut_ptr(),
            buffer.len(),
            ends.as_mut_ptr(),
            &raw mut status,
        )
    });
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert_eq!(&buffer[..], "a <ph>\u{e9} xx".as_bytes());
    for (negate, kept) in [(false, 0b00010), (true, 0b10100)] {
        let mut selection = [ALL];
        let (mut rest, mut unfinished, mut gave_up) = ([0_u64], [0_u64], [0_u64]);
        // SAFETY: as above.
        let code = quiet(|| unsafe {
            tess_text_regexp_filter(
                filter,
                &column,
                negate,
                &mut mask(&mut selection),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                &mut mask(&mut rest),
                &mut mask(&mut unfinished),
                &mut mask(&mut gave_up),
                &raw mut status,
            )
        });
        assert_eq!(code, Code::Ok, "{}", status.message());
        assert_eq!(
            (selection[0], unfinished[0], gave_up[0]),
            (kept, 0, given_up)
        );
    }
    let mut selection = [ALL];
    let (mut matched, mut rest) = ([0_u64], [0_u64]);
    let (mut unfinished, mut gave_up) = ([0_u64], [0_u64]);
    let mut bounds = vec![UNTOUCHED; 128];
    let mut count = 0;
    // SAFETY: as above, with local slots and a place for the pieces.
    let code = quiet(|| unsafe {
        tess_text_regexp_match(
            pieces,
            &column,
            &mask(&mut selection),
            0,
            scratch.as_mut_ptr(),
            scratch.len(),
            usize::MAX,
            bounds.as_mut_ptr(),
            bounds.len(),
            &raw mut count,
            &mut mask(&mut matched),
            &mut mask(&mut rest),
            &mut mask(&mut unfinished),
            &mut mask(&mut gave_up),
            &raw mut status,
        )
    });
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert_eq!((matched[0], gave_up[0], count), (0b00010, given_up, 1));
    assert_eq!(bounds[..4], [UNTOUCHED, UNTOUCHED, 2, 4]);
    // SAFETY: values of `compile_by`, each freed once.
    unsafe {
        tess_regex_free(finder);
        tess_regex_free(filter);
        tess_regex_free(pieces);
    }
}

/// An allocation under [`quiet`] fails the test.
#[cfg(count_allocations)]
#[test]
#[should_panic(expected = "took memory")]
fn an_allocation_of_a_call_is_seen() {
    quiet(|| std::hint::black_box(vec![0_u8; 8]));
}
