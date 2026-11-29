//! Measured sorts of items, as `tess_sort` sorts them, and the items of
//! a sort's table, as `tess_sort_items` writes them.
//!
//! An item is `w` words, its last word's low 32 bits the reference of its
//! record, as `tessera.h` draws it. The sorts take 1 thousand, 1 million
//! and 16 million items of 1, 2, 4 and 17 words in five orders: random,
//! sorted, reversed, few distinct keys, whose items still differ in their
//! references, and the order that makes a median of three choose its
//! worst pivots. A sort of 25 million items of 1, 2 and 4 words, the
//! sort of a `work_mem` of 1 GB, is the call a cancel waits for, as are
//! the items of a table of 25 million records. Each is measured against
//! `sort_unstable` over the same items, and the items against a plain
//! loop over the keys' columns.
//!
//! A sort sorts in place, so each call takes a fresh copy of its case's
//! items, made outside the counters. A case's items are made only when it
//! is measured or checked ([`Group::makes`]): the largest take 2 GiB. A
//! debug build, which only checks the cases, takes small counts.

use std::hint::black_box;

use anyhow::{Result, bail, ensure};
use pmu::{Counters, Reading};
use tessera_core::{ColumnView, RowMaskView};
use tessera_kernels::column_keys::KeyColumns;
use tessera_kernels::order;
use tessera_kernels::sort::{KeyKind, SortKey, item_words, sort_items};
use tessera_kernels::table::{MAX_CHUNK_LEN, OwnedTable, TableConfig};

use crate::support::runner::Runner;

/// The counts of items of the orders' cases.
const COUNTS: [usize; 3] = if cfg!(debug_assertions) {
    [1_000, 4_000, 16_000]
} else {
    [1_000, 1_000_000, 16_000_000]
};

/// The items of a sort of a `work_mem` of 1 GB, and the records of its
/// table.
const LARGE: usize = if cfg!(debug_assertions) {
    25_000
} else {
    25_000_000
};

/// The widths of the orders' cases, in words.
const WIDTHS: [usize; 4] = [1, 2, 4, 17];

/// The widths of the large sort and of the items of a table.
const LARGE_WIDTHS: [usize; 3] = [1, 2, 4];

/// Rows of a batch inserted into a sort's table.
const BATCH: usize = 1024;

#[derive(Clone, Copy)]
enum Order {
    Random,
    Sorted,
    Reversed,
    /// Keys of 16 values, items told apart by their references.
    Few,
    /// [`killer`].
    Killer,
}

const ORDERS: [(Order, &str); 5] = [
    (Order::Random, "random"),
    (Order::Sorted, "sorted"),
    (Order::Reversed, "reversed"),
    (Order::Few, "few"),
    (Order::Killer, "killer"),
];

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

/// Musser's sequence of `n` ranks, from 1 to `n`, against a quicksort
/// whose pivot is the median of the first, the middle and the last item:
/// each partition splits off two items. `n` is a multiple of 4.
fn killer(n: usize) -> Result<Vec<u64>> {
    ensure!(
        n.is_multiple_of(4),
        "the sequence takes a multiple of 4 items"
    );
    let half = n / 2;
    let mut ranks = vec![0; n];
    for i in 1..=half {
        if i % 2 == 1 {
            ranks[i - 1] = i as u64;
            ranks[i] = (half + i) as u64;
        }
        ranks[half + i - 1] = 2 * i as u64;
    }
    let mut seen = vec![false; n + 1];
    for &rank in &ranks {
        ensure!(
            (1..=n as u64).contains(&rank) && !std::mem::replace(&mut seen[rank as usize], true),
            "the sequence is not a permutation"
        );
    }
    Ok(ranks)
}

/// `count` items of `width` words in an order: every key word of an item
/// holds its key, and its last word the key's low 32 bits above its
/// reference, the item's place before any reordering.
fn items(count: usize, width: usize, order: Order) -> Result<Vec<u64>> {
    let mut state = 0x9e37_79b9_7f4a_7c15 ^ (count as u64) ^ ((width as u64) << 48);
    let ranks = match order {
        Order::Killer => killer(count)?,
        _ => Vec::new(),
    };
    let mut items = vec![0; count * width];
    for (at, item) in items.chunks_exact_mut(width).enumerate() {
        let key = match order {
            Order::Few => random(&mut state) % 16,
            Order::Killer => ranks[at],
            _ => random(&mut state),
        };
        item[..width - 1].fill(key);
        item[width - 1] = (key << 32) | at as u64;
    }
    if matches!(order, Order::Sorted | Order::Reversed) {
        reorder(width, &mut items, matches!(order, Order::Reversed))?;
    }
    Ok(items)
}

/// Put the items in order, or in reverse order.
fn reorder(width: usize, items: &mut [u64], reverse: bool) -> Result<()> {
    fn whole<const W: usize>(items: &mut [u64], reverse: bool) {
        let items = items.as_chunks_mut::<W>().0;
        items.sort_unstable();
        if reverse {
            items.reverse();
        }
    }
    match width {
        1 => whole::<1>(items, reverse),
        2 => whole::<2>(items, reverse),
        4 => whole::<4>(items, reverse),
        17 => whole::<17>(items, reverse),
        _ => bail!("no case of items of {width} words"),
    }
    Ok(())
}

/// The reference: `sort_unstable` over the items, then their references.
#[inline(never)]
fn reference(items: &mut [u64], width: usize, refs: &mut [u32]) -> Result<()> {
    fn plain<const W: usize>(items: &mut [u64], refs: &mut [u32]) {
        let items = items.as_chunks_mut::<W>().0;
        items.sort_unstable();
        for (item, slot) in items.iter().zip(refs) {
            *slot = item[W - 1] as u32;
        }
    }
    match width {
        1 => plain::<1>(items, refs),
        2 => plain::<2>(items, refs),
        4 => plain::<4>(items, refs),
        17 => plain::<17>(items, refs),
        _ => bail!("no case of items of {width} words"),
    }
    Ok(())
}

/// The counts of `iters` calls of `sort`, each over a fresh copy of
/// `given` made outside the counters.
fn sorts(
    counters: &Counters,
    iters: u64,
    given: &[u64],
    items: &mut [u64],
    refs: &mut [u32],
    mut sort: impl FnMut(&mut [u64], &mut [u32]) -> Result<()>,
) -> Result<Reading> {
    let mut total = Reading::default();
    for _ in 0..iters {
        items.copy_from_slice(given);
        let start = counters.read()?;
        sort(black_box(&mut *items), black_box(&mut *refs))?;
        total += counters.read()?.since(start);
    }
    Ok(total)
}

/// Register the sort of `count` items of `width` words in an order.
fn measure_sort(
    runner: &mut Runner,
    count: usize,
    width: usize,
    order: Order,
    name: &str,
) -> Result<()> {
    let mut group = runner.group(format!("sort/{width}w/{count}/{name}"));
    if !group.makes() {
        group.op("sort", || ())?;
        return group.op("reference", || ());
    }
    let given = items(count, width, order)?;
    let mut items = given.clone();
    let mut refs = vec![0; count];
    sort_items(&mut items, width, &mut refs)?;
    {
        // Gone before the counts: the largest case's copy takes 2 GiB.
        let mut expected = given.clone();
        let mut expected_refs = vec![0; count];
        reference(&mut expected, width, &mut expected_refs)?;
        ensure!(
            items == expected && refs == expected_refs,
            "the sort differs from sort_unstable"
        );
    }
    group.op_blocks("sort", |counters, iters| {
        sorts(
            counters,
            iters,
            &given,
            &mut items,
            &mut refs,
            |items, refs| sort_items(items, width, refs),
        )
    })?;
    group.op_blocks("reference", |counters, iters| {
        sorts(
            counters,
            iters,
            &given,
            &mut items,
            &mut refs,
            |items, refs| reference(items, width, refs),
        )
    })
}

/// The keys of a sort's table whose items take `width` words: an int4,
/// an int8, or three int8s, none nullable.
fn sort_keys(width: usize) -> Result<Vec<SortKey>> {
    let key = |kind| SortKey {
        kind,
        descending: false,
        nulls_first: false,
        nullable: false,
    };
    let keys = match width {
        1 => vec![key(KeyKind::Int32)],
        2 => vec![key(KeyKind::Int64)],
        4 => vec![key(KeyKind::Int64); 3],
        _ => bail!("no table of items of {width} words"),
    };
    ensure!(
        item_words(&keys)? == width,
        "the keys make items of another width"
    );
    Ok(keys)
}

/// A sort's table of `records` records of random keys, and the keys and
/// references of its records in their order.
struct SortTable {
    table: OwnedTable,
    keys: Vec<SortKey>,
    /// Per key, per record.
    columns: Vec<Vec<i64>>,
    refs: Vec<u32>,
}

impl SortTable {
    fn new(records: usize, width: usize) -> Result<Self> {
        let keys = sort_keys(width)?;
        let mut state = 0x2545_f491_4f6c_dd1d ^ (width as u64);
        let columns: Vec<Vec<i64>> = keys
            .iter()
            .map(|key| {
                (0..records)
                    .map(|_| match key.kind {
                        KeyKind::Int32 => i64::from(random(&mut state) as i32),
                        KeyKind::Int64 => random(&mut state) as i64,
                    })
                    .collect()
            })
            .collect();
        let config = TableConfig {
            nkeys: keys.len(),
            payload_size: 8,
        };
        let mut table = OwnedTable::new(&config, 0, MAX_CHUNK_LEN)?;
        let mut refs = vec![0; records];
        let hashes = [0; BATCH];
        let mut mask = [0; BATCH / 64];
        for first in (0..records).step_by(BATCH) {
            let rows = first..(first + BATCH).min(records);
            let words = every(rows.len(), &mut mask);
            let rows_mask = RowMaskView::try_new(rows.len(), words)?;
            let out = &mut refs[rows.clone()];
            let inserted = match keys[0].kind {
                KeyKind::Int32 => {
                    let values: Vec<Vec<i32>> = columns
                        .iter()
                        .map(|column| column[rows.clone()].iter().map(|&v| v as i32).collect())
                        .collect();
                    let views = values
                        .iter()
                        .map(|values| ColumnView::try_new(values, None))
                        .collect::<Result<Vec<_>, _>>()?;
                    table.insert(
                        &hashes[..rows.len()],
                        &KeyColumns(&views),
                        rows_mask,
                        None,
                        out,
                    )?
                }
                KeyKind::Int64 => {
                    let views = columns
                        .iter()
                        .map(|column| ColumnView::try_new(&column[rows.clone()], None))
                        .collect::<Result<Vec<_>, _>>()?;
                    table.insert(
                        &hashes[..rows.len()],
                        &KeyColumns(&views),
                        rows_mask,
                        None,
                        out,
                    )?
                }
            };
            ensure!(inserted == rows.len(), "the table ran out of room");
        }
        Ok(Self {
            table,
            keys,
            columns,
            refs,
        })
    }

    /// The reference: each record's item from the keys' columns, its keys
    /// in the order of their bits from the first word's top and its
    /// reference in the last word's low 32 bits.
    #[inline(never)]
    fn reference(&self, width: usize, items: &mut [u64]) -> usize {
        for (record, item) in items.chunks_exact_mut(width).enumerate() {
            item.fill(0);
            let mut bit = 0;
            for (key, column) in self.keys.iter().zip(&self.columns) {
                let (bits, value) = match key.kind {
                    KeyKind::Int32 => (32, u64::from((column[record] as i32 as u32) ^ (1 << 31))),
                    KeyKind::Int64 => (64, (column[record] as u64) ^ (1 << 63)),
                };
                put(item, bit, bits, value);
                bit += bits;
            }
            item[width - 1] |= u64::from(self.refs[record]);
        }
        self.refs.len()
    }
}

/// Write the `bits` low bits of `value` at bit `at` of `words`, counted
/// from the first word's top.
fn put(words: &mut [u64], at: usize, bits: usize, value: u64) {
    let (word, offset) = (at / 64, at % 64);
    let fits = 64 - offset;
    if bits <= fits {
        words[word] |= value << (fits - bits);
    } else {
        words[word] |= value >> (bits - fits);
        words[word + 1] |= value << (64 - (bits - fits));
    }
}

/// Register the items of a table of `records` records and items of
/// `width` words.
fn measure_items(runner: &mut Runner, records: usize, width: usize) -> Result<()> {
    let mut group = runner.group(format!("sort_items/{width}w/{records}"));
    if !group.makes() {
        group.op("items", || ())?;
        return group.op("reference", || ());
    }
    let mut table = SortTable::new(records, width)?;
    let mut items = vec![0; records * width];
    let count = order::items(&table.table.table_mut()?, &table.keys, &mut items)?;
    let mut expected = vec![0; records * width];
    ensure!(
        count == records && table.reference(width, &mut expected) == records && items == expected,
        "the items differ from the keys' columns"
    );
    drop(expected);
    let keys = table.keys.clone();
    group.op("items", || -> Result<usize> {
        order::items(&table.table.table_mut()?, &keys, black_box(&mut items))
    })?;
    group.op("reference", || {
        table.reference(width, black_box(&mut items))
    })
}

pub fn bench(runner: &mut Runner) -> Result<()> {
    for count in COUNTS {
        for width in WIDTHS {
            for (order, name) in ORDERS {
                measure_sort(runner, count, width, order, name)?;
            }
        }
    }
    for width in LARGE_WIDTHS {
        measure_sort(runner, LARGE, width, Order::Random, "random")?;
    }
    for width in LARGE_WIDTHS {
        measure_items(runner, LARGE, width)?;
    }
    Ok(())
}
