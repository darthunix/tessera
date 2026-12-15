//! Kernels for a relational engine: functions over a batch of rows kept by
//! columns.
//!
//! [`ColumnReader`] is how a kernel reads a column, whose storage stays the
//! caller's; its value type is chosen by each representation, not a runtime
//! tag. [`ColumnView`], a slice of values with a mask of those that are not
//! NULL, implements it for `Copy` values; its own `get` continues returning
//! a reference. [`WordValues`] validates each selection word before
//! invoking its reader.
//!
//! Row selection and value nullness are independent: a selected row may be
//! null. Separate masks use the same [`RowMaskView`] type and physical row
//! indices, not positions in a packed selection. Constructors, row lookup,
//! and intersection return [`anyhow::Result`] for invalid input, not a panic.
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
//! [`int32::filter`] implements scalar comparisons, [`int32::sum`],
//! [`int32::min`] and [`int32::max`] the aggregates,
//! [`int32::arith_scalar`] and its siblings the arithmetic, and
//! [`int32::hash`] and [`int32::hash_next`] the key hashes of joins and
//! grouping, all through [`ColumnReader`], independently of physical
//! storage; [`int64`] mirrors the family for int8, kernel by kernel, with
//! the vocabulary of [`ops`] shared, and [`smallint`] is the arithmetic of
//! int2 over int4's. [`count::count`] counts non-NULL rows of any type,
//! [`cast::int4_to_int8`] widens int4 values into an int8 column, and
//! [`set`] answers `x IN (…)` of integer constants.
//! [`decimal`] computes exactly with decimals of at most 18 digits, each an
//! `i64` at its display scale, a batch at a time over a caller's source of
//! rows, leaving to the caller every row it does not take. [`text`]
//! compares strings, matches LIKE patterns of literals and `%`, and counts
//! and cuts characters over their bytes. [`source`] runs a caller's
//! function of one row over a batch.
//!
//! Column storage stays owned by the caller; kernels neither copy columns
//! nor retain their borrows after returning. Successful operations do not
//! allocate; constructing an error may. Fields are private so validation
//! cannot be bypassed. Mutating a row mask requires exclusive access.
//! Concurrent calls must use disjoint mutable masks and respect the chosen
//! reader's sharing guarantees. Errors do not roll back previously
//! completed words; callers must discard a partial selection after failure.
//!
//! Full prepared words of representations that expose their storage
//! ([`WordBlock`]) are compared, aggregated, computed, hashed and looked up
//! in sets of constants with vector code, division by a scalar included:
//! NEON on AArch64, and AVX2 on x86-64 where the processor has it.
//! Everything else takes the row paths. `unsafe` is denied crate-wide and
//! allowed only in `simd`, for vector loads and intrinsics.
//!
//! Code shape. `#[inline(always)]` and `#[inline(never)]` on a hot path
//! record a decision checked in the disassembly of the bench binaries or by
//! their PMU counters (`crates/tessera-capi/benches/README.md`): the comment
//! of the function or of its group gives the reason, and the attribute goes
//! only after the same check. Most such decisions concern the code LLVM
//! makes and hold on any target; a few were taken by timing. The bound of
//! whole words, `BULK_MIN_ROWS`, the bounds of the sets,
//! [`set::SetValue::WORD_KEYS`], the step of their search by halving, and
//! in `tessera-capi` the counted loop of a full word and the branch-free
//! read of a NULL slot were timed on an Apple M5 Pro and on an Intel Core i5
//! with AVX2.

#![deny(unsafe_code)]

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
