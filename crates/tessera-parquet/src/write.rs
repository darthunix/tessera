//! The writer of Parquet files of `COPY ... TO ... (FORMAT parquet)`.
//!
//! A [`Writer`] takes a statement's rows a portion at a time, kept by
//! column as the module's C side keeps them, and gives back the bytes of
//! the file they make. It touches no file: the C side writes the bytes
//! through PostgreSQL's functions of files. Each column becomes Arrow's
//! array through `datum-arrow`'s [`WritePlan`], and the arrays a file
//! through the `parquet` crate's [`ArrowWriter`]: a group of rows closes
//! at [`GROUP_ROWS`] rows or once the writer holds [`GROUP_MEMORY`] bytes
//! for it, and a file holds at most [`MAX_GROUPS`] groups. A column is
//! encoded through a dictionary unless its values in the first portion
//! are more than seven eighths distinct. A [`FragmentWriter`] writes each
//! group as a Parquet file of its own, for a copy written by several
//! processes.

use std::collections::HashSet;
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::types::{
    Date32Type, Float32Type, Float64Type, Int16Type, Int32Type, Int64Type, TimestampMicrosecondType,
};
use arrow_array::{
    Array, ArrayRef, BinaryArray, BooleanArray, PrimitiveArray, RecordBatch, StringArray,
};
use arrow_buffer::{BooleanBuffer, Buffer, NullBuffer, OffsetBuffer, ScalarBuffer};
use arrow_schema::{DataType, Field as ArrowField, Schema, SchemaRef};
use datum_arrow::{PgType, WriteInput, WriteOutput, WritePlan, mask_words};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression as Codec;
use parquet::errors::ParquetError;
use parquet::file::properties::{EnabledStatistics, WriterProperties, WriterPropertiesBuilder};
use parquet::schema::types::ColumnPath;

use crate::error::{
    CHARACTER_NOT_IN_REPERTOIRE, DUPLICATE_COLUMN, Error, FEATURE_NOT_SUPPORTED, INTERNAL_ERROR,
    PROGRAM_LIMIT_EXCEEDED, Result,
};

/// The most columns a row of PostgreSQL has, its
/// `MaxTupleAttributeNumber`, and so the most a writer takes.
pub const MAX_COLUMNS: usize = 1664;

/// The most rows of a group of rows.
pub const GROUP_ROWS: usize = 1 << 20;

/// The bytes the writer holds for the group in progress, by the larger of
/// the `parquet` crate's two estimates, past which a portion closes the
/// group: the memory of its encoders, and the encoded bytes of the group,
/// which alone counts the pages a column keeps while its dictionary lasts.
pub const GROUP_MEMORY: usize = 64 << 20;

/// The most groups of rows a file holds: the format numbers them in 16
/// bits.
pub const MAX_GROUPS: usize = 32_768;

/// The most bytes of a footer, the indexes of its pages counted with it:
/// the format gives the footer's length in 32 bits, and the `parquet`
/// crate would wrap a longer one. Greatest values of strings that cannot
/// be cut, one a group and a column, are what could pass it.
pub const MAX_FOOTER: usize = u32::MAX as usize;

/// The codec of a file's pages: the two the wrapper reads back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    /// Snappy, the default of the option `COMPRESSION`.
    Snappy,
    /// No compression.
    Uncompressed,
}

/// A column of the rows written: its name, in UTF-8, and its PostgreSQL
/// type with its modifier, a domain's base type for a domain.
#[derive(Clone, Copy, Debug)]
pub struct Field<'a> {
    /// The name, which the file's column takes.
    pub name: &'a str,
    /// The OID of the type.
    pub type_oid: u32,
    /// The type modifier, -1 for none.
    pub typmod: i32,
}

/// A column of a portion of rows, as the C side keeps it. Its mask of
/// `NULL` rows has a 64-bit word for each 64 rows, bit `r % 64` of word
/// `r / 64` set where row `r` is `NULL`, and no bit past the rows.
#[derive(Clone, Copy, Debug)]
pub enum PortionColumn<'a> {
    /// The `Datum` words of a type passed by value, a word a row; of a
    /// `NULL` row, any word.
    Datums {
        /// The words.
        values: &'a [u64],
        /// The `NULL` rows.
        nulls: &'a [u64],
    },
    /// The bytes of `text`, `varchar` or `bytea` values, without their
    /// header of length, one after another in an arena: row `r` is
    /// `arena[offsets[r]..offsets[r + 1]]`, so there are `rows + 1`
    /// offsets that never go down and end inside the arena. A `NULL` row
    /// takes no bytes.
    Bytes {
        /// The bytes of the rows.
        arena: &'a [u8],
        /// Where each row's bytes begin, and the end of the last.
        offsets: &'a [u32],
        /// The `NULL` rows.
        nulls: &'a [u64],
    },
}

/// The sizes at which a writer closes a group of rows: [`GROUP_ROWS`]
/// and [`GROUP_MEMORY`] but in tests, which make groups small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most rows of a group.
    pub group_rows: usize,
    /// The bytes held for a group past which a portion closes it.
    pub group_memory: usize,
    /// The most bytes of the footer.
    pub footer: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            group_rows: GROUP_ROWS,
            group_memory: GROUP_MEMORY,
            footer: MAX_FOOTER,
        }
    }
}

/// What a writer of a file and a writer of fragments share: the plans
/// of the columns, their Arrow schema, and the crate's properties of the
/// file until the first portion chooses the columns' dictionaries.
struct Columns {
    plans: Vec<WritePlan>,
    schema: SchemaRef,
    properties: Option<WriterPropertiesBuilder>,
}

impl Columns {
    /// The columns of `fields`, as [`Writer::new`] says, their groups
    /// closed by the crate at `group_rows` rows.
    fn new(
        fields: &[Field<'_>],
        compression: Compression,
        server_utf8: bool,
        group_rows: usize,
    ) -> Result<Self> {
        if fields.is_empty() {
            return Err(Error::new(
                FEATURE_NOT_SUPPORTED,
                "a Parquet file needs at least one column",
            ));
        }
        if fields.len() > MAX_COLUMNS {
            return Err(broken("more columns than a row has"));
        }
        let mut names = HashSet::with_capacity(fields.len());
        let mut plans = Vec::with_capacity(fields.len());
        let mut arrow_fields = Vec::with_capacity(fields.len());
        let codec = match compression {
            Compression::Snappy => Codec::SNAPPY,
            Compression::Uncompressed => Codec::UNCOMPRESSED,
        };
        let mut properties = WriterProperties::builder()
            .set_compression(codec)
            .set_max_row_group_row_count(Some(group_rows));
        for (index, field) in fields.iter().enumerate() {
            if !names.insert(field.name) {
                return Err(
                    Error::new(DUPLICATE_COLUMN, "specified more than once").in_column(index)
                );
            }
            let plan = PgType::new(field.type_oid, field.typmod)
                .map_err(|e| match PgType::new(field.type_oid, -1) {
                    // A type the conversions do not know at all, in the
                    // writer's words; a modifier refused, in theirs.
                    Err(_) => Error::new(e.sqlstate(), "a type a Parquet file cannot hold"),
                    Ok(_) => Error::from(e),
                })
                .and_then(|pg| WritePlan::new(pg, server_utf8).map_err(Error::from))
                .map_err(|e| e.in_column(index))?;
            let data_type = plan.data_type();
            // A greatest string the crate cannot cut it keeps whole: a
            // chunk keeps one at most, where pages would keep one each.
            if matches!(data_type, DataType::Utf8 | DataType::Binary) {
                properties = properties.set_column_statistics_enabled(
                    ColumnPath::new(vec![field.name.to_owned()]),
                    EnabledStatistics::Chunk,
                );
            }
            arrow_fields.push(ArrowField::new(field.name, data_type, true));
            plans.push(plan);
        }
        Ok(Columns {
            plans,
            schema: Arc::new(Schema::new(arrow_fields)),
            properties: Some(properties),
        })
    }

    /// The batch of a portion of `rows` rows, none for no row.
    fn batch(&self, columns: &[PortionColumn<'_>], rows: usize) -> Result<Option<RecordBatch>> {
        if columns.len() != self.plans.len() {
            return Err(broken("a portion of another count of columns"));
        }
        if rows == 0 {
            return Ok(None);
        }
        let asked = every(rows);
        let mut arrays = Vec::with_capacity(columns.len());
        for (index, (column, plan)) in columns.iter().zip(&self.plans).enumerate() {
            arrays.push(array_of(plan, column, rows, &asked).map_err(|e| e.in_column(index))?);
        }
        RecordBatch::try_new(Arc::clone(&self.schema), arrays)
            .map(Some)
            .map_err(|e| broken_by("a portion of a broken shape", &e))
    }

    /// The properties of the file, taken once, with a dictionary for each
    /// column whose array of `first`, the first portion's arrays, repeats
    /// its values: none, at the end of an empty statement, keeps every
    /// dictionary.
    fn chosen(
        &mut self,
        first: &[ArrayRef],
    ) -> std::result::Result<WriterProperties, ParquetError> {
        let mut properties = self
            .properties
            .take()
            .ok_or_else(|| ParquetError::General("a writer made twice".into()))?;
        for (field, array) in self.schema.fields().iter().zip(first) {
            if !repeats(array.as_ref()) {
                properties = properties.set_column_dictionary_enabled(
                    ColumnPath::new(vec![field.name().clone()]),
                    false,
                );
            }
        }
        Ok(properties.build())
    }
}

/// The writer of one file. The bytes each call gives are the file's next
/// bytes; they stay valid until the next call. A call that fails, or
/// that a panic ends, leaves the writer good only to be dropped.
pub struct Writer {
    columns: Columns,
    /// The crate's writer, made at the first portion, or at the end.
    writer: Option<ArrowWriter<Vec<u8>>>,
    group_rows: usize,
    group_memory: usize,
    footer: usize,
    /// Whether the bytes in the writer's buffer were given by a call, so
    /// that the next call clears them first.
    given: bool,
    finished: bool,
    failed: bool,
}

impl Writer {
    /// A writer of the columns `fields`, compressed by `compression`, on
    /// a server whose encoding is UTF-8 where `server_utf8` is true.
    ///
    /// # Errors
    ///
    /// Each of the column it names: `0A000` for a type outside
    /// `datum-arrow`'s write plans or text on a server not in UTF-8, and
    /// `42701` for a name a column before took; `0A000` for no column;
    /// `XX000` for more than [`MAX_COLUMNS`].
    pub fn new(fields: &[Field<'_>], compression: Compression, server_utf8: bool) -> Result<Self> {
        Writer::with_limits(fields, compression, server_utf8, Limits::default())
    }

    /// [`Writer::new`] with groups of rows closed at `limits`.
    ///
    /// # Errors
    ///
    /// As [`Writer::new`].
    pub fn with_limits(
        fields: &[Field<'_>],
        compression: Compression,
        server_utf8: bool,
        limits: Limits,
    ) -> Result<Self> {
        let columns = Columns::new(fields, compression, server_utf8, limits.group_rows)?;
        Ok(Writer {
            columns,
            writer: None,
            group_rows: limits.group_rows.max(1),
            group_memory: limits.group_memory,
            footer: limits.footer,
            given: false,
            finished: false,
            failed: false,
        })
    }

    /// Writes a portion of `rows` rows, a column of `columns` for each
    /// field, and gives the bytes of the file the call made: none, or
    /// the groups of rows it closed, two at most, one at the count of
    /// rows of a group and one once the writer held its memory for the
    /// rest of the portion.
    ///
    /// # Errors
    ///
    /// Of the column and the row it names: `22008` for a date or a time a
    /// file cannot hold, `22021` for a string whose bytes are not UTF-8
    /// or hold a zero byte; `54000` for a group past [`MAX_GROUPS`];
    /// `XX000` for a portion of a broken shape, a writer that failed or
    /// finished, or a failure of the `parquet` crate.
    pub fn append(&mut self, columns: &[PortionColumn<'_>], rows: usize) -> Result<&[u8]> {
        self.start()?;
        let outcome = self.write_portion(columns, rows);
        self.end(outcome)
    }

    /// Closes the last group of rows and writes the footer, and gives the
    /// file's last bytes.
    ///
    /// # Errors
    ///
    /// `54000` for a group past [`MAX_GROUPS`] or a footer past
    /// [`MAX_FOOTER`] bytes; `XX000` for a writer that failed or finished,
    /// or a failure of the `parquet` crate.
    pub fn finish(&mut self) -> Result<&[u8]> {
        self.start()?;
        let outcome = self.made(&[]).and_then(|writer| {
            writer.flush()?;
            let before = writer.bytes_written();
            writer.finish()?;
            // The footer, with the indexes of pages before it and its
            // length and magic after it.
            Ok(writer.bytes_written() - before)
        });
        let outcome = match outcome {
            Ok(footer) if footer.saturating_sub(8) > self.footer => Err(footer_too_long()),
            Ok(_) => {
                self.finished = true;
                Ok(())
            }
            Err(e) => Err(self.failure(&e)),
        };
        self.end(outcome)
    }

    /// The columns of a portion.
    pub fn columns(&self) -> usize {
        self.columns.plans.len()
    }

    /// The groups of rows written so far.
    pub fn groups(&self) -> usize {
        self.writer
            .as_ref()
            .map_or(0, |writer| writer.flushed_row_groups().len())
    }

    /// The crate's writer, made the first time with a dictionary for each
    /// column whose array of `first`, the first portion's arrays, repeats
    /// its values: none, at the end of an empty statement, keeps every
    /// dictionary.
    fn made(
        &mut self,
        first: &[ArrayRef],
    ) -> std::result::Result<&mut ArrowWriter<Vec<u8>>, ParquetError> {
        let writer = match self.writer.take() {
            Some(writer) => writer,
            None => {
                let properties = self.columns.chosen(first)?;
                ArrowWriter::try_new(
                    Vec::new(),
                    Arc::clone(&self.columns.schema),
                    Some(properties),
                )?
            }
        };
        Ok(self.writer.insert(writer))
    }

    fn start(&mut self) -> Result<()> {
        if self.failed || self.finished {
            return Err(broken("a writer that failed or finished"));
        }
        // Failed until the call ends well: a panic that ends it leaves the
        // writer so.
        self.failed = true;
        if self.given {
            if let Some(writer) = self.writer.as_mut() {
                writer.inner_mut().clear();
            }
            self.given = false;
        }
        Ok(())
    }

    fn end(&mut self, outcome: Result<()>) -> Result<&[u8]> {
        // The crate keeps some bytes in a buffer of its own: they are
        // passed on, so that a call gives every byte it made.
        let outcome = outcome.and_then(|()| match self.writer.as_mut() {
            Some(writer) => writer
                .sync()
                .map_err(|e| broken_by("could not take the bytes of a Parquet writer", &e)),
            None => Ok(()),
        });
        match outcome {
            Ok(()) => {
                self.failed = false;
                self.given = true;
                Ok(self.writer.as_ref().map_or(&[], |w| w.inner().as_slice()))
            }
            Err(error) => Err(error),
        }
    }

    fn write_portion(&mut self, columns: &[PortionColumn<'_>], rows: usize) -> Result<()> {
        let Some(batch) = self.columns.batch(columns, rows)? else {
            return Ok(());
        };
        let (group_rows, group_memory) = (self.group_rows, self.group_memory);
        let outcome = self.made(batch.columns()).and_then(|writer| {
            // `ArrowWriter::write` splits a batch at each group it crosses
            // by calling itself: no slice longer than a group crosses more
            // than one, so its depth stays two.
            let mut start = 0;
            while start < rows {
                let len = (rows - start).min(group_rows);
                writer.write(&batch.slice(start, len))?;
                start += len;
            }
            if writer.memory_size().max(writer.in_progress_size()) >= group_memory {
                writer.flush()?;
            }
            Ok(())
        });
        outcome.map_err(|e| self.failure(&e))
    }

    /// The error of a failure of the `parquet` crate: the group past the
    /// last a file holds, or another.
    fn failure(&self, error: &ParquetError) -> Error {
        if self.groups() >= MAX_GROUPS {
            Error::new(
                PROGRAM_LIMIT_EXCEEDED,
                format!("a Parquet file holds at most {MAX_GROUPS} groups of rows"),
            )
        } else {
            broken_by("could not write a Parquet file", error)
        }
    }
}

/// The array of a portion's column through its plan.
fn array_of(
    plan: &WritePlan,
    column: &PortionColumn<'_>,
    rows: usize,
    asked: &[u64],
) -> Result<ArrayRef> {
    let data_type = plan.data_type();
    let sizes = Buffers::of(rows, 0);
    let mut validity = vec![0u8; sizes.bits];
    match *column {
        PortionColumn::Datums { values, nulls } => {
            if !mask_fits(nulls, rows) {
                return Err(broken("a mask of NULL rows of a broken shape"));
            }
            let input = WriteInput::Datums {
                len: rows,
                values,
                nulls,
            };
            macro_rules! primitive {
                ($variant:ident, $arrow:ty, $native:ty) => {{
                    let mut out = vec![<$native>::default(); sizes.values];
                    plan.write(
                        &input,
                        asked,
                        &mut WriteOutput::$variant {
                            values: &mut out,
                            validity: &mut validity,
                        },
                    )?;
                    let array = PrimitiveArray::<$arrow>::new(
                        ScalarBuffer::from(out),
                        nulls_of(validity, rows),
                    );
                    Ok(Arc::new(array.with_data_type(data_type)) as ArrayRef)
                }};
            }
            match data_type {
                DataType::Boolean => {
                    let mut bits = vec![0u8; sizes.bits];
                    plan.write(
                        &input,
                        asked,
                        &mut WriteOutput::Boolean {
                            values: &mut bits,
                            validity: &mut validity,
                        },
                    )?;
                    let values = BooleanBuffer::new(Buffer::from_vec(bits), 0, rows);
                    Ok(Arc::new(BooleanArray::new(
                        values,
                        nulls_of(validity, rows),
                    )))
                }
                DataType::Int16 => primitive!(Int16, Int16Type, i16),
                DataType::Int32 => primitive!(Int32, Int32Type, i32),
                DataType::Date32 => primitive!(Int32, Date32Type, i32),
                DataType::Int64 => primitive!(Int64, Int64Type, i64),
                DataType::Timestamp(..) => primitive!(Int64, TimestampMicrosecondType, i64),
                DataType::Float32 => primitive!(Float32, Float32Type, f32),
                DataType::Float64 => primitive!(Float64, Float64Type, f64),
                _ => Err(broken("words for a column of strings")),
            }
        }
        PortionColumn::Bytes {
            arena,
            offsets,
            nulls,
        } => {
            if !mask_fits(nulls, rows) || !offsets_fit(offsets, rows, arena.len()) {
                return Err(broken("a column of strings of a broken shape"));
            }
            let slices: Vec<&[u8]> = (0..rows).map(|r| row_bytes(arena, offsets, r)).collect();
            let input = WriteInput::Bytes {
                len: rows,
                values: &slices,
                nulls,
            };
            let sizes = Buffers::of(rows, span(offsets, rows));
            let mut out_offsets = vec![0i32; sizes.offsets];
            let mut data = vec![0u8; sizes.data];
            let written = plan.write(
                &input,
                asked,
                &mut WriteOutput::Bytes {
                    offsets: &mut out_offsets,
                    data: &mut data,
                    validity: &mut validity,
                },
            )?;
            data.truncate(written.bytes);
            let offsets = OffsetBuffer::new(ScalarBuffer::from(out_offsets));
            let nulls = nulls_of(validity, rows);
            match data_type {
                DataType::Utf8 => {
                    let zero = data.contains(&0);
                    let array = StringArray::try_new(offsets, Buffer::from_vec(data), nulls)
                        .map_err(|_| {
                            Error::new(
                                CHARACTER_NOT_IN_REPERTOIRE,
                                "invalid byte sequence for encoding \"UTF8\"",
                            )
                        })?;
                    if zero {
                        return Err(Error::new(
                            CHARACTER_NOT_IN_REPERTOIRE,
                            "invalid byte sequence for encoding \"UTF8\": 0x00",
                        ));
                    }
                    Ok(Arc::new(array))
                }
                DataType::Binary => {
                    let array = BinaryArray::try_new(offsets, Buffer::from_vec(data), nulls)
                        .map_err(|e| broken_by("bytes of a broken shape", &e))?;
                    Ok(Arc::new(array))
                }
                _ => Err(broken("strings for a column of words")),
            }
        }
    }
}

/// The sizes of the outputs of one `WritePlan::write` of `rows` values
/// holding `data` bytes, as its documentation asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Buffers {
    /// A value a row.
    pub(crate) values: usize,
    /// An offset a row, and the end of the last.
    pub(crate) offsets: usize,
    /// The bytes of the values.
    pub(crate) data: usize,
    /// A bit a row, rounded up to a byte.
    pub(crate) bits: usize,
}

impl Buffers {
    pub(crate) fn of(rows: usize, data: usize) -> Self {
        Buffers {
            values: rows,
            offsets: rows + 1,
            data,
            bits: rows.div_ceil(8),
        }
    }
}

/// Whether a column whose first portion is `array` repeats its values
/// enough for a dictionary: unless more than seven eighths of its
/// values there, `NULL`s left out, are distinct. A column of no value
/// there keeps its dictionary, and so does one of booleans, which the
/// crate encodes plainly anyway.
pub(crate) fn repeats(array: &dyn Array) -> bool {
    let values = array.len() - array.null_count();
    let present = |row: &usize| array.is_valid(*row);
    let distinct = match array.data_type() {
        DataType::Utf8 => {
            let strings = array.as_string::<i32>();
            distinct(
                (0..array.len())
                    .filter(present)
                    .map(|row| strings.value(row).as_bytes()),
            )
        }
        DataType::Binary => {
            let bytes = array.as_binary::<i32>();
            distinct((0..array.len()).filter(present).map(|row| bytes.value(row)))
        }
        data_type => match data_type.primitive_width() {
            Some(width) if width <= 8 => {
                let data = array.to_data();
                let words = data.buffers()[0].as_slice().chunks_exact(width);
                let words = words.skip(data.offset()).take(array.len()).enumerate();
                distinct(words.filter(|(row, _)| present(row)).map(|(_, bytes)| {
                    let mut word = [0u8; 8];
                    word[..width].copy_from_slice(bytes);
                    u64::from_le_bytes(word)
                }))
            }
            _ => return true,
        },
    };
    distinct * 8 <= values * 7
}

/// The count of distinct items of `items`.
fn distinct<T: Ord>(items: impl Iterator<Item = T>) -> usize {
    let mut items: Vec<T> = items.collect();
    items.sort_unstable();
    items.dedup();
    items.len()
}

/// The bitmap of validity of `rows` values, or none where none is `NULL`.
fn nulls_of(validity: Vec<u8>, rows: usize) -> Option<NullBuffer> {
    let nulls = NullBuffer::new(BooleanBuffer::new(Buffer::from_vec(validity), 0, rows));
    (nulls.null_count() > 0).then_some(nulls)
}

/// A mask of every one of `rows` rows.
fn every(rows: usize) -> Vec<u64> {
    let mut mask = vec![u64::MAX; mask_words(rows)];
    if let Some(last) = mask.last_mut()
        && !rows.is_multiple_of(64)
    {
        *last = (1u64 << (rows % 64)) - 1;
    }
    mask
}

/// Whether `mask` has the words of `rows` rows and no bit set past them.
pub(crate) fn mask_fits(mask: &[u64], rows: usize) -> bool {
    let words = mask_words(rows);
    if mask.len() < words {
        return false;
    }
    let past_last = match (words, rows % 64) {
        (0, _) | (_, 0) => false,
        (w, bits) => mask[w - 1] >> bits != 0,
    };
    !past_last && mask[words..].iter().all(|&w| w == 0)
}

/// Whether `offsets` are the `rows + 1` offsets of rows inside an arena
/// of `arena_len` bytes: none goes down, and the last is inside it.
pub(crate) fn offsets_fit(offsets: &[u32], rows: usize, arena_len: usize) -> bool {
    let Some(ends) = offsets.get(..=rows) else {
        return false;
    };
    ends.windows(2).all(|pair| pair[0] <= pair[1])
        && ends.last().is_some_and(|&end| end as usize <= arena_len)
}

/// The bytes of row `row` of an arena whose offsets fit.
pub(crate) fn row_bytes<'a>(arena: &'a [u8], offsets: &[u32], row: usize) -> &'a [u8] {
    let (start, end) = (offsets[row] as usize, offsets[row + 1] as usize);
    &arena[start..end]
}

/// The bytes of all `rows` rows of offsets that fit.
pub(crate) fn span(offsets: &[u32], rows: usize) -> usize {
    (offsets[rows] - offsets[0]) as usize
}

/// The error of a footer past its bound.
fn footer_too_long() -> Error {
    Error::new(
        PROGRAM_LIMIT_EXCEEDED,
        "a Parquet file's footer holds at most 4 GiB: the greatest values of \
         its strings or bytea that cannot be cut take more"
            .to_string(),
    )
}

fn broken(message: &str) -> Error {
    Error::new(INTERNAL_ERROR, message)
}

fn broken_by(what: &str, error: &dyn std::fmt::Display) -> Error {
    Error::new(INTERNAL_ERROR, format!("{what}: {error}"))
}

mod fragment;
pub mod merge;
pub mod shared;

pub use fragment::{Fragment, FragmentWriter};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
