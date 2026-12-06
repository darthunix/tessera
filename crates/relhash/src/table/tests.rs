//! The table's tests, over keys of their own (`testing.rs`). This file
//! holds those of blocks, partitions, merges and threads, and the helpers
//! of all; the files under `tests/` hold those of the format, the
//! lookups, the records, the filter, the calls that fail part way and
//! the owning table under any order of its calls.

mod arguments;
mod counts;
mod damage;
mod filter;
mod format;
mod lookup;
mod owned;
mod partial;
mod pass;
mod records;
mod world;

use proptest::strategy::Strategy;
use proptest::test_runner::{TestCaseError, TestRunner};

use super::testing::{Failing, IntKeys, refusal};
use super::*;
use crate::{Error, Kind, Rule};

std::thread_local! {
    /// The allocations this thread made.
    static ALLOCATIONS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// The system's allocator, counting each thread's allocations, so that a
/// test can see that a call allocates nothing.
struct Counting;

// SAFETY: every call is the system allocator's, with the caller's
// arguments.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // A thread that is ending may no longer count; its allocations
        // are no test's.
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        // SAFETY: the caller's contract.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the caller's contract.
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The allocations this thread has made so far.
fn allocations() -> usize {
    ALLOCATIONS.with(core::cell::Cell::get)
}

#[test]
fn the_allocations_of_a_thread_are_counted() {
    let before = allocations();
    let words = std::hint::black_box(vec![0_u64; 4]);
    assert_eq!(allocations(), before + 1);
    drop(words);
}

/// Bytes of the header, as the format fixes it.
const HEADER: usize = 96;

/// Byte offsets of the header fields the tests corrupt.
const MAGIC: usize = 0;
const VERSION: usize = 8;
const HEADER_SIZE: usize = 12;
const REGION_LEN: usize = 16;
const BUCKETS_OFFSET: usize = 24;
const RESERVED_USED: usize = 32;
const NRECORDS: usize = 40;
const NBUCKETS: usize = 48;
const BUCKET_SHIFT: usize = 52;
const RECORD_SIZE: usize = 56;
const NKEYS: usize = 64;
const FLAGS: usize = 68;
const RESERVED: usize = 72;

/// The bytes of one field, whatever the word boundaries.
fn set_bytes(words: &mut [u64], offset: usize, bytes: &[u8]) {
    for (i, &byte) in bytes.iter().enumerate() {
        let at = offset + i;
        let mut word = words[at / 8].to_ne_bytes();
        word[at % 8] = byte;
        words[at / 8] = u64::from_ne_bytes(word);
    }
}

fn set_u32(words: &mut [u64], offset: usize, value: u32) {
    set_bytes(words, offset, &value.to_ne_bytes());
}

fn set_u64(words: &mut [u64], offset: usize, value: u64) {
    set_bytes(words, offset, &value.to_ne_bytes());
}

/// The record size of the format: header, key slots and payload, rounded
/// up to 8.
fn model_record_size(nkeys: usize, payload_size: usize) -> usize {
    (16 + 8 * nkeys + payload_size + 7) & !7
}

/// The bucket count of the format: a power of two, at least 1024 and at
/// least twice the capacity.
fn model_buckets(capacity: u64) -> u64 {
    (capacity * 2).max(1024).next_power_of_two()
}

/// Chunks of the tests: small, so that most tables span several.
const CHUNK: usize = 4096;

const ONE_INT4: TableConfig = TableConfig {
    nkeys: 1,
    payload_size: 8,
};

/// An empty table for `capacity` records of `config` over chunks of
/// [`CHUNK`] bytes.
fn local(config: &TableConfig, capacity: u64) -> anyhow::Result<OwnedTable> {
    Ok(OwnedTable::new(config, capacity, CHUNK)?)
}

/// The chunk and the byte in it of a record reference, as the format
/// packs them.
fn placement(reference: u32) -> (usize, usize) {
    (
        (reference >> UNIT_BITS) as usize,
        (reference & ((1 << UNIT_BITS) - 1)) as usize * 8,
    )
}

/// The reference of the record at `byte` of chunk `chunk`.
fn reference(chunk: usize, byte: usize) -> u32 {
    ((chunk as u32) << UNIT_BITS) | (byte / 8) as u32
}

/// The int4 value whose hash the tests give a NULL key, as a grouping
/// does; any value would do, since the hash is the caller's.
const GROUP_KEY: i32 = 0x9e37_79b9_u32 as i32;

fn hash_i32(value: i32) -> u32 {
    murmurhash32(value as u32)
}

/// Some hash of an int8; the table takes whatever the caller computes.
fn hash_i64(value: i64) -> u32 {
    murmurhash32((value as u64 ^ (value as u64 >> 32)) as u32)
}

/// Mask words with every one of `nrows` rows set.
fn all_rows(nrows: usize) -> Vec<u64> {
    let mut words = vec![u64::MAX; nrows.div_ceil(64)];
    if !nrows.is_multiple_of(64) {
        *words.last_mut().unwrap() = (1 << (nrows % 64)) - 1;
    }
    words
}

/// The rows a mask holds.
fn rows_of(view: &RowMaskView<'_>) -> Vec<usize> {
    view.selected_rows().collect()
}

/// A payload of eight bytes per row: the row number times ten.
fn payload_for(nrows: usize) -> Vec<u8> {
    (0..nrows as u64)
        .flat_map(|row| (row * 10).to_ne_bytes())
        .collect()
}

/// Append and link every row of a batch, expecting all of them to go in.
fn insert_all<K: KeySource + ?Sized>(
    table: &mut OwnedTable,
    hashes: &[u32],
    keys: &K,
    payload: Option<&[u8]>,
) -> anyhow::Result<Vec<u32>> {
    let nrows = hashes.len();
    let rows = all_rows(nrows);
    let mut refs = vec![0; nrows];
    let inserted = table.insert(
        hashes,
        keys,
        RowMaskView::try_new(nrows, &rows)?,
        payload,
        &mut refs,
    )?;
    assert_eq!(inserted, nrows);
    assert_eq!(rows, all_rows(nrows), "the rows to place stay as they are");
    Ok(refs)
}

/// Probe every row of a batch: the rows found and their matches.
fn probe_all<K: KeySource + ?Sized>(
    table: &Table<'_>,
    hashes: &[u32],
    keys: &K,
) -> anyhow::Result<(Vec<usize>, Vec<u32>)> {
    let nrows = hashes.len();
    let mut rows = all_rows(nrows);
    let mut refs = vec![0; nrows];
    let mut matches = Matches::new(&mut rows, &mut refs)?;
    let left = table.probe(hashes, keys, &mut matches)?;
    let found = rows_of(&matches.rows());
    assert_eq!(left, found.len(), "the call counts the rows it keeps");
    Ok((found, refs))
}

/// Resolve every row of a batch to a record, adding chunks and building a
/// larger index as needed: the references and the rows whose record was
/// created.
fn resolve_all<K: KeySource + ?Sized>(
    table: &mut OwnedTable,
    hashes: &[u32],
    keys: &K,
) -> anyhow::Result<(Vec<u32>, Vec<usize>)> {
    let nrows = hashes.len();
    let rows = all_rows(nrows);
    let mut refs = vec![0; nrows];
    let mut inserted_words = vec![0; nrows.div_ceil(64)];
    let mut inserted = RowMask::try_new(nrows, &mut inserted_words)?;
    let resolved = table.find_or_insert(
        hashes,
        keys,
        RowMaskView::try_new(nrows, &rows)?,
        &mut refs,
        &mut inserted,
    )?;
    assert_eq!(resolved, nrows);
    let created = rows_of(&inserted.as_view());
    Ok((refs, created))
}

/// Every record of a table in the order it was appended, through walks of
/// `step`.
fn scan_all(table: &mut OwnedTable, step: usize) -> anyhow::Result<Vec<u32>> {
    let table = table.table_mut()?;
    let mut cursor = Cursor::start();
    let mut out = vec![0; step];
    let mut all = Vec::new();
    loop {
        let count = table.scan(&mut cursor, &mut out)?;
        if count == 0 {
            break;
        }
        all.extend_from_slice(&out[..count]);
    }
    assert_eq!(table.scan(&mut cursor, &mut out)?, 0, "the walk stays over");
    Ok(all)
}

/// The words of a mask of `flags`: row `r` at bit `r % 64` of word `r / 64`.
fn words(flags: &[bool]) -> Vec<u64> {
    let mut words = vec![0; flags.len().div_ceil(64)];
    for (row, &flag) in flags.iter().enumerate() {
        words[row / 64] |= u64::from(flag) << (row % 64);
    }
    words
}

/// Fold the hash `b` of a further key into `a`, as PostgreSQL's
/// `hash_combine`.
fn hash_combine(a: u32, b: u32) -> u32 {
    a ^ b
        .wrapping_add(0x9e37_79b9)
        .wrapping_add(a << 6)
        .wrapping_add(a >> 2)
}

/// Run `test` on the cases of `strategy`, and panic with the smallest
/// failing case.
fn property<S: Strategy>(strategy: S, test: impl Fn(S::Value) -> anyhow::Result<()>) {
    let outcome = TestRunner::default().run(&strategy, |case| {
        test(case).map_err(|error| TestCaseError::fail(format!("{error:?}")))
    });
    if let Err(failure) = outcome {
        panic!("{failure}");
    }
}

/// The blocks of a table, which the threads of a test attach to.
struct Shared {
    index: *mut u8,
    len: usize,
    bases: Vec<*mut u8>,
    lens: Vec<usize>,
}
// SAFETY: every thread accesses the blocks only through tables.
unsafe impl Sync for Shared {}

impl Shared {
    fn table(&self) -> Table<'_> {
        // SAFETY: the blocks outlive the borrow and are accessed only
        // through tables; the chunks are all linked before any thread
        // probes.
        unsafe {
            Table::attach(
                self.index,
                self.len,
                Chunks::new(&self.bases, &self.lens).unwrap(),
            )
        }
        .unwrap()
    }
}

/// Four threads fill a filter together, each adding a stripe of the
/// rows of a batch of 200 that crosses every word of its mask: the
/// filter holds what one plain add of every row gives, word for word.
#[test]
fn four_threads_fill_a_filter_as_one_add_fills_it() {
    let hashes: Vec<u32> = (0..200).map(murmurhash32).collect();
    let all_rows = all_rows(200);
    let nwords = bloom::words_for(200).unwrap();
    let mut alone = vec![0; nwords];
    let rows = RowMaskView::try_new(200, &all_rows).unwrap();
    bloom::add(&mut alone, &hashes, &rows).unwrap();
    let mut together = vec![0_u64; nwords];
    // An address, which a thread may take where a pointer may not go.
    let words = together.as_mut_ptr() as usize;
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let hashes = &hashes;
            scope.spawn(move || {
                let mut stripe = [0_u64; 4];
                for row in (thread..200).step_by(4) {
                    stripe[row / 64] |= 1 << (row % 64);
                }
                let rows = RowMaskView::try_new(200, &stripe).unwrap();
                // SAFETY: the words are aligned, live through the
                // scope, and every thread changes them atomically.
                unsafe { bloom::add_atomic(words as *mut u64, nwords, hashes, &rows) }.unwrap();
            });
        }
    });
    assert_eq!(together, alone);
}

#[test]
fn one_of_four_threads_builds_a_shared_filter_every_key_passes() {
    let config = KEY_ONLY;
    let count = 200;
    let mut table = OwnedTable::new(&config, count, 4096).unwrap();
    let keys: Vec<i32> = (0..count as i32).map(|key| key * 7).collect();
    let hashes: Vec<u32> = keys.iter().map(|&key| murmurhash32(key as u32)).collect();
    let column = IntKeys(&keys);
    let all_rows = all_rows(count as usize);
    let mut refs = vec![0; count as usize];
    let inserted = table
        .insert(
            &hashes,
            &column,
            RowMaskView::try_new(count as usize, &all_rows).unwrap(),
            None,
            &mut refs,
        )
        .unwrap();
    assert_eq!(inserted, count as usize);
    assert!(table.chunks() > 1, "the records span chunks");
    // Each block's pointer and length from one borrow, the last one
    // taken of it: a later borrow would retire the pointer.
    let (index, len) = {
        let words = table.index_words();
        (words.as_mut_ptr().cast(), words.len() * 8)
    };
    let (bases, lens) = (0..table.chunks())
        .map(|chunk| {
            let words = table.chunk_words(chunk);
            (words.as_mut_ptr().cast::<u8>(), words.len() * 8)
        })
        .unzip();
    let shared = Shared {
        index,
        len,
        bases,
        lens,
    };
    let mut words = vec![0; bloom::shared_words_for(count).unwrap()];
    let filter = bloom::SharedFilter::from_mut(&mut words).unwrap();
    filter.init();
    let mut found_words = all_rows.clone();
    let mut found = RowMask::try_new(count as usize, &mut found_words).unwrap();
    assert_eq!(
        refusal(bloom::probe_shared(&filter, &hashes, &mut found)),
        Some((Kind::WrongCall, Rule::FilterNotBuilt))
    );
    let built: usize = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let table = shared.table();
                    let built = table.try_build_bloom(&filter).unwrap();
                    while !filter.ready() {
                        std::thread::yield_now();
                    }
                    let mut found_words = all_rows.clone();
                    let mut found = RowMask::try_new(count as usize, &mut found_words).unwrap();
                    let left = bloom::probe_shared(&filter, &hashes, &mut found).unwrap();
                    assert_eq!(left, count as usize, "a key was rejected");
                    assert_eq!(found_words, all_rows, "a key was rejected");
                    usize::from(built)
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .sum()
    });
    assert_eq!(built, 1);
}

/// Chunks of words the tests of partitioning add as they fill, each
/// read and written only through its pointer, taken once.
struct Blocks {
    _storage: Vec<Vec<u64>>,
    bases: Vec<*mut u8>,
    lens: Vec<usize>,
}

impl Blocks {
    fn new() -> Self {
        Self {
            _storage: Vec::new(),
            bases: Vec::new(),
            lens: Vec::new(),
        }
    }

    fn add(&mut self, len: usize) -> u32 {
        // A vector, not a box: moving a box would retag its memory as
        // unique and retire the pointer taken here.
        let mut block = vec![0_u64; len / 8];
        let base = block.as_mut_ptr().cast::<u8>();
        // SAFETY: the block is aligned to 8, `len` bytes, used only here.
        unsafe { Chunks::init(base, len) }.unwrap();
        self._storage.push(block);
        self.bases.push(base);
        self.lens.push(len);
        (self.bases.len() - 1) as u32
    }

    fn chunks(&self) -> Chunks<'_> {
        // SAFETY: the blocks live as long as `self`, each a vector of its
        // own, and are accessed only through tables, chunk writers and
        // `records`.
        unsafe { Chunks::new(&self.bases, &self.lens) }.unwrap()
    }

    /// The used mark of every block.
    fn used(&self) -> Vec<u64> {
        self.bases
            .iter()
            // SAFETY: each block holds its 8-byte used mark first.
            .map(|&base| unsafe { base.cast::<u64>().read() })
            .collect()
    }

    /// The `N` words of the record at `reference`, which lies whole in
    /// its block.
    fn words<const N: usize>(&self, reference: u32) -> [u64; N] {
        let (chunk, byte) = placement(reference);
        assert!(byte + 8 * N <= self.lens[chunk], "past the block");
        // SAFETY: the words lie in the block, just checked, aligned to 8.
        unsafe { self.bases[chunk].add(byte).cast::<[u64; N]>().read() }
    }

    /// The (hash, next, key, payload) of every record of a chunk of
    /// records of one int4 key and one payload word.
    fn records(&self, chunk: u32) -> Vec<(u32, u32, i64, u64)> {
        let base = self.bases[chunk as usize].cast::<u64>();
        // SAFETY: the used mark and the records below it lie in the block.
        unsafe {
            let used = base.read() as usize;
            (CHUNK_HEADER..used)
                .step_by(32)
                .map(|byte| {
                    let record = base.add(byte / 8);
                    let header = record.read();
                    (
                        header as u32,
                        (header >> 32) as u32,
                        record.add(2).read() as i64,
                        record.add(3).read(),
                    )
                })
                .collect()
        }
    }
}

/// One key and a payload of a word.
const ONE_WORD: TableConfig = TableConfig {
    nkeys: 1,
    payload_size: 8,
};

/// One key and no payload.
const KEY_ONLY: TableConfig = TableConfig {
    nkeys: 1,
    payload_size: 0,
};

/// 200 rows, the key's square as payload.
fn partition_rows() -> (Vec<i32>, Vec<u32>, Vec<u8>) {
    let keys: Vec<i32> = (0..200).collect();
    let hashes = keys.iter().map(|&key| murmurhash32(key as u32)).collect();
    let payload = keys
        .iter()
        .flat_map(|&key| (key as u64 * key as u64).to_ne_bytes())
        .collect();
    (keys, hashes, payload)
}

/// Every row once, each in a chunk of its hash's partition, whole.
fn check_partitioned(blocks: &Blocks, owner: &[u32], shift: u32, keys: &[i32]) {
    let mut seen = vec![false; keys.len()];
    for (chunk, &partition) in owner.iter().enumerate() {
        if partition == u32::MAX {
            continue;
        }
        for (hash, next, key, payload) in blocks.records(chunk as u32) {
            assert_eq!(
                (hash >> shift) & 3,
                partition,
                "record in another partition"
            );
            assert_eq!(hash, murmurhash32(key as u32));
            assert_eq!(payload, (key * key) as u64);
            assert_eq!(next, 0);
            assert!(!seen[key as usize], "key {key} twice");
            seen[key as usize] = true;
        }
    }
    assert!(seen.iter().all(|&seen| seen), "a row is missing");
}

#[test]
fn a_chunk_splits_into_the_chunks_of_its_partitions() {
    let (keys, hashes, payload) = partition_rows();
    let column = IntKeys(&keys);
    let mut blocks = Blocks::new();
    let source = blocks.add(CHUNK_HEADER + 200 * 32);
    let mut words = all_rows(200);
    let mut refs = vec![0; 200];
    writer(&ONE_WORD, blocks.chunks())
        .unwrap()
        .append(
            source as usize,
            Some(&payload),
            &mut Batch::new(&hashes, &column, &mut words, &mut refs).unwrap(),
        )
        .unwrap();
    let len = CHUNK_HEADER + 8 * 32;
    let mut current: Vec<u32> = (0..4).map(|_| blocks.add(len)).collect();
    let mut owner = vec![u32::MAX, 0, 1, 2, 3];
    let mut from = CHUNK_HEADER;
    let mut copied = Vec::new();
    let mut new_refs = [0; 16];
    let mut split_hashes = [0; 16];
    loop {
        let partitions = Partitions {
            shift: 9,
            chunks: &current,
        };
        let split = writer(&ONE_WORD, blocks.chunks())
            .unwrap()
            .split(
                &partitions,
                source as usize,
                &mut from,
                &mut new_refs,
                &mut split_hashes,
            )
            .unwrap();
        for (&offset, &hash) in new_refs.iter().zip(&split_hashes).take(split.count) {
            assert_eq!(owner[(offset >> UNIT_BITS) as usize], (hash >> 9) & 3);
        }
        copied.extend_from_slice(&new_refs[..split.count]);
        match split.full {
            Some(partition) => {
                current[partition as usize] = blocks.add(len);
                owner.push(partition);
            }
            None if split.count == 0 => break,
            None => {}
        }
    }
    assert_eq!(copied.len(), 200);
    assert_eq!(from, CHUNK_HEADER + 200 * 32);
    check_partitioned(&blocks, &owner, 9, &keys);
    // Each copy is its source record whole: the source is not linked, so
    // its next is 0 as a copy's is.
    for &copy in &copied {
        let words = blocks.words::<4>(copy);
        assert_eq!(words, blocks.words::<4>(refs[words[2] as usize]));
    }
}

#[test]
fn partitions_past_the_hash_or_the_chunks_are_refused() {
    let mut blocks = Blocks::new();
    // Four chunks for partitions and a fifth, the source of a split.
    for _ in 0..5 {
        blocks.add(CHUNK_HEADER + 256 * 32);
    }
    let many = vec![0; 2 * MAX_PARTITIONS];
    let cases: [(u32, &[u32], Rule); 7] = [
        (0, &[], Rule::Partitions),
        (0, &[0, 1, 2], Rule::Partitions),
        (0, &many, Rule::Partitions),
        (31, &[0, 1, 2, 3], Rule::PartitionBits),
        (0, &[0, 1, 2, 9], Rule::NoChunk),
        (32, &[0], Rule::PartitionBits),
        // A shift whose sum with the bits of the count passes u32.
        (u32::MAX, &[0, 1], Rule::PartitionBits),
    ];
    // A lookup by partition into a table over the same chunks.
    let mut table = OwnedTable::new(&ONE_WORD, 64, CHUNK_HEADER + 256 * 32).unwrap();
    for _ in 0..4 {
        table.add_chunk().unwrap();
    }
    let keys = [1, 2, 3];
    let column = IntKeys(&keys);
    let (hashes, all) = key_batch(&keys);
    // The source holds records, so that a copy would show.
    let mut source = all.clone();
    writer(&ONE_WORD, blocks.chunks())
        .unwrap()
        .append(
            4,
            Some(&[0; 24]),
            &mut Batch::new(&hashes, &column, &mut source, &mut [0; 3]).unwrap(),
        )
        .unwrap();
    let used = blocks.used();
    // A payload of the NULL word alone, as of no column.
    let no_columns = PayloadColumns::new(&[], &[], 3).unwrap();
    for (shift, chunks, rule) in cases {
        let mut from = CHUNK_HEADER;
        let split = writer(&ONE_WORD, blocks.chunks()).unwrap().split(
            &Partitions { shift, chunks },
            4,
            &mut from,
            &mut [0; 4],
            &mut [0; 4],
        );
        assert_eq!(refusal(split), Some((Kind::WrongCall, rule)));
        assert_eq!(from, CHUNK_HEADER);
        let (mut pending_words, mut counts, mut nulls) = (all.clone(), vec![0; chunks.len()], 0);
        let appended = writer(&ONE_WORD, blocks.chunks())
            .unwrap()
            .append_partitioned_columns(
                &Partitions { shift, chunks },
                &no_columns,
                &mut Batch::new(&hashes, &column, &mut pending_words, &mut [0; 3]).unwrap(),
                &mut Appended {
                    rows: &mut counts,
                    nulls: &mut nulls,
                },
            );
        assert_eq!(refusal(appended), Some((Kind::WrongCall, rule)));
        assert_eq!(pending_words, all, "{rule:?}: a row appended");
        assert!(counts.iter().all(|&count| count == 0) && nulls == 0);
        assert_eq!(blocks.used(), used, "{rule:?}: a chunk changed");
        let (mut pending_words, mut inserted_words) = (all.clone(), vec![0; 1]);
        let found = table.table_mut().unwrap().find_or_insert_partitioned(
            &Partitions { shift, chunks },
            &mut Batch::new(&hashes, &column, &mut pending_words, &mut [0; 3]).unwrap(),
            &mut RowMask::try_new(3, &mut inserted_words).unwrap(),
        );
        assert_eq!(refusal(found), Some((Kind::WrongCall, rule)));
        assert_eq!(pending_words, all, "{rule:?}: a row resolved");
        assert_eq!(inserted_words, [0], "{rule:?}: a row inserted");
        assert_eq!(table.table().unwrap().stats().records, 0);
        for chunk in 0..4 {
            assert_eq!(table.chunk_words(chunk)[0], CHUNK_HEADER as u64);
        }
    }
    let mut from = CHUNK_HEADER;
    let split = writer(&ONE_WORD, blocks.chunks()).unwrap().split(
        &Partitions {
            shift: 0,
            chunks: &[0, 1],
        },
        1,
        &mut from,
        &mut [0; 4],
        &mut [0; 4],
    );
    assert_eq!(
        refusal(split),
        Some((Kind::WrongCall, Rule::SplitIntoItself))
    );
}

/// 70 rows go to 4 partitions at shift 3, the chunk of partition 3
/// having room for 5 records: each row's record lies in its partition's
/// chunk with its payload words, the counts add the rows appended to what
/// they held, the NULL bits have the column with a NULL, and exactly the
/// rows of partition 3 past its first 5 stay pending.
#[test]
fn rows_go_to_the_chunks_of_their_partitions() {
    // A NULL word and two columns.
    let config = TableConfig {
        nkeys: 1,
        payload_size: 24,
    };
    let keys: Vec<i32> = (0..70).collect();
    let column = IntKeys(&keys);
    let first: Vec<u64> = (0..70).map(|row| row * 3).collect();
    let second: Vec<u64> = (0..70).map(|row| row << 40).collect();
    let first_nulls: Vec<bool> = (0..70).map(|row| row % 4 == 1).collect();
    let second_nulls = [false; 70];
    let values: [&[u64]; 2] = [&first, &second];
    let nulls: [&[bool]; 2] = [&first_nulls, &second_nulls];
    let columns = PayloadColumns::new(&values, &nulls, 70).unwrap();
    // The partition bits are bits 3 and 4 of the hash.
    let hashes: Vec<u32> = (0..70).map(|row| (row % 4) << 3).collect();
    let size = record_bytes(&config).unwrap();
    let mut blocks = Blocks::new();
    let chunks: Vec<u32> = (0..4)
        .map(|partition| blocks.add(CHUNK_HEADER + if partition == 3 { 5 } else { 40 } * size))
        .collect();
    let mut counts = [7, 0, 0, 0];
    let mut seen = 0;
    let mut pending = all_rows(70);
    let mut refs = vec![0; 70];
    let appended = writer(&config, blocks.chunks())
        .unwrap()
        .append_partitioned_columns(
            &Partitions {
                shift: 3,
                chunks: &chunks,
            },
            &columns,
            &mut Batch::new(&hashes, &column, &mut pending, &mut refs).unwrap(),
            &mut Appended {
                rows: &mut counts,
                nulls: &mut seen,
            },
        )
        .unwrap();
    assert_eq!(appended, 18 + 18 + 17 + 5);
    // 18 rows of each of partitions 0 and 1, 17 of 2, 5 of 3.
    assert_eq!(counts, [7 + 18, 18, 17, 5]);
    assert_eq!(seen, 1, "the NULL bit of the first column");
    let left: Vec<usize> = (0..70).filter(|&row| selected(&pending, row)).collect();
    let expected: Vec<usize> = (0..70).filter(|row| row % 4 == 3).skip(5).collect();
    assert_eq!(left, expected);
    for row in (0..70).filter(|row| !expected.contains(row)) {
        assert_eq!(placement(refs[row]).0, row % 4, "row {row}");
        let words = blocks.words::<6>(refs[row]);
        let null = first_nulls[row];
        let value = if null { 0 } else { first[row] };
        assert_eq!(words[2], row as u64, "the key of row {row}");
        assert_eq!(words[3..], [u64::from(null), value, second[row]]);
    }
}

/// An append by partition takes 64 columns at most, and only a payload
/// of a NULL word and a word a column: 65 columns, and 2 columns for a
/// payload of 16 bytes, are refused, and nothing changes.
#[test]
fn an_append_by_partition_checks_its_columns() {
    let keys = [1, 2, 3];
    let column = IntKeys(&keys);
    let (hashes, all) = key_batch(&keys);
    let (value, null) = ([0_u64; 3], [false; 3]);
    let values = vec![&value[..]; 65];
    let nulls = vec![&null[..]; 65];
    let many = PayloadColumns::new(&values, &nulls, 3).unwrap();
    let two = PayloadColumns::new(&values[..2], &nulls[..2], 3).unwrap();
    let mut blocks = Blocks::new();
    let chunks: Vec<u32> = (0..2).map(|_| blocks.add(CHUNK_HEADER + 4096)).collect();
    for (payload_size, columns) in [(8 * 66, &many), (16, &two)] {
        let config = TableConfig {
            nkeys: 1,
            payload_size,
        };
        let (mut pending, mut counts, mut seen) = (all.clone(), [0; 2], 0);
        let appended = writer(&config, blocks.chunks())
            .unwrap()
            .append_partitioned_columns(
                &Partitions {
                    shift: 0,
                    chunks: &chunks,
                },
                columns,
                &mut Batch::new(&hashes, &column, &mut pending, &mut [0; 3]).unwrap(),
                &mut Appended {
                    rows: &mut counts,
                    nulls: &mut seen,
                },
            );
        assert_eq!(
            refusal(appended),
            Some((Kind::WrongCall, Rule::PartitionColumns)),
            "{} columns",
            columns.len()
        );
        assert_eq!((pending, counts, seen), (all.clone(), [0, 0], 0));
        assert_eq!(blocks.used(), [CHUNK_HEADER as u64; 2]);
    }
}

/// A split of no records would answer as the end of its chunk does;
/// one into a partition's chunk, or of records of another size, would
/// copy what it must not. Each fails, and nothing moves.
#[test]
fn a_split_that_cannot_be_done_is_refused() {
    let (keys, hashes, payload) = partition_rows();
    let column = IntKeys(&keys);
    let mut blocks = Blocks::new();
    let source = blocks.add(CHUNK_HEADER + 200 * 32);
    let mut words = all_rows(200);
    let mut refs = vec![0; 200];
    writer(&ONE_WORD, blocks.chunks())
        .unwrap()
        .append(
            source as usize,
            Some(&payload),
            &mut Batch::new(&hashes, &column, &mut words, &mut refs).unwrap(),
        )
        .unwrap();
    let targets: Vec<u32> = (0..4).map(|_| blocks.add(CHUNK_HEADER + 64 * 32)).collect();
    let wider = TableConfig {
        nkeys: 1,
        payload_size: 16,
    };
    let cases: [(&TableConfig, usize, u32, (Kind, Rule)); 3] = [
        (
            &ONE_WORD,
            0,
            targets[0],
            (Kind::WrongCall, Rule::EmptySplit),
        ),
        (
            &ONE_WORD,
            16,
            source,
            (Kind::WrongCall, Rule::SplitIntoItself),
        ),
        (&wider, 16, targets[0], (Kind::Damaged, Rule::NoRecord)),
    ];
    for (config, capacity, first, refused) in cases {
        let chunks = [first, targets[1], targets[2], targets[3]];
        let mut from = CHUNK_HEADER;
        let split = writer(config, blocks.chunks()).unwrap().split(
            &Partitions {
                shift: 9,
                chunks: &chunks,
            },
            source as usize,
            &mut from,
            &mut vec![0; capacity],
            &mut vec![0; capacity],
        );
        assert_eq!(refusal(split), Some(refused));
        assert_eq!(from, CHUNK_HEADER, "{refused:?}");
        for &target in &targets {
            assert!(blocks.records(target).is_empty(), "{refused:?}: copied");
        }
    }
}

/// A chunk writer of a table of `config` over `chunks`.
fn writer<'a>(config: &TableConfig, chunks: Chunks<'a>) -> Result<ChunkWriter<'a>, Error> {
    // SAFETY: a test's chunk writer is the one writer of the chunks it
    // writes while it lives, and no record of them is borrowed meanwhile.
    unsafe { ChunkWriter::new(config, chunks) }
}

/// Keys and their hashes as a batch's key column.
fn key_batch(keys: &[i32]) -> (Vec<u32>, Vec<u64>) {
    let hashes = keys.iter().map(|&key| murmurhash32(key as u32)).collect();
    (hashes, all_rows(keys.len()))
}

/// Whether the words of a mask select row `row`.
fn selected(words: &[u64], row: usize) -> bool {
    words[row / 64] >> (row % 64) & 1 == 1
}

/// Find or insert the records of `keys`: each row's reference, and the
/// words of the rows whose record the call created.
fn find_or_insert_keys(table: &mut OwnedTable, keys: &[i32]) -> (Vec<u32>, Vec<u64>) {
    let column = IntKeys(keys);
    let (hashes, rows) = key_batch(keys);
    let mut inserted_words = vec![0; rows.len()];
    let mut refs = vec![0; keys.len()];
    table
        .find_or_insert(
            &hashes,
            &column,
            RowMaskView::try_new(keys.len(), &rows).unwrap(),
            &mut refs,
            &mut RowMask::try_new(keys.len(), &mut inserted_words).unwrap(),
        )
        .unwrap();
    (refs, inserted_words)
}

#[test]
fn groups_go_to_the_chunks_of_their_partitions() {
    let config = ONE_WORD;
    // Records of 32 bytes, 8 to a chunk: the partitions fill.
    let mut table = OwnedTable::new(&config, 1024, CHUNK_HEADER + 8 * 32).unwrap();
    let mut current: Vec<u32> = (0..4).map(|_| table.add_chunk().unwrap() as u32).collect();
    let mut owner: Vec<u32> = (0..4).collect();
    let mut first = std::collections::HashMap::new();
    for batch in 0..3 {
        let keys: Vec<i32> = (0..100).map(|row| (batch * 100 + row) % 97).collect();
        let column = IntKeys(&keys);
        let (hashes, all) = key_batch(&keys);
        let mut pending_words = all.clone();
        let mut refs = vec![0; keys.len()];
        // The first row of each key the table lacks makes its record.
        let mut new = std::collections::HashSet::new();
        let expected: Vec<usize> = (0..keys.len())
            .filter(|&row| !first.contains_key(&keys[row]) && new.insert(keys[row]))
            .collect();
        let mut made = Vec::new();
        loop {
            let mut inserted_words = vec![0; all.len()];
            let mut inserted = RowMask::try_new(keys.len(), &mut inserted_words).unwrap();
            table
                .table_mut()
                .unwrap()
                .find_or_insert_partitioned(
                    &Partitions {
                        shift: 3,
                        chunks: &current,
                    },
                    &mut Batch::new(&hashes, &column, &mut pending_words, &mut refs).unwrap(),
                    &mut inserted,
                )
                .unwrap();
            made.extend((0..keys.len()).filter(|&row| selected(&inserted_words, row)));
            if pending_words.iter().all(|&word| word == 0) {
                break;
            }
            let mut full = [false; 4];
            for row in 0..keys.len() {
                if selected(&pending_words, row) {
                    full[((hashes[row] >> 3) & 3) as usize] = true;
                }
            }
            for partition in 0..4 {
                if full[partition] {
                    current[partition] = table.add_chunk().unwrap() as u32;
                    owner.push(partition as u32);
                }
            }
        }
        made.sort_unstable();
        assert_eq!(made, expected, "the inserted rows of batch {batch}");
        let reader = table.table().unwrap();
        for (row, &key) in keys.iter().enumerate() {
            let record = reader.record(refs[row]).unwrap();
            assert_eq!(record.keys[0], i64::from(key));
            assert_eq!(
                owner[(refs[row] >> UNIT_BITS) as usize],
                (hashes[row] >> 3) & 3,
                "a group outside its partition"
            );
            assert_eq!(*first.entry(key).or_insert(refs[row]), refs[row]);
        }
    }
    assert_eq!(table.table().unwrap().stats().records, 97);
}

/// The states of a group: flags, count, sum, min, max.
fn states(table: &OwnedTable, offset: u32) -> [i64; 5] {
    let reader = table.table().unwrap();
    let record = reader.record(offset).unwrap();
    let mut out = [0; 5];
    for (index, word) in out.iter_mut().enumerate() {
        *word = i64::from_ne_bytes(record.payload[8 * index..8 * index + 8].try_into().unwrap());
    }
    out
}

/// A lookup by partition stops every row once the records reach half
/// the buckets: the row that needs a record past them, and every row
/// after it, those of keys the table holds too.
#[test]
fn half_the_buckets_stops_every_row_of_a_lookup_by_partition() {
    // 1024 buckets take 512 records; 600 keys, then 6 the table holds.
    let mut table = OwnedTable::new(&ONE_WORD, 16, CHUNK_HEADER + 1000 * 32).unwrap();
    assert_eq!(table.table().unwrap().stats().buckets, 1024);
    let chunks: Vec<u32> = (0..4).map(|_| table.add_chunk().unwrap() as u32).collect();
    let keys: Vec<i32> = (0..600).chain(0..6).collect();
    let column = IntKeys(&keys);
    let (hashes, mut pending_words) = key_batch(&keys);
    let mut inserted_words = vec![0; pending_words.len()];
    let mut refs = vec![0; keys.len()];
    let resolved = table
        .table_mut()
        .unwrap()
        .find_or_insert_partitioned(
            &Partitions {
                shift: 3,
                chunks: &chunks,
            },
            &mut Batch::new(&hashes, &column, &mut pending_words, &mut refs).unwrap(),
            &mut RowMask::try_new(keys.len(), &mut inserted_words).unwrap(),
        )
        .unwrap();
    assert_eq!(resolved, 512);
    for row in 0..keys.len() {
        assert_eq!(
            selected(&pending_words, row),
            row >= 512,
            "row {row} pending"
        );
        assert_eq!(
            selected(&inserted_words, row),
            row < 512,
            "row {row} inserted"
        );
    }
    assert_eq!(table.table().unwrap().stats().records, 512);
}

/// A table of the keys, each with the states `of` gives it.
fn grouped(keys: &[i32], of: impl Fn(i32) -> [i64; 5], capacity: u64) -> (OwnedTable, Vec<u32>) {
    let config = TableConfig {
        nkeys: 1,
        payload_size: 40,
    };
    let mut table = OwnedTable::new(&config, capacity, CHUNK_HEADER + 16 * 56).unwrap();
    let (refs, _) = find_or_insert_keys(&mut table, keys);
    for (row, &key) in keys.iter().enumerate() {
        let mut writer = table.table_mut().unwrap();
        let payload = writer.payload_mut(refs[row]).unwrap();
        for (index, word) in of(key).iter().enumerate() {
            payload[8 * index..8 * index + 8].copy_from_slice(&word.to_ne_bytes());
        }
    }
    (table, refs)
}

/// A merge stops where a new group finds no room in its chunk, and
/// where the records reach half the buckets, with `*from` on the first
/// group not merged; with a chunk and a larger index it goes on to the
/// end.
#[test]
fn a_merge_stops_for_a_chunk_or_a_larger_index() {
    let states = |key: i32| [0b1110, 1, i64::from(key), 0, 0];
    let (mut into, _) = grouped(&(0..10).collect::<Vec<_>>(), states, 16);
    let (mut from, _) = grouped(&(0..600).collect::<Vec<_>>(), states, 1024);
    let record = into.table().unwrap().record_size();
    let mut chunk = into.chunks() - 1;
    let (mut stops, mut total) = (Vec::new(), 0);
    for source_chunk in 0..from.chunks() {
        let words = from.chunk_words(source_chunk).to_vec();
        let source = into.add_chunk_copy(&words).unwrap();
        let (mut at, mut here) = (CHUNK_HEADER, 0);
        loop {
            let (merged, stop) = into
                .table_mut()
                .unwrap()
                .merge(source, &mut at, chunk, add_first)
                .unwrap();
            here += merged;
            assert_eq!(at, CHUNK_HEADER + here * record, "on the first not merged");
            stops.push(stop);
            match stop {
                MergeStop::Done => break,
                MergeStop::ChunkFull => chunk = into.add_chunk().unwrap(),
                MergeStop::IndexFull => {
                    let records = into.table().unwrap().stats().records;
                    assert_eq!(records, 512, "half of 1024 buckets");
                    // A regrow links every record of every chunk it is
                    // given: as the grouping does, the source is hidden.
                    let used = into.chunk_words(source)[0];
                    into.chunk_words(source)[0] = CHUNK_HEADER as u64;
                    into.regrow(records * 2).unwrap();
                    into.chunk_words(source)[0] = used;
                }
            }
        }
        // A source merged is done with, as the grouping frees it.
        into.chunk_words(source)[0] = CHUNK_HEADER as u64;
        total += here;
    }
    assert_eq!(total, 600);
    assert!(stops.contains(&MergeStop::ChunkFull));
    assert_eq!(
        stops
            .iter()
            .filter(|&&stop| stop == MergeStop::IndexFull)
            .count(),
        1
    );
    assert_eq!(into.table().unwrap().stats().records, 600);
}

/// The states of each key's record, found by its keys.
fn states_of(table: &mut OwnedTable, keys: &[i32]) -> Vec<[i64; 5]> {
    let (refs, inserted_words) = find_or_insert_keys(table, keys);
    assert!(
        inserted_words.iter().all(|&word| word == 0),
        "a key is missing"
    );
    refs.iter().map(|&offset| states(table, offset)).collect()
}

/// A rule that adds the first words of two payloads, with an error of the
/// caller's own.
fn add_first(incoming: &[u8], ours: &mut [u8]) -> anyhow::Result<()> {
    let theirs = i64::from_ne_bytes(incoming[..8].try_into()?);
    let sum = i64::from_ne_bytes(ours[..8].try_into()?) + theirs;
    ours[..8].copy_from_slice(&sum.to_ne_bytes());
    Ok(())
}

#[test]
fn a_merge_by_a_rule_changes_known_keys_and_copies_new_ones() {
    let (mut into, _) = grouped(
        &(0..10).collect::<Vec<_>>(),
        |key| [key.into(), 0, 0, 0, 0],
        64,
    );
    let theirs = |key: i32| [i64::from(key) * 100, 7, 7, 7, 7];
    let (mut from, _) = grouped(&(5..15).collect::<Vec<_>>(), theirs, 64);
    let words = from.chunk_words(0).to_vec();
    let source = into.add_chunk_copy(&words).unwrap();
    let chunk = into.add_chunk().unwrap();
    let mut at = CHUNK_HEADER;
    let (merged, stop) = into
        .table_mut()
        .unwrap()
        .merge(source, &mut at, chunk, add_first)
        .unwrap();
    assert_eq!((merged, stop), (10, MergeStop::Done));
    // Keys 5 to 9 add theirs to ours; keys 10 to 14 are whole copies.
    let expected: Vec<[i64; 5]> = (0..15)
        .map(|key| match key {
            0..5 => [key.into(), 0, 0, 0, 0],
            5..10 => [i64::from(key) * 101, 0, 0, 0, 0],
            _ => theirs(key),
        })
        .collect();
    assert_eq!(states_of(&mut into, &(0..15).collect::<Vec<_>>()), expected);
    assert_eq!(into.table().unwrap().stats().records, 15);
}

#[test]
fn a_failing_rule_stops_the_merge_with_its_own_error() {
    let (mut into, _) = grouped(&[1, 2, 3], |key| [key.into(), 0, 0, 0, 0], 64);
    let (mut from, _) = grouped(&[1, 2, 3], |_| [10, 0, 0, 0, 0], 64);
    let words = from.chunk_words(0).to_vec();
    let source = into.add_chunk_copy(&words).unwrap();
    let chunk = into.add_chunk().unwrap();
    let mut at = CHUNK_HEADER;
    let mut calls = 0;
    let error = into
        .table_mut()
        .unwrap()
        .merge(source, &mut at, chunk, |incoming, ours| {
            calls += 1;
            if calls == 2 {
                anyhow::bail!("the rule refuses the second record");
            }
            add_first(incoming, ours)
        })
        .unwrap_err();
    assert!(error.to_string().contains("refuses the second"), "{error}");
    let firsts: Vec<i64> = states_of(&mut into, &[1, 2, 3])
        .iter()
        .map(|states| states[0])
        .collect();
    assert_eq!(firsts, [11, 2, 3], "the first merged");
    let record = into.table().unwrap().record_size();
    assert_eq!(at, CHUNK_HEADER + record, "on the record the rule refused");
}

#[test]
fn a_merge_refuses_a_record_found_in_its_source() {
    let (mut into, _) = grouped(&[7], |_| [1, 0, 0, 0, 0], 64);
    let (mut from, _) = grouped(&[7], |_| [2, 0, 0, 0, 0], 64);
    let words = from.chunk_words(0).to_vec();
    let source = into.add_chunk_copy(&words).unwrap();
    let chunk = into.add_chunk().unwrap();
    // The bucket of key 7 is damaged to name the record of the source,
    // which a merge reads: its payload would be the rule's both.
    let (hashes, _) = key_batch(&[7]);
    let layout = into.table().unwrap().layout;
    let at = layout.buckets_offset + (hashes[0] >> layout.bucket_shift) as usize * 4;
    let index = into.index_words();
    let mut bytes = index[at / 8].to_ne_bytes();
    bytes[at % 8..at % 8 + 4].copy_from_slice(
        &header::Place {
            chunk: source,
            byte: CHUNK_HEADER,
        }
        .reference()
        .to_ne_bytes(),
    );
    index[at / 8] = u64::from_ne_bytes(bytes);
    let mut from_byte = CHUNK_HEADER;
    let error = into
        .table_mut()
        .unwrap()
        .merge(source, &mut from_byte, chunk, add_first)
        .unwrap_err();
    // The crate's error, inside the rule's own type.
    let error = error.downcast_ref::<Error>().unwrap();
    assert_eq!(
        (error.kind(), error.rule()),
        (Kind::Damaged, Rule::MergedFound)
    );
}

#[test]
fn a_damaged_count_is_bounded_by_the_places_of_the_chunks() {
    let config = ONE_WORD;
    let mut table = OwnedTable::new(&config, 10, 4096).unwrap();
    table.add_chunk().unwrap();
    table.add_chunk().unwrap();
    // The header counts more records than the chunks could ever hold:
    // a walk takes for its bound the places a reference can name in
    // the two chunks.
    table.index_words()[NRECORDS / 8] = u64::MAX;
    let table = table.table().unwrap();
    let access = Access::new(&table.region, &table.layout);
    assert_eq!(access.records(), 2 << UNIT_BITS);
}

#[test]
fn misaligned_or_odd_blocks_are_refused() {
    let config = KEY_ONLY;
    let mut words = vec![0_u64; index_size(&config, 1000).unwrap().div_ceil(8) + 2];
    let len = words.len() * 8 - 16;
    let base = words.as_mut_ptr().cast::<u8>();
    // SAFETY: `base + 4` and `base + 8` with `len` bytes lie inside the
    // vector, which nothing else uses meanwhile.
    unsafe {
        let misaligned = base.add(4);
        assert_eq!(
            refusal(TableMut::create(
                misaligned,
                len,
                &config,
                1000,
                Chunks::none()
            )),
            Some((Kind::WrongCall, Rule::IndexAlign))
        );
        assert_eq!(
            refusal(Table::attach(misaligned, len, Chunks::none())),
            Some((Kind::WrongCall, Rule::IndexAlign))
        );
        let odd = TableMut::create(base, len - 4, &config, 1000, Chunks::none());
        assert_eq!(refusal(odd), Some((Kind::WrongCall, Rule::IndexLen)));
        let short = index_size(&config, 1000).unwrap() - 8;
        let short = TableMut::create(base, short, &config, 1000, Chunks::none());
        assert_eq!(refusal(short), Some((Kind::WrongCall, Rule::IndexSmall)));
        assert!(TableMut::create(base.add(8), len, &config, 1000, Chunks::none()).is_ok());
    }
    // Blocks whose used mark reads as an empty chunk's, so that only
    // the check of the chunk refuses them: one aligned, one 4 bytes in.
    let mut block = vec![0_u64; 8];
    let block_base = block.as_mut_ptr().cast::<u8>();
    // SAFETY: every base and length lies inside the vector, which
    // nothing else uses meanwhile.
    unsafe {
        block_base.cast::<u64>().write(CHUNK_HEADER as u64);
        let misaligned = block_base.add(32);
        misaligned
            .add(4)
            .cast::<u64>()
            .write_unaligned(CHUNK_HEADER as u64);
        let misaligned = misaligned.add(4);
        let cases = [
            (misaligned, 24, "misaligned"),
            (block_base, 28, "not a multiple of 8"),
            (block_base, 0, "shorter than its used mark"),
            (core::ptr::null_mut(), 24, "null"),
        ];
        for (base, len, what) in cases {
            let bases = [base];
            let lens = [len];
            // The array is taken as it is; the chunk, when a call
            // writes or walks it.
            let chunks = Chunks::new(&bases, &lens).unwrap();
            assert_eq!(
                refusal(chunks.check_all()),
                Some((Kind::WrongCall, Rule::Chunk)),
                "{what}"
            );
            let appended = append_one(chunks);
            assert!(
                refusal(appended) == Some((Kind::WrongCall, Rule::Chunk)),
                "an append to a chunk {what}"
            );
        }
        assert_eq!(
            refusal(Chunks::new(&[block_base], &[32, 32])),
            Some((Kind::WrongCall, Rule::Chunks)),
            "mismatched arrays"
        );
        let bases = [block_base];
        let lens = [32];
        let chunks = Chunks::new(&bases, &lens).unwrap();
        chunks.check_all().unwrap();
        assert_eq!(append_one(chunks).unwrap(), 1);
        assert_eq!(
            refusal(Chunks::init(block_base, 20)),
            Some((Kind::WrongCall, Rule::Block))
        );
        Chunks::init(block_base, 32).unwrap();
    }
    assert_eq!(block[0], CHUNK_HEADER as u64);
}

/// Append the row of key 7 to chunk 0 of `chunks`, in a table of an
/// int4 key and no payload, records of 24 bytes: the rows appended.
fn append_one(chunks: Chunks<'_>) -> Result<usize> {
    let keys = [7];
    let column = IntKeys(&keys[..]);
    let (hashes, mut words) = key_batch(&keys);
    let mut refs = [0];
    let config = KEY_ONLY;
    writer(&config, chunks)?.append(
        0,
        None,
        &mut Batch::new(&hashes, &column, &mut words, &mut refs)?,
    )
}

#[test]
fn chunks_past_the_limits_are_refused() {
    // One block as long as the longest chunk and a word more, and as
    // many chunks as a table has and one more, each the block's used
    // mark alone.
    let mut words = vec![0_u64; (MAX_CHUNK_LEN + 8) / 8];
    let base = words.as_mut_ptr().cast::<u8>();
    let bases = vec![base; MAX_CHUNKS + 1];
    let lens = vec![CHUNK_HEADER; MAX_CHUNKS + 1];
    // SAFETY: every base is the vector's start, valid for the lengths
    // given; only a chunk of the block alone is written.
    unsafe {
        base.cast::<u64>().write(CHUNK_HEADER as u64);
        // A chunk longer than 1 MiB has places that no reference can
        // name: refused when a call starts on it.
        let one = [base];
        let too_long = [MAX_CHUNK_LEN + 8];
        let longest = Chunks::new(&one, &too_long).unwrap();
        assert_eq!(
            refusal(longest.check_all()),
            Some((Kind::WrongCall, Rule::Chunk))
        );
        assert!(
            refusal(append_one(longest)) == Some((Kind::WrongCall, Rule::Chunk)),
            "an append to a chunk longer than 1 MiB"
        );
        assert_eq!(
            refusal(Chunks::init(base, MAX_CHUNK_LEN + 8)),
            Some((Kind::WrongCall, Rule::Block))
        );
        let long = [MAX_CHUNK_LEN];
        let longest = Chunks::new(&one, &long).unwrap();
        longest.check_all().unwrap();
        assert_eq!(append_one(longest).unwrap(), 1);
        assert!(Chunks::new(&bases[..MAX_CHUNKS], &lens[..MAX_CHUNKS]).is_ok());
        assert_eq!(
            refusal(Chunks::new(&bases, &lens)),
            Some((Kind::WrongCall, Rule::Chunks)),
            "more chunks than a reference can number"
        );
    }
}

/// PostgreSQL's `murmurhash32`, as the int4 kernel hashes a key: any
/// hash would do, and this one keeps the rows of the tests in the
/// partitions they always fell into.
fn murmurhash32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h
}

/// The fingerprint names what a record is: tables of the same count of
/// keys and payload size share it, and another count or size changes it.
#[test]
fn the_fingerprint_follows_the_layout_of_a_record() {
    let fingerprint = |nkeys, payload_size| {
        let config = TableConfig {
            nkeys,
            payload_size,
        };
        let table = OwnedTable::new(&config, 16, 4096).unwrap();
        table.table().unwrap().fingerprint()
    };
    assert_eq!(fingerprint(1, 8), fingerprint(1, 8));
    assert_ne!(
        fingerprint(1, 8),
        fingerprint(2, 8),
        "another count of keys"
    );
    assert_ne!(
        fingerprint(1, 8),
        fingerprint(1, 16),
        "another payload size"
    );
}

/// A set of chunks counts its chunks: none, or the ones a table added.
#[test]
fn chunks_count_themselves() {
    assert!(Chunks::none().is_empty());
    assert_eq!(Chunks::none().len(), 0);
    let mut table = OwnedTable::new(&KEY_ONLY, 16, 4096).unwrap();
    table.add_chunk().unwrap();
    let chunks = table.chunk_set().unwrap();
    assert!(!chunks.is_empty());
    assert_eq!(chunks.len(), 1);
}

/// Rows appended from payload columns to the chunks alone, before the
/// table has an index, are records of their keys with a word of NULL
/// bits and a word a column, 0 for a NULL.
#[test]
fn rows_go_from_payload_columns_to_chunks_alone() {
    let config = TableConfig {
        nkeys: 1,
        payload_size: 16,
    };
    let mut table = OwnedTable::new(&config, 16, CHUNK_HEADER + 8 * 40).unwrap();
    table.add_chunk().unwrap();
    let keys = [3, 4, 5];
    let column = IntKeys(&keys);
    let (hashes, mut words) = key_batch(&keys);
    let mut refs = [0; 3];
    let values: [&[u64]; 1] = [&[30, 40, 50]];
    let nulls: [&[bool]; 1] = [&[false, true, false]];
    let columns = PayloadColumns::new(&values, &nulls, 3).unwrap();
    let appended = writer(&config, table.chunk_set().unwrap())
        .unwrap()
        .append_columns(
            0,
            &columns,
            &mut Batch::new(&hashes, &column, &mut words, &mut refs).unwrap(),
        )
        .unwrap();
    assert_eq!(appended, 3);
    assert_eq!(words, [0], "every row went in");
    let table = table.table().unwrap();
    for (row, (&offset, null)) in refs.iter().zip([0_u64, 1, 0]).enumerate() {
        let record = table.record(offset).unwrap();
        assert_eq!(record.keys, [i64::from(keys[row])]);
        let value = if null == 1 { 0 } else { values[0][row] };
        assert_eq!(record.payload, [null, value].map(u64::to_ne_bytes).concat());
    }
}

/// A reset empties the table and keeps its index and chunks: no record
/// is left, and the same keys go in again, as new, at the same places.
#[test]
fn a_reset_table_is_empty_and_takes_its_rows_again() {
    let mut table = OwnedTable::new(&KEY_ONLY, 16, 4096).unwrap();
    let keys = [1, 2, 3];
    let (refs, _) = find_or_insert_keys(&mut table, &keys);
    assert_eq!(table.table().unwrap().stats().records, 3);
    table.reset().unwrap();
    assert_eq!(table.table().unwrap().stats().records, 0);
    assert_eq!(table.chunks(), 1, "the chunk stays");
    let (again, inserted) = find_or_insert_keys(&mut table, &keys);
    assert_eq!(inserted, all_rows(3), "every key is new again");
    assert_eq!(again, refs, "at the same places");
}

/// A merge stops at the room its chunk has: a chunk with room for one
/// record takes the first new key, and the second stops the merge with
/// its chunk full, `*from` on that key.
#[test]
fn a_merge_takes_no_more_than_its_chunk_has_room_for() {
    let record = record_bytes(&ONE_WORD).unwrap();
    let mut from = OwnedTable::new(&ONE_WORD, 16, CHUNK_HEADER + 2 * record).unwrap();
    find_or_insert_keys(&mut from, &[1, 2]);
    let words = from.chunk_words(0).to_vec();
    let mut into = OwnedTable::new(&ONE_WORD, 16, CHUNK_HEADER + record).unwrap();
    let chunk = into.add_chunk().unwrap();
    let source = into.add_chunk_copy(&words).unwrap();
    let mut at = CHUNK_HEADER;
    let (merged, stop) = into
        .table_mut()
        .unwrap()
        .merge(source, &mut at, chunk, add_first)
        .unwrap();
    assert_eq!((merged, stop), (1, MergeStop::ChunkFull));
    assert_eq!(at, CHUNK_HEADER + record, "on the key not merged");
    assert_eq!(into.chunk_words(chunk)[0], (CHUNK_HEADER + record) as u64);
}

/// The links that count leave `*from` at the end of the records they
/// linked, where the next link of the chunk starts.
#[test]
fn a_link_leaves_its_start_past_what_it_linked() {
    let keys = [1, 2, 2, 3];
    let column = IntKeys(&keys);
    let (hashes, _) = key_batch(&keys);
    let mut table = OwnedTable::new(&KEY_ONLY, 16, 4096).unwrap();
    let chunk = table.add_chunk().unwrap();
    let record = table.table().unwrap().record_size();
    for grouped in [false, true] {
        let (mut pending, mut refs) = (all_rows(4), [0; 4]);
        let mut writer = table.table_mut().unwrap();
        let mut from = table_used(&mut writer, chunk);
        let start = from;
        writer
            .append(
                chunk,
                None,
                &mut Batch::new(&hashes, &column, &mut pending, &mut refs).unwrap(),
            )
            .unwrap();
        let (linked, _) = if grouped {
            writer.link_grouped(chunk, &mut from).unwrap()
        } else {
            writer.link_counting(chunk, &mut from).unwrap()
        };
        assert_eq!(
            (linked, from),
            (4, start + 4 * record),
            "grouped: {grouped}"
        );
    }
}

/// The used mark of chunk `chunk`, where the next append starts.
fn table_used(table: &mut TableMut<'_>, chunk: usize) -> usize {
    let (mut cursor, mut out) = (Cursor::start(), [0; 64]);
    let mut last = CHUNK_HEADER;
    loop {
        let count = table.scan(&mut cursor, &mut out).unwrap();
        if count == 0 {
            return last;
        }
        for &reference in &out[..count] {
            let (owner, byte) = placement(reference);
            if owner == chunk {
                last = last.max(byte + table.record_size());
            }
        }
    }
}

/// A cursor stored as its integer and made again goes on where it was.
#[test]
fn a_cursor_stored_as_an_integer_goes_on_where_it_was() {
    let mut table = OwnedTable::new(&KEY_ONLY, 64, 4096).unwrap();
    let keys: Vec<i32> = (0..40).collect();
    find_or_insert_keys(&mut table, &keys);
    let all = scan_all(&mut table, 7).unwrap();
    let table = table.table_mut().unwrap();
    let (mut raw, mut out, mut walked) = (Cursor::start().raw(), [0; 7], Vec::new());
    loop {
        let mut cursor = Cursor::from_raw(raw);
        let count = table.scan(&mut cursor, &mut out).unwrap();
        if count == 0 {
            break;
        }
        walked.extend_from_slice(&out[..count]);
        raw = cursor.raw();
    }
    assert_eq!(walked, all);
}

/// A batch hands out the references it was given, and a lookup counts
/// the steps it took down the chains.
#[test]
fn a_batch_shows_its_references_and_a_lookup_its_steps() {
    let keys = [5, 5, 5];
    let column = IntKeys(&keys);
    let (hashes, mut pending) = key_batch(&keys);
    let mut table = OwnedTable::new(&KEY_ONLY, 16, 4096).unwrap();
    let chunk = table.add_chunk().unwrap();
    let mut refs = [0; 3];
    let mut batch = Batch::new(&hashes, &column, &mut pending, &mut refs).unwrap();
    table
        .table_mut()
        .unwrap()
        .append(chunk, None, &mut batch)
        .unwrap();
    let shown = batch.refs().to_vec();
    assert!(shown.iter().all(|&reference| reference != 0));
    let mut from = CHUNK_HEADER;
    table.table_mut().unwrap().link(chunk, &mut from).unwrap();
    let shared = table.table().unwrap();
    let (mut rows, mut found) = ([1], [0]);
    let mut matches = Matches::new(&mut rows, &mut found).unwrap();
    shared
        .probe(&hashes[..1], &IntKeys(&keys[..1]), &mut matches)
        .unwrap();
    assert_eq!(shared.next_match(&mut matches).unwrap(), 1);
    assert!(matches.steps() > 0, "a step down the chain");
    assert_eq!(shown.len(), 3);
}

/// An append by partition that fails part way gives the NULL columns of
/// the rows it placed before the failure: a key that cannot be read, a
/// partition's chunk that is no chunk, and a partition's count at its
/// most.
#[test]
fn an_append_by_partition_that_fails_keeps_the_nulls_it_saw() {
    let keys: Vec<i32> = (0..70).collect();
    let column = IntKeys(&keys);
    let (hashes, _) = key_batch(&keys);
    let (value, null) = ([0_u64; 70], [true; 70]);
    let (values, nulls) = ([&value[..]], [&null[..]]);
    let columns = PayloadColumns::new(&values, &nulls, 70).unwrap();
    let config = TableConfig {
        nkeys: 1,
        payload_size: 16,
    };
    // The partition of each row by the top bit of its hash; the rows of
    // partition 0 first, so that one is placed before a failure in 1.
    let first_of_one = (0..70).find(|&row| hashes[row] >> 31 == 1).unwrap();
    let placed_before = (0..first_of_one).count() as u64;
    for (failure, rule) in [
        ("a key not read", Rule::KeyRead),
        ("no chunk", Rule::UsedMark),
        ("a count at its most", Rule::PartitionCount),
    ] {
        let mut blocks = Blocks::new();
        let chunks: Vec<u32> = (0..2).map(|_| blocks.add(CHUNK_HEADER + 4096)).collect();
        let mut counts = [0; 2];
        match failure {
            // A used mark that ends no record.
            "no chunk" => {
                // SAFETY: the first word of the block of partition 1.
                unsafe { blocks.bases[1].cast::<u64>().write(12) };
            }
            "a count at its most" => counts[1] = u64::MAX,
            _ => {}
        }
        let (mut pending, mut seen) = (all_rows(70), 0);
        let failing = Failing(&column, 1);
        let source: &dyn KeySource = if failure == "a key not read" {
            &failing
        } else {
            &column
        };
        let failed = writer(&config, blocks.chunks())
            .unwrap()
            .append_partitioned_columns(
                &Partitions {
                    shift: 31,
                    chunks: &chunks,
                },
                &columns,
                &mut Batch::new(&hashes, source, &mut pending, &mut [0; 70]).unwrap(),
                &mut Appended {
                    rows: &mut counts,
                    nulls: &mut seen,
                },
            );
        let kind = if rule == Rule::UsedMark {
            Kind::Damaged
        } else {
            Kind::WrongCall
        };
        assert_eq!(refusal(failed), Some((kind, rule)), "{failure}");
        let placed = if failure == "a key not read" {
            64
        } else {
            placed_before
        };
        assert!(placed > 0, "{failure}: rows placed before the failure");
        assert_eq!(seen, 1, "{failure}: the NULL column of the rows placed");
    }
}
