//! Records: how a record lies in its chunk, and how it is found, written
//! and published.
//!
//! A record is a header of 16 bytes (its hash, the reference of the next
//! record of its chain, the NULL bits of its keys and its length), a
//! word per key, then the payload. The documentation of [`Record`] draws
//! it with its offsets.
//!
//! The one writer of a chunk writes a record whole, then publishes it
//! first in its bucket's chain by a compare-and-swap of the bucket, which
//! releases the record's bytes to a reader that acquires the bucket. The
//! design of `relhash`, in "Several processes at once", draws the steps
//! and their memory orders. A published record never moves, and while
//! others may read it, never changes; the one writer of a table may
//! change its next field, a key or its payload.

use crate::error::{Error, Kind, Result, Rule, ensure};

use super::header::{CHUNK_HEADER, KEY_SLOT, Layout, NRECORDS, Place, RECORD_HEADER, UNIT_BITS};
use super::keys::WordKeys;
use super::region::Region;

/// The offset in a record of its hash, a `u32` in the machine's byte
/// order, as [`Record`] draws the record.
pub const RECORD_HASH_OFFSET: usize = 0;
/// The offset in a record of the reference of the next record of its
/// chain, a `u32`: 0 at the chain's end, and in a chunk that no table
/// links yet.
pub const RECORD_NEXT_OFFSET: usize = 4;
/// The offset in a record of the NULL bits of its keys, a `u32`: bit `k`
/// set when key `k` is NULL.
pub const RECORD_NULL_BITS_OFFSET: usize = 8;
/// The offset in a record of its size in units of 8 bytes, a `u32`, the
/// same in every record of a table.
pub const RECORD_SIZE_OFFSET: usize = 12;

/// The steps down a chain after which a walk goes on out of line, where
/// it also stops at a cycle: a healthy table's chains are far shorter.
pub(super) const LONG_CHAIN: u64 = 64;

/// A record as the table exposes it: its hash, its NULL bits, its keys
/// and its payload.
///
/// In its chunk a record is a header of 16 bytes, a slot of 8 bytes for
/// each key, then the payload, padded with zeros to a multiple of 8.
/// Every record of a table has the size in the index's header, which
/// [`record_bytes`](crate::record_bytes) gives for a configuration. A
/// table has 1 to [`MAX_KEYS`](crate::MAX_KEYS) keys, each a word of 8
/// bytes that the table compares bit for bit and gives no type: a
/// [`KeySource`](crate::KeySource) gives each row's words. A NULL key
/// holds 0 in its slot and sets its bit of the NULL bits.
///
/// ```text
///  byte 0       4       8            12      16       24
///       ┌───────┬───────┬────────────┬───────┬────────┬───┬─────────┐
///       │ hash  │ next  │ NULL bits  │ size  │ key 0  │ … │ payload │
///       │       │       │ bit k: key │ / 8   │ 8 bytes│   │ padded  │
///       │       │       │ k is NULL  │       │        │   │ to 8    │
///       └───────┴───────┴────────────┴───────┴────────┴───┴─────────┘
/// ```
///
/// - hash: the hash the row came with;
/// - next: the reference of the next record of the chain, 0 at its end,
///   as [`Chunks`](crate::Chunks) draws a reference;
/// - size / 8: the record's size in units of 8 bytes.
///
/// [`RECORD_HASH_OFFSET`], [`RECORD_NEXT_OFFSET`],
/// [`RECORD_NULL_BITS_OFFSET`] and [`RECORD_SIZE_OFFSET`] name the
/// offsets of the header's fields, [`RECORD_HEADER`](crate::RECORD_HEADER)
/// its bytes and [`KEY_SLOT`](crate::KEY_SLOT) a key's slot, so that a
/// caller that keeps chunks of records, as a spill to disk does, reads
/// them by these names.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Record<'a> {
    /// The hash it was inserted with.
    pub hash: u32,
    /// Bit `k` set: key `k` is NULL, and its slot holds 0.
    pub null_bits: u32,
    /// One slot per key, in key order.
    pub keys: &'a [i64],
    /// The payload, as many bytes as the table was created for.
    pub payload: &'a [u8],
}

/// A published record, cut into its parts once: the fields of its header
/// read from a fixed array, the key slots and the payload are slices.
pub(super) struct View<'r> {
    header: &'r [u8; RECORD_HEADER],
    keys: &'r [i64],
    payload: &'r [u8],
}

impl<'r> View<'r> {
    #[inline(always)]
    fn field(&self, at: usize) -> u32 {
        let h = self.header;
        u32::from_ne_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]])
    }

    #[inline(always)]
    pub(super) fn hash(&self) -> u32 {
        self.field(RECORD_HASH_OFFSET)
    }

    #[inline(always)]
    pub(super) fn next(&self) -> u32 {
        self.field(RECORD_NEXT_OFFSET)
    }

    #[inline(always)]
    pub(super) fn null_bits(&self) -> u32 {
        self.field(RECORD_NULL_BITS_OFFSET)
    }

    /// The length the record claims, in bytes.
    #[inline(always)]
    pub(super) fn len(&self) -> usize {
        self.field(RECORD_SIZE_OFFSET) as usize * 8
    }

    #[inline(always)]
    pub(super) fn keys(&self) -> &'r [i64] {
        self.keys
    }

    #[inline(always)]
    pub(super) fn payload(&self) -> &'r [u8] {
        self.payload
    }

    #[inline]
    pub(super) fn record(&self) -> Record<'r> {
        Record {
            hash: self.hash(),
            null_bits: self.null_bits(),
            keys: self.keys,
            payload: self.payload,
        }
    }
}

/// Whether two records hold the same key slots, compared slot by slot: a
/// slice comparison would call memcmp for the one or two slots a key has.
#[inline(always)]
pub(super) fn same_keys(a: &[i64], b: &[i64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y)
}

/// Record-level access during one operation, with the counters as read at
/// its start.
///
/// The fields of the layout the loops need are copied in, not borrowed,
/// so that they stay in registers across the row loops instead of being
/// reloaded through a reference on every row.
pub(super) struct Access<'r, R> {
    region: &'r R,
    buckets_offset: usize,
    bucket_shift: u32,
    record_size: usize,
    payload_size: usize,
    nkeys: usize,
    /// The record count, at most the places a reference can name in the
    /// chunks: a walk longer than this repeats a record.
    nrecords: u64,
}

// A copy shares the region; written out, since a derive would ask `R` to
// be `Copy`.
impl<R> Clone for Access<'_, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for Access<'_, R> {}

impl<'r, R: Region> Access<'r, R> {
    #[inline]
    pub(super) fn new(region: &'r R, layout: &Layout) -> Self {
        // The fields are written out, not taken from `for_chunks`: through
        // that call the loops of the probe, of find or insert and of a
        // sort's items compiled anew, some of them longer.
        let mut access = Self {
            region,
            buckets_offset: layout.buckets_offset,
            bucket_shift: layout.bucket_shift,
            record_size: layout.record_size,
            payload_size: layout.payload_size,
            nkeys: layout.nkeys,
            nrecords: 0,
        };
        access.refresh();
        access
    }

    /// Access for appending to chunks alone, which reads nothing of the
    /// index: a shared build appends before any participant made one.
    #[inline]
    pub(super) fn for_chunks(region: &'r R, layout: &Layout) -> Self {
        Self {
            region,
            buckets_offset: layout.buckets_offset,
            bucket_shift: layout.bucket_shift,
            record_size: layout.record_size,
            payload_size: layout.payload_size,
            nkeys: layout.nkeys,
            nrecords: 0,
        }
    }

    /// Bytes of a record.
    #[inline(always)]
    pub(super) fn record_size(&self) -> usize {
        self.record_size
    }

    /// Read the record count, bounded by the places a reference can name
    /// in the chunks, 2^UNIT_BITS a chunk: a count in the header past it is
    /// damaged, and must not let a walk around a loop go on and on. A
    /// shift, not the chunks' lengths summed or divided by the record
    /// size, so that the bound costs every call next to nothing.
    #[inline]
    fn refresh(&mut self) {
        let places = (self.region.chunks() as u64) << UNIT_BITS;
        // trust: record-count
        self.nrecords = self.region.load_u64(NRECORDS).min(places);
    }

    /// The record at `offset`, which must lie within a chunk past its used
    /// mark's word and claim the table's record length; `kind` says who
    /// gave the offset, the caller or the table's blocks.
    #[inline(always)]
    pub(super) fn locate(&mut self, offset: u32, kind: Kind) -> Result<View<'r>> {
        self.place(offset, kind)?;
        // SAFETY: `place` just accepted the offset.
        unsafe { self.open(offset) }
    }

    /// Where the record at `offset` lies, which must be within its chunk
    /// past the used mark's word; the first half of [`Self::locate`], which
    /// reads nothing of the record, so that a caller can prefetch it.
    ///
    /// The bound is the chunk's length, not its used mark: references come
    /// from calls over the same table, and reading the mark would race with
    /// the participants appending to a shared table. A reference past the
    /// mark reads the chunk's unused bytes, never memory outside it. An
    /// offset outside is an error of `kind`: who gave it, the caller or the
    /// table's blocks.
    #[inline(always)]
    pub(super) fn place(&self, offset: u32, kind: Kind) -> Result<Place> {
        let Place { chunk, byte } = Place::of(offset);
        if chunk >= self.region.chunks()
            || byte < CHUNK_HEADER
            || byte + self.record_size > self.region.chunk_len(chunk)
        {
            return Err(outside(kind, offset));
        }
        Ok(Place { chunk, byte })
    }

    /// The record at `offset`, which must claim the table's record length;
    /// the second half of [`Self::locate`].
    ///
    /// # Safety
    ///
    /// [`Self::place`] accepted `offset` during this operation.
    #[inline(always)]
    pub(super) unsafe fn open(&self, offset: u32) -> Result<View<'r>> {
        // SAFETY: `place` accepted the offset, the caller promises.
        unsafe { self.open_at(self.spot(Place::of(offset)), offset) }
    }

    /// The record at `offset`, whose spot the caller resolved, as
    /// [`Self::open`] gives it.
    ///
    /// # Safety
    ///
    /// [`Self::place`] accepted `offset` during this operation, and `spot`
    /// is the spot of that place.
    #[inline(always)]
    pub(super) unsafe fn open_at(&self, spot: R::Spot, offset: u32) -> Result<View<'r>> {
        // SAFETY: the caller's contract.
        let view = unsafe { self.view_at(spot) };
        if view.len() != self.record_size {
            return Err(misplaced(offset));
        }
        Ok(view)
    }

    /// The spot of a place.
    ///
    /// # Safety
    ///
    /// [`Self::place`] accepted the place, or it lies below its chunk's
    /// used mark.
    #[inline(always)]
    pub(super) unsafe fn spot(&self, Place { chunk, byte }: Place) -> R::Spot {
        // SAFETY: the caller's contract.
        unsafe { self.region.spot(chunk, byte) }
    }

    /// Where the payload of the record at `offset` starts, the record
    /// checked as [`Self::locate`] checks it.
    #[inline(always)]
    pub(super) fn payload_spot(&mut self, offset: u32, kind: Kind) -> Result<R::Spot> {
        self.locate(offset, kind)?;
        let Place { chunk, byte } = self.place(offset, kind)?;
        // SAFETY: the payload lies within a record that `locate` accepted.
        Ok(unsafe {
            self.spot(Place {
                chunk,
                byte: byte + RECORD_HEADER + self.nkeys * KEY_SLOT,
            })
        })
    }

    /// The payload at a spot [`Self::payload_spot`] gave, to change in
    /// place.
    ///
    /// # Safety
    ///
    /// The spot comes from [`Self::payload_spot`] during this operation,
    /// the caller has the table to itself, and no other slice of the same
    /// payload is alive while this one is.
    #[inline(always)]
    #[allow(clippy::mut_from_ref)]
    pub(super) unsafe fn payload_mut(&self, spot: R::Spot) -> &'r mut [u8] {
        // SAFETY: the caller's contract.
        unsafe { self.region.chunk_bytes_mut(spot, self.payload_size) }
    }

    /// Hint that the bucket of a hash will be read soon.
    #[inline(always)]
    pub(super) fn prefetch_bucket(&self, hash: u32) {
        self.region.prefetch(self.bucket(hash));
    }

    /// Hint that the record at a spot will be read soon.
    #[inline(always)]
    pub(super) fn prefetch_record(&self, spot: R::Spot) {
        self.region.prefetch_record(spot);
    }

    /// The record count as last read.
    #[inline(always)]
    pub(super) fn records(&self) -> u64 {
        self.nrecords
    }

    /// Check that `steps` steps down a chain stay within the record count:
    /// a longer chain is corrupt.
    #[inline(always)]
    pub(super) fn check_steps(&mut self, steps: u64) -> Result<()> {
        if steps >= self.nrecords {
            self.refresh();
            if steps >= self.nrecords {
                return Err(cycle());
            }
        }
        Ok(())
    }

    /// The record at a place `place` accepted.
    ///
    /// # Safety
    ///
    /// The record lies within its chunk, as `place` checks, and is
    /// published, or the caller is its chunk's one writer.
    #[inline(always)]
    pub(super) unsafe fn view(&self, place: Place) -> View<'r> {
        // SAFETY: the caller's contract.
        unsafe { self.view_at(self.spot(place)) }
    }

    /// The record at a spot, as [`Self::view`] gives it.
    ///
    /// # Safety
    ///
    /// As [`Self::view`], for the place of the spot.
    #[inline(always)]
    pub(super) unsafe fn view_at(&self, spot: R::Spot) -> View<'r> {
        let (nkeys, payload_size) = (self.nkeys, self.payload_size);
        // SAFETY: the caller's contract: a located record lies within its
        // chunk and is never written again once published.
        // trust: record
        let bytes = unsafe { self.region.chunk_bytes(spot, self.record_size) };
        // SAFETY: the header checked that the record size is the 16 bytes
        // of the record header, 8 per key and the payload, rounded up, so
        // the three parts lie within `bytes`; the record starts at a
        // multiple of 8 in a region aligned to 8, so the key slots, 16
        // bytes in, are aligned for `i64`, and any 8 bytes are an `i64`.
        unsafe {
            let base = bytes.as_ptr();
            View {
                header: &*base.cast::<[u8; RECORD_HEADER]>(),
                keys: core::slice::from_raw_parts(base.add(RECORD_HEADER).cast::<i64>(), nkeys),
                payload: core::slice::from_raw_parts(
                    base.add(RECORD_HEADER + nkeys * KEY_SLOT),
                    payload_size,
                ),
            }
        }
    }

    /// The byte offset of the bucket of a hash.
    #[inline]
    fn bucket(&self, hash: u32) -> usize {
        self.buckets_offset + (hash >> self.bucket_shift) as usize * 4
    }

    /// The first record of the chain of a hash's bucket, 0 for none.
    #[inline]
    pub(super) fn head(&self, hash: u32) -> u32 {
        // SAFETY: `hash >> bucket_shift` is below the bucket count, since
        // the shift leaves as many bits as the count's logarithm, and the
        // bucket array was checked to lie within the region.
        // trust: bucket-head
        unsafe { self.region.load_u32_in(self.bucket(hash)) }
    }

    /// [`Self::find`] for the record with the NULL bits and keys of
    /// another: the next record of the same keys.
    #[inline(always)]
    pub(super) fn find_same(
        &mut self,
        offset: u32,
        hash: u32,
        null_bits: u32,
        keys: &[i64],
    ) -> Result<u32> {
        self.find(offset, hash, |other| {
            other.null_bits() == null_bits && same_keys(other.keys(), keys)
        })
    }

    /// Walk the chain from `offset` to the first record with `hash` that
    /// `matches` and return its offset, 0 for none (a record never lies at
    /// 0, chunk 0's used mark does); a chain longer than the record count is
    /// corrupt. Past [`LONG_CHAIN`] steps the walk goes on in
    /// [`Self::find_long`], where it also stops at a cycle.
    #[inline(always)]
    pub(super) fn find(
        &mut self,
        mut offset: u32,
        hash: u32,
        mut matches: impl FnMut(&View<'r>) -> bool,
    ) -> Result<u32> {
        let mut steps = 0;
        // One compare a step, as the bound alone took: the record count or
        // a long chain, whichever comes first.
        let mut limit = self.nrecords.min(LONG_CHAIN);
        while offset != 0 {
            if steps == limit {
                if steps == LONG_CHAIN {
                    // A copy: given `self`, the loops would keep it in
                    // memory, not in registers.
                    return (*self).find_long(offset, hash, steps, matches);
                }
                self.refresh();
                if steps >= self.nrecords {
                    return Err(cycle());
                }
                limit = self.nrecords.min(LONG_CHAIN);
            }
            steps += 1;
            let view = self.locate(offset, Kind::Damaged)?;
            if view.hash() == hash && matches(&view) {
                return Ok(offset);
            }
            offset = view.next();
        }
        Ok(0)
    }

    /// [`Self::find`] from `offset`, `steps` down its chain: the walk also
    /// stops at a cycle, by Brent's method. A saved place moves to where
    /// the walk is at each doubling of its steps, and a walk that meets it
    /// again has gone round a cycle: it stops within a few times the
    /// records of the chain, whatever the record count says.
    #[cold]
    #[inline(never)]
    pub(super) fn find_long(
        mut self,
        mut offset: u32,
        hash: u32,
        mut steps: u64,
        mut matches: impl FnMut(&View<'r>) -> bool,
    ) -> Result<u32> {
        let mut saved = offset;
        let mut save_at = steps * 2;
        while offset != 0 {
            if steps >= self.nrecords {
                self.refresh();
                if steps >= self.nrecords {
                    return Err(cycle());
                }
            }
            steps += 1;
            let view = self.locate(offset, Kind::Damaged)?;
            if view.hash() == hash && matches(&view) {
                return Ok(offset);
            }
            offset = view.next();
            if offset == saved {
                return Err(cycle());
            }
            if steps == save_at {
                saved = offset;
                save_at *= 2;
            }
        }
        Ok(0)
    }

    /// Check every chunk as [`Self::room`] does, for a call over all of
    /// them that must fail before it changes anything: a chunk that cannot
    /// be one, or a used mark that ends no record, fails here and not half
    /// way through.
    pub(super) fn check_chunks(&self) -> Result<()> {
        for chunk in 0..self.region.chunks() {
            self.room(chunk)?;
        }
        Ok(())
    }

    /// The used mark of a chunk this operation writes or walks, and how
    /// many more records fit it. The chunk is checked first, as every call
    /// checks a chunk it starts on; a mark that is not a record boundary
    /// within the chunk is corrupt.
    #[inline]
    pub(super) fn room(&self, chunk: usize) -> Result<(usize, usize)> {
        if chunk >= self.region.chunks() {
            return Err(no_chunk(chunk));
        }
        let len = self.region.chunk_len(chunk);
        if !self.region.chunk_fits(chunk) {
            return Err(super::chunks::bad_chunk(chunk, len));
        }
        // SAFETY: the chunk exists, and the caller is its one writer.
        // trust: used-mark
        let used = unsafe { self.region.chunk_used(chunk) };
        let used = super::chunks::used_mark(used, len, self.record_size)
            .ok_or_else(|| bad_used(chunk, used))?;
        Ok((used, (len - used) / self.record_size))
    }

    /// Store the used mark of a chunk this operation wrote.
    ///
    /// # Safety
    ///
    /// The caller is the chunk's one writer, and `used` is a record
    /// boundary within it.
    #[inline]
    pub(super) unsafe fn set_used(&self, chunk: usize, used: usize) {
        // SAFETY: the caller's contract.
        unsafe { self.region.set_chunk_used(chunk, used as u64) };
    }

    /// Write the record at a place of a chunk this operation appends to,
    /// from row `bit` of a word's keys; `payload` is the row's payload,
    /// `None` for zeros. `N` is the key count and
    /// `T` the words after the keys (payload and padding) when the caller
    /// knows them, 0 to take them from the layout.
    ///
    /// Everything past the header is written in 8-byte words: the key
    /// slots, then the payload and its padding up to the record size, so
    /// that a payload of a few bytes costs a store or two, not a call.
    ///
    /// # Safety
    ///
    /// The place lies past the chunk's used mark and within it, and this
    /// operation is the chunk's one writer; `keys` was made for this
    /// table's key count; `N` and `T` are 0 or this table's.
    #[inline(always)]
    pub(super) unsafe fn write<const N: usize, const T: usize>(
        &self,
        Place { chunk, byte }: Place,
        hash: u32,
        keys: &WordKeys,
        bit: usize,
        payload: Option<&[u8]>,
    ) {
        let record_size = self.record_size;
        debug_assert!(N == 0 || N == self.nkeys);
        // SAFETY: the caller's contract: the record lies within the chunk,
        // past its used mark, and nothing else reads or writes it yet.
        let bytes = unsafe {
            self.region
                .chunk_bytes_mut(self.region.spot(chunk, byte), record_size)
        };
        // SAFETY: the caller's contract on `keys`, `N` and `T`.
        unsafe { fill::<N, T>(bytes, self.nkeys, hash, keys, bit, payload) };
    }

    /// As [`Self::write`], with the payload of row `row` of `columns`: a
    /// word of its NULL bits, then a word per column, 0 for a NULL.
    ///
    /// # Safety
    ///
    /// As [`Self::write`]; `columns` has as many columns as the payload
    /// has words after its first, and `row` is one of its rows. Returns
    /// the row's word of NULL bits.
    #[inline(always)]
    pub(super) unsafe fn write_columns<const N: usize>(
        &self,
        Place { chunk, byte }: Place,
        hash: u32,
        keys: &WordKeys,
        bit: usize,
        columns: &PayloadColumns<'_>,
        row: usize,
    ) -> u64 {
        let record_size = self.record_size;
        // SAFETY: the caller's contract: the record lies within the chunk,
        // past its used mark, and nothing else reads or writes it yet.
        let bytes = unsafe {
            self.region
                .chunk_bytes_mut(self.region.spot(chunk, byte), record_size)
        };
        // SAFETY: the caller's contract on `keys` and `N`.
        let tail = unsafe { fill_head::<N>(bytes, self.nkeys, hash, keys, bit) };
        // SAFETY: the caller's contract on `columns` and `row`.
        unsafe { columns.write_row(row, tail) }
    }
}

/// The most columns a payload holds: PostgreSQL's most attributes of a
/// tuple, with room to spare.
pub const MAX_PAYLOAD_COLUMNS: usize = 2048;

/// The words of NULL bits in the payload of `columns` columns: column `c`
/// takes bit `c % 64` of word `c / 64`, and a payload has one at least.
pub fn payload_null_words(columns: usize) -> usize {
    columns.div_ceil(64).max(1)
}

/// The payload of a batch's rows as its columns hold them: per column a
/// word per row (a value of up to 8 bytes, or whatever word the caller
/// stores for a value, such as a reference to its copy) and a NULL flag
/// per row. A record's payload is its words of the row's NULL bits
/// ([`payload_null_words`]), then a word per column, 0 for a NULL. A
/// call takes the columns without allocating memory.
#[derive(Clone, Copy, Debug)]
pub struct PayloadColumns<'a> {
    values: &'a [&'a [u64]],
    nulls: &'a [&'a [bool]],
    nrows: usize,
}

impl<'a> PayloadColumns<'a> {
    /// Columns of `nrows` rows each, at most [`MAX_PAYLOAD_COLUMNS`].
    pub fn new(values: &'a [&'a [u64]], nulls: &'a [&'a [bool]], nrows: usize) -> Result<Self> {
        ensure!(
            values.len() == nulls.len() && values.len() <= MAX_PAYLOAD_COLUMNS,
            Error::wrong_call(Rule::PayloadShape)
                .with(values.len())
                .and(nulls.len())
        );
        ensure!(
            values.iter().all(|column| column.len() == nrows)
                && nulls.iter().all(|column| column.len() == nrows),
            Error::wrong_call(Rule::PayloadRows).with(nrows)
        );
        Ok(Self {
            values,
            nulls,
            nrows,
        })
    }

    /// Columns of the payload.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Rows of every column.
    pub fn nrows(&self) -> usize {
        self.nrows
    }

    /// Row `row` of column `column`: its word, 0 for a NULL, and whether
    /// it is NULL.
    #[inline(always)]
    pub fn get(&self, column: usize, row: usize) -> (u64, bool) {
        let null = self.nulls[column][row];
        (if null { 0 } else { self.values[column][row] }, null)
    }

    /// Whether the payload has no column, only its word of NULL bits.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Words of NULL bits of the payload.
    pub fn null_words(&self) -> usize {
        payload_null_words(self.values.len())
    }

    /// Write row `row` as a payload into `tail`, the words after a
    /// record's keys, whose padding is zeroed; returns its first word of
    /// NULL bits, all of them for 64 columns or fewer.
    ///
    /// # Safety
    ///
    /// `row` is below the columns' row count, and `tail` has at least
    /// [`Self::null_words`] words more than the columns.
    #[inline(always)]
    unsafe fn write_row(&self, row: usize, tail: &mut [[u8; 8]]) -> u64 {
        let columns = self.values.len();
        if columns > 64 {
            // SAFETY: the caller's contract.
            return unsafe { self.write_wide_row(row, tail) };
        }
        debug_assert!(tail.len() > columns);
        let mut nulls = 0u64;
        for column in 0..columns {
            // SAFETY: the caller's contract: `row` is one of every column's
            // rows and the tail has a word for every column.
            unsafe {
                let null = *self.nulls.get_unchecked(column).get_unchecked(row);
                let value = *self.values.get_unchecked(column).get_unchecked(row);
                nulls |= u64::from(null) << column;
                *tail.get_unchecked_mut(1 + column) = (if null { 0 } else { value }).to_ne_bytes();
            }
        }
        // SAFETY: the tail has a word more than the columns.
        unsafe { *tail.get_unchecked_mut(0) = nulls.to_ne_bytes() };
        zero_words(&mut tail[1 + columns..]);
        nulls
    }

    /// [`Self::write_row`] for more than 64 columns: a word of NULL bits
    /// per 64 of them.
    ///
    /// # Safety
    ///
    /// As for [`Self::write_row`].
    #[inline(never)]
    unsafe fn write_wide_row(&self, row: usize, tail: &mut [[u8; 8]]) -> u64 {
        let columns = self.values.len();
        let words = self.null_words();
        debug_assert!(tail.len() >= words + columns);
        tail[..words].fill([0; 8]);
        for column in 0..columns {
            let null = self.nulls[column][row];
            if null {
                let word = &mut tail[column / 64];
                *word = (u64::from_ne_bytes(*word) | (1 << (column % 64))).to_ne_bytes();
            }
            tail[words + column] = (if null { 0 } else { self.values[column][row] }).to_ne_bytes();
        }
        zero_words(&mut tail[words + columns..]);
        u64::from_ne_bytes(tail[0])
    }
}

/// Write a record's header with no next record and its key slots into
/// `bytes`, a record's length, from row `bit` of a word's keys, and return
/// the words after the keys. `N` is the key count when the caller knows
/// it, 0 to take it from `nkeys`.
///
/// # Safety
///
/// `keys` was made for `nkeys` keys; `N` is 0 or the table's.
#[inline(always)]
unsafe fn fill_head<'b, const N: usize>(
    bytes: &'b mut [u8],
    nkeys: usize,
    hash: u32,
    keys: &WordKeys,
    bit: usize,
) -> &'b mut [[u8; 8]] {
    let record_size = bytes.len();
    let nkeys = if N > 0 { N } else { nkeys };
    let (words, _) = bytes.as_chunks_mut::<8>();
    let mut fields = [0; RECORD_HEADER];
    fields[RECORD_HASH_OFFSET..RECORD_HASH_OFFSET + 4].copy_from_slice(&hash.to_ne_bytes());
    fields[RECORD_NULL_BITS_OFFSET..RECORD_NULL_BITS_OFFSET + 4]
        .copy_from_slice(&keys.null_bits(bit).to_ne_bytes());
    fields[RECORD_SIZE_OFFSET..RECORD_SIZE_OFFSET + 4]
        .copy_from_slice(&((record_size / 8) as u32).to_ne_bytes());
    let (header, rest) = words.split_at_mut(RECORD_HEADER / 8);
    let (first, second) = fields.split_at(8);
    header[0].copy_from_slice(first);
    header[1].copy_from_slice(second);
    let (slots, tail) = rest.split_at_mut(nkeys);
    for (key, slot) in slots.iter_mut().enumerate() {
        // SAFETY: `key < nkeys`, the buffer's key count.
        *slot = unsafe { keys.key(key, bit) }.to_ne_bytes();
    }
    tail
}

/// Write a record into `bytes`, a record's length, from row `bit` of a
/// word's keys: its header with no next record, the key slots, then the
/// payload (`None` for zeros) and its padding. `N` is the key count and
/// `T` the words after the keys when the caller knows them, 0 to take
/// them from `nkeys` and the length.
///
/// # Safety
///
/// `keys` was made for `nkeys` keys; `N` and `T` are 0 or the table's.
#[inline(always)]
pub(super) unsafe fn fill<const N: usize, const T: usize>(
    bytes: &mut [u8],
    nkeys: usize,
    hash: u32,
    keys: &WordKeys,
    bit: usize,
    payload: Option<&[u8]>,
) {
    {
        debug_assert!(
            T == 0 || T == bytes.len() / 8 - RECORD_HEADER / 8 - if N > 0 { N } else { nkeys }
        );
        // SAFETY: the caller's contract.
        let tail = unsafe { fill_head::<N>(bytes, nkeys, hash, keys, bit) };
        if T > 0
            && let Some(tail) = tail.first_chunk_mut::<T>()
        {
            match payload.map(<[u8]>::as_chunks::<8>) {
                None => {
                    *tail = [[0; 8]; T];
                    return;
                }
                Some((full, [])) => {
                    if let Some(full) = full.first_chunk::<T>() {
                        *tail = *full;
                        return;
                    }
                }
                Some(_) => {}
            }
        }
        if T > 0 {
            // A known shape whose payload did not fit it: a payload of a
            // partial last word. Kept out of the row loop.
            write_tail_cold(tail, payload);
        } else {
            write_tail(tail, payload);
        }
    }
}

impl<'r, R: Region> Access<'r, R> {
    /// The key count of a record.
    #[inline(always)]
    pub(super) fn nkeys(&self) -> usize {
        self.nkeys
    }

    /// Bytes of payload per record.
    #[inline(always)]
    pub(super) fn payload_size(&self) -> usize {
        self.payload_size
    }

    /// Publish a written record as the first of its bucket's chain.
    ///
    /// # Safety
    ///
    /// The record at `place`, whose reference is `offset`, lies within its
    /// chunk and is not published yet, and no one else publishes it.
    #[inline]
    pub(super) unsafe fn push(&self, offset: u32, place: Place, hash: u32) {
        // SAFETY: the caller's contract.
        unsafe { self.push_at(offset, self.spot(place), hash) };
    }

    /// As [`Self::push`], for the record at a spot the caller resolved;
    /// returns the head the record was put before, the rest of its chain.
    ///
    /// # Safety
    ///
    /// As [`Self::push`], `spot` being the record's.
    #[inline(always)]
    pub(super) unsafe fn push_at(&self, offset: u32, spot: R::Spot, hash: u32) -> u32 {
        let bucket = self.bucket(hash);
        let next = R::advance(spot, RECORD_NEXT_OFFSET);
        // SAFETY: the bucket lies in the bucket array, as in `head`, and
        // the next field in the record, the caller's alone until published.
        unsafe {
            // trust: bucket-head
            let mut head = self.region.load_u32_in(bucket);
            loop {
                self.region.store_next(next, head);
                // trust: bucket-head
                match self.region.cas_u32_in(bucket, head, offset) {
                    Ok(_) => return head,
                    Err(found) => head = found,
                }
            }
        }
    }

    /// Publish a written record right after a published one with the same
    /// hash and keys, so that the records of a key stay next to each other
    /// in their chain.
    ///
    /// # Safety
    ///
    /// The caller has the table to itself; the record at `place`, whose
    /// reference is `offset`, lies within its chunk, and `after` is a
    /// record it located.
    #[inline]
    pub(super) unsafe fn link_after(&self, after: u32, Place { chunk, byte }: Place, offset: u32) {
        let Place {
            chunk: after_chunk,
            byte: after_byte,
        } = Place::of(after);
        // SAFETY: both next fields lie in records within their chunks, and
        // nothing else reads or writes the table meanwhile.
        unsafe {
            let after = self
                .region
                .spot(after_chunk, after_byte + RECORD_NEXT_OFFSET);
            // trust: next
            let next = self.region.load_next(after);
            self.region
                .store_next(self.region.spot(chunk, byte + RECORD_NEXT_OFFSET), next);
            self.region.store_next(after, offset);
        }
    }

    /// Count records published.
    #[inline]
    pub(super) fn count(&mut self, added: usize) {
        // trust: record-count
        self.region.fetch_add_u64(NRECORDS, added as u64);
        self.nrecords += added as u64;
    }
}

/// Write a record's words after its keys: the payload, a partial last
/// word padded with zeros, then zeros up to the record's end.
#[inline(always)]
fn write_tail(tail: &mut [[u8; 8]], payload: Option<&[u8]>) {
    let mut filled = 0;
    if let Some(payload) = payload {
        let (full, rem) = payload.as_chunks::<8>();
        let (head, rest) = tail.split_at_mut(full.len());
        copy_words(head, full);
        filled = full.len();
        if let Some((slot, _)) = rest.split_first_mut()
            && !rem.is_empty()
        {
            let mut last = [0; 8];
            for (to, from) in last.iter_mut().zip(rem) {
                *to = *from;
            }
            *slot = last;
            filled += 1;
        }
    }
    zero_words(&mut tail[filled..]);
}

/// [`write_tail`] out of line, for the shapes whose common case is
/// written inline: its calls would make the row loop save its registers.
#[cold]
#[inline(never)]
fn write_tail_cold(tail: &mut [[u8; 8]], payload: Option<&[u8]>) {
    write_tail(tail, payload);
}

/// Words a record copies with plain stores before a call to `memcpy` or
/// `memset` pays for itself: payloads of joins on a few keys and
/// aggregate states fit, wider build rows take the call.
const INLINE_WORDS: usize = 4;

/// Copy `src` into `dst` of the same length. Written out word by word up
/// to [`INLINE_WORDS`], since a loop would be turned into a call.
#[inline(always)]
fn copy_words(dst: &mut [[u8; 8]], src: &[[u8; 8]]) {
    let n = dst.len().min(src.len());
    if n > INLINE_WORDS {
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    if n > 0 {
        dst[0] = src[0];
    }
    if n > 1 {
        dst[1] = src[1];
    }
    if n > 2 {
        dst[2] = src[2];
    }
    if n > 3 {
        dst[3] = src[3];
    }
}

/// Zero `dst`, word by word up to [`INLINE_WORDS`], as [`copy_words`].
#[inline(always)]
fn zero_words(dst: &mut [[u8; 8]]) {
    let n = dst.len();
    if n > INLINE_WORDS {
        dst.fill([0; 8]);
        return;
    }
    if n > 0 {
        dst[0] = [0; 8];
    }
    if n > 1 {
        dst[1] = [0; 8];
    }
    if n > 2 {
        dst[2] = [0; 8];
    }
    if n > 3 {
        dst[3] = [0; 8];
    }
}

/// The error of a record offset outside the records, of `kind`, kept out
/// of the loops that walk chains.
#[cold]
#[inline(never)]
fn outside(kind: Kind, offset: u32) -> Error {
    Error::new(kind, Rule::Outside).with(offset)
}

/// The error of a chunk number past the chunks.
#[cold]
#[inline(never)]
pub(super) fn no_chunk(chunk: usize) -> Error {
    Error::wrong_call(Rule::NoChunk).with(chunk)
}

/// The error of a used mark that is not a record boundary of its chunk.
#[cold]
#[inline(never)]
fn bad_used(chunk: usize, used: u64) -> Error {
    Error::damaged(Rule::UsedMark).with(chunk).and(used)
}

/// The error of an offset that does not start a record.
#[cold]
#[inline(never)]
fn misplaced(offset: u32) -> Error {
    Error::damaged(Rule::Misplaced).with(offset)
}

/// The error of a chain longer than the record count.
#[cold]
#[inline(never)]
pub(super) fn cycle() -> Error {
    Error::damaged(Rule::Chain)
}

/// The first bytes of a chunk's records from byte `from` to its used
/// mark; `from` must be a record boundary.
pub(super) fn unlinked<R: Region>(
    access: &Access<'_, R>,
    chunk: usize,
    from: usize,
) -> Result<core::iter::StepBy<core::ops::Range<usize>>> {
    let (used, _) = access.room(chunk)?;
    ensure!(
        from >= CHUNK_HEADER
            && from <= used
            && (from - CHUNK_HEADER).is_multiple_of(access.record_size()),
        Error::wrong_call(Rule::Boundary).with(from).and(chunk)
    );
    Ok((from..used).step_by(access.record_size()))
}

/// The record at a place of a chunk below its used mark: its hash, or
/// `None` for a place that holds no record. Every walk over a chunk's
/// places takes it, [`Records`] and the walk over unmarked records, so
/// that what a place may hold is decided here alone; today every place
/// holds a record, whose size field must be the table's record size. The
/// link of the records just appended takes [`check_record_at`] instead,
/// in its own loop for speed: it walks only places it saw written.
#[inline(always)]
pub(super) fn record_at<R: Region>(
    region: &R,
    record_size: usize,
    place: Place,
) -> Result<Option<u32>> {
    // SAFETY: the place lies below its chunk's used mark, which the walk
    // checked against the chunk's length: a record's header fits there.
    // trust: record
    let header = unsafe { region.chunk_bytes(region.spot(place.chunk, place.byte), RECORD_HEADER) };
    let field = |at: usize| {
        u32::from_ne_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    ensure!(
        field(RECORD_SIZE_OFFSET) as usize * 8 == record_size,
        Error::damaged(Rule::NoRecord)
            .with(place.chunk)
            .and(place.byte)
    );
    Ok(Some(field(RECORD_HASH_OFFSET)))
}

/// The records of a chunk from a byte on, in order: each place's first
/// byte and its record's hash, by [`record_at`], which also decides the
/// places it passes. It reads with the region it was made over, so that
/// a caller may change the table as it walks.
pub(super) struct Records<'r, R: Region> {
    region: &'r R,
    record_size: usize,
    chunk: usize,
    places: core::iter::StepBy<core::ops::Range<usize>>,
}

impl<R: Region> Iterator for Records<'_, R> {
    type Item = Result<(usize, u32)>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        for byte in self.places.by_ref() {
            let place = Place {
                chunk: self.chunk,
                byte,
            };
            match record_at(self.region, self.record_size, place) {
                Ok(Some(hash)) => return Some(Ok((byte, hash))),
                Ok(None) => {}
                Err(error) => return Some(Err(error)),
            }
        }
        None
    }
}

/// The walk over at most `most` records of chunk `chunk` from byte
/// `from`, checked as [`records`] checks it; with the byte where it
/// stops, and whether that is the chunk's used mark. The places come from
/// a call, as [`unlinked`] gives them to [`records`], and the walk is made
/// here from the access: so its loops compile as the walks of one call
/// did.
#[inline(always)]
pub(super) fn records_within<'r, R: Region>(
    access: &Access<'r, R>,
    chunk: usize,
    from: usize,
    most: usize,
) -> Result<(Records<'r, R>, usize, bool)> {
    let (places, end, last) = places_within(access, chunk, from, most)?;
    let records = Records {
        region: access.region,
        record_size: access.record_size,
        chunk,
        places,
    };
    Ok((records, end, last))
}

/// The first bytes of at most `most` records of chunk `chunk` from byte
/// `from`, which must be a record boundary at most its used mark; with
/// the byte where they stop, and whether that is the mark.
#[allow(clippy::type_complexity)]
fn places_within<R: Region>(
    access: &Access<'_, R>,
    chunk: usize,
    from: usize,
    most: usize,
) -> Result<(core::iter::StepBy<core::ops::Range<usize>>, usize, bool)> {
    // The checks of `unlinked`, written out: shared through a function,
    // they changed the machine code of every other walk.
    let (used, _) = access.room(chunk)?;
    ensure!(
        from >= CHUNK_HEADER
            && from <= used
            && (from - CHUNK_HEADER).is_multiple_of(access.record_size()),
        Error::wrong_call(Rule::Boundary).with(from).and(chunk)
    );
    let end = from + (used - from).min(most.saturating_mul(access.record_size));
    Ok(((from..end).step_by(access.record_size), end, end == used))
}

/// The walk over the records of chunk `chunk` from byte `from`, which must
/// be a record boundary at most the chunk's used mark.
#[inline]
pub(super) fn records<'r, R: Region>(
    access: &Access<'r, R>,
    chunk: usize,
    from: usize,
) -> Result<Records<'r, R>> {
    Ok(Records {
        region: access.region,
        record_size: access.record_size,
        chunk,
        places: unlinked(access, chunk, from)?,
    })
}

/// The hash of the record at a spot of a chunk below its used mark, which
/// must claim the table's record length: the link's own check, in its
/// loop over the records it was just given.
///
/// # Safety
///
/// `spot` is the spot of `place`, which lies below its chunk's used mark.
#[inline(always)]
pub(super) unsafe fn check_record_at<R: Region>(
    access: &Access<'_, R>,
    spot: R::Spot,
    place: Place,
) -> Result<u32> {
    // SAFETY: the caller's contract; the record is written or published.
    let view = unsafe { access.view_at(spot) };
    ensure!(
        view.len() == access.record_size(),
        Error::damaged(Rule::NoRecord)
            .with(place.chunk)
            .and(place.byte)
    );
    Ok(view.hash())
}
