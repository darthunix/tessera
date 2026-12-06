use std::path::{Path, PathBuf};

use arrow_array::Array;
use datum_arrow::{ReadOutput, oid};
use parquet::basic::Type as Physical;
use parquet::basic::{Compression as Codec, LogicalType, Repetition, TimeUnit as PUnit};
use proptest::prelude::*;

use super::*;
use crate::column::{ColumnRequest, map_column};
use crate::file::ParquetFile;
use crate::reader::{ColumnReader, input_of};

fn field(name: &str, type_oid: u32) -> Field<'_> {
    Field {
        name,
        type_oid,
        typmod: -1,
    }
}

/// A column a test keeps, which lends a [`PortionColumn`].
#[derive(Clone, Debug)]
enum Kept {
    Words(Vec<u64>, Vec<u64>),
    Bytes(Vec<u8>, Vec<u32>, Vec<u64>),
}

impl Kept {
    /// Words and their mask of `NULL` rows, from optional words.
    fn words(values: &[Option<u64>]) -> Self {
        let mut nulls = vec![0u64; mask_words(values.len())];
        let mut words = Vec::with_capacity(values.len());
        for (row, value) in values.iter().enumerate() {
            if value.is_none() {
                nulls[row / 64] |= 1 << (row % 64);
            }
            words.push(value.unwrap_or(0));
        }
        Kept::Words(words, nulls)
    }

    /// An arena, its offsets and its mask of `NULL` rows, from optional
    /// bytes.
    fn bytes<B: AsRef<[u8]>>(values: &[Option<B>]) -> Self {
        let mut nulls = vec![0u64; mask_words(values.len())];
        let mut arena = Vec::new();
        let mut offsets = vec![0u32];
        for (row, value) in values.iter().enumerate() {
            match value {
                Some(v) => arena.extend_from_slice(v.as_ref()),
                None => nulls[row / 64] |= 1 << (row % 64),
            }
            offsets.push(arena.len() as u32);
        }
        Kept::Bytes(arena, offsets, nulls)
    }

    fn column(&self) -> PortionColumn<'_> {
        match self {
            Kept::Words(values, nulls) => PortionColumn::Datums { values, nulls },
            Kept::Bytes(arena, offsets, nulls) => PortionColumn::Bytes {
                arena,
                offsets,
                nulls,
            },
        }
    }
}

/// Appends the portions, each its columns and its rows, then finishes,
/// and gives the file's bytes and each call's count of bytes.
fn write_all(
    writer: &mut Writer,
    portions: &[(Vec<Kept>, usize)],
) -> Result<(Vec<u8>, Vec<usize>)> {
    let mut file = Vec::new();
    let mut calls = Vec::new();
    for (kept, rows) in portions {
        let columns: Vec<PortionColumn<'_>> = kept.iter().map(Kept::column).collect();
        let bytes = writer.append(&columns, *rows)?;
        calls.push(bytes.len());
        file.extend_from_slice(bytes);
    }
    let bytes = writer.finish()?;
    calls.push(bytes.len());
    file.extend_from_slice(bytes);
    Ok((file, calls))
}

fn save(dir: &Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("out.parquet");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn request(name: &str, type_oid: u32, typmod: i32) -> ColumnRequest<'_> {
    ColumnRequest {
        name,
        type_oid,
        typmod,
        unit: None,
        utf8: None,
        server_utf8: true,
    }
}

/// The window of every row of each group of a column, through the reader,
/// and the reader that read it.
fn each_group(
    file: &ParquetFile,
    name: &str,
    type_oid: u32,
    typmod: i32,
    mut take: impl FnMut(&ColumnReader, &crate::reader::Window),
) {
    let column = map_column(file, &request(name, type_oid, typmod)).unwrap();
    for group in 0..file.metadata().num_row_groups() {
        let rows = usize::try_from(file.group_rows(group).unwrap()).unwrap();
        let mut reader = ColumnReader::new(file, &column, group, every(rows).into(), rows).unwrap();
        let window = reader.read(0, rows, &every(rows)).unwrap();
        take(&reader, &window);
    }
}

/// The `Datum` words of a column, through the reader.
fn read_words(file: &ParquetFile, name: &str, type_oid: u32) -> Vec<Option<u64>> {
    let mut all = Vec::new();
    each_group(file, name, type_oid, -1, |reader, window| {
        let mut buffers = Vec::new();
        let input = input_of(window.array.as_ref(), &mut buffers).unwrap();
        let len = window.array.len();
        let mut values = vec![0u64; len];
        let mut nulls = vec![0u64; mask_words(len)];
        reader
            .plan()
            .read(
                &input,
                &every(len),
                &mut ReadOutput::Datums {
                    values: &mut values,
                    nulls: &mut nulls,
                },
            )
            .unwrap();
        all.extend((0..len).map(|r| (nulls[r / 64] >> (r % 64) & 1 == 0).then_some(values[r])));
    });
    all
}

/// The bytes of a column, through the reader.
fn read_bytes(file: &ParquetFile, name: &str, type_oid: u32, typmod: i32) -> Vec<Option<Vec<u8>>> {
    let mut all = Vec::new();
    each_group(file, name, type_oid, typmod, |reader, window| {
        let mut buffers = Vec::new();
        let input = input_of(window.array.as_ref(), &mut buffers).unwrap();
        let len = window.array.len();
        let mut values: Vec<&[u8]> = vec![&[]; len];
        let mut nulls = vec![0u64; mask_words(len)];
        reader
            .plan()
            .read(
                &input,
                &every(len),
                &mut ReadOutput::Bytes {
                    values: &mut values,
                    nulls: &mut nulls,
                },
            )
            .unwrap();
        all.extend(
            (0..len).map(|r| (nulls[r / 64] >> (r % 64) & 1 == 0).then(|| values[r].to_vec())),
        );
    });
    all
}

/// A word as the server makes it of a value of 32 bits or fewer: widened
/// with its sign.
fn signed(value: i64) -> u64 {
    value as u64
}

fn real(value: f32) -> u64 {
    signed(i64::from(value.to_bits() as i32))
}

/// PostgreSQL's first date and its last, in days since 2000.
const FIRST_DATE: i64 = -2_451_545;
const LAST_DATE: i64 = 2_147_483_494 - 2_451_545 - 1;
/// PostgreSQL's first time, and the last microsecond since 2000 that a
/// file's count since 1970 holds.
const FIRST_TIME: i64 = -211_813_488_000_000_000;
const LAST_TIME: i64 = i64::MAX - 946_684_800_000_000;

/// The columns of fixed width of the round trip: name, type, words.
fn fixed_columns() -> Vec<(&'static str, u32, Vec<Option<u64>>)> {
    let edges = |least: i64, greatest: i64| {
        vec![
            Some(signed(least)),
            Some(signed(greatest)),
            None,
            Some(0),
            Some(signed(-1)),
            Some(1),
        ]
    };
    vec![
        (
            "b",
            oid::BOOL,
            vec![Some(1), Some(0), None, Some(1), Some(0), Some(1)],
        ),
        (
            "i2",
            oid::INT2,
            edges(i64::from(i16::MIN), i64::from(i16::MAX)),
        ),
        (
            "i4",
            oid::INT4,
            edges(i64::from(i32::MIN), i64::from(i32::MAX)),
        ),
        ("i8", oid::INT8, edges(i64::MIN, i64::MAX)),
        (
            "f4",
            oid::FLOAT4,
            vec![
                Some(real(0.0)),
                Some(real(-0.0)),
                None,
                Some(real(f32::NAN)),
                Some(real(f32::INFINITY)),
                Some(real(f32::NEG_INFINITY)),
            ],
        ),
        (
            "f8",
            oid::FLOAT8,
            vec![
                Some(0f64.to_bits()),
                Some((-0f64).to_bits()),
                None,
                Some(f64::NAN.to_bits()),
                Some(f64::INFINITY.to_bits()),
                Some(f64::NEG_INFINITY.to_bits()),
            ],
        ),
        ("d", oid::DATE, edges(FIRST_DATE, LAST_DATE)),
        ("ts", oid::TIMESTAMP, edges(FIRST_TIME, LAST_TIME)),
        ("tz", oid::TIMESTAMPTZ, edges(FIRST_TIME, LAST_TIME)),
    ]
}

/// A column of strings of the round trip: name, type, modifier, values.
type Strings = (&'static str, u32, i32, Vec<Option<Vec<u8>>>);

/// The columns of strings of the round trip.
fn string_columns() -> Vec<Strings> {
    let some = |b: &[u8]| Some(b.to_vec());
    vec![
        (
            "t",
            oid::TEXT,
            -1,
            vec![
                some(b""),
                some("é€😀".as_bytes()),
                None,
                some(b"plain"),
                Some(vec![b'x'; 300]),
                some(b"z"),
            ],
        ),
        (
            "v",
            oid::VARCHAR,
            10 + 4,
            vec![
                some(b"a"),
                some(b""),
                None,
                some(b"0123456789"),
                some(b"b"),
                None,
            ],
        ),
        (
            "by",
            oid::BYTEA,
            -1,
            vec![
                some(&[0, 0, 0]),
                Some(vec![0xff; 100]),
                None,
                some(b""),
                some(&[1, 2, 3]),
                some(&[0]),
            ],
        ),
    ]
}

#[test]
fn every_type_round_trips_through_the_reader() {
    let fixed = fixed_columns();
    let strings = string_columns();
    let mut fields: Vec<Field<'_>> = fixed.iter().map(|(n, o, _)| field(n, *o)).collect();
    fields.extend(strings.iter().map(|(name, type_oid, typmod, _)| Field {
        name,
        type_oid: *type_oid,
        typmod: *typmod,
    }));
    let mut kept: Vec<Kept> = fixed.iter().map(|(_, _, v)| Kept::words(v)).collect();
    kept.extend(strings.iter().map(|(_, _, _, v)| Kept::bytes(v)));
    for compression in [Compression::Snappy, Compression::Uncompressed] {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(&fields, compression, true).unwrap();
        let (bytes, _) = write_all(&mut writer, &[(kept.clone(), 6)]).unwrap();
        let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
        for (name, type_oid, values) in &fixed {
            assert_eq!(&read_words(&file, name, *type_oid), values, "{name}");
        }
        for (name, type_oid, typmod, values) in &strings {
            assert_eq!(
                &read_bytes(&file, name, *type_oid, *typmod),
                values,
                "{name}"
            );
        }
    }
}

#[test]
fn the_footer_gives_each_column_its_type_and_mark() {
    let fixed = fixed_columns();
    let strings = string_columns();
    let mut fields: Vec<Field<'_>> = fixed.iter().map(|(n, o, _)| field(n, *o)).collect();
    fields.extend(strings.iter().map(|(name, type_oid, typmod, _)| Field {
        name,
        type_oid: *type_oid,
        typmod: *typmod,
    }));
    let mut kept: Vec<Kept> = fixed.iter().map(|(_, _, v)| Kept::words(v)).collect();
    kept.extend(strings.iter().map(|(_, _, _, v)| Kept::bytes(v)));
    let dir = tempfile::tempdir().unwrap();
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let (bytes, _) = write_all(&mut writer, &[(kept, 6)]).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    let schema = file.metadata().file_metadata().schema_descr();
    let time = |utc| LogicalType::Timestamp {
        is_adjusted_to_u_t_c: utc,
        unit: PUnit::MICROS,
    };
    let expected = [
        ("b", Physical::BOOLEAN, None),
        (
            "i2",
            Physical::INT32,
            Some(LogicalType::Integer {
                bit_width: 16,
                is_signed: true,
            }),
        ),
        ("i4", Physical::INT32, None),
        ("i8", Physical::INT64, None),
        ("f4", Physical::FLOAT, None),
        ("f8", Physical::DOUBLE, None),
        ("d", Physical::INT32, Some(LogicalType::Date)),
        ("ts", Physical::INT64, Some(time(false))),
        ("tz", Physical::INT64, Some(time(true))),
        ("t", Physical::BYTE_ARRAY, Some(LogicalType::String)),
        ("v", Physical::BYTE_ARRAY, Some(LogicalType::String)),
        ("by", Physical::BYTE_ARRAY, None),
    ];
    assert_eq!(schema.num_columns(), expected.len());
    for (leaf, (name, physical, logical)) in expected.into_iter().enumerate() {
        let column = schema.column(leaf);
        assert_eq!(column.name(), name);
        assert_eq!(column.physical_type(), physical, "{name}");
        assert_eq!(column.logical_type_ref(), logical.as_ref(), "{name}");
        assert_eq!(
            column.self_type().get_basic_info().repetition(),
            Repetition::OPTIONAL,
            "{name}"
        );
    }
    // The schema of Arrow the columns were written from, which other
    // readers use, and pages of the format's version 1.
    let keys = file
        .metadata()
        .file_metadata()
        .key_value_metadata()
        .unwrap();
    assert!(keys.iter().any(|kv| kv.key == "ARROW:schema"));
    use parquet::basic::PageType;
    use parquet::file::reader::{FileReader, SerializedFileReader};
    let reader = SerializedFileReader::new(bytes::Bytes::from(bytes.clone())).unwrap();
    let group = reader.get_row_group(0).unwrap();
    for leaf in 0..schema.num_columns() {
        let types: Vec<PageType> = group
            .get_column_page_reader(leaf)
            .unwrap()
            .map(|page| page.unwrap().page_type())
            .collect();
        assert!(types.contains(&PageType::DATA_PAGE), "{leaf}: {types:?}");
        assert!(
            !types.contains(&PageType::DATA_PAGE_V2),
            "{leaf}: {types:?}"
        );
    }
}

fn ints(values: impl IntoIterator<Item = i64>) -> Kept {
    let words: Vec<Option<u64>> = values.into_iter().map(|v| Some(signed(v))).collect();
    Kept::words(&words)
}

#[test]
fn groups_close_by_rows_and_by_memory() {
    let dir = tempfile::tempdir().unwrap();
    let small = Limits {
        group_rows: 10,
        group_memory: GROUP_MEMORY,
        ..Limits::default()
    };
    let fields = [field("i", oid::INT4)];
    let mut writer = Writer::with_limits(&fields, Compression::Snappy, true, small).unwrap();
    let portions = vec![(vec![ints(0..7)], 7), (vec![ints(7..25)], 18)];
    let (bytes, calls) = write_all(&mut writer, &portions).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    let rows: Vec<i64> = (0..file.metadata().num_row_groups())
        .map(|g| file.metadata().row_group(g).num_rows())
        .collect();
    assert_eq!(rows, vec![10, 10, 5]);
    assert_eq!(calls.len(), 3);
    assert!(calls[1] > 0, "the second portion closed two groups");
    let expected: Vec<Option<u64>> = (0..25).map(|v| Some(v as u64)).collect();
    assert_eq!(read_words(&file, "i", oid::INT4), expected);

    let by_memory = Limits {
        group_rows: GROUP_ROWS,
        group_memory: 16 << 10,
        ..Limits::default()
    };
    let fields = [field("t", oid::TEXT)];
    let mut writer =
        Writer::with_limits(&fields, Compression::Uncompressed, true, by_memory).unwrap();
    let rows_of = |seed: u8| -> Vec<Option<Vec<u8>>> {
        (0..10u8)
            .map(|r| Some(vec![b'a' + (seed + r) % 26; 1000]))
            .collect()
    };
    let portions: Vec<(Vec<Kept>, usize)> = (0..6)
        .map(|p| (vec![Kept::bytes(&rows_of(p * 10))], 10))
        .collect();
    let (bytes, _) = write_all(&mut writer, &portions).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    assert!(file.metadata().num_row_groups() > 1);
    let expected: Vec<Option<Vec<u8>>> = (0..6).flat_map(|p| rows_of(p * 10)).collect();
    assert_eq!(read_bytes(&file, "t", oid::TEXT, -1), expected);

    // The default bound: 100 strings of a megabyte, ten a portion, close
    // the first group at the portion that takes the writer past 64 MiB.
    let mut writer = Writer::new(&fields, Compression::Uncompressed, true).unwrap();
    let mega = |row: usize| vec![b'a' + (row % 26) as u8; 1 << 20];
    let mut bytes = Vec::new();
    for p in 0..10 {
        let rows: Vec<Option<Vec<u8>>> = (p * 10..(p + 1) * 10).map(|r| Some(mega(r))).collect();
        let kept = Kept::bytes(&rows);
        bytes.extend_from_slice(writer.append(&[kept.column()], 10).unwrap());
    }
    bytes.extend_from_slice(writer.finish().unwrap());
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    let rows: Vec<i64> = (0..file.metadata().num_row_groups())
        .map(|g| file.metadata().row_group(g).num_rows())
        .collect();
    assert_eq!(
        rows,
        vec![(GROUP_MEMORY >> 20).div_ceil(10) as i64 * 10, 30]
    );
    let back = read_bytes(&file, "t", oid::TEXT, -1);
    assert_eq!(back.len(), 100);
    assert!(
        back.iter()
            .enumerate()
            .all(|(r, v)| v.as_deref() == Some(&mega(r)[..]))
    );
}

#[test]
fn groups_close_by_the_pages_a_dictionary_keeps() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        group_rows: GROUP_ROWS,
        group_memory: 512 << 10,
        ..Limits::default()
    };
    let fields = [field("i", oid::INT4)];
    let mut writer = Writer::with_limits(&fields, Compression::Uncompressed, true, limits).unwrap();
    // 256 values: the dictionary stays, and the column keeps each page of
    // 20,000 rows, a byte a row, in memory until the group closes, which
    // the memory of its encoder, some 340 KB, does not count.
    let value = |row: i64| (row * 97) % 256;
    let portions: Vec<(Vec<Kept>, usize)> = (0..100)
        .map(|p| (vec![ints((p * 8192..(p + 1) * 8192).map(value))], 8192))
        .collect();
    let (bytes, _) = write_all(&mut writer, &portions).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    assert!(file.metadata().num_row_groups() > 1);
    let expected: Vec<Option<u64>> = (0..100 * 8192)
        .map(|row| Some(signed(value(row))))
        .collect();
    assert_eq!(read_words(&file, "i", oid::INT4), expected);
}

#[test]
fn a_portion_across_the_rows_of_a_group_closes_two_groups() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        group_rows: 4,
        group_memory: 4 << 10,
        ..Limits::default()
    };
    let fields = [field("t", oid::TEXT)];
    let mut writer = Writer::with_limits(&fields, Compression::Snappy, true, limits).unwrap();
    let mut values: Vec<Option<Vec<u8>>> = (0..5u8).map(|r| Some(vec![b'a' + r])).collect();
    values.push(Some(vec![b'z'; 64 << 10]));
    let kept = Kept::bytes(&values);
    let bytes = writer.append(&[kept.column()], 6).unwrap().to_vec();
    assert!(!bytes.is_empty());
    assert_eq!(writer.groups(), 2);
    let mut file = bytes;
    file.extend_from_slice(writer.finish().unwrap());
    let file = ParquetFile::open(&save(dir.path(), &file)).unwrap();
    assert_eq!(file.metadata().num_row_groups(), 2);
    assert_eq!(read_bytes(&file, "t", oid::TEXT, -1), values);
}

#[test]
fn the_group_past_the_last_a_file_holds_is_refused() {
    let one_row = Limits {
        group_rows: 1,
        group_memory: GROUP_MEMORY,
        ..Limits::default()
    };
    let fields = [field("i", oid::INT4)];
    let mut writer =
        Writer::with_limits(&fields, Compression::Uncompressed, true, one_row).unwrap();
    let kept = ints(0..(MAX_GROUPS as i64 + 1));
    let error = writer.append(&[kept.column()], MAX_GROUPS + 1).unwrap_err();
    assert_eq!(error.sqlstate(), "54000");
    assert_eq!(writer.groups(), MAX_GROUPS);
    assert_eq!(writer.finish().unwrap_err().sqlstate(), "XX000");
}

#[test]
fn a_footer_past_its_bound_is_refused() {
    // Three groups of one row, each keeping its greatest value whole: 600
    // bytes all 0xFF, which no bound of 64 bytes can raise.
    let greatest = vec![0xffu8; 600];
    let fields = [field("by", oid::BYTEA)];
    let write = |footer: usize| {
        let limits = Limits {
            group_rows: 1,
            footer,
            ..Limits::default()
        };
        let mut writer =
            Writer::with_limits(&fields, Compression::Uncompressed, true, limits).unwrap();
        let kept = Kept::bytes(&[Some(&greatest), Some(&greatest), Some(&greatest)]);
        let mut file = writer.append(&[kept.column()], 3).unwrap().to_vec();
        writer.finish().map(|end| {
            file.extend_from_slice(end);
            file
        })
    };
    let error = write(1500).unwrap_err();
    assert_eq!(error.sqlstate(), "54000");
    // The same rows under the default bound: a file whose footer keeps
    // the three values whole.
    let dir = tempfile::tempdir().unwrap();
    let bytes = write(MAX_FOOTER).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    assert_eq!(file.metadata().num_row_groups(), 3);
    let footer = u32::from_le_bytes(bytes[bytes.len() - 8..bytes.len() - 4].try_into().unwrap());
    assert!(footer > 1800, "{footer}");
    // The bound counts the bytes past the groups' data but the last 8,
    // the indexes of the pages with the footer: a bound of exactly those
    // bytes passes, one byte less is refused.
    let groups = file.metadata().row_groups().iter();
    let data_end = groups
        .flat_map(|group| group.columns().iter().map(|c| c.byte_range()))
        .map(|(start, len)| start + len)
        .max()
        .unwrap();
    let past = bytes.len() - 8 - usize::try_from(data_end).unwrap();
    assert_eq!(write(past).unwrap(), bytes);
    assert_eq!(write(past - 1).unwrap_err().sqlstate(), "54000");
}

#[test]
fn codecs_statistics_and_dictionaries() {
    let floats = |v: f64| Some(v.to_bits());
    let fields = [
        field("nulls", oid::INT4),
        field("nan", oid::FLOAT8),
        field("b", oid::BOOL),
        field("by", oid::BYTEA),
        field("i", oid::INT4),
        field("t", oid::TEXT),
        field("cut", oid::TEXT),
    ];
    let greatest = vec![0xffu8; 100];
    let (least_long, greatest_long) = (vec![b'a'; 100], vec![b'b'; 100]);
    let kept = vec![
        Kept::words(&[None, None, None]),
        Kept::words(&[floats(f64::NAN), floats(f64::NAN), floats(f64::NAN)]),
        Kept::words(&[Some(1), Some(0), Some(1)]),
        Kept::bytes(&[Some(vec![1u8]), Some(greatest.clone()), None]),
        ints([3, 1, 2]),
        Kept::bytes(&[Some(b"x"), Some(b"y"), Some(b"z")]),
        Kept::bytes(&[Some(greatest_long.clone()), Some(least_long), None]),
    ];
    for (compression, codec) in [
        (Compression::Snappy, Codec::SNAPPY),
        (Compression::Uncompressed, Codec::UNCOMPRESSED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(&fields, compression, true).unwrap();
        let (bytes, _) = write_all(&mut writer, &[(kept.clone(), 3)]).unwrap();
        let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
        let group = file.metadata().row_group(0);
        for leaf in 0..fields.len() {
            assert_eq!(group.column(leaf).compression(), codec);
        }
        let stats = |leaf: usize| group.column(leaf).statistics().unwrap().clone();
        let nulls = stats(0);
        assert_eq!(nulls.null_count_opt(), Some(3));
        assert!(nulls.min_bytes_opt().is_none() && nulls.max_bytes_opt().is_none());
        let nan = stats(1);
        assert!(nan.min_bytes_opt().is_none() && nan.max_bytes_opt().is_none());
        assert_eq!(group.column(2).dictionary_page_offset(), None);
        assert_eq!(stats(3).max_bytes_opt(), Some(greatest.as_slice()));
        assert_eq!(stats(3).null_count_opt(), Some(1));
        assert!(group.column(4).column_index_offset().is_some());
        assert!(group.column(5).column_index_offset().is_none());
        assert!(group.column(3).column_index_offset().is_none());
        assert_eq!(stats(5).min_bytes_opt(), Some(b"x".as_slice()));
        // Bounds of 100 bytes cut to 64 that still hold: the least its
        // first 64 bytes, the greatest its first 64 with the last raised.
        let mut raised = greatest_long[..64].to_vec();
        raised[63] += 1;
        assert_eq!(stats(6).min_bytes_opt(), Some(&[b'a'; 64][..]));
        assert_eq!(stats(6).max_bytes_opt(), Some(raised.as_slice()));
    }
}

#[test]
fn an_empty_input_is_a_file_of_no_group() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("i", oid::INT4), field("t", oid::TEXT)];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let empty = vec![Kept::words(&[]), Kept::bytes::<&[u8]>(&[])];
    let (bytes, _) = write_all(&mut writer, &[(empty, 0)]).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    assert_eq!(file.metadata().num_row_groups(), 0);
    assert_eq!(file.metadata().file_metadata().num_rows(), 0);
    assert_eq!(
        file.metadata().file_metadata().schema_descr().num_columns(),
        2
    );
}

#[test]
fn a_dictionary_where_the_first_rows_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [
        field("seven", oid::INT4),
        field("eight", oid::INT4),
        field("nulls", oid::INT4),
        field("late", oid::INT4),
        field("t", oid::TEXT),
        field("by", oid::BYTEA),
    ];
    let strings = |values: &[&str]| {
        Kept::bytes(
            &values
                .iter()
                .map(|v| Some(v.as_bytes()))
                .collect::<Vec<_>>(),
        )
    };
    // The first portion: 7 distinct values of 8, then 8 of 8, no value,
    // 8 of 8 that the second portion repeats; strings of 7 and of 8.
    let first = vec![
        ints([1, 2, 3, 4, 5, 6, 7, 7]),
        ints(1..=8),
        Kept::words(&[None; 8]),
        ints(1..=8),
        strings(&["a", "b", "c", "d", "e", "f", "g", "g"]),
        strings(&["a", "b", "c", "d", "e", "f", "g", "h"]),
    ];
    let second = vec![
        ints([1; 64]),
        ints([1; 64]),
        Kept::words(&[None; 64]),
        ints((0..64).map(|v| v % 8 + 1)),
        strings(&["a"; 64]),
        strings(&["a"; 64]),
    ];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let (bytes, _) = write_all(&mut writer, &[(first, 8), (second, 64)]).unwrap();
    let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
    let group = file.metadata().row_group(0);
    let dictionary: Vec<bool> = (0..fields.len())
        .map(|leaf| group.column(leaf).dictionary_page_offset().is_some())
        .collect();
    assert_eq!(dictionary, [true, false, true, false, true, false]);
    assert_eq!(
        read_words(&file, "late", oid::INT4),
        (1..=8)
            .chain((0..64).map(|v| v % 8 + 1))
            .map(|v| Some(signed(v)))
            .collect::<Vec<_>>()
    );
}

#[test]
fn repeats_counts_the_distinct_values_of_every_type() {
    use arrow_array::types::{
        Date32Type, Float32Type, Float64Type, Int16Type, Int32Type, Int64Type,
        TimestampMicrosecondType,
    };
    use arrow_array::{BinaryArray, BooleanArray, PrimitiveArray, StringArray};
    // `a` and `b` hold 7 distinct values of 8, `c` 8 of 8; the slices
    // that drop the first value hold 7 of 7 and 6 of 7, and would hold
    // 6 and 7 read from the array's start.
    let a = [9i64, 9, 1, 2, 3, 4, 5, 6];
    let b = [0i64, 1, 2, 3, 4, 5, 6, 6];
    let c = [0i64, 1, 2, 3, 4, 5, 6, 7];
    fn check(make: impl Fn(&[i64]) -> ArrayRef, name: &str, a: &[i64], b: &[i64], c: &[i64]) {
        assert!(repeats(make(a).as_ref()), "{name}: 7 distinct of 8");
        assert!(repeats(make(b).as_ref()), "{name}: 7 distinct of 8");
        assert!(!repeats(make(c).as_ref()), "{name}: 8 distinct of 8");
        assert!(!repeats(make(a).slice(1, 7).as_ref()), "{name}: 7 of 7");
        assert!(repeats(make(b).slice(1, 7).as_ref()), "{name}: 6 of 7");
    }
    macro_rules! primitive {
        ($t:ty, $f:expr) => {
            check(
                |values| {
                    Arc::new(PrimitiveArray::<$t>::from_iter_values(
                        values.iter().map($f),
                    ))
                },
                stringify!($t),
                &a,
                &b,
                &c,
            )
        };
    }
    // Values that differ only in their high bytes, so that every byte of
    // a value counts.
    primitive!(Int16Type, |&v| (v as i16) << 8);
    primitive!(Int32Type, |&v| (v as i32) << 24);
    primitive!(Date32Type, |&v| (v as i32) << 24);
    primitive!(Int64Type, |&v| v << 56);
    primitive!(TimestampMicrosecondType, |&v| v << 56);
    primitive!(Float32Type, |&v| f32::from_bits((v as u32) << 24));
    primitive!(Float64Type, |&v| f64::from_bits((v as u64) << 56));
    let text = |values: &[i64]| -> ArrayRef {
        Arc::new(StringArray::from_iter_values(
            values.iter().map(|v| format!("s{v}")),
        ))
    };
    check(text, "text", &a, &b, &c);
    let binary = |values: &[i64]| -> ArrayRef {
        Arc::new(BinaryArray::from_iter_values(
            values.iter().map(|v| vec![0, *v as u8]),
        ))
    };
    check(binary, "bytea", &a, &b, &c);
    // NULLs are left out: seven distinct values and a NULL of eight rows
    // are seven of seven.
    let with_null: ArrayRef = Arc::new(PrimitiveArray::<Int32Type>::from(vec![
        None,
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(5),
        Some(6),
        Some(7),
    ]));
    assert!(!repeats(with_null.as_ref()));
    let nulls: ArrayRef = Arc::new(PrimitiveArray::<Int32Type>::from(vec![None::<i32>; 8]));
    assert!(repeats(nulls.as_ref()));
    let booleans: ArrayRef = Arc::new(BooleanArray::from(vec![true, false]));
    assert!(repeats(booleans.as_ref()));
    // A type wider than a word, which the writer never makes, keeps the
    // crate's dictionary uncounted.
    let wide: ArrayRef = Arc::new(arrow_array::Decimal128Array::from(vec![1i128, 2, 3]));
    assert!(repeats(wide.as_ref()));
}

#[test]
fn a_column_of_no_null_has_no_bitmap() {
    assert!(nulls_of(vec![0xff], 8).is_none());
    assert_eq!(nulls_of(vec![0x7f], 8).map(|n| n.null_count()), Some(1));
}

#[test]
fn columns_refused_at_the_start() {
    let refused = |fields: &[Field<'_>], utf8| Writer::new(fields, Compression::Snappy, utf8).err();
    let none = refused(&[], true).unwrap();
    assert_eq!((none.sqlstate(), none.column()), ("0A000", None));
    let twice = refused(&[field("a", oid::INT4), field("a", oid::TEXT)], true).unwrap();
    assert_eq!((twice.sqlstate(), twice.column()), ("42701", Some(1)));
    let numeric = refused(&[field("a", oid::INT4), field("n", 1700)], true).unwrap();
    assert_eq!((numeric.sqlstate(), numeric.column()), ("0A000", Some(1)));
    // A type unknown in the writer's words, a modifier refused in those of
    // the conversions.
    assert_eq!(numeric.message(), "a type a Parquet file cannot hold");
    let seconds = Field {
        name: "s",
        type_oid: oid::TIMESTAMP,
        typmod: 0,
    };
    let coarse = refused(&[seconds], true).unwrap();
    assert_eq!((coarse.sqlstate(), coarse.column()), ("0A000", Some(0)));
    assert!(
        coarse.message().contains("type modifier"),
        "{}",
        coarse.message()
    );
    let latin1 = refused(&[field("t", oid::TEXT)], false).unwrap();
    assert_eq!((latin1.sqlstate(), latin1.column()), ("0A000", Some(0)));
    assert!(Writer::new(&[field("b", oid::BYTEA)], Compression::Snappy, false).is_ok());
    let names: Vec<String> = (0..=MAX_COLUMNS).map(|i| format!("c{i}")).collect();
    let many: Vec<Field<'_>> = names.iter().map(|n| field(n, oid::INT4)).collect();
    assert_eq!(refused(&many, true).unwrap().sqlstate(), "XX000");
    assert!(Writer::new(&many[..MAX_COLUMNS], Compression::Snappy, true).is_ok());
}

/// The error of a portion of one column of `type_oid` holding `kept`.
fn refusal(type_oid: u32, kept: &Kept, rows: usize) -> Error {
    let fields = [field("i", oid::INT4), field("c", type_oid)];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let first = ints((0..rows).map(|r| r as i64));
    let error = writer
        .append(&[first.column(), kept.column()], rows)
        .unwrap_err();
    assert_eq!(
        writer
            .append(&[first.column(), kept.column()], rows)
            .unwrap_err()
            .sqlstate(),
        "XX000",
        "a writer that failed takes no more"
    );
    error
}

#[test]
fn values_a_file_cannot_hold_are_refused() {
    let infinite_date = Kept::words(&[Some(0), Some(signed(i64::from(i32::MAX)))]);
    let error = refusal(oid::DATE, &infinite_date, 2);
    assert_eq!(
        (error.sqlstate(), error.column(), error.row()),
        ("22008", Some(1), Some(1))
    );
    let past = Kept::words(&[Some(signed(LAST_TIME + 1))]);
    assert_eq!(refusal(oid::TIMESTAMP, &past, 1).sqlstate(), "22008");
    let minus_infinity = Kept::words(&[Some(signed(i64::MIN))]);
    assert_eq!(
        refusal(oid::TIMESTAMPTZ, &minus_infinity, 1).sqlstate(),
        "22008"
    );
    let not_utf8 = Kept::bytes(&[Some(b"ok".to_vec()), Some(vec![0xc3, 0x28])]);
    let error = refusal(oid::TEXT, &not_utf8, 2);
    assert_eq!((error.sqlstate(), error.column()), ("22021", Some(1)));
    let zero = Kept::bytes(&[Some(b"a\0b".to_vec())]);
    let error = refusal(oid::VARCHAR, &zero, 1);
    assert_eq!((error.sqlstate(), error.column()), ("22021", Some(1)));
    // Bytes hold any byte.
    let fields = [field("by", oid::BYTEA)];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let raw = Kept::bytes(&[Some(vec![0u8, 0xc3, 0x28])]);
    assert!(writer.append(&[raw.column()], 1).is_ok());
}

#[test]
fn portions_of_a_broken_shape_are_refused() {
    let cases: Vec<(u32, Kept, usize)> = vec![
        // Offsets that go down, that end past the arena, too few.
        (
            oid::TEXT,
            Kept::Bytes(b"abc".to_vec(), vec![0, 2, 1], vec![0]),
            2,
        ),
        (
            oid::TEXT,
            Kept::Bytes(b"abc".to_vec(), vec![0, 4], vec![0]),
            1,
        ),
        (
            oid::TEXT,
            Kept::Bytes(b"abc".to_vec(), vec![0, 1], vec![0]),
            2,
        ),
        // A mask with a bit past the rows, a mask too short.
        (oid::INT4, Kept::Words(vec![1, 2], vec![0b100]), 2),
        (oid::INT4, Kept::Words(vec![1; 65], vec![0]), 65),
        // Words too few; words for strings; strings for words.
        (oid::INT4, Kept::Words(vec![1], vec![0]), 2),
        (oid::TEXT, Kept::Words(vec![1], vec![0]), 1),
        (
            oid::INT4,
            Kept::Bytes(b"a".to_vec(), vec![0, 1], vec![0]),
            1,
        ),
    ];
    for (type_oid, kept, rows) in cases {
        let fields = [field("c", type_oid)];
        let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
        let error = writer.append(&[kept.column()], rows).unwrap_err();
        assert_eq!(error.sqlstate(), "XX000", "{kept:?}");
    }
    let fields = [field("a", oid::INT4), field("b", oid::INT4)];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    let one = ints([1]);
    assert_eq!(
        writer.append(&[one.column()], 1).unwrap_err().sqlstate(),
        "XX000"
    );
}

#[test]
fn a_finished_writer_takes_no_more() {
    let fields = [field("i", oid::INT4)];
    let mut writer = Writer::new(&fields, Compression::Snappy, true).unwrap();
    assert!(writer.finish().is_ok());
    let one = ints([1]);
    assert_eq!(
        writer.append(&[one.column()], 1).unwrap_err().sqlstate(),
        "XX000"
    );
    assert_eq!(writer.finish().unwrap_err().sqlstate(), "XX000");
}

#[test]
fn shapes_of_masks_and_offsets() {
    assert!(mask_fits(&[], 0));
    assert!(mask_fits(&[0], 0));
    assert!(!mask_fits(&[1], 0));
    assert!(mask_fits(&[0b11], 2));
    assert!(!mask_fits(&[0b100], 2));
    assert!(mask_fits(&[u64::MAX], 64));
    assert!(!mask_fits(&[u64::MAX], 65));
    assert!(mask_fits(&[u64::MAX, 1], 65));
    assert!(!mask_fits(&[u64::MAX, 1, 1], 65));
    assert!(offsets_fit(&[0], 0, 0));
    assert!(!offsets_fit(&[], 0, 0));
    assert!(offsets_fit(&[1, 1, 3], 2, 3));
    assert!(!offsets_fit(&[1, 1, 3], 2, 2));
    assert!(!offsets_fit(&[2, 1], 1, 3));
    assert_eq!(row_bytes(b"abc", &[1, 1, 3], 1), b"bc");
    assert_eq!(span(&[1, 1, 3], 2), 2);
    assert_eq!(every(0), Vec::<u64>::new());
    assert_eq!(every(3), vec![0b111]);
    assert_eq!(every(64), vec![u64::MAX]);
}

/// A string of UTF-8 without a zero byte.
fn text() -> impl Strategy<Value = Option<Vec<u8>>> {
    proptest::option::of("[^\u{0}]{0,12}".prop_map(String::into_bytes))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Rows of an integer, a time and a string, written in portions of
    /// any size into small groups, read back the same.
    #[test]
    fn rows_written_in_portions_read_back_the_same(
        rows in proptest::collection::vec(
            (
                proptest::option::of(any::<i32>()),
                proptest::option::of(FIRST_TIME..=LAST_TIME),
                text(),
            ),
            0..200,
        ),
        cuts in proptest::collection::vec(1usize..70, 1..8),
        group_rows in 1usize..40,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let fields = [
            field("i", oid::INT4),
            field("ts", oid::TIMESTAMP),
            field("t", oid::TEXT),
        ];
        let limits = Limits { group_rows, group_memory: GROUP_MEMORY, ..Limits::default() };
        let mut writer =
            Writer::with_limits(&fields, Compression::Snappy, true, limits).unwrap();
        let mut portions = Vec::new();
        let mut at = 0;
        let mut cut = cuts.iter().cycle();
        while at < rows.len() {
            let len = (*cut.next().unwrap()).min(rows.len() - at);
            let part = &rows[at..at + len];
            let i: Vec<Option<u64>> =
                part.iter().map(|r| r.0.map(|v| signed(i64::from(v)))).collect();
            let ts: Vec<Option<u64>> = part.iter().map(|r| r.1.map(signed)).collect();
            let t: Vec<Option<Vec<u8>>> = part.iter().map(|r| r.2.clone()).collect();
            portions.push((vec![Kept::words(&i), Kept::words(&ts), Kept::bytes(&t)], len));
            at += len;
        }
        let (bytes, _) = write_all(&mut writer, &portions).unwrap();
        let file = ParquetFile::open(&save(dir.path(), &bytes)).unwrap();
        let i: Vec<Option<u64>> =
            rows.iter().map(|r| r.0.map(|v| signed(i64::from(v)))).collect();
        let ts: Vec<Option<u64>> = rows.iter().map(|r| r.1.map(signed)).collect();
        let t: Vec<Option<Vec<u8>>> = rows.iter().map(|r| r.2.clone()).collect();
        prop_assert_eq!(read_words(&file, "i", oid::INT4), i);
        prop_assert_eq!(read_words(&file, "ts", oid::TIMESTAMP), ts);
        prop_assert_eq!(read_bytes(&file, "t", oid::TEXT, -1), t);
    }
}

/// Appends the portions to a writer of fragments, then finishes, and
/// gives the fragments each call closed.
fn fragments_of(
    writer: &mut FragmentWriter,
    portions: &[(Vec<Kept>, usize)],
) -> Result<Vec<Vec<Fragment>>> {
    let mut calls = Vec::new();
    for (kept, rows) in portions {
        let columns: Vec<PortionColumn<'_>> = kept.iter().map(Kept::column).collect();
        calls.push(writer.append(&columns, *rows)?.to_vec());
    }
    calls.push(writer.finish()?.to_vec());
    Ok(calls)
}

#[test]
fn a_fragment_is_a_file_of_one_group() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        group_rows: 10,
        group_memory: GROUP_MEMORY,
        ..Limits::default()
    };
    let fields = [field("i", oid::INT4), field("t", oid::TEXT)];
    let mut writer =
        FragmentWriter::with_limits(&fields, Compression::Snappy, true, limits).unwrap();
    assert_eq!(writer.columns(), 2);
    let strings = |range: std::ops::Range<i64>| {
        Kept::bytes(&range.map(|v| Some(format!("s{v}"))).collect::<Vec<_>>())
    };
    // A portion of 7, one of 10 across the count of rows, one of 13 that
    // reaches it twice, and an empty one.
    let portions = vec![
        (vec![ints(0..7), strings(0..7)], 7),
        (vec![ints(7..17), strings(7..17)], 10),
        (vec![ints(17..30), strings(17..30)], 13),
        (vec![ints(0..0), strings(0..0)], 0),
    ];
    let calls = fragments_of(&mut writer, &portions).unwrap();
    let rows: Vec<Vec<usize>> = calls
        .iter()
        .map(|call| call.iter().map(Fragment::rows).collect())
        .collect();
    assert_eq!(rows, [vec![], vec![10], vec![10, 10], vec![], vec![]]);
    let fragments: Vec<Fragment> = calls.into_iter().flatten().collect();
    let mut words = Vec::new();
    let mut texts = Vec::new();
    for fragment in &fragments {
        let bytes = fragment.bytes();
        assert_eq!(&bytes[..4], b"PAR1");
        assert_eq!(&bytes[bytes.len() - 4..], b"PAR1");
        assert_eq!(fragment.body(), &bytes[4..4 + fragment.body().len()]);
        assert_eq!(fragment.tail(), &bytes[4 + fragment.body().len()..]);
        let file = ParquetFile::open(&save(dir.path(), bytes)).unwrap();
        assert_eq!(file.metadata().num_row_groups(), 1);
        let group = file.metadata().row_group(0);
        assert_eq!(group.num_rows(), 10);
        // The body is the group's chunks, from byte 4 to its end.
        let ranges: Vec<(u64, u64)> = group.columns().iter().map(|c| c.byte_range()).collect();
        assert_eq!(ranges[0].0, 4);
        let end = ranges.iter().map(|(start, len)| start + len).max().unwrap();
        assert_eq!(end as usize, 4 + fragment.body().len());
        words.extend(read_words(&file, "i", oid::INT4));
        texts.extend(read_bytes(&file, "t", oid::TEXT, -1));
    }
    assert_eq!(fragments.len(), 3);
    let expected: Vec<Option<u64>> = (0..30).map(|v| Some(v as u64)).collect();
    assert_eq!(words, expected);
    let expected: Vec<Option<Vec<u8>>> = (0..30)
        .map(|v| Some(format!("s{v}").into_bytes()))
        .collect();
    assert_eq!(texts, expected);
    // A finished writer takes no more.
    assert_eq!(writer.finish().unwrap_err().sqlstate(), "XX000");
    let kept = ints(0..1);
    assert_eq!(
        writer
            .append(&[kept.column(), strings(0..1).column()], 1)
            .unwrap_err()
            .sqlstate(),
        "XX000"
    );
}

#[test]
fn a_fragment_closes_by_memory_and_the_last_with_the_rows_left() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        group_rows: GROUP_ROWS,
        group_memory: 16 << 10,
        ..Limits::default()
    };
    let fields = [field("t", oid::TEXT)];
    let mut writer =
        FragmentWriter::with_limits(&fields, Compression::Uncompressed, true, limits).unwrap();
    let rows_of = |seed: u8| -> Vec<Option<Vec<u8>>> {
        (0..10u8)
            .map(|r| Some(vec![b'a' + (seed + r) % 26; 1000]))
            .collect()
    };
    let portions: Vec<(Vec<Kept>, usize)> = (0..6)
        .map(|p| (vec![Kept::bytes(&rows_of(p * 10))], 10))
        .collect();
    let calls = fragments_of(&mut writer, &portions).unwrap();
    // Each portion of 10,000 bytes is short of the bound, two pass it.
    let counts: Vec<usize> = calls.iter().map(Vec::len).collect();
    assert_eq!(counts, [0, 1, 0, 1, 0, 1, 0]);
    let mut back = Vec::new();
    for fragment in calls.iter().flatten() {
        assert_eq!(fragment.rows(), 20);
        let file = ParquetFile::open(&save(dir.path(), fragment.bytes())).unwrap();
        back.extend(read_bytes(&file, "t", oid::TEXT, -1));
    }
    let expected: Vec<Option<Vec<u8>>> = (0..6).flat_map(|p| rows_of(p * 10)).collect();
    assert_eq!(back, expected);

    // No row: no fragment.
    let mut writer = FragmentWriter::new(&fields, Compression::Snappy, true).unwrap();
    assert!(writer.finish().unwrap().is_empty());
}

#[test]
fn one_choice_of_dictionaries_for_a_writers_groups() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        group_rows: 1000,
        group_memory: GROUP_MEMORY,
        ..Limits::default()
    };
    let fields = [field("i", oid::INT4)];
    // First rows that repeat, then rows all distinct over three groups;
    // and the other way round.
    let repeating = (vec![ints([1, 2, 3, 4, 1, 2, 3, 4])], 8);
    let distinct = |p: i64| (vec![ints(p * 1000..(p + 1) * 1000)], 1000);
    let dictionaries = |portions: &[(Vec<Kept>, usize)]| -> Vec<bool> {
        let mut writer =
            FragmentWriter::with_limits(&fields, Compression::Snappy, true, limits).unwrap();
        let calls = fragments_of(&mut writer, portions).unwrap();
        calls
            .iter()
            .flatten()
            .map(|fragment| {
                let file = ParquetFile::open(&save(dir.path(), fragment.bytes())).unwrap();
                let chunk = file.metadata().row_group(0).column(0);
                chunk.dictionary_page_offset().is_some()
            })
            .collect()
    };
    let first = [repeating.clone(), distinct(1), distinct(2), distinct(3)];
    assert_eq!(dictionaries(&first), [true; 4]);
    let first = [distinct(1), repeating, distinct(2), distinct(3)];
    assert_eq!(dictionaries(&first), [false; 4]);
}

#[test]
fn a_fragment_past_its_footer_bound_is_refused() {
    // One row keeping its greatest value whole: 600 bytes all 0xFF.
    let greatest = vec![0xffu8; 600];
    let fields = [field("by", oid::BYTEA)];
    let write = |footer: usize| {
        let limits = Limits {
            footer,
            ..Limits::default()
        };
        let mut writer =
            FragmentWriter::with_limits(&fields, Compression::Uncompressed, true, limits).unwrap();
        let kept = Kept::bytes(&[Some(&greatest)]);
        assert!(writer.append(&[kept.column()], 1).unwrap().is_empty());
        writer.finish().map(<[Fragment]>::to_vec)
    };
    let fragment = write(MAX_FOOTER).unwrap().remove(0);
    let past = fragment.tail().len() - 8;
    assert!(past > 600, "{past}");
    assert_eq!(write(past).unwrap(), [fragment]);
    assert_eq!(write(past - 1).unwrap_err().sqlstate(), "54000");
}
