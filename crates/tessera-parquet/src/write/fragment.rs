//! The writer of fragments, for a copy written by several processes.
//!
//! A [`FragmentWriter`] takes one process's rows a portion at a time, as
//! a [`Writer`](super::Writer) does, and gives each group of rows it
//! closes as a [`Fragment`]: a whole Parquet file of that one group. The
//! process writes the fragment's body, its column chunks, into its range
//! of the shared file, and sends its tail, the group's page indexes and
//! footer, to the process that writes the file's footer.
//!
//! ```text
//!  fragment:  PAR1 | column chunks … | page indexes | footer | len | PAR1
//!             0    4        4 + body_len                        bytes.len()
//!                  └── body ────────┘└──────────── tail ──────────────────┘
//! ```
//!
//! A group closes at [`Limits::group_rows`] rows, a portion that would
//! pass them split there, so that a fragment always holds exactly one
//! group; it also closes after a portion once the writer holds
//! [`Limits::group_memory`] bytes for it. The dictionaries of the columns
//! are chosen once, from the first portion, and kept for every fragment.

use std::sync::Arc;

use arrow_array::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::errors::ParquetError;
use parquet::file::properties::WriterProperties;

use super::{
    Columns, Compression, Field, Limits, PortionColumn, broken, broken_by, footer_too_long,
};
use crate::error::Result;

/// One group of rows written as a whole Parquet file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fragment {
    bytes: Vec<u8>,
    body_len: usize,
    rows: usize,
}

impl Fragment {
    /// The whole fragment, a Parquet file of one group.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The group's column chunks, which start at the fragment's byte 4.
    pub fn body(&self) -> &[u8] {
        &self.bytes[4..4 + self.body_len]
    }

    /// What follows the body: the page indexes, the footer, its length
    /// and the mark `PAR1`.
    pub fn tail(&self) -> &[u8] {
        &self.bytes[4 + self.body_len..]
    }

    /// The rows of the group.
    pub fn rows(&self) -> usize {
        self.rows
    }
}

/// The writer of one process's fragments. The fragments each call gives
/// are those it closed, in order; they stay valid until the next call. A
/// call that fails, or that a panic ends, leaves the writer good only to
/// be dropped.
pub struct FragmentWriter {
    columns: Columns,
    /// The properties of every fragment, chosen at the first portion.
    properties: Option<WriterProperties>,
    /// The crate's writer of the group in progress, and its rows.
    group: Option<ArrowWriter<Vec<u8>>>,
    rows: usize,
    group_rows: usize,
    group_memory: usize,
    footer: usize,
    closed: Vec<Fragment>,
    finished: bool,
    failed: bool,
}

impl FragmentWriter {
    /// A writer of fragments of the columns `fields`, as
    /// [`Writer::new`](super::Writer::new) says.
    ///
    /// # Errors
    ///
    /// As [`Writer::new`](super::Writer::new).
    pub fn new(fields: &[Field<'_>], compression: Compression, server_utf8: bool) -> Result<Self> {
        FragmentWriter::with_limits(fields, compression, server_utf8, Limits::default())
    }

    /// [`FragmentWriter::new`] with groups closed at `limits`, and each
    /// fragment's footer held to `limits.footer` bytes.
    ///
    /// # Errors
    ///
    /// As [`Writer::new`](super::Writer::new).
    pub fn with_limits(
        fields: &[Field<'_>],
        compression: Compression,
        server_utf8: bool,
        limits: Limits,
    ) -> Result<Self> {
        let group_rows = limits.group_rows.max(1);
        Ok(FragmentWriter {
            columns: Columns::new(fields, compression, server_utf8, group_rows)?,
            properties: None,
            group: None,
            rows: 0,
            group_rows,
            group_memory: limits.group_memory,
            footer: limits.footer,
            closed: Vec::new(),
            finished: false,
            failed: false,
        })
    }

    /// Writes a portion of `rows` rows, a column of `columns` for each
    /// field, and gives the fragments it closed: one at each count of
    /// rows of a group the portion reaches, and one more where the writer
    /// then holds its memory for the group in progress.
    ///
    /// # Errors
    ///
    /// As [`Writer::append`](super::Writer::append), but for the count of
    /// groups, which the merger counts; `54000` for a fragment whose
    /// footer passes its bound.
    pub fn append(&mut self, columns: &[PortionColumn<'_>], rows: usize) -> Result<&[Fragment]> {
        self.start()?;
        let outcome = self.write_portion(columns, rows);
        self.end(outcome)
    }

    /// Closes the group in progress, and gives its fragment: none where
    /// the writer holds no row.
    ///
    /// # Errors
    ///
    /// `54000` for a footer past its bound; `XX000` for a writer that
    /// failed or finished, or a failure of the `parquet` crate.
    pub fn finish(&mut self) -> Result<&[Fragment]> {
        self.start()?;
        let outcome = self.close();
        self.finished = true;
        self.end(outcome)
    }

    /// The columns of a portion.
    pub fn columns(&self) -> usize {
        self.columns.plans.len()
    }

    /// The fragments the last call closed, as it gave them.
    pub fn closed(&self) -> &[Fragment] {
        &self.closed
    }

    fn start(&mut self) -> Result<()> {
        if self.failed || self.finished {
            return Err(broken("a writer that failed or finished"));
        }
        // Failed until the call ends well: a panic that ends it leaves the
        // writer so.
        self.failed = true;
        self.closed.clear();
        Ok(())
    }

    fn end(&mut self, outcome: Result<()>) -> Result<&[Fragment]> {
        outcome?;
        self.failed = false;
        Ok(&self.closed)
    }

    fn write_portion(&mut self, columns: &[PortionColumn<'_>], rows: usize) -> Result<()> {
        let Some(batch) = self.columns.batch(columns, rows)? else {
            return Ok(());
        };
        if self.properties.is_none() {
            let chosen = self.columns.chosen(batch.columns()).map_err(failure)?;
            self.properties = Some(chosen);
        }
        let mut start = 0;
        while start < rows {
            let len = (rows - start).min(self.group_rows - self.rows);
            self.write(&batch.slice(start, len))?;
            start += len;
            if self.rows == self.group_rows {
                self.close()?;
            }
        }
        let held = self
            .group
            .as_ref()
            .is_some_and(|w| w.memory_size().max(w.in_progress_size()) >= self.group_memory);
        if held {
            self.close()?;
        }
        Ok(())
    }

    /// Writes rows into the group in progress, which it makes first where
    /// there is none.
    fn write(&mut self, batch: &RecordBatch) -> Result<()> {
        let writer = match self.group.take() {
            Some(writer) => writer,
            None => {
                let properties = self.properties.clone();
                ArrowWriter::try_new(Vec::new(), Arc::clone(&self.columns.schema), properties)
                    .map_err(failure)?
            }
        };
        let writer = self.group.insert(writer);
        writer.write(batch).map_err(failure)?;
        self.rows += batch.num_rows();
        Ok(())
    }

    /// Closes the group in progress as a fragment.
    fn close(&mut self) -> Result<()> {
        let Some(mut writer) = self.group.take() else {
            return Ok(());
        };
        let rows = std::mem::take(&mut self.rows);
        writer.flush().map_err(failure)?;
        let body_end = writer.bytes_written();
        writer.finish().map_err(failure)?;
        let bytes = std::mem::take(writer.inner_mut());
        // The footer with the indexes of its pages: all of the tail but
        // its length and its mark.
        if bytes.len() - body_end - 8 > self.footer {
            return Err(footer_too_long());
        }
        self.closed.push(Fragment {
            bytes,
            body_len: body_end - 4,
            rows,
        });
        Ok(())
    }
}

fn failure(error: ParquetError) -> crate::error::Error {
    broken_by("could not write a Parquet file", &error)
}
