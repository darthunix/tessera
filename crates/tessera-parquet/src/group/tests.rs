use std::path::Path;

use datum_arrow::oid;
use parquet::basic::LogicalType;
use proptest::prelude::*;

use super::*;
use crate::column::{ColumnRequest, map_column};
use crate::error::Error;
use crate::testing::{self, Column, Options};

fn request(name: &str, type_oid: u32) -> ColumnRequest<'_> {
    ColumnRequest {
        name,
        type_oid,
        typmod: -1,
        unit: None,
        utf8: None,
        server_utf8: true,
    }
}

/// The value of row `row` of the column of numbers, `NULL` every seventh.
fn number(row: usize) -> Option<i64> {
    (row % 7 != 3).then(|| row as i64 * 3 - 500)
}

/// The string of row `row`, `NULL` every fifth, one of a few so that a
/// dictionary holds them, some past a short header's 126 bytes.
fn string(row: usize) -> Option<Vec<u8>> {
    (row % 5 != 1).then(|| match row % 4 {
        0 => b"alpha".to_vec(),
        1 => Vec::new(),
        2 => vec![b'x'; 130 + row % 3],
        _ => format!("row {}", row % 9).into_bytes(),
    })
}

/// A file of `rows` rows in groups of `group_rows`, of a column of
/// numbers `n` and one of strings `s`, its pages of `page_rows` rows.
fn file(
    dir: &Path,
    rows: usize,
    group_rows: usize,
    page_rows: usize,
    dictionary: bool,
) -> ParquetFile {
    let path = dir.join("group.parquet");
    let n = Column::new("n", testing::Values::Int64((0..rows).map(number).collect()));
    let s = Column::new("s", testing::Values::Bytes((0..rows).map(string).collect()))
        .logical(LogicalType::String);
    let options = Options {
        page_rows: Some(page_rows),
        ..Options::new(group_rows, dictionary)
    };
    testing::write_with(&path, &[n, s], options).unwrap();
    ParquetFile::open(&path).unwrap()
}

/// A reader of the columns `n` and `s` of `file`, windows of `window`
/// rows.
fn reader(file: &ParquetFile, window: usize) -> GroupReader {
    let columns = [
        map_column(file, &request("n", oid::INT8)).unwrap(),
        map_column(file, &request("s", oid::TEXT)).unwrap(),
    ];
    GroupReader::new(file, &columns, window).unwrap()
}

/// The text of a `Datum` of a `text` value: its bytes past the header.
///
/// # Safety
///
/// `datum` must be the address of a value [`GroupReader::text`] wrote.
unsafe fn text_of(datum: u64) -> Vec<u8> {
    let at = datum as *const u8;
    // SAFETY: as the function's contract says.
    unsafe {
        let first = *at;
        if first & 1 == 1 {
            let len = usize::from(first >> 1) - 1;
            std::slice::from_raw_parts(at.add(1), len).to_vec()
        } else {
            let mut header = [0u8; 4];
            std::ptr::copy_nonoverlapping(at, header.as_mut_ptr(), 4);
            let len = (u32::from_le_bytes(header) >> 2) as usize - 4;
            std::slice::from_raw_parts(at.add(4), len).to_vec()
        }
    }
}

/// An arena aligned to 4 of at least `bytes` bytes.
fn arena(bytes: usize) -> Vec<u32> {
    vec![0u32; bytes.div_ceil(4).max(1)]
}

fn bit(mask: &[u64], row: usize) -> bool {
    mask[row / 64] >> (row % 64) & 1 == 1
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// Any rows of a window, asked in any order, some of them made and
    /// some not, a window forgotten now and then so that it is read again
    /// behind its reader: each call writes the values of the rows it
    /// makes in the order asked, as numbers, as text and in the bytes
    /// form, and leaves the others as they were.
    #[test]
    fn asks_in_any_order_give_the_rows_asked(
        rows in 1usize..600,
        group_rows in 1usize..260,
        page_rows in 1usize..90,
        window in 1usize..130,
        dictionary in any::<bool>(),
        selected in prop::collection::vec(any::<u64>(), 10),
        every in any::<bool>(),
        seed in any::<u64>(),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let file = file(dir.path(), rows, group_rows, page_rows, dictionary);
        let mut group = reader(&file, window);
        let mut random = seed | 1;
        let mut next = move || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random
        };
        let mut first = 0;
        for g in 0..file.metadata().num_row_groups() {
            let len = file.group_rows(g).unwrap() as usize;
            let selection: Vec<u64> = (0..mask_words(len))
                .map(|w| if every { u64::MAX } else { selected[w % selected.len()].rotate_left(g as u32) })
                .collect();
            group.start(g, (!every).then_some(&selection[..])).unwrap();
            let chosen = |row: usize| every || bit(&selection, row);
            let mut start = 0;
            while start < len {
                let wlen = window.min(len - start);
                let mut places: Vec<u16> = (0..wlen).filter(|&r| chosen(start + r)).map(|r| r as u16).collect();
                // Shuffled, and cut to some of them.
                for i in (1..places.len()).rev() {
                    places.swap(i, next() as usize % (i + 1));
                }
                places.truncate(next() as usize % (places.len() + 1));
                let need: Vec<u64> = (0..mask_words(places.len()).max(1)).map(|_| next()).collect();
                let asked = Rows { window: start, len: wlen, places: Places::Each(&places), need: &need };
                let made = |i: usize| bit(&need, i);
                if next() % 4 == 0 {
                    group.forget(0).unwrap();
                    group.forget(1).unwrap();
                }
                let n = places.len();
                let mut values = vec![7u64; n];
                let mut isnull = vec![true; n];
                group.values(0, &asked, &mut values, &mut isnull).unwrap();
                for (i, &p) in places.iter().enumerate() {
                    let row = first + start + usize::from(p);
                    if made(i) {
                        prop_assert_eq!(isnull[i], number(row).is_none());
                        prop_assert_eq!(values[i], number(row).map_or(0, |v| v as u64));
                    } else {
                        prop_assert!(isnull[i] && values[i] == 7);
                    }
                }
                let mut isnull = vec![true; n];
                let (bytes, _) = group.text_size(1, &asked, &mut isnull).unwrap();
                let mut space = arena(bytes);
                let mut values = vec![7u64; n];
                // SAFETY: an arena of the size asked, apart from the values.
                unsafe {
                    group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values).unwrap();
                }
                for (i, &p) in places.iter().enumerate() {
                    let row = first + start + usize::from(p);
                    if !made(i) {
                        prop_assert!(isnull[i] && values[i] == 7);
                        continue;
                    }
                    prop_assert_eq!(isnull[i], string(row).is_none());
                    if let Some(expected) = string(row) {
                        // SAFETY: a value the call just wrote into the arena.
                        prop_assert_eq!(unsafe { text_of(values[i]) }, expected);
                    }
                }
                if places.iter().enumerate().any(|(i, _)| made(i)) {
                    let mut isnull = vec![true; n];
                    let mut data = vec![std::ptr::null(); n];
                    let mut lengths = vec![9u32; n];
                    let mut indexes = vec![-1i32; n];
                    let given = group.bytes(1, &asked, BytesRows {
                        isnull: &mut isnull,
                        data: &mut data,
                        lengths: &mut lengths,
                        indexes: &mut indexes,
                    }).unwrap();
                    // A plain window gives neither; a dictionary may hold no
                    // value where its rows are all NULL.
                    prop_assert!(given.number != 0 || given.nvalues == 0);
                    for (i, &p) in places.iter().enumerate() {
                        let row = first + start + usize::from(p);
                        if !made(i) {
                            prop_assert!(isnull[i] && lengths[i] == 9 && indexes[i] == -1);
                            continue;
                        }
                        prop_assert_eq!(isnull[i], string(row).is_none());
                        if let Some(expected) = string(row) {
                            // SAFETY: the bytes of the window's array, which
                            // `given` keeps.
                            let got = unsafe { std::slice::from_raw_parts(data[i], lengths[i] as usize) };
                            prop_assert_eq!(got, &expected[..]);
                        }
                    }
                    drop(given);
                }
                start += wlen;
            }
            first += len;
        }
    }
}

/// A run of rows asked whole, as a batch of the node asks them.
fn run(window: usize, len: usize, first: usize, n: usize, need: &[u64]) -> Rows<'_> {
    Rows {
        window,
        len,
        places: Places::Run { first, n },
        need,
    }
}

#[test]
fn a_window_is_read_once_for_its_asks_and_again_once_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 300, 300, 50, false);
    let mut group = reader(&file, 100);
    group.start(0, None).unwrap();
    let need = [u64::MAX];
    let (mut values, mut isnull) = (vec![0u64; 64], vec![false; 64]);
    let mut ask = |group: &mut GroupReader, window: usize, first: usize| {
        group
            .values(
                0,
                &run(window, 100, first, 10, &need),
                &mut values,
                &mut isnull,
            )
            .unwrap()
    };
    assert!(ask(&mut group, 0, 0), "the first ask reads");
    assert!(!ask(&mut group, 0, 50), "the same window is held");
    assert!(ask(&mut group, 100, 0), "the next window reads");
    assert!(ask(&mut group, 0, 0), "a window behind reads again");
    group.forget(0).unwrap();
    assert!(ask(&mut group, 0, 0), "a window forgotten reads again");
    // Behind its reader a read holds the rows asked alone.
    assert!(!ask(&mut group, 0, 0));
    assert!(ask(&mut group, 0, 20));
    // A new group forgets every window.
    group.start(0, None).unwrap();
    assert!(ask(&mut group, 0, 0));
}

#[test]
fn a_sampled_forward_read_holds_the_sampled_rows_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 1000, 1000, 64, true);
    let mut group = reader(&file, 1000);
    let mut sample = vec![0u64; mask_words(1000)];
    for row in [2, 70, 71, 501, 999] {
        sample[row / 64] |= 1 << (row % 64);
    }
    group.start(0, Some(&sample)).unwrap();
    let places = [501u16, 2];
    let need = [0b11];
    let (mut values, mut isnull) = (vec![0u64; 2], vec![false; 2]);
    group
        .values(
            0,
            &Rows {
                window: 0,
                len: 1000,
                places: Places::Each(&places),
                need: &need,
            },
            &mut values,
            &mut isnull,
        )
        .unwrap();
    assert_eq!(
        values,
        [number(501).unwrap() as u64, number(2).unwrap() as u64]
    );
    let held = group.slots[0].held.as_ref().unwrap();
    assert_eq!(held.window.rows, sample, "the sample's rows, every one");
    assert_eq!(held.window.array.len(), 5, "and no other");
}

#[test]
fn dictionaries_are_numbered_anew_in_each_group() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 200, 100, 100, true);
    let mut group = reader(&file, 100);
    let need = [1u64];
    for g in 0..2 {
        group.start(g, None).unwrap();
        let mut isnull = [true];
        let mut data = [std::ptr::null()];
        let mut lengths = [0u32];
        let mut indexes = [0i32];
        let given = group
            .bytes(
                1,
                &run(0, 100, 0, 1, &need),
                BytesRows {
                    isnull: &mut isnull,
                    data: &mut data,
                    lengths: &mut lengths,
                    indexes: &mut indexes,
                },
            )
            .unwrap();
        assert_eq!(given.number, 1, "group {g}");
        assert!(given.read);
    }
}

#[test]
fn the_text_sized_is_dropped_by_another_call() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 100, 100, 100, false);
    let mut group = reader(&file, 100);
    group.start(0, None).unwrap();
    let need = [u64::MAX];
    let rows = run(0, 100, 0, 8, &need);
    let mut isnull = vec![false; 8];
    let (bytes, _) = group.text_size(1, &rows, &mut isnull).unwrap();
    let mut values = vec![0u64; 8];
    group.values(0, &rows, &mut values, &mut isnull).unwrap();
    // The column of numbers' call leaves the text of the strings sized.
    let mut space = arena(bytes);
    // SAFETY: an arena of the size asked, apart from the values.
    unsafe { group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values) }.unwrap();
    group.forget(1).unwrap();
    // SAFETY: as above.
    let error = unsafe { group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values) }
        .unwrap_err();
    assert_eq!(error.sqlstate(), "XX000");
}

fn sqlstate(result: Result<impl Sized>) -> String {
    result.map(|_| ()).unwrap_err().sqlstate().to_owned()
}

#[test]
fn asks_the_reader_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 200, 100, 100, false);
    let mut group = reader(&file, 100);
    let need = [1u64];
    let (mut values, mut isnull) = (vec![0u64; 70], vec![false; 70]);
    let rows = run(0, 100, 0, 1, &need);
    assert_eq!(
        sqlstate(group.values(0, &rows, &mut values, &mut isnull)),
        "XX000",
        "no group aimed at"
    );
    assert_eq!(sqlstate(group.start(2, None)), "XX000", "a group past");
    assert_eq!(
        sqlstate(group.start(0, Some(&[1]))),
        "XX000",
        "a short selection"
    );
    let selection = [0b10, 0];
    let short_need = run(0, 100, 1, 70, &need);
    let second = [0b10u64];
    for (column, rows, n, why) in [
        (
            0,
            run(0, 100, usize::MAX, 2, &second),
            2,
            "a run past every place",
        ),
        (2, run(0, 100, 1, 1, &need), 1, "a column past"),
        (0, rows, 1, "a row not selected"),
        (0, run(0, 100, 100, 1, &need), 1, "a row past"),
        (0, run(0, 101, 1, 1, &need), 1, "a window past"),
        (0, run(0, 100, 1, 5, &need), 4, "short outputs"),
        (0, short_need, 70, "a short need"),
    ] {
        group.start(0, Some(&selection)).unwrap();
        assert_eq!(
            sqlstate(group.values(column, &rows, &mut values[..n], &mut isnull[..n])),
            "XX000",
            "{why}"
        );
        // A call that failed leaves the reader aimed at no group.
        let fine = run(0, 100, 1, 1, &need);
        assert_eq!(
            sqlstate(group.values(0, &fine, &mut values, &mut isnull)),
            "XX000",
            "after {why}"
        );
    }
    group.start(0, Some(&selection)).unwrap();
    // No row needed reads nothing and writes nothing, in each form.
    let none = [0u64];
    let nothing = run(0, 100, 0, 3, &none);
    assert!(!group.values(0, &nothing, &mut values, &mut isnull).unwrap());
    let given = group
        .bytes(
            1,
            &nothing,
            BytesRows {
                isnull: &mut [false; 3],
                data: &mut [std::ptr::null(); 3],
                lengths: &mut [0; 3],
                indexes: &mut [0; 3],
            },
        )
        .unwrap();
    assert!(!given.read && given.array.is_none());
    // Forgetting fails as any call does: for a column past, and then for
    // a reader aimed at no group.
    assert_eq!(sqlstate(group.forget(2)), "XX000");
    assert_eq!(sqlstate(group.forget(0)), "XX000");
    let error: Error = GroupReader::new(&file, &[], 0).map(|_| ()).unwrap_err();
    assert_eq!(error.sqlstate(), "XX000");
}

/// A window held is not taken for a window of other bounds that reach
/// past the group.
#[test]
fn a_window_past_its_group_is_refused_when_held_too() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 100, 100, 100, false);
    let mut group = reader(&file, 200);
    group.start(0, None).unwrap();
    let need = [1u64];
    let (mut values, mut isnull) = ([0u64], [false]);
    assert!(
        group
            .values(0, &run(0, 100, 0, 1, &need), &mut values, &mut isnull)
            .unwrap()
    );
    let past = run(0, 150, 0, 1, &need);
    assert_eq!(
        sqlstate(group.values(0, &past, &mut values, &mut isnull)),
        "XX000"
    );
}

#[test]
fn a_group_past_the_rows_of_a_mask_is_refused() {
    let past = usize::try_from(MAX_GROUP_ROWS + 1).unwrap();
    assert_eq!(sqlstate(every_row(past)), "54000");
    assert_eq!(every_row(130).unwrap()[..], [u64::MAX, u64::MAX, 0b11]);
}

/// A value that fails its check names its place among the rows asked,
/// not among the rows held, and leaves no output of a row written.
#[test]
fn a_value_that_fails_is_named_by_its_place_asked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.parquet");
    let strings: Vec<&[u8]> = vec![b"a", b"b", b"c", b"\xff", b"e"];
    let column = Column::bytes("s", &strings);
    testing::write(&path, &[column], 5, false).unwrap();
    let file = ParquetFile::open(&path).unwrap();
    let columns = [map_column(&file, &request("s", oid::TEXT)).unwrap()];
    let mut group = GroupReader::new(&file, &columns, 5).unwrap();
    group.start(0, Some(&[0b11010])).unwrap();
    // Held: rows 1, 3 and 4; asked: 4, then 3.
    let places = [4u16, 3];
    let need = [0b11];
    let rows = Rows {
        window: 0,
        len: 5,
        places: Places::Each(&places),
        need: &need,
    };
    let mut isnull = [false; 2];
    let error = group.text_size(0, &rows, &mut isnull).unwrap_err();
    assert_eq!((error.sqlstate(), error.row()), ("22021", Some(1)));
    assert_eq!(isnull, [false; 2]);
}

/// The calls that read no window allocate nothing: the values, the
/// sizing of text and its writing, over a window held, and the bytes
/// form, but for the check of its rows that a build with assertions
/// makes. With `--cfg count_allocations` the test links the allocator of
/// `alloc-count`; without it no allocation is counted.
#[test]
fn asks_of_a_window_held_take_no_memory() {
    #[cfg(count_allocations)]
    use alloc_count::allocations;
    #[cfg(not(count_allocations))]
    fn allocations() -> usize {
        0
    }
    let dir = tempfile::tempdir().unwrap();
    for dictionary in [false, true] {
        let file = file(dir.path(), 300, 300, 300, dictionary);
        let mut group = reader(&file, 300);
        group.start(0, None).unwrap();
        let need = [u64::MAX];
        let (mut values, mut isnull) = (vec![0u64; 64], vec![false; 64]);
        let mut space = arena(64 * 140);
        // The first asks read the window and make the columns' arrays.
        group
            .values(0, &run(0, 300, 0, 64, &need), &mut values, &mut isnull)
            .unwrap();
        group
            .text_size(1, &run(0, 300, 0, 64, &need), &mut isnull)
            .unwrap();
        let mut data = vec![std::ptr::null(); 64];
        let (mut lengths, mut indexes) = (vec![0u32; 64], vec![0i32; 64]);
        let mut ask_bytes = |group: &mut GroupReader, rows: &Rows<'_>, isnull: &mut [bool]| {
            let out = BytesRows {
                isnull,
                data: &mut data,
                lengths: &mut lengths,
                indexes: &mut indexes,
            };
            assert!(!group.bytes(1, rows, out).unwrap().read);
        };
        ask_bytes(&mut group, &run(0, 300, 0, 64, &need), &mut isnull);
        for first in [64, 128, 0] {
            let rows = run(0, 300, first, 64, &need);
            let before = allocations();
            assert!(!group.values(0, &rows, &mut values, &mut isnull).unwrap());
            let (bytes, read) = group.text_size(1, &rows, &mut isnull).unwrap();
            assert!(!read && bytes <= space.len() * 4);
            // SAFETY: an arena of the size asked, apart from the values.
            unsafe { group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values) }
                .unwrap();
            if !cfg!(debug_assertions) {
                ask_bytes(&mut group, &rows, &mut isnull);
            }
            assert_eq!(allocations(), before, "an ask of a window held took memory");
        }
    }
    // A column whose rule the cheaper check does not take, varchar(3), is
    // read row by row, into the vectors the column keeps.
    let path = dir.path().join("short.parquet");
    let short: Vec<&[u8]> = vec![b"abc", b"de", b"f"];
    testing::write(
        &path,
        &[Column::bytes("s", &short).logical(LogicalType::String)],
        3,
        false,
    )
    .unwrap();
    let file = ParquetFile::open(&path).unwrap();
    let varchar = ColumnRequest {
        typmod: 3 + 4,
        ..request("s", oid::VARCHAR)
    };
    let columns = [map_column(&file, &varchar).unwrap()];
    let mut group = GroupReader::new(&file, &columns, 3).unwrap();
    group.start(0, None).unwrap();
    let need = [0b111u64];
    let rows = run(0, 3, 0, 3, &need);
    let mut isnull = [false; 3];
    let mut data = [std::ptr::null(); 3];
    let (mut lengths, mut indexes) = ([0u32; 3], [0i32; 3]);
    for round in 0..3 {
        let before = allocations();
        let given = group
            .bytes(
                0,
                &rows,
                BytesRows {
                    isnull: &mut isnull,
                    data: &mut data,
                    lengths: &mut lengths,
                    indexes: &mut indexes,
                },
            )
            .unwrap();
        assert_eq!(given.read, round == 0);
        drop(given);
        if round > 0 && !cfg!(debug_assertions) {
            assert_eq!(allocations(), before, "a read row by row took memory");
        }
    }
    assert_eq!(lengths, [3, 2, 1]);
    // No window or dictionary went through the cheaper check.
    let making = &group.slots[0].making;
    assert_eq!((making.windows_checked, making.values_checked), (0, 0));
}
