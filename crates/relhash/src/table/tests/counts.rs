//! The filters of counts: the filter of counters and the filter of keys
//! met twice.

use anyhow::Result;

use super::*;
use crate::table::counts::{
    self, BLOCK_BYTES, MOST_COUNT, UNIT_WORDS, bits_of, block_of, counter_estimate, counters_of,
    shift_for, twice_estimate,
};

/// The rows of a mask of `nrows` rows that hold `kept`, every row selected
/// first: the rows a probe keeps.
fn kept(
    nrows: usize,
    probe: impl FnOnce(&mut RowMask<'_>) -> crate::error::Result<usize>,
) -> Result<Vec<usize>> {
    let mut words = all_rows(nrows);
    let mut rows = RowMask::try_new(nrows, &mut words)?;
    let left = probe(&mut rows)?;
    let kept: Vec<usize> = rows.as_view().selected_rows().collect();
    assert_eq!(left, kept.len(), "the call counts the rows it keeps");
    Ok(kept)
}

/// A mask of `nrows` rows, all selected.
fn all(nrows: usize) -> Vec<u64> {
    all_rows(nrows)
}

/// The places where two filters differ, by index.
fn changed<T: PartialEq + Copy>(before: &[T], after: &[T]) -> Vec<usize> {
    (0..before.len())
        .filter(|&at| before[at] != after[at])
        .collect()
}

/// The mix is SplitMix64's finalizer, whose bits every place of a hash
/// takes: a weaker one keeps the filters' promises but crowds them.
#[test]
fn the_mix_is_the_finalizer_of_splitmix64() {
    for (hash, mixed) in [
        (0, 0),
        (1, 0x5692_161D_100B_05E5),
        (0xDEAD_BEEF, 0x4E06_2702_EC92_9EEA),
        (0x1_0000_0001, 0x106E_11B2_223F_6961),
        (u64::MAX, 0xB4D0_55FC_F2CB_BD7B),
    ] {
        assert_eq!(counts::mix(hash), mixed, "{hash:#x}");
    }
}

/// The places of a mixed hash as the module's layout draws them: the
/// block from the top bits, the first counter or bit from the lowest, the
/// second a step of one more than the next bits past it, never the same.
#[test]
fn the_places_follow_the_layout() {
    let mixed: u64 = 0xA5A5_0000_0000_0000 | (41 << 9) | (7 << 6) | 13;
    assert_eq!(block_of(mixed, 64 - 4), 0xA);
    assert_eq!(block_of(mixed, 64), 0);
    // Counters: 13, then 13 + 1 + (bits 6 to 11 mod 63).
    let step = 1 + ((mixed >> 6) & 63) % 63;
    assert_eq!(counters_of(mixed), (13, (13 + step as usize) & 63));
    assert_eq!(counters_of(62 | (63 << 6)), (62, 63));
    // Bits: bits 0 to 8, then a step of 1 + (bits 9 to 17 mod 511).
    let first = mixed & 511;
    assert_eq!(bits_of(mixed), (first, (first + 42) & 511));
    assert_eq!(bits_of(510 | (510 << 9)), (510, 509));
    // Bits 9 to 17 all set: 511 mod 511 is 0, a step of one.
    assert_eq!(bits_of(5 | (511 << 9)), (5, 6));
}

#[test]
fn the_counters_and_the_bits_of_a_hash() -> Result<()> {
    for blocks in [1, 2, 1024] {
        let mut counters = vec![0u8; blocks * BLOCK_BYTES];
        let shift = shift_for(blocks, counters.len())?;
        let one = all(1);
        counts::add_counters(
            &mut counters,
            &[0xDEAD_BEEF],
            &RowMaskView::try_new(1, &one)?,
        )?;
        let raised = changed(&vec![0; counters.len()], &counters);
        assert_eq!(raised.len(), 2, "two counters, {blocks} blocks");
        assert_eq!(
            raised[0] / BLOCK_BYTES,
            raised[1] / BLOCK_BYTES,
            "one block, {blocks} blocks"
        );
        assert!(raised.iter().all(|&at| counters[at] == 1));
        assert_eq!(
            counter_estimate(&counters, shift, counts::mix(0xDEAD_BEEF)),
            1
        );
        let three = all(2);
        counts::add_counters(
            &mut counters,
            &[0xDEAD_BEEF; 2],
            &RowMaskView::try_new(2, &three)?,
        )?;
        assert_eq!(changed(&vec![0; counters.len()], &counters), raised);
        assert!(raised.iter().all(|&at| counters[at] == 3));
        assert_eq!(
            counter_estimate(&counters, shift, counts::mix(0xDEAD_BEEF)),
            3
        );

        let mut twice = vec![0u64; blocks * UNIT_WORDS];
        let shift = shift_for(blocks, twice.len() * 8)?;
        counts::add_twice(&mut twice, &[0xDEAD_BEEF], &RowMaskView::try_new(1, &one)?)?;
        let first = changed(&vec![0; twice.len()], &twice);
        let bits: u32 = twice.iter().map(|word| word.count_ones()).sum();
        assert_eq!(bits, 2, "two bits, {blocks} units");
        let unit = first[0] / UNIT_WORDS;
        assert!(
            first
                .iter()
                .all(|&at| at / UNIT_WORDS == unit && at % UNIT_WORDS < 8)
        );
        assert_eq!(twice_estimate(&twice, shift, counts::mix(0xDEAD_BEEF)), 1);
        let after_one = twice.clone();
        counts::add_twice(&mut twice, &[0xDEAD_BEEF], &RowMaskView::try_new(1, &one)?)?;
        let second = changed(&after_one, &twice);
        let bits: u32 = twice.iter().map(|word| word.count_ones()).sum();
        assert_eq!(bits, 4, "the same two bits in the second block");
        assert!(
            second
                .iter()
                .all(|&at| at / UNIT_WORDS == unit && at % UNIT_WORDS >= 8)
        );
        for (&a, &b) in first.iter().zip(&second) {
            assert_eq!(twice[a], twice[b], "the same bits, {blocks} units");
        }
        assert_eq!(twice_estimate(&twice, shift, counts::mix(0xDEAD_BEEF)), 2);
        // A third add changes nothing: the hash is marked already.
        let marked = twice.clone();
        counts::add_twice(&mut twice, &[0xDEAD_BEEF], &RowMaskView::try_new(1, &one)?)?;
        assert_eq!(twice, marked);
    }
    Ok(())
}

/// A sequence of hashes, each repeated some times, from a small generator
/// of its own, in an order that mixes them.
fn crowd(keys: u64, seed: u64) -> (Vec<u64>, Vec<u32>) {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        counts::mix(state)
    };
    // Most keys of one to six rows, one in 50 of 256 to 405.
    let counts: Vec<u32> = (0..keys)
        .map(|_| {
            let draw = next();
            let some = (draw >> 8) as u32;
            if draw.is_multiple_of(50) {
                256 + some % 150
            } else {
                1 + some % 6
            }
        })
        .collect();
    let mut hashes: Vec<u64> = (0..keys)
        .flat_map(|key| core::iter::repeat_n(key * 0x1_0000_0001, counts[key as usize] as usize))
        .collect();
    for at in (1..hashes.len()).rev() {
        let other = (next() % (at as u64 + 1)) as usize;
        hashes.swap(at, other);
    }
    (hashes, counts)
}

#[test]
fn never_below_the_adds() -> Result<()> {
    // Filters far too small for their keys, so that most counters and
    // bits are shared, and counts past 255.
    for (blocks, keys, seed) in [(1, 40, 1), (4, 500, 2), (64, 5000, 3)] {
        let (hashes, truth) = crowd(keys, seed);
        let mut counters = vec![0u8; blocks * BLOCK_BYTES];
        let mut twice = vec![0u64; blocks * UNIT_WORDS];
        for batch in hashes.chunks(100) {
            let rows = all(batch.len());
            let rows = RowMaskView::try_new(batch.len(), &rows)?;
            counts::add_counters(&mut counters, batch, &rows)?;
            counts::add_twice(&mut twice, batch, &rows)?;
        }
        let counter_shift = shift_for(blocks, counters.len())?;
        let twice_shift = shift_for(blocks, twice.len() * 8)?;
        for key in 0..keys {
            let hash = key * 0x1_0000_0001;
            let adds = truth[key as usize];
            let most = u8::try_from(adds).unwrap_or(MOST_COUNT);
            assert!(
                counter_estimate(&counters, counter_shift, counts::mix(hash)) >= most,
                "key {key}"
            );
            assert!(
                twice_estimate(&twice, twice_shift, counts::mix(hash)) >= adds.min(2) as u8,
                "key {key}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_probe_below_a_floor() -> Result<()> {
    let (hashes, truth) = crowd(3000, 7);
    let mut counters = vec![0u8; 256 * BLOCK_BYTES];
    let mut twice = vec![0u64; 256 * UNIT_WORDS];
    let rows = all(hashes.len());
    let rows = RowMaskView::try_new(hashes.len(), &rows)?;
    counts::add_counters(&mut counters, &hashes, &rows)?;
    counts::add_twice(&mut twice, &hashes, &rows)?;
    let counter_shift = shift_for(256, counters.len())?;
    let twice_shift = shift_for(256, twice.len() * 8)?;
    // One row of each key, every third row not selected.
    let probe: Vec<u64> = (0..truth.len() as u64)
        .map(|key| key * 0x1_0000_0001)
        .collect();
    let nrows = probe.len();
    let selected = |row: usize| !row.is_multiple_of(3);
    for floor in [0, 1, 2, 3, 51, 255, 300] {
        let mut words = vec![0u64; nrows.div_ceil(64)];
        for row in (0..nrows).filter(|&row| selected(row)) {
            words[row / 64] |= 1 << (row % 64);
        }
        let mut both = words.clone();
        let mut rows = RowMask::try_new(nrows, &mut words)?;
        counts::probe_counters(&counters, &probe, floor, &mut rows)?;
        let most = u8::try_from(floor).unwrap_or(MOST_COUNT);
        let expect: Vec<usize> = (0..nrows)
            .filter(|&row| {
                selected(row)
                    && counter_estimate(&counters, counter_shift, counts::mix(probe[row])) >= most
            })
            .collect();
        assert_eq!(
            rows.as_view().selected_rows().collect::<Vec<_>>(),
            expect,
            "counters, floor {floor}"
        );
        // Every key whose rows reach the floor stays.
        for row in (0..nrows).filter(|&row| selected(row)) {
            if truth[row] >= u32::from(most) {
                assert!(
                    expect.binary_search(&row).is_ok(),
                    "counters keep row {row}, floor {floor}"
                );
            }
        }
        let mut rows = RowMask::try_new(nrows, &mut both)?;
        counts::probe_twice(&twice, &probe, floor, &mut rows)?;
        let least = floor.min(2) as u8;
        let expect: Vec<usize> = (0..nrows)
            .filter(|&row| {
                selected(row)
                    && twice_estimate(&twice, twice_shift, counts::mix(probe[row])) >= least
            })
            .collect();
        assert_eq!(
            rows.as_view().selected_rows().collect::<Vec<_>>(),
            expect,
            "twice, floor {floor}"
        );
        for row in (0..nrows).filter(|&row| selected(row)) {
            if truth[row] >= u32::from(least) {
                assert!(
                    expect.binary_search(&row).is_ok(),
                    "twice keeps row {row}, floor {floor}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn few_keys_of_one_row_are_marked() -> Result<()> {
    // 16 bits a key in each array: about one or two in a hundred keys of
    // one row are marked by others.
    let keys = 20_000u64;
    let mut twice = vec![0u64; counts::twice_within(keys, usize::MAX)];
    let hashes: Vec<u64> = (0..keys).map(|key| key * 0x1_0000_0001).collect();
    let rows = all(hashes.len());
    counts::add_twice(
        &mut twice,
        &hashes,
        &RowMaskView::try_new(hashes.len(), &rows)?,
    )?;
    let marked = kept(hashes.len(), |rows| {
        counts::probe_twice(&twice, &hashes, 2, rows)
    })?;
    assert!(marked.len() < 600, "{} of {keys} marked", marked.len());
    Ok(())
}

#[test]
fn a_filter_of_counts_of_the_wrong_size_is_refused() -> Result<()> {
    let hashes = [1, 2, 3, 4];
    let words = all(4);
    let rows = RowMaskView::try_new(4, &words)?;
    for bytes in [0, 63, 96, 3 * BLOCK_BYTES] {
        let mut counters = vec![7u8; bytes];
        assert_eq!(
            refusal(counts::add_counters(&mut counters, &hashes, &rows)),
            Some((Kind::WrongCall, Rule::CountsSize)),
            "add {bytes}"
        );
        let mut found = [9];
        let result =
            counts::probe_counters(&counters, &hashes, 2, &mut RowMask::try_new(4, &mut found)?);
        assert_eq!(
            refusal(result),
            Some((Kind::WrongCall, Rule::CountsSize)),
            "probe {bytes}"
        );
        assert_eq!((counters, found), (vec![7; bytes], [9]), "{bytes} bytes");
    }
    for nwords in [0, 8, 24, 3 * UNIT_WORDS] {
        let mut twice = vec![7u64; nwords];
        assert_eq!(
            refusal(counts::add_twice(&mut twice, &hashes, &rows)),
            Some((Kind::WrongCall, Rule::CountsSize)),
            "add {nwords}"
        );
        let mut found = [9];
        let result = counts::probe_twice(&twice, &hashes, 2, &mut RowMask::try_new(4, &mut found)?);
        assert_eq!(
            refusal(result),
            Some((Kind::WrongCall, Rule::CountsSize)),
            "probe {nwords}"
        );
        assert_eq!((twice, found), (vec![7; nwords], [9]), "{nwords} words");
    }
    let mut counters = vec![7u8; BLOCK_BYTES];
    let mut twice = vec![7u64; UNIT_WORDS];
    assert_eq!(
        refusal(counts::add_counters(&mut counters, &hashes[..3], &rows)),
        Some((Kind::WrongCall, Rule::RowCounts))
    );
    assert_eq!(
        refusal(counts::add_twice(&mut twice, &hashes[..3], &rows)),
        Some((Kind::WrongCall, Rule::RowCounts))
    );
    let mut found = [9];
    let result = counts::probe_counters(
        &counters,
        &hashes[..3],
        2,
        &mut RowMask::try_new(4, &mut found)?,
    );
    assert_eq!(refusal(result), Some((Kind::WrongCall, Rule::RowCounts)));
    assert_eq!(
        (counters, twice, found),
        (vec![7; BLOCK_BYTES], vec![7; UNIT_WORDS], [9])
    );
    Ok(())
}

#[test]
fn the_sizes_of_the_filters() {
    assert_eq!(counts::counters_within(0), BLOCK_BYTES);
    assert_eq!(counts::counters_within(BLOCK_BYTES - 1), BLOCK_BYTES);
    assert_eq!(counts::counters_within(3 * BLOCK_BYTES), 2 * BLOCK_BYTES);
    assert_eq!(counts::counters_within(32 << 20), 32 << 20);
    assert_eq!(counts::counters_within(usize::MAX).count_ones(), 1);
    assert_eq!(counts::twice_within(0, usize::MAX), UNIT_WORDS);
    assert_eq!(
        counts::twice_within(100_000_000, usize::MAX),
        (1 << 22) * UNIT_WORDS
    );
    assert_eq!(
        counts::twice_within(100_000_000, 1 << 30),
        (1 << 22) * UNIT_WORDS
    );
    assert_eq!(counts::twice_within(100_000_000, 1 << 28), (1 << 28) / 8);
    assert_eq!(counts::twice_within(u64::MAX, 1 << 20), (1 << 20) / 8);
    assert_eq!(counts::twice_within(u64::MAX, 0), UNIT_WORDS);
}
