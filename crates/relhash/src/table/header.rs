//! The header at the start of a table's index, the sizes it fixes, and
//! the limits of chunks and references. The documentation of
//! `HEADER_SIZE` draws the index and its header with their offsets.
//!
//! The header is integers only, so any bytes read as some header, and a
//! check of it is a comparison of numbers. Its fields lie in the order of
//! [`Header`]. A call checks the header once and copies it into a
//! [`Layout`], which its loops use. Only the count of records changes
//! after the index is made; it is read and written atomically, through
//! the region.
//!
//! A chunk is a block of at most [`MAX_CHUNK_LEN`] bytes: its used mark,
//! then records one after another. A [`Place`] is where a record lies,
//! and a reference is a place packed into 32 bits.
#![forbid(unsafe_code)]

use core::mem::{offset_of, size_of};

use crate::error::{Error, Kind, Result, Rule, ensure};

use super::region::Region;

/// The format of the table this code writes and accepts: its index, its
/// chunks and its records. A change of the layout of any of them takes a
/// new version.
pub const FORMAT_VERSION: u32 = 2;
/// The most keys a record holds.
pub const MAX_KEYS: usize = 16;
/// The first eight bytes of a region: `RELHASH` in ASCII and a zero.
const MAGIC: u64 = u64::from_le_bytes(*b"RELHASH\0");
/// The fewest buckets a table has, as pg_batch chooses them.
pub(crate) const MIN_BUCKETS: u64 = 1024;
/// The most buckets: the count stays below 2^32.
pub(super) const MAX_BUCKETS: u64 = 1 << 31;
/// Bytes of a record before its keys: its hash, the reference of the
/// next record, the NULL bits and the size, at the offsets
/// [`RECORD_HASH_OFFSET`](crate::RECORD_HASH_OFFSET) and those beside it
/// name. The shortest record is this header and one key's slot.
pub const RECORD_HEADER: usize = 16;
/// Bytes of the slot of one key, a word in the machine's byte order;
/// the slots of a record's keys follow its header, in the order of the
/// keys.
pub const KEY_SLOT: usize = 8;
/// Bytes of the header of a table's index, 96, where its buckets start.
///
/// The index of a table is this header, then the buckets, 4 bytes each.
/// Every field is an integer in the machine's byte order:
///
/// ```text
///  byte    0           4           8           12          16
///          ┌───────────────────────┬───────────┬───────────┐
///        0 │ magic                 │ version   │ header    │
///          │                       │           │ size      │
///          ├───────────────────────┼───────────┴───────────┤
///       16 │ index length          │ buckets offset        │
///          ├───────────────────────┼───────────────────────┤
///       32 │ reserved              │ records               │
///          ├───────────┬───────────┼───────────┬───────────┤
///       48 │ buckets   │ bucket    │ record    │ payload   │
///          │           │ shift     │ size      │ size      │
///          ├───────────┼───────────┼───────────┴───────────┤
///       64 │ keys      │ flags     │ reserved              │
///          ├───────────┴───────────┼───────────────────────┤
///       80 │ reserved              │ reserved              │
///          ├───────────────────────┴───────────────────────┤
///       96 │ bucket 0, bucket 1, …  4 bytes each           │
///          └───────────────────────────────────────────────┘
/// ```
///
/// - magic: a number of 64 bits whose bytes are `RELHASH` and a zero on
///   a little-endian machine;
/// - version: the version of the format, [`FORMAT_VERSION`], at
///   [`VERSION_OFFSET`];
/// - header size: 96; buckets offset: 96, where the buckets start;
/// - index length: the bytes the index was made in, a multiple of 8;
/// - records: the records linked into the buckets;
/// - buckets: a power of two from 1024 to 2^31, as [`index_size`]
///   chooses them; bucket shift: 32 less the logarithm of the buckets,
///   so that the bucket of a hash is its high bits, `hash >> shift`;
/// - record size, payload size and keys: as [`Record`](crate::Record)
///   draws them;
/// - flags and every reserved word: 0.
///
/// A call checks the header before it uses the table: a header that
/// breaks one of these rules, or an index length past the bytes the
/// caller gives, is a damaged table.
pub const HEADER_SIZE: usize = size_of::<Header>();
/// Byte offset of the format version in the header.
pub const VERSION_OFFSET: usize = offset_of!(Header, version);
/// Offset of the record count.
pub(super) const NRECORDS: usize = offset_of!(Header, nrecords);
/// Bits of a record reference that hold its offset in its chunk, in
/// 8-byte units.
pub const UNIT_BITS: u32 = 17;
/// The most bytes a chunk has: its units fit [`UNIT_BITS`].
pub const MAX_CHUNK_LEN: usize = 8 << UNIT_BITS;
/// The most chunks a table has: their numbers fit the other bits.
pub const MAX_CHUNKS: usize = 1 << (32 - UNIT_BITS);
/// Bytes of a chunk before its first record: its used mark.
pub const CHUNK_HEADER: usize = 8;

/// Where a record lies: the number of its chunk and its first byte in
/// the chunk. A reference is the same two numbers packed into 32 bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Place {
    pub(super) chunk: usize,
    pub(super) byte: usize,
}

impl Place {
    /// The place a reference names.
    #[inline(always)]
    pub(super) fn of(reference: u32) -> Self {
        Self {
            chunk: (reference >> UNIT_BITS) as usize,
            byte: (reference & ((1 << UNIT_BITS) - 1)) as usize * 8,
        }
    }

    /// The reference of the record at this place.
    #[inline(always)]
    pub(super) fn reference(self) -> u32 {
        ((self.chunk as u32) << UNIT_BITS) | (self.byte / 8) as u32
    }
}

/// What a table is created with: its keys and the payload of every record.
/// A key is a word of 8 bytes, compared bit for bit: the table gives a
/// word no type, and the caller's source of keys puts each value in its
/// word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableConfig {
    /// The keys of a record; one to [`MAX_KEYS`].
    pub nkeys: usize,
    /// Bytes of payload per record, opaque to the table.
    pub payload_size: usize,
}

/// The header as it lies in the region.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(super) struct Header {
    magic: u64,
    version: u32,
    header_size: u32,
    region_len: u64,
    buckets_offset: u64,
    reserved_used: u64,
    nrecords: u64,
    nbuckets: u32,
    bucket_shift: u32,
    record_size: u32,
    payload_size: u32,
    nkeys: u32,
    flags: u32,
    reserved: [u64; 3],
}

const _: () = assert!(size_of::<Header>() == 96);

/// The validated, unchanging part of a header.
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub region_len: usize,
    pub buckets_offset: usize,
    pub nbuckets: u32,
    pub bucket_shift: u32,
    pub record_size: usize,
    pub payload_size: usize,
    pub nkeys: usize,
}

impl Layout {
    /// The most records that find or insert creates in the table: half its
    /// buckets, so that a chain stays short; more rows wait for a larger
    /// index.
    #[inline(always)]
    pub(super) fn most_records(&self) -> u64 {
        u64::from(self.nbuckets / 2)
    }

    /// The 8-byte words of a record after its keys: payload and padding.
    pub(super) fn tail_words(&self) -> usize {
        self.record_size / 8 - RECORD_HEADER / 8 - self.nkeys
    }

    /// A fingerprint of what a record is: the format, the count of keys,
    /// the record and payload sizes (FNV-1a). A table that spills writes
    /// its records' bytes to disk, and the blocks of the file carry this
    /// number; a table reads a block back only when the number is its own,
    /// so that the bytes of another table or another format are refused
    /// rather than read as records. The crate computes it, since only the
    /// crate knows what a record's bytes are.
    pub(super) fn fingerprint(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut feed = |byte: u8| {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        FORMAT_VERSION.to_le_bytes().into_iter().for_each(&mut feed);
        (self.nkeys as u32)
            .to_le_bytes()
            .into_iter()
            .for_each(&mut feed);
        (self.record_size as u64)
            .to_le_bytes()
            .into_iter()
            .for_each(&mut feed);
        (self.payload_size as u64)
            .to_le_bytes()
            .into_iter()
            .for_each(&mut feed);
        hash
    }
}

/// Bytes the index of a table for `capacity` records takes: the header
/// and the buckets, `HEADER_SIZE + 4 * buckets`. The buckets are the
/// least power of two that is at least 1024 and at least `2 * capacity`,
/// and at most 2^31: a table finds or inserts records until they are
/// half its buckets.
///
/// # Errors
///
/// A configuration of fewer than 1 or more than [`MAX_KEYS`] keys, or
/// whose record does not fit a chunk.
pub fn index_size(config: &TableConfig, capacity: u64) -> Result<usize> {
    check_config(config)?;
    Ok(HEADER_SIZE + bucket_count(capacity) as usize * 4)
}

/// Bytes of one record of a table of this configuration, as
/// [`Record`](crate::Record) draws it.
///
/// # Errors
///
/// A configuration of fewer than 1 or more than [`MAX_KEYS`] keys, or
/// whose record does not fit a chunk of [`MAX_CHUNK_LEN`] bytes.
pub fn record_bytes(config: &TableConfig) -> Result<usize> {
    Ok(check_config(config)? as usize)
}

/// The record size of a configuration, after checking its count of keys.
fn check_config(config: &TableConfig) -> Result<u32> {
    check_nkeys(config.nkeys, Kind::WrongCall)?;
    record_size(config.nkeys, config.payload_size)
}

/// Refuse a count of keys a table cannot have, given or read: `kind`
/// says which.
fn check_nkeys(nkeys: usize, kind: Kind) -> Result<()> {
    ensure!(
        (1..=MAX_KEYS).contains(&nkeys),
        Error::new(kind, Rule::KeyCount).with(nkeys)
    );
    Ok(())
}

/// Refuse a size that no record of a table has. A record is a multiple
/// of 8, a header and a key at least, and no more than a chunk holds
/// after its used mark; a size between the records would name places
/// where no record starts.
pub(super) fn check_record_size(size: usize) -> Result<()> {
    ensure!(
        record_size_fits(size),
        Error::wrong_call(Rule::RecordBytes).with(size)
    );
    Ok(())
}

/// Whether `size` bytes can be the records of a table, as
/// [`check_record_size`] says.
#[inline(always)]
fn record_size_fits(size: usize) -> bool {
    size.is_multiple_of(8)
        && (RECORD_HEADER + KEY_SLOT..=MAX_CHUNK_LEN - CHUNK_HEADER).contains(&size)
}

/// Bytes of a record: its header, the key slots and the payload, rounded
/// up to 8, at most what a chunk has room for after its used mark: a
/// larger record could never be appended. A table is not made for one;
/// a header that claims one is read as [`record_size_of`] reads it, and
/// every reference of such a table is refused, since no record fits.
fn record_size(nkeys: usize, payload_size: usize) -> Result<u32> {
    let size = record_size_of(nkeys, payload_size).filter(|&size| record_size_fits(size as usize));
    let Some(size) = size else {
        return Err(Error::wrong_call(Rule::RecordFit)
            .with(payload_size)
            .and(nkeys));
    };
    Ok(size)
}

/// Bytes of a record as [`record_size`] computes them, without the bound
/// of a chunk: `None` past the 32 bits a header holds.
#[inline]
fn record_size_of(nkeys: usize, payload_size: usize) -> Option<u32> {
    payload_size
        .checked_add(RECORD_HEADER + KEY_SLOT * nkeys)
        .and_then(|size| size.checked_add(7))
        .map(|size| size & !7)
        .and_then(|size| u32::try_from(size).ok())
}

/// The bucket count for `capacity` records: a power of two of at least
/// [`MIN_BUCKETS`] and at least twice the capacity.
fn bucket_count(capacity: u64) -> u32 {
    let wanted = capacity
        .saturating_mul(2)
        .clamp(MIN_BUCKETS, MAX_BUCKETS)
        .next_power_of_two();
    // A power of two of at most MAX_BUCKETS, which a u32 holds.
    const _: () = assert!(MAX_BUCKETS <= u32::MAX as u64);
    wanted as u32
}

/// The shift that turns a hash into a bucket index: its high bits.
fn bucket_shift(nbuckets: u32) -> u32 {
    32 - nbuckets.trailing_zeros()
}

/// The layout of a configuration's records, for appending to chunks
/// before the table has an index: the bucket fields are the smallest
/// index's, which appending does not read.
pub(super) fn chunk_layout(config: &TableConfig) -> Result<Layout> {
    let len = index_size(config, 0)?;
    Header::new(config, 0, len)?.validate(len)
}

impl Header {
    /// The header of a new table's index of `len` bytes.
    pub(super) fn new(config: &TableConfig, capacity: u64, len: usize) -> Result<Self> {
        let record_size = check_config(config)?;
        ensure!(
            len.is_multiple_of(8),
            Error::wrong_call(Rule::IndexLen).with(len)
        );
        let needed = index_size(config, capacity)?;
        ensure!(
            len >= needed,
            Error::wrong_call(Rule::IndexSmall).with(len).and(needed)
        );
        let nbuckets = bucket_count(capacity);
        Ok(Self {
            magic: MAGIC,
            version: FORMAT_VERSION,
            header_size: HEADER_SIZE as u32,
            region_len: len as u64,
            buckets_offset: HEADER_SIZE as u64,
            reserved_used: 0,
            nrecords: 0,
            nbuckets,
            bucket_shift: bucket_shift(nbuckets),
            record_size,
            payload_size: config.payload_size as u32,
            nkeys: config.nkeys as u32,
            flags: 0,
            reserved: [0; 3],
        })
    }

    /// The header of a larger index of `len` bytes for `capacity` records,
    /// with no record linked yet: the layout stays, the buckets are the
    /// ones [`index_size`] gives the capacity.
    pub(super) fn with_capacity(&self, capacity: u64, len: usize) -> Result<Self> {
        let nbuckets = bucket_count(capacity);
        ensure!(
            len.is_multiple_of(8) && HEADER_SIZE + nbuckets as usize * 4 <= len,
            Error::wrong_call(Rule::IndexBuckets)
                .with(len)
                .and(nbuckets)
        );
        ensure!(
            nbuckets >= self.nbuckets,
            Error::wrong_call(Rule::IndexShrinks).with(self.nbuckets)
        );
        Ok(Self {
            region_len: len as u64,
            nrecords: 0,
            nbuckets,
            bucket_shift: bucket_shift(nbuckets),
            ..*self
        })
    }

    /// Read the header at the start of a region: the counters with acquire
    /// ordering, since insertions in other processes move them; the other
    /// fields change only under one writer, before the table is shared,
    /// and are read without ordering.
    pub(super) fn load<R: Region>(region: &R) -> Self {
        // trust: header
        let word = |field| region.load_u32_relaxed(field);
        // trust: header
        let long = |field| region.load_u64_relaxed(field);
        let reserved = offset_of!(Header, reserved);
        // The count before the used mark: an insertion reserves room, then
        // counts, so a count read with acquire is covered by any used mark
        // read after it, and a header read while others insert still has
        // no more records than used bytes.
        // trust: record-count
        let nrecords = region.load_u64(NRECORDS);
        Self {
            magic: long(offset_of!(Header, magic)),
            version: word(offset_of!(Header, version)),
            header_size: word(offset_of!(Header, header_size)),
            region_len: long(offset_of!(Header, region_len)),
            buckets_offset: long(offset_of!(Header, buckets_offset)),
            reserved_used: long(offset_of!(Header, reserved_used)),
            nrecords,
            nbuckets: word(offset_of!(Header, nbuckets)),
            bucket_shift: word(offset_of!(Header, bucket_shift)),
            record_size: word(offset_of!(Header, record_size)),
            payload_size: word(offset_of!(Header, payload_size)),
            nkeys: word(offset_of!(Header, nkeys)),
            flags: word(offset_of!(Header, flags)),
            reserved: [0, 8, 16].map(|at| long(reserved + at)),
        }
    }

    /// Write the header at the start of a region.
    pub(super) fn store<R: Region>(&self, region: &R) {
        region.store_u64(offset_of!(Header, magic), self.magic);
        region.store_u32(offset_of!(Header, version), self.version);
        region.store_u32(offset_of!(Header, header_size), self.header_size);
        region.store_u64(offset_of!(Header, region_len), self.region_len);
        region.store_u64(offset_of!(Header, buckets_offset), self.buckets_offset);
        region.store_u64(offset_of!(Header, reserved_used), self.reserved_used);
        region.store_u64(NRECORDS, self.nrecords);
        region.store_u32(offset_of!(Header, nbuckets), self.nbuckets);
        region.store_u32(offset_of!(Header, bucket_shift), self.bucket_shift);
        region.store_u32(offset_of!(Header, record_size), self.record_size);
        region.store_u32(offset_of!(Header, payload_size), self.payload_size);
        region.store_u32(offset_of!(Header, nkeys), self.nkeys);
        region.store_u32(offset_of!(Header, flags), self.flags);
        for (word, &value) in self.reserved.iter().enumerate() {
            region.store_u64(offset_of!(Header, reserved) + 8 * word, value);
        }
    }

    /// Whether every reserved word is 0. The words are or'ed, not compared
    /// as an array: that was a call of `memcmp`, a loop of 24 steps that
    /// every proof reading a header had to unwind.
    #[inline]
    fn reserved_clear(&self) -> bool {
        self.reserved_used | self.reserved[0] | self.reserved[1] | self.reserved[2] == 0
    }

    /// Check every field against the format and the `len` bytes given, and
    /// return the layout the table works with.
    ///
    /// Every call of the table checks the header, so the checks run as
    /// plain comparisons; the rule that failed is found only then, by the
    /// same checks in [`Self::explain`], kept out of line.
    #[inline]
    pub(super) fn validate(&self, len: usize) -> Result<Layout> {
        match self.layout_if_valid(len) {
            Some(layout) => Ok(layout),
            None => self.refused(len),
        }
    }

    /// The layout when every check of [`Self::explain`] passes.
    #[inline]
    fn layout_if_valid(&self, len: usize) -> Option<Layout> {
        let region_len = usize::try_from(self.region_len).ok()?;
        let nkeys = self.nkeys as usize;
        let payload_size = self.payload_size as usize;
        let nbuckets = self.nbuckets;
        let buckets_offset = usize::try_from(self.buckets_offset).ok()?;
        let buckets_end = buckets_offset.checked_add(nbuckets as usize * 4)?;
        let fixed = self.magic == MAGIC
            && self.version == FORMAT_VERSION
            && self.header_size as usize == HEADER_SIZE
            && self.flags == 0
            && region_len <= len
            && region_len.is_multiple_of(8)
            && region_len >= HEADER_SIZE
            && (1..=MAX_KEYS).contains(&nkeys);
        if !fixed {
            return None;
        }
        let valid = self.record_size == record_size_of(nkeys, payload_size)?
            && nbuckets.is_power_of_two()
            && u64::from(nbuckets) >= MIN_BUCKETS
            && self.bucket_shift == bucket_shift(nbuckets)
            && buckets_offset == HEADER_SIZE
            && buckets_end <= region_len
            && self.reserved_clear();
        valid.then_some(Layout {
            region_len,
            buckets_offset,
            nbuckets,
            bucket_shift: self.bucket_shift,
            record_size: self.record_size as usize,
            payload_size,
            nkeys,
        })
    }

    /// The rule of a header the fast checks refused. The two checks are
    /// one rule written twice, so they never judge apart; were they to,
    /// the full one decides.
    #[cold]
    #[inline(never)]
    fn refused(&self, len: usize) -> Result<Layout> {
        let layout = self.explain(len);
        debug_assert!(
            layout.is_err(),
            "the fast check of a header refused what the full one accepts"
        );
        layout
    }

    /// The checks of [`Self::validate`], each with its rule.
    fn explain(&self, len: usize) -> Result<Layout> {
        ensure!(self.magic == MAGIC, Error::damaged(Rule::Magic));
        ensure!(
            self.version == FORMAT_VERSION,
            Error::damaged(Rule::Version).with(self.version)
        );
        ensure!(
            self.header_size as usize == HEADER_SIZE,
            Error::damaged(Rule::HeaderSize).with(self.header_size)
        );
        ensure!(
            self.flags == 0,
            Error::damaged(Rule::Flags).with(self.flags)
        );
        let region_len = usize::try_from(self.region_len).ok();
        let Some(region_len) = region_len.filter(|&n| n <= len) else {
            return Err(Error::damaged(Rule::IndexLength)
                .with(len)
                .and(self.region_len));
        };
        ensure!(
            region_len.is_multiple_of(8) && region_len >= HEADER_SIZE,
            Error::damaged(Rule::IndexShape).with(region_len)
        );
        let nkeys = self.nkeys as usize;
        check_nkeys(nkeys, Kind::Damaged)?;
        let payload_size = self.payload_size as usize;
        let record_size = record_size_of(nkeys, payload_size);
        ensure!(
            Some(self.record_size) == record_size,
            Error::damaged(Rule::RecordSize)
                .with(self.record_size)
                .and(record_size.unwrap_or(u32::MAX))
        );
        let nbuckets = self.nbuckets;
        ensure!(
            nbuckets.is_power_of_two() && u64::from(nbuckets) >= MIN_BUCKETS,
            Error::damaged(Rule::BucketCount).with(nbuckets)
        );
        ensure!(
            self.bucket_shift == bucket_shift(nbuckets),
            Error::damaged(Rule::BucketShift)
                .with(nbuckets)
                .and(self.bucket_shift)
        );
        let buckets_offset = usize::try_from(self.buckets_offset).ok();
        let buckets_end = buckets_offset.and_then(|off| off.checked_add(nbuckets as usize * 4));
        let buckets = Error::damaged(Rule::Buckets)
            .with(region_len)
            .and(self.buckets_offset);
        let (Some(buckets_offset), Some(buckets_end)) = (buckets_offset, buckets_end) else {
            return Err(buckets);
        };
        ensure!(
            buckets_offset == HEADER_SIZE && buckets_end <= region_len,
            buckets
        );
        ensure!(self.reserved_clear(), Error::damaged(Rule::Reserved));
        Ok(Layout {
            region_len,
            buckets_offset,
            nbuckets,
            bucket_shift: self.bucket_shift,
            record_size: self.record_size as usize,
            payload_size,
            nkeys,
        })
    }
}
