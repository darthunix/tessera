//! The reading of the groups of rows of a file, one group at a time:
//! [`GroupReader`].
//!
//! The caller aims the reader at a group with the rows to read, and asks
//! it, a column and a window at a time, for some rows of a window in an
//! order of its own. The reader decides the rest: which of its readers
//! of a column reads the window, forward, anew after a gap or behind,
//! which rows a read holds, and where the rows asked lie among them. It
//! writes the rows' values in the order asked.

use std::ops::Range;
use std::sync::Arc;

use arrow_array::{Array, ArrayRef};

use datum_arrow::mask_words;

use crate::column::MappedColumn;
use crate::error::{DATA_CORRUPTED, Error, INTERNAL_ERROR, PROGRAM_LIMIT_EXCEEDED, Result};
use crate::file::ParquetFile;
use crate::reader::{ColumnReader, Window};
use crate::values::Making;

/// The rows of a window that a call asks, in the order the caller wants
/// their values: the `i`-th row asked is at the place `places.at(i)` of
/// the window, and its values go to the `i`-th entry of each output.
#[derive(Clone, Copy, Debug)]
pub struct Rows<'a> {
    /// The window's first row in the group.
    pub window: usize,
    /// The window's rows, at most the reader's window.
    pub len: usize,
    /// The places in the window of the rows asked.
    pub places: Places<'a>,
    /// A bit for each row asked, set for the rows whose values to make;
    /// the outputs of the others are left as they were. At least as many
    /// words as the rows asked need.
    pub need: &'a [u64],
}

/// The places in a window of the rows a call asks.
#[derive(Clone, Copy, Debug)]
pub enum Places<'a> {
    /// `n` rows that follow each other in the window from the place
    /// `first`.
    Run {
        /// The place of the first row.
        first: usize,
        /// The count of rows.
        n: usize,
    },
    /// A place for each row.
    Each(&'a [u16]),
}

impl Places<'_> {
    /// The count of rows asked.
    pub fn len(&self) -> usize {
        match self {
            Places::Run { n, .. } => *n,
            Places::Each(places) => places.len(),
        }
    }

    /// Whether no row is asked.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The bytes form of the rows asked: of each row, in the order asked,
/// whether it is `NULL`, the place of its bytes in a window's buffers,
/// their count, and its index in the window's dictionary, 0 where the
/// window has none. A `NULL` row gets a null place, 0 bytes and the index
/// 0.
pub struct BytesRows<'o> {
    /// A flag a row.
    pub isnull: &'o mut [bool],
    /// A place a row.
    pub data: &'o mut [*const u8],
    /// A count of bytes a row.
    pub lengths: &'o mut [u32],
    /// An index a row.
    pub indexes: &'o mut [i32],
}

/// What a call of the bytes form gives besides the rows.
#[derive(Debug)]
pub struct BytesGiven {
    /// The window's count of dictionary values, 0 for a plain window.
    pub nvalues: u32,
    /// The column's number of the window's array of dictionary values, 1
    /// first in each group and anew for each other array of the column; 0
    /// for a plain window.
    pub number: u64,
    /// The window's array, whose buffers the places point into: they stay
    /// where they are as long as a reference to it lives. `None` where no
    /// row was needed, and so no window asked.
    pub array: Option<ArrayRef>,
    /// Whether the call read a window.
    pub read: bool,
}

/// The reading of the groups of rows of one file, a group at a time.
///
/// Made with the file and the columns it may read, by the numbers the
/// calls name them by; [`GroupReader::start`] aims it at a group with the
/// rows to read. Each column gets its reader at its first ask in a group,
/// and keeps, across the groups, the arrays of a window that its values
/// are made in.
pub struct GroupReader {
    file: ParquetFile,
    columns: Vec<MappedColumn>,
    window_rows: usize,
    aimed: Option<Aimed>,
    slots: Vec<Slot>,
}

/// The group a reader is aimed at.
struct Aimed {
    group: usize,
    rows: usize,
    /// A bit for each row of the group, set for the rows to read: the
    /// selection given, copied, or every row, made at the first reader.
    selection: Option<Arc<[u64]>>,
}

/// What the reader keeps of a column.
struct Slot {
    /// The column's reader of the group, made at its first ask.
    reader: Option<ColumnReader>,
    /// The window it read last.
    held: Option<Held>,
    making: Making,
    /// The arrays of a window, made at the column's first ask.
    work: Option<Work>,
    /// Those of the bytes form, made at its first ask of the form.
    bytes: Option<BytesWork>,
    /// The rows the text sized last was asked for, a place among the rows
    /// held each: what [`GroupReader::text`] writes.
    sized: Option<usize>,
}

/// A window a column's reader read.
struct Held {
    start: usize,
    window: Window,
    /// Of each word of the window's mask of rows held, the rows held
    /// before it: a row's place among them costs one count of bits.
    before: Vec<u32>,
}

/// A column's arrays of a window, by the places of the rows held.
struct Work {
    values: Vec<u64>,
    nulls: Vec<u64>,
    /// The rows needed, a mask over the window's rows.
    wanted: Vec<u64>,
    /// The words of `wanted` the last ask may have set: it is zero in the
    /// others, so that an ask clears no more words than a batch takes.
    wanted_set: Range<usize>,
    /// The rows asked, a mask over the rows held.
    asked: Vec<u64>,
    /// The words of `asked` the last ask may have set, as `wanted_set`.
    asked_set: Range<usize>,
    /// Of each row asked, its place among the rows held, or [`SKIP`];
    /// empty for dense rows until [`Work::fill_order`] makes it.
    order: Vec<u32>,
    /// The place of the first row asked where the rows asked are all made
    /// and follow each other among the rows held.
    dense: Option<usize>,
}

impl Work {
    /// Makes the order of `n` dense rows, which an ask leaves empty, for
    /// an error, which names the row that failed by its place among the
    /// rows asked: dense rows are made by their places without it.
    fn fill_order(&mut self, n: usize) {
        if let Some(first) = self.dense
            && self.order.is_empty()
        {
            self.order.extend((first..first + n).map(|p| p as u32));
        }
    }
}

/// A column's arrays of the bytes form of a window.
struct BytesWork {
    data: Vec<*const u8>,
    lengths: Vec<u32>,
    indexes: Vec<i32>,
}

/// The place in [`Work::order`] of a row whose values are not made.
const SKIP: u32 = u32::MAX;

/// Calls `null` with the index, among the `n` rows held from the place
/// `first`, of each row that `nulls`, a mask of the rows held, sets: a
/// word of the mask at a time, so that rows with no `NULL` cost nothing
/// each.
#[inline(always)]
fn each_null(nulls: &[u64], first: usize, n: usize, mut null: impl FnMut(usize)) {
    let end = first + n;
    let mut p = first;
    while p < end {
        let stop = ((p / 64 + 1) * 64).min(end);
        let span = stop - p;
        let low = if span == 64 {
            u64::MAX
        } else {
            (1u64 << span) - 1
        };
        let mut bits = nulls[p / 64] >> (p % 64) & low;
        while bits != 0 {
            null(p - first + bits.trailing_zeros() as usize);
            bits &= bits - 1;
        }
        p = stop;
    }
}

/// The most rows of a window.
const MAX_WINDOW: usize = 64 * 64;

/// The most rows of a group read with no selection given: those whose
/// mask, a bit a row, fits in one allocation of PostgreSQL's, a GiB less a
/// byte, as a selection a caller in PostgreSQL gives does.
pub const MAX_GROUP_ROWS: u64 = (0x3fff_ffff / 8) * 64;

impl GroupReader {
    /// A reader of the groups of `file`, for the columns `columns`, mapped
    /// in it, by their places in the slice; a window holds at most
    /// `window_rows` rows.
    ///
    /// # Errors
    ///
    /// `XX000` for windows of no rows or of more than 4096.
    pub fn new(file: &ParquetFile, columns: &[MappedColumn], window_rows: usize) -> Result<Self> {
        if window_rows == 0 || window_rows > MAX_WINDOW {
            return Err(broken(
                "windows of no rows, or past the most a reader takes",
            ));
        }
        Ok(GroupReader {
            file: file.clone(),
            columns: columns.to_vec(),
            window_rows,
            aimed: None,
            slots: columns
                .iter()
                .map(|_| Slot {
                    reader: None,
                    held: None,
                    making: Making::new(),
                    work: None,
                    bytes: None,
                    sized: None,
                })
                .collect(),
        })
    }

    /// Aims the reader at the group `group`, to read the rows `selection`
    /// holds, a bit for each row of the group, copied; every row where it
    /// is `None`. What it read of the group before is dropped.
    ///
    /// A call that fails leaves the reader aimed at no group: any call but
    /// this one fails then, with `XX000`, until it is aimed again.
    ///
    /// # Errors
    ///
    /// `XX000` for a group past the file's, or a selection of fewer words
    /// than the group's rows need.
    pub fn start(&mut self, group: usize, selection: Option<&[u64]>) -> Result<()> {
        self.aimed = None;
        for slot in &mut self.slots {
            slot.reader = None;
            slot.held = None;
            slot.sized = None;
            slot.making.reset();
        }
        let rows = self
            .file
            .group_rows(group)
            .and_then(|r| usize::try_from(r).ok())
            .ok_or_else(|| broken("a group of rows past the file's"))?;
        let selection = match selection {
            Some(given) => Some(
                given
                    .get(..mask_words(rows))
                    .ok_or_else(|| broken("a selection shorter than its group"))?
                    .into(),
            ),
            None => None,
        };
        self.aimed = Some(Aimed {
            group,
            rows,
            selection,
        });
        Ok(())
    }

    /// What the column `column` keeps of the values it made, for the tests
    /// of the C entries.
    #[cfg(test)]
    pub(crate) fn making(&mut self, column: usize) -> &mut Making {
        &mut self.slots[column].making
    }

    /// Leaves the reader aimed at no group, as a call that failed does:
    /// for the C entries, after a panic they caught.
    pub(crate) fn fail(&mut self) {
        self.aimed = None;
    }

    /// Leaves the reader aimed at no group where `result` failed.
    fn failed<T>(&mut self, result: Result<T>) -> Result<T> {
        if result.is_err() {
            self.aimed = None;
        }
        result
    }

    /// Makes the rows `rows` asks of the column `column` into `Datum`
    /// words: of each row whose bit `need` sets, its word into `values`
    /// and whether it is `NULL` into `isnull`, a word of 0 for a `NULL`
    /// row; as the column's read plan converts it. Gives whether the call
    /// read a window.
    ///
    /// # Errors
    ///
    /// As [`ColumnReader::read`] and the plan's read say; `XX001` for a
    /// window that holds fewer rows than it selects; `XX000` for a reader
    /// not aimed at a group, a column it was not made with, rows past the
    /// window or the selection, or outputs shorter than the rows asked;
    /// `54000` for a group of more than [`MAX_GROUP_ROWS`] rows read with
    /// no selection given, at its first read. The row of a value that
    /// failed is its place among the rows asked.
    pub fn values(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        values: &mut [u64],
        isnull: &mut [bool],
    ) -> Result<bool> {
        let result = self.make_values(column, rows, values, isnull);
        self.failed(result)
    }

    fn make_values(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        values: &mut [u64],
        isnull: &mut [bool],
    ) -> Result<bool> {
        let n = rows.places.len();
        if values.len() < n || isnull.len() < n {
            return Err(broken("outputs shorter than the rows asked"));
        }
        let Some(read) = self.ask(column, rows)? else {
            return Ok(false);
        };
        let slot = &mut self.slots[column];
        let (Some(reader), Some(held), Some(work)) = (&slot.reader, &slot.held, &mut slot.work)
        else {
            return Err(broken("a column without its window"));
        };
        let (count, words) = held_size(held);
        let made = slot.making.values(
            reader,
            &held.window,
            &work.asked[..words],
            &mut work.values[..count.max(1)],
            &mut work.nulls[..words],
        );
        if let Err(error) = made {
            work.fill_order(n);
            return Err(among_asked(error, &work.order));
        }
        if let Some(first) = work.dense {
            // The dense case: rows that follow each other, all asked,
            // copied whole, then a NULL row's word set to 0.
            values[..n].copy_from_slice(&work.values[first..first + n]);
            isnull[..n].fill(false);
            each_null(&work.nulls, first, n, |i| {
                isnull[i] = true;
                values[i] = 0;
            });
            return Ok(read);
        }
        for (i, &place) in work.order.iter().enumerate() {
            if place == SKIP {
                continue;
            }
            let p = place as usize;
            let null = work.nulls[p / 64] >> (p % 64) & 1 == 1;
            isnull[i] = null;
            values[i] = if null { 0 } else { work.values[p] };
        }
        Ok(read)
    }

    /// Checks the text of the rows `rows` asks of the column `column`, as
    /// its read plan says, and writes of each row whose bit `need` sets
    /// whether it is `NULL` into `isnull`; gives the bytes of an arena the
    /// rows' values need, for [`GroupReader::text`], and whether the call
    /// read a window. Any other call on the column, or a failure, drops
    /// what it sized.
    ///
    /// # Errors
    ///
    /// As [`GroupReader::values`] says; the plan's checks of text
    /// (`22021`, `22001`, `54000`) at the first row that fails.
    pub fn text_size(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        isnull: &mut [bool],
    ) -> Result<(usize, bool)> {
        let result = self.size_text(column, rows, isnull);
        self.failed(result)
    }

    fn size_text(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        isnull: &mut [bool],
    ) -> Result<(usize, bool)> {
        let n = rows.places.len();
        if isnull.len() < n {
            return Err(broken("outputs shorter than the rows asked"));
        }
        let Some(read) = self.ask(column, rows)? else {
            let slot = &mut self.slots[column];
            slot.sized = Some(0);
            if let Some(work) = &mut slot.work {
                work.order.clear();
            }
            return Ok((0, false));
        };
        let slot = &mut self.slots[column];
        let (Some(reader), Some(held), Some(work)) = (&slot.reader, &slot.held, &mut slot.work)
        else {
            return Err(broken("a column without its window"));
        };
        let (_, words) = held_size(held);
        let sized = slot.making.text_size(
            reader,
            &held.window,
            &work.asked[..words],
            &mut work.nulls[..words],
        );
        let bytes = match sized {
            Ok(bytes) => bytes,
            Err(error) => {
                work.fill_order(n);
                return Err(among_asked(error, &work.order));
            }
        };
        if let Some(first) = work.dense {
            isnull[..n].fill(false);
            each_null(&work.nulls, first, n, |i| isnull[i] = true);
        } else {
            for (i, &place) in work.order.iter().enumerate() {
                if place == SKIP {
                    continue;
                }
                let p = place as usize;
                isnull[i] = work.nulls[p / 64] >> (p % 64) & 1 == 1;
            }
        }
        slot.sized = Some(n);
        Ok((bytes, read))
    }

    /// Writes the text [`GroupReader::text_size`] sized last for the
    /// column `column` into `arena`, of `arena_len` bytes aligned to 4,
    /// each value a `text` with its header (one byte for a value of up to
    /// 126 bytes, four aligned bytes otherwise, little-endian), and of each
    /// row sized, in the order asked, its `Datum`, the value's address,
    /// into `values`, 0 for a `NULL` row.
    ///
    /// # Errors
    ///
    /// `XX000` for no text sized, an arena shorter than the size or not
    /// aligned, or values shorter than the rows sized.
    ///
    /// # Safety
    ///
    /// `arena` must point to `arena_len` writable bytes that `values` does
    /// not overlap.
    pub unsafe fn text(
        &mut self,
        column: usize,
        arena: *mut u8,
        arena_len: usize,
        values: &mut [u64],
    ) -> Result<()> {
        // SAFETY: as the function's contract says.
        let result = unsafe { self.write_text(column, arena, arena_len, values) };
        self.failed(result)
    }

    /// As [`GroupReader::text`].
    ///
    /// # Safety
    ///
    /// As [`GroupReader::text`].
    unsafe fn write_text(
        &mut self,
        column: usize,
        arena: *mut u8,
        arena_len: usize,
        values: &mut [u64],
    ) -> Result<()> {
        if self.aimed.is_none() {
            return Err(broken("a reader aimed at no group"));
        }
        let slot = self
            .slots
            .get_mut(column)
            .ok_or_else(|| broken("a column the reader was not made with"))?;
        let n = slot
            .sized
            .ok_or_else(|| broken("no text sized for the window held"))?;
        if values.len() < n {
            return Err(broken("outputs shorter than the rows asked"));
        }
        let Some(work) = &mut slot.work else {
            // Rows asked with no value to make: nothing was sized.
            return Ok(());
        };
        // No row needed: nothing was sized.
        if work.order.is_empty() && work.dense.is_none() {
            return Ok(());
        }
        let count = slot.held.as_ref().map_or(0, |held| held.window.array.len());
        // SAFETY: the window the text was sized for is held, since a read
        // or any other call on the column drops the sized text; the caller
        // gives the arena.
        unsafe {
            slot.making
                .text(arena, arena_len, &mut work.values[..count.max(1)])?;
        }
        if let Some(first) = work.dense {
            values[..n].copy_from_slice(&work.values[first..first + n]);
            each_null(&work.nulls, first, n, |i| values[i] = 0);
            return Ok(());
        }
        for (i, &place) in work.order.iter().enumerate() {
            if place == SKIP {
                continue;
            }
            let p = place as usize;
            let null = work.nulls[p / 64] >> (p % 64) & 1 == 1;
            values[i] = if null { 0 } else { work.values[p] };
        }
        Ok(())
    }

    /// Gives the rows `rows` asks of the column `column` in the bytes
    /// form, as the column's read plan checks them (`22021`, `22001`,
    /// `54000` at the first row that fails, and no row not asked): of each
    /// row whose bit `need` sets, into `out`. On a failure no output is
    /// written. Where no row is needed, nothing is read or written.
    ///
    /// # Errors
    ///
    /// As [`GroupReader::text_size`] says.
    pub fn bytes(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        out: BytesRows<'_>,
    ) -> Result<BytesGiven> {
        let result = self.make_bytes(column, rows, out);
        self.failed(result)
    }

    fn make_bytes(
        &mut self,
        column: usize,
        rows: &Rows<'_>,
        out: BytesRows<'_>,
    ) -> Result<BytesGiven> {
        let n = rows.places.len();
        if out.isnull.len() < n
            || out.data.len() < n
            || out.lengths.len() < n
            || out.indexes.len() < n
        {
            return Err(broken("outputs shorter than the rows asked"));
        }
        let Some(read) = self.ask(column, rows)? else {
            return Ok(BytesGiven {
                nvalues: 0,
                number: 0,
                array: None,
                read: false,
            });
        };
        let window_rows = self.window_rows;
        let slot = &mut self.slots[column];
        let bytes = slot.bytes.get_or_insert_with(|| BytesWork {
            data: vec![std::ptr::null(); window_rows],
            lengths: vec![0; window_rows],
            indexes: vec![0; window_rows],
        });
        let (Some(reader), Some(held), Some(work)) = (&slot.reader, &slot.held, &mut slot.work)
        else {
            return Err(broken("a column without its window"));
        };
        let (count, words) = held_size(held);
        let made = slot.making.bytes(
            reader,
            &held.window,
            &work.asked[..words],
            &mut work.nulls[..words],
            &mut bytes.data[..count],
            &mut bytes.lengths[..count],
            Some(&mut bytes.indexes[..count]),
        );
        let (nvalues, number) = match made {
            Ok(made) => made,
            Err(error) => {
                work.fill_order(n);
                return Err(among_asked(error, &work.order));
            }
        };
        if let Some(first) = work.dense {
            // Dense rows: their entries copied whole, every one made, then
            // a NULL row's cleared.
            let end = first + n;
            out.data[..n].copy_from_slice(&bytes.data[first..end]);
            out.lengths[..n].copy_from_slice(&bytes.lengths[first..end]);
            if number != 0 {
                out.indexes[..n].copy_from_slice(&bytes.indexes[first..end]);
            } else {
                out.indexes[..n].fill(0);
            }
            out.isnull[..n].fill(false);
            each_null(&work.nulls, first, n, |i| {
                out.isnull[i] = true;
                out.data[i] = std::ptr::null();
                out.lengths[i] = 0;
                out.indexes[i] = 0;
            });
            return Ok(BytesGiven {
                nvalues,
                number,
                array: Some(Arc::clone(&held.window.array)),
                read,
            });
        }
        for (i, &place) in work.order.iter().enumerate() {
            if place == SKIP {
                continue;
            }
            let p = place as usize;
            let null = work.nulls[p / 64] >> (p % 64) & 1 == 1;
            out.isnull[i] = null;
            if null {
                out.data[i] = std::ptr::null();
                out.lengths[i] = 0;
                out.indexes[i] = 0;
            } else {
                out.data[i] = bytes.data[p];
                out.lengths[i] = bytes.lengths[p];
                out.indexes[i] = if number != 0 { bytes.indexes[p] } else { 0 };
            }
        }
        Ok(BytesGiven {
            nvalues,
            number,
            array: Some(Arc::clone(&held.window.array)),
            read,
        })
    }

    /// Forgets the window the column `column` holds, so that its next ask
    /// reads the window again, behind its reader where the reader went
    /// past it: for the tests, which replace so the arrays an earlier
    /// ask's bytes point into.
    ///
    /// # Errors
    ///
    /// `XX000` for a reader aimed at no group, or a column it was not made
    /// with.
    pub fn forget(&mut self, column: usize) -> Result<()> {
        let result = self.forget_window(column);
        self.failed(result)
    }

    fn forget_window(&mut self, column: usize) -> Result<()> {
        if self.aimed.is_none() {
            return Err(broken("a reader aimed at no group"));
        }
        let slot = self
            .slots
            .get_mut(column)
            .ok_or_else(|| broken("a column the reader was not made with"))?;
        slot.held = None;
        slot.sized = None;
        slot.making.window_read();
        Ok(())
    }

    /// Makes the column's window hold the rows `rows` asks whose bit
    /// `need` sets, reading it where it does not, and writes their places
    /// among the rows held into the column's mask of rows asked and its
    /// order. `None` where no row is needed, which reads nothing; else
    /// whether it read a window.
    fn ask(&mut self, column: usize, rows: &Rows<'_>) -> Result<Option<bool>> {
        let aimed = self
            .aimed
            .as_mut()
            .ok_or_else(|| broken("a reader aimed at no group"))?;
        let mapped = self
            .columns
            .get(column)
            .ok_or_else(|| broken("a column the reader was not made with"))?;
        let slot = &mut self.slots[column];
        // Whatever else the call does, the text sized last is not its own.
        slot.sized = None;
        slot.making.text = None;
        let n = rows.places.len();
        // The window's bounds checked before a window held is reused, as a
        // read would check them.
        if rows.len > self.window_rows
            || rows
                .window
                .checked_add(rows.len)
                .is_none_or(|end| end > aimed.rows)
            || rows.need.len() < mask_words(n)
        {
            return Err(broken(
                "a window past the reader's or the group's, or a short mask of rows",
            ));
        }
        let window_words = mask_words(rows.len);
        if window_words > MAX_WINDOW / 64 {
            return Err(broken("a window past the reader's"));
        }
        let window_rows = self.window_rows;
        let work = slot.work.get_or_insert_with(|| Work {
            values: vec![0; window_rows],
            nulls: vec![0; mask_words(window_rows)],
            wanted: vec![0; mask_words(window_rows)],
            wanted_set: 0..0,
            asked: vec![0; mask_words(window_rows)],
            asked_set: 0..0,
            order: Vec::with_capacity(window_rows),
            dense: None,
        });
        work.order.clear();
        work.dense = None;
        // Until the rows are marked, any word of the window may be set.
        let set = std::mem::replace(&mut work.wanted_set, 0..window_words);
        work.wanted[set].fill(0);
        let wanted = &mut work.wanted[..window_words];
        // A run of rows all needed, a dense batch's, is set by words; other
        // rows a row at a time, their places in the window kept in the order
        // for the places among the rows held.
        let run = match rows.places {
            Places::Run { first, n } if all_set(rows.need, n) => Some(first),
            _ => None,
        };
        let marked = if let Some(first) = run {
            if n == 0 {
                return Ok(None);
            }
            if first.checked_add(n).is_none_or(|end| end > rows.len) {
                return Err(broken("a row asked past its window"));
            }
            set_bits(wanted, first, first + n);
            work.wanted_set = first / 64..(first + n - 1) / 64 + 1;
            None
        } else {
            let marked = match rows.places {
                // Past any window where it would overflow, and so refused.
                Places::Run { first, .. } => {
                    mark(rows, |i| first.saturating_add(i), wanted, &mut work.order)?
                }
                Places::Each(places) => {
                    mark(rows, |i| usize::from(places[i]), wanted, &mut work.order)?
                }
            };
            if marked.count == 0 {
                return Ok(None);
            }
            if marked.rising {
                work.wanted_set = marked.first / 64..marked.last / 64 + 1;
            }
            Some(marked)
        };
        let wanted = &work.wanted[..window_words];
        let set = work.wanted_set.clone();
        let held = match &slot.held {
            Some(held) => {
                held.start == rows.window
                    && held.window.rows.len() >= window_words
                    && wanted[set.clone()]
                        .iter()
                        .zip(&held.window.rows[set.clone()])
                        .all(|(want, have)| want & !have == 0)
            }
            None => false,
        };
        let read = !held;
        if read {
            // The counts before each word of the window given up are kept
            // for the next, as an allocation.
            let mut before = slot.held.take().map_or_else(Vec::new, |held| held.before);
            before.clear();
            slot.making.window_read();
            let reader = match &mut slot.reader {
                Some(reader) => reader,
                none => {
                    let selection = match &mut aimed.selection {
                        Some(selection) => Arc::clone(selection),
                        unmade => Arc::clone(unmade.insert(every_row(aimed.rows)?)),
                    };
                    none.insert(ColumnReader::new(
                        &self.file,
                        mapped,
                        aimed.group,
                        selection,
                        self.window_rows,
                    )?)
                }
            };
            let window = reader.read(rows.window, rows.len, wanted)?;
            // A read holds every row it selects of the window.
            let selected: usize = window.rows.iter().map(|w| w.count_ones() as usize).sum();
            if window.array.len() != selected {
                return Err(Error::new(
                    DATA_CORRUPTED,
                    "Parquet column holds fewer rows than its group",
                ));
            }
            // A place among the rows held is a row's own only for a row held.
            if set
                .clone()
                .any(|w| wanted[w] & !window.rows.get(w).copied().unwrap_or(0) != 0)
            {
                return Err(broken("a row asked that the selection does not hold"));
            }
            let mut sum = 0u32;
            for word in &window.rows {
                before.push(sum);
                sum += word.count_ones();
            }
            slot.held = Some(Held {
                start: rows.window,
                window,
                before,
            });
        }
        let Some(work) = &mut slot.work else {
            return Err(broken("a column without its work"));
        };
        let Some(held) = &slot.held else {
            return Err(broken("a column without its window"));
        };
        let (_, words) = held_size(held);
        // Until the places are found, any word of the rows held may be set.
        let set = std::mem::replace(&mut work.asked_set, 0..words);
        work.asked[set].fill(0);
        let place = |at: usize| place_of(held, at);
        if let Some(at) = run {
            // Every row of the run is held, so their places follow the
            // first's.
            let first = place(at);
            set_bits(&mut work.asked[..words], first, first + n);
            work.asked_set = first / 64..(first + n - 1) / 64 + 1;
            work.dense = Some(first);
            return Ok(Some(read));
        }
        let Some(marked) = marked else {
            return Err(broken("a run's rows not marked"));
        };
        // Rows needed that rise and are as many as the rows held from the
        // first of them to the last are those rows held, in order: their
        // places follow the first's, as a batch's of a selection read whole.
        let first = place(marked.first);
        if marked.rising && place(marked.last) - first + 1 == marked.count {
            set_bits(&mut work.asked[..words], first, first + marked.count);
            work.asked_set = first / 64..(first + marked.count - 1) / 64 + 1;
            if marked.count == n {
                // Dense: the order is made only where it is used.
                work.order.clear();
                work.dense = Some(first);
                return Ok(Some(read));
            }
            let mut p = first as u32;
            for at in &mut work.order {
                if *at != SKIP {
                    *at = p;
                    p += 1;
                }
            }
            return Ok(Some(read));
        }
        // The order holds each row's place in the window: its place among
        // the rows held now.
        for at in &mut work.order {
            if *at == SKIP {
                continue;
            }
            let p = place(*at as usize);
            work.asked[p / 64] |= 1 << (p % 64);
            *at = p as u32;
        }
        // Not dense: rows all asked that follow each other rise.
        Ok(Some(read))
    }
}

/// The mask of every row of a group of `rows` rows.
///
/// # Errors
///
/// `54000` for more than [`MAX_GROUP_ROWS`] rows.
fn every_row(rows: usize) -> Result<Arc<[u64]>> {
    if rows as u64 > MAX_GROUP_ROWS {
        return Err(Error::new(
            PROGRAM_LIMIT_EXCEEDED,
            format!(
                "a group of rows of a Parquet file holds {rows} rows, more than a scan selects"
            ),
        ));
    }
    Ok((0..mask_words(rows))
        .map(|w| match rows - w * 64 {
            64.. => u64::MAX,
            n => (1u64 << n) - 1,
        })
        .collect())
}

/// `error` with the row of the value that failed, a place among the rows
/// held, given as its place among the rows asked.
fn among_asked(error: Error, order: &[u32]) -> Error {
    match error
        .row()
        .and_then(|held| order.iter().position(|&p| p as usize == held))
    {
        Some(i) => error.at(i),
        None => error,
    }
}

/// The rows marked by [`mark`]: how many are needed, the places in the
/// window of the first and the last of them, and whether each needed
/// row's place is past the place of the needed row before it.
struct Marked {
    count: usize,
    first: usize,
    last: usize,
    rising: bool,
}

/// Marks in `wanted` the rows `rows` asks whose bit `need` sets, the place
/// in the window of the row `i` asked being `at(i)`, and pushes into
/// `order` each row's place, or [`SKIP`] for a row not needed: one loop
/// for each kind of places.
///
/// # Errors
///
/// `XX000` for a row past its window.
fn mark(
    rows: &Rows<'_>,
    at: impl Fn(usize) -> usize,
    wanted: &mut [u64],
    order: &mut Vec<u32>,
) -> Result<Marked> {
    let mut marked = Marked {
        count: 0,
        first: 0,
        last: 0,
        rising: true,
    };
    // The least place the next needed row may take and still rise.
    let mut next = 0;
    for i in 0..rows.places.len() {
        if rows.need[i / 64] >> (i % 64) & 1 == 0 {
            order.push(SKIP);
            continue;
        }
        let at = at(i);
        if at >= rows.len {
            return Err(broken("a row asked past its window"));
        }
        wanted[at / 64] |= 1 << (at % 64);
        order.push(at as u32);
        if marked.count == 0 {
            marked.first = at;
        }
        marked.last = at;
        marked.rising &= at >= next;
        next = at + 1;
        marked.count += 1;
    }
    Ok(marked)
}

/// Whether the first `n` bits of `mask`, of at least as many words as
/// they take, are all set.
#[inline(always)]
fn all_set(mask: &[u64], n: usize) -> bool {
    let full = n / 64;
    mask[..full].iter().all(|&w| w == u64::MAX)
        && (n.is_multiple_of(64) || mask[full] | u64::MAX << (n % 64) == u64::MAX)
}

/// Sets the bits `from..to` of `mask`.
#[inline(always)]
fn set_bits(mask: &mut [u64], from: usize, to: usize) {
    let mut at = from;
    while at < to {
        let (w, low) = (at / 64, at % 64);
        let high = (to - w * 64).min(64);
        mask[w] |= (u64::MAX >> (64 - (high - low))) << low;
        at = w * 64 + high;
    }
}

/// The place among the rows `held` holds of the window's row `at`, a row
/// held: the count of the rows held before it.
#[inline(always)]
fn place_of(held: &Held, at: usize) -> usize {
    held.before[at / 64] as usize
        + (held.window.rows[at / 64] & ((1u64 << (at % 64)) - 1)).count_ones() as usize
}

/// The rows a window holds and the words of a mask over them, one at
/// least.
fn held_size(held: &Held) -> (usize, usize) {
    let count = held.window.array.len();
    (count, mask_words(count).max(1))
}

fn broken(message: &str) -> Error {
    Error::new(INTERNAL_ERROR, message)
}

#[cfg(test)]
mod tests;
