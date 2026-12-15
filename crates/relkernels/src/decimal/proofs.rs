//! Kani proofs of the arithmetic of integer sums: a term or a word's bulk
//! sum of an int8 column, at scale 0, into a sum below the bound, of any
//! count, at each scale a state may have. For every such state and term
//! the sum never panics, takes the term exactly when the exact sum, the
//! term rescaled to the state's scale, fits an `i128` and is below the
//! bound, `i128::MIN` among the sums refused, and the count with the rows
//! stays within an int64's, and a refused term leaves the state as it
//! was. The scale is a literal in each harness, so that the power of ten
//! is a constant: Kani does not finish a product of two unknowns.

use super::{Decimal, POWERS, SUM_BOUND, SUM_COUNT_MOST, Sum, below_bound};

/// The most a word's bulk sum of an int8 column reaches in magnitude: 64
/// values of 2^63.
const BULK_MOST: u128 = 64 << 63;

/// A state below the bound at `scale`, of any count, even one no entry
/// point lets in.
fn state(scale: u32) -> Sum {
    let value: i128 = kani::any();
    kani::assume(below_bound(value));
    Sum {
        value,
        scale,
        count: kani::any(),
    }
}

/// Whether a count has room for `rows` more within an int64's.
fn counts(count: u64, rows: u64) -> bool {
    count
        .checked_add(rows)
        .is_some_and(|total| total <= SUM_COUNT_MOST)
}

/// The exact sum of `sum` and `term` at scale 0, the term rescaled to the
/// sum's scale, or `None` past an `i128`.
fn exact(sum: Sum, term: i128) -> Option<i128> {
    let factor = i128::from(POWERS[sum.scale as usize]);
    term.checked_mul(factor)?.checked_add(sum.value)
}

/// [`Sum::add_many`] of a bulk sum of `rows` values at scale 0 into a state
/// at `scale`.
fn bulk_into(scale: u32) {
    let rows: u64 = kani::any();
    kani::assume((1..=64).contains(&rows));
    let start = state(scale);
    let term: i128 = kani::any();
    kani::assume(term.unsigned_abs() <= BULK_MOST);
    let mut sum = start;
    let taken = sum.add_many(term, 0, rows);
    let exact = exact(start, term);
    assert!(taken == (exact.is_some_and(below_bound) && counts(start.count, rows)));
    if taken {
        assert!(Some(sum.value) == exact && sum.scale == scale);
        assert!(sum.count == start.count + rows);
    } else {
        assert!(sum == start);
    }
    kani::cover!(taken);
    kani::cover!(!taken && exact.is_some_and(below_bound));
    kani::cover!(!taken && exact.is_some() && counts(start.count, rows));
}

macro_rules! bulk_proofs {
    ($($name:ident: $scale:literal;)*) => {
        $(
            #[kani::proof]
            fn $name() {
                bulk_into($scale);
            }
        )*
    };
}

bulk_proofs! {
    a_bulk_sum_into_scale_0: 0;
    a_bulk_sum_into_scale_1: 1;
    a_bulk_sum_into_scale_2: 2;
    a_bulk_sum_into_scale_3: 3;
    a_bulk_sum_into_scale_4: 4;
    a_bulk_sum_into_scale_5: 5;
    a_bulk_sum_into_scale_6: 6;
    a_bulk_sum_into_scale_7: 7;
    a_bulk_sum_into_scale_8: 8;
    a_bulk_sum_into_scale_9: 9;
    a_bulk_sum_into_scale_10: 10;
    a_bulk_sum_into_scale_11: 11;
    a_bulk_sum_into_scale_12: 12;
    a_bulk_sum_into_scale_13: 13;
    a_bulk_sum_into_scale_14: 14;
    a_bulk_sum_into_scale_15: 15;
    a_bulk_sum_into_scale_16: 16;
    a_bulk_sum_into_scale_17: 17;
    a_bulk_sum_into_scale_18: 18;
}

/// Into a state of scale 18, the one scale where a bulk sum can land
/// exactly on `i128::MIN`, both checked operations allow that sum, and the
/// bound refuses it.
#[kani::proof]
fn a_bulk_sum_landing_on_i128_min_is_refused() {
    let start = state(18);
    let term: i128 = kani::any();
    kani::assume(term.unsigned_abs() <= BULK_MOST);
    kani::assume(exact(start, term) == Some(i128::MIN));
    let mut sum = start;
    assert!(!sum.add_many(term, 0, 1));
    assert!(sum == start);
    kani::cover!(sum == start);
}

/// [`Sum::add`] of a decimal at scale 0 into a state at scale 0, of any
/// count: taken exactly when the sum stays below the bound and the count
/// below an int64's most, the sum and count exact; refused, the state as
/// it was.
#[kani::proof]
fn a_decimal_counts_within_an_int64() {
    let start = state(0);
    let value: i64 = kani::any();
    let Some(decimal) = Decimal::new(value, 0) else {
        return;
    };
    let mut sum = start;
    let taken = sum.add(decimal);
    let exact = start.value + i128::from(value);
    assert!(taken == (below_bound(exact) && counts(start.count, 1)));
    if taken {
        assert!(sum.value == exact && sum.count == start.count + 1);
    } else {
        assert!(sum == start);
    }
    kani::cover!(taken);
    kani::cover!(!taken && below_bound(exact));
}

/// The bound by `unsigned_abs`: every `i128`, `i128::MIN` among them, is
/// below it exactly when its magnitude is.
#[kani::proof]
fn the_bound_measures_every_i128() {
    let value: i128 = kani::any();
    let magnitude = if value < 0 {
        (value as u128).wrapping_neg()
    } else {
        value as u128
    };
    assert!(below_bound(value) == (magnitude < SUM_BOUND as u128));
    kani::cover!(value == i128::MIN);
}
