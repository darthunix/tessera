//! The C entry points of the writer, declared in
//! `parquet/tessera_parquet_writer.h`, beside the reader's in the module
//! above, with its guard of errors and panics.

use std::ffi::c_char;

use datum_arrow::mask_words;

use crate::error::Result;
use crate::write::merge::{Footer, Merger, PIECE_HEAD, Piece};
use crate::write::shared::Shared;
use crate::write::{Compression, Field, FragmentWriter, MAX_COLUMNS, PortionColumn, Writer};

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

/// Counts a writer of fragments or a merger made, as a writer is.
fn made() {
    WRITERS.with(|writers| writers.set(writers.get() + 1));
}

/// A writer of one process's fragments, as `TessParquetFragments`.
pub struct FragmentsHandle(FragmentWriter);

impl Drop for FragmentsHandle {
    fn drop(&mut self) {
        WRITERS.with(|writers| writers.set(writers.get() - 1));
    }
}

/// A merger of a copy's tails and the footer it made, as
/// `TessParquetMerger`.
pub struct MergerHandle {
    merger: Merger,
    footer: Option<Footer>,
}

impl Drop for MergerHandle {
    fn drop(&mut self) {
        WRITERS.with(|writers| writers.set(writers.get() - 1));
    }
}

/// The writers of [`tess_parquet_writer_new`], the writers of fragments
/// of [`tess_parquet_fragments_new`] and the mergers of
/// [`tess_parquet_merger_new`] made on this thread and not yet freed, so
/// that a test sees a failed `COPY` leave none. Counted on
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

/// The `nfields` columns of `fields`, refused past the columns of a row
/// before their names are read, so that the call stays bounded.
///
/// # Safety
///
/// `fields` must point to `nfields` fields, each name to its readable
/// bytes.
unsafe fn fields_of<'a>(fields: *const CField, nfields: usize) -> Result<Vec<Field<'a>>> {
    if nfields > MAX_COLUMNS {
        return Err(broken("more columns than a row has"));
    }
    // SAFETY: as the function's contract says.
    let given = unsafe { slice(fields, nfields)? };
    let mut out = Vec::with_capacity(given.len());
    for (index, field) in given.iter().enumerate() {
        // SAFETY: as the function's contract says.
        let name = std::str::from_utf8(unsafe { bytes(field.name, field.name_len)? })
            .map_err(|_| broken("a column name that is not UTF-8").in_column(index))?;
        out.push(Field {
            name,
            type_oid: field.type_oid,
            typmod: field.typmod,
        });
    }
    Ok(out)
}

/// The codec of one of the `COMPRESSION_*`.
fn compression_of(compression: i32) -> Result<Compression> {
    match compression {
        COMPRESSION_SNAPPY => Ok(Compression::Snappy),
        COMPRESSION_UNCOMPRESSED => Ok(Compression::Uncompressed),
        _ => Err(broken("an unknown compression")),
    }
}

/// The `ncolumns` columns of a portion of `rows` rows.
///
/// # Safety
///
/// `columns` must point to `ncolumns` columns, each giving `rows` words
/// or `rows + 1` offsets and its arena's bytes, and the words of a mask
/// of `rows` rows.
unsafe fn portion_of<'a>(
    columns: *const CPortionColumn,
    ncolumns: usize,
    rows: usize,
) -> Result<Vec<PortionColumn<'a>>> {
    let ends = rows
        .checked_add(1)
        .ok_or_else(|| broken("a portion of too many rows"))?;
    // SAFETY: as the function's contract says.
    let given = unsafe { slice(columns, ncolumns)? };
    let mut portion = Vec::with_capacity(given.len());
    for (index, c) in given.iter().enumerate() {
        // SAFETY: as the function's contract says.
        let shaped = || -> Result<PortionColumn<'a>> {
            let nulls = unsafe { slice(c.nulls, mask_words(rows))? };
            Ok(if c.offsets.is_null() {
                PortionColumn::Datums {
                    values: unsafe { slice(c.values, rows)? },
                    nulls,
                }
            } else {
                PortionColumn::Bytes {
                    arena: unsafe { slice(c.arena, c.arena_len)? },
                    offsets: unsafe { slice(c.offsets, ends)? },
                    nulls,
                }
            })
        };
        portion.push(shaped().map_err(|e| e.in_column(index))?);
    }
    Ok(portion)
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
            let fields = fields_of(fields, nfields)?;
            let compression = compression_of(compression)?;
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
            let portion = portion_of(columns, writer.columns(), rows)?;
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

/// Makes a writer of one process's fragments of the `nfields` columns of
/// `fields`, as [`tess_parquet_writer_new`] does a writer.
///
/// # Safety
///
/// As [`tess_parquet_writer_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragments_new(
    fields: *const CField,
    nfields: usize,
    compression: i32,
    server_utf8: bool,
    out: *mut *mut FragmentsHandle,
    column: *mut i32,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard_column(status, column, || {
            let fields = fields_of(fields, nfields)?;
            let compression = compression_of(compression)?;
            if out.is_null() {
                return Err(broken("a null output"));
            }
            let writer = FragmentWriter::new(&fields, compression, server_utf8)?;
            made();
            put(out, Box::into_raw(Box::new(FragmentsHandle(writer))))
        })
    }
}

/// Writes a portion of `rows` rows into a writer of fragments, and gives
/// in `closed` the count of fragments the call closed, which
/// [`tess_parquet_fragment_body`] and [`tess_parquet_fragment_piece`]
/// read until the next call on the writer, as [`FragmentWriter::append`]
/// says.
///
/// # Safety
///
/// `writer` must be live; `columns` as [`tess_parquet_writer_append`]
/// says; `closed` must be writable; `column` and `status` as
/// [`guard_column`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragments_append(
    writer: *mut FragmentsHandle,
    columns: *const CPortionColumn,
    rows: usize,
    closed: *mut usize,
    column: *mut i32,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard_column(status, column, || {
            let writer = &mut writer.as_mut().ok_or_else(|| broken("a null writer"))?.0;
            let portion = portion_of(columns, writer.columns(), rows)?;
            let count = writer.append(&portion, rows)?.len();
            put(closed, count)
        })
    }
}

/// Closes the writer's last group, and gives in `closed` the count of
/// fragments the call closed, none or one, as [`FragmentWriter::finish`]
/// says.
///
/// # Safety
///
/// `writer` must be live; `closed` must be writable; `status` as
/// [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragments_finish(
    writer: *mut FragmentsHandle,
    closed: *mut usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let writer = &mut writer.as_mut().ok_or_else(|| broken("a null writer"))?.0;
            let count = writer.finish()?.len();
            put(closed, count)
        })
    }
}

/// Gives the body of fragment `index` of those the last call on the
/// writer closed, valid until the next call on it, and the lengths of
/// its body and its tail.
///
/// # Safety
///
/// `writer` must be live; `body`, `body_len` and `tail_len` must be
/// writable; `status` as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragment_body(
    writer: *const FragmentsHandle,
    index: usize,
    body: *mut *const u8,
    body_len: *mut u64,
    tail_len: *mut u64,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let writer = &writer.as_ref().ok_or_else(|| broken("a null writer"))?.0;
            let fragment = writer
                .closed()
                .get(index)
                .ok_or_else(|| broken("a fragment the writer did not close"))?;
            put(body, fragment.body().as_ptr())?;
            put(body_len, fragment.body().len() as u64)?;
            put(tail_len, fragment.tail().len() as u64)
        })
    }
}

/// Writes into `out` the piece of fragment `index`'s tail that starts at
/// its byte `at`: its head, which names `participant` and the body's
/// place `base`, and up to [`PIECE_BYTES`](crate::write::merge::PIECE_BYTES)
/// bytes of the tail; gives in `len` the bytes written.
///
/// # Safety
///
/// `writer` must be live; `out` must point to `PIECE_HEAD + PIECE_BYTES`
/// writable bytes; `len` must be writable; `status` as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragment_piece(
    writer: *const FragmentsHandle,
    index: usize,
    participant: i32,
    base: u64,
    at: u64,
    out: *mut u8,
    len: *mut usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let writer = &writer.as_ref().ok_or_else(|| broken("a null writer"))?.0;
            let fragment = writer
                .closed()
                .get(index)
                .ok_or_else(|| broken("a fragment the writer did not close"))?;
            let tail = fragment.tail();
            let body_len = fragment.body().len() as u64;
            let piece = Piece::at(participant, base, body_len, tail.len() as u64, at)
                .ok_or_else(|| broken("a piece past the end of a tail"))?;
            if out.is_null() {
                return Err(broken("a null output"));
            }
            let written = PIECE_HEAD + piece.len();
            let place = std::slice::from_raw_parts_mut(out, written);
            piece.write_head(place);
            let start = at as usize;
            place[PIECE_HEAD..].copy_from_slice(&tail[start..start + piece.len()]);
            put(len, written)
        })
    }
}

/// Frees a writer of [`tess_parquet_fragments_new`], finished or not.
///
/// # Safety
///
/// `writer` must be null or a writer not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_fragments_free(writer: *mut FragmentsHandle) {
    if !writer.is_null() {
        // SAFETY: a writer of `tess_parquet_fragments_new`, freed once.
        drop(unsafe { Box::from_raw(writer) });
    }
}

/// Makes a merger of the tails of fragments of the `nfields` columns of
/// `fields`, as [`Merger::new`] says.
///
/// # Safety
///
/// As [`tess_parquet_writer_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_merger_new(
    fields: *const CField,
    nfields: usize,
    server_utf8: bool,
    out: *mut *mut MergerHandle,
    column: *mut i32,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard_column(status, column, || {
            let fields = fields_of(fields, nfields)?;
            if out.is_null() {
                return Err(broken("a null output"));
            }
            let merger = Merger::new(&fields, server_utf8)?;
            made();
            let handle = MergerHandle {
                merger,
                footer: None,
            };
            put(out, Box::into_raw(Box::new(handle)))
        })
    }
}

/// Takes a piece of a tail, `len` bytes at `piece`, as [`Merger::take`]
/// says.
///
/// # Safety
///
/// `merger` must be live; `piece` must point to `len` readable bytes;
/// `status` as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_merger_take(
    merger: *mut MergerHandle,
    piece: *const u8,
    len: usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let merger = &mut merger
                .as_mut()
                .ok_or_else(|| broken("a null merger"))?
                .merger;
            merger.take(slice(piece, len)?)
        })
    }
}

/// The footer of a copy, as `TessParquetFooter`: its bytes, valid until
/// the merger is freed, where they go, and what the file holds.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CFooter {
    /// The page indexes, the footer, its length and the mark `PAR1`.
    pub bytes: *const u8,
    /// Their count.
    pub len: usize,
    /// The file's offset they go at.
    pub at: u64,
    /// The rows of the file.
    pub rows: u64,
    /// Its groups of rows.
    pub groups: u64,
    /// The pieces of tails the merger took.
    pub pieces: u64,
}

/// Makes the file's footer, as [`Merger::finish`] says, and gives it in
/// `out`.
///
/// # Safety
///
/// `merger` must be live; `out` must be writable; `status` as [`guard`]
/// says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_merger_finish(
    merger: *mut MergerHandle,
    out: *mut CFooter,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let handle = merger.as_mut().ok_or_else(|| broken("a null merger"))?;
            let footer = handle.footer.insert(handle.merger.finish()?);
            put(
                out,
                CFooter {
                    bytes: footer.bytes.as_ptr(),
                    len: footer.bytes.len(),
                    at: footer.at,
                    rows: footer.rows,
                    groups: footer.groups as u64,
                    pieces: footer.pieces,
                },
            )
        })
    }
}

/// Frees a merger of [`tess_parquet_merger_new`], finished or not.
///
/// # Safety
///
/// `merger` must be null or a merger not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_merger_free(merger: *mut MergerHandle) {
    if !merger.is_null() {
        // SAFETY: a merger of `tess_parquet_merger_new`, freed once.
        drop(unsafe { Box::from_raw(merger) });
    }
}

/// The bytes of the shared piece of a copy whose temporary file's path
/// has `path_len` bytes, or 0 where they pass a `usize`.
#[unsafe(no_mangle)]
pub extern "C" fn tess_parquet_shared_size(path_len: usize) -> usize {
    Shared::size(path_len).unwrap_or(0)
}

/// The shared piece of `size` bytes at `piece`.
///
/// # Safety
///
/// `piece` must point to `size` bytes, or be null.
unsafe fn shared_piece<'a>(piece: *const u8, size: usize) -> Result<(&'a Shared, &'a [u8])> {
    if piece.is_null() || !piece.cast::<Shared>().is_aligned() {
        return Err(broken("a shared piece not aligned to 8 bytes"));
    }
    let head = size_of::<Shared>();
    if size < head + 1 {
        return Err(broken("a shared piece too short"));
    }
    // SAFETY: as the function's contract says; the head is aligned.
    unsafe {
        let path = std::slice::from_raw_parts(piece.add(head), size - head);
        Ok((&*piece.cast::<Shared>(), path))
    }
}

/// Fills the shared piece of `size` bytes at `piece` for the temporary
/// file of `device` and `inode` at the `path_len` bytes of `path`, its
/// counter at the file's byte 4.
///
/// # Safety
///
/// `piece` must point to `size` writable bytes that no other process
/// reads yet; `path` to `path_len` readable bytes; `status` as [`guard`]
/// says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_shared_init(
    piece: *mut u8,
    size: usize,
    device: u64,
    inode: u64,
    path: *const c_char,
    path_len: usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let path = bytes(path, path_len)?;
            if Shared::size(path_len) != Some(size) {
                return Err(broken("a shared piece of another size"));
            }
            if piece.is_null() || !piece.cast::<Shared>().is_aligned() {
                return Err(broken("a shared piece not aligned to 8 bytes"));
            }
            piece
                .cast::<Shared>()
                .write(Shared::new(device, inode, path_len as u64));
            let place = piece.add(size_of::<Shared>());
            std::ptr::copy_nonoverlapping(path.as_ptr(), place, path_len);
            place.add(path_len).write(0);
            Ok(())
        })
    }
}

/// Gives the temporary file that the shared piece at `piece` names: its
/// device, its inode and its path, ended by a zero byte. The piece's size
/// comes from the length of the path in its head, since a worker that
/// finds the piece in the `Gather`'s shared memory does not know it.
///
/// # Safety
///
/// `piece` must point to a whole piece that [`tess_parquet_shared_init`]
/// filled; the outputs must be writable; `status` as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_shared_file(
    piece: *const u8,
    device: *mut u64,
    inode: *mut u64,
    path: *mut *const c_char,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let (head, _) = shared_piece(piece, size_of::<Shared>() + 1)?;
            let size = usize::try_from(head.path_len)
                .ok()
                .and_then(Shared::size)
                .ok_or_else(|| broken("a shared piece of a broken path"))?;
            let (shared, named) = shared_piece(piece, size)?;
            let len = named.len() - 1;
            if named[len] != 0 || named[..len].contains(&0) {
                return Err(broken("a shared piece of a broken path"));
            }
            put(device, shared.device)?;
            put(inode, shared.inode)?;
            put(path, named.as_ptr().cast::<c_char>())
        })
    }
}

/// Reserves a range of `len` bytes of the file in the shared piece at
/// `piece`, and gives its first byte in `start`, as [`Shared::reserve`]
/// says: `54000` past the format's largest offset.
///
/// # Safety
///
/// `piece` must point to a piece that [`tess_parquet_shared_init`]
/// filled, shared by the processes of one copy; `start` must be
/// writable; `status` as [`guard`] says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_shared_reserve(
    piece: *const u8,
    len: u64,
    start: *mut u64,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let (shared, _) = shared_piece(piece, size_of::<Shared>() + 1)?;
            put(start, shared.reserve(len)?)
        })
    }
}
