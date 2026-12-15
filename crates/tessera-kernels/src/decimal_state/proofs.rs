//! Kani proofs of an integer taken into the words of a sum's state: for
//! every state below the bound, of any count and flags, and every integer,
//! the words take it as the decoded state does, exactly when the sum
//! stays below the bound and the count within an int64's, and a refused
//! one leaves them as they were. The scale is a literal in each harness,
//! so that the power of ten is a constant.

use crate::decimal::{POWERS, SUM_COUNT_MOST, Sum, SumState, Term, below_bound};

/// A sum below the bound at `scale`, of any count, even one no entry
/// point lets in.
fn sum(scale: u32) -> Sum {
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

/// [`SumState::add_to`] of an integer term into a state's words at `scale`,
/// as the decoded state takes it.
fn integer_in_place(scale: u32) {
    let start = SumState {
        sum: sum(scale),
        nan: kani::any(),
        positive_infinity: kani::any(),
        negative_infinity: kani::any(),
    };
    let value: i64 = kani::any();
    let term = Term::Integer(value);
    let mut words = start.to_words();
    let mut decoded = start;
    let taken = SumState::add_to(&mut words, term);
    assert!(taken == decoded.add(term));
    assert!(words == decoded.to_words());
    let exact = exact(start.sum, i128::from(value));
    assert!(taken == (exact.is_some_and(below_bound) && counts(start.sum.count, 1)));
    let after = SumState::from_words(words);
    if taken {
        assert!(Some(after.sum.value) == exact && after.sum.scale == scale);
        assert!(after.sum.count == start.sum.count + 1);
    } else {
        assert!(after == start);
    }
    kani::cover!(taken);
    kani::cover!(!taken);
}

/// In place at scale 0, the fast path of the words: an integer taken as
/// the decoded state takes it.
#[kani::proof]
fn an_integer_in_place_at_scale_0() {
    integer_in_place(0);
}

/// In place at another scale, the words decoded and the term taken by
/// [`Sum::add_many`], whose arithmetic the proofs of
/// [`crate::decimal`] cover at every scale: one scale shows the path.
#[kani::proof]
fn an_integer_in_place_at_scale_1() {
    integer_in_place(1);
}
