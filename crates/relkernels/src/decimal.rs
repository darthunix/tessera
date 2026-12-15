//! Decimals: numbers of at most 18 digits as an `i64` at their display
//! scale, computed exactly.
//!
//! The operations are those of PostgreSQL's numeric: [`Decimal::compare`]
//! orders them exactly, + and - keep the larger scale and * the sum of
//! scales (`add_var`, `mul_var`), a cast to an integer rounds half away
//! from zero (`round_var`); a result of more than 18 digits is `None`, for
//! the caller to compute by its own means. The batch functions
//! ([`filter`], [`compute`], [`to_int4`], [`to_int8`], [`read`]) run them
//! over the selected rows of a [`Source`], with the rows they leave to the
//! caller in a mask of their own.

use std::cmp::Ordering;
use std::mem::MaybeUninit;

use crate::{RowMask, RowMaskView, check_rows, ones};
use anyhow::{Result, ensure};

/// The most digits of a decimal's value.
pub const DIGITS: u32 = 18;

/// The largest display scale of a decimal a [`Sum`] takes and a source hands
/// over in bulk ([`DecimalWord`]); a product's may reach twice that.
pub const MAX_READ_SCALE: u32 = DIGITS;

/// The largest display scale of a decimal.
pub const MAX_SCALE: u32 = 2 * DIGITS;

/// 10^0 through 10^18.
pub const POWERS: [i64; DIGITS as usize + 1] = {
    let mut powers = [1_i64; DIGITS as usize + 1];
    let mut at = 1;
    while at < powers.len() {
        powers[at] = powers[at - 1] * 10;
        at += 1;
    }
    powers
};

/// The bound of a decimal's magnitude, 10^18, excluded.
const LIMIT: i64 = POWERS[DIGITS as usize];

/// A decimal number of at most 18 digits: its value at its display scale.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decimal {
    value: i64,
    scale: u32,
}

impl Decimal {
    /// `value / 10^scale`, or `None` past 18 digits or a scale of 36.
    #[inline]
    pub const fn new(value: i64, scale: u32) -> Option<Self> {
        if value <= -LIMIT || value >= LIMIT || scale > MAX_SCALE {
            return None;
        }
        Some(Self { value, scale })
    }

    /// The decimal of a value and a scale the caller has checked as
    /// [`Self::new`] checks them, so that a reader of a stored form does
    /// not check twice. A debug build asserts them; in another, a decimal
    /// outside the bounds makes wrong answers, never undefined behavior.
    #[inline(always)]
    pub const fn trusted(value: i64, scale: u32) -> Self {
        debug_assert!(Self::new(value, scale).is_some());
        Self { value, scale }
    }

    /// The value at the display scale.
    #[inline]
    pub const fn value(self) -> i64 {
        self.value
    }

    /// The display scale.
    #[inline]
    pub const fn scale(self) -> u32 {
        self.scale
    }

    /// The exact order of two decimals as numbers: 1.0 and 1.00 are equal.
    #[inline(always)]
    pub fn compare(self, other: Self) -> Ordering {
        if self.scale == other.scale {
            return self.value.cmp(&other.value);
        }
        let (left, right) = aligned(self, other);
        left.cmp(&right)
    }

    /// Both values at the larger scale, or `None` when the rescaled one
    /// passes an `i64`: every other value is below 10^18, so their sum or
    /// difference passes 18 digits too.
    #[inline(always)]
    fn at_larger_scale(self, other: Self) -> Option<(i64, i64, u32)> {
        let scaled = |value: i64, gap: u32| match POWERS.get(gap as usize) {
            Some(&power) => value.checked_mul(power),
            None => (value == 0).then_some(0),
        };
        Some(match self.scale.cmp(&other.scale) {
            Ordering::Equal => (self.value, other.value, self.scale),
            Ordering::Less => (
                scaled(self.value, other.scale - self.scale)?,
                other.value,
                other.scale,
            ),
            Ordering::Greater => (
                self.value,
                scaled(other.value, self.scale - other.scale)?,
                self.scale,
            ),
        })
    }

    /// The sum at the larger scale, PostgreSQL's choice for numeric, or
    /// `None` past 18 digits.
    #[inline(always)]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.at_larger_scale(other)?;
        Self::new(left.checked_add(right)?, scale)
    }

    /// The difference at the larger scale, PostgreSQL's choice for numeric,
    /// or `None` past 18 digits.
    #[inline(always)]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.at_larger_scale(other)?;
        Self::new(left.checked_sub(right)?, scale)
    }

    /// The product at the sum of scales, PostgreSQL's choice for numeric, or
    /// `None` past 18 digits or a scale of 36; a product that passes an
    /// `i64` passes 18 digits.
    #[inline(always)]
    pub fn checked_mul(self, other: Self) -> Option<Self> {
        Self::new(
            self.value.checked_mul(other.value)?,
            self.scale + other.scale,
        )
    }

    /// The value with the sign changed.
    #[inline]
    pub const fn negate(self) -> Self {
        Self {
            value: -self.value,
            scale: self.scale,
        }
    }

    /// The magnitude.
    #[inline]
    pub const fn abs(self) -> Self {
        Self {
            value: self.value.abs(),
            scale: self.scale,
        }
    }

    /// The nearest integer, a half rounded away from zero, as PostgreSQL
    /// rounds a numeric.
    // The scales of money and most quantities divide by constants.
    #[inline(always)]
    pub fn round(self) -> i64 {
        let round_by = |value: i64, unit: i64| {
            let whole = value / unit;
            let rest = value % unit;
            if rest * 2 >= unit {
                whole + 1
            } else if rest * 2 <= -unit {
                whole - 1
            } else {
                whole
            }
        };
        match self.scale {
            0 => self.value,
            1 => round_by(self.value, 10),
            2 => round_by(self.value, 100),
            3 => round_by(self.value, 1000),
            4 => round_by(self.value, 10000),
            scale @ 5..=18 => round_by(self.value, POWERS[scale as usize]),
            // Past 18 places every value is below half a unit.
            _ => 0,
        }
    }
}

/// Two decimals at the larger scale, exactly, or saturated where a gap of
/// scales puts the rescaled one past every value of the other: its sign
/// and magnitude beyond 10^36 order and add as the exact ones would, since
/// the other stays below 10^18.
#[inline]
fn aligned(left: Decimal, right: Decimal) -> (i128, i128) {
    let rescale = |decimal: Decimal, gap: u32| {
        let value = i128::from(decimal.value);
        match POWERS.get(gap as usize) {
            Some(&power) => value * i128::from(power),
            None => value.signum() * i128::from(LIMIT) * i128::from(LIMIT),
        }
    };
    match left.scale.cmp(&right.scale) {
        Ordering::Less => (
            rescale(left, right.scale - left.scale),
            i128::from(right.value),
        ),
        Ordering::Greater => (
            i128::from(left.value),
            rescale(right, left.scale - right.scale),
        ),
        Ordering::Equal => (i128::from(left.value), i128::from(right.value)),
    }
}

/// A row's argument as the batch functions read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arg {
    /// SQL NULL.
    Null,
    /// A decimal.
    Decimal(Decimal),
    /// A value that is no [`Decimal`], which the batch functions leave to
    /// the caller: NaN, an infinity, a longer value, a stored form not read
    /// in place.
    Other,
}

/// The arguments of a batch function: a column or a scalar.
pub trait Source {
    /// The argument of a row. The batch functions ask only for selected
    /// rows, each at most once a call for each argument the source is.
    fn get(&self, row: usize) -> Arg;
}

/// The comparison of [`filter`], the one the integer kernels take.
pub use crate::ops::CompareOp;

/// The orders that satisfy a comparison, bit `order + 1` for each of Less,
/// Equal and Greater.
#[inline]
fn orders(op: CompareOp) -> u8 {
    match op {
        CompareOp::Eq => 0b010,
        CompareOp::Ne => 0b101,
        CompareOp::Lt => 0b001,
        CompareOp::Le => 0b011,
        CompareOp::Gt => 0b100,
        CompareOp::Ge => 0b110,
    }
}

/// An operation of [`compute`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    /// +
    Add,
    /// -
    Sub,
    /// *
    Mul,
    /// Unary -.
    Negate,
    /// abs.
    Abs,
}

impl Op {
    /// Whether the operation takes two arguments.
    #[inline]
    pub const fn binary(self) -> bool {
        matches!(self, Self::Add | Self::Sub | Self::Mul)
    }
}

/// The selected rows of each word, with the rows the call reads for them.
fn for_each_word(
    rows: RowMaskView<'_>,
    mut visit: impl FnMut(usize, u64) -> Result<()>,
) -> Result<()> {
    for word in 0..rows.nrows().div_ceil(64) {
        visit(word, rows.word(word))?;
    }
    Ok(())
}

/// Narrow `rows` to the rows where the comparison of two decimals holds:
/// a row with a NULL leaves, a row where either argument is not a decimal
/// leaves too and is set in `rest`, whose other bits are cleared, for the
/// caller to compare by its own means.
///
/// # Errors
///
/// Masks of different row counts fail before any mutation.
pub fn filter(
    op: CompareOp,
    left: &impl Source,
    right: &impl Source,
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    let nrows = rows.as_view().nrows();
    check_rows(nrows, &[rest.as_view().nrows()])?;
    let orders = orders(op);
    for word in 0..nrows.div_ceil(64) {
        let look = rows.as_view().word(word);
        let mut keep = 0;
        let mut other = 0;
        for bit in ones(look) {
            let row = word * 64 + bit;
            match (left.get(row), right.get(row)) {
                (Arg::Null, _) | (_, Arg::Null) => {}
                (Arg::Decimal(left), Arg::Decimal(right)) => {
                    let order = left.compare(right) as i8 + 1;
                    keep |= u64::from((orders >> order) & 1) << bit;
                }
                _ => other |= 1 << bit,
            }
        }
        rows.set_word(word, keep)?;
        rest.set_word(word, other)?;
    }
    Ok(())
}

/// Where [`compute`] writes a batch's results.
pub struct Results<'a> {
    /// A result's value at its scale, by row.
    pub values: &'a mut [MaybeUninit<i64>],
    /// A result's scale, by row.
    pub scales: &'a mut [MaybeUninit<u8>],
    /// The selected rows without a NULL argument.
    pub non_nulls: RowMask<'a>,
    /// The rows of `non_nulls` whose result the call wrote at the caller's
    /// scale, when it asks for one.
    pub decimals: RowMask<'a>,
    /// The rows of `non_nulls` the call left to the caller: an argument
    /// that is not a decimal, a result past 18 digits.
    pub rest: RowMask<'a>,
}

/// An operation over the selected rows: for each row of `non_nulls` not in
/// `rest`, the exact result's value and its scale, the one PostgreSQL's
/// numeric gives it; a result at `scale`, when given, is also set in
/// `decimals`. NULL rows, rows outside the selection
/// and rows of `rest` have unspecified values, which may stay
/// uninitialized; every word of the masks is written.
/// `right` is ignored by the unary operations.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn compute(
    op: Op,
    left: &impl Source,
    right: &impl Source,
    rows: RowMaskView<'_>,
    scale: Option<u32>,
    results: &mut Results<'_>,
) -> Result<()> {
    let nrows = rows.nrows();
    check_rows(
        nrows,
        &[
            results.values.len(),
            results.scales.len(),
            results.non_nulls.as_view().nrows(),
            results.decimals.as_view().nrows(),
            results.rest.as_view().nrows(),
        ],
    )?;
    // A loop for each operation: the choice is made once a call.
    match op {
        Op::Add => compute_with(left, right, rows, scale, results, Decimal::checked_add),
        Op::Sub => compute_with(left, right, rows, scale, results, Decimal::checked_sub),
        Op::Mul => compute_with(left, right, rows, scale, results, Decimal::checked_mul),
        Op::Negate => compute_with(left, &Unary, rows, scale, results, |left, _| {
            Some(left.negate())
        }),
        Op::Abs => compute_with(left, &Unary, rows, scale, results, |left, _| {
            Some(left.abs())
        }),
    }
}

/// The right argument of a unary operation: a placeholder no row reads.
struct Unary;

impl Source for Unary {
    #[inline(always)]
    fn get(&self, _row: usize) -> Arg {
        Arg::Decimal(Decimal { value: 0, scale: 0 })
    }
}

#[inline(always)]
fn compute_with(
    left: &impl Source,
    right: &impl Source,
    rows: RowMaskView<'_>,
    scale: Option<u32>,
    results: &mut Results<'_>,
    apply: impl Fn(Decimal, Decimal) -> Option<Decimal>,
) -> Result<()> {
    for_each_word(rows, |word, look| {
        let (mut present, mut decimals, mut other) = (0, 0, 0);
        for bit in ones(look) {
            let row = word * 64 + bit;
            let result = match (left.get(row), right.get(row)) {
                (Arg::Null, _) | (_, Arg::Null) => continue,
                (Arg::Decimal(left), Arg::Decimal(right)) => apply(left, right),
                _ => None,
            };
            present |= 1 << bit;
            match result {
                Some(result) => {
                    results.values[row].write(result.value);
                    results.scales[row].write(result.scale as u8);
                    if scale == Some(result.scale) {
                        decimals |= 1 << bit;
                    }
                }
                None => other |= 1 << bit,
            }
        }
        results.non_nulls.set_word(word, present)?;
        results.decimals.set_word(word, decimals)?;
        Ok(results.rest.set_word(word, other)?)
    })
}

/// A cast of decimals to integers over the selected rows, rounded half
/// away from zero: each row of `non_nulls` not in `rest` gets its integer;
/// a row that is not a decimal or whose integer `narrow` refuses goes to
/// `rest`.
fn to_int<T: Copy>(
    source: &impl Source,
    rows: RowMaskView<'_>,
    values: &mut [MaybeUninit<T>],
    non_nulls: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
    narrow: impl Fn(i64) -> Option<T>,
) -> Result<()> {
    check_rows(
        rows.nrows(),
        &[
            values.len(),
            non_nulls.as_view().nrows(),
            rest.as_view().nrows(),
        ],
    )?;
    for_each_word(rows, |word, look| {
        let (mut present, mut other) = (0, 0);
        for bit in ones(look) {
            let row = word * 64 + bit;
            match source.get(row) {
                Arg::Null => continue,
                Arg::Decimal(decimal) => match narrow(decimal.round()) {
                    Some(value) => {
                        values[row].write(value);
                    }
                    None => other |= 1 << bit,
                },
                Arg::Other => other |= 1 << bit,
            }
            present |= 1 << bit;
        }
        non_nulls.set_word(word, present)?;
        Ok(rest.set_word(word, other)?)
    })
}

/// The decimals of the selected rows as int4: `non_nulls` gets the rows
/// without NULL, `rest` those of them not a decimal or whose integer
/// passes the int4 range, for the caller to refuse, and each other row its
/// integer, rounded half away from zero, as PostgreSQL's `int4(numeric)`
/// rounds. No other value is written.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn to_int4(
    source: &impl Source,
    rows: RowMaskView<'_>,
    values: &mut [MaybeUninit<i32>],
    non_nulls: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    to_int(source, rows, values, non_nulls, rest, |value| {
        i32::try_from(value).ok()
    })
}

/// The decimals of the selected rows as int8, as [`to_int4`], rounded as
/// PostgreSQL's `int8(numeric)` rounds; every decimal's integer fits.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn to_int8(
    source: &impl Source,
    rows: RowMaskView<'_>,
    values: &mut [MaybeUninit<i64>],
    non_nulls: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    to_int(source, rows, values, non_nulls, rest, Some)
}

/// The bound of a [`Sum`]'s magnitude, 10^36, excluded: a sum stays an
/// exact `i128` with room for any decimal rescaled to its scale.
pub const SUM_BOUND: i128 = LIMIT as i128 * LIMIT as i128;

/// The most rows a [`Sum`] counts: an int64's, which SQL counts in. A sum
/// refuses a term or a sum that would count past it, as it refuses one past
/// its bound, and a call given a sum past it fails.
pub const SUM_COUNT_MOST: u64 = i64::MAX as u64;

/// Whether `value` is below [`SUM_BOUND`] in magnitude. By `unsigned_abs`:
/// `i128::MIN.abs()` overflows, and stays negative in a build without
/// overflow checks, where it would pass a comparison by `abs`.
#[inline(always)]
pub const fn below_bound(value: i128) -> bool {
    value.unsigned_abs() < SUM_BOUND as u128
}

/// A running sum of decimals as PostgreSQL's `sum` and `avg` of numeric keep
/// it: the value at the largest display scale met, below [`SUM_BOUND`] in
/// magnitude, and the rows added.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sum {
    /// The value at `scale`.
    pub value: i128,
    /// The largest display scale of the decimals added, at most 18.
    pub scale: u32,
    /// The decimals added.
    pub count: u64,
}

impl Sum {
    /// Add a decimal at the larger of its scale and the sum's, or return
    /// false, the sum unchanged, when the result or the rescaled sum would
    /// reach [`SUM_BOUND`], the decimal's scale passes 18, or the count is
    /// at [`SUM_COUNT_MOST`].
    #[inline(always)]
    pub fn add(&mut self, decimal: Decimal) -> bool {
        // The invariant the arithmetic below rests on: below the bound, a
        // sum rescaled by up to 10^18 and a decimal of 18 digits rescaled
        // by as much stay far inside an i128.
        debug_assert!(below_bound(self.value), "a sum past its bound");
        if self.count >= SUM_COUNT_MOST {
            return false;
        }
        let term = i128::from(decimal.value);
        let (value, scale) = if decimal.scale == self.scale {
            (self.value + term, self.scale)
        } else if decimal.scale > self.scale {
            if decimal.scale > MAX_READ_SCALE {
                return false;
            }
            let Some(&factor) = POWERS.get((decimal.scale - self.scale) as usize) else {
                return false;
            };
            let factor = i128::from(factor);
            if self.value.unsigned_abs() >= (SUM_BOUND / factor) as u128 {
                return false;
            }
            (self.value * factor + term, decimal.scale)
        } else {
            let Some(&factor) = POWERS.get((self.scale - decimal.scale) as usize) else {
                return false;
            };
            (self.value + term * i128::from(factor), self.scale)
        };
        if !below_bound(value) {
            return false;
        }
        self.value = value;
        self.scale = scale;
        self.count += 1;
        true
    }

    /// Add the sum `value` of `count` values at `scale`, as [`Sum::add`]
    /// adds one: false, the sum unchanged, when the result or the rescaled
    /// sum would reach [`SUM_BOUND`], a term rescaled would overflow, a
    /// scale passes 18, or the count would pass [`SUM_COUNT_MOST`].
    #[inline(always)]
    pub fn add_many(&mut self, value: i128, scale: u32, count: u64) -> bool {
        debug_assert!(below_bound(self.value), "a sum past its bound");
        let Some(rows) = self
            .count
            .checked_add(count)
            .filter(|&rows| rows <= SUM_COUNT_MOST)
        else {
            return false;
        };
        if scale > MAX_READ_SCALE {
            return false;
        }
        let (sum, scale) = if scale == self.scale {
            (self.value.checked_add(value), self.scale)
        } else if scale > self.scale {
            let Some(&factor) = POWERS.get((scale - self.scale) as usize) else {
                return false;
            };
            let factor = i128::from(factor);
            if self.value.unsigned_abs() >= (SUM_BOUND / factor) as u128 {
                return false;
            }
            ((self.value * factor).checked_add(value), scale)
        } else {
            let Some(&factor) = POWERS.get((self.scale - scale) as usize) else {
                return false;
            };
            (
                value
                    .checked_mul(i128::from(factor))
                    .and_then(|term| self.value.checked_add(term)),
                self.scale,
            )
        };
        let Some(sum) = sum.filter(|&sum| below_bound(sum)) else {
            return false;
        };
        self.value = sum;
        self.scale = scale;
        self.count = rows;
        true
    }
}

/// Add the selected rows' decimals to `total`, NULL rows skipped: a row
/// that is not a decimal, or that [`Sum::add`] refuses, goes to `rest`,
/// whose other bits are cleared, for the caller to add by its own means;
/// exact sums add in any order. [`sum_terms`] over the source's
/// arguments as terms.
///
/// # Errors
///
/// Masks of different row counts, or a sum past its bound, of a scale
/// past 18 or of a count past [`SUM_COUNT_MOST`], fail before any mutation.
pub fn sum(
    source: &impl Source,
    rows: RowMaskView<'_>,
    total: &mut Sum,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    sum_terms(&SourceTerms(source), rows, total, rest)
}

/// A source's arguments as terms: a decimal one, anything else one the
/// caller adds.
struct SourceTerms<'s, S>(&'s S);

impl<S: Source> Terms for SourceTerms<'_, S> {
    #[inline(always)]
    fn term(&self, row: usize) -> Term {
        match self.0.get(row) {
            Arg::Null => Term::Null,
            Arg::Decimal(decimal) => Term::Decimal(decimal),
            _ => Term::Other,
        }
    }
}

/// Add the selected rows' terms to `total`, as [`Sum::add`] adds them one
/// by one, NULL rows skipped: the rows a source hands over in bulk
/// ([`Terms::fold_decimals`]) a word at a time, the others term by term, an
/// integer as a sum of one at scale 0 ([`Sum::add_many`]). A row whose term
/// is neither a decimal nor an integer, or that the sum refuses at its
/// bound, goes to `rest`, whose other bits are cleared, for the caller to
/// add by its own means. Near the bound the rows refused depend on the order
/// in which rows are added, and `total` with them; the sum of `total` and
/// the rows of `rest` does not.
///
/// # Errors
///
/// Masks of different row counts, a sum past its bound, of a scale past 18
/// or of a count past [`SUM_COUNT_MOST`], fail before any mutation. A
/// [`DecimalWord`] of rows that were not asked for or of a scale past 18
/// fails the call too, with `total` as it was; words of `rest` before the
/// fault may have changed. Nothing else a source must keep is checked
/// ([`Terms::fold_decimals`]).
pub fn sum_terms(
    terms: &impl Terms,
    rows: RowMaskView<'_>,
    total: &mut Sum,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    check_rows(rows.nrows(), &[rest.as_view().nrows()])?;
    ensure!(
        below_bound(total.value) && total.scale <= MAX_READ_SCALE && total.count <= SUM_COUNT_MOST,
        "a decimal sum past its bound"
    );
    let mut sum = *total;
    for_each_word(rows, |word, look| {
        // At most 64 values of an i64 each: the bulk sum stays far inside
        // an i128, and the sum's bound is checked when it is taken.
        let mut bulk = 0_i128;
        let mut taken = 0_u64;
        if let Some(folded) = terms.fold_decimals(word, look, |_, value| {
            bulk += i128::from(value);
        }) {
            ensure!(
                folded.rows & !look == 0 && folded.scale <= MAX_READ_SCALE,
                "a source handed over rows it was not asked for"
            );
            if sum.add_many(bulk, folded.scale, u64::from(folded.rows.count_ones())) {
                taken = folded.rows;
            }
        }
        let mut other = 0;
        for bit in ones(look & !taken) {
            match terms.term(word * 64 + bit) {
                Term::Null => {}
                Term::Decimal(decimal) if sum.add(decimal) => {}
                Term::Integer(value) if add_integer(&mut sum, value) => {}
                _ => other |= 1 << bit,
            }
        }
        Ok(rest.set_word(word, other)?)
    })?;
    *total = sum;
    Ok(())
}

/// An integer taken alone into a sum, as a sum of one at scale 0: only a
/// row after its word's bulk sum was refused at the bound comes here.
#[cold]
#[inline(never)]
fn add_integer(sum: &mut Sum, value: i64) -> bool {
    sum.add_many(i128::from(value), 0, 1)
}

/// `max` (or `min`, `max` false) of the selected rows' decimals, as
/// PostgreSQL's `numeric_larger` and `numeric_smaller` keep it: a later row
/// of an equal value takes the place of an earlier one, so the batch's
/// extreme takes the place of `state`, the decimal extreme of the rows
/// before the batch, when it equals it. The last row that holds the batch's extreme
/// and its decimal are returned, `None` when no decimal beats `state`.
/// A row that is neither NULL nor a decimal (NaN, an infinity, a longer
/// value) goes to `rest`, whose other bits are cleared, for the caller to
/// compare by its own means, with the row returned too: such a value
/// may equal a decimal.
///
/// The rows of a word a source hands over in bulk, decimals of one scale
/// ([`Terms::fold_decimals`]), compare by their values alone, equal values
/// of one scale being the same numeric. A word with any other row that is
/// not NULL goes row by row, so that equal values of other scales keep
/// their rows' order.
///
/// # Errors
///
/// Masks of different row counts fail before any mutation. A [`DecimalWord`]
/// of rows that were not asked for, or whose extreme is no [`Decimal`],
/// fails the call too; words of `rest` before the fault may have changed.
/// Nothing else a source must keep is checked ([`Terms::fold_decimals`]).
pub fn extreme(
    terms: &impl Terms,
    rows: RowMaskView<'_>,
    max: bool,
    state: Option<Decimal>,
    rest: &mut RowMask<'_>,
) -> Result<Option<(usize, Decimal)>> {
    check_rows(rows.nrows(), &[rest.as_view().nrows()])?;
    if max {
        extreme_of::<true>(terms, rows, state, rest)
    } else {
        extreme_of::<false>(terms, rows, state, rest)
    }
}

/// [`extreme`] for `max` or `min`.
#[inline(always)]
fn extreme_of<const MAX: bool>(
    terms: &impl Terms,
    rows: RowMaskView<'_>,
    state: Option<Decimal>,
    rest: &mut RowMask<'_>,
) -> Result<Option<(usize, Decimal)>> {
    // Whether `decimal` takes the place of `best`: it beats it or equals it.
    let takes = |decimal: Decimal, best: Option<Decimal>| {
        best.is_none_or(|best| {
            decimal.compare(best)
                != if MAX {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
        })
    };
    let mut best = state;
    let mut found = None;
    for_each_word(rows, |word, look| {
        let mut top = if MAX { i64::MIN } else { i64::MAX };
        let mut top_bit = 0;
        let folded = terms.fold_decimals(word, look, |bit, value| {
            if if MAX { value >= top } else { value <= top } {
                top = value;
                top_bit = bit;
            }
        });
        let (handed, scale) = folded.map_or((0, 0), |folded| (folded.rows, folded.scale));
        ensure!(
            handed & !look == 0,
            "a source handed over rows it was not asked for"
        );
        if ones(look & !handed).all(|bit| terms.term(word * 64 + bit) == Term::Null) {
            if handed != 0 {
                let decimal = Decimal::new(top, scale).ok_or_else(|| {
                    anyhow::anyhow!("a source handed over a value past a decimal")
                })?;
                if takes(decimal, best) {
                    best = Some(decimal);
                    found = Some(word * 64 + top_bit);
                }
            }
            return Ok(rest.set_word(word, 0)?);
        }
        let mut other = 0;
        for bit in ones(look) {
            let row = word * 64 + bit;
            match terms.term(row) {
                Term::Null => {}
                Term::Decimal(decimal) => {
                    if takes(decimal, best) {
                        best = Some(decimal);
                        found = Some(row);
                    }
                }
                Term::Special(_) | Term::Integer(_) | Term::Other => other |= 1 << bit,
            }
        }
        Ok(rest.set_word(word, other)?)
    })?;
    Ok(found.zip(best))
}

/// A value of a decimal type that is not a number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Special {
    /// NaN.
    NaN,
    /// +Infinity.
    PositiveInfinity,
    /// -Infinity.
    NegativeInfinity,
}

/// A row's argument of a sum, an average or an extreme.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Term {
    /// SQL NULL: skipped.
    Null,
    /// A decimal, an integer of at most 18 digits being one at scale 0.
    Decimal(Decimal),
    /// NaN or an infinity, which no [`Sum`] holds.
    Special(Special),
    /// A value the caller must take by its own means: a longer value, a
    /// stored form not read in place.
    Other,
    /// An integer past 18 digits, at scale 0, which only a sum takes: no
    /// [`Decimal`] holds it. Last, so that the others keep their tags.
    Integer(i64),
}

/// The rows of a word whose terms a source hands over in bulk, none of
/// which is NULL: decimals of one scale or, at scale 0, integers of any
/// size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecimalWord {
    /// The rows, among those asked for.
    pub rows: u64,
    /// Their scale, at most [`MAX_READ_SCALE`]; a sum takes it without rows
    /// too.
    pub scale: u32,
}

/// The terms of a batch by row, as [`Source`] gives arguments. The batch
/// functions ask only for selected rows, and may ask for one twice, in bulk
/// or alone: a source gives the same term each time.
pub trait Terms {
    /// The term of a row.
    fn term(&self, row: usize) -> Term;

    /// Of the rows `rows` of word `index`, hand those whose terms are
    /// decimals of one scale, or at scale 0 integers of any size, to `add`,
    /// the row's bit and value, in bulk and in the order of the rows, on
    /// which the last of equal values rests ([`extreme`]): the term
    /// [`Terms::term`] would give such a row is `Decimal` of that value and
    /// scale, or `Integer` of that value. The rows handed and their scale
    /// are returned; the other rows go through [`Terms::term`]. `None` hands
    /// over none. The sums take both; [`extreme`] takes decimals alone, and
    /// its sources hand over no integers. The batch functions rely on all of
    /// this: a source that breaks it gets a wrong result or an error.
    #[inline(always)]
    fn fold_decimals(
        &self,
        index: usize,
        rows: u64,
        add: impl FnMut(usize, i64),
    ) -> Option<DecimalWord>
    where
        Self: Sized,
    {
        let _ = (index, rows, add);
        None
    }
}

/// The scales [`read`] keeps.
pub enum Scales<'a> {
    /// One scale, the first decimal's when `None`; decimals of other scales
    /// are not taken. The scale taken is left here.
    Uniform(&'a mut Option<u32>),
    /// Every decimal, its scale by row.
    ByRow(&'a mut [MaybeUninit<u8>]),
}

/// Read the selected rows as decimals: a row taken gets its value in
/// `values`, its scale by `scales`, and its bit set in `decimals`; every
/// other selected row (NULL, not a decimal, of another scale) gets its bit
/// cleared and its value left as it was. Bits of rows outside the
/// selection are kept.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn read(
    source: &impl Source,
    rows: RowMaskView<'_>,
    mut scales: Scales<'_>,
    values: &mut [MaybeUninit<i64>],
    decimals: &mut RowMask<'_>,
) -> Result<()> {
    let by_row = match &scales {
        Scales::Uniform(_) => values.len(),
        Scales::ByRow(scales) => scales.len(),
    };
    check_rows(
        rows.nrows(),
        &[values.len(), by_row, decimals.as_view().nrows()],
    )?;
    // A loop for each way of keeping scales: the choice is made once a call.
    match &mut scales {
        Scales::Uniform(scale) => {
            // A local the loop keeps in a register, written back once.
            let mut taken = **scale;
            let result = read_with(source, rows, values, decimals, |_, decimal| match taken {
                Some(scale) => scale == decimal.scale,
                None => {
                    taken = Some(decimal.scale);
                    true
                }
            });
            **scale = taken;
            result
        }
        Scales::ByRow(scales) => read_with(source, rows, values, decimals, |row, decimal| {
            scales[row].write(decimal.scale as u8);
            true
        }),
    }
}

/// [`read`] with `take` deciding whether a row's decimal is taken.
#[inline(always)]
fn read_with(
    source: &impl Source,
    rows: RowMaskView<'_>,
    values: &mut [MaybeUninit<i64>],
    decimals: &mut RowMask<'_>,
    mut take: impl FnMut(usize, Decimal) -> bool,
) -> Result<()> {
    for_each_word(rows, |word, selected| {
        let look = selected;
        let mut found = 0;
        for bit in ones(look) {
            let row = word * 64 + bit;
            let Arg::Decimal(decimal) = source.get(row) else {
                continue;
            };
            if take(row, decimal) {
                values[row].write(decimal.value);
                found |= 1 << bit;
            }
        }
        let kept = decimals.as_view().word(word) & !selected;
        Ok(decimals.set_word(word, kept | found)?)
    })
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use tessera_testing::{decimal_parts, property};

    use super::*;

    /// Decimals leaning to the digit edges at a scale up to `max_scale`.
    fn decimals(max_scale: u32) -> impl Strategy<Value = Vec<Decimal>> {
        let decimal =
            decimal_parts(max_scale).prop_map(|(value, scale)| Decimal::new(value, scale).unwrap());
        proptest::collection::vec(decimal, 0..256)
    }

    /// The exact result of an operation over i128, or `None` past 18
    /// digits, by the definitions of `add_var` and `mul_var`.
    fn reference(op: Op, left: Decimal, right: Decimal) -> Option<Decimal> {
        let at = |decimal: Decimal, scale: u32| {
            i128::from(decimal.value) * 10_i128.pow(scale - decimal.scale)
        };
        let scale = left.scale.max(right.scale);
        let (value, scale) = match op {
            Op::Add => (at(left, scale) + at(right, scale), scale),
            Op::Sub => (at(left, scale) - at(right, scale), scale),
            Op::Mul => (
                i128::from(left.value) * i128::from(right.value),
                left.scale + right.scale,
            ),
            Op::Negate => (-i128::from(left.value), left.scale),
            Op::Abs => (i128::from(left.value).abs(), left.scale),
        };
        if value.abs() >= i128::from(LIMIT) || scale > MAX_SCALE {
            return None;
        }
        Decimal::new(value as i64, scale)
    }

    fn apply(op: Op, left: Decimal, right: Decimal) -> Option<Decimal> {
        match op {
            Op::Add => left.checked_add(right),
            Op::Sub => left.checked_sub(right),
            Op::Mul => left.checked_mul(right),
            Op::Negate => Some(left.negate()),
            Op::Abs => Some(left.abs()),
        }
    }

    #[test]
    fn operations_are_exact() {
        let pairs = (decimals(MAX_READ_SCALE), decimals(MAX_READ_SCALE));
        property(pairs, |(lefts, rights)| -> Result<()> {
            for (left, right) in lefts.into_iter().zip(rights) {
                operation_is_exact(left, right);
            }
            Ok(())
        });
    }

    fn operation_is_exact(left: Decimal, right: Decimal) {
        let scale = left.scale.max(right.scale);
        let expected = (i128::from(left.value) * 10_i128.pow(scale - left.scale))
            .cmp(&(i128::from(right.value) * 10_i128.pow(scale - right.scale)));
        assert_eq!(left.compare(right), expected, "{left:?} {right:?}");
        for op in [Op::Add, Op::Sub, Op::Mul, Op::Negate, Op::Abs] {
            assert_eq!(
                apply(op, left, right),
                reference(op, left, right),
                "{op:?} {left:?} {right:?}"
            );
        }
    }

    #[test]
    fn wide_gaps_of_scale_order_and_add_exactly() {
        let one = Decimal::new(1, 0).unwrap();
        let tiny = Decimal::new(-(LIMIT - 1), 36).unwrap();
        let small = Decimal::new(LIMIT - 1, 18).unwrap();
        assert_eq!(one.compare(tiny), Ordering::Greater);
        assert_eq!(tiny.compare(one), Ordering::Less);
        assert_eq!(Decimal::new(-1, 0).unwrap().compare(tiny), Ordering::Less);
        assert_eq!(Decimal::new(0, 0).unwrap().compare(tiny), Ordering::Greater);
        assert_eq!(one.checked_add(tiny), None);
        assert_eq!(one.checked_sub(small), Decimal::new(1, 18));
        assert_eq!(Decimal::new(0, 0).unwrap().checked_add(tiny), Some(tiny));
        assert_eq!(small.checked_mul(small), None);
        assert_eq!(
            Decimal::new(3, 18)
                .unwrap()
                .checked_mul(Decimal::new(2, 18).unwrap()),
            Decimal::new(6, 36)
        );
        assert_eq!(
            Decimal::new(1, 19)
                .unwrap()
                .checked_mul(Decimal::new(1, 18).unwrap()),
            None
        );
    }

    #[test]
    fn sums_rescale_and_stop_at_the_bound() {
        let mut sum = Sum::default();
        assert!(sum.add(Decimal::new(15, 1).unwrap()));
        assert!(sum.add(Decimal::new(-3, 0).unwrap()));
        assert!(sum.add(Decimal::new(25, 3).unwrap()));
        // 1.5 - 3 + 0.025 at scale 3.
        assert_eq!((sum.value, sum.scale, sum.count), (-1475, 3, 3));
        let mut big = Sum {
            value: SUM_BOUND - 1,
            scale: 0,
            count: 1,
        };
        assert!(!big.add(Decimal::new(1, 0).unwrap()));
        // Rescaling past the bound is refused, the sum left as it was.
        assert!(!big.add(Decimal::new(-1, 1).unwrap()));
        assert_eq!((big.value, big.scale, big.count), (SUM_BOUND - 1, 0, 1));
        assert!(big.add(Decimal::new(-1, 0).unwrap()));
        let mut wide = Sum {
            value: LIMIT as i128 - 1,
            scale: 0,
            count: 0,
        };
        assert!(wide.add(Decimal::new(LIMIT - 1, 18).unwrap()));
        assert_eq!(
            wide.value,
            (LIMIT as i128 - 1) * LIMIT as i128 + LIMIT as i128 - 1
        );
        assert!(!wide.add(Decimal::new(1, 36).unwrap()));
        // A scale past 18 is refused whatever the sum's scale.
        let mut scaled = Sum {
            value: 5,
            scale: 3,
            count: 1,
        };
        assert!(!scaled.add(Decimal::new(1, 20).unwrap()));
        assert_eq!((scaled.value, scaled.scale), (5, 3));
    }

    /// A batch of no rows: the checks on the way in alone.
    struct NoRows;

    impl Terms for NoRows {
        fn term(&self, _: usize) -> Term {
            Term::Null
        }
    }

    #[test]
    fn a_sum_of_i128_min_is_refused() {
        // On the way in: by abs its magnitude would stay negative in a
        // release build and pass.
        let mut total = Sum {
            value: i128::MIN,
            scale: 0,
            count: 0,
        };
        let rows = RowMaskView::try_new(0, &[]).unwrap();
        let mut none = [0_u64; 0];
        let mut rest = RowMask::try_new(0, &mut none).unwrap();
        assert!(sum_terms(&NoRows, rows, &mut total, &mut rest).is_err());
        // A state of scale 18 and a sum at scale 0 rescaled to it that land
        // exactly on i128::MIN, which both checked operations allow.
        let start = Sum {
            value: -687_303_715_884_105_728,
            scale: 18,
            count: 1,
        };
        let mut sum = start;
        assert!(!sum.add_many(-170_141_183_460_469_231_731, 0, 19));
        assert_eq!(sum, start);
    }

    #[test]
    fn a_sum_counts_within_an_int64() {
        let one = Decimal::new(1, 0).unwrap();
        let at = |count| Sum {
            value: 0,
            scale: 0,
            count,
        };
        // At the most: every way in refused, the sum as it was.
        let mut full = at(SUM_COUNT_MOST);
        assert!(!full.add(one));
        assert!(!full.add_many(1, 0, 1));
        assert_eq!(full, at(SUM_COUNT_MOST));
        // One short: one more taken, then none.
        let mut near = at(SUM_COUNT_MOST - 1);
        assert!(near.add(one));
        assert_eq!(near.count, SUM_COUNT_MOST);
        assert!(!near.add(one));
        let mut many = at(SUM_COUNT_MOST - 5);
        assert!(!many.add_many(10, 0, 6));
        assert!(many.add_many(10, 0, 5));
        assert_eq!((many.value, many.count), (10, SUM_COUNT_MOST));
        // A count no entry lets in still cannot wrap.
        let mut wide = at(u64::MAX);
        assert!(!wide.add_many(1, 0, 1));
        // On the way in, past the most.
        let mut past = at(SUM_COUNT_MOST + 1);
        let rows = RowMaskView::try_new(0, &[]).unwrap();
        let mut none = [0_u64; 0];
        let mut rest = RowMask::try_new(0, &mut none).unwrap();
        assert!(sum_terms(&NoRows, rows, &mut past, &mut rest).is_err());
    }

    #[test]
    fn rounds_half_away_from_zero() {
        for (value, scale, whole) in [
            (25, 1, 3),
            (-25, 1, -3),
            (24, 1, 2),
            (-24, 1, -2),
            (5, 0, 5),
            (499_999, 6, 0),
            (500_000, 6, 1),
            (-500_000, 6, -1),
            (LIMIT - 1, 18, 1),
            (LIMIT - 1, 0, LIMIT - 1),
            (LIMIT - 1, 19, 0),
            (-(LIMIT - 1), 36, 0),
        ] {
            assert_eq!(
                Decimal::new(value, scale).unwrap().round(),
                whole,
                "{value} {scale}"
            );
        }
    }
}
