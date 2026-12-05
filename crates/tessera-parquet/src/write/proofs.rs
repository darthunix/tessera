//! The proofs by Kani of the writer's own arithmetic: `cargo kani -p
//! tessera-parquet` runs them. The shape of a portion: for up to three
//! rows over an arena of up to eight bytes, any offsets and any masks,
//! the checks accept a portion exactly when its offsets do not go down
//! and end inside the arena and its mask has the words of its rows with
//! no bit past them, and the bytes of each row of an accepted portion lie
//! inside the arena, one row after another, so that a column's bytes are
//! the sum of its rows'. The buffers of a write: for any count of rows a
//! portion's words can hold and any count of bytes, the sizes given to
//! `WritePlan::write` are those its documentation asks, and none
//! overflows. Longer portions are the property test's; `ArrowWriter`,
//! Arrow's arrays and `datum-arrow`'s conversions are past what Kani
//! unwinds, and their tests' and their own proofs'.

use super::{Buffers, mask_fits, offsets_fit, row_bytes, span};

#[kani::proof]
#[kani::unwind(5)]
fn a_portion_is_accepted_exactly_when_its_shape_holds() {
    let rows: usize = kani::any();
    kani::assume(rows <= 3);
    let arena: [u8; 8] = kani::any();
    let arena_len: usize = kani::any();
    kani::assume(arena_len <= arena.len());
    let arena = &arena[..arena_len];
    let offsets: [u32; 4] = kani::any();
    let offsets_len: usize = kani::any();
    kani::assume(offsets_len <= offsets.len());
    let offsets = &offsets[..offsets_len];
    let fits = offsets_len > rows
        && (0..rows).all(|r| offsets[r] <= offsets[r + 1])
        && offsets[rows] as usize <= arena_len;
    assert_eq!(offsets_fit(offsets, rows, arena_len), fits);
    kani::cover!(
        fits && rows == 3 && offsets[0] > 0,
        "three rows past the arena's start"
    );
    kani::cover!(
        !fits && offsets_len > rows,
        "offsets that go down or past the arena"
    );
    if fits {
        let mut sum = 0;
        for r in 0..rows {
            let bytes = row_bytes(arena, offsets, r);
            let start = offsets[r] as usize;
            // Inside the arena, at the row's place, and ended where the
            // next begins.
            assert!(start + bytes.len() <= arena_len);
            assert_eq!(bytes.as_ptr(), arena[start..].as_ptr());
            assert_eq!(start + bytes.len(), offsets[r + 1] as usize);
            sum += bytes.len();
        }
        assert_eq!(span(offsets, rows), sum);
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn a_mask_is_accepted_exactly_when_it_has_no_bit_past_its_rows() {
    let rows: usize = kani::any();
    kani::assume(rows <= 128);
    let mask: [u64; 2] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= mask.len());
    let mask = &mask[..len];
    let bit: usize = kani::any();
    kani::assume(bit < 128);
    let accepted = mask_fits(mask, rows);
    kani::cover!(
        accepted && rows == 65 && mask[1] == 1,
        "a row of a second word"
    );
    kani::cover!(!accepted && len == 2 && rows == 65, "a bit past the rows");
    // Too short a mask is refused; any bit past the rows refuses it.
    if len * 64 < rows {
        assert!(!accepted);
    } else if bit >= rows && bit < len * 64 && mask[bit / 64] >> (bit % 64) & 1 == 1 {
        assert!(!accepted);
    }
    // A mask long enough whose words past the rows are clear is taken.
    if len * 64 >= rows {
        let clear = (0..len).all(|w| {
            let first = w * 64;
            let past = if rows <= first {
                u64::MAX
            } else if rows - first >= 64 {
                0
            } else {
                u64::MAX << (rows - first)
            };
            mask[w] & past == 0
        });
        assert_eq!(accepted, clear);
    }
}

#[kani::proof]
fn the_buffers_of_a_write_are_the_plan_s_sizes() {
    let rows: usize = kani::any();
    // A portion's words exist: its rows fit in the address space.
    kani::assume(rows <= isize::MAX as usize / 8);
    let bytes: usize = kani::any();
    let sizes = Buffers::of(rows, bytes);
    // `WritePlan::write` asks `count` values, `count + 1` offsets, the
    // bytes of the values, and a bit for each value, rounded up to a byte.
    assert_eq!(sizes.values, rows);
    assert_eq!(sizes.offsets, rows + 1);
    assert_eq!(sizes.data, bytes);
    assert!(sizes.bits * 8 >= rows && sizes.bits * 8 < rows + 8);
}
