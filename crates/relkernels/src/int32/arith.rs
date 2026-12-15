//! int4 arithmetic with PostgreSQL's rules, producing a dense column: the
//! rules, the result and the errors are in the text of [`arith_scalar`].
//!
//! When the first word of the selection is full, selects at least a dozen
//! rows and every column operand exposes its storage, the call computes
//! whole words, with vector code (NEON on AArch64, AVX2 on x86-64 where
//! the processor has it): `+`, `-` and `*` with overflow detected per lane
//! and reported once per word; `/` and `%` by a scalar divisor of
//! magnitude at least two with a multiplier prepared once per call
//! (`Divisor`), applied to every lane and unable to fail; other divisions
//! lane by lane from the blocks, since neither set has an integer
//! division. Single-row words, the tail and refused words are read
//! row by row; every other call reads every word row by row through the
//! word iterators.

use std::mem::MaybeUninit;

use crate::{ColumnReader, RowMask, RowMaskView};
use anyhow::Result;

use crate::ops::ArithOp;

/// Compute `column op scalar` for the selected rows into `values` and
/// `non_nulls`, with PostgreSQL's rules: division truncates toward zero, the
/// remainder takes the dividend's sign, `x % -1` is 0, and a NULL operand
/// makes a NULL result.
///
/// `values` and `non_nulls` have the batch's row count, and so must the
/// column and the selection. For every word with selected rows the kernel
/// writes the word of `non_nulls` (the selected rows whose operands are
/// non-NULL) and the values of those rows; words without selected rows have
/// their `non_nulls` word cleared. The values of NULL rows and of rows
/// outside the selection are unspecified and may stay uninitialized.
///
/// # Errors
///
/// Different row counts fail before any mutation. A selected row without a
/// result fails the whole call, with the outputs unspecified: past the range
/// of int4, `i32::MIN / -1` too, with [`ArithmeticError::IntegerOutOfRange`],
/// and by a zero divisor with [`ArithmeticError::DivisionByZero`], which
/// `downcast_ref::<ArithmeticError>()` finds in the returned error. Rows
/// with a NULL operand and rows outside the selection never fail. A reader
/// error (an unprepared selected row) fails the call with the outputs
/// unspecified. Empty selections are valid.
///
/// [`ArithmeticError::IntegerOutOfRange`]: crate::ops::ArithmeticError::IntegerOutOfRange
/// [`ArithmeticError::DivisionByZero`]: crate::ops::ArithmeticError::DivisionByZero
///
/// ```
/// use std::mem::MaybeUninit;
/// use relkernels::{ColumnView, RowMask, RowMaskView};
/// use relkernels::int32::{ArithOp, arith_scalar};
///
/// let values = [10, 20, 30, 40];
/// let non_nulls = RowMaskView::try_new(4, &[0b1101])?;
/// let column = ColumnView::try_new(&values, Some(non_nulls))?;
/// let rows = RowMaskView::try_new(4, &[0b0111])?;
/// let mut out = [MaybeUninit::uninit(); 4];
/// let mut out_words = [0];
/// let mut out_non_nulls = RowMask::try_new(4, &mut out_words)?;
/// arith_scalar(ArithOp::Mul, &column, 3, &rows, &mut out, &mut out_non_nulls)?;
/// assert_eq!(out_words, [0b0101]);
/// // SAFETY: rows 0 and 2 are selected and non-NULL, so they were written.
/// assert_eq!(unsafe { (out[0].assume_init(), out[2].assume_init()) }, (30, 90));
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn arith_scalar<C: ColumnReader<Value = i32>>(
    op: ArithOp,
    column: &C,
    scalar: i32,
    rows: &RowMaskView<'_>,
    values: &mut [MaybeUninit<i32>],
    non_nulls: &mut RowMask<'_>,
) -> Result<()> {
    crate::int::arith_scalar::<_, crate::int::Own, _>(op, column, scalar, rows, values, non_nulls)
}

/// Compute `scalar op column` by the rules of [`arith_scalar`], for the
/// operations where the order matters.
///
/// # Errors
///
/// As for [`arith_scalar`].
pub fn arith_scalar_left<C: ColumnReader<Value = i32>>(
    op: ArithOp,
    scalar: i32,
    column: &C,
    rows: &RowMaskView<'_>,
    values: &mut [MaybeUninit<i32>],
    non_nulls: &mut RowMask<'_>,
) -> Result<()> {
    crate::int::arith_scalar_left::<_, crate::int::Own, _>(
        op, scalar, column, rows, values, non_nulls,
    )
}

/// Compute `left op right` row by row for two columns of the batch, by the
/// rules of [`arith_scalar`]; a NULL on either side makes a NULL.
///
/// # Errors
///
/// As for [`arith_scalar`]; both columns must have the batch's row count.
pub fn arith_columns<L, R>(
    op: ArithOp,
    left: &L,
    right: &R,
    rows: &RowMaskView<'_>,
    values: &mut [MaybeUninit<i32>],
    non_nulls: &mut RowMask<'_>,
) -> Result<()>
where
    L: ColumnReader<Value = i32>,
    R: ColumnReader<Value = i32>,
{
    crate::int::arith_columns::<_, crate::int::Own, _, _>(op, left, right, rows, values, non_nulls)
}

/// A whole-word operand of int4: the storage of a full prepared word, or a
/// constant.
pub(crate) type Side<'a> = crate::int::Side<'a, i32>;
