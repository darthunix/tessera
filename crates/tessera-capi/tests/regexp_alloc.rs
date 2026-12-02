//! The find and the write of a word of regular expressions take no
//! memory: with `--cfg count_allocations` the test links the allocator of
//! `alloc-count`, which counts each thread's allocations; without it, as
//! in the workspace's own runs, the same calls run uncounted. Only
//! compiling a pattern allocates.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use std::ptr;

use tessera_capi::c::{
    BytesColumn, Code, DatumColumn, Mask, Status, TextArg, tess_regex_compile, tess_regex_free,
    tess_text_regexp_find, tess_text_regexp_write,
};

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

/// A word of strings, a `NULL` among them, in the bytes form and as
/// `Datum` values with 1-byte headers, found and written by a pattern of
/// groups and a replacement that names them: neither call allocates.
#[test]
fn a_word_is_found_and_written_without_memory() {
    let strings: [Option<&[u8]>; 4] = [
        Some(b"http://www.example.com/a"),
        None,
        Some(b"ftp://x/"),
        Some(b""),
    ];
    let nrows = strings.len();
    let isnull = strings.map(|string| string.is_none());
    // Each varlena in words of its own, a 1-byte header before its bytes.
    let varlenas: Vec<Vec<u64>> = strings
        .iter()
        .map(|string| {
            let string = string.unwrap_or_default();
            let mut bytes = vec![(((string.len() + 1) << 1) | 1) as u8];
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
    let data = strings.map(|string| string.unwrap_or_default().as_ptr());
    let lengths = strings.map(|string| string.unwrap_or_default().len() as u32);
    let bytes = BytesColumn {
        nrows: nrows as i32,
        isnull: isnull.as_ptr(),
        data: data.as_ptr(),
        lengths: lengths.as_ptr(),
        ..BytesColumn::EMPTY
    };
    let (pattern, replacement) = (r"^([a-z]+)://([a-z.]+)/", r"\2 by \1: \&");
    let mut regex = ptr::null_mut();
    let mut memory = 0;
    let mut status = Status::new();
    // SAFETY: local byte strings, places and status.
    let code = unsafe {
        tess_regex_compile(
            pattern.as_ptr().cast(),
            pattern.len(),
            replacement.as_ptr().cast(),
            replacement.len(),
            &raw mut regex,
            &raw mut memory,
            &raw mut status,
        )
    };
    assert_eq!(code, Code::Ok, "{}", status.message());
    assert!(!regex.is_null());
    for column in [
        TextArg {
            column: &datums,
            scalar: 0,
            bytes: ptr::null(),
        },
        TextArg {
            column: ptr::null(),
            scalar: 0,
            bytes: &bytes,
        },
    ] {
        let mut selection = [0b1111_u64];
        let rows = Mask {
            nrows: nrows as i32,
            bits: selection.as_mut_ptr(),
        };
        let (mut non_null_words, mut rest_words) = ([0_u64], [0_u64]);
        let mut non_nulls = Mask {
            nrows: nrows as i32,
            bits: non_null_words.as_mut_ptr(),
        };
        let mut rest = Mask {
            nrows: nrows as i32,
            bits: rest_words.as_mut_ptr(),
        };
        let mut scratch = [0_u64; 2];
        let mut length = 0;
        // SAFETY: a compiled value, local arguments, masks, scratch area
        // and status.
        let code = quiet(|| unsafe {
            tess_text_regexp_find(
                regex,
                &column,
                &rows,
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                &raw mut length,
                &mut non_nulls,
                &mut rest,
                &raw mut status,
            )
        });
        assert_eq!(code, Code::Ok, "{}", status.message());
        assert_eq!((non_null_words[0], rest_words[0]), (0b1101, 0));
        let mut buffer = vec![0_u8; length];
        let mut ends = [0_usize; 64];
        // SAFETY: as above, with a local buffer and slots.
        let code = quiet(|| unsafe {
            tess_text_regexp_write(
                regex,
                &column,
                &rows,
                0,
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
        assert_eq!(ends[3], length);
    }
    // SAFETY: the value of the compile above, freed once.
    unsafe { tess_regex_free(regex) };
}

/// An allocation under [`quiet`] fails the test.
#[cfg(count_allocations)]
#[test]
#[should_panic(expected = "took memory")]
fn an_allocation_of_a_call_is_seen() {
    quiet(|| std::hint::black_box(vec![0_u8; 8]));
}
