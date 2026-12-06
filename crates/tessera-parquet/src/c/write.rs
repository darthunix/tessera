//! The C entry points of the writer, declared in
//! `parquet/tessera_parquet_writer.h`, beside the reader's in the module
//! above, with its guard of errors and panics.

use std::ffi::c_char;

use datum_arrow::mask_words;

use crate::error::Result;
use crate::write::{Compression, Field, MAX_COLUMNS, PortionColumn, Writer};

use super::{Status, broken, bytes, guard, put};

thread_local! {
    /// The writers of this thread, a backend's in PostgreSQL, made and not
    /// yet freed: what [`tess_parquet_test_writers`] counts.
    static WRITERS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A writer of a Parquet file, as `TessParquetWriter`.
pub struct WriterHandle(Writer);

impl WriterHandle {
    fn new(writer: Writer) -> Self {
        WRITERS.with(|writers| writers.set(writers.get() + 1));
        Self(writer)
    }
}

impl Drop for WriterHandle {
    fn drop(&mut self) {
        WRITERS.with(|writers| writers.set(writers.get() - 1));
    }
}

/// The writers of [`tess_parquet_writer_new`] made on this thread and not
/// yet freed, so that a test sees a failed `COPY` leave none. Counted on
/// each thread, since a PostgreSQL backend is one, so that tests on other
/// threads do not move it.
#[unsafe(no_mangle)]
pub extern "C" fn tess_parquet_test_writers() -> u64 {
    WRITERS.with(std::cell::Cell::get)
}

/// A column of the rows written, as `TessParquetField`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CField {
    /// The bytes of the name, UTF-8, without a terminator.
    pub name: *const c_char,
    /// The count of the name's bytes.
    pub name_len: usize,
    /// The OID of the type, a domain's base type for a domain.
    pub type_oid: u32,
    /// The type modifier, -1 for none.
    pub typmod: i32,
}

/// A column of a portion of rows, as `TessParquetPortionColumn`: the
/// `Datum` words of `rows` rows where `offsets` is null; otherwise the
/// arena of their bytes and its `rows + 1` offsets, as
/// [`PortionColumn::Bytes`] says. Either way, the mask of the `NULL`
/// rows.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CPortionColumn {
    /// The words, a row each; null for a column of bytes.
    pub values: *const u64,
    /// The arena of a column of bytes.
    pub arena: *const u8,
    /// The arena's bytes.
    pub arena_len: usize,
    /// The offsets of a column of bytes; null for a column of words.
    pub offsets: *const u32,
    /// The mask of the `NULL` rows, a word for each 64 rows.
    pub nulls: *const u64,
}

/// The values of the option `COMPRESSION`, as the header's
/// `TESS_PARQUET_COMPRESSION_*`.
pub const COMPRESSION_SNAPPY: i32 = 0;
/// No compression.
pub const COMPRESSION_UNCOMPRESSED: i32 = 1;

/// A slice of `len` values at `ptr`.
///
/// # Safety
///
/// `ptr` must be null with `len` 0, or point to `len` readable values.
unsafe fn slice<'a, T>(ptr: *const T, len: usize) -> Result<&'a [T]> {
    if ptr.is_null() {
        return if len == 0 {
            Ok(&[])
        } else {
            Err(broken("a null pointer with a length"))
        };
    }
    // SAFETY: the caller gives `len` readable values at `ptr`.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Runs `body` as [`guard`] does; on a failure writes into `column`,
/// where it is not null, the index of the column the error names, or -1.
///
/// # Safety
///
/// `column` must be null or point to a writable `i32`; `status` as
/// [`guard`] says.
unsafe fn guard_column(
    status: *mut Status,
    column: *mut i32,
    body: impl FnOnce() -> Result<()>,
) -> bool {
    let mut named = None;
    // SAFETY: as the function's contract says.
    let ok = unsafe {
        guard(status, false, || {
            body().inspect_err(|error| named = error.column())
        })
    };
    if !ok && !column.is_null() {
        let index = named.and_then(|c| i32::try_from(c).ok()).unwrap_or(-1);
        // SAFETY: the caller gives a writable place; nothing is read.
        unsafe { column.write(index) };
    }
    ok
}

/// Makes a writer of the `nfields` columns of `fields`, compressed by
/// `compression`, one of the `COMPRESSION_*`, on a server whose encoding
/// is UTF-8 where `server_utf8` is true, as [`Writer::new`] says.
///
/// # Safety
///
/// `fields` must point to `nfields` fields, each name to its readable
/// bytes; `out` must point to a writable pointer; `column` and `status`
/// as [`guard_column`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_writer_new(
    fields: *const CField,
    nfields: usize,
    compression: i32,
    server_utf8: bool,
    out: *mut *mut WriterHandle,
    column: *mut i32,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard_column(status, column, || {
            // Refused before the names are read, so that the call stays
            // bounded by the columns of a row.
            if nfields > MAX_COLUMNS {
                return Err(broken("more columns than a row has"));
            }
            let given = slice(fields, nfields)?;
            let compression = match compression {
                COMPRESSION_SNAPPY => Compression::Snappy,
                COMPRESSION_UNCOMPRESSED => Compression::Uncompressed,
                _ => return Err(broken("an unknown compression")),
            };
            let mut fields = Vec::with_capacity(given.len());
            for (index, field) in given.iter().enumerate() {
                let name = std::str::from_utf8(bytes(field.name, field.name_len)?)
                    .map_err(|_| broken("a column name that is not UTF-8").in_column(index))?;
                fields.push(Field {
                    name,
                    type_oid: field.type_oid,
                    typmod: field.typmod,
                });
            }
            if out.is_null() {
                return Err(broken("a null output"));
            }
            let writer = Writer::new(&fields, compression, server_utf8)?;
            put(out, Box::into_raw(Box::new(WriterHandle::new(writer))))
        })
    }
}

/// Writes a portion of `rows` rows, a column of `columns` for each of
/// the writer's, and gives in `bytes` and `len` the bytes of the file
/// the call made, which stay valid until the next call on the writer, as
/// [`Writer::append`] says.
///
/// # Safety
///
/// `writer` must be live; `columns` must point to as many columns as the
/// writer has, each giving `rows` words or `rows + 1` offsets and its
/// arena's bytes, and the words of a mask of `rows` rows; `bytes` and
/// `len` must be writable; `column` and `status` as [`guard_column`]
/// says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_writer_append(
    writer: *mut WriterHandle,
    columns: *const CPortionColumn,
    rows: usize,
    bytes_out: *mut *const u8,
    len_out: *mut usize,
    column: *mut i32,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard_column(status, column, || {
            let writer = &mut writer.as_mut().ok_or_else(|| broken("a null writer"))?.0;
            if bytes_out.is_null() || len_out.is_null() {
                return Err(broken("a null output"));
            }
            let ends = rows
                .checked_add(1)
                .ok_or_else(|| broken("a portion of too many rows"))?;
            let given = slice(columns, writer.columns())?;
            let mut portion = Vec::with_capacity(given.len());
            for (index, c) in given.iter().enumerate() {
                let shaped = || -> Result<PortionColumn<'_>> {
                    let nulls = slice(c.nulls, mask_words(rows))?;
                    Ok(if c.offsets.is_null() {
                        PortionColumn::Datums {
                            values: slice(c.values, rows)?,
                            nulls,
                        }
                    } else {
                        PortionColumn::Bytes {
                            arena: slice(c.arena, c.arena_len)?,
                            offsets: slice(c.offsets, ends)?,
                            nulls,
                        }
                    })
                };
                portion.push(shaped().map_err(|e| e.in_column(index))?);
            }
            let made = writer.append(&portion, rows)?;
            put(bytes_out, made.as_ptr())?;
            put(len_out, made.len())
        })
    }
}

/// Closes the last group and writes the footer, and gives in `bytes` and
/// `len` the file's last bytes, which stay valid until the writer is
/// freed, as [`Writer::finish`] says.
///
/// # Safety
///
/// `writer` must be live; `bytes` and `len` must be writable; `status`
/// as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_writer_finish(
    writer: *mut WriterHandle,
    bytes_out: *mut *const u8,
    len_out: *mut usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let writer = &mut writer.as_mut().ok_or_else(|| broken("a null writer"))?.0;
            if bytes_out.is_null() || len_out.is_null() {
                return Err(broken("a null output"));
            }
            let made = writer.finish()?;
            put(bytes_out, made.as_ptr())?;
            put(len_out, made.len())
        })
    }
}

/// Frees a writer of [`tess_parquet_writer_new`], finished or not.
///
/// # Safety
///
/// `writer` must be null or a writer not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_writer_free(writer: *mut WriterHandle) {
    if !writer.is_null() {
        // SAFETY: a writer of `tess_parquet_writer_new`, freed once.
        drop(unsafe { Box::from_raw(writer) });
    }
}
