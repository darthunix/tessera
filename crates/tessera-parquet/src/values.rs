//! The making of a column's values from the windows its reader read:
//! `Datum` words, `text` with its headers, and the bytes form, with what a
//! column keeps between two asks of a window, [`Making`].
//!
//! The entry points of [`crate::c`] give it the reader, the window held
//! and the rows asked, a mask over the rows the window holds, in their
//! order; it writes the rows' values in their places among those rows.

use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::{Array, ArrayRef};

use datum_arrow::{Failures, ReadOutput, mask_words};

use crate::bytes::{Slots, mark_nulls};
use crate::error::{Error, INTERNAL_ERROR, Result};
use crate::reader::{ColumnReader, Window, input_of};

/// What a column keeps of the values it made from its windows: the text
/// sized last, the dictionary numbered last and what the cheaper check of
/// text found of it and of the window, and the mask of `NULL` rows that
/// an ask reuses.
pub(crate) struct Making {
    /// The bytes of an arena that the text the last [`Making::text_size`]
    /// checked needs, for the window still held; none after a read or a
    /// check that failed. The places of that text in the window's own
    /// buffers are in `places`, a row each, `None` for a row not asked or
    /// `NULL`.
    pub(crate) text: Option<usize>,
    places: Vec<Option<(*const u8, usize)>>,
    /// The vectors of a sizing of text, kept empty between asks so that
    /// an ask allocates none: the slices of the rows, and those of a view
    /// array's buffers.
    slices: Vec<&'static [u8]>,
    buffers: Vec<&'static [u8]>,
    /// The dictionary values array [`Making::bytes`] numbered last, held
    /// so that no other array takes its addresses, and its number; and the
    /// numbers given so far.
    pub(crate) numbered: Option<(ArrayRef, u64)>,
    pub(crate) numbers: u64,
    /// Whether every value of the array numbered last passed the column's
    /// rule, as one read of the whole array found, and none is `NULL`:
    /// unknown before a window names it.
    pub(crate) dictionary_passes: Option<bool>,
    /// Whether the last window, a plain one, passed its check value by
    /// value: unknown before a window is asked, and again after each read.
    pub(crate) window_passes: Option<bool>,
    /// The values of dictionaries checked whole and the plain windows
    /// checked, once a window, which the tests read.
    pub(crate) values_checked: usize,
    pub(crate) windows_checked: usize,
    /// The mask of the `NULL` rows of the last ask of [`Making::bytes`] or
    /// [`Making::values`], kept for the next one, which reuses it while its
    /// capacity suffices; an ask that fails once it took it leaves none,
    /// and the next allocates one.
    pub(crate) made: Vec<u64>,
    /// Every window read row by row through the plan, for the tests.
    #[cfg(test)]
    pub(crate) rows_only: bool,
    /// The longest value the cheaper check gives, for the tests: a longer
    /// one sends its window to the read row by row.
    #[cfg(test)]
    pub(crate) max_fast: usize,
}

impl Making {
    pub(crate) fn new() -> Self {
        Making {
            text: None,
            places: Vec::new(),
            slices: Vec::new(),
            buffers: Vec::new(),
            numbered: None,
            numbers: 0,
            dictionary_passes: None,
            window_passes: None,
            values_checked: 0,
            windows_checked: 0,
            made: Vec::new(),
            #[cfg(test)]
            rows_only: false,
            #[cfg(test)]
            max_fast: datum_arrow::MAX_VALUE_BYTES,
        }
    }

    /// Forgets what was known of the window held, before a read replaces
    /// it.
    pub(crate) fn window_read(&mut self) {
        self.text = None;
        self.window_passes = None;
    }

    /// Forgets what was known of the windows and dictionaries of a group,
    /// before the column reads another group, whose dictionaries are
    /// numbered anew; the vectors kept for the asks stay.
    pub(crate) fn reset(&mut self) {
        self.window_read();
        self.numbered = None;
        self.numbers = 0;
        self.dictionary_passes = None;
        self.values_checked = 0;
        self.windows_checked = 0;
    }

    /// Converts the rows of `window` that `asked`, a mask over its rows
    /// held in their order, asks for, into `Datum` words: `values` of at
    /// least the window's held rows, and the bits of those rows in
    /// `nulls`, a mask of as many, whose bits of rows not asked stay as
    /// they were. The place in `values` of a row not asked may be written,
    /// as `ReadPlan::read` of `datum-arrow` says for a type passed by
    /// value: with the row's own value where it converts, and otherwise
    /// with a value of no meaning.
    pub(crate) fn values(
        &mut self,
        reader: &ColumnReader,
        window: &Window,
        asked: &[u64],
        values: &mut [u64],
        nulls: &mut [u64],
    ) -> Result<()> {
        let mut buffers = recycle(std::mem::take(&mut self.buffers));
        // The column's own mask of the rows asked that are NULL, of the
        // caller's length, so that a short one is refused as before.
        let mut made = std::mem::take(&mut self.made);
        made.clear();
        made.resize(nulls.len(), 0);
        {
            let input = input_of(window.array.as_ref(), &mut buffers)?;
            let output = &mut ReadOutput::Datums {
                values,
                nulls: &mut made,
            };
            reader.plan().read(&input, asked, output)?;
        }
        merge_nulls(nulls, &made, asked);
        self.made = made;
        self.buffers = recycle(buffers);
        Ok(())
    }

    /// Checks the text of the rows `asked` asks of `window`, as the
    /// column's read plan says; writes their bits of `NULL` into `nulls`,
    /// as [`Making::values`] does, and gives the bytes of the arena their
    /// values need, for [`Making::text`].
    pub(crate) fn text_size(
        &mut self,
        reader: &ColumnReader,
        window: &Window,
        asked: &[u64],
        nulls: &mut [u64],
    ) -> Result<usize> {
        self.text = None;
        let len = window.array.len();
        let mut buffers = recycle(std::mem::take(&mut self.buffers));
        let mut values = recycle(std::mem::take(&mut self.slices));
        values.resize(len, &[]);
        let mut made = std::mem::take(&mut self.made);
        made.clear();
        made.resize(nulls.len(), 0);
        {
            let input = input_of(window.array.as_ref(), &mut buffers)?;
            reader.plan().read(
                &input,
                asked,
                &mut ReadOutput::Bytes {
                    values: &mut values,
                    nulls: &mut made,
                },
            )?;
        }
        self.places.clear();
        self.places.extend((0..len).map(|row| {
            let wanted =
                asked[row / 64] >> (row % 64) & 1 == 1 && made[row / 64] >> (row % 64) & 1 == 0;
            wanted.then(|| (values[row].as_ptr(), values[row].len()))
        }));
        merge_nulls(nulls, &made, asked);
        let bytes = arena_bytes(&self.places);
        self.made = made;
        self.slices = recycle(values);
        self.buffers = recycle(buffers);
        self.text = Some(bytes);
        Ok(bytes)
    }

    /// Writes the text [`Making::text_size`] checked into `arena`, of
    /// `arena_len` bytes aligned to 4, each value a `text` with its header
    /// (one byte for a value of up to 126 bytes, four aligned bytes
    /// otherwise, little-endian), and its `Datum`, the value's address,
    /// into `values`, of at least the window's held rows; the places of the
    /// other rows are left as they were.
    ///
    /// # Safety
    ///
    /// The window the text was sized for must still be held: its bytes are
    /// read through the places the sizing kept. `arena` must point to
    /// `arena_len` writable bytes that `values` does not overlap.
    pub(crate) unsafe fn text(
        &mut self,
        arena: *mut u8,
        arena_len: usize,
        values: &mut [u64],
    ) -> Result<()> {
        let bytes = self
            .text
            .ok_or_else(|| broken("no text sized for the window held"))?;
        if arena_len < bytes {
            return Err(broken("an arena shorter than its size"));
        }
        if !(arena as usize).is_multiple_of(4) || (arena.is_null() && bytes > 0) {
            return Err(broken("an arena not aligned to 4 bytes"));
        }
        if values.len() < self.places.len() {
            return Err(broken("values shorter than the window"));
        }
        let mut at = 0usize;
        for (row, place) in self.places.iter().enumerate() {
            let Some((ptr, len)) = *place else {
                continue;
            };
            // SAFETY: the bytes of the window held, which no read replaced
            // since the sizing: a read drops the sized text with the window;
            // the arena holds the bytes the sizing counted, checked above.
            unsafe {
                let value = std::slice::from_raw_parts(ptr, len);
                let start = if len <= SHORT_MAX {
                    // A short header: the total length, header included,
                    // in the layout of the core the crate is built for.
                    arena.add(at).write(short_header(len + 1));
                    at + 1
                } else {
                    at = at.next_multiple_of(4);
                    // A header of four bytes: the total length, header
                    // included, in the same layout.
                    let header = long_header(len + 4)
                        .ok_or_else(|| broken("a value past the size of a header"))?;
                    std::ptr::copy_nonoverlapping(header.as_ptr(), arena.add(at), 4);
                    at + 4
                };
                std::ptr::copy_nonoverlapping(value.as_ptr(), arena.add(start), len);
                values[row] = arena.add(at) as u64;
                at = start + len;
            }
        }
        Ok(())
    }

    /// Gives the rows `asked` asks of `window` in the bytes form, as the
    /// column's read plan checks them (`22021`, `22001`, `54000` at the
    /// first row that fails, and no row not asked): into `data`, `lengths`
    /// and, for a window read through a dictionary, `indexes`, of the
    /// window's rows each, for each row not `NULL`, the place of its bytes
    /// in the window's buffers and their count and its index; the rows'
    /// bits of `NULL` set or cleared in `nulls` as [`Making::values`]
    /// does. Gives the window's count of dictionary values and the
    /// column's number of its values array, 0 and 0 for a plain window. On
    /// a failure no output is written.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bytes(
        &mut self,
        reader: &ColumnReader,
        window: &Window,
        asked: &[u64],
        nulls: &mut [u64],
        data: &mut [*const u8],
        lengths: &mut [u32],
        indexes: Option<&mut [i32]>,
    ) -> Result<(u32, u64)> {
        let len = window.array.len();
        let dictionary = window
            .array
            .as_any_dictionary_opt()
            .map(|d| (d.keys(), Arc::clone(d.values())));
        let keys = match &dictionary {
            Some((keys, _)) => Some(
                keys.as_any()
                    .downcast_ref::<arrow_array::Int32Array>()
                    .ok_or_else(|| broken("a dictionary of indexes that are not int32"))?
                    .values()
                    .as_ref(),
            ),
            None => None,
        };
        if keys.is_some() && indexes.is_none() {
            return Err(broken("a null output of indexes for a dictionary"));
        }
        // The dictionary's count and number, decided before any output is
        // written: a new number for an array other than the one numbered
        // last.
        let numbering = match &dictionary {
            Some((_, dvalues)) => {
                let nvalues = u32::try_from(dvalues.len())
                    .map_err(|_| broken("a dictionary past what a u32 counts"))?;
                let key = values_key(dvalues.as_ref())?;
                let held = self.numbered.as_ref().and_then(|(held, number)| {
                    (values_key(held.as_ref()).ok() == Some(key)).then_some(*number)
                });
                let number = match held {
                    Some(number) => number,
                    None => self
                        .numbers
                        .checked_add(1)
                        .ok_or_else(|| broken("no number of a dictionary is left"))?,
                };
                Some((nvalues, number, held.is_none().then(|| Arc::clone(dvalues))))
            }
            None => None,
        };
        // What is known of this window's values array: the held array's, or
        // nothing of a new one.
        let mut dictionary_passes = match &numbering {
            Some((_, _, None)) => self.dictionary_passes,
            _ => None,
        };
        // The mask of the rows asked that are NULL, the column's own, so
        // that an ask allocates none.
        let mut made = std::mem::take(&mut self.made);
        made.clear();
        made.resize(nulls.len(), 0);
        #[cfg(test)]
        let (rows_only, max) = (self.rows_only, self.max_fast);
        #[cfg(not(test))]
        let (rows_only, max) = (false, datum_arrow::MAX_VALUE_BYTES);
        let fast = if rows_only {
            None
        } else {
            cheaper_check(
                reader,
                (&mut self.values_checked, &mut self.windows_checked),
                window.array.as_ref(),
                dictionary.as_ref().map(|(_, v)| v.as_ref()),
                asked,
                &mut dictionary_passes,
                &mut self.window_passes,
                &mut made,
            )?
        };
        if cfg!(debug_assertions)
            && let Some(slots) = &fast
        {
            // The cheaper check agrees with the plan's, row by row, before
            // any output is written: every row asked passes it, at the same
            // bytes; a row the plan fails is the check's fault, not the
            // row's, and so an error of its own. Rows it cannot give go to
            // the read row by row below.
            let bit = |mask: &[u64], row: usize| mask[row / 64] >> (row % 64) & 1 == 1;
            let fast_values: Option<Vec<&[u8]>> = (0..len)
                .map(|row| match bit(asked, row) && !bit(&made, row) {
                    true => slots.value(row, max),
                    false => Some(&[][..]),
                })
                .collect();
            if let Some(fast_values) = fast_values {
                let mut buffers = Vec::new();
                match read_by_rows(reader, window, asked, nulls.len(), &mut buffers) {
                    Ok((by_rows, rows_made)) if by_rows == fast_values && rows_made == made => {}
                    _ => {
                        return Err(broken(
                            "the cheaper check of a window differs from the plan's",
                        ));
                    }
                }
            }
        }
        let mut indexes = if keys.is_some() { indexes } else { None };
        // The cheaper check's rows written in place; a row it cannot give,
        // as a refusal that writes nothing, sends the window to the read row
        // by row.
        let filled = match &fast {
            Some(slots) => match fill_rows(
                len,
                |row| slots.value(row, max),
                &made,
                asked,
                keys,
                data,
                lengths,
                indexes.as_deref_mut(),
            ) {
                Err(FillError::Missing) => false,
                filled => {
                    filled?;
                    true
                }
            },
            None => false,
        };
        if !filled {
            // Read row by row into the vectors the column keeps, so that an
            // ask allocates none on this way either.
            let mut buffers = recycle(std::mem::take(&mut self.buffers));
            let mut values = recycle(std::mem::take(&mut self.slices));
            {
                let input = input_of(window.array.as_ref(), &mut buffers)?;
                values.clear();
                values.resize(len, &[]);
                made.clear();
                made.resize(nulls.len(), 0);
                reader.plan().read(
                    &input,
                    asked,
                    &mut ReadOutput::Bytes {
                        values: &mut values,
                        nulls: &mut made,
                    },
                )?;
            }
            fill_rows(
                len,
                |row| values.get(row).copied(),
                &made,
                asked,
                keys,
                data,
                lengths,
                indexes,
            )?;
            self.slices = recycle(values);
            self.buffers = recycle(buffers);
        }
        merge_nulls(nulls, &made, asked);
        self.made = made;
        Ok(match numbering {
            Some((nvalues, number, new)) => {
                if let Some(values) = new {
                    self.numbers = number;
                    self.numbered = Some((values, number));
                }
                self.dictionary_passes = dictionary_passes;
                (nvalues, number)
            }
            None => (0, 0),
        })
    }
}

fn broken(message: &str) -> Error {
    Error::new(INTERNAL_ERROR, message)
}

/// The allocation of `vec`, emptied, as a vector of slices of another
/// lifetime, so that a vector kept between asks serves each: no slice of
/// one lifetime is left in it for the other. The collect of an empty
/// iterator over the vector keeps its allocation, as the two types have
/// one layout.
fn recycle<'b>(mut vec: Vec<&[u8]>) -> Vec<&'b [u8]> {
    vec.clear();
    vec.into_iter().map(|_| -> &'b [u8] { &[] }).collect()
}

/// Sets in `nulls` the bits of the rows `asked` asks that `made` gives as
/// `NULL`, and clears those of the other rows asked; the bits of rows not
/// asked stay as an earlier call left them.
pub(crate) fn merge_nulls(nulls: &mut [u64], made: &[u64], asked: &[u64]) {
    for ((place, made), asked) in nulls.iter_mut().zip(made).zip(asked) {
        *place = (*place & !asked) | (made & asked);
    }
}

/// The bytes of a short header, 1, where a value of `len` bytes fits one.
pub(crate) const SHORT_MAX: usize = 126;

/// The bytes the text of `values` takes in an arena that starts aligned
/// to 4 bytes: a short header of one byte for a value of up to 126 bytes,
/// and an aligned header of four bytes otherwise.
pub(crate) fn arena_bytes(values: &[Option<(*const u8, usize)>]) -> usize {
    let mut at = 0usize;
    for (_, len) in values.iter().flatten() {
        if *len <= SHORT_MAX {
            at += 1 + len;
        } else {
            at = at.next_multiple_of(4) + 4 + len;
        }
    }
    at
}

/// The pointer of an empty value: never null, and never read.
pub(crate) static EMPTY: u8 = 0;

/// Why [`fill_rows`] refused its arguments.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FillError {
    /// Outputs or keys shorter than the window, or keys without indexes.
    Short,
    /// A value of more bytes than a `u32` counts.
    Long,
    /// A row asked whose bytes the window does not give.
    Missing,
}

impl From<FillError> for Error {
    fn from(error: FillError) -> Self {
        broken(match error {
            FillError::Short => "outputs or keys shorter than the window",
            FillError::Long => "a value past what a u32 counts",
            FillError::Missing => "a row asked without its bytes",
        })
    }
}

/// Writes, for each row of a window of `rows` rows that `asked` asks and
/// `made` does not mark `NULL`, the place of its bytes, which `value`
/// gives, into `data` (that of [`EMPTY`] for an empty value), their count
/// into `lengths` and, where `keys` is given, the row's index into
/// `indexes`; the other rows' entries are left as they were, and on a
/// refusal every entry is. `value` must give a row the same answer each
/// time: it is asked once to check every row and again to write it.
///
/// # Errors
///
/// [`FillError`] for outputs shorter than the window, keys shorter than it,
/// a row whose bytes `value` does not give, or a value of more bytes than
/// a `u32` counts.
#[allow(clippy::too_many_arguments)]
// Apart from its caller, so that the value it is given is inlined into its
// loops over the rows.
#[inline(never)]
pub(crate) fn fill_rows<'v>(
    rows: usize,
    value: impl Fn(usize) -> Option<&'v [u8]>,
    made: &[u64],
    asked: &[u64],
    keys: Option<&[i32]>,
    data: &mut [*const u8],
    lengths: &mut [u32],
    mut indexes: Option<&mut [i32]>,
) -> std::result::Result<(), FillError> {
    if data.len() < rows
        || lengths.len() < rows
        || keys.is_some_and(|keys| keys.len() < rows)
        || indexes.as_ref().is_some_and(|indexes| indexes.len() < rows)
        || keys.is_some() != indexes.is_some()
    {
        return Err(FillError::Short);
    }
    // Every row's bytes given and their count fitting before any is
    // written, so that a refusal writes nothing.
    each_given(rows, asked, made, |row| {
        let value = value(row).ok_or(FillError::Missing)?;
        u32::try_from(value.len()).map_err(|_| FillError::Long)?;
        Ok(())
    })?;
    each_given(rows, asked, made, |row| {
        let value = value(row).ok_or(FillError::Missing)?;
        data[row] = if value.is_empty() {
            &EMPTY
        } else {
            value.as_ptr()
        };
        lengths[row] = u32::try_from(value.len()).map_err(|_| FillError::Long)?;
        if let (Some(keys), Some(indexes)) = (keys, indexes.as_deref_mut()) {
            indexes[row] = keys[row];
        }
        Ok(())
    })
}

/// Calls `each` for each row below `rows` that `asked` asks and `made`
/// does not mark `NULL`, in order, by the set bits of their words, up to
/// the first error.
fn each_given<E>(
    rows: usize,
    asked: &[u64],
    made: &[u64],
    mut each: impl FnMut(usize) -> std::result::Result<(), E>,
) -> std::result::Result<(), E> {
    for word in 0..rows.div_ceil(64) {
        let mut bits =
            asked.get(word).copied().unwrap_or(0) & !made.get(word).copied().unwrap_or(0);
        while bits != 0 {
            let row = word * 64 + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if row >= rows {
                break;
            }
            each(row)?;
        }
    }
    Ok(())
}

/// The addresses that tell a dictionary's values array from another while
/// it is held: its offsets', its bytes' and its count.
pub(crate) fn values_key(values: &dyn Array) -> Result<(usize, usize, usize)> {
    let bytes = values
        .as_any()
        .downcast_ref::<arrow_array::LargeBinaryArray>()
        .ok_or_else(|| broken("a dictionary of values that are not bytes"))?;
    Ok((
        bytes.value_offsets().as_ptr() as usize,
        bytes.values().as_ptr() as usize,
        bytes.len(),
    ))
}

/// The rows `asked` asks of `window`, read row by row through the column's
/// plan, which checks each by the column's rule: their bytes, and a mask
/// of `words` words of their `NULL` rows; `buffers` takes the slices of a
/// view array's buffers that the bytes are read through.
pub(crate) fn read_by_rows<'a>(
    reader: &ColumnReader,
    window: &'a Window,
    asked: &[u64],
    words: usize,
    buffers: &'a mut Vec<&'a [u8]>,
) -> Result<(Vec<&'a [u8]>, Vec<u64>)> {
    let input = input_of(window.array.as_ref(), buffers)?;
    let mut values: Vec<&[u8]> = vec![&[]; window.array.len()];
    let mut made = vec![0u64; words];
    reader.plan().read(
        &input,
        asked,
        &mut ReadOutput::Bytes {
            values: &mut values,
            nulls: &mut made,
        },
    )?;
    Ok((values, made))
}

/// Where the rows `asked` asks of a window of a column of text that the
/// plan checks for UTF-8 and zero bytes and counts no characters of find
/// their bytes, by a check cheaper than the plan's row by row. Through a
/// dictionary, the first window that names its values array reads the
/// whole array once through the plan, into `dictionary_passes`: where
/// every value passes and none is `NULL`, every window over it takes its
/// rows' bytes unchecked again. Plain, the window's views pass value by
/// value ([`crate::bytes::views_pass`]), made once a window into
/// `window_passes`. `made` gets the bits of the rows asked that are `NULL`.
/// `None` where the column is of another rule, or where the dictionary or
/// the window did not pass: the caller then reads row by row, which fails
/// as the plan fails, and at the plan's row; as it does where a row's
/// offsets or index do not hold ([`Slots::value`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn cheaper_check<'a>(
    reader: &ColumnReader,
    checks: (&mut usize, &mut usize),
    array: &'a dyn Array,
    dictionary: Option<&'a dyn Array>,
    asked: &[u64],
    dictionary_passes: &mut Option<bool>,
    window_passes: &mut Option<bool>,
    made: &mut [u64],
) -> Result<Option<Slots<'a>>> {
    let text = Failures::NOT_UTF8 | Failures::ZERO_BYTE | Failures::TOO_LARGE;
    let rows = array.len();
    // A mask the plan refuses, shorter than the window or asking past it,
    // or a mask of NULLs shorter than the window, is the plan's to refuse.
    let words = mask_words(rows);
    let past = |mask: &[u64]| {
        mask.iter().enumerate().any(|(w, &bits)| {
            let below = rows.saturating_sub(w * 64).min(64);
            below < 64 && bits >> below != 0
        })
    };
    if reader.plan().failures() != text || asked.len() < words || made.len() < words || past(asked)
    {
        return Ok(None);
    }
    match dictionary {
        Some(values) => {
            let Some(keys) = array
                .as_any_dictionary_opt()
                .and_then(|d| d.keys().as_any().downcast_ref::<arrow_array::Int32Array>())
            else {
                return Ok(None);
            };
            let Some(bytes) = values
                .as_any()
                .downcast_ref::<arrow_array::LargeBinaryArray>()
            else {
                return Ok(None);
            };
            if dictionary_passes.is_none() {
                // The whole array once, a value not named by any row asked
                // among them: a value that fails only sends its windows to
                // the read row by row, which fails where a row asks it.
                let passes = bytes.null_count() == 0 && {
                    let all: Vec<u64> = (0..mask_words(bytes.len()))
                        .map(|w| match (bytes.len() - w * 64).min(64) {
                            64 => u64::MAX,
                            n => (1u64 << n) - 1,
                        })
                        .collect();
                    let mut sink: Vec<&[u8]> = vec![&[]; bytes.len()];
                    let mut sink_nulls = vec![0u64; all.len()];
                    reader
                        .plain_plan()
                        .read(
                            &input_of(values, &mut Vec::new())?,
                            &all,
                            &mut ReadOutput::Bytes {
                                values: &mut sink,
                                nulls: &mut sink_nulls,
                            },
                        )
                        .is_ok()
                };
                *checks.0 += bytes.len();
                *dictionary_passes = Some(passes);
            }
            if *dictionary_passes != Some(true) {
                return Ok(None);
            }
            Ok(
                mark_nulls(rows, asked, |row| keys.is_null(row), made).map(|()| {
                    Slots::Dictionary {
                        offsets: bytes.value_offsets(),
                        data: bytes.values(),
                        keys: keys.values(),
                    }
                }),
            )
        }
        None => {
            let Some(views) = array
                .as_any()
                .downcast_ref::<arrow_array::BinaryViewArray>()
            else {
                return Ok(None);
            };
            let passes = *window_passes.get_or_insert_with(|| {
                *checks.1 += 1;
                crate::bytes::views_pass(views)
            });
            if !passes {
                return Ok(None);
            }
            Ok(mark_nulls(rows, asked, |row| views.is_null(row), made)
                .map(|()| Slots::Views(views)))
        }
    }
}

/// The 1-byte header of a text value of `size` bytes, header included, at
/// most 127. PostgreSQL on a little-endian machine keeps the size in the
/// upper seven bits and sets the low one; the Greenplum family (the
/// feature `network-varlena`) keeps it in the lower seven and sets the
/// high one.
#[inline(always)]
pub(crate) fn short_header(size: usize) -> u8 {
    #[cfg(not(feature = "network-varlena"))]
    let header = ((size as u8) << 1) | 0x01;
    #[cfg(feature = "network-varlena")]
    let header = size as u8 | 0x80;
    header
}

/// The 4-byte header of a text value of `size` bytes, header included, or
/// `None` past 2^30 - 1. PostgreSQL on a little-endian machine keeps the
/// size in the upper 30 bits, little-endian; the Greenplum family keeps it
/// in the lower 30, in network byte order. Two flag bits of zero mean a
/// value not compressed in both.
#[inline(always)]
pub(crate) fn long_header(size: usize) -> Option<[u8; 4]> {
    #[cfg(not(feature = "network-varlena"))]
    let header = u32::try_from(size << 2).ok().map(u32::to_le_bytes);
    #[cfg(feature = "network-varlena")]
    let header = (size < 1 << 30).then(|| (size as u32).to_be_bytes());
    header
}

/// The size, header included, of a text value by its first byte, if its
/// header is short, in the layout [`short_header`] writes.
#[cfg(test)]
pub(crate) fn short_size(first: u8) -> Option<usize> {
    #[cfg(not(feature = "network-varlena"))]
    let size = (first & 0x01 == 0x01).then(|| usize::from(first >> 1));
    #[cfg(feature = "network-varlena")]
    let size = (first & 0x80 == 0x80).then(|| usize::from(first & 0x7F));
    size
}

/// The size, header included, of a text value by its 4-byte header, in
/// the layout [`long_header`] writes.
#[cfg(test)]
pub(crate) fn long_size(header: [u8; 4]) -> usize {
    #[cfg(not(feature = "network-varlena"))]
    let size = u32::from_le_bytes(header) >> 2;
    #[cfg(feature = "network-varlena")]
    let size = u32::from_be_bytes(header) & 0x3FFF_FFFF;
    size as usize
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
