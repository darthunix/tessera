//! Filters of counts: how many rows each hash may have, in memory the
//! caller owns, for a grouping that keeps only its largest groups. A first
//! pass over the rows adds each row's hash; a second pass asks each row
//! whether its hash can reach a floor, and drops the rows that cannot.
//! Neither filter ever understates a count, so a row it drops has fewer
//! rows of its hash than the floor; other hashes that share its place
//! only make it keep rows it could have dropped.
//!
//! **The filter of counters** is a power of two of blocks of 64 byte
//! counters. A hash picks one block and two different counters in it;
//! an add raises both by one, each stopping at 255, and the estimate of
//! the hash is the lesser. It answers floors well above the rows the
//! other hashes put on a counter, on average two for each row added over
//! the counters.
//!
//! **The filter of keys met twice** answers the floor of 2, where the
//! counters of a large input are too crowded. It is a power of two of
//! units of two blocks of 512 bits, the first array and the second; a
//! hash picks one unit and two different bits, the same in both blocks.
//! An add sets the bits in the second block where both are set in the
//! first, and in the first otherwise. So a hash added twice is always
//! marked, its bits set in the second block: its first add set them in
//! the first, and bits are never cleared. Its estimate is 2 when marked,
//! 1 when its bits are in the first block alone, 0 otherwise, and 2
//! stands for 2 or more.
//!
//! ```text
//!  m = the hash mixed over 64 bits; k = log2(blocks or units)
//!
//!  bit 63                          12 11                6 5          0
//!     ┌──────────────────────────────┬───────────────────┬────────────┐
//!     │ the block or unit: the top   │ step d - 1, from  │ position p │
//!     │ k bits (0 when k is 0)       │ these bits        │            │
//!     └──────────────────────────────┴───────────────────┴────────────┘
//!  counters:  p = m mod 64, the second (p + d) mod 64, d = 1 + bits
//!             6 to 11 mod 63
//!  bits:      p = m mod 512, the second (p + d) mod 512, d = 1 + bits
//!             9 to 17 mod 511
//!
//!  a unit of the filter of keys met twice, 16 words:
//!  ┌──────────────────────────────┬──────────────────────────────┐
//!  │ the first block, words 0..8  │ the second block, words 8..16│
//!  └──────────────────────────────┴──────────────────────────────┘
//! ```
//!
//! A probe keeps in a mask of rows those whose estimate reaches the
//! floor, a floor past what the filter can count taken as its most: 255
//! for the counters, 2 for the keys met twice. The calls take no memory.
//!
//! ```
//! use relhash::{RowMask, RowMaskView, counts};
//!
//! // Hash 7 added three times, hash 8 once.
//! let mut counters = vec![0; counts::counters_within(1 << 10)];
//! let mut twice = vec![0; counts::twice_within(100, 1 << 10)];
//! let hashes = [7, 7, 8, 7];
//! let all = RowMaskView::try_new(4, &[0b1111])?;
//! counts::add_counters(&mut counters, &hashes, &all)?;
//! counts::add_twice(&mut twice, &hashes, &all)?;
//! // Under a floor of 2 both filters keep the rows of hash 7, and drop
//! // the row of hash 8, which nothing else shares here.
//! let mut words = [0b1111];
//! let mut rows = RowMask::try_new(4, &mut words)?;
//! assert_eq!(counts::probe_counters(&counters, &hashes, 2, &mut rows)?, 3);
//! assert_eq!(counts::probe_twice(&twice, &hashes, 2, &mut rows)?, 3);
//! assert!(!rows.as_view().contains(2)?);
//! # Ok::<(), relhash::Error>(())
//! ```

#![forbid(unsafe_code)]

use crate::error::{Error, Result, Rule, ensure};
use crate::{RowMask, RowMaskView, check_rows, ones};

use super::lanes::prefetch;

/// The bytes of a block of either filter, a cache line.
pub const BLOCK_BYTES: usize = 64;

/// The most a counter counts: an estimate of 255 stands for 255 or more.
pub const MOST_COUNT: u8 = u8::MAX;

/// The words of a unit of the filter of keys met twice: two blocks.
pub const UNIT_WORDS: usize = 2 * BLOCK_BYTES / 8;

/// The words of one block of a unit.
const BLOCK_WORDS: usize = BLOCK_BYTES / 8;

/// The bits of each array for each key a filter of keys met twice is
/// sized for.
const BITS_PER_KEY: u64 = 16;

/// The bits of a block.
const BLOCK_BITS: u64 = BLOCK_BYTES as u64 * 8;

/// The estimate of a hash marked in the filter of keys met twice.
const TWICE: u8 = 2;

/// A hash mixed over all 64 bits, so that the block and the positions
/// take bits of every bit of the caller's hash: the finalizer of
/// SplitMix64.
#[inline(always)]
pub(super) fn mix(hash: u64) -> u64 {
    let mut mixed = hash;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The shift that takes a block's or a unit's index from the top bits of
/// a mixed hash, for a filter of `count` blocks or units, which must be a
/// power of two.
pub(super) fn shift_for(count: usize, bytes: usize) -> Result<u32> {
    ensure!(
        count.is_power_of_two(),
        Error::wrong_call(Rule::CountsSize).with(bytes)
    );
    Ok(64 - count.trailing_zeros())
}

/// The block of a mixed hash under `shift`: 0 for a filter of one.
#[inline(always)]
pub(super) fn block_of(mixed: u64, shift: u32) -> usize {
    mixed.checked_shr(shift).unwrap_or(0) as usize
}

/// The two counters of a hash within its block, never the same.
#[inline(always)]
pub(super) fn counters_of(mixed: u64) -> (usize, usize) {
    let first = (mixed & 63) as usize;
    let step = 1 + ((mixed >> 6) & 63) % 63;
    (first, (first + step as usize) & 63)
}

/// The two bits of a hash within a block of 512, never the same.
#[inline(always)]
pub(super) fn bits_of(mixed: u64) -> (u64, u64) {
    let first = mixed & (BLOCK_BITS - 1);
    let step = 1 + ((mixed >> 9) & 511) % (BLOCK_BITS - 1);
    (first, (first + step) & (BLOCK_BITS - 1))
}

/// Whether both bits are set in a block of 8 words.
#[inline(always)]
pub(super) fn both_set(block: &[u64], bits: (u64, u64)) -> bool {
    let set = |bit: u64| block[(bit / 64) as usize] >> (bit % 64) & 1 == 1;
    set(bits.0) && set(bits.1)
}

/// Set both bits in a block of 8 words.
#[inline(always)]
pub(super) fn set_both(block: &mut [u64], bits: (u64, u64)) {
    block[(bits.0 / 64) as usize] |= 1 << (bits.0 % 64);
    block[(bits.1 / 64) as usize] |= 1 << (bits.1 % 64);
}

/// The bytes of a filter of counters within `limit` bytes: the most
/// blocks of 64 bytes, a power of two, whose bytes are within the limit,
/// and one block where the limit holds none.
///
/// ```
/// use relhash::counts;
///
/// assert_eq!(counts::counters_within(0), 64);
/// assert_eq!(counts::counters_within(100), 64);
/// assert_eq!(counts::counters_within(32 << 20), 32 << 20);
/// assert_eq!(counts::counters_within((32 << 20) - 1), 16 << 20);
/// ```
pub fn counters_within(limit: usize) -> usize {
    let blocks = (limit / BLOCK_BYTES).max(1);
    (1usize << blocks.ilog2()) * BLOCK_BYTES
}

/// The words of a filter of keys met twice for `keys` keys within
/// `limit` bytes: the least power of two of units of 16 words that gives
/// each array 16 bits a key, halved while its bytes are more than the
/// limit, one unit at least. A smaller filter marks more hashes added
/// once.
///
/// ```
/// use relhash::counts;
///
/// // 32 keys fill one unit: two blocks of 512 bits, 16 bits a key in each.
/// assert_eq!(counts::twice_within(32, 1 << 20), counts::UNIT_WORDS);
/// assert_eq!(counts::twice_within(33, 1 << 20), 2 * counts::UNIT_WORDS);
/// // Within the limit, one unit at least.
/// assert_eq!(counts::twice_within(1 << 20, 4096), 4096 / 8);
/// assert_eq!(counts::twice_within(1 << 20, 0), counts::UNIT_WORDS);
/// ```
pub fn twice_within(keys: u64, limit: usize) -> usize {
    let wanted = keys
        .saturating_mul(BITS_PER_KEY)
        .div_ceil(BLOCK_BITS)
        .max(1);
    let most = (limit / (UNIT_WORDS * 8)).max(1);
    let units = wanted
        .checked_next_power_of_two()
        .and_then(|units| usize::try_from(units).ok())
        .unwrap_or(usize::MAX);
    let units = if units > most {
        1 << most.ilog2()
    } else {
        units
    };
    units * UNIT_WORDS
}

/// The blocks of a filter of counters of `bytes` bytes, and the shift of
/// their index.
fn counter_blocks(bytes: usize) -> Result<(usize, u32)> {
    ensure!(
        bytes.is_multiple_of(BLOCK_BYTES),
        Error::wrong_call(Rule::CountsSize).with(bytes)
    );
    let blocks = bytes / BLOCK_BYTES;
    Ok((blocks, shift_for(blocks, bytes)?))
}

/// The units of a filter of keys met twice of `nwords` words, and the
/// shift of their index.
fn twice_units(nwords: usize) -> Result<(usize, u32)> {
    let bytes = nwords.saturating_mul(8);
    ensure!(
        nwords.is_multiple_of(UNIT_WORDS),
        Error::wrong_call(Rule::CountsSize).with(bytes)
    );
    let units = nwords / UNIT_WORDS;
    Ok((units, shift_for(units, bytes)?))
}

/// The estimate of a hash, mixed, in a filter of counters whose blocks
/// are indexed by `shift`.
#[inline(always)]
pub(super) fn counter_estimate(counters: &[u8], shift: u32, mixed: u64) -> u8 {
    let block = block_of(mixed, shift) * BLOCK_BYTES;
    let (first, second) = counters_of(mixed);
    counters[block + first].min(counters[block + second])
}

/// The estimate of a hash, mixed, in a filter of keys met twice whose
/// units are indexed by `shift`: 2 marked, 1 in the first block alone, 0 neither.
#[inline(always)]
pub(super) fn twice_estimate(words: &[u64], shift: u32, mixed: u64) -> u8 {
    let unit = block_of(mixed, shift) * UNIT_WORDS;
    let bits = bits_of(mixed);
    if both_set(&words[unit + BLOCK_WORDS..unit + UNIT_WORDS], bits) {
        TWICE
    } else {
        u8::from(both_set(&words[unit..unit + BLOCK_WORDS], bits))
    }
}

/// Raise the counters of a hash, mixed, by one, each stopping at 255.
#[inline(always)]
pub(super) fn counter_add(counters: &mut [u8], shift: u32, mixed: u64) {
    let block = block_of(mixed, shift) * BLOCK_BYTES;
    let (first, second) = counters_of(mixed);
    for counter in [block + first, block + second] {
        counters[counter] = counters[counter].saturating_add(1);
    }
}

/// Add a hash, mixed, to a filter of keys met twice.
#[inline(always)]
pub(super) fn twice_add(words: &mut [u64], shift: u32, mixed: u64) {
    let unit = block_of(mixed, shift) * UNIT_WORDS;
    let bits = bits_of(mixed);
    let (first, second) = words[unit..unit + UNIT_WORDS].split_at_mut(BLOCK_WORDS);
    if both_set(first, bits) {
        set_both(second, bits);
    } else {
        set_both(first, bits);
    }
}

/// Ask memory for the block of each selected row of one word of a mask,
/// before the row's turn comes: a filter larger than the caches costs a
/// miss a row, which the rows of a word wait for together.
#[inline(always)]
fn ask_word<T>(
    filter: &[T],
    hashes: &[u64],
    base: usize,
    selected: u64,
    shift: u32,
    stride: usize,
) {
    for bit in ones(selected) {
        let start = block_of(mix(hashes[base + bit]), shift) * stride;
        prefetch(filter[start..].as_ptr().cast());
    }
}

/// Add the hash of each row of `rows` to a filter of counters: each of
/// its two counters goes up by one, and stops at 255. `hashes` holds a
/// hash per row.
///
/// # Errors
///
/// A filter whose bytes are not a power of two of blocks of 64, and
/// hashes of another row count than the mask, fail before any change.
///
/// ```
/// use relhash::{RowMaskView, counts};
///
/// let mut counters = vec![0; counts::counters_within(64)];
/// counts::add_counters(&mut counters, &[5, 5], &RowMaskView::try_new(2, &[0b11])?)?;
/// // One block: the two counters of hash 5 hold 2 each.
/// assert_eq!(counters.iter().map(|&c| u32::from(c)).sum::<u32>(), 4);
/// assert!(counts::add_counters(&mut counters[..63], &[5], &RowMaskView::try_new(1, &[1])?).is_err());
/// # Ok::<(), relhash::Error>(())
/// ```
pub fn add_counters(counters: &mut [u8], hashes: &[u64], rows: &RowMaskView<'_>) -> Result<()> {
    let (_, shift) = counter_blocks(counters.len())?;
    check_rows(rows.nrows(), &[hashes.len()])?;
    for index in 0..rows.nrows().div_ceil(64) {
        let selected = rows.word(index);
        let first = index * 64;
        ask_word(counters, hashes, first, selected, shift, BLOCK_BYTES);
        for bit in ones(selected) {
            counter_add(counters, shift, mix(hashes[first + bit]));
        }
    }
    Ok(())
}

/// Add the hash of each row of `rows` to a filter of keys met twice: a
/// hash whose bits are both in the first block gets them in the second,
/// any other gets them in the first. `hashes` holds a hash per row.
///
/// # Errors
///
/// A filter whose words are not a power of two of units of 16, and
/// hashes of another row count than the mask, fail before any change.
///
/// ```
/// use relhash::{RowMask, RowMaskView, counts};
///
/// let mut twice = vec![0; counts::twice_within(1, 0)];
/// let one = RowMaskView::try_new(1, &[1])?;
/// counts::add_twice(&mut twice, &[9], &one)?;
/// let mut words = [1];
/// // Added once: not marked, so a floor of 2 drops it.
/// assert_eq!(counts::probe_twice(&twice, &[9], 2, &mut RowMask::try_new(1, &mut words)?)?, 0);
/// counts::add_twice(&mut twice, &[9], &one)?;
/// let mut words = [1];
/// assert_eq!(counts::probe_twice(&twice, &[9], 2, &mut RowMask::try_new(1, &mut words)?)?, 1);
/// # Ok::<(), relhash::Error>(())
/// ```
pub fn add_twice(words: &mut [u64], hashes: &[u64], rows: &RowMaskView<'_>) -> Result<()> {
    let (_, shift) = twice_units(words.len())?;
    check_rows(rows.nrows(), &[hashes.len()])?;
    for index in 0..rows.nrows().div_ceil(64) {
        let selected = rows.word(index);
        let first = index * 64;
        ask_word(words, hashes, first, selected, shift, UNIT_WORDS);
        for bit in ones(selected) {
            twice_add(words, shift, mix(hashes[first + bit]));
        }
    }
    Ok(())
}

/// Keep in `rows` the rows whose estimate in a filter of counters reaches
/// `floor`, a floor past 255 taken as 255: the others have fewer rows of
/// their hash than the floor, and leave. `hashes` holds a hash per row.
/// The count of rows left is returned.
///
/// # Errors
///
/// A filter whose bytes are not a power of two of blocks of 64, and
/// hashes of another row count than the mask, fail before any change.
///
/// ```
/// use relhash::{RowMask, RowMaskView, counts};
///
/// let mut counters = vec![0; counts::counters_within(64)];
/// counts::add_counters(&mut counters, &[3, 3, 3], &RowMaskView::try_new(3, &[0b111])?)?;
/// let mut words = [1];
/// // Three adds reach a floor of 3, not one of 4.
/// assert_eq!(counts::probe_counters(&counters, &[3], 3, &mut RowMask::try_new(1, &mut words)?)?, 1);
/// assert_eq!(counts::probe_counters(&counters, &[3], 4, &mut RowMask::try_new(1, &mut words)?)?, 0);
/// # Ok::<(), relhash::Error>(())
/// ```
pub fn probe_counters(
    counters: &[u8],
    hashes: &[u64],
    floor: u32,
    rows: &mut RowMask<'_>,
) -> Result<usize> {
    let (_, shift) = counter_blocks(counters.len())?;
    let floor = u8::try_from(floor).unwrap_or(MOST_COUNT);
    probe(
        rows,
        hashes,
        |base, selected| {
            ask_word(counters, hashes, base, selected, shift, BLOCK_BYTES);
        },
        |hash| counter_estimate(counters, shift, mix(hash)) >= floor,
    )
}

/// Keep in `rows` the rows whose estimate in a filter of keys met twice
/// reaches `floor`, a floor past 2 taken as 2: under a floor of 2 or more
/// a row stays only where its hash is marked. `hashes` holds a hash per
/// row. The count of rows left is returned.
///
/// # Errors
///
/// A filter whose words are not a power of two of units of 16, and
/// hashes of another row count than the mask, fail before any change.
pub fn probe_twice(
    words: &[u64],
    hashes: &[u64],
    floor: u32,
    rows: &mut RowMask<'_>,
) -> Result<usize> {
    let (_, shift) = twice_units(words.len())?;
    let floor = u8::try_from(floor).unwrap_or(TWICE).min(TWICE);
    probe(
        rows,
        hashes,
        |base, selected| {
            ask_word(words, hashes, base, selected, shift, UNIT_WORDS);
        },
        |hash| twice_estimate(words, shift, mix(hash)) >= floor,
    )
}

/// Keep the rows of `rows` whose hash `keeps`, the blocks of each word's
/// rows asked of memory first by `ask`.
#[inline(always)]
fn probe(
    rows: &mut RowMask<'_>,
    hashes: &[u64],
    ask: impl Fn(usize, u64),
    keeps: impl Fn(u64) -> bool,
) -> Result<usize> {
    check_rows(rows.as_view().nrows(), &[hashes.len()])?;
    let mut left = 0;
    for (index, selected) in rows.words_mut().iter_mut().enumerate() {
        let first = index * 64;
        ask(first, *selected);
        let mut kept = 0;
        for bit in ones(*selected) {
            kept |= u64::from(keeps(hashes[first + bit])) << bit;
        }
        *selected = kept;
        left += kept.count_ones() as usize;
    }
    Ok(left)
}
