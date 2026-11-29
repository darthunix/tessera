//! Measured passes over a whole hash table, each in one call, as the
//! entry points that make them do today: the regrowth of the index
//! (`tess_table_regrow`), the clearing of a key (`tess_table_clear_key`),
//! a join's Bloom filter (`tess_table_bloom`), the build of a shared one
//! (`tess_table_try_build_bloom`), and the walk of the marks of a RIGHT
//! or FULL join over a table whose every record is marked, which visits
//! none (`tess_table_next_unmarked`).
//!
//! The tables hold 1, 4 and 16 million records of one int4 key and a
//! payload of 8 bytes, and 48 Mi records, whose records and index take 2
//! GiB, a table at `work_mem` 1 GB and `hash_mem_multiplier` 2: the pass
//! a cancel waits for. Each pass is measured against a plain loop over a
//! chained table with the same hashes, as `table_large` probes one. A
//! table is made only when one of its passes is measured or checked
//! ([`Group::makes`]); a debug build, which only checks the cases, takes
//! small tables.
//!
//! A pass leaves the table as a pass needs it again, but for the shared
//! filter, which a build claims: each call takes a filter cleared outside
//! the counters. The regrowth allocates its new index, as the owner of
//! the table does, inside them.

use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Result, ensure};
use pmu::{Counters, Reading};
use tessera_core::{ColumnView, RowMaskView};
use tessera_kernels::column_keys::KeyColumns;
use tessera_kernels::int32::murmurhash32;
use tessera_kernels::table::bloom::{self, SharedFilter};
use tessera_kernels::table::{Cursor, MAX_CHUNK_LEN, Marks, OwnedTable, TableConfig, mark_words};

use crate::support::runner::{Group, Runner};

const CONFIG: TableConfig = TableConfig {
    nkeys: 1,
    payload_size: 8,
};

/// The records of the tables.
const RECORDS: [usize; 4] = if cfg!(debug_assertions) {
    [1 << 12, 1 << 13, 1 << 14, 3 << 12]
} else {
    [1_000_000, 4_000_000, 16_000_000, 3 << 24]
};

/// Rows of a batch inserted into a table.
const BATCH: usize = 1024;

/// The references a walk of the marks gives at most a call, as a join's
/// batch takes them.
const WALK: usize = 1024;

/// The words of a mask of `rows` rows, every row selected.
fn every(rows: usize, words: &mut [u64; BATCH / 64]) -> &[u64] {
    let words = &mut words[..rows.div_ceil(64)];
    words.fill(u64::MAX);
    if !rows.is_multiple_of(64) {
        words[rows / 64] = (1 << (rows % 64)) - 1;
    }
    words
}

fn random(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// A record of the reference table.
#[derive(Clone, Copy, Default)]
struct Entry {
    hash: u32,
    next: u32,
    key: i64,
}

/// The reference: a chained table on vectors with plain stores.
struct Reference {
    buckets: Vec<u32>,
    shift: u32,
    records: Vec<Entry>,
}

impl Reference {
    fn new(hashes: &[u32], keys: &[i32], buckets: usize) -> Self {
        let mut reference = Self {
            buckets: vec![0; buckets],
            shift: 32 - buckets.trailing_zeros(),
            records: hashes
                .iter()
                .zip(keys)
                .map(|(&hash, &key)| Entry {
                    hash,
                    key: i64::from(key),
                    ..Entry::default()
                })
                .collect(),
        };
        reference.relink();
        reference
    }

    /// Link every record again into cleared buckets.
    #[inline(never)]
    fn relink(&mut self) {
        self.buckets.fill(0);
        for (at, entry) in self.records.iter_mut().enumerate() {
            let bucket = &mut self.buckets[(entry.hash >> self.shift) as usize];
            entry.next = *bucket;
            *bucket = at as u32 + 1;
        }
    }

    /// Write 0 into every record's key.
    #[inline(never)]
    fn clear_key(&mut self) -> u64 {
        for entry in &mut self.records {
            entry.key = 0;
        }
        self.records.len() as u64
    }

    /// A filter of one bit a record, after clearing it.
    #[inline(never)]
    fn bloom(&self, words: &mut [u64]) {
        words.fill(0);
        let mask = words.len() - 1;
        for entry in &self.records {
            words[(entry.hash as usize >> 6) & mask] |= 1 << (entry.hash & 63);
        }
    }

    /// The same filter in atomic words, cleared by the caller.
    #[inline(never)]
    fn shared(&self, words: &[AtomicU64]) {
        let mask = words.len() - 1;
        for entry in &self.records {
            words[(entry.hash as usize >> 6) & mask]
                .fetch_or(1 << (entry.hash & 63), Ordering::Relaxed);
        }
    }
}

/// The marks of a table's chunks, every record's bit set.
struct AllMarked(Vec<Vec<u64>>);

impl Marks for AllMarked {
    fn set(&self, _: usize, _: usize, _: u64) {}

    fn word(&self, chunk: usize, word: usize) -> u64 {
        self.0[chunk][word]
    }
}

/// The reference of the walk: the unmarked records of the same count of
/// mark words.
#[inline(never)]
fn unmarked(marks: &AllMarked) -> u64 {
    marks
        .0
        .iter()
        .flatten()
        .map(|word| u64::from((!word).count_ones()))
        .sum()
}

/// A table of `records` records of distinct keys in random order, and its
/// reference.
struct Setup {
    table: OwnedTable,
    reference: Reference,
}

impl Setup {
    fn new(records: usize) -> Result<Self> {
        let mut keys: Vec<i32> = (0..records as i32).collect();
        let mut state = 0x9e37_79b9_7f4a_7c15 ^ records as u64;
        for i in (1..keys.len()).rev() {
            keys.swap(i, (random(&mut state) % (i as u64 + 1)) as usize);
        }
        let hashes: Vec<u32> = keys.iter().map(|&key| murmurhash32(key as u32)).collect();
        let mut table = OwnedTable::new(&CONFIG, records as u64, MAX_CHUNK_LEN)?;
        let mut refs = vec![0; BATCH];
        let mut mask = [0; BATCH / 64];
        for first in (0..records).step_by(BATCH) {
            let rows = first..(first + BATCH).min(records);
            let column = [ColumnView::try_new(&keys[rows.clone()], None)?];
            let inserted = table.insert(
                &hashes[rows.clone()],
                &KeyColumns(&column),
                RowMaskView::try_new(rows.len(), every(rows.len(), &mut mask))?,
                None,
                &mut refs[..rows.len()],
            )?;
            ensure!(inserted == rows.len(), "the table ran out of room");
        }
        let buckets = usize::try_from(table.table()?.stats().buckets)?;
        Ok(Self {
            table,
            reference: Reference::new(&hashes, &keys, buckets),
        })
    }
}

/// The counts of `iters` calls of `call`, each after `reset`, which runs
/// outside the counters; `call` tells whether it did its work.
fn each_reset(
    counters: &Counters,
    iters: u64,
    mut reset: impl FnMut(),
    mut call: impl FnMut() -> Result<bool>,
) -> Result<Reading> {
    let mut total = Reading::default();
    for _ in 0..iters {
        reset();
        let start = counters.read()?;
        let done = black_box(call()?);
        total += counters.read()?.since(start);
        ensure!(done, "a pass did not do its work");
    }
    Ok(total)
}

/// The groups of the passes over a table of `records` records, made when
/// any of them is.
fn measure(runner: &mut Runner, records: usize) -> Result<()> {
    const PASSES: [&str; 5] = [
        "regrow",
        "clear_key",
        "bloom",
        "shared_bloom",
        "walk_marked",
    ];
    let ids = PASSES.map(|pass| format!("table_passes/{pass}/{records}"));
    if !ids.iter().any(|id| runner.group(id.as_str()).makes()) {
        for id in &ids {
            let mut group = runner.group(id.as_str());
            group.op("relhash", || ())?;
            group.op("reference", || ())?;
        }
        return Ok(());
    }
    let mut setup = Setup::new(records)?;
    let [regrow, clear_key, filter, shared, walk] = ids;
    measure_regrow(&mut runner.group(regrow), &mut setup, records)?;
    measure_clear_key(&mut runner.group(clear_key), &mut setup, records)?;
    measure_bloom(&mut runner.group(filter), &setup, records)?;
    measure_shared(&mut runner.group(shared), &setup, records)?;
    measure_walk(&mut runner.group(walk), &setup)
}

fn measure_regrow(group: &mut Group<'_>, setup: &mut Setup, records: usize) -> Result<()> {
    let capacity = records as u64;
    setup.table.regrow(capacity)?;
    ensure!(
        setup.table.table()?.stats().buckets == setup.reference.buckets.len() as u64,
        "the regrown index has another count of buckets"
    );
    group.op("relhash", || setup.table.regrow(capacity))?;
    group.op("reference", || setup.reference.relink())
}

fn measure_clear_key(group: &mut Group<'_>, setup: &mut Setup, records: usize) -> Result<()> {
    ensure!(
        setup.table.table_mut()?.clear_key(0)? == records as u64,
        "the key was cleared in another count of records"
    );
    group.op("relhash", || -> Result<u64> {
        Ok(setup.table.table_mut()?.clear_key(0)?)
    })?;
    group.op("reference", || setup.reference.clear_key())
}

fn measure_bloom(group: &mut Group<'_>, setup: &Setup, records: usize) -> Result<()> {
    let mut words = vec![0; bloom::words_for(records as u64)?];
    let table = setup.table.table()?;
    table.bloom(&mut words)?;
    ensure!(
        words.iter().any(|&word| word != 0),
        "the filter holds no bit"
    );
    group.op("relhash", || table.bloom(black_box(&mut words)))?;
    group.op("reference", || setup.reference.bloom(black_box(&mut words)))
}

fn measure_shared(group: &mut Group<'_>, setup: &Setup, records: usize) -> Result<()> {
    let mut words = vec![0; bloom::shared_words_for(records as u64)?];
    let filter = SharedFilter::from_mut(&mut words)?;
    let table = setup.table.table()?;
    group.op_blocks("relhash", |counters, iters| {
        each_reset(
            counters,
            iters,
            || filter.init(),
            || Ok(table.try_build_bloom(&filter)? && filter.ready()),
        )
    })?;
    let atomics: Vec<AtomicU64> = (0..bloom::words_for(records as u64)?)
        .map(|_| AtomicU64::new(0))
        .collect();
    group.op_blocks("reference", |counters, iters| {
        each_reset(
            counters,
            iters,
            || {
                atomics
                    .iter()
                    .for_each(|word| word.store(0, Ordering::Relaxed))
            },
            || {
                setup.reference.shared(&atomics);
                Ok(true)
            },
        )
    })
}

fn measure_walk(group: &mut Group<'_>, setup: &Setup) -> Result<()> {
    let table = setup.table.table()?;
    let words = mark_words(MAX_CHUNK_LEN, table.record_size())?;
    let marks = AllMarked(vec![vec![u64::MAX; words]; setup.table.chunks()]);
    let mut out = [0; WALK];
    let walk = |out: &mut [u32]| table.scan_unmarked(&mut Cursor::start(), Some(&marks), out);
    ensure!(walk(&mut out)? == 0, "a marked record was visited");
    group.op("relhash", || walk(black_box(&mut out)))?;
    group.op("reference", || unmarked(black_box(&marks)))
}

pub fn bench(runner: &mut Runner) -> Result<()> {
    for records in RECORDS {
        measure(runner, records)?;
    }
    Ok(())
}
