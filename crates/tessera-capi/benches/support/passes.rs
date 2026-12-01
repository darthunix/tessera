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
//!
//! The pieces of the passes in pieces are timed one at a time
//! ([`Group::op_steps`]) over the largest table, the pass going on from
//! piece to piece: a piece of the records of each pass, among the last of
//! its pass, where the regrowth's index is fullest, against the plain
//! loops over as many records; the clearing of the regrowth's index and
//! of a join's filter, against a fill of as many words; and, over a table
//! of [`PASS_CHUNKS`] empty chunks, a piece of the check of the chunks'
//! headers with the caches emptied before it, against a read of a word
//! of as many blocks.

use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Result, ensure};
use tessera_core::{ColumnView, RowMaskView};
use tessera_kernels::column_keys::KeyColumns;
use tessera_kernels::int32::murmurhash32;
use tessera_kernels::table::bloom::{self, SharedFilter};
use tessera_kernels::table::{
    Cursor, MAX_CHUNK_LEN, Marks, OwnedTable, PASS_CHUNKS, PASS_RECORDS, Pass, TableConfig,
    index_size, mark_words,
};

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

/// The bytes of a chunk of the table whose check is timed: [`PASS_CHUNKS`]
/// of them take 256 MiB, past the caches.
const CHECK_CHUNK_LEN: usize = if cfg!(debug_assertions) {
    1 << 10
} else {
    64 << 10
};

/// The bytes read before each step whose input must not lie in the
/// caches, past those of the measuring machines.
const EVICT: usize = if cfg!(debug_assertions) {
    1 << 16
} else {
    256 << 20
};

/// The pieces of records left to time when a pass starts again: those
/// before them run outside the counters, so that the pieces timed are the
/// last of their pass.
const LAST_PIECES: usize = 1_500;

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

    /// The first record of the next piece, [`PASS_RECORDS`] records after
    /// `at`, from the first again past the last.
    fn next_piece(&self, at: &mut usize) -> usize {
        let first = *at;
        *at = if first + 2 * PASS_RECORDS > self.records.len() {
            0
        } else {
            first + PASS_RECORDS
        };
        first
    }

    /// Link the [`PASS_RECORDS`] records from `first` on into their
    /// buckets, as a piece of a regrowth links them.
    #[inline(never)]
    fn relink_piece(&mut self, first: usize) {
        for at in first..(first + PASS_RECORDS).min(self.records.len()) {
            let bucket = &mut self.buckets[(self.records[at].hash >> self.shift) as usize];
            self.records[at].next = *bucket;
            *bucket = at as u32 + 1;
        }
    }

    /// Write 0 into the keys of the [`PASS_RECORDS`] records from `first`.
    #[inline(never)]
    fn clear_key_piece(&mut self, first: usize) -> usize {
        let end = (first + PASS_RECORDS).min(self.records.len());
        let records = &mut self.records[first..end];
        for entry in records.iter_mut() {
            entry.key = 0;
        }
        records.len()
    }

    /// Set the bits of the [`PASS_RECORDS`] records from `first`.
    #[inline(never)]
    fn bloom_piece(&self, words: &mut [u64], first: usize) {
        let mask = words.len() - 1;
        for entry in &self.records[first..(first + PASS_RECORDS).min(self.records.len())] {
            words[(entry.hash as usize >> 6) & mask] |= 1 << (entry.hash & 63);
        }
    }

    /// The same bits in atomic words.
    #[inline(never)]
    fn shared_piece(&self, words: &[AtomicU64], first: usize) {
        let mask = words.len() - 1;
        for entry in &self.records[first..(first + PASS_RECORDS).min(self.records.len())] {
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
    let mut ids = PASSES
        .map(|pass| format!("table_passes/{pass}/{records}"))
        .to_vec();
    if records == RECORDS[RECORDS.len() - 1] {
        ids.extend(PIECES.map(|piece| format!("table_pieces/{piece}/{records}")));
    }
    if !ids.iter().any(|id| runner.group(id.as_str()).makes()) {
        for id in &ids {
            let mut group = runner.group(id.as_str());
            group.op("relhash", || ())?;
            group.op("reference", || ())?;
        }
        return Ok(());
    }
    let ids: [String; 5] = ids[..5].to_vec().try_into().expect("five passes");
    let mut setup = Setup::new(records)?;
    let [regrow, clear_key, filter, shared, walk] = ids;
    measure_regrow(&mut runner.group(regrow), &mut setup, records)?;
    measure_clear_key(&mut runner.group(clear_key), &mut setup, records)?;
    measure_bloom(&mut runner.group(filter), &setup, records)?;
    measure_shared(&mut runner.group(shared), &setup, records)?;
    measure_walk(&mut runner.group(walk), &setup)?;
    if records == RECORDS[RECORDS.len() - 1] {
        measure_pieces(runner, &mut setup, records)?;
    }
    Ok(())
}

/// The kinds of pieces timed one at a time.
const PIECES: [&str; 7] = [
    "check",
    "regrow_zero",
    "regrow_records",
    "clear_key_records",
    "bloom_zero",
    "bloom_records",
    "shared_records",
];

/// A pass in pieces as its steps are timed: its cursor, its piece at the
/// cursor, which says whether the pass is done, and the pieces that a
/// setup runs outside the counters when the pass starts again. A pass
/// starts again after its last piece, or after every piece when `once`,
/// for a piece that comes once in a pass. When `evict` holds words, a
/// setup reads them all, so that the step's input is not in the caches.
struct Stepper<F> {
    pass: Pass,
    piece: F,
    skip: usize,
    once: bool,
    again: bool,
    evict: Vec<u64>,
}

impl<F: FnMut(&mut Pass) -> Result<bool>> Stepper<F> {
    fn new(skip: usize, once: bool, evict: usize, piece: F) -> Self {
        Self {
            pass: Pass::start(),
            piece,
            skip,
            once,
            again: true,
            evict: vec![1; evict / 8],
        }
    }

    /// Start the pass again where it must, running the pieces to skip, and
    /// empty the caches when asked.
    fn setup(&mut self) -> Result<()> {
        if self.again {
            self.pass = Pass::start();
            for _ in 0..self.skip {
                ensure!(
                    !(self.piece)(&mut self.pass)?,
                    "the pass ended among the pieces skipped"
                );
            }
            self.again = false;
        }
        black_box(
            self.evict
                .iter()
                .fold(0, |sum: u64, &word| sum.wrapping_add(word)),
        );
        Ok(())
    }

    /// One piece, its result kept alive, so that the work of a reference
    /// that only reads is not optimized out.
    fn step(&mut self) -> Result<bool> {
        self.again = black_box((self.piece)(&mut self.pass)?) || self.once;
        Ok(true)
    }
}

/// The pieces of the check of a table's chunks before its records.
fn check_pieces(chunks: usize) -> usize {
    chunks.div_ceil(PASS_CHUNKS).max(1)
}

/// The pieces to skip before the last [`LAST_PIECES`] of the records of a
/// pass over `records` records, after the `before` pieces of its other
/// phases.
fn skip_records(records: usize, before: usize) -> usize {
    before + records.div_ceil(PASS_RECORDS).saturating_sub(LAST_PIECES)
}

/// The groups of the pieces, timed one at a time, over the largest table.
fn measure_pieces(runner: &mut Runner, setup: &mut Setup, records: usize) -> Result<()> {
    let id = |piece: &str| format!("table_pieces/{piece}/{records}");
    let chunks = setup.table.chunks();
    let check = check_pieces(chunks);
    let capacity = records as u64;
    let mut at = 0;

    // The check, over a table of as many empty chunks as a piece checks.
    {
        let mut table = OwnedTable::new(&CONFIG, PASS_CHUNKS as u64, CHECK_CHUNK_LEN)?;
        for _ in 0..PASS_CHUNKS {
            table.add_chunk()?;
        }
        let reader = table.table()?;
        let mut words = vec![0; 1];
        let mut stepper = Stepper::new(0, true, EVICT, |pass: &mut Pass| {
            Ok(reader.bloom_piece(&mut words, pass)?)
        });
        let mut group = runner.group(id("check"));
        group.op_steps("relhash", &mut stepper, Stepper::setup, Stepper::step)?;
        let blocks = vec![vec![1_u64; CHECK_CHUNK_LEN / 8]; PASS_CHUNKS];
        let mut plain = Stepper::new(0, true, EVICT, |_: &mut Pass| {
            let sum = blocks
                .iter()
                .fold(0, |sum: u64, block| sum.wrapping_add(block[0]));
            Ok(black_box(sum) == 0)
        });
        group.op_steps("reference", &mut plain, Stepper::setup, Stepper::step)?;
    }

    // The regrowth: the clearing of the new index, and its records.
    let mut index = vec![0_u64; index_size(&CONFIG, capacity)?.div_ceil(8)];
    for (piece, skip, once) in [
        ("regrow_zero", check, true),
        ("regrow_records", skip_records(records, check + 1), false),
    ] {
        let table = &mut setup.table;
        let index = &mut index;
        let mut stepper = Stepper::new(skip, once, 0, |pass: &mut Pass| {
            let mut writer = table.table_mut()?;
            // SAFETY: the new index is this case's own, apart from the
            // table's blocks, and outlives every piece; the next pass starts
            // over the table's own index again.
            Ok(unsafe {
                writer.regrow_piece(index.as_mut_ptr().cast(), index.len() * 8, capacity, pass)
            }?)
        });
        let mut group = runner.group(id(piece));
        group.op_steps("relhash", &mut stepper, Stepper::setup, Stepper::step)?;
        if once {
            let mut words = vec![1_u64; index.len()];
            group.op("reference", || black_box(&mut words).fill(0))?;
        } else {
            let reference = &mut setup.reference;
            group.op("reference", || {
                let first = reference.next_piece(&mut at);
                reference.relink_piece(first);
            })?;
        }
    }

    // The cleared key's records.
    {
        let table = &mut setup.table;
        let mut stepper =
            Stepper::new(skip_records(records, check), false, 0, |pass: &mut Pass| {
                Ok(table.table_mut()?.clear_key_piece(0, pass)?.is_some())
            });
        let mut group = runner.group(id("clear_key_records"));
        group.op_steps("relhash", &mut stepper, Stepper::setup, Stepper::step)?;
        let reference = &mut setup.reference;
        group.op("reference", || {
            let first = reference.next_piece(&mut at);
            reference.clear_key_piece(first)
        })?;
    }

    // A join's filter: its clearing, and its records.
    let mut words = vec![0; bloom::words_for(records as u64)?];
    for (piece, skip, once) in [
        ("bloom_zero", check, true),
        ("bloom_records", skip_records(records, check + 1), false),
    ] {
        let reader = setup.table.table()?;
        let words = &mut words;
        let mut stepper = Stepper::new(skip, once, 0, |pass: &mut Pass| {
            Ok(reader.bloom_piece(words, pass)?)
        });
        let mut group = runner.group(id(piece));
        group.op_steps("relhash", &mut stepper, Stepper::setup, Stepper::step)?;
        let mut plain = vec![1_u64; words.len()];
        if once {
            group.op("reference", || black_box(&mut plain).fill(0))?;
        } else {
            let reference = &setup.reference;
            group.op("reference", || {
                let first = reference.next_piece(&mut at);
                reference.bloom_piece(black_box(&mut plain), first);
            })?;
        }
    }

    // The shared filter's records, the filter cleared as its pass starts.
    let mut shared = vec![0; bloom::shared_words_for(records as u64)?];
    let filter = SharedFilter::from_mut(&mut shared)?;
    let reader = setup.table.table()?;
    let mut stepper = Stepper::new(
        skip_records(records, check + 1),
        false,
        0,
        |pass: &mut Pass| {
            if pass.raw() == [0; 2] {
                filter.init();
            }
            Ok(reader.try_build_bloom_piece(&filter, pass)?.is_some())
        },
    );
    let mut group = runner.group(id("shared_records"));
    group.op_steps("relhash", &mut stepper, Stepper::setup, Stepper::step)?;
    let atomics: Vec<AtomicU64> = (0..bloom::words_for(records as u64)?)
        .map(|_| AtomicU64::new(0))
        .collect();
    let reference = &setup.reference;
    group.op("reference", || {
        let first = reference.next_piece(&mut at);
        reference.shared_piece(&atomics, first);
    })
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
    group.op_steps(
        "relhash",
        &mut (),
        |()| {
            filter.init();
            Ok(())
        },
        |()| Ok(table.try_build_bloom(&filter)? && filter.ready()),
    )?;
    let atomics: Vec<AtomicU64> = (0..bloom::words_for(records as u64)?)
        .map(|_| AtomicU64::new(0))
        .collect();
    group.op_steps(
        "reference",
        &mut (),
        |()| {
            atomics
                .iter()
                .for_each(|word| word.store(0, Ordering::Relaxed));
            Ok(())
        },
        |()| {
            setup.reference.shared(&atomics);
            Ok(true)
        },
    )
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
