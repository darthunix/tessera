//! Aggregates over selected int4 values with PostgreSQL's NULL rules.
//!
//! NULL rows are skipped; [`crate::count::count`] counts the selected
//! non-NULL rows of any type and `count(*)` is
//! [`RowMaskView::selected_count`]. [`sum`] is the int8 sum of
//! the int4 values and `None` without a non-NULL row; within one call it
//! cannot overflow (at most 2^31 rows of magnitude at most 2^31), so overflow
//! checking belongs to whoever adds calls together, where PostgreSQL raises
//! `bigint out of range`. [`min`] and [`max`] are `None` without a non-NULL
//! row.
//!
//! When the first word of the selection is full or selects at least the
//! rows the aggregate's bound takes, two fewer than its density, 8 to 12 by
//! the storage and the machine, and the reader exposes its storage, the
//! call aggregates whole words (vector code: NEON on AArch64, AVX2 on
//! x86-64 where the processor has it) and reads only single-row words, the
//! tail and refused words row by row. Otherwise it reads through
//! [`ColumnReader::try_fold_selected`]: the representation chooses its NULL
//! mode once and walks full words with a counted loop. Only the first word
//! is consulted: selectivity is roughly uniform within a batch, and
//! scanning for a first nonempty word cost an empty selection almost as
//! much as reading it. Either way a NULL row contributes an identity value
//! rather than a branch, so the accumulator's dependency chain stays short.

use anyhow::Result;
use tessera_core::{ColumnReader, RowMaskView};

use crate::WholeRows;

/// The bounds of whole words of the sum: words of 8 selected rows, the
/// fewest measured, gain over dense values on both machines and over Datum
/// slots on AArch64; over Datum slots on x86-64 they gain from 12.
#[cfg(target_arch = "x86_64")]
const SUM_ROWS: WholeRows = WholeRows {
    dense: 8,
    datum: 12,
};
#[cfg(not(target_arch = "x86_64"))]
const SUM_ROWS: WholeRows = WholeRows::both(8);

/// Sum the selected non-NULL values as int8, `None` without any.
///
/// # Errors
///
/// Different row counts and unprepared selected rows fail as in
/// [`ColumnReader::try_fold_selected`]; rows already summed are not reported.
///
/// ```
/// use tessera_core::{ColumnView, RowMaskView};
/// use tessera_kernels::int32::sum;
///
/// let values = [i32::MAX, 20, 30, i32::MAX];
/// let column = ColumnView::try_new(&values, None)?;
/// let rows = RowMaskView::try_new(4, &[0b1001])?;
/// assert_eq!(sum(&column, &rows)?, Some(2 * i64::from(i32::MAX)));
/// assert_eq!(sum(&column, &RowMaskView::try_new(4, &[0])?)?, None);
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn sum<C: ColumnReader<Value = i32>>(
    column: &C,
    rows: &RowMaskView<'_>,
) -> Result<Option<i64>> {
    let (count, total) = crate::int::aggregate(
        column,
        rows,
        SUM_ROWS,
        (0_usize, 0_i64),
        |(count, total), value| {
            (
                count + usize::from(value.is_some()),
                total + value.map_or(0, i64::from),
            )
        },
        |(count, total), simd, block, selected| {
            let (present, part) = bulk::sum(simd, block, selected);
            (count + present, total + part)
        },
    )?;
    Ok((count > 0).then_some(total))
}

/// The least selected non-NULL value, `None` without any.
///
/// # Errors
///
/// As for [`sum`].
///
/// ```
/// use tessera_core::{ColumnView, RowMaskView};
/// use tessera_kernels::int32::{max, min};
///
/// let values = [10, -20, 30, 40];
/// let non_nulls = RowMaskView::try_new(4, &[0b1101])?;
/// let column = ColumnView::try_new(&values, Some(non_nulls))?;
/// let rows = RowMaskView::try_new(4, &[0b0111])?;
/// assert_eq!(min(&column, &rows)?, Some(10));
/// assert_eq!(max(&column, &rows)?, Some(30));
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn min<C: ColumnReader<Value = i32>>(
    column: &C,
    rows: &RowMaskView<'_>,
) -> Result<Option<i32>> {
    crate::int::min(column, rows)
}

/// The greatest selected non-NULL value, `None` without any.
///
/// # Errors
///
/// As for [`sum`].
pub fn max<C: ColumnReader<Value = i32>>(
    column: &C,
    rows: &RowMaskView<'_>,
) -> Result<Option<i32>> {
    crate::int::max(column, rows)
}

/// The whole-word sum: the present rows of a word are its selected
/// non-NULL rows, and the kernel returns their count with its result.
mod bulk {
    use tessera_core::WordBlock;

    use crate::int::present;
    use crate::simd::{self, Simd, Vectors};

    #[inline]
    pub fn sum(set: Simd, block: WordBlock<'_, i32>, selected: u64) -> (usize, i64) {
        let mask = present(set, &block, selected);
        let total = match block {
            WordBlock::Dense { values, .. } => simd::sum_dense(set, values, mask),
            WordBlock::Datum { values, .. } => simd::sum_datum(set, values, mask),
        };
        (set.count_bits(mask), total)
    }
}
