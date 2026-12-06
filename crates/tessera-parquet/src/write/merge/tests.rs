use std::collections::VecDeque;

use arrow_array::cast::AsArray;
use arrow_array::types::Int32Type;
use datum_arrow::{mask_words, oid};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::file::metadata::ColumnChunkMetaDataBuilder;

use super::*;
use crate::file::ParquetFile;
use crate::write::{Fragment, FragmentWriter, Limits, PortionColumn};

fn fields() -> [Field<'static>; 2] {
    [
        Field {
            name: "i",
            type_oid: oid::INT4,
            typmod: -1,
        },
        Field {
            name: "b",
            type_oid: oid::BYTEA,
            typmod: -1,
        },
    ]
}

/// The bytea of row `row`: every 50th a greatest value of `wide` bytes
/// all 0xFF, which the tail keeps whole, the others short.
fn bytea_of(row: i32, wide: usize) -> Vec<u8> {
    if row % 50 == 49 {
        vec![0xff; wide]
    } else {
        row.to_le_bytes().to_vec()
    }
}

/// The fragments of one writer of rows `rows`, its groups of 100 rows.
fn fragments(rows: std::ops::Range<i32>, wide: usize) -> Vec<Fragment> {
    let limits = Limits {
        group_rows: 100,
        ..Limits::default()
    };
    let mut writer =
        FragmentWriter::with_limits(&fields(), Compression::Snappy, true, limits).unwrap();
    let mut made = Vec::new();
    let values: Vec<i32> = rows.collect();
    for portion in values.chunks(64) {
        let words: Vec<u64> = portion.iter().map(|&v| u64::from(v as u32)).collect();
        let nulls = vec![0u64; mask_words(portion.len())];
        let mut arena = Vec::new();
        let mut offsets = vec![0u32];
        for &v in portion {
            arena.extend_from_slice(&bytea_of(v, wide));
            offsets.push(arena.len() as u32);
        }
        let columns = [
            PortionColumn::Datums {
                values: &words,
                nulls: &nulls,
            },
            PortionColumn::Bytes {
                arena: &arena,
                offsets: &offsets,
                nulls: &nulls,
            },
        ];
        made.extend_from_slice(writer.append(&columns, portion.len()).unwrap());
    }
    made.extend_from_slice(writer.finish().unwrap());
    made
}

/// The pieces of a fragment's tail sent from `participant`, its body at
/// `base`, claiming a body of `body_len` bytes.
fn pieces(participant: i32, fragment: &Fragment, base: u64, body_len: u64) -> Vec<Vec<u8>> {
    pieces_of(participant, fragment.tail(), base, body_len)
}

/// The pieces of the bytes `tail`, as [`pieces`] sends a fragment's.
fn pieces_of(participant: i32, tail: &[u8], base: u64, body_len: u64) -> Vec<Vec<u8>> {
    Piece::of_tail(participant, base, body_len, tail.len() as u64)
        .into_iter()
        .map(|piece| {
            let mut bytes = vec![0; PIECE_HEAD + piece.len()];
            piece.write_head(&mut bytes);
            let at = piece.at as usize;
            bytes[PIECE_HEAD..].copy_from_slice(&tail[at..at + piece.len()]);
            bytes
        })
        .collect()
}

/// A file of the fragments of several participants, their bodies placed
/// in turn, one of each participant, and their tails sent with the
/// participants' pieces taken in turn; the footer the merger made.
fn merged(merger: &mut Merger, writers: &[(i32, Vec<Fragment>)]) -> Result<(Vec<u8>, Footer)> {
    let mut file = b"PAR1".to_vec();
    let mut queues: Vec<VecDeque<Vec<u8>>> = vec![VecDeque::new(); writers.len()];
    let most = writers.iter().map(|(_, f)| f.len()).max().unwrap_or(0);
    for turn in 0..most {
        for (queue, (participant, fragments)) in queues.iter_mut().zip(writers) {
            if let Some(fragment) = fragments.get(turn) {
                let base = file.len() as u64;
                file.extend_from_slice(fragment.body());
                let body_len = fragment.body().len() as u64;
                queue.extend(pieces(*participant, fragment, base, body_len));
            }
        }
    }
    // The backend takes the participants' pieces in turn, the last
    // participant first, so that tails come out of the order of places.
    while queues.iter().any(|q| !q.is_empty()) {
        for queue in queues.iter_mut().rev() {
            if let Some(piece) = queue.pop_front() {
                merger.take(&piece)?;
            }
        }
    }
    let footer = merger.finish()?;
    assert_eq!(footer.at, file.len() as u64);
    file.extend_from_slice(&footer.bytes);
    Ok((file, footer))
}

fn metadata_of(bytes: &[u8]) -> ParquetMetaData {
    let mut reader = ParquetMetaDataReader::new().with_page_index_policy(PageIndexPolicy::Required);
    reader.try_parse(&Bytes::copy_from_slice(bytes)).unwrap();
    reader.finish().unwrap()
}

#[test]
fn fragments_of_several_writers_make_one_file() {
    // Greatest values of 40,000 bytes: tails of more than one piece.
    let writers = vec![
        (-1, fragments(0..250, 40_000)),
        (0, fragments(1000..1100, 40_000)),
        (1, fragments(2000..2310, 40_000)),
    ];
    let tails = writers.iter().flat_map(|(_, f)| f);
    assert!(tails.clone().any(|f| f.tail().len() > PIECE_BYTES));
    assert!(tails.clone().any(|f| f.tail().len() < PIECE_BYTES));
    let mut merger = Merger::new(&fields(), true).unwrap();
    let (file, footer) = merged(&mut merger, &writers).unwrap();
    assert_eq!(footer.rows, 250 + 100 + 310);
    assert_eq!(footer.groups, 3 + 1 + 4);
    assert!(footer.pieces > 8);
    assert_eq!(merger.finish().unwrap_err().sqlstate(), "XX000");
    assert_eq!(
        merger.take(&[0; PIECE_HEAD]).unwrap_err().sqlstate(),
        "XX000"
    );

    // The fragments in the order of their places, a group of each
    // participant in turn, and the rows they hold.
    let mut placed = Vec::new();
    for turn in 0..4 {
        for (_, fragments) in &writers {
            placed.extend(fragments.get(turn));
        }
    }
    let mut expected: Vec<i32> = Vec::new();
    for fragment in &placed {
        let bytes = Bytes::copy_from_slice(fragment.bytes());
        let reader = ParquetRecordBatchReaderBuilder::try_new(bytes)
            .unwrap()
            .build()
            .unwrap();
        for batch in reader {
            expected.extend(
                batch
                    .unwrap()
                    .column(0)
                    .as_primitive::<Int32Type>()
                    .values(),
            );
        }
    }
    let mut back: Vec<i32> = Vec::new();
    let mut wide = 0;
    let reader = ParquetRecordBatchReaderBuilder::try_new(Bytes::from(file.clone()))
        .unwrap()
        .build()
        .unwrap();
    for batch in reader {
        let batch = batch.unwrap();
        let ints = batch.column(0).as_primitive::<Int32Type>();
        for (row, value) in batch.column(1).as_binary::<i32>().iter().enumerate() {
            assert_eq!(value.unwrap(), &bytea_of(ints.value(row), 40_000)[..]);
            wide += usize::from(value.unwrap().len() == 40_000);
        }
        back.extend(ints.values());
    }
    assert_eq!(back, expected);
    assert_eq!(wide, 5 + 2 + 6);

    // The crate's own reader, and the page indexes: each page of the file
    // is the fragment's page moved to its group's place.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("merged.parquet");
    std::fs::write(&path, &file).unwrap();
    let opened = ParquetFile::open(&path).unwrap();
    assert_eq!(opened.metadata().num_row_groups(), 8);
    let whole = metadata_of(&file);
    let mut base = START;
    for (group, fragment) in placed.iter().enumerate() {
        let own = metadata_of(fragment.bytes());
        let moved_by = (base - START) as i64;
        assert_eq!(whole.row_group(group).ordinal(), Some(group as i16));
        assert_eq!(whole.row_group(group).file_offset(), Some(base as i64));
        for column in 0..2 {
            let ours = whole.row_group(group).column(column);
            let theirs = own.row_group(0).column(column);
            assert_eq!(
                ours.data_page_offset(),
                theirs.data_page_offset() + moved_by
            );
            assert_eq!(
                ours.dictionary_page_offset(),
                theirs.dictionary_page_offset().map(|o| o + moved_by)
            );
            let pages = |m: &ParquetMetaData, g: usize| -> Vec<(i64, i32, i64)> {
                m.offset_index().unwrap()[g][column]
                    .page_locations()
                    .iter()
                    .map(|p| (p.offset, p.compressed_page_size, p.first_row_index))
                    .collect()
            };
            let expected: Vec<_> = pages(&own, 0)
                .into_iter()
                .map(|(o, s, f)| (o + moved_by, s, f))
                .collect();
            assert_eq!(pages(&whole, group), expected);
            assert_eq!(
                whole.column_index().unwrap()[group][column],
                own.column_index().unwrap()[0][column]
            );
        }
        base += fragment.body().len() as u64;
    }
}

#[test]
fn no_tail_makes_a_file_of_no_group() {
    let mut merger = Merger::new(&fields(), true).unwrap();
    let (file, footer) = merged(&mut merger, &[]).unwrap();
    assert_eq!((footer.at, footer.rows, footer.groups), (START, 0, 0));
    let builder = ParquetRecordBatchReaderBuilder::try_new(Bytes::from(file)).unwrap();
    assert_eq!(builder.metadata().num_row_groups(), 0);
    let names: Vec<&str> = builder
        .schema()
        .fields()
        .iter()
        .map(|f| f.name().as_str())
        .collect();
    assert_eq!(names, ["i", "b"]);
}

#[test]
fn a_group_past_4_gib() {
    let fragment = fragments(0..10, 8).remove(0);
    let own = metadata_of(fragment.bytes());
    // A body at 5 GiB: its offsets move past 4 GiB.
    let base = 5u64 << 30;
    let body_len = fragment.body().len() as u64;
    let mut merger = Merger::new(&fields(), true).unwrap();
    for piece in pieces(0, &fragment, base, body_len) {
        merger.take(&piece).unwrap();
    }
    let moved_by = (base - START) as i64;
    let group = &merger.groups[0];
    assert_eq!(
        group.metadata.column(0).data_page_offset(),
        own.row_group(0).column(0).data_page_offset() + moved_by
    );
    assert!(group.metadata.column(0).data_page_offset() > i64::from(u32::MAX));
    let page = &group.offset_index[0].page_locations()[0];
    let theirs = &own.offset_index().unwrap()[0][0].page_locations()[0];
    assert_eq!(page.offset, theirs.offset + moved_by);
    // Its footer written at the end of its range: the places of the page
    // indexes it gives are those of the file, which a reader told the
    // file's length follows.
    let metadata = ParquetMetaDataBuilder::new(merger.empty.file_metadata().clone())
        .set_row_groups(vec![group.metadata.clone()])
        .set_column_index(Some(vec![group.column_index.clone()]))
        .set_offset_index(Some(vec![group.offset_index.clone()]))
        .build();
    let end = base + body_len;
    let bytes = footer_at(&metadata, end).unwrap();
    let len = end + bytes.len() as u64;
    let mut reader = ParquetMetaDataReader::new().with_page_index_policy(PageIndexPolicy::Required);
    reader.try_parse_sized(&Bytes::from(bytes), len).unwrap();
    let whole = reader.finish().unwrap();
    let chunk = whole.row_group(0).column(0);
    assert!(chunk.offset_index_offset().unwrap() >= end as i64);
    assert_eq!(
        chunk.data_page_offset(),
        group.metadata.column(0).data_page_offset()
    );
    assert_eq!(&whole.offset_index().unwrap()[0], &group.offset_index);
}

#[test]
fn a_fragment_of_other_columns_is_refused() {
    let fragment = fragments(0..10, 8).remove(0);
    let other = [Field {
        name: "i",
        type_oid: oid::INT8,
        typmod: -1,
    }];
    let mut merger = Merger::new(&other, true).unwrap();
    let body_len = fragment.body().len() as u64;
    let error = pieces(0, &fragment, START, body_len)
        .iter()
        .try_for_each(|piece| merger.take(piece))
        .unwrap_err();
    assert_eq!(error.sqlstate(), "XX000");
}

#[test]
fn a_chunk_the_writer_does_not_make_is_refused() {
    let fragment = fragments(0..10, 8).remove(0);
    let body_len = fragment.body().len() as u64;
    let mut file = b"PAR1".to_vec();
    file.extend_from_slice(fragment.body());
    file.extend_from_slice(fragment.tail());
    let metadata = metadata_of(&file);
    // The tail written again as it is, then with a chunk in another file,
    // with a Bloom filter, with an index page: each mark alone.
    let marks: [fn(ColumnChunkMetaDataBuilder) -> ColumnChunkMetaDataBuilder; 4] = [
        |chunk| chunk,
        |chunk| chunk.set_file_path("other.parquet".to_owned()),
        |chunk| chunk.set_bloom_filter_offset(Some(START as i64)),
        |chunk| chunk.set_index_page_offset(Some(START as i64)),
    ];
    for (n, mark) in marks.into_iter().enumerate() {
        let mut builder = metadata.clone().into_builder();
        for group in builder.take_row_groups() {
            let mut columns = group.columns().to_vec();
            columns[1] = mark(columns[1].clone().into_builder()).build().unwrap();
            let group = group.into_builder().set_column_metadata(columns);
            builder = builder.add_row_group(group.build().unwrap());
        }
        let tail = footer_at(&builder.build(), START + body_len).unwrap();
        let mut merger = Merger::new(&fields(), true).unwrap();
        let outcome = pieces_of(0, &tail, START, body_len)
            .iter()
            .try_for_each(|piece| merger.take(piece));
        if n == 0 {
            outcome.unwrap();
            assert_eq!(merger.finish().unwrap().groups, 1);
        } else {
            let error = outcome.unwrap_err();
            assert_eq!(error.message(), "a chunk the writer does not make");
        }
    }
}

#[test]
fn offsets_outside_the_body_are_refused() {
    let fragment = fragments(0..10, 8).remove(0);
    let body_len = fragment.body().len() as u64;
    for claimed in [0, body_len - 1] {
        let mut merger = Merger::new(&fields(), true).unwrap();
        let error = pieces(0, &fragment, START, claimed)
            .iter()
            .try_for_each(|piece| merger.take(piece))
            .unwrap_err();
        assert_eq!(error.sqlstate(), "XX000");
    }
}

#[test]
fn pieces_that_do_not_join_are_refused() {
    let fragment = fragments(0..100, 40_000).remove(0);
    let body_len = fragment.body().len() as u64;
    let good = pieces(0, &fragment, START, body_len);
    assert_eq!(good.len(), 2);
    let refused = |sent: &[Vec<u8>]| {
        let mut merger = Merger::new(&fields(), true).unwrap();
        let outcome = sent.iter().try_for_each(|piece| merger.take(piece));
        let outcome = outcome.and_then(|()| merger.finish().map(drop));
        assert_eq!(outcome.unwrap_err().sqlstate(), "XX000");
    };
    // The second piece alone, the first twice, refused before a last
    // piece could end the second, the last missing, a piece of another
    // place, one short, one long, and bytes shorter than a head.
    refused(&good[1..]);
    refused(&[good[0].clone(), good[0].clone(), good[1].clone()]);
    refused(&good[..1]);
    let mut moved = good[1].clone();
    moved[8..16].copy_from_slice(&(START + 1).to_ne_bytes());
    refused(&[good[0].clone(), moved]);
    let mut short = good[1].clone();
    short.pop();
    refused(&[good[0].clone(), short]);
    let mut long = good[1].clone();
    long.push(0);
    refused(&[good[0].clone(), long]);
    refused(&[good[0][..PIECE_HEAD - 1].to_vec()]);
    // The pieces of two participants interleave.
    let mut merger = Merger::new(&fields(), true).unwrap();
    let other = pieces(1, &fragment, START + body_len, body_len);
    for piece in [&good[0], &other[0], &other[1], &good[1]] {
        merger.take(piece).unwrap();
    }
    assert_eq!(merger.finish().unwrap().groups, 2);
}

#[test]
fn ranges_that_do_not_cover_the_file_are_refused() {
    let fragment = fragments(0..10, 8).remove(0);
    let body_len = fragment.body().len() as u64;
    for second in [START + body_len + 1, START + body_len - 1, START] {
        let mut merger = Merger::new(&fields(), true).unwrap();
        for piece in pieces(0, &fragment, START, body_len)
            .into_iter()
            .chain(pieces(1, &fragment, second, body_len))
        {
            merger.take(&piece).unwrap();
        }
        assert_eq!(merger.finish().unwrap_err().sqlstate(), "XX000");
    }
    let mut merger = Merger::new(&fields(), true).unwrap();
    for piece in pieces(0, &fragment, START + 1, body_len) {
        merger.take(&piece).unwrap();
    }
    assert_eq!(merger.finish().unwrap_err().sqlstate(), "XX000");
}

#[test]
fn the_limits_of_the_whole_file() {
    let writers = vec![(0, fragments(0..200, 600)), (1, fragments(200..300, 600))];
    // Two groups at most: the third tail is refused.
    let mut merger = Merger::with_limits(&fields(), true, 2, MAX_FOOTER).unwrap();
    let error = merged(&mut merger, &writers).unwrap_err();
    assert_eq!(error.sqlstate(), "54000");
    // A footer of the three groups past a bound each group's own footer
    // keeps: refused at the end.
    let (_, footer) = merged(&mut Merger::new(&fields(), true).unwrap(), &writers).unwrap();
    let past = footer.bytes.len() - 8;
    let own = writers[0].1[0].tail().len() - 8;
    assert!(own < past - 1);
    let mut merger = Merger::with_limits(&fields(), true, MAX_GROUPS, past - 1).unwrap();
    assert_eq!(
        merged(&mut merger, &writers).unwrap_err().sqlstate(),
        "54000"
    );
    let mut merger = Merger::with_limits(&fields(), true, MAX_GROUPS, past).unwrap();
    assert_eq!(merged(&mut merger, &writers).unwrap().1.bytes, footer.bytes);
    // A tail whose own footer passes the bound: refused at its first
    // piece; one at the bound is taken.
    let fragment = &writers[0].1[0];
    let first = &pieces(0, fragment, START, fragment.body().len() as u64)[0];
    let mut merger = Merger::with_limits(&fields(), true, MAX_GROUPS, own - 1).unwrap();
    assert_eq!(merger.take(first).unwrap_err().sqlstate(), "54000");
    let mut merger = Merger::with_limits(&fields(), true, MAX_GROUPS, own).unwrap();
    merger.take(first).unwrap();
}

#[test]
fn the_pieces_of_a_tail() {
    let lens = |tail_len: u64| -> Vec<(i32, u64, usize)> {
        Piece::of_tail(3, 100, 200, tail_len)
            .iter()
            .map(|p| (p.flags, p.at, p.len()))
            .collect()
    };
    let step = PIECE_BYTES as u64;
    assert_eq!(lens(0), [(FIRST | LAST, 0, 0)]);
    assert_eq!(lens(10), [(FIRST | LAST, 0, 10)]);
    assert_eq!(lens(step), [(FIRST | LAST, 0, PIECE_BYTES)]);
    assert_eq!(
        lens(2 * step + 1),
        [
            (FIRST, 0, PIECE_BYTES),
            (0, step, PIECE_BYTES),
            (LAST, 2 * step, 1)
        ]
    );
    assert_eq!(
        Piece::at(0, 0, 0, 0, 0).map(|p| p.flags),
        Some(FIRST | LAST)
    );
    assert_eq!(Piece::at(0, 0, 0, 10, 10), None);
    assert_eq!(Piece::at(0, 0, 0, 10, 11), None);
    assert_eq!(Piece::at(0, 0, 0, step + 1, 1).map(|p| p.flags), Some(LAST));
    assert_eq!(Piece::at(0, 0, 0, step + 2, 1).map(|p| p.flags), Some(0));
    assert!(Piece::of_tail(0, 0, 0, 0)[0].is_empty());
    assert!(!Piece::of_tail(0, 0, 0, 1)[0].is_empty());
    // Each byte of the participant differs, so that a byte read from
    // another place shows.
    let piece = Piece {
        participant: 0x0102_0304,
        flags: FIRST,
        base: 1 << 40,
        body_len: 7,
        tail_len: 9,
        at: 0,
    };
    let mut bytes = vec![0xaa; PIECE_HEAD + 2];
    piece.write_head(&mut bytes);
    let (back, rest) = Piece::read(&bytes).unwrap();
    assert_eq!(back, piece);
    assert_eq!(rest, [0xaa, 0xaa]);
}

#[test]
fn an_offset_moved_to_its_place() {
    // A page of 10 bytes at the body's first byte, at its last ten, one
    // past, before the body, of a negative offset, and a place past the
    // format's limit.
    assert_eq!(moved(4, 10, 100, 50), Some(100));
    assert_eq!(moved(44, 10, 100, 50), Some(140));
    assert_eq!(moved(45, 10, 100, 50), None);
    assert_eq!(moved(3, 0, 100, 50), None);
    assert_eq!(moved(-1, 0, 100, 50), None);
    assert_eq!(moved(4, u64::MAX, 100, 50), None);
    let last = i64::MAX as u64 - 50;
    assert_eq!(moved(54, 0, last, 50), Some(i64::MAX));
    assert_eq!(moved(4, 0, last + 1, 50), None);
}
