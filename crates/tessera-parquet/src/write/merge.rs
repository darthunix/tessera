//! The merger of fragments' tails into one file's footer, for a copy
//! written by several processes.
//!
//! Each process writes the body of a [`Fragment`](super::Fragment), its
//! column chunks, at a range of the file it reserved through
//! [`Shared`](super::shared::Shared), and sends the fragment's tail to
//! the backend in [pieces](Piece) of at most [`PIECE_BYTES`] bytes. The
//! [`Merger`] joins the pieces of each process, reads each tail with the
//! fragment's length, so that the offsets it holds fall inside it, and
//! moves the group's offsets from the fragment's byte 4 to its range in
//! the file. At the end it sorts the groups by their place, checks that
//! their ranges cover the file from byte 4 without a gap or an overlap,
//! and writes the page indexes and the footer that follow the last
//! range.
//!
//! ```text
//!  fragment:  PAR1 | body …                 | tail
//!             0    4                        4 + body_len
//!  file:      PAR1 | body | body | … | body | page indexes | footer | len | PAR1
//!             0    4      base             end
//! ```

use std::collections::HashMap;
use std::io::Write;

use bytes::Bytes;
use parquet::file::metadata::{
    PageIndexPolicy, ParquetMetaData, ParquetMetaDataBuilder, ParquetMetaDataReader,
    ParquetMetaDataWriter, RowGroupMetaData,
};
use parquet::file::page_index::column_index::ColumnIndexMetaData;
use parquet::file::page_index::offset_index::{OffsetIndexMetaData, PageLocation};
use parquet::file::writer::TrackedWrite;

use super::shared::START;
use super::{
    Compression, Field, MAX_FOOTER, MAX_GROUPS, Writer, broken, broken_by, footer_too_long,
};
use crate::error::{Error, PROGRAM_LIMIT_EXCEEDED, Result};

/// The most bytes of a tail one piece carries.
pub const PIECE_BYTES: usize = 32 << 10;

/// The bytes of a piece's head, before the bytes of the tail it carries.
pub const PIECE_HEAD: usize = 40;

/// The flag of a tail's first piece.
pub const FIRST: i32 = 1;

/// The flag of a tail's last piece.
pub const LAST: i32 = 2;

/// The head of a piece of a tail, as it travels from a process to the
/// backend in the machine's byte order, the tail's bytes after it:
///
/// ```text
///  offset  size  field
///  0       4     participant  the process's number, −1 in the backend
///  4       4     flags        FIRST, LAST
///  8       8     base         the body's first byte in the file
///  16      8     body_len     the body's length
///  24      8     tail_len     the tail's whole length
///  32      8     at           the piece's offset in the tail
///  40      …     bytes        the piece's bytes of the tail
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The process that sent it.
    pub participant: i32,
    /// [`FIRST`] and [`LAST`], or neither.
    pub flags: i32,
    /// The body's first byte in the file.
    pub base: u64,
    /// The body's length.
    pub body_len: u64,
    /// The tail's whole length.
    pub tail_len: u64,
    /// The piece's offset in the tail.
    pub at: u64,
}

impl Piece {
    /// The pieces of a tail of `tail_len` bytes: their heads in order.
    pub fn of_tail(participant: i32, base: u64, body_len: u64, tail_len: u64) -> Vec<Piece> {
        let step = PIECE_BYTES as u64;
        (0..tail_len.div_ceil(step).max(1))
            .filter_map(|i| Piece::at(participant, base, body_len, tail_len, i * step))
            .collect()
    }

    /// The piece of a tail of `tail_len` bytes that starts at its byte
    /// `at`, carrying up to [`PIECE_BYTES`] bytes; none where `at` is past
    /// the tail's end, or at its end but for an empty tail.
    pub fn at(participant: i32, base: u64, body_len: u64, tail_len: u64, at: u64) -> Option<Piece> {
        if at > tail_len || (at == tail_len && at > 0) {
            return None;
        }
        let first = if at == 0 { FIRST } else { 0 };
        let last = if tail_len - at <= PIECE_BYTES as u64 {
            LAST
        } else {
            0
        };
        Some(Piece {
            participant,
            flags: first | last,
            base,
            body_len,
            tail_len,
            at,
        })
    }

    /// The count of the tail's bytes this piece carries.
    pub fn len(&self) -> usize {
        let left = self.tail_len.saturating_sub(self.at);
        usize::try_from(left.min(PIECE_BYTES as u64)).unwrap_or(PIECE_BYTES)
    }

    /// Whether the piece carries no byte, the one piece of an empty tail.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Writes the head into the first [`PIECE_HEAD`] bytes of `out`.
    ///
    /// # Panics
    ///
    /// Where `out` is shorter.
    pub fn write_head(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.participant.to_ne_bytes());
        out[4..8].copy_from_slice(&self.flags.to_ne_bytes());
        out[8..16].copy_from_slice(&self.base.to_ne_bytes());
        out[16..24].copy_from_slice(&self.body_len.to_ne_bytes());
        out[24..32].copy_from_slice(&self.tail_len.to_ne_bytes());
        out[32..40].copy_from_slice(&self.at.to_ne_bytes());
    }

    /// The head of a piece and the tail's bytes it carries.
    ///
    /// # Errors
    ///
    /// `XX000` for bytes shorter than a head.
    pub fn read(bytes: &[u8]) -> Result<(Piece, &[u8])> {
        let Some((head, rest)) = bytes.split_first_chunk::<PIECE_HEAD>() else {
            return Err(broken("a piece of a tail shorter than its head"));
        };
        let half =
            |at: usize| i32::from_ne_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let word = |at: usize| {
            let mut word = [0; 8];
            word.copy_from_slice(&head[at..at + 8]);
            u64::from_ne_bytes(word)
        };
        let piece = Piece {
            participant: half(0),
            flags: half(4),
            base: word(8),
            body_len: word(16),
            tail_len: word(24),
            at: word(32),
        };
        Ok((piece, rest))
    }
}

/// A tail being joined from its pieces.
struct Joining {
    base: u64,
    body_len: u64,
    tail_len: u64,
    bytes: Vec<u8>,
}

/// A group taken from a tail, its offsets moved to its range.
struct Group {
    base: u64,
    body_len: u64,
    metadata: RowGroupMetaData,
    column_index: Vec<ColumnIndexMetaData>,
    offset_index: Vec<OffsetIndexMetaData>,
}

/// The file's footer, made by [`Merger::finish`].
#[derive(Debug)]
pub struct Footer {
    /// The page indexes, the footer, its length and the mark `PAR1`.
    pub bytes: Vec<u8>,
    /// Where they go: the end of the last group's range, or 4.
    pub at: u64,
    /// The rows of all the groups.
    pub rows: u64,
    /// The groups of rows.
    pub groups: usize,
    /// The pieces taken, as many as the groups where each tail came in
    /// one.
    pub pieces: u64,
}

/// The merger of the tails of one copy's fragments.
pub struct Merger {
    /// The footer of a file of the columns and no group: its schema, its
    /// key-value metadata and its version, which the file keeps.
    empty: ParquetMetaData,
    joining: HashMap<i32, Joining>,
    groups: Vec<Group>,
    max_groups: usize,
    footer: usize,
    pieces: u64,
    finished: bool,
}

impl Merger {
    /// A merger of fragments of the columns `fields`, as
    /// [`Writer::new`] says.
    ///
    /// # Errors
    ///
    /// As [`Writer::new`].
    pub fn new(fields: &[Field<'_>], server_utf8: bool) -> Result<Self> {
        Merger::with_limits(fields, server_utf8, MAX_GROUPS, MAX_FOOTER)
    }

    /// [`Merger::new`] that refuses the group past `max_groups` and a
    /// footer past `footer` bytes.
    ///
    /// # Errors
    ///
    /// As [`Writer::new`].
    pub fn with_limits(
        fields: &[Field<'_>],
        server_utf8: bool,
        max_groups: usize,
        footer: usize,
    ) -> Result<Self> {
        let mut writer = Writer::new(fields, Compression::Uncompressed, server_utf8)?;
        let file = Bytes::copy_from_slice(writer.finish()?);
        let empty = ParquetMetaDataReader::new()
            .parse_and_finish(&file)
            .map_err(|e| broken_by("could not read the footer of no group", &e))?;
        Ok(Merger {
            empty,
            joining: HashMap::new(),
            groups: Vec::new(),
            max_groups,
            footer,
            pieces: 0,
            finished: false,
        })
    }

    /// Takes a piece of a tail: its head and the bytes it carries. The
    /// last piece of a tail adds its group.
    ///
    /// # Errors
    ///
    /// `54000` for a tail whose footer alone passes the footer's bound,
    /// or the group past the last a file holds; `XX000` for pieces that
    /// do not join in order into their tail, a tail that is not one
    /// group of the file's columns within its body, or a merger that
    /// finished.
    pub fn take(&mut self, piece: &[u8]) -> Result<()> {
        if self.finished {
            return Err(broken("a merger that finished"));
        }
        let (head, bytes) = Piece::read(piece)?;
        self.pieces += 1;
        if head.flags & FIRST != 0 {
            if self.joining.contains_key(&head.participant) || head.at != 0 {
                return Err(broken("a tail started before the last one ended"));
            }
            if head.tail_len.saturating_sub(8) > self.footer as u64 {
                return Err(footer_too_long());
            }
            let joining = Joining {
                base: head.base,
                body_len: head.body_len,
                tail_len: head.tail_len,
                bytes: Vec::new(),
            };
            self.joining.insert(head.participant, joining);
        }
        let joining = self
            .joining
            .get_mut(&head.participant)
            .filter(|j| {
                (j.base, j.body_len, j.tail_len) == (head.base, head.body_len, head.tail_len)
                    && j.bytes.len() as u64 == head.at
                    && head.at + bytes.len() as u64 <= j.tail_len
            })
            .ok_or_else(|| broken("pieces of a tail that do not join"))?;
        joining.bytes.extend_from_slice(bytes);
        if head.flags & LAST == 0 {
            return Ok(());
        }
        let joining = self
            .joining
            .remove(&head.participant)
            .filter(|j| j.bytes.len() as u64 == j.tail_len)
            .ok_or_else(|| broken("pieces of a tail that do not join"))?;
        if self.groups.len() >= self.max_groups {
            return Err(Error::new(
                PROGRAM_LIMIT_EXCEEDED,
                format!(
                    "a Parquet file holds at most {} groups of rows",
                    self.max_groups
                ),
            ));
        }
        let group = self.group(joining)?;
        self.groups.push(group);
        Ok(())
    }

    /// Reads a tail and moves its group's offsets.
    fn group(&self, tail: Joining) -> Result<Group> {
        let Joining {
            base,
            body_len,
            tail_len,
            bytes,
        } = tail;
        let fragment_len = START
            .checked_add(body_len)
            .and_then(|n| n.checked_add(tail_len))
            .ok_or_else(|| broken("a fragment past the format's limit"))?;
        let mut reader =
            ParquetMetaDataReader::new().with_page_index_policy(PageIndexPolicy::Optional);
        reader
            .try_parse_sized(&Bytes::from(bytes), fragment_len)
            .map_err(|e| broken_by("could not read a fragment's tail", &e))?;
        let fragment = reader
            .finish()
            .map_err(|e| broken_by("could not read a fragment's tail", &e))?;
        if fragment.file_metadata().schema() != self.empty.file_metadata().schema() {
            return Err(broken("a fragment of other columns"));
        }
        let [metadata] = fragment.row_groups() else {
            return Err(broken("a fragment of other than one group"));
        };
        let place = |offset: i64, size: i64| {
            u64::try_from(size)
                .ok()
                .and_then(|size| moved(offset, size, base, body_len))
                .ok_or_else(|| broken("an offset of a fragment outside its body"))
        };
        let mut columns = Vec::with_capacity(metadata.num_columns());
        for chunk in metadata.columns() {
            if chunk.file_path().is_some()
                || chunk.file_offset() != 0
                || chunk.bloom_filter_offset().is_some()
                || chunk.index_page_offset().is_some()
            {
                return Err(broken("a chunk the writer does not make"));
            }
            let start = chunk
                .dictionary_page_offset()
                .unwrap_or(chunk.data_page_offset());
            place(start, chunk.compressed_size())?;
            let dictionary = match chunk.dictionary_page_offset() {
                Some(offset) => Some(place(offset, 0)?),
                None => None,
            };
            let moved_chunk = chunk
                .clone()
                .into_builder()
                .set_data_page_offset(place(chunk.data_page_offset(), 0)?)
                .set_dictionary_page_offset(dictionary)
                .set_column_index_offset(None)
                .set_column_index_length(None)
                .set_offset_index_offset(None)
                .set_offset_index_length(None)
                .build()
                .map_err(|e| broken_by("could not move a chunk", &e))?;
            columns.push(moved_chunk);
        }
        let start = metadata
            .file_offset()
            .ok_or_else(|| broken("a group without its place"))?;
        let moved_group = metadata
            .clone()
            .into_builder()
            .set_column_metadata(columns)
            .set_file_offset(place(start, 0)?)
            .build()
            .map_err(|e| broken_by("could not move a group", &e))?;
        let column_index = fragment
            .column_index()
            .and_then(|indexes| indexes.first())
            .cloned()
            .unwrap_or_else(|| vec![ColumnIndexMetaData::NONE; metadata.num_columns()]);
        if column_index.len() != metadata.num_columns() {
            return Err(broken("a fragment's column index of other columns"));
        }
        let offset_index = fragment
            .offset_index()
            .and_then(|indexes| indexes.first())
            .filter(|indexes| indexes.len() == metadata.num_columns())
            .ok_or_else(|| broken("a fragment without its offset index"))?
            .iter()
            .map(|index| {
                let pages = index
                    .page_locations()
                    .iter()
                    .map(|page| {
                        let offset = place(page.offset, i64::from(page.compressed_page_size))?;
                        Ok(PageLocation {
                            offset,
                            compressed_page_size: page.compressed_page_size,
                            first_row_index: page.first_row_index,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(OffsetIndexMetaData {
                    page_locations: pages,
                    unencoded_byte_array_data_bytes: index
                        .unencoded_byte_array_data_bytes()
                        .cloned(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Group {
            base,
            body_len,
            metadata: moved_group,
            column_index,
            offset_index,
        })
    }

    /// Sorts the groups by their place, checks that their ranges cover
    /// the file from byte 4 without a gap or an overlap, and gives the
    /// page indexes and the footer that follow them.
    ///
    /// # Errors
    ///
    /// `54000` for a footer past its bound; `XX000` for a tail left in
    /// pieces, ranges that do not cover the file, or a merger that
    /// finished.
    pub fn finish(&mut self) -> Result<Footer> {
        if self.finished {
            return Err(broken("a merger that finished"));
        }
        self.finished = true;
        if !self.joining.is_empty() {
            return Err(broken("a tail left in pieces"));
        }
        let mut groups = std::mem::take(&mut self.groups);
        groups.sort_unstable_by_key(|group| group.base);
        let end = groups
            .iter()
            .try_fold(START, |end, group| {
                (group.base == end)
                    .then(|| end.checked_add(group.body_len))
                    .flatten()
            })
            .ok_or_else(|| broken("the ranges of groups do not cover the file"))?;
        let mut rows = 0u64;
        let mut row_groups = Vec::with_capacity(groups.len());
        let mut column_indexes = Vec::with_capacity(groups.len());
        let mut offset_indexes = Vec::with_capacity(groups.len());
        for (ordinal, group) in groups.into_iter().enumerate() {
            rows += u64::try_from(group.metadata.num_rows()).unwrap_or(0);
            let ordinal = i16::try_from(ordinal).map_err(|_| broken("a group past the last"))?;
            let metadata = group
                .metadata
                .into_builder()
                .set_ordinal(ordinal)
                .build()
                .map_err(|e| broken_by("could not number a group", &e))?;
            row_groups.push(metadata);
            column_indexes.push(group.column_index);
            offset_indexes.push(group.offset_index);
        }
        let count = row_groups.len();
        let metadata = ParquetMetaDataBuilder::new(self.empty.file_metadata().clone())
            .set_row_groups(row_groups)
            .set_column_index(Some(column_indexes))
            .set_offset_index(Some(offset_indexes))
            .build();
        let bytes = footer_at(&metadata, end)?;
        if bytes.len() - 8 > self.footer {
            return Err(footer_too_long());
        }
        Ok(Footer {
            bytes,
            at: end,
            rows,
            groups: count,
            pieces: self.pieces,
        })
    }
}

/// The page indexes and the footer of `metadata` as they are written at
/// byte `end` of a file: the crate's writer counts the bytes before it
/// through a [`TrackedWrite`] that drops them.
fn footer_at(metadata: &ParquetMetaData, end: u64) -> Result<Vec<u8>> {
    /// Drops the first `skip` bytes written to it, and keeps the rest.
    struct Skip {
        skip: u64,
        kept: Vec<u8>,
    }
    impl Write for Skip {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let dropped = usize::try_from(self.skip).map_or(buf.len(), |s| s.min(buf.len()));
            self.skip -= dropped as u64;
            self.kept.extend_from_slice(&buf[dropped..]);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    static ZEROS: [u8; 1 << 20] = [0; 1 << 20];
    let mut sink = Skip {
        skip: end,
        kept: Vec::new(),
    };
    let mut tracked = TrackedWrite::new(&mut sink);
    let mut left = end;
    while left > 0 {
        let n = usize::try_from(left).map_or(ZEROS.len(), |left| left.min(ZEROS.len()));
        tracked
            .write_all(&ZEROS[..n])
            .map_err(|e| broken_by("could not place a footer", &e))?;
        left -= n as u64;
    }
    ParquetMetaDataWriter::new_with_tracked(tracked, metadata)
        .finish()
        .map_err(|e| broken_by("could not write a footer", &e))?;
    Ok(sink.kept)
}

/// Where a page or a place of `size` bytes at `offset` in a fragment
/// whose body of `body_len` bytes starts at byte 4 lands in a file where
/// the body starts at `base`: `offset − 4 + base`, where the whole span
/// lies inside the body and its new place fits the format's offsets;
/// none otherwise.
pub(crate) fn moved(offset: i64, size: u64, base: u64, body_len: u64) -> Option<i64> {
    let from = u64::try_from(offset).ok()?.checked_sub(START)?;
    if from.checked_add(size)? > body_len {
        return None;
    }
    base.checked_add(body_len)
        .filter(|&end| end <= i64::MAX as u64)
        .and_then(|_| i64::try_from(base + from).ok())
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
