// The crate's page is its README.
#![doc = include_str!("../README.md")]
//! # The parts
//!
//! - [`ColumnReader`] is how the kernels of integers, the sets, the count
//!   and the casts read a column; [`WordValues`] helps to implement it, and
//!   [`ColumnView`], a slice of values with a mask of those that are not
//!   NULL, is one ready for use.
//! - [`int32`] filters, compares, computes, adds up and hashes int4 values,
//!   and finds the least and the greatest; [`int64`] does the same for
//!   int8, but for the sum, and [`smallint`] computes with int2 values kept
//!   as int4. They share the operations and the errors of [`ops`].
//! - [`count::count`] counts the rows that are not NULL, of any type,
//!   [`cast`] turns int4 into int8 and back, and [`set`] answers
//!   `x IN (…)` for integer constants.
//! - [`decimal`] computes with decimals of at most 18 digits, each an `i64`
//!   at its scale, and [`text`] with strings as bytes.
//! - [`source`] runs a function of one row, the caller's own, over a batch.
//!
//! # Rows and masks
//!
//! Row selection and value nullness are independent: a selected row may be
//! null. Separate masks use the same [`RowMaskView`] type and physical row
//! indices, not positions in a packed selection. Constructors, row lookup,
//! and intersection return an error for invalid input, not a panic.
//! [`RowMask::remove`] silently ignores absent and out-of-bounds rows.
//!
//! ```
//! use relkernels::{ColumnView, RowMask, RowMaskView};
//!
//! let values = [10, 20, 30];
//! let non_null_bits = [0b101];
//! let mut row_bits = [0b111];
//! let non_nulls = RowMaskView::try_new(values.len(), &non_null_bits)?;
//! let column = ColumnView::try_new(&values, Some(non_nulls))?;
//! let mut rows = RowMask::try_new(values.len(), &mut row_bits)?;
//! rows.remove(0);
//!
//! let selected: Vec<_> = rows.as_view().selected_rows().collect();
//! assert_eq!(selected, [1, 2]);
//! assert_eq!(column.get(1)?, None);
//! assert_eq!(column.get(2)?, Some(&30));
//! # Ok::<(), anyhow::Error>(())
//! ```
//!
//! # After an error
//!
//! A call that is refused for its masks or arrays of other row counts
//! changes nothing. Any other error leaves the words already done as they
//! are: the caller discards the results, a narrowed selection among them.
//!
//! # Unsafe code
//!
//! Unsafe code lies in the private module `simd` alone, the vector code.
//! Calls from several threads need masks and arrays of their own to write
//! to, as Rust's borrows ask.

#![deny(unsafe_code)]
#![deny(missing_docs)]

// Code shape. `#[inline(always)]` and `#[inline(never)]` on a hot path
// record a decision checked in the disassembly of the bench binaries or by
// their PMU counters (crates/tessera-capi/benches/README.md): the comment
// of the function or of its group gives the reason, and the attribute goes
// only after the same check. Most such decisions concern the code LLVM
// makes and hold on any target; a few were taken by timing. The bound of
// whole words, `BULK_MIN_ROWS`, the bounds of the sets,
// `set::SetValue::WORD_KEYS`, the step of their search by halving, and
// in `tessera-capi` the counted loop of a full word and the branch-free
// read of a NULL slot were timed on an Apple M5 Pro and on an Intel Core i5
// with AVX2.

/// Selected rows in the first multi-row word from which whole-word kernels
/// pay for the call, for every width: on an M5 Pro an int4 word costs 19
/// cycles dense and 27 cycles Datum, an int8 word 24 and 29 (compare-ZxCFic),
/// against about 2.4 to 2.5 cycles per selected row on the row path. On an
/// Intel Core i5-1038NG7 with AVX2, words of 8 rows taken whole gain on the
/// filters, the hashes, the cast and `count`, and lose on the sums, `min`
/// and `max`, the arithmetic by a constant, the compare of Datum columns
/// and the sets of 16 and 64 keys, by up to 2.5 times the cycles (the
/// `eighth` cases, compare-KyEXSY to compare-tw1q3k), so x86-64 keeps 12.
pub(crate) const BULK_MIN_ROWS: u32 = 12;

pub mod cast;
mod column;
pub mod count;
pub mod decimal;
mod int;
pub mod int32;
pub mod int64;
pub mod ops;
mod reader;
pub mod set;
mod simd;
pub mod smallint;
pub mod source;
pub mod text;

pub use column::ColumnView;
pub use reader::{ColumnReader, WordBlock, WordValues};
pub use relhash::{RowMask, RowMaskView, ones};

/// Check that each of `counts` is `nrows`, the rows of a call, as its
/// arrays and masks must have: the error names the call's rows and the
/// first count that differs.
#[inline]
pub fn check_rows(nrows: usize, counts: &[usize]) -> anyhow::Result<()> {
    match counts.iter().find(|&&rows| rows != nrows) {
        None => Ok(()),
        Some(&rows) => Err(other_rows(nrows, rows)),
    }
}

/// The error of [`check_rows`], a cold path out of line.
#[cold]
#[inline(never)]
fn other_rows(nrows: usize, rows: usize) -> anyhow::Error {
    anyhow::anyhow!("the masks of a call have different row counts: {nrows} and {rows}")
}
