//! The proofs by Kani of the table's checks, for every value the blocks
//! may hold rather than for samples: `cargo kani -p relhash` runs them.
//!
//! Each proof runs the crate's own code over [`AnyRegion`], a region
//! whose reads give any value and whose methods assert what their safety
//! sections ask of a caller. So a proof shows that a check keeps every
//! read it guards inside its block, and, since Kani also checks every
//! arithmetic overflow, index and panic, that the code cannot panic. The
//! design of relhash names the proof of each trust point and module.

use crate::RowMaskView;
use core::ptr::NonNull;

use crate::error::Kind;

use super::batch::{check_partitions, partition_of};
use super::bloom::{place, shift_for, words_within};
use super::chunks::chunk_fits;
use super::counts::{
    self, BLOCK_BYTES, UNIT_WORDS, bits_of, block_of, counter_add, counter_estimate, counters_of,
    twice_add, twice_estimate,
};
use super::header::{
    CHUNK_HEADER, Header, KEY_SLOT, Layout, MAX_KEYS, NRECORDS, Place, RECORD_HEADER,
};
use super::record::{Access, unlinked};
use super::region::Region;
use super::writer::Cursor;
use super::{
    Chunks, MAX_CHUNK_LEN, MAX_PARTITIONS, Marks, Partitions, UNIT_BITS, check_region, mark,
    mark_words, scan_unmarked,
};

/// The chunks of the model region.
const CHUNKS: usize = 2;

/// The bytes each chunk of the model holds: three records of the walk's
/// layout after the used mark.
const STORE: usize = CHUNK_HEADER + 3 * WALK_RECORD;

/// The record of the walk's layout: one key and no payload.
const WALK_RECORD: usize = RECORD_HEADER + KEY_SLOT;

/// The bytes of a chunk, aligned as a chunk is.
#[repr(C, align(8))]
struct Store([u8; STORE]);

/// A table's memory that may hold anything: every read of the index
/// gives any value, up to `most_records` for the record count; the chunks
/// have any lengths, any used marks and, up to [`STORE`] bytes, any
/// bytes. The methods with a safety section assert it.
struct AnyRegion {
    len: usize,
    nchunks: usize,
    lens: [usize; CHUNKS],
    used: [u64; CHUNKS],
    store: [Store; CHUNKS],
    most_records: u64,
}

impl AnyRegion {
    fn new() -> Self {
        Self {
            len: kani::any(),
            nchunks: kani::any_where(|&nchunks| nchunks <= CHUNKS),
            lens: kani::any(),
            used: kani::any(),
            store: [Store(kani::any()), Store(kani::any())],
            most_records: u64::MAX,
        }
    }

    /// Assert that `size` bytes at `offset` lie in the index.
    fn index(&self, offset: usize, size: usize) {
        assert!(
            offset.checked_add(size).is_some_and(|end| end <= self.len),
            "a read or write past the index"
        );
    }

    /// Assert that `size` bytes at `byte` of a chunk lie in it.
    fn chunk(&self, chunk: usize, byte: usize, size: usize) {
        assert!(chunk < self.nchunks, "a chunk past the chunks");
        assert!(
            byte.checked_add(size)
                .is_some_and(|end| end <= self.lens[chunk]),
            "a read or write past a chunk"
        );
    }
}

impl Region for AnyRegion {
    fn len(&self) -> usize {
        self.len
    }

    fn store_u32(&self, offset: usize, _: u32) {
        self.index(offset, 4);
    }

    fn load_u32_relaxed(&self, offset: usize) -> u32 {
        self.index(offset, 4);
        kani::any()
    }

    fn load_u64_relaxed(&self, offset: usize) -> u64 {
        self.index(offset, 8);
        kani::any()
    }

    fn load_u64(&self, offset: usize) -> u64 {
        self.index(offset, 8);
        if offset == NRECORDS {
            kani::any_where(|&count| count <= self.most_records)
        } else {
            kani::any()
        }
    }

    fn store_u64(&self, offset: usize, _: u64) {
        self.index(offset, 8);
    }

    fn fetch_add_u64(&self, offset: usize, _: u64) -> u64 {
        self.index(offset, 8);
        kani::any()
    }

    unsafe fn zero_u32(&self, offset: usize, count: usize) {
        self.index(offset, count * 4);
    }

    unsafe fn load_u32_in(&self, offset: usize) -> u32 {
        self.index(offset, 4);
        kani::any()
    }

    unsafe fn cas_u32_in(&self, offset: usize, current: u32, _: u32) -> Result<u32, u32> {
        self.index(offset, 4);
        if kani::any() {
            Ok(current)
        } else {
            Err(kani::any())
        }
    }

    fn prefetch(&self, _: usize) {}

    fn chunks(&self) -> usize {
        self.nchunks
    }

    fn chunk_len(&self, chunk: usize) -> usize {
        assert!(chunk < self.nchunks, "a chunk past the chunks");
        self.lens[chunk]
    }

    fn chunk_fits(&self, chunk: usize) -> bool {
        // A base aligned as the caller promises: the length decides.
        chunk_fits(
            NonNull::<u64>::dangling().as_ptr().cast(),
            self.chunk_len(chunk),
        )
    }

    unsafe fn chunk_used(&self, chunk: usize) -> u64 {
        self.chunk(chunk, 0, 8);
        self.used[chunk]
    }

    unsafe fn set_chunk_used(&self, chunk: usize, _: u64) {
        self.chunk(chunk, 0, 8);
    }

    type Spot = (usize, usize);

    unsafe fn spot(&self, chunk: usize, byte: usize) -> (usize, usize) {
        self.chunk(chunk, byte, 0);
        (chunk, byte)
    }

    fn advance((chunk, byte): (usize, usize), bytes: usize) -> (usize, usize) {
        (chunk, byte.wrapping_add(bytes))
    }

    unsafe fn chunk_bytes(&self, (chunk, byte): (usize, usize), len: usize) -> &[u8] {
        self.chunk(chunk, byte, len);
        &self.store[chunk].0[byte..byte + len]
    }

    unsafe fn chunk_bytes_mut(&self, (chunk, byte): (usize, usize), len: usize) -> &mut [u8] {
        self.chunk(chunk, byte, len);
        panic!("no proof writes a chunk")
    }

    unsafe fn load_next(&self, (chunk, byte): (usize, usize)) -> u32 {
        self.chunk(chunk, byte, 4);
        kani::any()
    }

    unsafe fn store_next(&self, (chunk, byte): (usize, usize), _: u32) {
        self.chunk(chunk, byte, 4);
    }

    fn prefetch_record(&self, _: (usize, usize)) {}
}

/// The layout of any header that passes its checks, read from a region
/// of any bytes as `Table::attach` reads it: the index's length checked
/// first, its base aligned as the caller promises.
fn any_layout(region: &AnyRegion) -> Option<Layout> {
    check_region(NonNull::<u64>::dangling().as_ptr().cast(), region.len).ok()?;
    Header::load(region).validate(region.len).ok()
}

/// The trust point `header`: a header that passes its checks puts the
/// buckets inside the index, and the parts of a record inside its size.
#[kani::proof]
fn a_header_that_passes_puts_every_bucket_inside_the_index() {
    let region = AnyRegion::new();
    let Some(layout) = any_layout(&region) else {
        return;
    };
    kani::cover!(layout.nbuckets > 1, "a header of more than one bucket");
    assert!(layout.region_len <= region.len);
    assert!((1..=MAX_KEYS).contains(&layout.nkeys));
    assert!(layout.record_size.is_multiple_of(8));
    assert!(RECORD_HEADER + layout.nkeys * KEY_SLOT + layout.payload_size <= layout.record_size);
    // The bucket of any hash, which the model asserts inside the index.
    Access::new(&region, &layout).head(kani::any());
}

/// The trust point `record-count`: the count a walk is bounded by is
/// at most the places the chunks have, whatever the header says.
#[kani::proof]
fn the_record_count_is_bounded_by_the_chunks() {
    let region = AnyRegion::new();
    let Some(layout) = any_layout(&region) else {
        return;
    };
    let access = Access::new(&region, &layout);
    kani::cover!(access.records() > 0, "a count of records");
    assert!(access.records() <= (region.nchunks as u64) << UNIT_BITS);
}

/// The trust points `bucket-head`, `next` and `record`: a reference that
/// passes its check names a record inside its chunk.
#[kani::proof]
fn a_reference_that_passes_names_a_record_inside_its_chunk() {
    let region = AnyRegion::new();
    let Some(layout) = any_layout(&region) else {
        return;
    };
    let access = Access::new(&region, &layout);
    if let Ok(Place { chunk, byte }) = access.place(kani::any(), Kind::Damaged) {
        kani::cover!(chunk > 0, "a record past the first chunk");
        assert!(chunk < region.nchunks);
        assert!(byte >= CHUNK_HEADER && byte.is_multiple_of(8));
        assert!(byte + layout.record_size <= region.lens[chunk]);
    }
}

/// The trust point `used-mark`: a used mark that passes its check ends a
/// record inside its chunk, and the room it leaves is the chunk's rest.
#[kani::proof]
fn a_used_mark_that_passes_ends_a_record() {
    let region = AnyRegion::new();
    let Some(layout) = any_layout(&region) else {
        return;
    };
    let access = Access::new(&region, &layout);
    let chunk = kani::any();
    if let Ok((used, room)) = access.room(chunk) {
        let len = region.lens[chunk];
        let size = layout.record_size;
        kani::cover!(used > CHUNK_HEADER && room > 0, "a chunk part used");
        assert!(used >= CHUNK_HEADER && used <= len);
        assert!((used - CHUNK_HEADER).is_multiple_of(size));
        assert!(used + room * size <= len && len - used - room * size < size);
    }
}

/// The trust point `used-mark` in a walk over a chunk: every record from
/// a place that passes up to the used mark lies inside the chunk. The
/// walk rises by the record size, so its first and last records bound
/// all the others; both are found without a loop, which Kani would
/// unwind once for every record. The mark itself is the proof above.
///
/// The walk is proved over chunks of up to [`STORE`] bytes, for any
/// record size: that the walk's last record ends at the used mark rests
/// on a remainder of their difference, which a solver of bits proves
/// only for short numbers.
#[kani::proof]
fn a_walk_over_a_chunk_stays_inside_it() {
    let region = AnyRegion::new();
    for chunk in 0..CHUNKS {
        kani::assume(region.lens[chunk] <= STORE);
        kani::assume(region.used[chunk] <= STORE as u64);
    }
    let Some(layout) = any_layout(&region) else {
        return;
    };
    let access = Access::new(&region, &layout);
    let chunk = kani::any();
    let from = kani::any_where(|&from| from <= STORE);
    if let Ok(records) = unlinked(&access, chunk, from) {
        if let (Some(first), Some(last)) = (records.clone().next(), records.clone().next_back()) {
            kani::cover!(last > first, "a walk of more than one record");
            assert!(first >= CHUNK_HEADER);
            assert!(last + layout.record_size <= region.lens[chunk]);
        }
    }
}

/// A walk down a chain ends within the record count, whatever the bytes
/// of the chunk: a chunk with room for three records, its bytes any, and
/// a count up to four, past which the walk is the same.
#[kani::proof]
#[kani::unwind(8)]
fn a_walk_down_a_chain_ends_within_the_record_count() {
    let mut region = AnyRegion::new();
    // An index as long as `Table::attach` takes.
    kani::assume(check_region(NonNull::<u64>::dangling().as_ptr().cast(), region.len).is_ok());
    region.nchunks = 1;
    region.lens[0] = STORE;
    region.most_records = 4;
    let layout = Layout {
        region_len: kani::any(),
        buckets_offset: kani::any(),
        nbuckets: kani::any(),
        bucket_shift: kani::any(),
        record_size: WALK_RECORD,
        payload_size: 0,
        nkeys: 1,
    };
    let mut access = Access::new(&region, &layout);
    let found = access.find(kani::any(), kani::any(), |_| kani::any());
    kani::cover!(found.is_ok_and(|offset| offset != 0), "a record found");
    kani::cover!(found.is_err(), "a chain refused");
}

/// A partition of any hash lies within the partitions, for any count and
/// shift that pass: a power of two up to [`MAX_PARTITIONS`].
#[kani::proof]
fn a_partition_lies_within_the_partitions() {
    let bits: u32 = kani::any_where(|&bits| bits <= MAX_PARTITIONS.trailing_zeros());
    let shift: u32 = kani::any_where(|&shift| shift < 32 && shift + bits <= 32);
    let count = 1_u32 << bits;
    assert!(partition_of(kani::any(), shift, count - 1) < count);
}

/// The partitions that pass name chunks the call was given, and give
/// their count less one as the mask: up to four partitions, as the check
/// of the count and the shift does not depend on the chunks.
#[kani::proof]
#[kani::unwind(5)]
fn the_partitions_that_pass_name_chunks_of_the_table() {
    let region = AnyRegion::new();
    let chunks: [u32; 4] = kani::any();
    let count = kani::any_where(|&count| count <= 4);
    let partitions = Partitions {
        shift: kani::any(),
        chunks: &chunks[..count],
    };
    if let Ok(mask) = check_partitions(&region, &partitions) {
        kani::cover!(count == 4, "four partitions");
        assert!(mask as usize + 1 == count && count.is_power_of_two());
        let partition = partition_of(kani::any(), partitions.shift, mask) as usize;
        assert!((partitions.chunks[partition] as usize) < region.nchunks);
    }
}

/// The word of any hash lies within a filter of any size that passes.
#[kani::proof]
fn a_word_of_the_filter_lies_within_it() {
    let nwords = kani::any();
    if let Ok(shift) = shift_for(nwords) {
        kani::cover!(nwords > 1, "a filter of more than one word");
        assert!(place(kani::any(), shift).0 < nwords);
    }
}

/// The words of a filter within a limit are a power of two, within it
/// unless one word is not.
#[kani::proof]
#[kani::unwind(66)]
fn the_words_of_a_filter_within_a_limit_are_a_filter() {
    let limit: usize = kani::any();
    if let Ok(words) = words_within(kani::any(), limit) {
        kani::cover!(words > 1, "a filter of more than one word");
        assert!(words.is_power_of_two());
        assert!(words == 1 || words * 8 <= limit / 8);
    }
}

/// The block or unit of any hash lies within a filter of counts of any
/// size that passes, and its two counters and its two bits lie within
/// their block, each pair two different places.
#[kani::proof]
fn the_places_of_a_hash_lie_within_its_filter_of_counts() {
    let count: usize = kani::any();
    if let Ok(shift) = counts::shift_for(count, 0) {
        kani::cover!(count > 1, "a filter of more than one block");
        let mixed: u64 = kani::any();
        assert!(block_of(mixed, shift) < count);
        let (first, second) = counters_of(mixed);
        assert!(first < BLOCK_BYTES && second < BLOCK_BYTES && first != second);
        let (first, second) = bits_of(mixed);
        assert!(first < 512 && second < 512 && first != second);
    }
}

/// An add of another hash never lowers a hash's estimate among the
/// counters, and an add of the hash raises it by one, up to 255: so from
/// a filter of zeros, a hash's estimate is never below its adds, or 255.
#[kani::proof]
fn a_counter_never_falls_below_the_adds() {
    let mut counters: [u8; 2 * BLOCK_BYTES] = kani::any();
    let Ok(shift) = counts::shift_for(2, 0) else {
        unreachable!()
    };
    let hash: u64 = kani::any();
    let before = counter_estimate(&counters, shift, hash);
    counter_add(&mut counters, shift, kani::any());
    let between = counter_estimate(&counters, shift, hash);
    assert!(between >= before);
    counter_add(&mut counters, shift, hash);
    assert!(counter_estimate(&counters, shift, hash) >= between.saturating_add(1));
}

/// An add of another hash never lowers a hash's estimate among the keys
/// met twice, and an add of the hash raises it by one, up to 2: so from a
/// filter of zeros, a hash added twice is always marked.
#[kani::proof]
fn a_hash_added_twice_is_marked() {
    let mut words: [u64; 2 * UNIT_WORDS] = kani::any();
    let Ok(shift) = counts::shift_for(2, 0) else {
        unreachable!()
    };
    let hash: u64 = kani::any();
    let before = twice_estimate(&words, shift, hash);
    twice_add(&mut words, shift, kani::any());
    let between = twice_estimate(&words, shift, hash);
    assert!(between >= before);
    twice_add(&mut words, shift, hash);
    kani::cover!(between == 1, "a hash added once");
    assert!(twice_estimate(&words, shift, hash) >= (between + 1).min(2));
}

/// The bytes of a filter of counters within a limit and the words of a
/// filter of keys met twice are powers of two of their blocks, within the
/// limit unless one block is not.
#[kani::proof]
fn the_filters_of_counts_within_a_limit_are_filters() {
    let limit: usize = kani::any();
    let bytes = counts::counters_within(limit);
    assert!(bytes.is_multiple_of(BLOCK_BYTES) && (bytes / BLOCK_BYTES).is_power_of_two());
    assert!(bytes == BLOCK_BYTES || bytes <= limit);
    let words = counts::twice_within(kani::any(), limit);
    assert!(words.is_multiple_of(UNIT_WORDS) && (words / UNIT_WORDS).is_power_of_two());
    assert!(words == UNIT_WORDS || words * 8 <= limit);
}

/// The marks a reference sets: the record it names, in a word within the
/// chunk's marks.
struct MarkOf {
    len: usize,
    record_size: usize,
    reference: u32,
}

impl Marks for MarkOf {
    fn set(&self, chunk: usize, word: usize, bit: u64) {
        let Place { byte, .. } = Place::of(self.reference);
        kani::cover!(word > 0, "a mark past the first word");
        assert!(chunk == 0);
        assert!(word < mark_words(self.len, self.record_size).unwrap());
        assert!(bit.is_power_of_two());
        let record = word * 64 + bit.trailing_zeros() as usize;
        assert!(record * self.record_size + CHUNK_HEADER == byte);
    }

    fn word(&self, _: usize, _: usize) -> u64 {
        panic!("a mark reads no word")
    }
}

/// A reference that passes the check of a mark sets the bit of its own
/// record, within the chunk's words: the multiply that stands for the
/// division by the record size is exact.
#[kani::proof]
fn a_mark_sets_the_bit_of_its_record() {
    let len = kani::any_where(|&len| len <= MAX_CHUNK_LEN);
    let record_size = kani::any();
    let reference = kani::any();
    let rows = [1];
    let _ = mark(
        &[len],
        record_size,
        &[reference],
        &RowMaskView::try_new(1, &rows).unwrap(),
        &MarkOf {
            len,
            record_size,
            reference,
        },
    );
}

/// The words of marks a walk reads: any, within the chunk's `words`.
struct WordsOf {
    words: usize,
}

impl Marks for WordsOf {
    fn set(&self, _: usize, _: usize, _: u64) {
        panic!("a walk sets no mark")
    }

    fn word(&self, chunk: usize, word: usize) -> u64 {
        kani::cover!(word > 0, "a word past the first");
        assert!(chunk == 0 && word < self.words);
        kani::any()
    }
}

/// The walk over the records without a mark reads words within the
/// chunk's marks, as [`mark_words`] counts them, for any used mark,
/// record size and cursor, over a chunk of up to two words of marks: past
/// them, a word repeats the same arithmetic. A used mark or a record size
/// past the chunk's length is refused before any arithmetic on it. Each
/// loop takes at most two turns here: over the one chunk, over its two
/// words, and over a word's bits, as the walk stops at its second record.
#[kani::proof]
#[kani::unwind(3)]
fn a_walk_over_marks_reads_words_within_them() {
    const LEN: usize = CHUNK_HEADER + 65 * 24;
    #[repr(C, align(8))]
    struct Chunk([u8; LEN]);
    // Of the chunk's bytes, the walk reads only its used mark.
    let mut memory = Chunk([0; LEN]);
    let used = kani::any_where(|&used: &u64| used <= LEN as u64);
    memory.0[..8].copy_from_slice(&used.to_ne_bytes());
    let len = kani::any_where(|&len| len <= LEN);
    let bases = [memory.0.as_mut_ptr()];
    let lens = [len];
    // SAFETY: one chunk of `len` bytes, aligned to 8, that nothing else
    // reaches while the walk runs.
    let Ok(chunks) = (unsafe { Chunks::new(&bases, &lens) }) else {
        return;
    };
    let record_size = kani::any_where(|&size| size <= LEN);
    // A size the walk refuses has no words of marks.
    let Ok(words) = mark_words(len, record_size) else {
        return;
    };
    let mut cursor = Cursor::at(kani::any_where(|&chunk| chunk <= 1), kani::any());
    let mut out = [0; 1];
    let _ = scan_unmarked(
        &chunks,
        record_size,
        &mut cursor,
        Some(&WordsOf { words }),
        &mut out,
    );
}

// The passes in pieces, over a region that keeps what it is given.

use core::cell::{Cell, UnsafeCell};

use super::bloom::{
    BUILDING, FilterOr, FilterRead, FilterShared, NONE, READY, fill_piece, try_build_piece,
};
use super::header::{HEADER_SIZE, MIN_BUCKETS};
use super::pass::{Pass, Phase, Sizes, check_piece, most_pieces, records_piece};
use super::writer::{clear_key_piece, regrow_piece};
use super::{RECORD_SIZE_OFFSET, TableConfig};

/// The chunks of the proofs of the passes.
const PASS_CHUNKS: usize = 4;

/// The records a chunk of those proofs holds at most: two of two keys.
const PASS_CHUNK_RECORDS: usize = 2;

/// The bytes of a chunk of those proofs: its used mark and two records of
/// two keys and no payload.
const PASS_STORE: usize = CHUNK_HEADER + PASS_CHUNK_RECORDS * (RECORD_HEADER + 2 * KEY_SLOT);

/// The words of such a chunk.
const PASS_WORDS: usize = PASS_STORE / 8;

/// `$body` for each word of a chunk of the proofs of the passes, `$word`
/// its index, without a loop: a loop over the words would set the bound
/// of every loop of its harness, the walk's among them, past the three
/// the walk needs, and the walk's nested loops cost the square of it.
macro_rules! each_word {
    ($word:ident => $body:block) => {
        each_word!(@ $word $body 0 1 2 3 4 5 6 7 8)
    };
    (@ $word:ident $body:block $($index:literal)*) => {
        const _: () = assert!([$($index),*].len() == PASS_WORDS);
        $({
            let $word: usize = $index;
            $body
        })*
    };
}

/// The bytes of an index of the least buckets.
const INDEX: usize = HEADER_SIZE + 4 * MIN_BUCKETS as usize;

/// The buckets a pass of the proofs writes at most: one a record.
const WRITTEN: usize = PASS_CHUNKS * PASS_CHUNK_RECORDS;

/// Bytes aligned as a block is.
#[repr(C, align(8))]
struct Bytes<const N: usize>([u8; N]);

/// The blocks of a table of the proofs of the passes, which keep what is
/// stored into them: up to `N` chunks of any lengths up to [`PASS_STORE`]
/// and any bytes. Whether a call wrote the chunks is noted. A harness
/// takes no more chunks than it needs, so that the loops that make them
/// stay within the bound its walk needs.
struct Stores<const N: usize> {
    nchunks: usize,
    lens: [usize; N],
    chunks: [UnsafeCell<Bytes<PASS_STORE>>; N],
    written: Cell<bool>,
}

impl<const N: usize> Stores<N> {
    /// Up to `N` chunks of any lengths and bytes. A proof of one piece of
    /// the walk needs two: the cursor's chunk and the next.
    fn any() -> Self {
        let lens: [usize; N] = kani::any();
        for len in lens {
            kani::assume(len <= PASS_STORE);
        }
        Self {
            nchunks: kani::any_where(|&nchunks| nchunks <= N),
            lens,
            chunks: [(); N].map(|()| UnsafeCell::new(Bytes(kani::any()))),
            written: Cell::new(false),
        }
    }

    /// Word `word` of chunk `chunk`.
    fn word(&self, chunk: usize, word: usize) -> u64 {
        // SAFETY: no borrow of the chunk lives across the proofs' reads.
        let bytes = unsafe { &(*self.chunks[chunk].get()).0 };
        u64::from_ne_bytes(bytes[8 * word..8 * word + 8].try_into().unwrap())
    }

    /// The words of every chunk.
    fn words(&self) -> [[u64; PASS_WORDS]; N] {
        let mut words = [[0; PASS_WORDS]; N];
        for (chunk, out) in words.iter_mut().enumerate() {
            each_word!(word => {
                out[word] = self.word(chunk, word);
            });
        }
        words
    }

    /// The used mark of `chunk` when the chunk passes the check of a
    /// pass, written apart from the code: a length the chunk can have, and
    /// a mark that ends a record of `record` bytes within it.
    fn used(&self, chunk: usize, record: usize) -> Option<usize> {
        let len = self.lens[chunk];
        let used = self.word(chunk, 0);
        let fits = len % 8 == 0 && len >= CHUNK_HEADER;
        let ends = used >= CHUNK_HEADER as u64
            && used <= len as u64
            && (used as usize - CHUNK_HEADER) % record == 0;
        (fits && ends).then_some(used as usize)
    }

    /// Assert that `size` bytes at `byte` of a chunk lie in it.
    fn chunk(&self, chunk: usize, byte: usize, size: usize) {
        assert!(chunk < self.nchunks, "a chunk past the chunks");
        assert!(
            byte.checked_add(size)
                .is_some_and(|end| end <= self.lens[chunk]),
            "a read or write past a chunk"
        );
    }
}

/// A region over an index of the least buckets and the [`Stores`]' chunks
/// that keeps what is stored. The index keeps its header's bytes, and of
/// its buckets the ones written, any value for the others until the
/// buckets are cleared and 0 after: so a proof needs no loop over 4 KiB.
/// The methods with a safety section assert it.
struct StoreRegion<'s, const N: usize> {
    header: UnsafeCell<Bytes<HEADER_SIZE>>,
    cleared: Cell<bool>,
    buckets: [Cell<(usize, u32)>; WRITTEN],
    nbuckets: Cell<usize>,
    stores: &'s Stores<N>,
    /// Whether a call wrote the index.
    written: Cell<bool>,
}

impl<'s, const N: usize> StoreRegion<'s, N> {
    fn new(stores: &'s Stores<N>) -> Self {
        Self {
            header: UnsafeCell::new(Bytes([0; HEADER_SIZE])),
            cleared: Cell::new(false),
            // A repeat, not a map: no loop to bound.
            buckets: [const { Cell::new((0, 0)) }; WRITTEN],
            nbuckets: Cell::new(0),
            stores,
            written: Cell::new(false),
        }
    }

    /// The `size` bytes at `offset` of the header, asserted inside it.
    #[allow(clippy::mut_from_ref)]
    fn at(&self, offset: usize, size: usize) -> &mut [u8] {
        assert!(
            offset
                .checked_add(size)
                .is_some_and(|end| end <= HEADER_SIZE),
            "a read or write of the index past its header, not a bucket"
        );
        // SAFETY: the proofs run one call at a time, and no borrow of the
        // header lives across two of the region's calls.
        let bytes = unsafe { &mut (*self.header.get()).0 };
        &mut bytes[offset..offset + size]
    }

    /// Whether `offset` names a bucket, asserted inside the index.
    fn bucket(&self, offset: usize) -> bool {
        if offset < HEADER_SIZE {
            return false;
        }
        assert!(
            offset.checked_add(4).is_some_and(|end| end <= INDEX)
                && (offset - HEADER_SIZE).is_multiple_of(4),
            "a read or write past the index"
        );
        true
    }

    fn u32_at(&self, offset: usize) -> u32 {
        if !self.bucket(offset) {
            return u32::from_ne_bytes(self.at(offset, 4).try_into().unwrap());
        }
        for entry in &self.buckets[..self.nbuckets.get()] {
            if entry.get().0 == offset {
                return entry.get().1;
            }
        }
        if self.cleared.get() { 0 } else { kani::any() }
    }

    fn u64_at(&self, offset: usize) -> u64 {
        u64::from_ne_bytes(self.at(offset, 8).try_into().unwrap())
    }

    fn set_u32(&self, offset: usize, value: u32) {
        self.written.set(true);
        if !self.bucket(offset) {
            self.at(offset, 4).copy_from_slice(&value.to_ne_bytes());
            return;
        }
        let count = self.nbuckets.get();
        for entry in &self.buckets[..count] {
            if entry.get().0 == offset {
                entry.set((offset, value));
                return;
            }
        }
        assert!(count < WRITTEN, "more buckets written than records");
        self.buckets[count].set((offset, value));
        self.nbuckets.set(count + 1);
    }

    fn set_u64(&self, offset: usize, value: u64) {
        self.written.set(true);
        self.at(offset, 8).copy_from_slice(&value.to_ne_bytes());
    }

    #[allow(clippy::mut_from_ref)]
    fn chunk_at(&self, chunk: usize, byte: usize, len: usize) -> &mut [u8] {
        self.stores.chunk(chunk, byte, len);
        // SAFETY: as for the header.
        let bytes = unsafe { &mut (*self.stores.chunks[chunk].get()).0 };
        &mut bytes[byte..byte + len]
    }
}

impl<const N: usize> Region for StoreRegion<'_, N> {
    fn len(&self) -> usize {
        INDEX
    }

    fn store_u32(&self, offset: usize, value: u32) {
        self.set_u32(offset, value);
    }

    fn load_u32_relaxed(&self, offset: usize) -> u32 {
        self.u32_at(offset)
    }

    fn load_u64_relaxed(&self, offset: usize) -> u64 {
        self.u64_at(offset)
    }

    fn load_u64(&self, offset: usize) -> u64 {
        self.u64_at(offset)
    }

    fn store_u64(&self, offset: usize, value: u64) {
        self.set_u64(offset, value);
    }

    fn fetch_add_u64(&self, offset: usize, delta: u64) -> u64 {
        let old = self.u64_at(offset);
        self.set_u64(offset, old.wrapping_add(delta));
        old
    }

    unsafe fn zero_u32(&self, offset: usize, count: usize) {
        // The one clearing a pass makes: every bucket of the index.
        assert!(
            offset == HEADER_SIZE && count == MIN_BUCKETS as usize,
            "a clearing of other words than the buckets"
        );
        self.written.set(true);
        self.cleared.set(true);
        self.nbuckets.set(0);
    }

    unsafe fn load_u32_in(&self, offset: usize) -> u32 {
        self.u32_at(offset)
    }

    unsafe fn cas_u32_in(&self, offset: usize, current: u32, new: u32) -> Result<u32, u32> {
        let found = self.u32_at(offset);
        if found == current {
            self.set_u32(offset, new);
            Ok(current)
        } else {
            Err(found)
        }
    }

    fn prefetch(&self, _: usize) {}

    fn chunks(&self) -> usize {
        self.stores.nchunks
    }

    fn chunk_len(&self, chunk: usize) -> usize {
        assert!(chunk < self.stores.nchunks, "a chunk past the chunks");
        self.stores.lens[chunk]
    }

    fn chunk_fits(&self, chunk: usize) -> bool {
        chunk_fits(
            NonNull::<u64>::dangling().as_ptr().cast(),
            self.chunk_len(chunk),
        )
    }

    unsafe fn chunk_used(&self, chunk: usize) -> u64 {
        u64::from_ne_bytes(self.chunk_at(chunk, 0, 8).try_into().unwrap())
    }

    unsafe fn set_chunk_used(&self, chunk: usize, used: u64) {
        self.stores.written.set(true);
        self.chunk_at(chunk, 0, 8)
            .copy_from_slice(&used.to_ne_bytes());
    }

    type Spot = (usize, usize);

    unsafe fn spot(&self, chunk: usize, byte: usize) -> (usize, usize) {
        self.stores.chunk(chunk, byte, 0);
        (chunk, byte)
    }

    fn advance((chunk, byte): (usize, usize), bytes: usize) -> (usize, usize) {
        (chunk, byte.wrapping_add(bytes))
    }

    unsafe fn chunk_bytes(&self, (chunk, byte): (usize, usize), len: usize) -> &[u8] {
        self.chunk_at(chunk, byte, len)
    }

    unsafe fn chunk_bytes_mut(&self, (chunk, byte): (usize, usize), len: usize) -> &mut [u8] {
        self.stores.written.set(true);
        self.chunk_at(chunk, byte, len)
    }

    unsafe fn load_next(&self, (chunk, byte): (usize, usize)) -> u32 {
        u32::from_ne_bytes(self.chunk_at(chunk, byte, 4).try_into().unwrap())
    }

    unsafe fn store_next(&self, (chunk, byte): (usize, usize), value: u32) {
        self.stores.written.set(true);
        self.chunk_at(chunk, byte, 4)
            .copy_from_slice(&value.to_ne_bytes());
    }

    fn prefetch_record(&self, _: (usize, usize)) {}
}

/// The layout of a table of `nkeys` keys and no payload, its header
/// stored into `region`'s index.
fn pass_layout<const N: usize>(region: &StoreRegion<'_, N>, nkeys: usize) -> Layout {
    let config = TableConfig {
        nkeys,
        payload_size: 0,
    };
    let header = Header::new(&config, 1, INDEX).unwrap();
    header.store(region);
    let layout = header.validate(INDEX).unwrap();
    region.written.set(false);
    layout
}

/// Bounds of a piece small enough that the proofs' tables take several:
/// two or four chunks a piece of the check, one or two records a piece of
/// the walk.
fn any_sizes() -> Sizes {
    Sizes {
        chunks: if kani::any() { 2 } else { 4 },
        records: if kani::any() { 1 } else { 2 },
    }
}

/// The size field of the record at `byte` of `chunk`, in 8-byte units.
fn size_field<const N: usize>(stores: &Stores<N>, chunk: usize, byte: usize) -> u32 {
    let word = stores.word(chunk, (byte + RECORD_SIZE_OFFSET) / 8);
    u32::from_ne_bytes(word.to_ne_bytes()[4..].try_into().unwrap())
}

/// The hash of the record at `byte` of `chunk`.
fn hash_field<const N: usize>(stores: &Stores<N>, chunk: usize, byte: usize) -> u32 {
    let word = stores.word(chunk, byte / 8);
    u32::from_ne_bytes(word.to_ne_bytes()[..4].try_into().unwrap())
}

/// A cursor of the records at byte `byte` of chunk `chunk`, with `count`
/// records visited.
fn records_at(chunk: usize, byte: usize, count: u64) -> Pass {
    Pass::from_raw([
        count << 8 | Phase::Records as u64,
        (chunk as u64) << 32 | byte as u64,
    ])
}

/// Where a piece of the walk from byte `from` of chunk `chunk` stops, by
/// the model: at most `sizes.records` records further, or the chunk's
/// used mark `used`.
fn walk_end(from: usize, used: usize, record: usize, sizes: Sizes) -> usize {
    from + (used - from).min(sizes.records * record)
}

/// The cursor after a piece of the walk that stopped at `end` of `chunk`,
/// by the model: the same chunk, the next one, or the end of the pass.
fn after_walk(
    chunk: usize,
    end: usize,
    used: usize,
    nchunks: usize,
    count: u64,
) -> (u64, usize, usize, u64) {
    if end < used {
        (Phase::Records as u64, chunk, end, count)
    } else if chunk + 1 < nchunks {
        (Phase::Records as u64, chunk + 1, CHUNK_HEADER, count)
    } else {
        (Phase::Done as u64, nchunks, CHUNK_HEADER, count)
    }
}

/// The phase, chunk, byte and count of a cursor.
fn parts(pass: Pass) -> (u64, usize, usize, u64) {
    let [first, place] = pass.raw();
    (
        first & 0xff,
        (place >> 32) as usize,
        (place & u64::from(u32::MAX)) as usize,
        first >> 8,
    )
}

/// A piece of the check, P3 to P6: over any blocks and any first chunk,
/// it writes nothing, fails exactly when a chunk of its own fails the
/// model's check, and moves the cursor to its next chunks or, past the
/// last, to the next phase at the first record.
#[kani::proof]
#[kani::unwind(5)]
fn a_piece_of_the_check_is_the_model() {
    let stores = Stores::<PASS_CHUNKS>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, kani::any_where(|&nkeys| (1..=2).contains(&nkeys)));
    let sizes = any_sizes();
    let first = kani::any_where(|&first| first <= stores.nchunks);
    let mut pass = Pass::from_raw([Phase::Check as u64, (first as u64) << 32]);
    let checked = check_piece(
        &Access::new(&region, &layout),
        stores.nchunks,
        sizes,
        &mut pass,
        Phase::Zero,
    );
    assert!(!stores.written.get() && !region.written.get());
    let end = stores.nchunks.min(first + sizes.chunks);
    let fits = (first..end).all(|chunk| stores.used(chunk, layout.record_size).is_some());
    assert!(checked.is_ok() == fits);
    if fits {
        let want = if end == stores.nchunks {
            (Phase::Zero as u64, 0, CHUNK_HEADER, 0)
        } else {
            (Phase::Check as u64, end, 0, 0)
        };
        assert!(parts(pass) == want);
    }
    kani::cover!(fits && end < stores.nchunks);
    kani::cover!(!fits && first + 1 < end);
}

/// One piece of the walk from any cursor of the records over any blocks,
/// checked against the model of a walk that stops `extra` records past
/// where the walk stops; the records walked, the chunk, its used mark and
/// the chunks, for the covers, when the piece succeeds.
fn walk_piece(extra: usize) -> Option<(usize, usize, usize, usize)> {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, kani::any_where(|&nkeys| (1..=2).contains(&nkeys)));
    let record = layout.record_size;
    let sizes = any_sizes();
    let chunk = kani::any_where(|&chunk| chunk < stores.nchunks);
    let from: usize = kani::any_where(|&from| from <= PASS_STORE);
    let count = kani::any_where(|&count: &u64| count < 1 << 40);
    let mut pass = records_at(chunk, from, count);
    let mut seen = [(0, 0); PASS_CHUNK_RECORDS];
    let mut nseen = 0;
    let mut access = Access::new(&region, &layout);
    let walked = records_piece(
        &mut access,
        stores.nchunks,
        sizes,
        &mut pass,
        Phase::Done,
        |_, place, hash| {
            assert!(place.chunk == chunk && nseen < PASS_CHUNK_RECORDS);
            seen[nseen] = (place.byte, hash);
            nseen += 1;
            Ok(())
        },
    );
    let Some(used) = stores.used(chunk, record) else {
        assert!(walked.is_err() && nseen == 0);
        return None;
    };
    if from < CHUNK_HEADER || from > used || (from - CHUNK_HEADER) % record != 0 {
        assert!(walked.is_err() && nseen == 0);
        return None;
    }
    let model = Sizes {
        records: sizes.records + extra,
        ..sizes
    };
    let end = walk_end(from, used, record, model);
    let records = (end - from) / record;
    let whole = (0..records)
        .all(|at| size_field(&stores, chunk, from + at * record) as usize * 8 == record);
    if !whole {
        assert!(walked.is_err());
        return None;
    }
    assert!(walked.is_ok() && nseen == records);
    for (at, &(byte, hash)) in seen[..nseen].iter().enumerate() {
        assert!(byte == from + at * record && hash == hash_field(&stores, chunk, byte));
    }
    let want = after_walk(chunk, end, used, stores.nchunks, count + records as u64);
    assert!(parts(pass) == want);
    Some((records, usize::from(end < used), chunk, stores.nchunks))
}

/// A piece of the walk, P3 to P6: from any cursor of the records over any
/// blocks, it gives each record from the cursor to where the model says it
/// stops, in order, with its hash, and moves the cursor as the model says,
/// counting the records; a cursor that is no record boundary, a chunk
/// that fails its check or a record whose size is not the table's fails
/// it.
#[kani::proof]
#[kani::unwind(4)]
fn a_piece_of_the_walk_is_the_model() {
    if let Some((records, short, chunk, nchunks)) = walk_piece(0) {
        kani::cover!(records == 1 && short == 1);
        kani::cover!(records == 0 && chunk + 1 < nchunks);
        kani::cover!(records == 2);
    }
}

/// The harness that must fail: the walk's model stopping one record later
/// than the walk, so that a rig that reaches nothing cannot pass. It has
/// no cover, which a run that panics would leave unmet.
#[kani::proof]
#[kani::unwind(4)]
#[kani::should_panic]
fn a_walk_against_a_longer_model_fails() {
    walk_piece(1);
}

/// A piece of a cleared key, P3: from any cursor of the records over any
/// blocks of up to two chunks of records of two keys, it changes nothing
/// but the key `key`, either, of the records the piece walks, which it
/// clears, and gives the count of records once the pass is done.
#[kani::proof]
#[kani::unwind(4)]
fn a_piece_of_a_cleared_key_is_the_model() {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let nkeys = 2;
    let layout = pass_layout(&region, nkeys);
    let record = layout.record_size;
    let key = kani::any_where(|&key| key < nkeys);
    let sizes = any_sizes();
    let chunk = kani::any_where(|&chunk| chunk < stores.nchunks);
    let from = kani::any_where(|&from| from <= PASS_STORE);
    let count = kani::any_where(|&count: &u64| count < 1 << 40);
    let mut pass = records_at(chunk, from, count);
    let before = stores.words();
    let cleared = clear_key_piece(&region, &layout, key, &mut pass, sizes);
    let Some(used) = stores.used(chunk, record).filter(|&used| {
        from >= CHUNK_HEADER && from <= used && (from - CHUNK_HEADER) % record == 0
    }) else {
        assert!(cleared.is_err() && !stores.written.get());
        return;
    };
    let end = walk_end(from, used, record, sizes);
    let records = (end - from) / record;
    let whole = (0..records)
        .all(|at| size_field(&stores, chunk, from + at * record) as usize * 8 == record);
    if !whole {
        assert!(cleared.is_err());
        return;
    }
    let want = after_walk(chunk, end, used, stores.nchunks, count + records as u64);
    assert!(parts(pass) == want);
    let done = want.0 == Phase::Done as u64;
    assert!(cleared == Ok(done.then_some(want.3)));
    // The two chunks of the stores: a call reads no other.
    for at in 0..2 {
        each_word!(word => {
            let byte = 8 * word;
            let slot = at == chunk
                && byte >= from + RECORD_HEADER
                && byte < end
                && (byte - from) % record == RECORD_HEADER + key * KEY_SLOT;
            let now = stores.word(at, word);
            assert!(now == if slot { 0 } else { before[at][word] });
        });
    }
    assert!(!region.written.get());
    kani::cover!(records == 2 && key == 1);
}

/// The piece of a regrowth that clears its new index, P4: from the cursor
/// of that phase, it stores into the new index the old one's header for
/// `capacity` records, clears its buckets and goes on to the records,
/// writing no chunk; a capacity the new index cannot hold fails it with
/// the new index as it was.
#[kani::proof]
fn a_regrowth_clears_its_new_index_in_one_piece() {
    let stores = Stores::<2>::any();
    let from = StoreRegion::new(&stores);
    let to = StoreRegion::new(&stores);
    let layout = pass_layout(&from, 1);
    let capacity: u64 = kani::any();
    let mut pass = Pass::from_raw([Phase::Zero as u64, CHUNK_HEADER as u64]);
    let zeroed = regrow_piece(&from, &to, &layout, capacity, &mut pass, any_sizes());
    assert!(!stores.written.get() && !from.written.get());
    if capacity > MIN_BUCKETS / 2 {
        assert!(zeroed.is_err() && !to.written.get());
        return;
    }
    assert!(matches!(zeroed, Ok(None)) && to.cleared.get() && to.nbuckets.get() == 0);
    assert!(parts(pass) == (Phase::Records as u64, 0, CHUNK_HEADER, 0));
    let grown = Header::load(&to).validate(INDEX).unwrap();
    assert!(grown.record_size == layout.record_size && grown.nkeys == layout.nkeys);
    assert!(to.u64_at(NRECORDS) == 0);
}

/// The pieces a pass has left by the model, from a cursor in `phase` at
/// chunk `chunk` and byte `byte` over blocks whose every chunk passes its
/// check: those of the check, one for a new index, a filter or a claim
/// when the pass has one (`pre`), then one for each started
/// `sizes.records` records of each chunk from the cursor's, or one for a
/// chunk of none, and one for the walk past the last chunk when there is
/// none, and one for a publication when the pass has one (`post`).
#[allow(clippy::too_many_arguments)]
fn left<const N: usize>(
    stores: &Stores<N>,
    record: usize,
    sizes: Sizes,
    pre: bool,
    post: bool,
    phase: u64,
    chunk: usize,
    byte: usize,
) -> u64 {
    let n = stores.nchunks;
    let walk = |first: usize, byte: usize| -> u64 {
        if first >= n {
            return 1;
        }
        let mut pieces = 0;
        for at in first..n {
            let from = if at == first { byte } else { CHUNK_HEADER };
            let records = (stores.used(at, record).unwrap() - from) / record;
            pieces += records.div_ceil(sizes.records).max(1) as u64;
        }
        pieces
    };
    let post = u64::from(post);
    match phase {
        0 => {
            (n - chunk).div_ceil(sizes.chunks).max(1) as u64
                + u64::from(pre)
                + walk(0, CHUNK_HEADER)
                + post
        }
        1 | 4 => 1 + walk(0, CHUNK_HEADER) + post,
        2 => walk(chunk, byte) + post,
        5 => 1,
        _ => 0,
    }
}

/// The count of pieces, P3 to P6: over blocks of up to two chunks
/// whose chunks pass their check, a piece of the check, of one chunk or
/// of two, or of the walk,
/// the pieces that every pass takes, from any of their cursors, with or
/// without a piece before the walk and one after it, leaves one piece
/// fewer by the model, and none when it ends the pass; the model's count
/// of any cursor, the start's among them, is within the most pieces. A
/// pass's other pieces, which clear a new index or a filter, claim a
/// filter or publish it, each go on to the next phase, and its work on a
/// record moves no cursor. So no pass passes the count of [`most_pieces`].
#[kani::proof]
#[kani::unwind(4)]
fn a_pass_ends_within_the_most_pieces() {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let record = layout.record_size;
    for chunk in 0..stores.nchunks {
        kani::assume(stores.used(chunk, record).is_some());
        // Whole records: a size field that is not the table's fails the
        // walk, which ends the pass.
        let used = stores.used(chunk, record).unwrap();
        for at in 0..PASS_CHUNK_RECORDS {
            let byte = CHUNK_HEADER + at * record;
            kani::assume(byte >= used || size_field(&stores, chunk, byte) as usize * 8 == record);
        }
    }
    // A piece of one chunk too, so that a check of two chunks takes two.
    let sizes = Sizes {
        chunks: if kani::any() { 1 } else { 2 },
        records: if kani::any() { 1 } else { 2 },
    };
    let pre: bool = kani::any();
    let post: bool = kani::any();
    let walk: bool = kani::any();
    let chunk = kani::any_where(|&chunk| chunk <= stores.nchunks);
    let byte: usize = if walk { kani::any() } else { 0 };
    if walk {
        if chunk == stores.nchunks {
            kani::assume(byte == CHUNK_HEADER);
        } else {
            let used = stores.used(chunk, record).unwrap();
            kani::assume(
                byte >= CHUNK_HEADER && byte <= used && (byte - CHUNK_HEADER) % record == 0,
            );
        }
    }
    let phase = if walk { Phase::Records } else { Phase::Check } as u64;
    let before = left(&stores, record, sizes, pre, post, phase, chunk, byte);
    assert!(before <= most_pieces(stores.nchunks, sizes, PASS_CHUNK_RECORDS));
    let start = left(&stores, record, sizes, pre, post, Phase::Check as u64, 0, 0);
    assert!(start <= most_pieces(stores.nchunks, sizes, PASS_CHUNK_RECORDS));
    let mut pass = Pass::from_raw([phase, (chunk as u64) << 32 | byte as u64]);
    let access = Access::new(&region, &layout);
    let piece = if walk {
        records_piece(
            &mut { access },
            stores.nchunks,
            sizes,
            &mut pass,
            if post { Phase::Publish } else { Phase::Done },
            |_, _, _| Ok(()),
        )
    } else {
        let next = if pre { Phase::Zero } else { Phase::Records };
        check_piece(&access, stores.nchunks, sizes, &mut pass, next)
    };
    assert!(piece.is_ok());
    let (phase, chunk, byte, _) = parts(pass);
    let after = left(&stores, record, sizes, pre, post, phase, chunk, byte);
    assert!(after + 1 == before);
    kani::cover!(after > 2);
    kani::cover!(after == 0);
    kani::cover!(phase == Phase::Check as u64);
}

/// A piece of a cleared key from a cursor of any two words over any
/// blocks: every read and write stays inside the blocks.
#[kani::proof]
#[kani::unwind(4)]
fn a_cleared_key_from_any_cursor_stays_in_its_blocks() {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, kani::any_where(|&nkeys| (1..=2).contains(&nkeys)));
    let mut pass = Pass::from_raw(kani::any());
    let _ = clear_key_piece(
        &region,
        &layout,
        kani::any(),
        &mut pass,
        Sizes {
            chunks: 2,
            records: 1,
        },
    );
}

/// A piece of a regrowth from a cursor of any two words over any blocks:
/// every read and write stays inside the blocks. Its new index is new, so
/// the pieces of the records refuse it; the harness below takes them.
#[kani::proof]
#[kani::unwind(4)]
fn a_regrowth_from_any_cursor_stays_in_its_blocks() {
    let stores = Stores::<2>::any();
    let from = StoreRegion::new(&stores);
    let to = StoreRegion::new(&stores);
    let layout = pass_layout(&from, 1);
    let mut pass = Pass::from_raw(kani::any());
    let _ = regrow_piece(
        &from,
        &to,
        &layout,
        kani::any(),
        &mut pass,
        Sizes {
            chunks: 2,
            records: 1,
        },
    );
}

/// A shared filter of the proofs: its state and two words, which one
/// participant changes.
struct ProofFilter {
    state: Cell<u64>,
    words: [Cell<u64>; 2],
}

impl FilterRead for ProofFilter {
    fn nwords(&self) -> usize {
        2
    }

    fn load(&self, word: usize) -> u64 {
        self.words[word].get()
    }
}

impl FilterOr for ProofFilter {
    fn or(&self, word: usize, mask: u64) {
        self.words[word].set(self.words[word].get() | mask);
    }
}

impl FilterShared for ProofFilter {
    fn claim(&self) -> bool {
        let won = self.state.get() == NONE;
        if won {
            self.state.set(BUILDING);
        }
        won
    }

    fn publish(&self) {
        self.state.set(READY);
    }

    fn ready(&self) -> bool {
        self.state.get() == READY
    }
}

/// The piece of a join's filter that clears its words, P5: from the
/// cursor of that phase, it clears every word, writes no block, and goes
/// on to the records.
#[kani::proof]
fn a_filter_clears_its_words_in_one_piece() {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let mut words: [u64; 2] = kani::any();
    let mut pass = Pass::from_raw([Phase::Zero as u64, CHUNK_HEADER as u64]);
    let done = fill_piece(&region, &layout, &mut words, &mut pass, any_sizes());
    assert!(done == Ok(false) && words == [0, 0]);
    assert!(parts(pass) == (Phase::Records as u64, 0, CHUNK_HEADER, 0));
    assert!(!stores.written.get() && !region.written.get());
}

/// A piece of the records of a join's filter, P5: from any cursor of the
/// records of a chunk of records of two hashes, it sets in the words the
/// bits of each record it walks, and no other, writing no block.
#[kani::proof]
#[kani::unwind(4)]
fn a_piece_of_a_filter_sets_the_bits_of_its_records() {
    let stores = Stores::<1>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let record = layout.record_size;
    let sizes = any_sizes();
    let from = kani::any_where(|&from| from <= PASS_STORE);
    let before: [u64; 2] = kani::any();
    let mut words = before;
    let mut pass = records_at(0, from, 0);
    let filled = fill_piece(&region, &layout, &mut words, &mut pass, sizes);
    assert!(!stores.written.get() && !region.written.get());
    let Some(used) = (stores.nchunks == 1)
        .then(|| stores.used(0, record))
        .flatten()
        .filter(|&used| {
            from >= CHUNK_HEADER && from <= used && (from - CHUNK_HEADER) % record == 0
        })
    else {
        return;
    };
    let end = walk_end(from, used, record, sizes);
    let records = (end - from) / record;
    let whole =
        (0..records).all(|at| size_field(&stores, 0, from + at * record) as usize * 8 == record);
    if !whole {
        assert!(filled.is_err());
        return;
    }
    // Two hashes, each a record's: the hash of a record and its product
    // read two ways are circuits the solver cannot match in an hour, and
    // which records' bits a piece sets does not hang on their values.
    for at in 0..records {
        let hash = hash_field(&stores, 0, from + at * record);
        kani::assume(hash == 1 || hash == 2);
    }
    // The bits of a hash are the filter's own, whose word another proof
    // keeps inside the filter.
    let shift = shift_for(2).unwrap();
    let mut want = before;
    for at in 0..records {
        let (word, mask) = place(hash_field(&stores, 0, from + at * record), shift);
        want[word] |= mask;
    }
    // Word by word: an array compared whole is a memcmp to unwind.
    assert!(filled.is_ok() && words[0] == want[0] && words[1] == want[1]);
    kani::cover!(records == 2);
}

/// The claim and the publication of a shared filter, P6: a claim of a
/// filter no one claimed takes it and goes on to the records; a claim of
/// one claimed or ready ends the pass, lost, changing nothing; the
/// publication makes the filter ready and ends the pass, built. Neither
/// writes a block.
#[kani::proof]
#[kani::unwind(6)]
fn a_shared_filter_is_claimed_and_published_in_one_piece_each() {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let state = kani::any_where(|&state| state <= READY);
    let words: [u64; 2] = kani::any();
    let filter = ProofFilter {
        state: Cell::new(state),
        words: words.map(Cell::new),
    };
    let sizes = any_sizes();
    if kani::any() {
        let mut pass = Pass::from_raw([Phase::Claim as u64, CHUNK_HEADER as u64]);
        let claimed = try_build_piece(&region, &layout, &filter, &mut pass, sizes);
        if state == NONE {
            assert!(claimed == Ok(None) && filter.state.get() == BUILDING);
            assert!(parts(pass) == (Phase::Records as u64, 0, CHUNK_HEADER, 0));
        } else {
            assert!(claimed == Ok(Some(false)) && filter.state.get() == state);
            assert!(parts(pass).0 == Phase::Lost as u64);
        }
    } else {
        let past = (stores.nchunks as u64) << 32 | CHUNK_HEADER as u64;
        let mut pass = Pass::from_raw([Phase::Publish as u64, past]);
        let published = try_build_piece(&region, &layout, &filter, &mut pass, sizes);
        assert!(published == Ok(Some(true)) && filter.ready());
        assert!(parts(pass).0 == Phase::Done as u64);
    }
    // Word by word: an array compared whole is a memcmp to unwind.
    assert!(filter.words[0].get() == words[0] && filter.words[1].get() == words[1]);
    assert!(!stores.written.get() && !region.written.get());
}

/// The check in a pass, P3 to P6, `kind` naming the pass: from a cursor of
/// the check at any chunk over any blocks of up to two chunks, a piece of
/// the pass writes nothing, not the chunks, the new index, the filter's
/// words or a shared filter, fails exactly when a chunk of its own fails
/// the model's check, and moves the cursor as the model of the check
/// does, past the last chunk to the pass's next phase: the walk of a
/// cleared key, the clearing of a new index or of a join's filter, the
/// claim of a shared filter. With the proofs of the check and of each
/// later phase, a pass from its start checks every chunk before its
/// first change.
fn a_pass_checks_its_chunks_before_any_change(kind: u8) {
    let stores = Stores::<2>::any();
    let region = StoreRegion::new(&stores);
    let to = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let sizes = Sizes {
        chunks: if kani::any() { 1 } else { 2 },
        records: 1,
    };
    let first = kani::any_where(|&first| first <= stores.nchunks);
    let mut pass = Pass::from_raw([Phase::Check as u64, (first as u64) << 32]);
    let mut words = [0_u64; 2];
    let state: u64 = kani::any();
    let filter = ProofFilter {
        state: Cell::new(state),
        words: [Cell::new(0), Cell::new(0)],
    };
    let (checked, next) = match kind {
        0 => (
            clear_key_piece(&region, &layout, 0, &mut pass, sizes).map(drop),
            Phase::Records,
        ),
        1 => (
            regrow_piece(&region, &to, &layout, kani::any(), &mut pass, sizes).map(drop),
            Phase::Zero,
        ),
        2 => (
            fill_piece(&region, &layout, &mut words, &mut pass, sizes).map(drop),
            Phase::Zero,
        ),
        _ => (
            try_build_piece(&region, &layout, &filter, &mut pass, sizes).map(drop),
            Phase::Claim,
        ),
    };
    assert!(!stores.written.get() && !region.written.get() && !to.written.get());
    assert!(words[0] == 0 && words[1] == 0);
    assert!(filter.state.get() == state);
    assert!(filter.words[0].get() == 0 && filter.words[1].get() == 0);
    let end = stores.nchunks.min(first + sizes.chunks);
    let fits = (first..end).all(|chunk| stores.used(chunk, layout.record_size).is_some());
    assert!(checked.is_ok() == fits);
    if fits {
        let want = if end == stores.nchunks {
            (next as u64, 0, CHUNK_HEADER, 0)
        } else {
            (Phase::Check as u64, end, 0, 0)
        };
        assert!(parts(pass) == want);
    }
    kani::cover!(fits && end == stores.nchunks);
    kani::cover!(fits && end < stores.nchunks);
    kani::cover!(!fits);
}

/// [`a_pass_checks_its_chunks_before_any_change`] for a cleared key.
#[kani::proof]
#[kani::unwind(4)]
fn a_cleared_key_checks_its_chunks_before_any_change() {
    a_pass_checks_its_chunks_before_any_change(0);
}

/// [`a_pass_checks_its_chunks_before_any_change`] for a regrowth.
#[kani::proof]
#[kani::unwind(4)]
fn a_regrowth_checks_its_chunks_before_any_change() {
    a_pass_checks_its_chunks_before_any_change(1);
}

/// [`a_pass_checks_its_chunks_before_any_change`] for a join's filter.
#[kani::proof]
#[kani::unwind(4)]
fn a_filter_checks_its_chunks_before_any_change() {
    a_pass_checks_its_chunks_before_any_change(2);
}

/// [`a_pass_checks_its_chunks_before_any_change`] for a shared filter.
#[kani::proof]
#[kani::unwind(6)]
fn a_shared_filter_checks_its_chunks_before_any_change() {
    a_pass_checks_its_chunks_before_any_change(3);
}

/// A piece of a join's filter from a cursor of any two words over any
/// blocks: every read and write stays inside the blocks and the words.
#[kani::proof]
#[kani::unwind(4)]
fn a_filter_from_any_cursor_stays_in_its_blocks() {
    let stores = Stores::<1>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let mut pass = Pass::from_raw(kani::any());
    let mut words: [u64; 2] = kani::any();
    let sizes = Sizes {
        chunks: 2,
        records: 1,
    };
    let _ = fill_piece(&region, &layout, &mut words, &mut pass, sizes);
}

/// A piece of a shared filter from a cursor of any two words over any
/// blocks: every read and write stays inside the blocks and the words.
#[kani::proof]
#[kani::unwind(6)]
fn a_shared_filter_from_any_cursor_stays_in_its_blocks() {
    let stores = Stores::<1>::any();
    let region = StoreRegion::new(&stores);
    let layout = pass_layout(&region, 1);
    let mut pass = Pass::from_raw(kani::any());
    let filter = ProofFilter {
        state: Cell::new(kani::any()),
        words: [Cell::new(0), Cell::new(0)],
    };
    let sizes = Sizes {
        chunks: 2,
        records: 1,
    };
    let _ = try_build_piece(&region, &layout, &filter, &mut pass, sizes);
}

/// The check of a cursor reads nothing of the table: any two words and
/// any count of chunks fail, or give a phase of the pass with a place in
/// it.
#[kani::proof]
#[kani::unwind(6)]
fn a_cursor_that_passes_its_check_lies_in_its_phase() {
    let pass = Pass::from_raw(kani::any());
    let chunks = kani::any();
    let [_, place] = pass.raw();
    let (chunk, byte) = (
        (place >> 32) as usize,
        (place & u64::from(u32::MAX)) as usize,
    );
    let regrow: bool = kani::any();
    let checked = if regrow {
        pass.check(super::pass::REGROW, chunks)
    } else {
        pass.check(super::pass::SHARED, chunks)
    };
    if let Ok(phase) = checked {
        let phases = if regrow {
            super::pass::REGROW
        } else {
            super::pass::SHARED
        };
        assert!(phase == Phase::Done || phases.contains(&phase));
        match phase {
            Phase::Check => {
                assert!(byte == 0 && chunk <= chunks);
            }
            Phase::Zero => {
                assert!(chunk == 0 && byte == CHUNK_HEADER);
            }
            Phase::Records => {
                assert!(chunk <= chunks && byte >= CHUNK_HEADER);
            }
            Phase::Publish => {
                assert!(chunk == chunks && byte == CHUNK_HEADER);
            }
            Phase::Claim => {
                assert!(chunk == 0 && byte == CHUNK_HEADER);
            }
            Phase::Done | Phase::Lost => {}
        }
        kani::cover!(phase == Phase::Records);
    }
}
