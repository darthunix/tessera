//! The proofs by Kani of the move of a fragment's offsets: `cargo kani
//! -p tessera-parquet`.

use super::moved;

/// For any offset read from a tail, any size, any place of the body and
/// any length of it: an offset before the body, or a span that passes
/// its end, is refused; one inside lands at exactly `offset − 4 + base`,
/// its whole span inside `[base, base + body_len)`, below the format's
/// largest offset.
#[kani::proof]
fn an_offset_moves_inside_its_range_or_is_refused() {
    let offset: i64 = kani::any();
    let size: u64 = kani::any();
    let base: u64 = kani::any();
    let body_len: u64 = kani::any();
    let (o, s, b, l) = (
        i128::from(offset),
        i128::from(size),
        i128::from(base),
        i128::from(body_len),
    );
    let inside = o >= 4 && o + s <= 4 + l && b + l <= i128::from(i64::MAX);
    match moved(offset, size, base, body_len) {
        Some(at) => {
            assert!(inside);
            let at = i128::from(at);
            assert!(at == o - 4 + b);
            assert!(at >= b && at + s <= b + l);
        }
        None => assert!(!inside),
    }
}
