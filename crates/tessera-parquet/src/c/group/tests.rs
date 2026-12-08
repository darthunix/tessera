use std::mem::MaybeUninit;
use std::ptr;

use datum_arrow::oid;

use super::*;
use crate::c::tests::{column, open, status, text};
use crate::c::{
    tess_parquet_column_free, tess_parquet_file_free, tess_parquet_hold_free,
    tess_parquet_test_holds,
};
use crate::testing::{self, Column, Values};

/// A file of ten rows in one group: `n`, an int8 of ten times the row,
/// `NULL` at row 4; `s`, a text of "r" and the row.
fn ten_rows(dir: &std::path::Path) -> *mut FileHandle {
    let path = dir.join("ten.parquet");
    let n = Column::new(
        "n",
        Values::Int64((0..10).map(|r| (r != 4).then_some(r * 10)).collect()),
    );
    let s = Column::new(
        "s",
        Values::Bytes(
            (0..10)
                .map(|r| Some(format!("r{r}").into_bytes()))
                .collect(),
        ),
    );
    testing::write(&path, &[n, s], 10, false).unwrap();
    open(&path)
}

/// The group of `columns` of `file`, windows of `window` rows.
fn group_of(
    file: *const FileHandle,
    columns: &[*mut ColumnHandle],
    window: usize,
) -> *mut GroupHandle {
    let handles: Vec<*const ColumnHandle> = columns.iter().map(|&c| c.cast_const()).collect();
    let mut out = ptr::null_mut();
    let mut st = status();
    assert!(unsafe {
        tess_parquet_group(
            file,
            handles.as_ptr(),
            handles.len(),
            window,
            &mut out,
            &mut st,
        )
    });
    out
}

fn start(group: *mut GroupHandle, selection: Option<&[u64]>) -> Result<(), String> {
    let mut st = status();
    let (ptr, len) = selection.map_or((ptr::null(), 0), |s| (s.as_ptr(), s.len()));
    if unsafe { tess_parquet_group_start(group, 0, ptr, len, &mut st) } {
        Ok(())
    } else {
        Err(text(&st.sqlstate))
    }
}

/// The rows of a window of `len` rows from `window`: at `places`, or a
/// run of `n` from `first` where it is `None`.
fn rows(
    window: u64,
    len: usize,
    places: Option<&[u16]>,
    first: usize,
    n: usize,
    need: &[u64],
) -> CRows {
    CRows {
        window,
        len,
        places: places.map_or(ptr::null(), <[u16]>::as_ptr),
        first,
        n: places.map_or(n, <[u16]>::len),
        need: need.as_ptr(),
        need_words: need.len(),
    }
}

/// A failed call's SQLSTATE and the row of its status.
type Failed = (String, i64);

/// The values of `rows` of `column`, with the call's read flag, or the
/// status's SQLSTATE and row.
fn values(
    group: *mut GroupHandle,
    column: usize,
    rows: &CRows,
) -> Result<(Vec<Option<u64>>, bool), Failed> {
    let mut values = vec![7u64; rows.n];
    let mut isnull = vec![false; rows.n];
    let mut read = false;
    let mut st = status();
    let ok = unsafe {
        tess_parquet_group_values(
            group,
            column,
            rows,
            values.as_mut_ptr(),
            isnull.as_mut_ptr(),
            rows.n,
            &mut read,
            &mut st,
        )
    };
    if !ok {
        return Err((text(&st.sqlstate), st.row));
    }
    let made = values
        .iter()
        .zip(&isnull)
        .map(|(&v, &null)| (!null).then_some(v))
        .collect();
    Ok((made, read))
}

/// The text of `rows` of `column`, sized then written, or the status's
/// SQLSTATE and row.
fn texts(
    group: *mut GroupHandle,
    column: usize,
    rows: &CRows,
) -> Result<Vec<Option<Vec<u8>>>, Failed> {
    let mut isnull = vec![false; rows.n];
    let (mut bytes, mut read) = (0usize, false);
    let mut st = status();
    if !unsafe {
        tess_parquet_group_text_size(
            group,
            column,
            rows,
            isnull.as_mut_ptr(),
            rows.n,
            &mut bytes,
            &mut read,
            &mut st,
        )
    } {
        return Err((text(&st.sqlstate), st.row));
    }
    let mut arena = vec![0u32; bytes.div_ceil(4).max(1)];
    let mut values = vec![0u64; rows.n];
    if !unsafe {
        tess_parquet_group_text(
            group,
            column,
            arena.as_mut_ptr().cast(),
            arena.len() * 4,
            values.as_mut_ptr(),
            rows.n,
            &mut st,
        )
    } {
        return Err((text(&st.sqlstate), st.row));
    }
    Ok(values
        .iter()
        .zip(&isnull)
        .map(|(&datum, &null)| {
            // A short header: the length, header included, shifted up a bit.
            (!null).then(|| unsafe {
                let at = datum as *const u8;
                std::slice::from_raw_parts(at.add(1), usize::from(*at >> 1) - 1).to_vec()
            })
        })
        .collect())
}

#[test]
fn values_text_and_bytes_in_the_order_asked() {
    let dir = tempfile::tempdir().unwrap();
    let file = ten_rows(dir.path());
    let n = column(file, "n", oid::INT8, -1).unwrap();
    let s = column(file, "s", oid::TEXT, -1).unwrap();
    let group = group_of(file, &[n, s], 10);
    // The group keeps its own references: the columns may go first.
    unsafe { tess_parquet_column_free(n) };
    unsafe { tess_parquet_column_free(s) };
    start(group, Some(&[0b11_0101_0110])).unwrap();
    let all = [u64::MAX];
    let asked = rows(0, 10, Some(&[8, 1, 4]), 0, 0, &all);
    assert_eq!(
        values(group, 0, &asked),
        Ok((vec![Some(80), Some(10), None], true))
    );
    // Held: no read; a row not needed keeps its output.
    let some = [0b10u64];
    let asked = rows(0, 10, Some(&[2, 9]), 0, 0, &some);
    assert_eq!(
        values(group, 0, &asked),
        Ok((vec![Some(7), Some(90)], false))
    );
    let asked = rows(0, 10, Some(&[9, 2]), 0, 0, &all);
    assert_eq!(
        texts(group, 1, &asked),
        Ok(vec![Some(b"r9".to_vec()), Some(b"r2".to_vec())])
    );
    // A run of the rows the selection sets, every row.
    start(group, None).unwrap();
    let run = rows(0, 10, None, 3, 3, &all);
    assert_eq!(
        values(group, 0, &run),
        Ok((vec![Some(30), None, Some(50)], true))
    );
    // The bytes form: a reference that holds the bytes, none where no row
    // is needed.
    let holds = tess_parquet_test_holds();
    let mut isnull = [true; 2];
    let mut data = [ptr::null(); 2];
    let (mut lengths, mut indexes) = ([9u32; 2], [-1i32; 2]);
    let mut out = BytesOut {
        data: data.as_mut_ptr(),
        lengths: lengths.as_mut_ptr(),
        indexes: indexes.as_mut_ptr(),
        len: 2,
        nvalues: 5,
        number: 5,
    };
    let (mut hold, mut read) = (ptr::null_mut(), false);
    let mut st = status();
    let first = [0b01u64];
    let asked = rows(0, 10, Some(&[6, 1]), 0, 0, &first);
    assert!(unsafe {
        tess_parquet_group_bytes(
            group,
            1,
            &asked,
            isnull.as_mut_ptr(),
            &mut out,
            &mut hold,
            &mut read,
            &mut st,
        )
    });
    assert!(read && !hold.is_null());
    assert_eq!(tess_parquet_test_holds(), holds + 1);
    assert_eq!((out.nvalues, out.number), (0, 0));
    assert_eq!((isnull, lengths, indexes), ([false, true], [2, 9], [0, -1]));
    assert_eq!(unsafe { std::slice::from_raw_parts(data[0], 2) }, b"r6");
    // Forgotten, the window is read again, the reference still holding
    // the bytes of the first.
    assert!(unsafe { tess_parquet_group_test_forget(group, 1, &mut st) });
    let none = [0u64];
    let nothing = rows(0, 10, Some(&[6]), 0, 0, &none);
    let mut second = ptr::null_mut::<HoldHandle>().wrapping_add(1);
    assert!(unsafe {
        tess_parquet_group_bytes(
            group,
            1,
            &nothing,
            isnull.as_mut_ptr(),
            &mut out,
            &mut second,
            &mut read,
            &mut st,
        )
    });
    assert!(!read && second.is_null(), "no row needed, no reference");
    assert_eq!(
        texts(group, 1, &rows(0, 10, Some(&[6]), 0, 0, &all)),
        Ok(vec![Some(b"r6".to_vec())])
    );
    assert_eq!(unsafe { std::slice::from_raw_parts(data[0], 2) }, b"r6");
    unsafe { tess_parquet_hold_free(hold) };
    assert_eq!(tess_parquet_test_holds(), holds);
    unsafe { tess_parquet_group_free(group) };
    unsafe { tess_parquet_file_free(file) };
}

#[test]
fn a_call_that_fails_leaves_the_group_failed_until_it_is_aimed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.parquet");
    testing::write(
        &path,
        &[Column::bytes("s", &[b"ok", b"\xff", b"fine"])],
        3,
        false,
    )
    .unwrap();
    let file = open(&path);
    let s = column(file, "s", oid::TEXT, -1).unwrap();
    let group = group_of(file, &[s], 3);
    let all = [u64::MAX];
    // Aimed at no group yet.
    let asked = rows(0, 3, Some(&[2, 1]), 0, 0, &all);
    assert_eq!(texts(group, 0, &asked), Err(("XX000".to_owned(), -1)));
    assert_eq!(
        start(group, Some(&[])),
        Err("XX000".to_owned()),
        "a short selection"
    );
    start(group, None).unwrap();
    // The value that is not UTF-8, named by its place among the rows asked.
    assert_eq!(texts(group, 0, &asked), Err(("22021".to_owned(), 1)));
    let fine = rows(0, 3, Some(&[2]), 0, 0, &all);
    assert_eq!(texts(group, 0, &fine), Err(("XX000".to_owned(), -1)));
    let mut st = status();
    assert!(!unsafe { tess_parquet_group_test_forget(group, 0, &mut st) });
    start(group, None).unwrap();
    assert_eq!(texts(group, 0, &fine), Ok(vec![Some(b"fine".to_vec())]));
    // Text written once the column forgot what it sized fails, and fails
    // the group.
    assert!(unsafe { tess_parquet_group_test_forget(group, 0, &mut st) });
    let mut values = [0u64; 1];
    let mut arena = [0u32; 4];
    assert!(!unsafe {
        tess_parquet_group_text(
            group,
            0,
            arena.as_mut_ptr().cast(),
            16,
            values.as_mut_ptr(),
            1,
            &mut st,
        )
    });
    assert_eq!(text(&st.sqlstate), "XX000");
    unsafe { tess_parquet_column_free(s) };
    unsafe { tess_parquet_group_free(group) };
    unsafe { tess_parquet_file_free(file) };
}

#[test]
fn null_pointers_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = ten_rows(dir.path());
    let n = column(file, "n", oid::INT8, -1).unwrap();
    let mut st = status();
    let mut out = ptr::null_mut();
    let none: [*const ColumnHandle; 1] = [ptr::null()];
    assert!(!unsafe { tess_parquet_group(ptr::null(), ptr::null(), 0, 10, &mut out, &mut st) });
    assert!(!unsafe { tess_parquet_group(file, ptr::null(), 1, 10, &mut out, &mut st) });
    assert!(!unsafe { tess_parquet_group(file, none.as_ptr(), 1, 10, &mut out, &mut st) });
    assert!(!unsafe { tess_parquet_group(file, ptr::null(), 0, 10, ptr::null_mut(), &mut st) });
    assert!(out.is_null());
    // A group of no column is made, and reads none.
    assert!(unsafe { tess_parquet_group(file, ptr::null(), 0, 10, &mut out, &mut st) });
    unsafe { tess_parquet_group_free(out) };
    let group = group_of(file, &[n], 10);
    let all = [u64::MAX];
    let asked = rows(0, 10, Some(&[1]), 0, 0, &all);
    let (mut value, mut isnull, mut read) = (0u64, false, false);
    assert!(!unsafe { tess_parquet_group_start(ptr::null_mut(), 0, ptr::null(), 0, &mut st) });
    assert!(!unsafe {
        tess_parquet_group_values(
            ptr::null_mut(),
            0,
            &asked,
            &mut value,
            &mut isnull,
            1,
            &mut read,
            &mut st,
        )
    });
    for null in 0..4 {
        start(group, None).unwrap();
        let ok = unsafe {
            tess_parquet_group_values(
                group,
                0,
                if null == 0 { ptr::null() } else { &asked },
                if null == 1 {
                    ptr::null_mut()
                } else {
                    &mut value
                },
                if null == 2 {
                    ptr::null_mut()
                } else {
                    &mut isnull
                },
                1,
                if null == 3 {
                    ptr::null_mut()
                } else {
                    &mut read
                },
                &mut st,
            )
        };
        assert!(!ok && text(&st.sqlstate) == "XX000", "null {null}");
    }
    unsafe { tess_parquet_group_free(group) };
    unsafe { tess_parquet_group_free(ptr::null_mut()) };
    unsafe { tess_parquet_column_free(n) };
    unsafe { tess_parquet_file_free(file) };
}

/// The outputs of one value, and the status, may be memory the caller has
/// not initialized: the calls write them whole and read none.
#[test]
fn outputs_of_one_value_the_caller_has_not_initialized() {
    let dir = tempfile::tempdir().unwrap();
    let file = ten_rows(dir.path());
    let s = column(file, "s", oid::TEXT, -1).unwrap();
    let mut made = MaybeUninit::<*mut GroupHandle>::uninit();
    let mut st = MaybeUninit::<Status>::uninit();
    let columns = [s.cast_const()];
    assert!(unsafe {
        tess_parquet_group(
            file,
            columns.as_ptr(),
            1,
            10,
            made.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    let group = unsafe { made.assume_init() };
    start(group, None).unwrap();
    let all = [u64::MAX];
    let asked = rows(0, 10, Some(&[3]), 0, 0, &all);
    let mut isnull = [false];
    let (mut bytes, mut read) = (
        MaybeUninit::<usize>::uninit(),
        MaybeUninit::<bool>::uninit(),
    );
    assert!(unsafe {
        tess_parquet_group_text_size(
            group,
            0,
            &asked,
            isnull.as_mut_ptr(),
            1,
            bytes.as_mut_ptr(),
            read.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    assert!(unsafe { read.assume_init() } && unsafe { bytes.assume_init() } > 0);
    let mut data = [ptr::null(); 1];
    let (mut lengths, mut indexes) = ([0u32], [0i32]);
    let mut out = MaybeUninit::<BytesOut>::uninit();
    unsafe {
        let place = out.as_mut_ptr();
        std::ptr::addr_of_mut!((*place).data).write(data.as_mut_ptr());
        std::ptr::addr_of_mut!((*place).lengths).write(lengths.as_mut_ptr());
        std::ptr::addr_of_mut!((*place).indexes).write(indexes.as_mut_ptr());
        std::ptr::addr_of_mut!((*place).len).write(1);
    }
    let mut hold = MaybeUninit::<*mut HoldHandle>::uninit();
    assert!(unsafe {
        tess_parquet_group_bytes(
            group,
            0,
            &asked,
            isnull.as_mut_ptr(),
            out.as_mut_ptr(),
            hold.as_mut_ptr(),
            read.as_mut_ptr(),
            st.as_mut_ptr(),
        )
    });
    let out = unsafe { out.assume_init() };
    assert_eq!((out.nvalues, out.number, lengths[0]), (0, 0, 2));
    unsafe { tess_parquet_hold_free(hold.assume_init()) };
    unsafe { tess_parquet_group_free(group) };
    unsafe { tess_parquet_column_free(s) };
    unsafe { tess_parquet_file_free(file) };
}
