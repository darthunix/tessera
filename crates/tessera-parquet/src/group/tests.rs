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

    /// Any rows of a window, asked in any order or as a run of selected
    /// rows, some of them made and some not or all made, a window
    /// forgotten now and then after its text so that its bytes form reads
    /// it again behind its reader:
    /// each call writes the values of the rows it makes in the order
    /// asked, as numbers, as text and in the bytes form, and leaves the
    /// others as they were.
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
                // A run of selected rows from one of them, as a batch asks;
                // selected rows that follow each other among the selected,
                // as a batch of a narrowed selection asks, now and then with
                // two swapped or one left out between the first and the
                // last; or the rows shuffled and cut to some of them.
                let kind = if places.is_empty() { 2 } else { next() % 4 };
                let as_run = kind == 0;
                if as_run {
                    let from = usize::from(places[next() as usize % places.len()]);
                    let most = 1 + next() as usize % wlen;
                    places = (from..wlen)
                        .take_while(|&r| chosen(start + r))
                        .take(most)
                        .map(|r| r as u16)
                        .collect();
                } else if kind == 1 {
                    let from = next() as usize % places.len();
                    let most = 1 + next() as usize % places.len();
                    places = places[from..].iter().take(most).copied().collect();
                    let len = places.len();
                    match next() % 3 {
                        0 if len >= 4 => places.swap(1 + next() as usize % (len - 3), 2 + next() as usize % (len - 3)),
                        1 if len >= 3 => {
                            places.remove(1 + next() as usize % (len - 2));
                        }
                        _ => {}
                    }
                } else {
                    for i in (1..places.len()).rev() {
                        places.swap(i, next() as usize % (i + 1));
                    }
                    places.truncate(next() as usize % (places.len() + 1));
                }
                let need: Vec<u64> = (0..mask_words(places.len()).max(1))
                    .map(|_| if next() % 2 == 0 { u64::MAX } else { next() })
                    .collect();
                let asked = Rows {
                    window: start,
                    len: wlen,
                    places: if as_run {
                        Places::Run { first: usize::from(places[0]), n: places.len() }
                    } else {
                        Places::Each(&places)
                    },
                    need: &need,
                };
                let made = |i: usize| bit(&need, i);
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
                // The arena holds the text of the rows made and of no other,
                // in their order in the window: no row an earlier ask left
                // asked.
                let mut sized: Vec<usize> = places
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| made(i))
                    .map(|(_, &p)| first + start + usize::from(p))
                    .collect();
                sized.sort_unstable();
                let texts: Vec<Option<(*const u8, usize)>> = sized
                    .iter()
                    .map(|&row| string(row).map(|text| (std::ptr::null(), text.len())))
                    .collect();
                prop_assert_eq!(bytes, crate::values::arena_bytes(&texts));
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
                if next() % 4 == 0 {
                    group.forget(0).unwrap();
                    group.forget(1).unwrap();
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
                        // A NULL row's entries are cleared, and a plain
                        // window's indexes are 0.
                        if isnull[i] {
                            prop_assert!(data[i].is_null() && lengths[i] == 0 && indexes[i] == 0);
                        } else if given.number == 0 {
                            prop_assert_eq!(indexes[i], 0);
                        }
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

/// Rows asked across a word of the rows held, as places that rise and as
/// a run, then one row of the next window: the text sized is that row's
/// alone, as an ask leaves no row asked for the next.
#[test]
fn an_ask_leaves_no_row_asked_for_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 300, 300, 100, false);
    let need = [u64::MAX; 2];
    let rising: Vec<u16> = (60..130).collect();
    let one = [0u16];
    for as_run in [false, true] {
        let mut group = reader(&file, 150);
        group.start(0, None).unwrap();
        let rows = if as_run {
            run(0, 150, 60, 70, &need)
        } else {
            Rows {
                window: 0,
                len: 150,
                places: Places::Each(&rising),
                need: &need,
            }
        };
        let mut isnull = vec![true; 70];
        group.text_size(1, &rows, &mut isnull).unwrap();
        let next = Rows {
            window: 150,
            len: 150,
            places: Places::Each(&one),
            need: &need,
        };
        let mut isnull = [true];
        let (bytes, read) = group.text_size(1, &next, &mut isnull).unwrap();
        assert!(read);
        let text = [string(150).map(|text| (std::ptr::null(), text.len()))];
        assert_eq!(
            bytes,
            crate::values::arena_bytes(&text),
            "as a run: {as_run}"
        );
    }
}

/// Text of dense rows, every row of each window asked: a NULL row's
/// `Datum` is 0 though the same place held a value in the window before.
#[test]
fn dense_text_gives_a_null_row_no_address_of_the_window_before() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 202, 202, 50, false);
    let mut group = reader(&file, 101);
    group.start(0, None).unwrap();
    let need = [u64::MAX; 2];
    for window in [0, 101] {
        let rows = run(window, 101, 0, 101, &need);
        let mut isnull = vec![true; 101];
        let (bytes, _) = group.text_size(1, &rows, &mut isnull).unwrap();
        let mut space = arena(bytes);
        let mut values = vec![7u64; 101];
        // SAFETY: an arena of the size asked, apart from the values.
        unsafe { group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values) }.unwrap();
        for (i, (&null, &value)) in isnull.iter().zip(&values).enumerate() {
            let row = window + i;
            match string(row) {
                None => assert!(null && value == 0, "row {row}"),
                // SAFETY: the address of a value the call wrote.
                Some(text) => assert!(!null && unsafe { text_of(value) } == text, "row {row}"),
            }
        }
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

#[test]
fn the_text_sized_is_dropped_by_another_ask_of_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 100, 100, 100, false);
    let mut group = reader(&file, 100);
    group.start(0, None).unwrap();
    let need = [u64::MAX];
    let mut isnull = vec![false; 8];
    let (bytes, _) = group
        .text_size(1, &run(0, 100, 0, 8, &need), &mut isnull)
        .unwrap();
    // The bytes form of other rows of the same column, over the window
    // still held: the text sized before is not for its rows.
    let mut data = vec![std::ptr::null(); 8];
    let (mut lengths, mut indexes) = (vec![0u32; 8], vec![0i32; 8]);
    let out = BytesRows {
        isnull: &mut isnull,
        data: &mut data,
        lengths: &mut lengths,
        indexes: &mut indexes,
    };
    assert!(!group.bytes(1, &run(0, 100, 8, 8, &need), out).unwrap().read);
    let mut values = vec![0u64; 8];
    let mut space = arena(bytes);
    // SAFETY: an arena of the size asked, apart from the values.
    let error = unsafe { group.text(1, space.as_mut_ptr().cast(), space.len() * 4, &mut values) }
        .unwrap_err();
    assert_eq!(error.sqlstate(), "XX000");
}

#[test]
fn places_count_the_rows_asked() {
    let none = Places::Run { first: 3, n: 0 };
    let two = Places::Each(&[5, 1]);
    assert!(none.is_empty());
    assert_eq!(none.len(), 0);
    assert!(!two.is_empty());
    assert_eq!(two.len(), 2);
}

/// The C side refuses a group past the rows of a mask of a bit a row in
/// one allocation of PostgreSQL's, a GiB less a byte, before it aims the
/// reader; the reader's own limit is the same.
#[test]
fn the_most_rows_of_a_group_are_those_of_a_mask_postgresql_allocates() {
    assert_eq!(MAX_GROUP_ROWS, 8_589_934_528);
}

/// A reader its caller failed, as the C entries do after a panic, reads
/// nothing until it is aimed again.
#[test]
fn a_reader_failed_by_its_caller_is_aimed_at_no_group() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 100, 100, 100, false);
    let mut group = reader(&file, 100);
    let need = [1u64];
    let rows = run(0, 100, 0, 1, &need);
    let (mut values, mut isnull) = ([0u64], [false]);
    group.start(0, None).unwrap();
    group.fail();
    assert_eq!(
        sqlstate(group.values(0, &rows, &mut values, &mut isnull)),
        "XX000"
    );
    group.start(0, None).unwrap();
    group.values(0, &rows, &mut values, &mut isnull).unwrap();
    assert_eq!(values[0], number(0).unwrap() as u64);
}

/// Each output shorter than the rows asked, alone, is refused.
#[test]
fn an_output_shorter_than_the_rows_asked_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 100, 100, 100, false);
    let mut group = reader(&file, 100);
    group.start(0, None).unwrap();
    let need = [u64::MAX];
    let rows = run(0, 100, 0, 4, &need);
    for (values, isnull) in [(4, 3), (3, 4)] {
        let (mut v, mut n) = (vec![0u64; values], vec![false; isnull]);
        assert_eq!(sqlstate(group.values(0, &rows, &mut v, &mut n)), "XX000");
        group.start(0, None).unwrap();
    }
    for short in 0..4 {
        let len = |output| if output == short { 3 } else { 4 };
        let mut isnull = vec![false; len(0)];
        let mut data = vec![std::ptr::null(); len(1)];
        let mut lengths = vec![0u32; len(2)];
        let mut indexes = vec![0i32; len(3)];
        let out = BytesRows {
            isnull: &mut isnull,
            data: &mut data,
            lengths: &mut lengths,
            indexes: &mut indexes,
        };
        assert_eq!(sqlstate(group.bytes(1, &rows, out)), "XX000", "{short}");
        group.start(0, None).unwrap();
    }
}

/// A window longer than the reader's inside its group, and one inside
/// the reader's past its group, are each refused.
#[test]
fn a_window_past_the_reader_s_or_the_group_s_alone_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 200, 200, 100, false);
    let mut group = reader(&file, 100);
    let need = [1u64];
    let (mut values, mut isnull) = ([0u64], [false]);
    for (window, len) in [(0, 150), (150, 100)] {
        group.start(0, None).unwrap();
        let rows = run(window, len, 0, 1, &need);
        assert_eq!(
            sqlstate(group.values(0, &rows, &mut values, &mut isnull)),
            "XX000",
            "{window} {len}"
        );
    }
}

/// The words a run or rising rows set reach the window's last word and
/// no further: a window of one word asked whole, again and again.
#[test]
fn the_rows_asked_of_a_window_of_one_word_are_cleared_within_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 128, 128, 64, false);
    let mut group = reader(&file, 64);
    group.start(0, None).unwrap();
    let need = [u64::MAX];
    let places: Vec<u16> = (32..64).collect();
    let rising = Rows {
        window: 0,
        len: 64,
        places: Places::Each(&places),
        need: &need,
    };
    let (mut values, mut isnull) = (vec![0u64; 64], vec![false; 64]);
    for rows in [run(0, 64, 0, 64, &need), rising, run(0, 64, 0, 64, &need)] {
        group.values(0, &rows, &mut values, &mut isnull).unwrap();
        let first = match rows.places {
            Places::Run { first, .. } => first,
            Places::Each(places) => usize::from(places[0]),
        };
        for (i, null) in isnull[..rows.places.len()].iter().enumerate() {
            assert_eq!(!null, number(first + i).is_some(), "row {}", first + i);
        }
    }
}

/// A batch's run of rows under a selection, the rows its mask leaves out
/// not held: the rows needed come from their own places, though every
/// word of the mask but none is full.
#[test]
fn a_run_under_a_selection_takes_the_rows_needed_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 128, 128, 128, false);
    let mut group = reader(&file, 128);
    let odd = [0xAAAA_AAAA_AAAA_AAAAu64; 2];
    group.start(0, Some(&odd)).unwrap();
    let (mut values, mut isnull) = (vec![0u64; 64], vec![false; 64]);
    group
        .values(0, &run(0, 128, 0, 64, &odd[..1]), &mut values, &mut isnull)
        .unwrap();
    for row in (1..64).step_by(2) {
        match number(row) {
            Some(v) => assert!(!isnull[row] && values[row] == v as u64, "row {row}"),
            None => assert!(isnull[row], "row {row}"),
        }
    }
}

/// Places that repeat one, though as many as the rows held from the
/// first to the last, give the row repeated: they do not rise.
#[test]
fn a_place_repeated_is_not_rising_rows() {
    let dir = tempfile::tempdir().unwrap();
    let file = file(dir.path(), 8, 8, 8, false);
    let mut group = reader(&file, 8);
    group.start(0, None).unwrap();
    let places = [4u16, 4, 6];
    let need = [0b111];
    let rows = Rows {
        window: 0,
        len: 8,
        places: Places::Each(&places),
        need: &need,
    };
    let (mut values, mut isnull) = (vec![0u64; 3], vec![false; 3]);
    group.values(0, &rows, &mut values, &mut isnull).unwrap();
    let want: Vec<u64> = [4, 4, 6].map(|r| number(r).unwrap() as u64).to_vec();
    assert_eq!(values, want);
}

/// The bytes form of a dictionary's rows asked apart gives each row the
/// index of its value, as an ask of every row does.
#[test]
fn rows_of_a_dictionary_asked_apart_keep_their_indexes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.parquet");
    let strings = [b"x", b"y", b"x", b"z", b"y"];
    strings_file(
        &path,
        strings.iter().map(|s| Some(s.to_vec())).collect(),
        true,
    );
    let mut group = one_column(&path, &request("s", oid::TEXT), 5);
    let (every, ..) = bytes_of(&mut group, 0, 5, &[0b11111]).unwrap();
    assert!(every.iter().any(|v| v.as_ref().unwrap().1 != 0));
    let (apart, ..) = bytes_of(&mut group, 0, 5, &[0b10110]).unwrap();
    for row in [1, 2, 4] {
        assert_eq!(apart[row], every[row], "row {row}");
    }
}

/// A value of a dense ask that fails is named by its place among the
/// rows asked, not among the rows held: rows 1 to 3 asked, row 3 bad.
#[test]
fn a_value_of_dense_rows_that_fails_is_named_by_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.parquet");
    let strings: Vec<&[u8]> = vec![b"a", b"b", b"c", b"\xff"];
    testing::write(&path, &[Column::bytes("s", &strings)], 4, false).unwrap();
    let mut group = one_column(&path, &request("s", oid::TEXT), 4);
    let mut isnull = [false; 3];
    let error = group
        .text_size(0, &run(0, 4, 1, 3, &[0b111]), &mut isnull)
        .unwrap_err();
    assert_eq!((error.sqlstate(), error.row()), ("22021", Some(2)));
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

/// A reader of the one column `s` of the file at `path`, read as
/// `request` says, windows of `window` rows, aimed at the file's first
/// group.
/// A column read through its dictionary in one group and plain in the
/// next, whose writer fell back to plain pages: a dense batch of the
/// plain window gives indexes of 0, though the dictionary window's batch
/// at the same places gave its own.
#[test]
fn a_plain_window_after_a_dictionary_gives_indexes_of_zero() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fallback.parquet");
    let strings = (0..200).map(|row| {
        Some(match row < 100 {
            true => format!("{}", row % 2).into_bytes(),
            false => format!("value {row:04}").into_bytes(),
        })
    });
    let s =
        Column::new("s", testing::Values::Bytes(strings.collect())).logical(LogicalType::String);
    let options = Options {
        page_rows: Some(50),
        dictionary_bytes: Some(64),
        ..Options::new(100, true)
    };
    testing::write_with(&path, &[s], options).unwrap();
    let mut group = one_column(&path, &request("s", oid::TEXT), 50);
    let need = [u64::MAX];
    let mut numbers = Vec::new();
    for g in 0..2 {
        group.start(g, None).unwrap();
        let mut isnull = [true; 50];
        let mut data = [std::ptr::null(); 50];
        let mut lengths = [9u32; 50];
        let mut indexes = [-1i32; 50];
        let given = group
            .bytes(
                0,
                &run(0, 50, 0, 50, &need),
                BytesRows {
                    isnull: &mut isnull,
                    data: &mut data,
                    lengths: &mut lengths,
                    indexes: &mut indexes,
                },
            )
            .unwrap();
        if given.number == 0 {
            assert!(indexes.iter().all(|&i| i == 0), "group {g}");
        } else {
            assert!(indexes.iter().any(|&i| i != 0), "group {g}");
        }
        numbers.push(given.number);
    }
    assert!(numbers[0] != 0 && numbers[1] == 0, "{numbers:?}");
}

fn one_column(path: &Path, request: &ColumnRequest<'_>, window: usize) -> GroupReader {
    let file = ParquetFile::open(path).unwrap();
    let columns = [map_column(&file, request).unwrap()];
    let mut group = GroupReader::new(&file, &columns, window).unwrap();
    group.start(0, None).unwrap();
    group
}

/// What the bytes form of column 0 gave for the rows `need` asks of the
/// window of `len` rows from `window`: of each row, its bytes and index
/// where it is asked and not `NULL`; the count of values and the number.
type Seen = (Vec<Option<(Vec<u8>, i32)>>, u32, u64);

fn bytes_of(group: &mut GroupReader, window: usize, len: usize, need: &[u64]) -> Result<Seen> {
    let mut isnull = vec![true; len];
    let mut data = vec![std::ptr::null(); len];
    let (mut lengths, mut indexes) = (vec![0u32; len], vec![0i32; len]);
    let out = BytesRows {
        isnull: &mut isnull,
        data: &mut data,
        lengths: &mut lengths,
        indexes: &mut indexes,
    };
    let given = group.bytes(0, &run(window, len, 0, len, need), out)?;
    let seen = (0..len)
        .map(|i| {
            // SAFETY: the bytes of the window's array, which `given` keeps.
            (!isnull[i]).then(|| unsafe {
                let value = std::slice::from_raw_parts(data[i], lengths[i] as usize);
                (value.to_vec(), indexes[i])
            })
        })
        .collect();
    Ok((seen, given.nvalues, given.number))
}

fn strings_file(path: &Path, strings: Vec<Option<Vec<u8>>>, dictionary: bool) {
    let rows = strings.len();
    let column = Column::new("s", testing::Values::Bytes(strings));
    testing::write(path, &[column], rows, dictionary).unwrap();
}

/// Text into an arena, plain and through a dictionary: short headers and
/// long ones, aligned, at the edge of a short header and past it, an
/// empty value and a `NULL`; a value that is not UTF-8 fails at its place
/// asked; an arena shorter than its size or not aligned is refused.
#[test]
fn text_into_an_arena_with_short_and_long_headers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let strings: Vec<Option<Vec<u8>>> = vec![
        Some(b"short".to_vec()),
        None,
        Some(vec![b'x'; 300]),
        Some(Vec::new()),
        Some(vec![b'y'; 126]),
        Some(vec![b'z'; 127]),
        Some(b"\xff".to_vec()),
    ];
    let all = [u64::MAX];
    for dictionary in [false, true] {
        strings_file(&path, strings.clone(), dictionary);
        let mut group = one_column(&path, &request("s", oid::TEXT), 7);
        let mut isnull = [false; 7];
        let error = group
            .text_size(0, &run(0, 7, 0, 7, &all), &mut isnull)
            .unwrap_err();
        assert_eq!((error.sqlstate(), error.row()), ("22021", Some(6)));
        let rows = run(0, 7, 0, 6, &all);
        let mut size = |group: &mut GroupReader| {
            group.start(0, None).unwrap();
            group.text_size(0, &rows, &mut isnull).unwrap().0
        };
        let bytes = size(&mut group);
        let mut space = arena(bytes + 4);
        let mut values = [9u64; 7];
        // SAFETY: an arena of the size asked, apart from the values.
        unsafe { group.text(0, space.as_mut_ptr().cast(), bytes, &mut values) }.unwrap();
        for (row, &value) in values[..6].iter().enumerate() {
            match &strings[row] {
                None => assert_eq!(value, 0, "row {row}"),
                Some(expected) => {
                    // SAFETY: a value the call just wrote into the arena.
                    assert_eq!(unsafe { text_of(value) }, *expected, "row {row}");
                    if expected.len() > 126 {
                        assert_eq!(value % 4, 0, "a long header aligned");
                    }
                }
            }
        }
        assert_eq!(values[6], 9, "a row not asked is left");
        size(&mut group);
        // SAFETY: as above, the length given short.
        let short = unsafe { group.text(0, space.as_mut_ptr().cast(), bytes - 1, &mut values) };
        assert_eq!(sqlstate(short), "XX000");
        size(&mut group);
        let unaligned = space.as_mut_ptr().cast::<u8>().wrapping_add(1);
        // SAFETY: as above, the arena moved by a byte inside its space.
        let unaligned = unsafe { group.text(0, unaligned, bytes, &mut values) };
        assert_eq!(sqlstate(unaligned), "XX000");
    }
}

/// A value out of its type's range fails at its place asked, and leaves
/// the outputs as they were.
#[test]
fn a_value_out_of_range_leaves_the_outputs_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let seconds = Column::int64("s", &[946_684_800, i64::MAX]);
    testing::write(&path, &[seconds], 2, false).unwrap();
    let timestamp = ColumnRequest {
        unit: Some(datum_arrow::Unit::Seconds),
        ..request("s", oid::TIMESTAMP)
    };
    let mut group = one_column(&path, &timestamp, 2);
    let places = [1u16, 0];
    let need = [0b11];
    let rows = Rows {
        window: 0,
        len: 2,
        places: Places::Each(&places),
        need: &need,
    };
    let (mut values, mut isnull) = ([7u64; 2], [true; 2]);
    let error = group
        .values(0, &rows, &mut values, &mut isnull)
        .unwrap_err();
    assert_eq!((error.sqlstate(), error.row()), ("22008", Some(0)));
    assert_eq!((values, isnull), ([7; 2], [true; 2]));
}

/// One values array, one number: the windows of a chunk read forward and
/// the asks of one window give the same number, 1 the first, its values
/// checked once; a window read behind them, decoded anew, a greater one,
/// checked again; the window after it yet a greater one.
#[test]
fn a_number_kept_for_one_values_array_and_new_for_another() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("k.parquet");
    let strings = (0..200).map(|r| Some(vec![b'a' + (r % 7) as u8])).collect();
    strings_file(&path, strings, true);
    let mut group = one_column(&path, &request("s", oid::TEXT), 20);
    let need = [(1u64 << 20) - 1];
    let number_of = |group: &mut GroupReader, window: usize| {
        let (_, nvalues, number) = bytes_of(group, window, 20, &need).unwrap();
        assert_eq!(nvalues, 7);
        let (_, _, again) = bytes_of(group, window, 20, &need).unwrap();
        assert_eq!(again, number, "two asks of one window");
        number
    };
    let checked = |group: &GroupReader| group.slots[0].making.values_checked;
    let forward = [0, 20, 40].map(|window| number_of(&mut group, window));
    assert_eq!(forward, [1; 3], "one array, one number");
    assert_eq!(checked(&group), 7, "one array, checked once");
    let behind = number_of(&mut group, 0);
    assert!(behind > forward[0]);
    assert_eq!(checked(&group), 14, "a new number, checked again");
    let after = number_of(&mut group, 60);
    assert!(after > behind);
    assert_eq!(checked(&group), 21);
}

/// Past the last number of a group the call fails, its outputs as they
/// were.
#[test]
fn no_number_past_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l.parquet");
    let strings = (0..7).map(|r| Some(vec![b'a' + r % 3])).collect();
    strings_file(&path, strings, true);
    let mut group = one_column(&path, &request("s", oid::TEXT), 7);
    group.slots[0].making.numbers = u64::MAX - 1;
    let need = [0b111_1111];
    assert_eq!(bytes_of(&mut group, 0, 7, &need).unwrap().2, u64::MAX);
    group.forget(0).unwrap();
    let mut isnull = [true; 7];
    let mut data = [std::ptr::null(); 7];
    let (mut lengths, mut indexes) = ([9u32; 7], [-1i32; 7]);
    let out = BytesRows {
        isnull: &mut isnull,
        data: &mut data,
        lengths: &mut lengths,
        indexes: &mut indexes,
    };
    assert_eq!(
        sqlstate(group.bytes(0, &run(0, 7, 0, 7, &need), out)),
        "XX000"
    );
    assert!(isnull == [true; 7] && data.iter().all(|p| p.is_null()));
    assert_eq!((lengths, indexes), ([9; 7], [-1; 7]));
}

/// A row the cheaper check cannot give, here a value past the two bytes a
/// test lets it give, sends its window to the read row by row, plain and
/// through a dictionary: the rows as the cheaper check gives them where
/// it can, the long value among them.
#[test]
fn a_row_the_cheaper_check_cannot_give_is_read_row_by_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.parquet");
    let strings: Vec<Option<Vec<u8>>> = vec![
        Some(b"ab".to_vec()),
        None,
        Some(b"abc".to_vec()),
        Some(Vec::new()),
    ];
    let need = [0b1111];
    for dictionary in [false, true] {
        strings_file(&path, strings.clone(), dictionary);
        let mut fast = one_column(&path, &request("s", oid::TEXT), 4);
        let mut short = one_column(&path, &request("s", oid::TEXT), 4);
        short.slots[0].making.max_fast = 2;
        let got = bytes_of(&mut short, 0, 4, &need).unwrap();
        let fast_got = bytes_of(&mut fast, 0, 4, &need).unwrap();
        assert_eq!(got, fast_got, "dictionary {dictionary}");
        assert_eq!(got.0[2].as_ref().map(|(b, _)| &b[..]), Some(&b"abc"[..]));
        assert_eq!(got.1 > 0, dictionary, "through the dictionary's slots");
    }
}

/// A cheaper check that disagrees with the plan, here a plain window taken
/// as passing although a value is not UTF-8, fails the call in a debug
/// build before any output is written.
#[test]
#[cfg(debug_assertions)]
fn a_cheaper_check_that_disagrees_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.parquet");
    strings_file(
        &path,
        vec![Some(b"a".to_vec()), Some(b"\xff".to_vec())],
        false,
    );
    let mut group = one_column(&path, &request("s", oid::TEXT), 2);
    // The first row alone, which reads the window.
    bytes_of(&mut group, 0, 2, &[0b01]).unwrap();
    group.slots[0].making.window_passes = Some(true);
    let mut isnull = [true; 2];
    let mut data = [std::ptr::null(); 2];
    let (mut lengths, mut indexes) = ([9u32; 2], [-1i32; 2]);
    let out = BytesRows {
        isnull: &mut isnull,
        data: &mut data,
        lengths: &mut lengths,
        indexes: &mut indexes,
    };
    assert_eq!(
        sqlstate(group.bytes(0, &run(0, 2, 0, 2, &[0b11]), out)),
        "XX000"
    );
    assert!(isnull == [true; 2] && data.iter().all(|p| p.is_null()));
    assert_eq!((lengths, indexes), ([9; 2], [-1; 2]));
}

/// Through a dictionary, the values array is checked whole once for the
/// chunk, and the windows after take their rows' bytes without a check;
/// a dictionary with a value that is not UTF-8 sends its windows to the
/// read row by row, which fails a window only where a row asked names the
/// value, at the first such row. A plain window is checked value by value
/// once, however many asks it gets.
#[test]
fn a_dictionary_checked_once_and_a_window_once() {
    let dir = tempfile::tempdir().unwrap();
    let all = [(1u64 << 20) - 1];
    for bad in [false, true] {
        // Rows of "a" and "b", then "c" from row 40, and at row 50 bytes
        // that are not UTF-8 where the dictionary has them.
        let strings = (0..60)
            .map(|r| {
                Some(match r {
                    50 if bad => b"\xff".to_vec(),
                    r if r >= 40 => b"c".to_vec(),
                    r => vec![b'a' + (r % 2) as u8],
                })
            })
            .collect();
        let path = dir.path().join(format!("d{bad}.parquet"));
        strings_file(&path, strings, true);
        let mut group = one_column(&path, &request("s", oid::TEXT), 20);
        let nvalues = if bad { 4 } else { 3 };
        assert!(bytes_of(&mut group, 0, 20, &all).is_ok());
        let making = &group.slots[0].making;
        assert_eq!(making.values_checked, nvalues, "the whole dictionary");
        assert_eq!(making.dictionary_passes, Some(!bad));
        assert!(bytes_of(&mut group, 20, 20, &all).is_ok());
        // Row 10 of this window, the group's row 50, left out: no error.
        let without = [all[0] & !(1 << 10)];
        assert!(bytes_of(&mut group, 40, 20, &without).is_ok());
        let making = &group.slots[0].making;
        assert_eq!(making.values_checked, nvalues, "checked once");
        let result = bytes_of(&mut group, 40, 20, &all).map(|_| ());
        if bad {
            let error = result.unwrap_err();
            assert_eq!((error.sqlstate(), error.row()), ("22021", Some(10)));
        } else {
            result.unwrap();
        }
    }
    // Plain: each window passes once, however many asks.
    let path = dir.path().join("p.parquet");
    let strings = (0..60).map(|r| Some(vec![b'a' + (r % 5) as u8])).collect();
    strings_file(&path, strings, false);
    let mut group = one_column(&path, &request("s", oid::TEXT), 20);
    for window in [0, 20] {
        for _ in 0..3 {
            assert!(bytes_of(&mut group, window, 20, &all).is_ok());
        }
    }
    assert_eq!(
        group.slots[0].making.windows_checked, 2,
        "one check a window"
    );
}

/// A dictionary of more values than a word of a mask counts is read whole
/// and passes: the mask over its values asks each of them, and none past.
#[test]
fn a_dictionary_of_more_than_a_word_passes_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("w.parquet");
    let strings = (0..100)
        .map(|r| Some(format!("v{r}").into_bytes()))
        .collect();
    strings_file(&path, strings, true);
    let mut group = one_column(&path, &request("s", oid::TEXT), 128);
    let (_, nvalues, _) = bytes_of(&mut group, 0, 64, &[u64::MAX]).unwrap();
    assert_eq!(nvalues, 100);
    assert_eq!(group.slots[0].making.dictionary_passes, Some(true));
}

/// A column's arrays serve windows of other sizes, longer and shorter in
/// either order, and an ask of part of a shorter window after a longer one
/// leaves the outputs of the rows it does not ask.
#[test]
fn the_mask_of_nulls_kept_for_windows_of_other_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let data: Vec<Option<i32>> = (0..200).map(|i| (i % 7 != 3).then_some(i)).collect();
    let column = Column::new("s", testing::Values::Int32(data.clone()));
    testing::write(&path, &[column], 200, false).unwrap();
    let int8 = request("s", oid::INT8);
    let expected = |row: usize| data[row].map(|v| v as u64);
    for lens in [[130usize, 70], [70, 130]] {
        let mut group = one_column(&path, &int8, 200);
        let mut window = 0;
        for len in lens {
            let need = vec![u64::MAX; mask_words(len)];
            let (mut values, mut isnull) = (vec![7u64; len], vec![false; len]);
            let rows = run(window, len, 0, len, &need);
            group.values(0, &rows, &mut values, &mut isnull).unwrap();
            for row in 0..len {
                let got = (!isnull[row]).then_some(values[row]);
                assert_eq!(got, expected(window + row), "row {}", window + row);
            }
            window += len;
        }
    }
    let mut group = one_column(&path, &int8, 200);
    let need = [u64::MAX; 3];
    let (mut values, mut isnull) = (vec![7u64; 130], vec![true; 130]);
    let rows = run(0, 130, 0, 130, &need);
    group.values(0, &rows, &mut values, &mut isnull).unwrap();
    let (mut values, mut isnull) = (vec![7u64; 70], vec![true; 70]);
    let part = [u64::MAX, 0];
    let rows = run(130, 70, 0, 70, &part);
    group.values(0, &rows, &mut values, &mut isnull).unwrap();
    for row in 0..64 {
        let got = (!isnull[row]).then_some(values[row]);
        assert_eq!(got, expected(130 + row), "row {}", 130 + row);
    }
    assert!(values[64..].iter().all(|&v| v == 7) && isnull[64..].iter().all(|&n| n));
}
