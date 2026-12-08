use std::ffi::c_char;
use std::ptr;

use datum_arrow::oid;

use super::group::tests::{Failed, bytes, group_of, rows, start, texts, values};
use super::group::{GroupHandle, tess_parquet_group_free};
use super::*;
use crate::testing::{self, Column, Values};
use crate::values::*;
use crate::write::MAX_COLUMNS;
use arrow_array::Array;
use arrow_array::cast::AsArray;

pub(super) fn status() -> Status {
    Status {
        sqlstate: [0; 6],
        row: -1,
        message: [0; MESSAGE_SIZE],
    }
}

pub(super) fn text(chars: &[c_char]) -> String {
    chars
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8 as char)
        .collect()
}

pub(super) fn open(path: &std::path::Path) -> *mut FileHandle {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(unsafe {
        tess_parquet_open(
            bytes.as_ptr().cast(),
            bytes.len(),
            ptr::null(),
            &mut out,
            &mut st,
        )
    });
    out
}

pub(super) fn column(
    file: *const FileHandle,
    name: &str,
    type_oid: u32,
    utf8: i32,
) -> Result<*mut ColumnHandle, String> {
    let mut out = ptr::null_mut();
    let mut st = status();
    let ok = unsafe {
        tess_parquet_column(
            file,
            name.as_ptr().cast(),
            name.len(),
            type_oid,
            -1,
            -1,
            utf8,
            true,
            &mut out,
            &mut st,
        )
    };
    if ok { Ok(out) } else { Err(text(&st.sqlstate)) }
}

fn reader(file: *const FileHandle, col: *const ColumnHandle, rows: usize) -> *mut ReaderHandle {
    let selection = vec![u64::MAX; mask_words(rows)];
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(unsafe {
        tess_parquet_reader(
            file,
            col,
            0,
            selection.as_ptr(),
            selection.len(),
            64,
            &mut out,
            &mut st,
        )
    });
    out
}

fn reader_of(
    file: *const FileHandle,
    col: *const ColumnHandle,
    rows: usize,
    batch: usize,
) -> *mut ReaderHandle {
    let selection = vec![u64::MAX; mask_words(rows)];
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(unsafe {
        tess_parquet_reader(
            file,
            col,
            0,
            selection.as_ptr(),
            selection.len(),
            batch,
            &mut out,
            &mut st,
        )
    });
    out
}

fn read(r: *mut ReaderHandle, len: usize, asked: &[u64]) -> usize {
    let mut held = vec![0u64; mask_words(len)];
    let mut count = 0usize;
    let mut st = status();
    assert!(unsafe {
        tess_parquet_read(
            r,
            0,
            len,
            asked.as_ptr(),
            asked.len(),
            held.as_mut_ptr(),
            held.len(),
            &mut count,
            &mut st,
        )
    });
    count
}

#[test]
fn a_file_its_groups_and_a_column_of_integers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    testing::write(
        &path,
        &[Column::new(
            "a",
            Values::Int32(vec![Some(-1), None, Some(3), Some(4), Some(5)]),
        )],
        3,
        false,
    )
    .unwrap();
    let file = open(&path);
    let mut identity = CIdentity::default();
    let (mut groups, mut nrows) = (0usize, 0u64);
    let mut st = status();
    assert!(unsafe {
        tess_parquet_file_info(file, &mut identity, &mut groups, &mut nrows, &mut st)
    });
    assert_eq!(
        (groups, nrows, identity.size),
        (2, 5, std::fs::metadata(&path).unwrap().len())
    );
    let mut first = 0u64;
    assert!(unsafe { tess_parquet_group_rows(file, 0, &mut first, &mut st) });
    assert_eq!(first, 3);
    assert!(!unsafe { tess_parquet_group_rows(file, 2, &mut first, &mut st) });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(unsafe { tess_parquet_check(file, &mut st) });

    let col = column(file, "a", oid::INT8, -1).unwrap();
    let group = group_of(file, &[col], 3);
    start(group, None).unwrap();
    let all = [u64::MAX];
    assert_eq!(
        values(group, 0, &rows(0, 3, None, 0, 3, &all)),
        Ok((vec![Some((-1i64) as u64), None, Some(3)], true))
    );
    unsafe {
        tess_parquet_group_free(group);
        tess_parquet_column_free(col);
    }

    // Opened again under the identity found first, and under another.
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut again = ptr::null_mut();
    assert!(unsafe {
        tess_parquet_open(
            bytes.as_ptr().cast(),
            bytes.len(),
            &identity,
            &mut again,
            &mut st,
        )
    });
    let other = CIdentity {
        ino: identity.ino + 1,
        ..identity
    };
    let mut third = ptr::null_mut();
    assert!(!unsafe {
        tess_parquet_open(
            bytes.as_ptr().cast(),
            bytes.len(),
            &other,
            &mut third,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "55000");
    assert!(third.is_null());
    unsafe {
        tess_parquet_file_free(again);
        tess_parquet_file_free(file);
        tess_parquet_file_free(ptr::null_mut());
    }
}

#[test]
fn errors_come_back_with_their_sqlstate() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    testing::write(&path, &[Column::int32("a", &[1])], 1, false).unwrap();
    let mut st = status();
    let mut out = ptr::null_mut();
    let missing = dir.path().join("none.parquet");
    let bytes = missing.as_os_str().as_encoded_bytes();
    assert!(!unsafe {
        tess_parquet_open(
            bytes.as_ptr().cast(),
            bytes.len(),
            ptr::null(),
            &mut out,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "58P01");
    assert!(text(&st.message).contains("could not open"));
    let file = open(&path);
    assert_eq!(column(file, "b", oid::INT4, -1).unwrap_err(), "42703");
    // A message longer than the status holds, cut and terminated; no row.
    let long = "x".repeat(400);
    let mut col = ptr::null_mut();
    assert!(!unsafe {
        tess_parquet_column(
            file,
            long.as_ptr().cast(),
            long.len(),
            oid::INT4,
            -1,
            -1,
            -1,
            true,
            &mut col,
            &mut st,
        )
    });
    assert_eq!(text(&st.message).len(), MESSAGE_SIZE - 1);
    assert!(text(&st.message).starts_with("Parquet file has no column \"xxx"));
    assert_eq!(st.row, -1);
    assert_eq!(column(file, "a", oid::INT4, 0).unwrap_err(), "22023");
    assert_eq!(column(file, "a", oid::INT2, -1).unwrap_err(), "42804");
    let mut col = ptr::null_mut();
    assert!(!unsafe {
        tess_parquet_column(
            file,
            "a".as_ptr().cast(),
            1,
            oid::INT4,
            -1,
            9,
            -1,
            true,
            &mut col,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    // A null pointer with a length, and a null file.
    assert!(!unsafe { tess_parquet_open(ptr::null(), 3, ptr::null(), &mut out, &mut st) });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(!unsafe { tess_parquet_check(ptr::null(), &mut st) });
    unsafe { tess_parquet_file_free(file) };
}

#[test]
fn a_panic_is_caught_and_the_library_stays_usable() {
    let mut st = status();
    assert!(!unsafe { tess_parquet_test_panic(&mut st) });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(text(&st.message).contains("a panic on purpose"));
    assert!(!unsafe { tess_parquet_test_panic(ptr::null_mut()) });
    // A panic while decoding a file is bytes the format cannot decode.
    let caught = unsafe {
        guard(&mut st, true, || {
            #[allow(clippy::panic)]
            {
                panic!("{}", String::from("inside the decoder"));
            }
        })
    };
    assert!(!caught);
    assert_eq!(text(&st.sqlstate), "XX001");
}

#[test]
fn the_bytes_of_an_arena() {
    let short = |len| Some((ptr::null(), len));
    assert_eq!(arena_bytes(&[]), 0);
    assert_eq!(arena_bytes(&[short(0), None, short(126)]), 1 + 127);
    // A long value aligns its header: 1 + 3 of padding + 4 + 127.
    assert_eq!(arena_bytes(&[short(0), short(127)]), 1 + 3 + 4 + 127);
    assert_eq!(arena_bytes(&[short(127), short(1)]), 4 + 127 + 2);
}

#[test]
fn the_info_of_a_column_and_a_message_cut_at_a_character() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    testing::write(
        &path,
        &[
            Column::new("a", Values::Int32(vec![Some(1), None])),
            Column::bytes("s", &[b"x", b"y"]),
        ],
        2,
        false,
    )
    .unwrap();
    let file = open(&path);
    let mut st = status();
    let mut info = ColumnInfo::default();
    let a = column(file, "a", oid::INT4, -1).unwrap();
    assert!(unsafe { tess_parquet_column_info(a, &mut info, &mut st) });
    assert!(info.bytes > 0);
    assert_eq!(
        info,
        ColumnInfo {
            gives_datums: true,
            nullable: true,
            bytes: info.bytes
        }
    );
    let s = column(file, "s", oid::TEXT, -1).unwrap();
    assert!(unsafe { tess_parquet_column_info(s, &mut info, &mut st) });
    assert!(info.bytes > 0);
    assert_eq!(
        info,
        ColumnInfo {
            gives_datums: false,
            nullable: false,
            bytes: info.bytes
        }
    );
    assert!(!unsafe { tess_parquet_column_info(s, ptr::null_mut(), &mut st) });
    // A name of two-byte characters past the message's size.
    let name = "я".repeat(200);
    let mut out = ptr::null_mut();
    assert!(!unsafe {
        tess_parquet_column(
            file,
            name.as_ptr().cast(),
            name.len(),
            oid::INT4,
            -1,
            -1,
            -1,
            true,
            &mut out,
            &mut st,
        )
    });
    let bytes: Vec<u8> = st
        .message
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    assert!(String::from_utf8(bytes.clone()).is_ok());
    assert!(bytes.len() >= MESSAGE_SIZE - 2 && bytes.len() < MESSAGE_SIZE);
    unsafe {
        tess_parquet_column_free(a);
        tess_parquet_column_free(s);
        tess_parquet_file_free(file);
    }
}

#[test]
fn outputs_the_caller_has_not_initialized() {
    use std::mem::MaybeUninit;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    testing::write(&path, &[Column::int32("a", &[1, 2])], 2, false).unwrap();
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut st = MaybeUninit::<Status>::uninit();
    let mut out = MaybeUninit::<*mut FileHandle>::uninit();
    assert!(unsafe {
        tess_parquet_open(
            bytes.as_ptr().cast(),
            bytes.len(),
            ptr::null(),
            out.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    let file = unsafe { out.assume_init() };
    let mut identity = MaybeUninit::<CIdentity>::uninit();
    let mut groups = MaybeUninit::<usize>::uninit();
    let mut rows = MaybeUninit::<u64>::uninit();
    assert!(unsafe {
        tess_parquet_file_info(
            file,
            identity.as_mut_ptr(),
            groups.as_mut_ptr(),
            rows.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    assert_eq!(
        unsafe { (groups.assume_init(), rows.assume_init()) },
        (1, 2)
    );
    // A failure fills a status the caller left uninitialized.
    assert!(!unsafe { tess_parquet_check(ptr::null(), st.as_mut_ptr()) });
    let st = unsafe { st.assume_init() };
    assert_eq!(text(&st.sqlstate), "XX000");
    unsafe { tess_parquet_file_free(file) };
}

/// A data page the decoders cannot read: a status, not a crash. The
/// writer keeps the file's time by a call Miri does not know.
#[test]
#[cfg_attr(miri, ignore)]
fn bytes_the_decoders_cannot_read_give_a_status() {
    let dir = tempfile::tempdir().unwrap();
    let mut st = status();
    let path = dir.path().join("bad.parquet");
    testing::write(
        &path,
        &[Column::int32("a", &(0..50).collect::<Vec<_>>())],
        50,
        false,
    )
    .unwrap();
    testing::head_data_page_rle_dictionary(&path, 0, 0).unwrap();
    let file = open(&path);
    let col = column(file, "a", oid::INT4, -1).unwrap();
    let r = reader(file, col, 50);
    let mut held = [0u64; 1];
    let mut count = 0usize;
    let asked = [u64::MAX >> 14];
    assert!(!unsafe {
        tess_parquet_read(
            r,
            0,
            50,
            asked.as_ptr(),
            1,
            held.as_mut_ptr(),
            1,
            &mut count,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX001");
    unsafe {
        tess_parquet_reader_free(r);
        tess_parquet_column_free(col);
        tess_parquet_file_free(file);
    }
}

/// A group ruled out through the C entry, by the statistics and by the
/// dictionary; broken calls refused.
#[test]
fn a_group_ruled_out_through_the_c_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    // Two groups: 1 and 3, then 5 and 6.
    testing::write(
        &path,
        &[Column::int32("a", &[1, 3, 1, 3, 5, 6, 5, 6])],
        4,
        true,
    )
    .unwrap();
    let file = open(&path);
    let col = column(file, "a", oid::INT4, -1).unwrap();
    let mut test = ptr::null_mut();
    let mut st = status();
    // a = 2: between the first group's least and greatest, in no row.
    assert!(unsafe {
        tess_parquet_test(
            col,
            0,
            [2i64].as_ptr(),
            [false].as_ptr(),
            1,
            &mut test,
            &mut st,
        )
    });
    let ruled_out = |group: usize, dictionary: bool| {
        let mut out = false;
        let mut st = status();
        assert!(unsafe {
            tess_parquet_group_ruled_out(file, col, group, test, dictionary, &mut out, &mut st)
        });
        out
    };
    assert!(!ruled_out(0, false));
    assert!(ruled_out(0, true));
    assert!(ruled_out(1, false));
    let mut out = false;
    let mut st = status();
    assert!(!unsafe {
        tess_parquet_group_ruled_out(file, col, 0, ptr::null(), false, &mut out, &mut st)
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(!unsafe {
        tess_parquet_group_ruled_out(file, col, 0, test, false, ptr::null_mut(), &mut st)
    });
    unsafe {
        tess_parquet_test_free(test);
        tess_parquet_column_free(col);
        tess_parquet_file_free(file);
    }
}

/// The kinds of comparison as the header numbers them.
#[test]
fn comparisons_by_the_header_s_kinds() {
    let kind = |strategy, negator, commuted| {
        tess_parquet_comparison(oid::INT4, oid::INT8, strategy, negator, commuted)
    };
    // TESS_PARQUET_TEST_EQ, _NE, _LT, _LE, _GT and _GE.
    assert_eq!(kind(3, 0, false), 0);
    assert_eq!(kind(0, 3, true), 1);
    assert_eq!(kind(1, 0, false), 2);
    assert_eq!(kind(2, 0, false), 3);
    assert_eq!(kind(5, 0, false), 4);
    assert_eq!(kind(4, 0, false), 5);
    assert_eq!(kind(1, 0, true), 4);
    assert_eq!(kind(0, 1, false), -1);
    assert_eq!(
        tess_parquet_comparison(oid::DATE, oid::TIMESTAMP, 3, 0, false),
        -1
    );
}

/// A clause tested on a window that holds some of its rows, as the pass
/// over the clauses reads a later column through a reader for the rows
/// the columns before it left: a bit for each row held, in their order,
/// `NULL` failing, and every word after them clear, whatever was there.
#[test]
fn a_clause_tested_on_a_window_of_some_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let values: Vec<Option<i32>> = (0..200).map(|i| (i != 130).then_some(i)).collect();
    testing::write(
        &path,
        &[Column::new("a", Values::Int32(values))],
        200,
        false,
    )
    .unwrap();
    let file = open(&path);
    let col = column(file, "a", oid::INT4, -1).unwrap();
    // Rows 3, 64, 65, 130 (NULL) and 199 of the window of 200.
    let mut selection = vec![0u64; mask_words(200)];
    for row in [3usize, 64, 65, 130, 199] {
        selection[row / 64] |= 1 << (row % 64);
    }
    let mut r = ptr::null_mut();
    let mut st = status();
    assert!(unsafe {
        tess_parquet_reader(
            file,
            col,
            0,
            selection.as_ptr(),
            selection.len(),
            64,
            &mut r,
            &mut st,
        )
    });
    assert_eq!(read(r, 200, &selection), 5);
    let mut out = ptr::null_mut();
    assert!(unsafe {
        tess_parquet_test(
            col,
            5,
            [65i64].as_ptr(),
            [false].as_ptr(),
            1,
            &mut out,
            &mut st,
        )
    });
    let mut passed = [u64::MAX; 4];
    assert!(unsafe { tess_parquet_window_test(r, out, passed.as_mut_ptr(), 4, &mut st) });
    // a >= 65: rows 65 and 199 pass, the third and fifth held.
    assert_eq!(passed, [0b10100, 0, 0, 0]);
    unsafe { tess_parquet_test_free(out) };
    // a >= 0: every row held but the NULL, the fourth.
    assert!(unsafe {
        tess_parquet_test(
            col,
            5,
            [0i64].as_ptr(),
            [false].as_ptr(),
            1,
            &mut out,
            &mut st,
        )
    });
    let mut passed = [u64::MAX; 4];
    assert!(unsafe { tess_parquet_window_test(r, out, passed.as_mut_ptr(), 4, &mut st) });
    assert_eq!(passed, [0b10111, 0, 0, 0]);
    unsafe {
        tess_parquet_test_free(out);
        tess_parquet_reader_free(r);
        tess_parquet_column_free(col);
        tess_parquet_file_free(file);
    }
}

#[test]
fn a_clause_tested_on_the_window_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    testing::write(
        &path,
        &[Column::new(
            "a",
            Values::Int32(vec![Some(-1), None, Some(3), Some(4), Some(5)]),
        )],
        5,
        false,
    )
    .unwrap();
    let file = open(&path);
    let col = column(file, "a", oid::INT4, -1).unwrap();
    let r = reader(file, col, 5);
    assert_eq!(read(r, 5, &[0b11111]), 5);
    let test = |kind: i32, values: &[i64], nulls: &[bool]| {
        let mut out = ptr::null_mut();
        let mut st = status();
        let ok = unsafe {
            tess_parquet_test(
                col,
                kind,
                values.as_ptr(),
                nulls.as_ptr(),
                values.len(),
                &mut out,
                &mut st,
            )
        };
        if ok { Ok(out) } else { Err(text(&st.sqlstate)) }
    };
    let apply = |t: *mut TestHandle| {
        let mut passed = [u64::MAX; 2];
        let mut st = status();
        assert!(unsafe { tess_parquet_window_test(r, t, passed.as_mut_ptr(), 2, &mut st) });
        unsafe { tess_parquet_test_free(t) };
        passed
    };
    // a >= 3; a IN (-1, NULL, 4); a IS NULL; a IS NOT NULL; a = NULL.
    assert_eq!(apply(test(5, &[3], &[false]).unwrap()), [0b11100, 0]);
    assert_eq!(
        apply(test(6, &[-1, 0, 4], &[false, true, false]).unwrap()),
        [0b01001, 0]
    );
    assert_eq!(apply(test(7, &[], &[]).unwrap()), [0b00010, 0]);
    assert_eq!(apply(test(8, &[], &[]).unwrap()), [0b11101, 0]);
    assert_eq!(apply(test(0, &[3], &[true]).unwrap()), [0, 0]);
    // The values of IN out of order, and repeated past a NULL.
    assert_eq!(test(6, &[4, -1], &[false, false]).unwrap_err(), "22023");
    assert_eq!(
        test(6, &[3, 0, 3], &[false, true, false]).unwrap_err(),
        "22023"
    );
    // An unknown kind, a test of strings without bytes, a comparison of
    // no value, and null values.
    assert_eq!(test(13, &[], &[]).unwrap_err(), "XX000");
    assert_eq!(test(9, &[1], &[false]).unwrap_err(), "XX000");
    assert_eq!(test(0, &[], &[]).unwrap_err(), "XX000");
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(!unsafe { tess_parquet_test(col, 6, ptr::null(), ptr::null(), 2, &mut out, &mut st) });
    assert_eq!(text(&st.sqlstate), "XX000");
    // A test of a text column's values is refused; its NULL tests are not.
    let words = dir.path().join("s.parquet");
    testing::write(&words, &[Column::bytes("s", &[b"x"])], 1, false).unwrap();
    let text_file = open(&words);
    let s = column(text_file, "s", oid::TEXT, -1).unwrap();
    let mut st = status();
    assert!(!unsafe {
        tess_parquet_test(
            s,
            0,
            [1i64].as_ptr(),
            [false].as_ptr(),
            1,
            &mut out,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(unsafe { tess_parquet_test(s, 7, ptr::null(), ptr::null(), 0, &mut out, &mut st) });
    unsafe {
        tess_parquet_test_free(out);
        tess_parquet_test_free(ptr::null_mut());
        tess_parquet_reader_free(r);
        tess_parquet_column_free(col);
        tess_parquet_column_free(s);
        tess_parquet_file_free(file);
        tess_parquet_file_free(text_file);
    }
}

/// The tests of strings through the C entries, as the header numbers
/// their kinds: `=`, `<>`, `LIKE` and `NOT LIKE` on the window's bytes, a
/// clause with `NULL`, the patterns the reader takes, and broken calls
/// refused.
#[test]
fn tests_of_strings_through_the_c_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let strings: Vec<Option<Vec<u8>>> = [
        Some(&b"aba"[..]),
        Some(b""),
        None,
        Some(b"abba"),
        Some(b"x"),
    ]
    .iter()
    .map(|v| v.map(<[u8]>::to_vec))
    .collect();
    testing::write(&path, &[Column::new("s", Values::Bytes(strings))], 5, true).unwrap();
    let file = open(&path);
    let col = column(file, "s", oid::TEXT, -1).unwrap();
    let r = reader(file, col, 5);
    assert_eq!(read(r, 5, &[0b11111]), 5);
    let test = |kind: i32, value: Option<&[u8]>| {
        let mut out = ptr::null_mut();
        let mut st = status();
        let ok = unsafe {
            tess_parquet_bytes_test(
                col,
                kind,
                value.map_or(ptr::null(), <[u8]>::as_ptr),
                value.map_or(0, <[u8]>::len),
                value.is_none(),
                &mut out,
                &mut st,
            )
        };
        if ok { Ok(out) } else { Err(text(&st.sqlstate)) }
    };
    let apply = |t: *mut TestHandle| {
        let mut passed = [u64::MAX; 2];
        let mut st = status();
        assert!(unsafe { tess_parquet_window_test(r, t, passed.as_mut_ptr(), 2, &mut st) });
        unsafe { tess_parquet_test_free(t) };
        passed
    };
    // s = 'x'; s <> ''; s LIKE 'ab%ba'; s NOT LIKE 'a%'; s = NULL.
    assert_eq!(apply(test(9, Some(b"x")).unwrap()), [0b10000, 0]);
    assert_eq!(apply(test(10, Some(b"")).unwrap()), [0b11001, 0]);
    assert_eq!(apply(test(11, Some(b"ab%ba")).unwrap()), [0b01000, 0]);
    assert_eq!(apply(test(12, Some(b"a%")).unwrap()), [0b10010, 0]);
    assert_eq!(apply(test(9, None).unwrap()), [0, 0]);
    // A pattern the reader does not take, a kind not of strings, and
    // null bytes that are not NULL.
    assert_eq!(test(11, Some(b"a_")).unwrap_err(), "XX000");
    assert_eq!(test(6, Some(b"x")).unwrap_err(), "XX000");
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(!unsafe { tess_parquet_bytes_test(col, 9, ptr::null(), 2, false, &mut out, &mut st) });
    assert!(unsafe { tess_parquet_bytes_test(col, 9, ptr::null(), 0, false, &mut out, &mut st) });
    unsafe { tess_parquet_test_free(out) };
    assert!(unsafe { tess_parquet_like_checked(b"%a%b%".as_ptr(), 5) });
    assert!(unsafe { tess_parquet_like_checked(ptr::null(), 0) });
    assert!(!unsafe { tess_parquet_like_checked(b"a_".as_ptr(), 2) });
    assert!(!unsafe { tess_parquet_like_checked(ptr::null(), 1) });
    // A test of strings on a column of integers.
    let ints = dir.path().join("i.parquet");
    testing::write(&ints, &[Column::int32("a", &[1])], 1, false).unwrap();
    let int_file = open(&ints);
    let int_col = column(int_file, "a", oid::INT4, -1).unwrap();
    let mut st = status();
    assert!(!unsafe {
        tess_parquet_bytes_test(int_col, 9, b"1".as_ptr(), 1, false, &mut out, &mut st)
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    unsafe {
        tess_parquet_reader_free(r);
        tess_parquet_column_free(col);
        tess_parquet_column_free(int_col);
        tess_parquet_file_free(file);
        tess_parquet_file_free(int_file);
    }
}

/// `fill_rows` over 70 rows, past the first word of a mask: the rows
/// asked and not `NULL` get their places, counts and indexes, the others
/// are left; outputs of the window's length are taken and shorter ones,
/// keys shorter than the window or keys without indexes, are refused.
#[test]
fn rows_filled_over_two_words_and_short_outputs_refused() {
    let buffer: Vec<u8> = (0..140u8).collect();
    let values: Vec<&[u8]> = (0..70).map(|r| &buffer[r * 2..r * 2 + r % 3]).collect();
    let keys: Vec<i32> = (0..70i32).map(|r| r * 10).collect();
    // Rows 1, 64 and 69 asked; 64 NULL.
    let asked = [1u64 << 1, 1 | 1 << 5];
    let made = [0u64, 1];
    let mut data = vec![ptr::null::<u8>(); 70];
    let mut lengths = vec![u32::MAX; 70];
    let mut indexes = vec![-1i32; 70];
    fill_rows(
        values.len(),
        |row| values.get(row).copied(),
        &made,
        &asked,
        Some(&keys),
        &mut data,
        &mut lengths,
        Some(&mut indexes),
    )
    .unwrap();
    for row in 0..70 {
        if row == 1 || row == 69 {
            assert_eq!(lengths[row] as usize, values[row].len(), "row {row}");
            assert_eq!(indexes[row], keys[row]);
            if values[row].is_empty() {
                assert!(ptr::eq(data[row], &EMPTY));
            } else {
                assert_eq!(data[row], values[row].as_ptr());
            }
        } else {
            assert!(data[row].is_null() && lengths[row] == u32::MAX && indexes[row] == -1);
        }
    }
    let mut short = vec![ptr::null::<u8>(); 69];
    let mut short_lengths = vec![0u32; 69];
    let mut short_indexes = vec![0i32; 69];
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            None,
            &mut short,
            &mut lengths,
            None
        ),
        Err(FillError::Short)
    );
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            None,
            &mut data,
            &mut short_lengths,
            None
        ),
        Err(FillError::Short)
    );
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            Some(&keys[..69]),
            &mut data,
            &mut lengths,
            Some(&mut indexes)
        ),
        Err(FillError::Short)
    );
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            Some(&keys),
            &mut data,
            &mut lengths,
            Some(&mut short_indexes)
        ),
        Err(FillError::Short)
    );
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            Some(&keys),
            &mut data,
            &mut lengths,
            None
        ),
        Err(FillError::Short)
    );
    assert_eq!(
        fill_rows(
            values.len(),
            |row| values.get(row).copied(),
            &made,
            &asked,
            None,
            &mut data,
            &mut lengths,
            None
        ),
        Ok(())
    );
}

/// Two arrays over one buffer of bytes, at other offsets, are told apart;
/// an array is its own key.
#[test]
fn the_key_of_a_values_array_tells_slices_apart() {
    let values = arrow_array::LargeBinaryArray::from(vec![&b"a"[..], b"b", b"c"]);
    let first = values.slice(0, 2);
    let second = values.slice(1, 2);
    assert_eq!(values_key(&first).unwrap(), values_key(&first).unwrap());
    assert_ne!(values_key(&first).unwrap(), values_key(&second).unwrap());
    assert_ne!(values_key(&first).unwrap(), values_key(&values).unwrap());
    assert!(values_key(&arrow_array::Int32Array::from(vec![1])).is_err());
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    /// `fill_rows` over windows of up to 130 rows, any masks and outputs,
    /// keys and indexes each given or not and of any length, and a row
    /// without its bytes or none: it refuses exactly when an output or the
    /// keys are shorter than the window, keys and indexes are not given
    /// together, or a row asked and not `NULL` lacks its bytes, and then
    /// writes nothing;
    /// otherwise each row asked and not `NULL` gets its place inside the
    /// buffer, its count and its key, and every other row is left.
    #[test]
    fn rows_filled_for_any_shapes(
        lens in proptest::collection::vec(0usize..4, 0..130),
        asked in proptest::collection::vec(proptest::prelude::any::<u64>(), 3),
        made in proptest::collection::vec(proptest::prelude::any::<u64>(), 3),
        data_len in 0usize..131,
        lengths_len in 0usize..131,
        keys_len in proptest::option::of(0usize..131),
        indexes_len in proptest::option::of(0usize..131),
        missing in proptest::option::of(0usize..130),
    ) {
        let buffer = vec![7u8; lens.iter().sum::<usize>() + 1];
        let mut at = 0;
        let values: Vec<&[u8]> = lens.iter().map(|&len| { let v = &buffer[at..at + len]; at += len; v }).collect();
        let rows = values.len();
        let keys: Option<Vec<i32>> = keys_len.map(|n| (0..n as i32).collect());
        let mut data = vec![ptr::null::<u8>(); data_len];
        let mut lengths = vec![u32::MAX; lengths_len];
        let mut indexes: Option<Vec<i32>> = indexes_len.map(|n| vec![-1; n]);
        // The bytes of every row but `missing`'s.
        let value = |row: usize| values.get(row).copied().filter(|_| Some(row) != missing);
        let result = fill_rows(rows, value, &made, &asked, keys.as_deref(), &mut data, &mut lengths, indexes.as_deref_mut());
        let bit = |mask: &[u64], row: usize| mask[row / 64] >> (row % 64) & 1 == 1;
        let short = data_len < rows || lengths_len < rows
            || keys_len.is_some_and(|n| n < rows) || indexes_len.is_some_and(|n| n < rows)
            || keys_len.is_some() != indexes_len.is_some();
        let missed = missing.is_some_and(|row| row < rows && bit(&asked, row) && !bit(&made, row));
        let refused = short || missed;
        proptest::prop_assert_eq!(result, if short {
            Err(FillError::Short)
        } else if missed {
            Err(FillError::Missing)
        } else {
            Ok(())
        });
        let base = buffer.as_ptr() as usize;
        for row in 0..rows.min(data_len).min(lengths_len) {
            let wanted = !refused && bit(&asked, row) && !bit(&made, row);
            if !wanted {
                proptest::prop_assert!(data[row].is_null() && lengths[row] == u32::MAX);
                continue;
            }
            proptest::prop_assert_eq!(lengths[row] as usize, values[row].len());
            if values[row].is_empty() {
                proptest::prop_assert!(ptr::eq(data[row], &EMPTY));
            } else {
                let place = data[row] as usize;
                proptest::prop_assert!(place >= base && place + values[row].len() <= base + buffer.len());
            }
            if let (Some(keys), Some(indexes)) = (&keys, &indexes) {
                proptest::prop_assert_eq!(indexes[row], keys[row]);
            }
        }
        if refused && let Some(indexes) = &indexes {
            proptest::prop_assert!(indexes.iter().all(|&i| i == -1));
        }
    }
}

/// A column of `type_oid` and `typmod`, its text checked, trusted or of
/// the default rule (`utf8` of the header's codes).
fn column_typed(
    file: *const FileHandle,
    type_oid: u32,
    typmod: i32,
    utf8: i32,
) -> Result<*mut ColumnHandle, String> {
    let mut out = ptr::null_mut();
    let mut st = status();
    let ok = unsafe {
        tess_parquet_column(
            file,
            "s".as_ptr().cast(),
            1,
            type_oid,
            typmod,
            -1,
            utf8,
            true,
            &mut out,
            &mut st,
        )
    };
    if ok { Ok(out) } else { Err(text(&st.sqlstate)) }
}

/// What a call of the bytes form of the group's column 0 gave over the
/// window of 20 rows from `window`, comparable: the error's code and row,
/// or of each row of the window its bytes and index where `need` asks it
/// and it is not `NULL`, and the count of values.
#[allow(clippy::type_complexity)]
fn bytes_seen(
    group: *mut GroupHandle,
    window: u64,
    need: u64,
) -> Result<(Vec<Option<(Vec<u8>, i32)>>, u32), Failed> {
    let given = bytes(group, 0, &rows(window, 20, None, 0, 20, &[need]))?;
    let seen = (0..20)
        .map(|i| given.row(i).map(|value| (value, given.indexes[i])))
        .collect();
    unsafe { tess_parquet_hold_free(given.hold) };
    Ok((seen, given.nvalues))
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

    /// The cheaper check gives what the plan's check row by row gives, for
    /// strings of bytes of every kind (NULL rows, empty strings, bytes that
    /// are not UTF-8, zero bytes, characters of several bytes), plain and
    /// through a dictionary, read as checked text, trusted text, varchar of
    /// a length and bytea, for any rows asked, over two windows of a chunk
    /// through the group: the same error at the same row, or the same
    /// bytes, NULLs, indexes and count. Not under Miri, whose run would
    /// write the files for hours; the cases of fixed files in the group's
    /// tests are its.
    #[test]
    #[cfg_attr(miri, ignore)]
    fn the_cheaper_check_is_the_plan_s_row_by_row(
        strings in proptest::collection::vec(
            proptest::option::of(proptest::collection::vec(proptest::prop_oneof![
                proptest::strategy::Just(0u8), proptest::strategy::Just(b'a'),
                proptest::strategy::Just(0xc3), proptest::strategy::Just(0xa9),
                proptest::strategy::Just(0xe2), proptest::strategy::Just(0xff),
                b'b'..b'e'
            ], 0..5)),
            40),
        asked in proptest::collection::vec(proptest::prelude::any::<u64>(), 2),
        dictionary in proptest::prelude::any::<bool>(),
        kind in 0usize..4,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.parquet");
        testing::write(&path, &[Column::new("s", Values::Bytes(strings.clone()))], 40, dictionary).unwrap();
        let file = open(&path);
        let (type_oid, typmod, utf8) = match kind {
            0 => (oid::TEXT, -1, -1),
            1 => (oid::TEXT, -1, 1),
            2 => (oid::VARCHAR, 4 + 3, -1),
            _ => (oid::BYTEA, -1, -1),
        };
        let col = column_typed(file, type_oid, typmod, utf8).unwrap();
        let cheaper = group_of(file, &[col], 20);
        let by_rows = group_of(file, &[col], 20);
        unsafe { (*by_rows).0.making(0).rows_only = true };
        start(cheaper, None).unwrap();
        start(by_rows, None).unwrap();
        for (window, need) in [(0u64, asked[0] & 0xf_ffff), (20, asked[1] & 0xf_ffff)] {
            let seen = bytes_seen(cheaper, window, need);
            proptest::prop_assert_eq!(&seen, &bytes_seen(by_rows, window, need));
            // A failure leaves both aimed at no group.
            if seen.is_err() {
                start(cheaper, None).unwrap();
                start(by_rows, None).unwrap();
            }
        }
        unsafe {
            tess_parquet_group_free(cheaper);
            tess_parquet_group_free(by_rows);
            tess_parquet_column_free(col);
            tess_parquet_file_free(file);
        }
    }
}

/// A dictionary whose values array has a NULL slot is not taken as
/// checked, though its bytes would pass the plan's read of the array,
/// which skips NULL slots: a row whose key names that slot would get its
/// bytes, `0xff` here, unchecked. The file's writer never makes one, so
/// the arrays are built in Arrow.
#[test]
fn a_null_value_of_a_dictionary_is_not_taken_as_checked() {
    use arrow_array::types::Int32Type;
    use arrow_array::{DictionaryArray, Int32Array, LargeBinaryArray};
    use arrow_buffer::{Buffer, NullBuffer, OffsetBuffer, ScalarBuffer};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.parquet");
    let strings = (0..2).map(|_| Some(b"a".to_vec())).collect();
    testing::write(&path, &[Column::new("s", Values::Bytes(strings))], 2, true).unwrap();
    let file = open(&path);
    let col = column(file, "s", oid::TEXT, -1).unwrap();
    let r = reader_of(file, col, 2, 64);
    let values: Arc<dyn Array> = Arc::new(LargeBinaryArray::new(
        OffsetBuffer::new(ScalarBuffer::from(vec![0i64, 1, 2])),
        Buffer::from(b"a\xff".to_vec()),
        Some(NullBuffer::from(vec![true, false])),
    ));
    let keys = Int32Array::from(vec![0, 1]);
    let array = DictionaryArray::<Int32Type>::try_new(keys, Arc::clone(&values)).unwrap();
    let (mut values_checked, mut windows_checked) = (0, 0);
    let (mut dictionary_passes, mut window_passes) = (None, None);
    let mut made = [0u64; 1];
    let fast = cheaper_check(
        unsafe { &(*r).reader },
        (&mut values_checked, &mut windows_checked),
        &array,
        Some(values.as_ref()),
        &[0b11],
        &mut dictionary_passes,
        &mut window_passes,
        &mut made,
    )
    .unwrap();
    assert!(fast.is_none(), "read row by row");
    assert_eq!(dictionary_passes, Some(false));
    unsafe {
        tess_parquet_reader_free(r);
        tess_parquet_column_free(col);
        tess_parquet_file_free(file);
    }
}

fn fields_of(columns: &[(&str, u32)]) -> Vec<CField> {
    columns
        .iter()
        .map(|(name, type_oid)| CField {
            name: name.as_ptr().cast(),
            name_len: name.len(),
            type_oid: *type_oid,
            typmod: -1,
        })
        .collect()
}

/// A writer of `fields`, or the SQLSTATE and the column of its failure.
fn writer_of(fields: &[CField], compression: i32) -> Result<*mut WriterHandle, (String, i32)> {
    let mut out = ptr::null_mut();
    let mut column = 99;
    let mut st = status();
    let ok = unsafe {
        tess_parquet_writer_new(
            fields.as_ptr(),
            fields.len(),
            compression,
            true,
            &mut out,
            &mut column,
            &mut st,
        )
    };
    if ok {
        assert_eq!(column, 99, "a success writes no column");
        Ok(out)
    } else {
        Err((text(&st.sqlstate), column))
    }
}

fn words_column(values: &[u64], nulls: &[u64]) -> CPortionColumn {
    CPortionColumn {
        values: values.as_ptr(),
        arena: ptr::null(),
        arena_len: 0,
        offsets: ptr::null(),
        nulls: nulls.as_ptr(),
    }
}

fn bytes_column(arena: &[u8], offsets: &[u32], nulls: &[u64]) -> CPortionColumn {
    CPortionColumn {
        values: ptr::null(),
        arena: arena.as_ptr(),
        arena_len: arena.len(),
        offsets: offsets.as_ptr(),
        nulls: nulls.as_ptr(),
    }
}

/// Appends a portion; gives its bytes, or the SQLSTATE, the column and
/// the row of its failure.
fn append(
    writer: *mut WriterHandle,
    columns: &[CPortionColumn],
    rows: usize,
) -> Result<Vec<u8>, (String, i32, i64)> {
    let (mut made, mut len) = (ptr::null(), 0usize);
    let mut column = 99;
    let mut st = status();
    let ok = unsafe {
        tess_parquet_writer_append(
            writer,
            columns.as_ptr(),
            rows,
            &mut made,
            &mut len,
            &mut column,
            &mut st,
        )
    };
    if ok {
        Ok(unsafe { std::slice::from_raw_parts(made, len) }.to_vec())
    } else {
        Err((text(&st.sqlstate), column, st.row))
    }
}

fn finish(writer: *mut WriterHandle) -> Result<Vec<u8>, String> {
    let (mut made, mut len) = (ptr::null(), 0usize);
    let mut st = status();
    if unsafe { tess_parquet_writer_finish(writer, &mut made, &mut len, &mut st) } {
        Ok(unsafe { std::slice::from_raw_parts(made, len) }.to_vec())
    } else {
        Err(text(&st.sqlstate))
    }
}

#[test]
fn the_writers_alive_are_counted() {
    let names = fields_of(&[("i", oid::INT8)]);
    let start = tess_parquet_test_writers();
    let writer = writer_of(&names, COMPRESSION_SNAPPY).unwrap();
    assert_eq!(tess_parquet_test_writers(), start + 1);
    assert!(writer_of(&names, 99).is_err());
    assert_eq!(tess_parquet_test_writers(), start + 1, "none for a failure");
    unsafe { tess_parquet_writer_free(writer) };
    assert_eq!(tess_parquet_test_writers(), start);
}

#[test]
fn a_file_written_through_the_c_entries_reads_back() {
    let names = fields_of(&[("i", oid::INT8), ("t", oid::TEXT)]);
    for compression in [COMPRESSION_SNAPPY, COMPRESSION_UNCOMPRESSED] {
        let writer = writer_of(&names, compression).unwrap();
        let mut file = Vec::new();
        let first = [5u64, 0, (-6i64) as u64];
        let arena = b"abcd";
        let offsets = [0u32, 1, 1, 4];
        let portion = [
            words_column(&first, &[0b010]),
            bytes_column(arena, &offsets, &[0b010]),
        ];
        file.extend(append(writer, &portion, 3).unwrap());
        let second = [7u64, 8];
        let portion = [
            words_column(&second, &[0]),
            bytes_column(b"xy", &[0, 1, 2], &[0]),
        ];
        file.extend(append(writer, &portion, 2).unwrap());
        // A portion of no rows takes no arrays.
        let none = [words_column(&[], &[]), bytes_column(&[], &[0], &[])];
        assert_eq!(append(writer, &none, 0).unwrap(), Vec::<u8>::new());
        file.extend(finish(writer).unwrap());
        unsafe { tess_parquet_writer_free(writer) };

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("w.parquet");
        std::fs::write(&path, &file).unwrap();
        let handle = open(&path);
        let mut identity = CIdentity::default();
        let (mut groups, mut nrows) = (0usize, 0u64);
        let mut st = status();
        assert!(unsafe {
            tess_parquet_file_info(handle, &mut identity, &mut groups, &mut nrows, &mut st)
        });
        assert_eq!((groups, nrows), (1, 5));
        let col = column(handle, "i", oid::INT8, -1).unwrap();
        let strings = column(handle, "t", oid::TEXT, -1).unwrap();
        let group = group_of(handle, &[col, strings], 5);
        start(group, None).unwrap();
        let all = [u64::MAX];
        let every = rows(0, 5, None, 0, 5, &all);
        let numbers = [Some(5), None, Some((-6i64) as u64), Some(7), Some(8)];
        assert_eq!(values(group, 0, &every), Ok((numbers.to_vec(), true)));
        let texts_read = [Some(&b"a"[..]), None, Some(b"bcd"), Some(b"x"), Some(b"y")];
        assert_eq!(
            texts(group, 1, &every),
            Ok(texts_read.map(|t| t.map(<[u8]>::to_vec)).to_vec())
        );
        unsafe {
            tess_parquet_group_free(group);
            tess_parquet_column_free(strings);
            tess_parquet_column_free(col);
            tess_parquet_file_free(handle);
        }
    }
}

#[test]
fn the_writer_s_statuses_through_the_c_entries() {
    let ok = fields_of(&[("a", oid::INT4), ("d", oid::DATE)]);
    assert_eq!(
        writer_of(&[], COMPRESSION_SNAPPY).unwrap_err(),
        ("0A000".into(), -1)
    );
    let twice = fields_of(&[("a", oid::INT4), ("a", oid::TEXT)]);
    assert_eq!(
        writer_of(&twice, COMPRESSION_SNAPPY).unwrap_err(),
        ("42701".into(), 1)
    );
    let numeric = fields_of(&[("a", oid::INT4), ("n", 1700)]);
    assert_eq!(
        writer_of(&numeric, COMPRESSION_SNAPPY).unwrap_err(),
        ("0A000".into(), 1)
    );
    let latin1 = [CField {
        name: [0xe9u8].as_ptr().cast(),
        name_len: 1,
        type_oid: oid::INT4,
        typmod: -1,
    }];
    assert_eq!(
        writer_of(&latin1, COMPRESSION_SNAPPY).unwrap_err(),
        ("XX000".into(), 0)
    );
    assert_eq!(writer_of(&ok, 7).unwrap_err(), ("XX000".into(), -1));
    let mut st = status();
    let mut out = ptr::null_mut();
    assert!(!unsafe {
        tess_parquet_writer_new(ptr::null(), 1, 0, true, &mut out, ptr::null_mut(), &mut st)
    });
    // More columns than a row has, refused before any is read.
    assert!(!unsafe {
        tess_parquet_writer_new(
            ok.as_ptr(),
            MAX_COLUMNS + 1,
            0,
            true,
            &mut out,
            ptr::null_mut(),
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    assert!(!unsafe {
        tess_parquet_writer_new(
            ok.as_ptr(),
            2,
            0,
            true,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    // Text on a server not in UTF-8.
    let text_column = fields_of(&[("t", oid::TEXT)]);
    let mut column = 99;
    assert!(!unsafe {
        tess_parquet_writer_new(
            text_column.as_ptr(),
            1,
            0,
            false,
            &mut out,
            &mut column,
            &mut st,
        )
    });
    assert_eq!((text(&st.sqlstate).as_str(), column), ("0A000", 0));

    let ints = [1u64, 2];
    let dates = [0u64, i32::MAX as u64];
    let good = [words_column(&ints, &[0]), words_column(&[0, 1], &[0])];
    let infinite = [words_column(&ints, &[0]), words_column(&dates, &[0])];
    let writer = writer_of(&ok, COMPRESSION_SNAPPY).unwrap();
    assert_eq!(
        append(writer, &infinite, 2).unwrap_err(),
        ("22008".into(), 1, 1)
    );
    // A writer that failed takes no more.
    assert_eq!(
        append(writer, &good, 2).unwrap_err(),
        ("XX000".into(), -1, -1)
    );
    assert_eq!(finish(writer).unwrap_err(), "XX000");
    unsafe { tess_parquet_writer_free(writer) };

    let strings = fields_of(&[("a", oid::INT4), ("t", oid::VARCHAR)]);
    let cases: [(&[u8], &[u32], &str, i32); 3] = [
        (b"a\xc3(", &[0, 1, 3], "22021", 1),
        (b"a\0", &[0, 1, 2], "22021", 1),
        // Offsets past the arena.
        (b"ab", &[0, 1, 3], "XX000", 1),
    ];
    for (arena, offsets, sqlstate, at) in cases {
        let writer = writer_of(&strings, COMPRESSION_SNAPPY).unwrap();
        let portion = [
            words_column(&ints, &[0]),
            bytes_column(arena, offsets, &[0]),
        ];
        let (got, column, _) = append(writer, &portion, 2).unwrap_err();
        assert_eq!((got.as_str(), column), (sqlstate, at));
        unsafe { tess_parquet_writer_free(writer) };
    }

    // A column whose mask is missing; null outputs; a null writer.
    let writer = writer_of(&ok, COMPRESSION_SNAPPY).unwrap();
    let no_mask = [
        words_column(&ints, &[0]),
        CPortionColumn {
            nulls: ptr::null(),
            ..words_column(&ints, &[0])
        },
    ];
    assert_eq!(
        append(writer, &no_mask, 2).unwrap_err(),
        ("XX000".into(), 1, -1)
    );
    unsafe { tess_parquet_writer_free(writer) };
    let writer = writer_of(&ok, COMPRESSION_SNAPPY).unwrap();
    let mut len = 0usize;
    assert!(!unsafe {
        tess_parquet_writer_append(
            writer,
            good.as_ptr(),
            2,
            ptr::null_mut(),
            &mut len,
            ptr::null_mut(),
            &mut st,
        )
    });
    assert!(!unsafe { tess_parquet_writer_finish(writer, ptr::null_mut(), &mut len, &mut st) });
    unsafe { tess_parquet_writer_free(writer) };
    assert_eq!(
        append(ptr::null_mut(), &good, 2).unwrap_err(),
        ("XX000".into(), -1, -1)
    );
    assert_eq!(finish(ptr::null_mut()).unwrap_err(), "XX000");
    unsafe { tess_parquet_writer_free(ptr::null_mut()) };
}

#[test]
fn the_writer_s_outputs_the_caller_has_not_initialized() {
    use std::mem::MaybeUninit;
    let fields = fields_of(&[("a", oid::INT4)]);
    let mut st = MaybeUninit::<Status>::uninit();
    let mut out = MaybeUninit::<*mut WriterHandle>::uninit();
    let mut column = MaybeUninit::<i32>::uninit();
    assert!(unsafe {
        tess_parquet_writer_new(
            fields.as_ptr(),
            1,
            COMPRESSION_SNAPPY,
            true,
            out.as_mut_ptr(),
            column.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    let writer = unsafe { out.assume_init() };
    let mut made = MaybeUninit::<*const u8>::uninit();
    let mut len = MaybeUninit::<usize>::uninit();
    let portion = [words_column(&[1], &[0])];
    assert!(unsafe {
        tess_parquet_writer_append(
            writer,
            portion.as_ptr(),
            1,
            made.as_mut_ptr(),
            len.as_mut_ptr(),
            column.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    // The first call gives the file's magic.
    let start = unsafe { std::slice::from_raw_parts(made.assume_init(), len.assume_init()) };
    assert_eq!(start, b"PAR1");
    assert!(unsafe {
        tess_parquet_writer_finish(writer, made.as_mut_ptr(), len.as_mut_ptr(), st.as_mut_ptr())
    });
    let end = unsafe { std::slice::from_raw_parts(made.assume_init(), len.assume_init()) };
    assert!(end.len() > 8 && end.ends_with(b"PAR1"));
    // A failure fills a status and a column the caller left
    // uninitialized.
    let broken = [words_column(&[1], &[0b10])];
    assert!(!unsafe {
        tess_parquet_writer_append(
            writer,
            broken.as_ptr(),
            1,
            made.as_mut_ptr(),
            len.as_mut_ptr(),
            column.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    let st = unsafe { st.assume_init() };
    assert_eq!(
        (text(&st.sqlstate).as_str(), unsafe { column.assume_init() }),
        ("XX000", -1)
    );
    unsafe { tess_parquet_writer_free(writer) };
}

/// The closed fragments of a writer of fragments, after a call that gave
/// `closed`: each one's body and its pieces sent from `participant`, the
/// body's place reserved in `shared`.
fn sent_fragments(
    writer: *const FragmentsHandle,
    closed: usize,
    participant: i32,
    shared: *mut u8,
) -> Vec<(u64, Vec<u8>, Vec<Vec<u8>>)> {
    use crate::write::merge::{PIECE_BYTES, PIECE_HEAD};
    let mut sent = Vec::new();
    let mut st = status();
    for index in 0..closed {
        let (mut body, mut body_len, mut tail_len) = (ptr::null(), 0u64, 0u64);
        assert!(unsafe {
            tess_parquet_fragment_body(
                writer,
                index,
                &mut body,
                &mut body_len,
                &mut tail_len,
                &mut st,
            )
        });
        let body = unsafe { std::slice::from_raw_parts(body, body_len as usize) }.to_vec();
        let mut base = 0;
        assert!(unsafe { tess_parquet_shared_reserve(shared, body_len, &mut base, &mut st) });
        let mut pieces = Vec::new();
        let mut at = 0;
        while at < tail_len {
            let mut out = vec![0u8; PIECE_HEAD + PIECE_BYTES];
            let mut len = 0;
            assert!(unsafe {
                tess_parquet_fragment_piece(
                    writer,
                    index,
                    participant,
                    base,
                    at,
                    out.as_mut_ptr(),
                    &mut len,
                    &mut st,
                )
            });
            out.truncate(len);
            at += (len - PIECE_HEAD) as u64;
            pieces.push(out);
        }
        assert_eq!(at, tail_len);
        // No fragment past those closed, and no piece past the tail.
        let mut len = 0;
        let mut out = [0u8; 64];
        assert!(!unsafe {
            tess_parquet_fragment_piece(
                writer,
                index,
                0,
                0,
                at,
                out.as_mut_ptr(),
                &mut len,
                &mut st,
            )
        });
        sent.push((base, body, pieces));
    }
    let (mut body, mut len) = (ptr::null(), 0u64);
    assert!(!unsafe {
        tess_parquet_fragment_body(writer, closed, &mut body, &mut len, &mut len, &mut st)
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    sent
}

/// A shared piece in a buffer of words, for the path `path`.
fn shared_buffer(path: &[u8]) -> (Vec<u64>, usize) {
    let size = tess_parquet_shared_size(path.len());
    let mut words = vec![0u64; size.div_ceil(8)];
    let mut st = status();
    assert!(unsafe {
        tess_parquet_shared_init(
            words.as_mut_ptr().cast(),
            size,
            7,
            9,
            path.as_ptr().cast(),
            path.len(),
            &mut st,
        )
    });
    (words, size)
}

#[test]
fn a_copy_of_several_processes_through_the_c_entries() {
    let names = fields_of(&[("i", oid::INT8)]);
    let (mut words, _) = shared_buffer(b"/tmp/a");
    let shared = words.as_mut_ptr().cast::<u8>();
    let start = tess_parquet_test_writers();
    let mut st = status();
    let mut column = 99;
    let mut merger = ptr::null_mut();
    assert!(unsafe {
        tess_parquet_merger_new(
            names.as_ptr(),
            names.len(),
            true,
            &mut merger,
            &mut column,
            &mut st,
        )
    });
    let mut file = b"PAR1".to_vec();
    let mut sent = Vec::new();
    for (participant, values) in [(-1, [1u64, 2, 3]), (0, [4, 5, 6])] {
        let mut writer = ptr::null_mut();
        assert!(unsafe {
            tess_parquet_fragments_new(
                names.as_ptr(),
                names.len(),
                COMPRESSION_SNAPPY,
                true,
                &mut writer,
                &mut column,
                &mut st,
            )
        });
        let mut closed = 99;
        let portion = [words_column(&values, &[0])];
        assert!(unsafe {
            tess_parquet_fragments_append(
                writer,
                portion.as_ptr(),
                3,
                &mut closed,
                &mut column,
                &mut st,
            )
        });
        assert_eq!(closed, 0);
        assert!(unsafe { tess_parquet_fragments_finish(writer, &mut closed, &mut st) });
        assert_eq!(closed, 1);
        sent.extend(sent_fragments(writer, closed, participant, shared));
        unsafe { tess_parquet_fragments_free(writer) };
    }
    assert_eq!(tess_parquet_test_writers(), start + 1, "the merger alive");
    for (base, body, _) in &sent {
        assert_eq!(*base as usize, file.len());
        file.extend_from_slice(body);
    }
    // The second participant's pieces first.
    for (_, _, pieces) in sent.iter().rev() {
        for piece in pieces {
            assert!(unsafe {
                tess_parquet_merger_take(merger, piece.as_ptr(), piece.len(), &mut st)
            });
        }
    }
    let mut footer = std::mem::MaybeUninit::<CFooter>::uninit();
    assert!(unsafe { tess_parquet_merger_finish(merger, footer.as_mut_ptr(), &mut st) });
    let footer = unsafe { footer.assume_init() };
    assert_eq!(footer.at as usize, file.len());
    assert_eq!((footer.rows, footer.groups, footer.pieces), (6, 2, 2));
    file.extend_from_slice(unsafe { std::slice::from_raw_parts(footer.bytes, footer.len) });
    // A merger finished takes no more.
    let piece = &sent[0].2[0];
    assert!(!unsafe { tess_parquet_merger_take(merger, piece.as_ptr(), piece.len(), &mut st) });
    unsafe { tess_parquet_merger_free(merger) };
    assert_eq!(tess_parquet_test_writers(), start);

    let reader = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
        bytes::Bytes::from(file),
    )
    .unwrap()
    .build()
    .unwrap();
    let mut back = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let ints = batch
            .column(0)
            .as_primitive::<arrow_array::types::Int64Type>();
        back.extend(ints.values().iter().copied());
    }
    assert_eq!(back, [1, 2, 3, 4, 5, 6]);
}

#[test]
fn the_shared_piece_through_the_c_entries() {
    assert_eq!(tess_parquet_shared_size(6), 32 + 6 + 1);
    assert_eq!(tess_parquet_shared_size(usize::MAX), 0);
    let (mut words, size) = shared_buffer(b"/tmp/a");
    let piece = words.as_mut_ptr().cast::<u8>();
    let mut st = status();
    let (mut device, mut inode, mut path) = (0u64, 0u64, ptr::null());
    assert!(unsafe {
        tess_parquet_shared_file(piece, &mut device, &mut inode, &mut path, &mut st)
    });
    assert_eq!((device, inode), (7, 9));
    let named = unsafe { std::ffi::CStr::from_ptr(path) };
    assert_eq!(named.to_bytes(), b"/tmp/a");
    let mut start = 0;
    assert!(unsafe { tess_parquet_shared_reserve(piece, 10, &mut start, &mut st) });
    assert_eq!(start, 4);
    assert!(unsafe { tess_parquet_shared_reserve(piece, 5, &mut start, &mut st) });
    assert_eq!(start, 14);
    assert!(!unsafe { tess_parquet_shared_reserve(piece, u64::MAX, &mut start, &mut st) });
    assert_eq!(text(&st.sqlstate), "54000");
    assert_eq!(start, 14);

    // A piece of another size, one not aligned, a null one, and a path
    // without its zero byte.
    let refused = |ok: bool, st: &Status| {
        assert!(!ok);
        assert_eq!(text(&st.sqlstate), "XX000");
    };
    let mut words = vec![0u64; 8];
    let name = b"/tmp/a";
    let init = |piece: *mut u8, size: usize, st: &mut Status| unsafe {
        tess_parquet_shared_init(piece, size, 0, 0, name.as_ptr().cast(), name.len(), st)
    };
    refused(init(words.as_mut_ptr().cast(), size + 1, &mut st), &st);
    let unaligned = unsafe { words.as_mut_ptr().cast::<u8>().add(1) };
    refused(init(unaligned, size, &mut st), &st);
    refused(init(ptr::null_mut(), size, &mut st), &st);
    let ok = unsafe { tess_parquet_shared_reserve(unaligned, 1, &mut start, &mut st) };
    refused(ok, &st);
    assert!(init(words.as_mut_ptr().cast(), size, &mut st));
    let bytes = words.as_mut_ptr().cast::<u8>();
    unsafe { bytes.add(size - 1).write(b'x') };
    let ok =
        unsafe { tess_parquet_shared_file(bytes, &mut device, &mut inode, &mut path, &mut st) };
    refused(ok, &st);
    // A head whose path is longer than any piece's, read no further.
    unsafe { bytes.add(24).cast::<u64>().write(u64::MAX) };
    let ok =
        unsafe { tess_parquet_shared_file(bytes, &mut device, &mut inode, &mut path, &mut st) };
    refused(ok, &st);
}

#[test]
fn the_header_names_the_sizes_of_a_piece() {
    use crate::write::merge::{PIECE_BYTES, PIECE_HEAD};
    let header = include_str!("../../../../parquet/tessera_parquet_writer.h");
    let defined = |name: &str| -> usize {
        let line = header
            .lines()
            .find(|line| line.split_whitespace().take(2).eq(["#define", name]))
            .unwrap();
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    assert_eq!(defined("TESS_PARQUET_PIECE_HEAD"), PIECE_HEAD);
    assert_eq!(defined("TESS_PARQUET_PIECE_BYTES"), PIECE_BYTES);
    assert_eq!(
        defined("TESS_PARQUET_COMPRESSION_SNAPPY"),
        COMPRESSION_SNAPPY as usize
    );
    assert_eq!(
        defined("TESS_PARQUET_COMPRESSION_UNCOMPRESSED"),
        COMPRESSION_UNCOMPRESSED as usize
    );
}
