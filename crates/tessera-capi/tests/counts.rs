//! The filters of counts through the C entry points, called as C would
//! call them, against the crate's calls.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test reports a failure by panicking"
)]

use anyhow::Result;
use tessera_capi::c::{
    Code, Mask, Status, tess_counts_add_counters, tess_counts_add_twice,
    tess_counts_counters_bytes, tess_counts_probe_counters, tess_counts_probe_twice,
    tess_counts_twice_words,
};
use tessera_core::{RowMask, RowMaskView};
use tessera_kernels::table::counts;

/// Rows of the batch: hash `row % 5` repeated, so that hash 0 has three
/// rows of the selected ones, 1 to 4 fewer.
const NROWS: usize = 12;

fn hashes() -> Vec<u64> {
    (0..NROWS as u64)
        .map(|row| (row % 5) * 0x1_0000_0001)
        .collect()
}

/// Every row but rows 3 and 7.
const SELECTED: u64 = ((1 << NROWS) - 1) & !(1 << 3) & !(1 << 7);

fn mask(bits: &mut u64) -> Mask {
    Mask {
        nrows: NROWS as i32,
        bits: bits as *mut u64,
    }
}

#[test]
fn the_count_filter_entry_points_size_fill_and_probe() -> Result<()> {
    let hashes = hashes();
    let mut status = Status::new();
    // SAFETY: local buffers of the declared sizes, aliased by nothing
    // else, throughout this test.
    unsafe {
        for (limit, expect) in [(1024, 1024), (1 << 20, 1 << 20), (0, 64)] {
            let mut bytes = 0;
            let code = tess_counts_counters_bytes(limit, &raw mut bytes, &raw mut status);
            assert_eq!((code, bytes), (Code::Ok, expect), "counters within {limit}");
            assert_eq!(bytes, counts::counters_within(limit));
            let mut nwords = 0;
            let code = tess_counts_twice_words(1000, limit, &raw mut nwords, &raw mut status);
            assert_eq!(code, Code::Ok);
            assert_eq!(
                nwords,
                counts::twice_within(1000, limit),
                "twice within {limit}"
            );
        }

        let mut counters = vec![0u8; 1024];
        let mut twice = vec![0u64; counts::twice_within(1000, 1 << 20)];
        let mut selected = SELECTED;
        let rows = mask(&mut selected);
        let code = tess_counts_add_counters(
            counters.as_mut_ptr(),
            counters.len(),
            hashes.as_ptr(),
            &raw const rows,
            &raw mut status,
        );
        assert_eq!(code, Code::Ok);
        let code = tess_counts_add_twice(
            twice.as_mut_ptr(),
            twice.len(),
            hashes.as_ptr(),
            &raw const rows,
            &raw mut status,
        );
        assert_eq!(code, Code::Ok);

        // The same adds through the crate give the same filters.
        let mut ours_counters = vec![0u8; 1024];
        let mut ours_twice = vec![0u64; twice.len()];
        let words = [SELECTED];
        let view = RowMaskView::try_new(NROWS, &words)?;
        counts::add_counters(&mut ours_counters, &hashes, &view)?;
        counts::add_twice(&mut ours_twice, &hashes, &view)?;
        assert_eq!((&counters, &twice), (&ours_counters, &ours_twice));

        for floor in [1, 2, 3] {
            for twice_filter in [false, true] {
                let mut found_bits = 0;
                let mut found = mask(&mut found_bits);
                let code = if twice_filter {
                    tess_counts_probe_twice(
                        twice.as_ptr(),
                        twice.len(),
                        hashes.as_ptr(),
                        floor,
                        &raw const rows,
                        &raw mut found,
                        &raw mut status,
                    )
                } else {
                    tess_counts_probe_counters(
                        counters.as_ptr(),
                        counters.len(),
                        hashes.as_ptr(),
                        floor,
                        &raw const rows,
                        &raw mut found,
                        &raw mut status,
                    )
                };
                assert_eq!(code, Code::Ok);
                let mut expect = [SELECTED];
                let mut kept = RowMask::try_new(NROWS, &mut expect)?;
                if twice_filter {
                    counts::probe_twice(&twice, &hashes, floor, &mut kept)?;
                } else {
                    counts::probe_counters(&counters, &hashes, floor, &mut kept)?;
                }
                assert_eq!(found_bits, expect[0], "floor {floor}, twice {twice_filter}");
            }
        }

        // A filter of a wrong size is refused, its mask as it was.
        let mut found_bits = 0x5A5 & ((1 << NROWS) - 1);
        let mut found = mask(&mut found_bits);
        let code = tess_counts_probe_counters(
            counters.as_ptr(),
            96,
            hashes.as_ptr(),
            2,
            &raw const rows,
            &raw mut found,
            &raw mut status,
        );
        assert_ne!(code, Code::Ok);
        assert_eq!(
            found_bits,
            0x5A5 & ((1 << NROWS) - 1),
            "the mask of a refused probe"
        );
        let code = tess_counts_add_twice(
            twice.as_mut_ptr(),
            24,
            hashes.as_ptr(),
            &raw const rows,
            &raw mut status,
        );
        assert_ne!(code, Code::Ok);
        assert_eq!(twice, ours_twice, "the words of a refused add");
    }
    Ok(())
}
