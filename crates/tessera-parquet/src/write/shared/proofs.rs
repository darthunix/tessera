//! The proofs by Kani of a reservation's arithmetic: `cargo kani -p
//! tessera-parquet`.

use super::{LIMIT, end_of};

/// For any first byte, length and limit, a range given ends at its start
/// plus its length, at or below the limit, and one is refused exactly
/// where that end would pass the limit or wrap.
#[kani::proof]
fn a_reservation_never_wraps_or_passes_the_limit() {
    let old: u64 = kani::any();
    let len: u64 = kani::any();
    let limit: u64 = kani::any();
    match end_of(old, len, limit) {
        Some(end) => {
            assert!(u128::from(end) == u128::from(old) + u128::from(len));
            assert!(end <= limit);
            assert!(end >= old);
        }
        None => assert!(u128::from(old) + u128::from(len) > u128::from(limit)),
    }
    // The format's limit: a range ending there is given, one past refused.
    kani::assume(old <= LIMIT);
    assert!(end_of(old, LIMIT - old, LIMIT) == Some(LIMIT));
    assert!(end_of(old, LIMIT - old + 1, LIMIT).is_none());
}
