//! The C entry points of the reading of a file's groups of rows,
//! `TessParquetGroup`: a [`GroupReader`] behind a handle.

use super::{BytesOut, ColumnHandle, FileHandle, HoldHandle, Status, broken, guard, put, words};
use crate::error::Result;
use crate::group::{BytesRows, GroupReader, Places, Rows};

/// The reading of a file's groups of rows, as `TessParquetGroup`.
pub struct GroupHandle(pub(super) GroupReader);

/// The rows a call asks of a window, as `TessParquetRows`.
#[repr(C)]
pub struct CRows {
    /// The window's first row in the group.
    pub window: u64,
    /// The window's rows.
    pub len: usize,
    /// The places of the rows in the window, `n` of them; null for a run.
    pub places: *const u16,
    /// For a run, the place of its first row.
    pub first: usize,
    /// The rows asked.
    pub n: usize,
    /// A bit for each row asked, set for the rows to make.
    pub need: *const u64,
    /// The words of `need`.
    pub need_words: usize,
}

/// Runs `body` over the group at `group`, writing its error or a caught
/// panic into `status`, as [`guard`] does with `decoding`; a failure, a
/// panic too, leaves the group aimed at no group.
///
/// # Safety
///
/// `group` must be null or a live group; `status` as [`guard`] says.
unsafe fn over(
    group: *mut GroupHandle,
    status: *mut Status,
    decoding: bool,
    body: impl FnOnce(&mut GroupReader) -> Result<()>,
) -> bool {
    // SAFETY: the caller gives null or a live group, which this call alone
    // uses while it runs.
    let Some(handle) = (unsafe { group.as_mut() }) else {
        // SAFETY: as the function's contract says.
        return unsafe { guard(status, false, || Err(broken("a null group"))) };
    };
    // SAFETY: as the function's contract says.
    let done = unsafe { guard(status, decoding, || body(&mut handle.0)) };
    if !done {
        handle.0.fail();
    }
    done
}

/// The rows `rows` names.
///
/// # Safety
///
/// `rows` must be null or point to a `CRows` whose `places`, where not
/// null, points to `n` readable places, and whose `need` points to
/// `need_words` readable words.
unsafe fn rows_of<'a>(rows: *const CRows) -> Result<Rows<'a>> {
    // SAFETY: the caller gives null or a readable structure.
    let rows = unsafe { rows.as_ref() }.ok_or_else(|| broken("null rows"))?;
    let places = if rows.places.is_null() {
        Places::Run {
            first: rows.first,
            n: rows.n,
        }
    } else {
        // SAFETY: the caller gives `n` readable places.
        Places::Each(unsafe { std::slice::from_raw_parts(rows.places, rows.n) })
    };
    Ok(Rows {
        window: usize::try_from(rows.window).map_err(|_| broken("a window past the group"))?,
        len: rows.len,
        places,
        // SAFETY: the caller gives `need_words` readable words.
        need: unsafe { words(rows.need, rows.need_words) }?,
    })
}

/// # Safety
///
/// `ptr` must be null with `len` 0, or point to `len` writable entries
/// the caller initialized.
unsafe fn slice_mut<'a, T>(ptr: *mut T, len: usize) -> Result<&'a mut [T]> {
    if ptr.is_null() {
        return if len == 0 {
            Ok(&mut [])
        } else {
            Err(broken("a null pointer with a length"))
        };
    }
    // SAFETY: the caller gives `len` writable, initialized entries.
    Ok(unsafe { std::slice::from_raw_parts_mut(ptr, len) })
}

/// Makes the reading of the groups of `file` for the `ncolumns` columns
/// at `columns`, by their places in the array; a window holds at most
/// `window_rows` rows.
///
/// # Safety
///
/// `file` must be live; `columns` must point to `ncolumns` live columns of
/// the file; `out` must point to a writable pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group(
    file: *const FileHandle,
    columns: *const *const ColumnHandle,
    ncolumns: usize,
    window_rows: usize,
    out: *mut *mut GroupHandle,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        guard(status, false, || {
            let file = &file.as_ref().ok_or_else(|| broken("a null file"))?.0;
            let handles = if ncolumns == 0 {
                &[][..]
            } else if columns.is_null() {
                return Err(broken("a null pointer with a length"));
            } else {
                std::slice::from_raw_parts(columns, ncolumns)
            };
            let mapped = handles
                .iter()
                .map(|c| {
                    c.as_ref()
                        .map(|c| c.0.clone())
                        .ok_or_else(|| broken("a null column"))
                })
                .collect::<Result<Vec<_>>>()?;
            if out.is_null() {
                return Err(broken("a null output"));
            }
            let group = GroupReader::new(file, &mapped, window_rows)?;
            put(out, Box::into_raw(Box::new(GroupHandle(group))))
        })
    }
}

/// Frees a group of [`tess_parquet_group`], its readers and windows.
///
/// # Safety
///
/// `group` must be null or a group not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_free(group: *mut GroupHandle) {
    if !group.is_null() {
        // SAFETY: a group of `tess_parquet_group`, freed once.
        drop(unsafe { Box::from_raw(group) });
    }
}

/// Aims `group` at the file's group `number`, to read the rows of the
/// selection of `selection_words` words, copied, or every row where it is
/// null, as [`GroupReader::start`] does.
///
/// # Safety
///
/// `group` must be live; `selection` null or pointing to
/// `selection_words` readable words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_start(
    group: *mut GroupHandle,
    number: usize,
    selection: *const u64,
    selection_words: usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        over(group, status, false, |g| {
            let selection = if selection.is_null() {
                None
            } else {
                Some(words(selection, selection_words)?)
            };
            g.start(number, selection)
        })
    }
}

/// Makes the rows `rows` asks of `column` into `Datum` words, as
/// [`GroupReader::values`] does, and writes into `read` whether it read a
/// window.
///
/// # Safety
///
/// `group` must be live; `rows` as [`rows_of`] says; `values` and `isnull`
/// must point to `len` writable entries each, initialized; `read` must be
/// writable; no two of them may overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_values(
    group: *mut GroupHandle,
    column: usize,
    rows: *const CRows,
    values: *mut u64,
    isnull: *mut bool,
    len: usize,
    read: *mut bool,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        over(group, status, true, |g| {
            let rows = rows_of(rows)?;
            let values = slice_mut(values, len)?;
            let isnull = slice_mut(isnull, len)?;
            if read.is_null() {
                return Err(broken("a null output"));
            }
            let did = g.values(column, &rows, values, isnull)?;
            put(read, did)
        })
    }
}

/// Checks the text of the rows `rows` asks of `column`, as
/// [`GroupReader::text_size`] does, and writes the bytes of the arena it
/// needs into `bytes` and whether it read a window into `read`.
///
/// # Safety
///
/// As [`tess_parquet_group_values`] says, `isnull` of `len` entries;
/// `bytes` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_text_size(
    group: *mut GroupHandle,
    column: usize,
    rows: *const CRows,
    isnull: *mut bool,
    len: usize,
    bytes: *mut usize,
    read: *mut bool,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        over(group, status, true, |g| {
            let rows = rows_of(rows)?;
            let isnull = slice_mut(isnull, len)?;
            if bytes.is_null() || read.is_null() {
                return Err(broken("a null output"));
            }
            let (size, did) = g.text_size(column, &rows, isnull)?;
            put(bytes, size)?;
            put(read, did)
        })
    }
}

/// Writes the text [`tess_parquet_group_text_size`] sized for `column`
/// into `arena` and the values' `Datum` words into `values`, as
/// [`GroupReader::text`] does.
///
/// # Safety
///
/// `group` must be live; `arena` must point to `arena_len` writable bytes
/// and `values` to `len` writable words, initialized, not overlapping.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_text(
    group: *mut GroupHandle,
    column: usize,
    arena: *mut u8,
    arena_len: usize,
    values: *mut u64,
    len: usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        over(group, status, false, |g| {
            let values = slice_mut(values, len)?;
            g.text(column, arena, arena_len, values)
        })
    }
}

/// Gives the rows `rows` asks of `column` in the bytes form, as
/// [`GroupReader::bytes`] does: into `isnull` and `out`'s arrays, of
/// `out`'s `len` entries, and its `nvalues` and `number`; into `hold`, a
/// new reference to the window's array that keeps the bytes where they
/// are until [`super::tess_parquet_hold_free`] frees it, or null where no
/// row is needed; into `read`, whether it read a window. On a failure no
/// output is written and no reference is made.
///
/// # Safety
///
/// `group` must be live; `rows` as [`rows_of`] says; `out` must point to a
/// `BytesOut` whose arrays and `len` the caller set, its three arrays and
/// `isnull` pointing to `len` writable entries each that the caller
/// initialized; its `nvalues` and `number` may be uninitialized; `hold`
/// and `read` must be writable; none of them may overlap another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_bytes(
    group: *mut GroupHandle,
    column: usize,
    rows: *const CRows,
    isnull: *mut bool,
    out: *mut BytesOut,
    hold: *mut *mut HoldHandle,
    read: *mut bool,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe {
        over(group, status, true, |g| {
            let rows = rows_of(rows)?;
            if out.is_null() || hold.is_null() || read.is_null() {
                return Err(broken("a null output"));
            }
            // The fields the caller set, read without a reference to the
            // structure, whose outputs may be uninitialized.
            let len = std::ptr::addr_of!((*out).len).read();
            let given = g.bytes(
                column,
                &rows,
                BytesRows {
                    isnull: slice_mut(isnull, len)?,
                    data: slice_mut(std::ptr::addr_of!((*out).data).read(), len)?,
                    lengths: slice_mut(std::ptr::addr_of!((*out).lengths).read(), len)?,
                    indexes: slice_mut(std::ptr::addr_of!((*out).indexes).read(), len)?,
                },
            )?;
            std::ptr::addr_of_mut!((*out).nvalues).write(given.nvalues);
            std::ptr::addr_of_mut!((*out).number).write(given.number);
            put(read, given.read)?;
            let reference = match given.array {
                Some(array) => Box::into_raw(Box::new(HoldHandle::new(array))),
                None => std::ptr::null_mut(),
            };
            put(hold, reference)
        })
    }
}

/// Forgets the window `column` holds, so that its next ask reads it again,
/// for the suites.
///
/// # Safety
///
/// `group` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_parquet_group_test_forget(
    group: *mut GroupHandle,
    column: usize,
    status: *mut Status,
) -> bool {
    // SAFETY: as the function's contract says.
    unsafe { over(group, status, false, |g| g.forget(column)) }
}

#[cfg(test)]
pub(super) mod tests;
