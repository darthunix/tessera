//! Measured adds and probes of the filters of counts, at the sizes a
//! grouping of ClickBench takes.
//!
//! A grouping that keeps its largest groups adds each row's hash to two
//! filters of `relhash::counts` in a first pass and probes them in a
//! second: a filter of counters of 32 MiB, and a filter of keys met twice
//! of 16 bits a key in each of its arrays. The sizes here are those of
//! three queries over `hits.parquet`: 100 M keys (Q33, 512 MiB), 56 M
//! (Q19, 256 MiB) and 18 M (Q34, 128 MiB), all past the caches. Each call
//! takes a batch of 1024 rows from a ring of `BATCHES` batches of random
//! hashes, so that the blocks a call touches come from memory. Each
//! group's `reference` adds the same hashes in the layout the crate
//! documents, row by row, with no block asked of memory first. A debug
//! build, which only checks the program, takes small filters.

use anyhow::{Result, ensure};
use tessera_core::{RowMask, RowMaskView};
use tessera_kernels::table::counts;

use crate::support::runner::Runner;

/// Rows of a batch.
pub const BATCH: usize = 1024;

/// Batches of the ring: 4 Mi hashes, 32 MiB, when measured.
pub const BATCHES: usize = if cfg!(debug_assertions) { 16 } else { 4096 };

/// The keys a filter of keys met twice is sized for, and the query whose
/// keys they are.
const TWICE: [(u64, &str); 3] = [
    (100_000_000, "q33"),
    (56_000_000, "q19"),
    (18_000_000, "q34"),
];

/// The bytes of the filter of counters, and the most bytes of either.
const COUNTERS: usize = if cfg!(debug_assertions) {
    1 << 16
} else {
    32 << 20
};
const MOST: usize = if cfg!(debug_assertions) {
    1 << 16
} else {
    usize::MAX
};

fn random(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// The ring of hashes, every row of each batch selected.
pub struct Ring {
    hashes: Vec<u64>,
    all: [u64; BATCH / 64],
}

impl Ring {
    fn new() -> Self {
        let mut state = 0x9e37_79b9_7f4a_7c15;
        Self {
            hashes: (0..BATCHES * BATCH).map(|_| random(&mut state)).collect(),
            all: [u64::MAX; BATCH / 64],
        }
    }

    fn batch(&self, batch: usize) -> &[u64] {
        &self.hashes[batch * BATCH..(batch + 1) * BATCH]
    }
}

/// Add batch `batch` to a filter of counters.
#[inline(never)]
pub fn add_counters(filter: &mut [u8], ring: &Ring, batch: usize) -> Result<()> {
    let rows = RowMaskView::try_new(BATCH, &ring.all)?;
    counts::add_counters(filter, ring.batch(batch), &rows)?;
    Ok(())
}

/// Probe batch `batch` against a filter of counters under a floor of 2.
#[inline(never)]
pub fn probe_counters(filter: &[u8], ring: &Ring, batch: usize) -> Result<usize> {
    let mut words = ring.all;
    let mut rows = RowMask::try_new(BATCH, &mut words)?;
    Ok(counts::probe_counters(
        filter,
        ring.batch(batch),
        2,
        &mut rows,
    )?)
}

/// Add batch `batch` to a filter of keys met twice.
#[inline(never)]
pub fn add_twice(filter: &mut [u64], ring: &Ring, batch: usize) -> Result<()> {
    let rows = RowMaskView::try_new(BATCH, &ring.all)?;
    counts::add_twice(filter, ring.batch(batch), &rows)?;
    Ok(())
}

/// Probe batch `batch` against a filter of keys met twice under a floor
/// of 2.
#[inline(never)]
pub fn probe_twice(filter: &[u64], ring: &Ring, batch: usize) -> Result<usize> {
    let mut words = ring.all;
    let mut rows = RowMask::try_new(BATCH, &mut words)?;
    Ok(counts::probe_twice(
        filter,
        ring.batch(batch),
        2,
        &mut rows,
    )?)
}

/// The finalizer of SplitMix64, as the filters mix a hash.
fn mix(hash: u64) -> u64 {
    let mut mixed = hash;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The reference of the adds to a filter of counters: the layout the
/// crate documents, row by row, with no block asked of memory first.
#[inline(never)]
pub fn reference_counters(filter: &mut [u8], ring: &Ring, batch: usize) {
    let shift = 64 - (filter.len() / 64).trailing_zeros();
    for &hash in ring.batch(batch) {
        let mixed = mix(hash);
        let block = mixed.checked_shr(shift).unwrap_or(0) as usize * 64;
        let first = (mixed & 63) as usize;
        let second = (first + 1 + ((mixed >> 6) & 63) as usize % 63) & 63;
        for at in [block + first, block + second] {
            filter[at] = filter[at].saturating_add(1);
        }
    }
}

/// The reference of the adds to a filter of keys met twice, as
/// [`reference_counters`].
#[inline(never)]
pub fn reference_twice(filter: &mut [u64], ring: &Ring, batch: usize) {
    let shift = 64 - (filter.len() / 16).trailing_zeros();
    for &hash in ring.batch(batch) {
        let mixed = mix(hash);
        let unit = mixed.checked_shr(shift).unwrap_or(0) as usize * 16;
        let first = mixed & 511;
        let second = (first + 1 + ((mixed >> 9) & 511) % 511) & 511;
        let set = |words: &[u64], bit: u64| words[(bit / 64) as usize] >> (bit % 64) & 1 == 1;
        let block = if set(&filter[unit..unit + 8], first) && set(&filter[unit..unit + 8], second) {
            unit + 8
        } else {
            unit
        };
        for bit in [first, second] {
            filter[block + (bit / 64) as usize] |= 1 << (bit % 64);
        }
    }
}

/// The references lay their filters out as the crate does: one batch
/// added twice, and one more once, to small filters both ways.
fn check(ring: &Ring) -> Result<()> {
    let mut ours = vec![0u8; 4096];
    let mut theirs = ours.clone();
    let mut ours_twice = vec![0u64; 64 * 16];
    let mut theirs_twice = ours_twice.clone();
    for batch in [0, 0, 1] {
        add_counters(&mut ours, ring, batch)?;
        reference_counters(&mut theirs, ring, batch);
        add_twice(&mut ours_twice, ring, batch)?;
        reference_twice(&mut theirs_twice, ring, batch);
    }
    ensure!(
        ours == theirs,
        "the counters' reference differs from the crate"
    );
    ensure!(
        ours_twice == theirs_twice,
        "the reference of the keys met twice differs from the crate"
    );
    Ok(())
}

pub fn bench(runner: &mut Runner) -> Result<()> {
    use std::hint::black_box;
    let ring = Ring::new();
    check(&ring)?;
    let mut counters = vec![0u8; counts::counters_within(COUNTERS)];
    let mut group = runner.group(format!("count_filters/counters/{}", counters.len()));
    group.op_turns("add", BATCHES, |batch| {
        add_counters(black_box(&mut counters), &ring, batch).unwrap()
    })?;
    group.op_turns("probe", BATCHES, |batch| {
        probe_counters(black_box(&counters), &ring, batch).unwrap()
    })?;
    group.op_turns("reference", BATCHES, |batch| {
        reference_counters(black_box(&mut counters), &ring, batch)
    })?;
    drop(counters);
    for (keys, query) in TWICE {
        let mut twice = vec![0u64; counts::twice_within(keys, MOST)];
        let mut group = runner.group(format!("count_filters/twice/{query}/{}", twice.len() * 8));
        group.op_turns("add", BATCHES, |batch| {
            add_twice(black_box(&mut twice), &ring, batch).unwrap()
        })?;
        group.op_turns("probe", BATCHES, |batch| {
            probe_twice(black_box(&twice), &ring, batch).unwrap()
        })?;
        group.op_turns("reference", BATCHES, |batch| {
            reference_twice(black_box(&mut twice), &ring, batch)
        })?;
    }
    Ok(())
}
