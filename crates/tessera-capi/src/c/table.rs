//! The table entry points, declared in `include/tessera/table.h`.
//!
//! The table comes as a `TessTableRef` with every call: its index as a
//! pointer and a length, its chunks as this process's bases and lengths.
//! Every call attaches anew: the library keeps nothing between calls. Keys come
//! as `TessTableKey`s, Datum columns read by their kind, and reach the
//! table through [`TableKeys`].

use std::ffi::{c_int, c_uint};
use std::mem::{MaybeUninit, offset_of};
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail, ensure};
use tessera_core::pieces::Step;
use tessera_core::{ColumnReader, RowMask, RowMaskView, check_rows};
use tessera_kernels::accumulate::{self, Combine, ExtremeSlot, Fold, MAX_SUMS, Slot, SumSlot};
use tessera_kernels::column_keys::normalize_word;
use tessera_kernels::phases::{COUNTER_WORDS, Participant, SharedCounters, StopWord};
use tessera_kernels::table::{
    Appended, Batch, CHUNK_HEADER, ChunkWriter, Chunks, Cursor, FORMAT_VERSION, HEADER_SIZE,
    KEY_SLOT, KeySource, MAX_KEYS, MAX_PAYLOAD_COLUMNS, Marks, Matches, MatchesView, MergeStop,
    Partitions, Pass, PayloadColumns, RECORD_HASH_OFFSET, RECORD_HEADER, RECORD_NEXT_OFFSET,
    RECORD_NULL_BITS_OFFSET, RECORD_SIZE_OFFSET, Table, TableConfig, TableMut, UNIT_BITS,
    VERSION_OFFSET, bloom::SharedFilter, index_size, mark, mark_words, payload_null_words,
    record_bytes, scan_unmarked,
};

use super::args::reader;
use super::column::DatumColumn;
use super::decimal::{PartialColumn, SumColumn, SumInput};
use super::mask::Mask;
use super::pieces::{self, SigAtomic};
use super::shared_spill::{SpillWeights, check_aligned};
use super::status::{Code, Status, guard};
use crate::{DatumInt32Column, DatumInt64Column};

/// `TessTableKey`: one key of a batch.
#[repr(C)]
#[derive(Debug)]
pub struct TableKey {
    /// A `TessTableKeyKind`.
    pub kind: c_uint,
    /// The column, read by the kind.
    pub column: *const DatumColumn,
    /// The column's readiness, or null for a whole column.
    pub prepared: *const Mask,
}

/// `TessTableStats`: the counts of a table.
#[repr(C)]
#[derive(Debug)]
pub struct TableStats {
    /// The size the caller allocated, at least [`TableStats::MIN_SIZE`].
    pub struct_size: usize,
    /// Records linked into the buckets.
    pub records: u64,
    /// Buckets of the table.
    pub buckets: u64,
    /// Bytes of the index in use: the header and the buckets.
    pub bytes_used: u64,
    /// Bytes of the region the table was created or grown over.
    pub region_len: u64,
}

impl TableStats {
    /// The size through `region_len` (`TESS_TABLE_STATS_MIN_SIZE`).
    pub const MIN_SIZE: usize = offset_of!(TableStats, region_len) + size_of::<u64>();
}

/// `TessTableRecord`: a record as the table exposes it, pointing into the
/// region.
#[repr(C)]
#[derive(Debug)]
pub struct TableRecord {
    /// The size the caller allocated, at least [`TableRecord::MIN_SIZE`].
    pub struct_size: usize,
    /// The hash it was inserted with.
    pub hash: u32,
    /// Bit `k` set: key `k` is NULL, and its slot holds 0.
    pub null_bits: u32,
    /// One slot per key, in key order.
    pub keys: *const i64,
    /// The payload, of `payload_size` bytes.
    pub payload: *const u8,
    /// Bytes of the payload.
    pub payload_size: usize,
}

impl TableRecord {
    /// The size through `payload_size` (`TESS_TABLE_RECORD_MIN_SIZE`).
    pub const MIN_SIZE: usize = offset_of!(TableRecord, payload_size) + size_of::<usize>();
}

/// `TessTableRef`: a table as this process sees it: its index, and its
/// chunks' bases and lengths.
#[repr(C)]
#[derive(Debug)]
pub struct TableRef {
    /// The index, aligned to 8, or null where only chunks are used.
    pub index: *mut u8,
    /// Bytes of the index.
    pub index_len: usize,
    /// The bases of the chunks, in their numbers' order.
    pub chunks: *const *mut u8,
    /// The lengths of the chunks.
    pub chunk_lens: *const usize,
    /// The number of chunks.
    pub nchunks: c_int,
}

/// The chunks of a table reference.
///
/// # Safety
///
/// `table` must point to a reference whose arrays hold `nchunks` entries
/// each, valid with the chunks they describe for `'a`, as for
/// [`Chunks::new`].
unsafe fn chunks_of<'a>(table: *const TableRef) -> Result<(&'a TableRef, Chunks<'a>)> {
    // SAFETY: the caller's contract.
    let table = unsafe { table.as_ref() }.context("a null table")?;
    let nchunks = usize::try_from(table.nchunks).context("a negative chunk count")?;
    if nchunks == 0 {
        return Ok((table, Chunks::none()));
    }
    ensure!(
        !table.chunks.is_null() && !table.chunk_lens.is_null(),
        "null chunk arrays"
    );
    // SAFETY: the caller's contract.
    let chunks = unsafe {
        Chunks::new(
            slice::from_raw_parts(table.chunks, nchunks),
            slice::from_raw_parts(table.chunk_lens, nchunks),
        )
    }?;
    // A call checks the chunks it writes or walks; a debug build checks
    // them all, to find a caller's wrong chunk wherever it lies.
    if cfg!(debug_assertions) {
        chunks.check_all()?;
    }
    Ok((table, chunks))
}

/// The table an append writes to when it has an index, checked as every
/// call checks it and refusing keys or a payload size other than
/// `config`'s; `None` without an index, as a shared build appends before
/// it has one.
///
/// # Safety
///
/// The reference's index, when not null, as for [`Table::attach`].
unsafe fn indexed<'a>(
    table: &TableRef,
    chunks: Chunks<'a>,
    config: &TableConfig,
) -> Result<Option<Table<'a>>> {
    if table.index.is_null() {
        return Ok(None);
    }
    // SAFETY: the caller's contract.
    let table = unsafe { Table::attach(table.index, table.index_len, chunks) }?;
    table.check_config(config)?;
    Ok(Some(table))
}

/// Attach to a table for the length of a call.
///
/// # Safety
///
/// `table` as for [`chunks_of`], and its index as for [`Table::attach`].
pub(super) unsafe fn attach<'a>(table: *const TableRef) -> Result<Table<'a>> {
    // SAFETY: the caller's contract.
    unsafe {
        let (table, chunks) = chunks_of(table)?;
        Ok(Table::attach(table.index, table.index_len, chunks)?)
    }
}

/// Attach as the one writer of a table for the length of a call.
///
/// # Safety
///
/// As [`attach`], and as [`TableMut::attach_mut`].
pub(super) unsafe fn attach_mut<'a>(table: *const TableRef) -> Result<TableMut<'a>> {
    // SAFETY: the caller's contract.
    unsafe {
        let (table, chunks) = chunks_of(table)?;
        Ok(TableMut::attach_mut(table.index, table.index_len, chunks)?)
    }
}

/// A key column read by its kind.
#[derive(Debug)]
enum KeyColumn<'a> {
    Int32(DatumInt32Column<'a>),
    Int64(DatumInt64Column<'a>),
}

/// The keys of a batch, as `TessTableKey`s decode to.
///
/// Decoded in place by [`table_keys`] into a value the entry point holds on
/// its stack: the slots for every possible key take a kilobyte, which a
/// value returned from a function would copy on every call. The first
/// `nkeys` slots are initialized.
pub struct TableKeys<'a> {
    columns: [MaybeUninit<KeyColumn<'a>>; MAX_KEYS],
    nkeys: usize,
    nrows: usize,
}

impl TableKeys<'_> {
    /// No keys yet.
    pub(super) fn empty() -> Self {
        Self {
            columns: [const { MaybeUninit::uninit() }; MAX_KEYS],
            nkeys: 0,
            nrows: 0,
        }
    }
}

impl core::fmt::Debug for TableKeys<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TableKeys")
            .field("nkeys", &self.nkeys)
            .field("nrows", &self.nrows)
            .finish_non_exhaustive()
    }
}

impl KeySource for TableKeys<'_> {
    fn nkeys(&self) -> usize {
        self.nkeys
    }

    fn nrows(&self) -> usize {
        self.nrows
    }

    fn word(&self, key: usize, index: usize, selected: u64, out: &mut [i64; 64]) -> Option<u64> {
        assert!(key < self.nkeys, "a key below nkeys");
        // SAFETY: the first `nkeys` slots are initialized.
        match unsafe { self.columns[key].assume_init_ref() } {
            KeyColumn::Int32(column) => normalize_word(column, index, selected, out),
            KeyColumn::Int64(column) => normalize_word(column, index, selected, out),
        }
    }
}

/// `tess_table_format_version`.
#[unsafe(no_mangle)]
pub extern "C" fn tess_table_format_version() -> u32 {
    FORMAT_VERSION
}

/// `tess_table_layout`: the size or offset for a `TessTableLayoutKind`,
/// or 0.
#[unsafe(no_mangle)]
pub extern "C" fn tess_table_layout(kind: c_uint) -> usize {
    match kind {
        0 => HEADER_SIZE,
        1 => VERSION_OFFSET,
        2 => size_of::<TableKey>(),
        3 => offset_of!(TableKey, prepared),
        4 => size_of::<TableStats>(),
        5 => offset_of!(TableStats, region_len),
        6 => size_of::<TableRecord>(),
        7 => offset_of!(TableRecord, payload),
        8 => size_of::<TableRef>(),
        9 => offset_of!(TableRef, nchunks),
        10 => UNIT_BITS as usize,
        11 => size_of::<SpillWeights>(),
        12 => offset_of!(SpillWeights, per_check),
        13 => CHUNK_HEADER,
        14 => RECORD_HASH_OFFSET,
        15 => RECORD_NEXT_OFFSET,
        16 => RECORD_NULL_BITS_OFFSET,
        17 => RECORD_SIZE_OFFSET,
        18 => RECORD_HEADER,
        19 => KEY_SLOT,
        _ => 0,
    }
}

/// Decode the keys of a batch into `result`, which starts empty.
///
/// # Safety
///
/// `keys` must point to `nkeys` `TessTableKey`s whose columns satisfy
/// [`DatumColumn::ints`]'s contract with their `prepared` masks, all valid
/// and unchanged for `'a`.
pub(super) unsafe fn table_keys<'a>(
    nkeys: c_int,
    keys: *const TableKey,
    result: &mut TableKeys<'a>,
) -> Result<()> {
    let nkeys = usize::try_from(nkeys).unwrap_or(usize::MAX);
    ensure!(
        (1..=MAX_KEYS).contains(&nkeys),
        "a batch has 1 to {MAX_KEYS} keys, not {nkeys}"
    );
    ensure!(!keys.is_null(), "null keys");
    // SAFETY: the caller's contract, for `'a`.
    let keys = unsafe { slice::from_raw_parts(keys, nkeys) };
    let mut nrows = 0;
    for (index, key) in keys.iter().enumerate() {
        // SAFETY: the caller's contract, for `'a`.
        let (column, prepared) = unsafe {
            (
                key.column.as_ref().context("a null key column")?,
                Mask::view_optional(key.prepared)?,
            )
        };
        // SAFETY: the caller's contract, for `'a`.
        let column = unsafe {
            match key.kind {
                1 => KeyColumn::Int32(column.int32(prepared)?),
                2 => KeyColumn::Int64(column.int64(prepared)?),
                code => bail!("unknown key kind {code}"),
            }
        };
        let column_rows = match &column {
            KeyColumn::Int32(column) => column.nrows(),
            KeyColumn::Int64(column) => column.nrows(),
        };
        ensure!(
            index == 0 || column_rows == nrows,
            "key {index} has {column_rows} rows, the first key {nrows}"
        );
        nrows = column_rows;
        result.columns[index].write(column);
        result.nkeys = index + 1;
    }
    result.nrows = nrows;
    Ok(())
}

/// `nrows` values at `pointer`, empty when there are none.
///
/// # Safety
///
/// `pointer` must point to `nrows` initialized values, valid and unchanged
/// for `'a`, when `nrows` is positive.
pub(super) unsafe fn values<'a, T>(pointer: *const T, nrows: usize, what: &str) -> Result<&'a [T]> {
    if nrows == 0 {
        return Ok(&[]);
    }
    ensure!(!pointer.is_null(), "null {what}");
    // SAFETY: the caller's contract, for `'a`.
    Ok(unsafe { slice::from_raw_parts(pointer, nrows) })
}

/// A place a call writes its result to, which may hold no value yet, as
/// C's variables on its stack do: it is checked for null and alignment,
/// and the caller writes it whole through the pointer, never reading or
/// borrowing it first.
pub(super) fn output<T>(place: *mut T, what: &str) -> Result<*mut T> {
    ensure!(!place.is_null(), "a null {what}");
    ensure!(place.is_aligned(), "{what} not aligned");
    Ok(place)
}

/// As [`output`], for a result the caller may decline with null.
pub(super) fn optional_output<T>(place: *mut T, what: &str) -> Result<Option<*mut T>> {
    (!place.is_null()).then(|| output(place, what)).transpose()
}

/// `nrows` slots at `pointer`, empty when there are none.
///
/// # Safety
///
/// `pointer` must point to `nrows` initialized, writable values that
/// nothing else accesses for `'a`, when `nrows` is positive.
pub(super) unsafe fn slots<'a, T>(
    pointer: *mut T,
    nrows: usize,
    what: &str,
) -> Result<&'a mut [T]> {
    if nrows == 0 {
        return Ok(&mut []);
    }
    ensure!(!pointer.is_null(), "null {what}");
    // SAFETY: the caller's contract, for `'a`.
    Ok(unsafe { slice::from_raw_parts_mut(pointer, nrows) })
}

/// `TESS_TABLE_PASS_STATE_WORDS`: the words of the state of a pass in
/// pieces over a table, as [`PassState`] lays them out.
pub const PASS_STATE_WORDS: usize = 5;

/// Which pass a state is of, the first word of its state, so that the
/// state of one pass fails the check of another's: the kind in the low
/// byte, and above it the version of the state's layout, 1.
#[derive(Clone, Copy)]
#[repr(u64)]
enum PassKind {
    ClearKey = 0x101,
    Regrow = 0x102,
    Bloom = 0x103,
    SharedBloom = 0x104,
}

/// The state of a pass in pieces over a table, in the caller's
/// [`PASS_STATE_WORDS`] words: the version and the kind of the pass, the
/// count of chunks it started on, the two words of its [`Pass`], and the
/// count of pieces it did. Zeros start a pass.
struct PassState {
    chunks: usize,
    pass: Pass,
    pieces: u64,
}

impl PassState {
    /// The state in `words`, for a pass of `kind` over `chunks` chunks: a
    /// state of zeros starts the pass; any other must be of the same kind
    /// and count of chunks. The cursor is checked by each piece.
    fn read(words: &[u64], kind: PassKind, chunks: usize) -> Result<Self> {
        if words.iter().all(|&word| word == 0) {
            return Ok(Self {
                chunks,
                pass: Pass::start(),
                pieces: 0,
            });
        }
        let &[tag, started, place0, place1, pieces] = words else {
            bail!("a pass's state of {} words", words.len());
        };
        ensure!(
            tag == kind as u64,
            "a pass's state of another pass or version, {tag:#x}"
        );
        ensure!(
            started == chunks as u64,
            "a pass's state over {started} chunks, given {chunks}"
        );
        Ok(Self {
            chunks,
            pass: Pass::from_raw([place0, place1]),
            pieces,
        })
    }

    /// Write the state back into `words`.
    fn write(&self, words: &mut [u64], kind: PassKind) {
        let [place0, place1] = self.pass.raw();
        words.copy_from_slice(&[kind as u64, self.chunks as u64, place0, place1, self.pieces]);
    }
}

/// A pass in pieces as the driver steps it: `piece` does one piece at the
/// cursor and says whether the pass is done.
struct PassMachine<F> {
    pass: Pass,
    piece: F,
}

impl<F: FnMut(&mut Pass) -> std::result::Result<bool, tessera_kernels::table::Error>> Step
    for PassMachine<F>
{
    type Error = tessera_kernels::table::Error;

    fn step(&mut self) -> std::result::Result<bool, Self::Error> {
        (self.piece)(&mut self.pass)
    }
}

/// One call of a pass in pieces of `kind` over `table`'s chunks, `piece`
/// doing a piece, its state in the caller's words, as the spec of
/// `bounded-calls` says; whether the pass is done is written to `done`.
///
/// # Safety
///
/// `table` must point to a valid reference; `state` to `state_words`
/// aligned words that nothing else uses during the call; `pending` as for
/// [`pieces::drive`]; `done` must be writable.
unsafe fn run_pass(
    table: *const TableRef,
    kind: PassKind,
    state: *mut u64,
    state_words: usize,
    pending: *const SigAtomic,
    done: *mut bool,
    piece: impl FnMut(&mut Pass) -> std::result::Result<bool, tessera_kernels::table::Error>,
) -> Result<()> {
    // SAFETY: the caller's contract.
    unsafe {
        let words = pieces::state_words(state, state_words, PASS_STATE_WORDS)?;
        let done = output(done, "done")?;
        let table = table.as_ref().context("a null table")?;
        let chunks = usize::try_from(table.nchunks).context("a negative chunk count")?;
        let mut state = PassState::read(words, kind, chunks)?;
        let mut machine = PassMachine {
            pass: state.pass,
            piece,
        };
        let most = Pass::most_pieces(chunks);
        let finished = pieces::drive(&mut machine, &mut state.pieces, most, pending)?;
        state.pass = machine.pass;
        state.write(words, kind);
        done.write(finished);
        Ok(())
    }
}

/// `tess_table_size`: the bytes a table's index needs.
///
/// # Safety
///
/// `size` must be null or writable; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_size(
    nkeys: c_int,
    payload_size: usize,
    capacity: u64,
    size: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let config = TableConfig {
                nkeys: usize::try_from(nkeys).context("a negative key count")?,
                payload_size,
            };
            let bytes = index_size(&config, capacity)?;
            output(size, "size")?.write(bytes);
            Ok(())
        })
    }
}

/// `tess_table_record_size`: the bytes of one record of a table of `nkeys`
/// keys and a payload of `payload_size` bytes.
///
/// # Safety
///
/// `size` must be null or writable; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_record_size(
    nkeys: c_int,
    payload_size: usize,
    size: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let nkeys = usize::try_from(nkeys).context("a negative key count")?;
            let bytes = record_bytes(&TableConfig {
                nkeys,
                payload_size,
            })?;
            output(size, "size")?.write(bytes);
            Ok(())
        })
    }
}

/// `tess_table_create`: lay an empty table's index out over the region.
///
/// # Safety
///
/// `region` must be aligned to 8 and valid for reads and writes of `len`
/// bytes, accessed by nothing else during the call; `status` as for
/// every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_create(
    region: *mut u8,
    len: usize,
    nkeys: c_int,
    payload_size: usize,
    capacity: u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let config = TableConfig {
                nkeys: usize::try_from(nkeys).context("a negative key count")?,
                payload_size,
            };
            TableMut::create(region, len, &config, capacity, Chunks::none())?;
            Ok(())
        })
    }
}

/// `tess_table_stats`: the counts of the table.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `stats` must be
/// null or writable for its `struct_size`; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_stats(
    table: *const TableRef,
    stats: *mut TableStats,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let out = output(stats, "stats structure")?;
            // C sets the size alone: the fields are written, never borrowed.
            ensure!(
                (&raw const (*out).struct_size).read() >= TableStats::MIN_SIZE,
                "a stats structure is smaller than its required fields"
            );
            let stats = table.stats();
            (&raw mut (*out).records).write(stats.records);
            (&raw mut (*out).buckets).write(stats.buckets);
            (&raw mut (*out).bytes_used).write(stats.bytes_used);
            (&raw mut (*out).region_len).write(stats.region_len);
            Ok(())
        })
    }
}

/// `tess_table_chunk_init`: make a block an empty chunk.
///
/// # Safety
///
/// `base` must be aligned to 8 and valid for writes of `len` bytes that
/// nothing else uses yet; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_chunk_init(
    base: *mut u8,
    len: usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe { guard(status, || Ok(Chunks::init(base, len)?)) }
}

/// `tess_table_chunk_used`: the used mark of a chunk, checked.
///
/// # Safety
///
/// `base` must be valid for reads of `len` bytes when it is aligned to 8
/// and `len` a chunk's length, its first word not written during the
/// call; `used` must be writable; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_chunk_used(
    base: *const u8,
    len: usize,
    record_size: usize,
    used: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let used = output(used, "used mark")?;
            used.write(Chunks::used(base, len, record_size)?);
            Ok(())
        })
    }
}

/// `tess_table_append`: append the rows of `pending` to chunk `chunk` of
/// the table's chunks, as long as whole records fit. A table without an
/// index takes the records the arguments describe, since a shared build
/// appends before it has one; a table with an index is checked as every
/// call checks it, and refuses keys or a payload size that are not its
/// own before it writes anything.
///
/// # Safety
///
/// `table` as for [`chunks_of`], the caller being chunk `chunk`'s one
/// writer; `keys` as for [`table_keys`], as many as the table's; `pending`
/// must point to a valid mask that nothing else accesses; `hashes` must
/// hold a hash per row, `offsets` a writable slot per row and `payload`
/// null or `payload_size` bytes per row; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_append(
    table: *const TableRef,
    chunk: c_int,
    payload_size: usize,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    payload: *const u8,
    pending: *mut Mask,
    offsets: *mut u32,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let (table, chunks) = chunks_of(table)?;
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let config = TableConfig {
                nkeys: decoded.nkeys,
                payload_size,
            };
            let indexed = indexed(table, chunks, &config)?;
            let pending = pending.as_mut().context("a null pending mask")?.mask()?;
            let nrows = pending.as_view().nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let offsets = slots(offsets, nrows, "offsets")?;
            let payload = if payload.is_null() {
                None
            } else {
                let bytes = nrows
                    .checked_mul(payload_size)
                    .context("the payload does not fit in memory")?;
                Some(values(payload, bytes, "payload")?)
            };
            let mut batch = Batch::from_mask(hashes, &decoded, pending, offsets)?;
            // SAFETY, of both arms: `table.h` makes the caller the chunk's
            // one writer, and the C side borrows no record of the chunk;
            // the chunk writer lives for this call alone.
            match indexed {
                Some(table) => table.append(chunk, payload, &mut batch)?,
                None => ChunkWriter::new(&config, chunks)?.append(chunk, payload, &mut batch)?,
            };
            Ok(())
        })
    }
}

/// `tess_table_append_columns`: as [`tess_table_append`], each row's
/// payload a word of its NULL bits and then a word per column of
/// `columns`, which is the table's whole payload.
///
/// # Safety
///
/// As for [`tess_table_append`]; `columns` must point to `ncolumns`
/// columns, each of the mask's rows, valid and unchanged during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_append_columns(
    table: *const TableRef,
    chunk: c_int,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    ncolumns: c_int,
    columns: *const DatumColumn,
    pending: *mut Mask,
    offsets: *mut u32,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let (table, chunks) = chunks_of(table)?;
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let ncolumns = usize::try_from(ncolumns).context("a negative column count")?;
            ensure!(
                ncolumns <= MAX_PAYLOAD_COLUMNS,
                "a payload has up to {MAX_PAYLOAD_COLUMNS} columns, not {ncolumns}"
            );
            let config = TableConfig {
                nkeys: decoded.nkeys,
                payload_size: 8 * (payload_null_words(ncolumns) + ncolumns),
            };
            let indexed = indexed(table, chunks, &config)?;
            let pending = pending.as_mut().context("a null pending mask")?.mask()?;
            let nrows = pending.as_view().nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let offsets = slots(offsets, nrows, "offsets")?;
            let columns = values(columns, ncolumns, "payload columns")?;
            let mut batch = Batch::from_mask(hashes, &decoded, pending, offsets)?;
            let append = |payload: &PayloadColumns<'_>| -> Result<usize> {
                // SAFETY, of both arms: as in `tess_table_append`.
                Ok(match &indexed {
                    Some(table) => table.append_columns(chunk, payload, &mut batch)?,
                    None => ChunkWriter::new(&config, chunks)?
                        .append_columns(chunk, payload, &mut batch)?,
                })
            };
            if ncolumns <= 64 {
                with_payload::<64, _>(columns, nrows, append)?;
            } else {
                with_wide_payload(columns, nrows, append)?;
            }
            Ok(())
        })
    }
}

/// `columns`, of `nrows` rows each, as the payload columns `append` takes:
/// their slices in arrays of `N` on the stack, so that a call allocates
/// nothing. Only the slots of the columns given are set: a batch of a few
/// rows would otherwise pay for clearing every slot.
///
/// # Safety
///
/// There are at most `N` columns, and each one's values and NULL flags
/// are valid for reads of its rows and unchanged during the call.
#[inline(always)]
unsafe fn with_payload<const N: usize, R>(
    columns: &[DatumColumn],
    nrows: usize,
    append: impl FnOnce(&PayloadColumns<'_>) -> Result<R>,
) -> Result<R> {
    let mut words = [const { MaybeUninit::<&[u64]>::uninit() }; N];
    let mut nulls = [const { MaybeUninit::<&[bool]>::uninit() }; N];
    for (index, column) in columns.iter().enumerate() {
        ensure!(
            usize::try_from(column.nrows).ok() == Some(nrows),
            "payload column {index} has {} rows, not {nrows}",
            column.nrows
        );
        // SAFETY: the caller's contract.
        unsafe {
            words[index].write(values(column.values, nrows, "payload values")?);
            nulls[index].write(values(column.isnull, nrows, "payload NULL flags")?);
        }
    }
    // SAFETY: the loop above initialized the first `columns.len()` slots of
    // each array.
    let (words, nulls) = unsafe {
        (
            &*(&raw const words[..columns.len()] as *const [&[u64]]),
            &*(&raw const nulls[..columns.len()] as *const [&[bool]]),
        )
    };
    append(&PayloadColumns::new(words, nulls, nrows)?)
}

/// As [`with_payload`] for a payload wider than 64 columns, up to the most
/// a payload has: its arrays take 64 KiB of the stack, in a frame of their
/// own, so that a payload of 64 columns or fewer does not reserve them.
///
/// # Safety
///
/// As for [`with_payload`], with at most [`MAX_PAYLOAD_COLUMNS`] columns.
#[cold]
#[inline(never)]
unsafe fn with_wide_payload<R>(
    columns: &[DatumColumn],
    nrows: usize,
    append: impl FnOnce(&PayloadColumns<'_>) -> Result<R>,
) -> Result<R> {
    // SAFETY: the caller's contract.
    unsafe { with_payload::<MAX_PAYLOAD_COLUMNS, R>(columns, nrows, append) }
}

/// The partitions of a spilling table: `npartitions` chunk numbers at
/// `chunks`, and the shift of the partition bits.
///
/// # Safety
///
/// `chunks` must point to `npartitions` numbers, or be null for none.
unsafe fn partitions<'a>(
    chunks: *const u32,
    npartitions: c_int,
    shift: u32,
) -> Result<Partitions<'a>> {
    let count = usize::try_from(npartitions).context("a negative partition count")?;
    // SAFETY: the caller's contract.
    let chunks = unsafe { values(chunks, count, "partition chunks") }?;
    Ok(Partitions { shift, chunks })
}

/// `tess_table_append_partitioned_columns`: append the rows of `pending`,
/// each to the chunk of its hash's partition, as long as whole records fit
/// there, each row's payload taken from `columns` as
/// [`tess_table_append_columns`] takes it; every row appended counts in
/// `rows` at its partition, and its NULL bits go into `*nulls`.
///
/// # Safety
///
/// As for [`tess_table_append_columns`], the caller being the one writer
/// of every partition's chunk; `partition_chunks` as for [`partitions`];
/// `rows` must point to `npartitions`
/// counts and `nulls` to a word, both writable and not accessed by
/// anything else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_append_partitioned_columns(
    table: *const TableRef,
    partition_chunks: *const u32,
    npartitions: c_int,
    shift: u32,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    ncolumns: c_int,
    columns: *const DatumColumn,
    pending: *mut Mask,
    offsets: *mut u32,
    rows: *mut u64,
    nulls: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let (table, chunks) = chunks_of(table)?;
            let partitions = partitions(partition_chunks, npartitions, shift)?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let ncolumns = usize::try_from(ncolumns).context("a negative column count")?;
            ensure!(
                ncolumns <= 64,
                "a payload has up to 64 columns, not {ncolumns}"
            );
            let config = TableConfig {
                nkeys: decoded.nkeys,
                payload_size: 8 * (1 + ncolumns),
            };
            // As an append does, a table with an index is checked against it.
            indexed(table, chunks, &config)?;
            let pending = pending.as_mut().context("a null pending mask")?.mask()?;
            let nrows = pending.as_view().nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let offsets = slots(offsets, nrows, "offsets")?;
            let rows = slots(rows, partitions.chunks.len(), "partition row counts")?;
            let nulls = nulls.as_mut().context("a null word of NULL bits")?;
            let columns = values(columns, ncolumns, "payload columns")?;
            // Only the columns given are set, as tess_table_append_columns does.
            let mut words = [const { MaybeUninit::<&[u64]>::uninit() }; 64];
            let mut flags = [const { MaybeUninit::<&[bool]>::uninit() }; 64];
            for (index, column) in columns.iter().enumerate() {
                ensure!(
                    usize::try_from(column.nrows).ok() == Some(nrows),
                    "payload column {index} has {} rows, not {nrows}",
                    column.nrows
                );
                words[index].write(values(column.values, nrows, "payload values")?);
                flags[index].write(values(column.isnull, nrows, "payload NULL flags")?);
            }
            // SAFETY: the loop above initialized the first `ncolumns`
            // slots of each array, and `ncolumns` is at most 64.
            let (words, flags) = (
                &*(&raw const words[..ncolumns] as *const [&[u64]]),
                &*(&raw const flags[..ncolumns] as *const [&[bool]]),
            );
            let payload = PayloadColumns::new(words, flags, nrows)?;
            let mut batch = Batch::from_mask(hashes, &decoded, pending, offsets)?;
            // SAFETY: `table.h` makes the caller the one writer of every
            // partition's chunk, and the C side borrows no record of them;
            // the chunk writer lives for this call alone.
            ChunkWriter::new(&config, chunks)?.append_partitioned_columns(
                &partitions,
                &payload,
                &mut batch,
                &mut Appended { rows, nulls },
            )?;
            Ok(())
        })
    }
}

/// `tess_table_split`: copy the records of chunk `source` from byte
/// `*from` on, each to the chunk of its hash's partition.
///
/// # Safety
///
/// `table` as for [`chunks_of`], the caller being the one writer of every
/// partition's chunk; `partition_chunks` as for [`partitions`]; `from`, `count` and `full` must be writable,
/// `offsets` and `hashes` hold `capacity` writable slots; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_split(
    table: *const TableRef,
    nkeys: c_int,
    payload_size: usize,
    partition_chunks: *const u32,
    npartitions: c_int,
    shift: u32,
    source: c_int,
    from: *mut usize,
    capacity: c_int,
    offsets: *mut u32,
    hashes: *mut u32,
    count: *mut c_int,
    full: *mut c_int,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let (_, chunks) = chunks_of(table)?;
            let config = TableConfig {
                nkeys: usize::try_from(nkeys).context("a negative key count")?,
                payload_size,
            };
            let partitions = partitions(partition_chunks, npartitions, shift)?;
            let source = usize::try_from(source).context("a negative chunk")?;
            let capacity = usize::try_from(capacity).context("a negative capacity")?;
            let offsets = slots(offsets, capacity, "offsets")?;
            let hashes = slots(hashes, capacity, "hashes")?;
            let from = from.as_mut().context("a null from")?;
            let count = output(count, "count")?;
            let full = output(full, "full")?;
            // SAFETY: as in `tess_table_append_partitioned_columns`.
            let split = ChunkWriter::new(&config, chunks)?.split(
                &partitions,
                source,
                from,
                offsets,
                hashes,
            )?;
            count.write(split.count as c_int);
            full.write(split.full.map_or(-1, |partition| partition as c_int));
            Ok(())
        })
    }
}

/// `tess_table_link`: link a chunk's records from byte `*from` into the
/// buckets; several participants may link chunks of their own at once.
/// With `duplicates`, also count the records whose keys the table held
/// already.
///
/// # Safety
///
/// `table` as for [`attach`] during the call, the caller linking chunk
/// `chunk` alone; `from` must point to a writable size, `linked` and
/// `duplicates` be null or writable; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_link(
    table: *const TableRef,
    chunk: c_int,
    from: *mut usize,
    linked: *mut u64,
    duplicates: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let from = from.as_mut().context("a null link cursor")?;
            let table = attach(table)?;
            let linked = optional_output(linked, "count linked")?;
            let duplicates = optional_output(duplicates, "count of duplicates")?;
            // SAFETY: `table.h` lets each participant link its own chunks,
            // and the C side borrows no record of them.
            let count = match duplicates {
                Some(duplicates) => {
                    let (count, repeated) = table.link_counting(chunk, from)?;
                    duplicates.write(repeated as u64);
                    count
                }
                None => table.link(chunk, from)?,
            };
            if let Some(linked) = linked {
                linked.write(count as u64);
            }
            Ok(())
        })
    }
}

/// `tess_table_link_grouped`: link a chunk's records next to those of the
/// same keys, as the table's one writer.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `from` must point to a
/// writable size, `linked` and `duplicates` be null or writable; `status` as
/// for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_link_grouped(
    table: *const TableRef,
    chunk: c_int,
    from: *mut usize,
    linked: *mut u64,
    duplicates: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let from = from.as_mut().context("a null link cursor")?;
            let linked = optional_output(linked, "count linked")?;
            let duplicates = optional_output(duplicates, "count of duplicates")?;
            let (count, repeated) = attach_mut(table)?.link_grouped(chunk, from)?;
            if let Some(linked) = linked {
                linked.write(count as u64);
            }
            if let Some(duplicates) = duplicates {
                duplicates.write(repeated as u64);
            }
            Ok(())
        })
    }
}

/// The masks of a lookup's entry point: `rows`, the rows to look up, and
/// `found`, the mask the lookup narrows. `found` may be `rows` itself, or
/// a mask of the same words, and is then narrowed in place. Otherwise the
/// rows are copied into it, and only once the entry point's other checks
/// have passed, so that a call refused leaves `found` as it was.
struct LookupMasks<'a> {
    /// The rows to copy into `found`; none when they are its words.
    rows: Option<RowMaskView<'a>>,
    found: RowMask<'a>,
}

impl<'a> LookupMasks<'a> {
    /// Check both masks; nothing is written.
    ///
    /// # Safety
    ///
    /// `rows` and `found` must point to valid masks for `'a`, and nothing
    /// else may access `found`'s words. Unless `found` is `rows` or has
    /// its words, the two share no word.
    #[inline(always)]
    unsafe fn new(rows: *const Mask, found: *mut Mask) -> Result<Self> {
        ensure!(!rows.is_null(), "a null row mask");
        // SAFETY: the caller's contract. `rows` is read by value, with no
        // reference to it: it may be `found`, which gets one.
        let (rows_bits, rows_nrows) = unsafe { ((*rows).bits, (*rows).nrows) };
        // SAFETY: as above.
        let found = unsafe { found.as_mut() }.context("a null result mask")?;
        if ptr::eq(rows, found) || rows_bits == found.bits {
            ensure!(
                rows_nrows == found.nrows,
                "a mask narrowed in place has another row count"
            );
            // SAFETY: as above.
            let found = unsafe { found.mask() }?;
            return Ok(Self { rows: None, found });
        }
        // SAFETY: as above; another mask, of other words.
        let (rows, found) = unsafe { ((*rows).view()?, found.mask()?) };
        check_rows(rows.nrows(), &[found.as_view().nrows()])?;
        Ok(Self {
            rows: Some(rows),
            found,
        })
    }

    /// The rows of the masks.
    #[inline(always)]
    fn nrows(&self) -> usize {
        self.found.as_view().nrows()
    }

    /// The mask to narrow, after the entry point's checks: `found`, with
    /// the rows copied into it unless they are its words.
    #[inline(always)]
    fn narrowed(self) -> Result<RowMask<'a>> {
        let Self { rows, mut found } = self;
        if let Some(rows) = rows {
            for (index, word) in rows.words().enumerate() {
                found.set_word(index, word)?;
            }
        }
        Ok(found)
    }
}

/// `tess_table_probe`: find the first record of its chain with each
/// row's keys.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `keys` as for
/// [`table_keys`]; `rows` and `found` as for [`LookupMasks::new`], with
/// the batch's rows; `hashes` must hold a hash per row and `matches` a
/// writable slot per row; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_probe(
    table: *const TableRef,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    rows: *const Mask,
    matches: *mut u32,
    found: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let masks = LookupMasks::new(rows, found)?;
            let nrows = masks.nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let matches = slots(matches, nrows, "matches")?;
            // The probe's own checks of the keys, before `found` changes.
            let config = table.config();
            ensure!(
                decoded.nkeys() == config.nkeys,
                "the table has {} keys, the batch {}",
                config.nkeys,
                decoded.nkeys()
            );
            check_rows(nrows, &[decoded.nrows()])?;
            let mut lookup = Matches::from_mask(masks.narrowed()?, matches)?;
            table.probe(hashes, &decoded, &mut lookup)?;
            Ok(())
        })
    }
}

/// `tess_table_next_match`: replace each row's record offset by the next
/// record with the same keys, counting the lookup's steps in `*steps`.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `rows` and `found` as for
/// [`LookupMasks::new`], with the batch's rows; `offsets` must hold an
/// initialized, writable offset per row that nothing else accesses;
/// `steps` must point to a writable count; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_next_match(
    table: *const TableRef,
    offsets: *mut u32,
    rows: *const Mask,
    found: *mut Mask,
    steps: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let masks = LookupMasks::new(rows, found)?;
            let offsets = slots(offsets, masks.nrows(), "offsets")?;
            let steps = steps.as_mut().context("a null count of steps")?;
            let mut lookup = Matches::from_mask(masks.narrowed()?, offsets)?.with_steps(*steps);
            table.next_match(&mut lookup)?;
            *steps = lookup.steps();
            Ok(())
        })
    }
}

/// `tess_table_gather`: one payload word of each selected row's record.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `rows` must point
/// to a valid mask; `offsets` must hold an initialized offset per row and
/// `out` an initialized, writable word per row that nothing else
/// accesses; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_gather(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    at: usize,
    out: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let out = slots(out, nrows, "results")?;
            Ok(table.gather(MatchesView::new(rows, offsets)?, at, out)?)
        })
    }
}

/// `tess_table_gather_scattered`: as [`tess_table_gather`], prefetching
/// the records of a word of rows before reading them.
///
/// # Safety
///
/// As for [`tess_table_gather`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_gather_scattered(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    at: usize,
    out: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let out = slots(out, nrows, "results")?;
            Ok(table.gather_scattered(MatchesView::new(rows, offsets)?, at, out)?)
        })
    }
}

/// Output words [`tess_table_gather_words`] passes the kernel at a time.
const GATHER_WORDS: usize = 16;

/// `tess_table_gather_words`: payload words `first` to `first + nwords - 1`
/// of each selected row's record, word `first + n` into `out[n]`, the
/// records of a word of rows prefetched as [`tess_table_gather_scattered`]
/// does, each located once for all its words.
///
/// # Safety
///
/// As for [`tess_table_gather`], with `out` pointing to `nwords` pointers,
/// each to an initialized, writable word per row of its own that nothing
/// else accesses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_gather_words(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    first: usize,
    nwords: usize,
    out: *const *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            ensure!(nwords > 0, "no payload words to gather");
            let pointers = values(out, nwords, "outputs")?;
            // The whole range and every output first: the groups below
            // write the outputs as they go.
            let payload_words = table.config().payload_size / 8;
            ensure!(
                first
                    .checked_add(nwords)
                    .is_some_and(|end| end <= payload_words),
                "payload words {first} and {nwords} after it pass the payload's {payload_words}"
            );
            for &pointer in pointers {
                slots(pointer, nrows, "output words")?;
            }
            let mut words: [&mut [u64]; GATHER_WORDS] = Default::default();
            for (group, pointers) in pointers.chunks(GATHER_WORDS).enumerate() {
                for (slot, &pointer) in words.iter_mut().zip(pointers) {
                    *slot = slots(pointer, nrows, "output words")?;
                }
                table.gather_words(
                    MatchesView::new(rows, offsets)?,
                    first + group * GATHER_WORDS,
                    &mut words[..pointers.len()],
                )?;
            }
            Ok(())
        })
    }
}

/// `tess_table_next_in_group`: step each row to the record right after
/// its own when that one has the same keys.
///
/// # Safety
///
/// As for [`tess_table_next_match`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_next_in_group(
    table: *const TableRef,
    offsets: *mut u32,
    rows: *const Mask,
    found: *mut Mask,
    steps: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let masks = LookupMasks::new(rows, found)?;
            let offsets = slots(offsets, masks.nrows(), "offsets")?;
            let steps = steps.as_mut().context("a null count of steps")?;
            let mut lookup = Matches::from_mask(masks.narrowed()?, offsets)?.with_steps(*steps);
            table.next_in_group(&mut lookup)?;
            *steps = lookup.steps();
            Ok(())
        })
    }
}

/// `tess_table_record`: the record at an offset.
///
/// # Safety
///
/// `table` as for [`attach`] during the call and until the caller
/// is done with the pointers it receives; `record` must be null or
/// writable for its `struct_size`; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_record(
    table: *const TableRef,
    offset: u32,
    record: *mut TableRecord,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let out = output(record, "record structure")?;
            // C sets the size alone: the fields are written, never borrowed.
            ensure!(
                (&raw const (*out).struct_size).read() >= TableRecord::MIN_SIZE,
                "a record structure is smaller than its required fields"
            );
            let record = table.record(offset)?;
            (&raw mut (*out).hash).write(record.hash);
            (&raw mut (*out).null_bits).write(record.null_bits);
            (&raw mut (*out).keys).write(record.keys.as_ptr());
            (&raw mut (*out).payload).write(record.payload.as_ptr());
            (&raw mut (*out).payload_size).write(record.payload.len());
            Ok(())
        })
    }
}

/// `tess_table_find_or_insert`: give each pending row the record of its
/// keys, creating one where none exists, and add the rows that created one
/// to `inserted`.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `keys` as
/// for [`table_keys`]; `pending` and `inserted` must point to valid masks
/// that nothing else accesses, with the batch's rows; `hashes` must hold
/// a hash per row and `offsets` a writable slot per row; `status` as for
/// every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_find_or_insert(
    table: *const TableRef,
    chunk: c_int,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    pending: *mut Mask,
    offsets: *mut u32,
    inserted: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let pending = pending.as_mut().context("a null pending mask")?.mask()?;
            let mut inserted = inserted.as_mut().context("a null inserted mask")?.mask()?;
            let nrows = pending.as_view().nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let offsets = slots(offsets, nrows, "offsets")?;
            let mut batch = Batch::from_mask(hashes, &decoded, pending, offsets)?;
            table.find_or_insert(chunk, &mut batch, &mut inserted)?;
            Ok(())
        })
    }
}

/// `tess_table_find_or_insert_partitioned`: resolve each pending row to
/// the record of its keys, a new one going to its partition's chunk.
///
/// # Safety
///
/// As for [`tess_table_find_or_insert`], the caller being the one writer
/// of every partition's chunk; `partition_chunks` as for [`partitions`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_find_or_insert_partitioned(
    table: *const TableRef,
    partition_chunks: *const u32,
    npartitions: c_int,
    shift: u32,
    hashes: *const u32,
    nkeys: c_int,
    keys: *const TableKey,
    pending: *mut Mask,
    offsets: *mut u32,
    inserted: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let partitions = partitions(partition_chunks, npartitions, shift)?;
            let mut decoded = TableKeys::empty();
            table_keys(nkeys, keys, &mut decoded)?;
            let pending = pending.as_mut().context("a null pending mask")?.mask()?;
            let mut inserted = inserted.as_mut().context("a null inserted mask")?.mask()?;
            let nrows = pending.as_view().nrows();
            let hashes = values(hashes, nrows, "hashes")?;
            let offsets = slots(offsets, nrows, "offsets")?;
            let mut batch = Batch::from_mask(hashes, &decoded, pending, offsets)?;
            table.find_or_insert_partitioned(&partitions, &mut batch, &mut inserted)?;
            Ok(())
        })
    }
}

/// `tess_table_combine`: merge the groups' states of a chunk into the
/// table.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `combines` must point to
/// `naggregates` codes; `from`, `merged` and `stop` must be writable;
/// `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_combine(
    table: *const TableRef,
    source: c_int,
    from: *mut usize,
    chunk: c_int,
    naggregates: c_int,
    combines: *const c_uint,
    merged: *mut c_int,
    stop: *mut c_int,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let source = usize::try_from(source).context("a negative chunk")?;
            let chunk = usize::try_from(chunk).context("a negative chunk")?;
            let count = usize::try_from(naggregates).context("a negative aggregate count")?;
            // Any count of aggregates: the kernel checks them against the payload.
            let decoded = values(combines, count, "combines")?
                .iter()
                .map(|&code| {
                    Ok(match code {
                        1 => Combine::Count,
                        2 => Combine::Sum,
                        3 => Combine::Min,
                        4 => Combine::Max,
                        _ => bail!("unknown combine {code}"),
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()?;
            let from = from.as_mut().context("a null from")?;
            let merged = output(merged, "merged count")?;
            let stop = output(stop, "stop")?;
            let (count_merged, stopped) =
                accumulate::combine(&mut table, source, from, chunk, &decoded)?;
            let code = match stopped {
                MergeStop::Done => 0,
                MergeStop::ChunkFull => 1,
                MergeStop::IndexFull => 2,
                stopped => bail!("a merge stop the C API has no code for: {stopped:?}"),
            };
            merged.write(count_merged as c_int);
            stop.write(code);
            Ok(())
        })
    }
}

/// `tess_table_payloads`: the payload of the record of each selected
/// row, to change in place, in one call for a batch.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call and until the caller
/// is done with the pointers it receives; `rows` must point to a valid
/// mask; `offsets` must hold an initialized offset per row and
/// `payloads` a writable pointer per row; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_payloads(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    payloads: *mut *mut u8,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let payloads = slots(payloads, nrows, "payload pointers")?;
            // Raw pointers from the chunks' bases: rows of one group get the
            // same one, which C writes after the call, beside the others.
            Ok(table.payload_ptrs(offsets, &rows, payloads)?)
        })
    }
}

/// `tess_table_clear_key`: write 0 into key `key` of every record, its
/// NULL bit kept, in pieces; the count of records into `count` by the
/// call that ends the pass.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `count` and `done` must
/// be writable; `state`, `state_words` and `pending` as for [`run_pass`];
/// `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_clear_key(
    table: *const TableRef,
    key: c_int,
    count: *mut u64,
    state: *mut u64,
    state_words: usize,
    pending: *const SigAtomic,
    done: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut writer = attach_mut(table)?;
            let key = usize::try_from(key).context("a negative key")?;
            let count = output(count, "count")?;
            let mut records = None;
            run_pass(
                table,
                PassKind::ClearKey,
                state,
                state_words,
                pending,
                done,
                |pass| {
                    records = writer.clear_key_piece(key, pass)?;
                    Ok(records.is_some())
                },
            )?;
            if let Some(records) = records {
                count.write(records);
            }
            Ok(())
        })
    }
}

/// `tess_table_scan`: the next records in insertion order.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `cursor` and
/// `count` must be null or writable; `offsets` must hold `capacity`
/// writable slots; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_scan(
    table: *const TableRef,
    cursor: *mut u64,
    offsets: *mut u32,
    capacity: c_int,
    count: *mut c_int,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach_mut(table)?;
            let raw = cursor.as_mut().context("a null cursor")?;
            let mut cursor = if *raw == 0 {
                Cursor::start()
            } else {
                Cursor::from_raw(*raw)
            };
            let capacity = usize::try_from(capacity).context("a negative capacity")?;
            // A walk of no records would end with a count of 0, which means
            // the walk is over.
            ensure!(capacity > 0, "a walk visits at least one record a call");
            let out = slots(offsets, capacity, "offsets")?;
            let count = output(count, "count")?;
            let visited = table.scan(&mut cursor, out)?;
            *raw = cursor.raw();
            count.write(visited as c_int);
            Ok(())
        })
    }
}

/// A join's marks in C memory: a pointer to each chunk's words, set by
/// one process, or, in shared memory, by every participant.
struct RawMarks {
    chunks: *const *mut u64,
    shared: bool,
}

impl RawMarks {
    /// The word `word` of chunk `chunk`.
    ///
    /// # Safety
    ///
    /// As for [`Marks::set`], with the caller's contract of the entry
    /// points: `chunks` holds an entry per chunk of the table, each
    /// pointing to [`mark_words`] of the chunk's length at least.
    unsafe fn at(&self, chunk: usize, word: usize) -> *mut u64 {
        // SAFETY: the caller's contract.
        unsafe { (*self.chunks.add(chunk)).add(word) }
    }
}

// A shared word is only accessed atomically, by every participant at once.
impl Marks for RawMarks {
    fn set(&self, chunk: usize, word: usize, bit: u64) {
        // SAFETY: the crate calls this for a chunk of the table and a word
        // below its marks, and `tess_table_mark`'s caller sized the runs
        // of words so.
        unsafe {
            let at = self.at(chunk, word);
            if self.shared {
                // Other participants set bits of the same words.
                let word = AtomicU64::from_ptr(at);
                if word.load(Ordering::Relaxed) & bit == 0 {
                    word.fetch_or(bit, Ordering::AcqRel);
                }
            } else {
                *at |= bit;
            }
        }
    }

    fn word(&self, chunk: usize, word: usize) -> u64 {
        // SAFETY: as in `set`.
        unsafe {
            let at = self.at(chunk, word);
            if self.shared {
                AtomicU64::from_ptr(at).load(Ordering::Acquire)
            } else {
                *at
            }
        }
    }
}

/// The chunks of `table` for its marks, whose records are of
/// `record_size` bytes: the table's own size when it has an index.
///
/// # Safety
///
/// As for [`chunks_of`], and the index, when there is one, as for
/// [`Table::attach`].
unsafe fn marked_chunks<'a>(table: *const TableRef, record_size: usize) -> Result<Chunks<'a>> {
    // SAFETY: the caller's contract.
    unsafe {
        let (table, chunks) = chunks_of(table)?;
        if !table.index.is_null() {
            let table = Table::attach(table.index, table.index_len, chunks)?;
            if table.record_size() != record_size {
                return Err(other_record_size(record_size, table.record_size()));
            }
        }
        Ok(chunks)
    }
}

/// A record size other than the table's, a cold path out of line.
#[cold]
#[inline(never)]
fn other_record_size(given: usize, table: usize) -> anyhow::Error {
    anyhow::anyhow!("records of {given} bytes in a table of records of {table}")
}

/// `tess_table_mark_words`: the words of marks of a chunk of `chunk_len`
/// bytes and records of `record_size`.
///
/// # Safety
///
/// `words` must be writable; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_mark_words(
    chunk_len: usize,
    record_size: usize,
    words: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let words = output(words, "count of words")?;
            words.write(mark_words(chunk_len, record_size)?);
            Ok(())
        })
    }
}

/// `tess_table_mark`: set the mark of the record at `refs[row]` for each
/// selected row, by the lengths of the table's chunks; a table with an
/// index must have records of `record_size` bytes.
///
/// # Safety
///
/// `table` as for [`marked_chunks`] during the call; `refs` must hold an
/// initialized reference per row of `rows`, a valid mask; `marks` must
/// hold an entry per chunk of the table, each pointing to
/// [`mark_words`] of the chunk's length at least, written by nothing else
/// during the call, or, when `shared`, accessed only atomically; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_mark(
    table: *const TableRef,
    record_size: usize,
    refs: *const u32,
    rows: *const Mask,
    marks: *const *mut u64,
    shared: bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let chunks = marked_chunks(table, record_size)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let refs = values(refs, rows.nrows(), "references")?;
            ensure!(!marks.is_null(), "null marks");
            mark(
                chunks.lens(),
                record_size,
                refs,
                &rows,
                &RawMarks {
                    chunks: marks,
                    shared,
                },
            )?;
            Ok(())
        })
    }
}

/// `tess_table_next_unmarked`: the next records without a mark, as
/// [`tess_table_scan`] visits the records, read from the table's chunks; a
/// table with an index must have records of `record_size` bytes.
///
/// # Safety
///
/// `table` as for [`marked_chunks`] during the call, nothing appending to its
/// chunks; `marks` null or as for
/// [`tess_table_mark`], set by nothing during the call; `cursor` and
/// `count` writable; `refs` must hold `capacity` writable slots; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_next_unmarked(
    table: *const TableRef,
    record_size: usize,
    marks: *const *mut u64,
    shared: bool,
    cursor: *mut u64,
    refs: *mut u32,
    capacity: c_int,
    count: *mut c_int,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let chunks = marked_chunks(table, record_size)?;
            let raw = cursor.as_mut().context("a null cursor")?;
            let mut cursor = if *raw == 0 {
                Cursor::start()
            } else {
                Cursor::from_raw(*raw)
            };
            let capacity = usize::try_from(capacity).context("a negative capacity")?;
            // A walk of no records would end with a count of 0, which means
            // the walk is over.
            ensure!(capacity > 0, "a walk visits at least one record a call");
            let out = slots(refs, capacity, "references")?;
            let marks = (!marks.is_null()).then_some(RawMarks {
                chunks: marks,
                shared,
            });
            let count = output(count, "count")?;
            let visited = scan_unmarked(&chunks, record_size, &mut cursor, marks.as_ref(), out)?;
            *raw = cursor.raw();
            count.write(visited as c_int);
            Ok(())
        })
    }
}

/// `tess_table_regrow`: move the table to a new index of `len` bytes at
/// `index`, for `capacity` records, over the same chunks, in pieces; once
/// the call that ends the pass returns, the old index is no longer the
/// table's.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call, over the old index until
/// the pass is done; `index` must be aligned to 8 and valid for reads and
/// writes of `len` bytes that nothing else uses, the same with the same
/// `len` and `capacity` for every call of a pass; `state`, `state_words`,
/// `pending` and `done` as for [`run_pass`]; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_regrow(
    table: *const TableRef,
    index: *mut u8,
    len: usize,
    capacity: u64,
    state: *mut u64,
    state_words: usize,
    pending: *const SigAtomic,
    done: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut writer = attach_mut(table)?;
            run_pass(
                table,
                PassKind::Regrow,
                state,
                state_words,
                pending,
                done,
                |pass| writer.regrow_piece(index, len, capacity, pass),
            )
        })
    }
}

/// `TessTableAccumulate`: how `tess_table_accumulate` updates a state.
const ACCUMULATE_COUNT_ROWS: c_uint = 1;
const ACCUMULATE_COUNT: c_uint = 2;
const ACCUMULATE_SUM_INT4: c_uint = 3;
const ACCUMULATE_MIN_INT4: c_uint = 4;
const ACCUMULATE_MAX_INT4: c_uint = 5;
const ACCUMULATE_MIN_INT8: c_uint = 6;
const ACCUMULATE_MAX_INT8: c_uint = 7;
const ACCUMULATE_SUM_INT8: c_uint = 8;

/// `tess_table_accumulate`: fold each selected row into the aggregate
/// state of its record's payload.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `rows` must
/// point to a valid mask; `offsets` must hold an initialized offset per
/// row; `column` is ignored for `count(*)` and otherwise must satisfy
/// [`DatumColumn::ints`]'s contract with `prepared` as its readiness;
/// `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_accumulate(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    op: c_uint,
    column: *const DatumColumn,
    prepared: *const Mask,
    value_at: usize,
    flags_at: usize,
    flag_bit: c_uint,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let offsets = values(offsets, rows.nrows(), "offsets")?;
            let slot = Slot {
                value_at,
                flags_at,
                flag_bit,
            };
            match op {
                ACCUMULATE_COUNT_ROWS => {
                    accumulate::count_rows(&mut table, offsets, &rows, value_at)
                }
                ACCUMULATE_COUNT => {
                    let column = reader::<()>(column, prepared)?;
                    accumulate::count_values(&mut table, offsets, &rows, &column, value_at)
                }
                ACCUMULATE_SUM_INT4 | ACCUMULATE_MIN_INT4 | ACCUMULATE_MAX_INT4 => {
                    let column = reader::<i32>(column, prepared)?;
                    let fold = match op {
                        ACCUMULATE_SUM_INT4 => Fold::Sum,
                        ACCUMULATE_MIN_INT4 => Fold::Min,
                        _ => Fold::Max,
                    };
                    accumulate::fold(&mut table, offsets, &rows, &column, fold, slot)
                }
                ACCUMULATE_MIN_INT8 | ACCUMULATE_MAX_INT8 | ACCUMULATE_SUM_INT8 => {
                    let column = reader::<i64>(column, prepared)?;
                    let fold = match op {
                        ACCUMULATE_MIN_INT8 => Fold::Min,
                        ACCUMULATE_MAX_INT8 => Fold::Max,
                        _ => Fold::Sum,
                    };
                    accumulate::fold(&mut table, offsets, &rows, &column, fold, slot)
                }
                other => bail!("unknown accumulation {other}"),
            }
        })
    }
}

/// `TessTableSumInput`: the values `tess_table_accumulate_sums` reads.
pub(super) const SUM_NUMERIC: c_uint = 0;
pub(super) const SUM_INT4: c_uint = 1;
pub(super) const SUM_INT8: c_uint = 2;
pub(super) const SUM_STATE: c_uint = 3;
const SUM_PAIR: c_uint = 4;

/// `TessTableSumArg`: a sum of `tess_table_accumulate_sums`.
#[repr(C)]
#[derive(Debug)]
pub struct TableSumArg {
    /// A `TessTableSumInput`.
    pub kind: c_uint,
    /// Its column.
    pub column: *const DatumColumn,
    /// Its state's first byte in the payload.
    pub value_at: usize,
    /// The rows the state does not take.
    pub rest: *mut Mask,
}

/// `tess_table_accumulate_sums`: fold each selected row into the sum or
/// average states of its record's payload, the rows a state does not take
/// into its sum's rest; or, when every sum's input is a partial state,
/// merge each selected row's states into them, the states the table does
/// not merge into their sums' rests.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `rows` must point to a
/// valid mask; `offsets` must hold an initialized offset per row; `sums`
/// must point to `nsums` sums, each with a valid `TessDatumColumn` of the
/// rows' count whose selected rows have initialized flags and, when not
/// NULL, values of the kind (numeric Datums read in place, or its
/// decimals, integer words, or varlena Datums of partial states), and a
/// valid rest mask that nothing else accesses; `status` as for every
/// entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_accumulate_sums(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    nsums: c_int,
    sums: *const TableSumArg,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let nsums = usize::try_from(nsums).context("a negative sum count")?;
            ensure!(nsums <= MAX_SUMS, "{nsums} sums in a call, past {MAX_SUMS}");
            let args = values(sums, nsums, "sums")?;
            let mut inputs = [SumInput::Numeric; MAX_SUMS];
            for (arg, input) in args.iter().zip(inputs.iter_mut()) {
                *input = match arg.kind {
                    SUM_NUMERIC => SumInput::Numeric,
                    SUM_INT4 => SumInput::Int4,
                    SUM_INT8 => SumInput::Int8,
                    SUM_STATE => SumInput::State,
                    SUM_PAIR => SumInput::Pair,
                    other => bail!("unknown sum input {other}"),
                };
            }
            let inputs = &inputs[..nsums];
            if inputs
                .iter()
                .any(|input| matches!(input, SumInput::State | SumInput::Pair))
            {
                let mut columns = [const { MaybeUninit::<PartialColumn<'_>>::uninit() }; MAX_SUMS];
                for ((arg, &input), column) in args.iter().zip(inputs).zip(columns.iter_mut()) {
                    column.write(PartialColumn::new(input, arg.column, nrows)?);
                }
                // SAFETY: the loop above initialized the first `nsums`
                // columns; a column that failed returned before this.
                let columns = &*(&raw const columns[..nsums] as *const [PartialColumn<'_>]);
                let mut slots =
                    [const { MaybeUninit::<SumSlot<'_, PartialColumn<'_>>>::uninit() }; MAX_SUMS];
                for ((arg, column), slot) in args.iter().zip(columns).zip(slots.iter_mut()) {
                    slot.write(SumSlot {
                        terms: column,
                        at: arg.value_at,
                        rest: arg.rest.as_mut().context("a null rest mask")?.mask()?,
                    });
                }
                // SAFETY: as above, and the slots own nothing to drop.
                let slots =
                    &mut *(&raw mut slots[..nsums] as *mut [SumSlot<'_, PartialColumn<'_>>]);
                return accumulate::sum_partials(&mut table, offsets, &rows, slots);
            }
            // Only the sums given are set, as in the partitioned appends.
            let mut columns = [const { MaybeUninit::<SumColumn<'_>>::uninit() }; MAX_SUMS];
            for ((arg, &input), column) in args.iter().zip(inputs).zip(columns.iter_mut()) {
                column.write(SumColumn::new(input, arg.column, nrows)?);
            }
            // SAFETY: the loop above initialized the first `nsums` columns.
            let columns = &*(&raw const columns[..nsums] as *const [SumColumn<'_>]);
            let mut slots =
                [const { MaybeUninit::<SumSlot<'_, SumColumn<'_>>>::uninit() }; MAX_SUMS];
            for ((arg, column), slot) in args.iter().zip(columns).zip(slots.iter_mut()) {
                slot.write(SumSlot {
                    terms: column,
                    at: arg.value_at,
                    rest: arg.rest.as_mut().context("a null rest mask")?.mask()?,
                });
            }
            // SAFETY: as above, and the slots own nothing to drop.
            let slots = &mut *(&raw mut slots[..nsums] as *mut [SumSlot<'_, SumColumn<'_>>]);
            accumulate::sum_terms(&mut table, offsets, &rows, slots)
        })
    }
}

/// `tess_table_accumulate_extremes`: offer each selected row's numeric to
/// the `min` (or `max`) state of its record's payload at `value_at`, in
/// the rows' order ([`ExtremeSlot`]): the rows the state does not decide,
/// and its group's later rows of the batch, go to `rest`.
///
/// # Safety
///
/// `table` as for [`attach_mut`] during the call; `offsets` must hold an
/// initialized offset per row of `rows`, a valid mask; `column` must be a
/// valid numeric column of the rows' count (see the decimal module), and
/// `rest` a valid mask that nothing else accesses; `status` as for every
/// entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_accumulate_extremes(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    column: *const DatumColumn,
    value_at: usize,
    max: bool,
    rest: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let mut table = attach_mut(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let terms = SumColumn::new(SumInput::Numeric, column, nrows)?;
            accumulate::extremes(
                &mut table,
                offsets,
                &rows,
                &mut ExtremeSlot {
                    terms: &terms,
                    at: value_at,
                    max,
                    rest: rest.as_mut().context("a null rest mask")?.mask()?,
                },
            )
        })
    }
}

/// `tess_table_gather_key`: one key of each selected row's record, as its
/// Datum and NULL flag.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `rows` must point
/// to a valid mask; `offsets` must hold an initialized offset per row,
/// `values` a writable Datum and `isnull` a writable flag per row that
/// nothing else accesses; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_gather_key(
    table: *const TableRef,
    offsets: *const u32,
    rows: *const Mask,
    key: c_int,
    values_out: *mut u64,
    isnull: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let table = attach(table)?;
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let nrows = rows.nrows();
            let offsets = values(offsets, nrows, "offsets")?;
            let out = slots(values_out, nrows, "results")?;
            let nulls = slots(isnull, nrows, "NULL flags")?;
            let key = usize::try_from(key).context("a negative key")?;
            Ok(table.gather_key(MatchesView::new(rows, offsets)?, key, out, nulls)?)
        })
    }
}

/// `tess_table_bloom_words`: the words of a Bloom filter for a table of
/// `records` records.
///
/// # Safety
///
/// `nwords` must point to a writable size; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_bloom_words(
    records: u64,
    nwords: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let out = output(nwords, "result")?;
            out.write(tessera_kernels::table::bloom::words_for(records)?);
            Ok(())
        })
    }
}

/// `tess_table_bloom_words_within`: the words of a Bloom filter for a
/// table of `records` records within an eighth of `limit` bytes.
///
/// # Safety
///
/// `nwords` must point to a writable size; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_bloom_words_within(
    records: u64,
    limit: usize,
    nwords: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let out = output(nwords, "result")?;
            out.write(tessera_kernels::table::bloom::words_within(records, limit)?);
            Ok(())
        })
    }
}

/// `tess_table_bloom`: fill a Bloom filter with the table's records, in
/// pieces.
///
/// # Safety
///
/// `table` as for [`attach`] during the call, with no insertion
/// running; `words` must point to `nwords` writable words that nothing
/// else accesses, the same for every call of a pass; `state`,
/// `state_words`, `pending` and `done` as for [`run_pass`]; `status` as
/// for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_bloom(
    table: *const TableRef,
    words: *mut u64,
    nwords: usize,
    state: *mut u64,
    state_words: usize,
    pending: *const SigAtomic,
    done: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let reader = attach(table)?;
            let words = slots(words, nwords, "filter words")?;
            run_pass(
                table,
                PassKind::Bloom,
                state,
                state_words,
                pending,
                done,
                |pass| reader.bloom_piece(words, pass),
            )
        })
    }
}

/// `tess_bloom_add`: set the bits of the hashes of a batch's rows.
///
/// # Safety
///
/// `words` must point to `nwords` writable words that nothing else
/// accesses; `rows` to a valid mask; `hashes` to a hash per row; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_add(
    words: *mut u64,
    nwords: usize,
    hashes: *const u32,
    rows: *const Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let words = slots(words, nwords, "filter words")?;
            let hashes = values(hashes, rows.nrows(), "hashes")?;
            Ok(tessera_kernels::table::bloom::add(words, hashes, &rows)?)
        })
    }
}

/// `tess_bloom_probe`: the rows of a batch whose hash the filter lets
/// through.
///
/// # Safety
///
/// `words` must point to `nwords` initialized words; `rows` and `found`
/// as for [`LookupMasks::new`], of the same row count; `hashes` to a hash
/// per row; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_probe(
    words: *const u64,
    nwords: usize,
    hashes: *const u32,
    rows: *const Mask,
    found: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let masks = LookupMasks::new(rows, found)?;
            let words = values(words, nwords, "filter words")?;
            let hashes = values(hashes, masks.nrows(), "hashes")?;
            // A probe of no rows checks the filter, before `found` changes.
            tessera_kernels::table::bloom::probe(words, &[], &mut RowMask::try_new(0, &mut [])?)?;
            tessera_kernels::table::bloom::probe(words, hashes, &mut masks.narrowed()?)?;
            Ok(())
        })
    }
}

/// `tess_counts_counters_bytes`: the bytes of a filter of counters within
/// `limit` bytes, one block of 64 at least.
///
/// # Safety
///
/// `bytes` must point to a writable size; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_counters_bytes(
    limit: usize,
    bytes: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let out = output(bytes, "result")?;
            out.write(tessera_kernels::table::counts::counters_within(limit));
            Ok(())
        })
    }
}

/// `tess_counts_twice_words`: the words of a filter of keys met twice for
/// `keys` keys within `limit` bytes, one unit of 16 words at least.
///
/// # Safety
///
/// `nwords` must point to a writable size; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_twice_words(
    keys: u64,
    limit: usize,
    nwords: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let out = output(nwords, "result")?;
            out.write(tessera_kernels::table::counts::twice_within(keys, limit));
            Ok(())
        })
    }
}

/// `tess_counts_add_counters`: raise the counters of the hashes of a
/// batch's rows.
///
/// # Safety
///
/// `counters` must point to `nbytes` writable bytes that nothing else
/// accesses; `rows` to a valid mask; `hashes` to a hash per row; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_add_counters(
    counters: *mut u8,
    nbytes: usize,
    hashes: *const u64,
    rows: *const Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let counters = slots(counters, nbytes, "filter counters")?;
            let hashes = values(hashes, rows.nrows(), "hashes")?;
            Ok(tessera_kernels::table::counts::add_counters(
                counters, hashes, &rows,
            )?)
        })
    }
}

/// `tess_counts_add_twice`: add the hashes of a batch's rows to a filter of
/// keys met twice.
///
/// # Safety
///
/// `words` must point to `nwords` writable words that nothing else
/// accesses; `rows` to a valid mask; `hashes` to a hash per row; `status`
/// as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_add_twice(
    words: *mut u64,
    nwords: usize,
    hashes: *const u64,
    rows: *const Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let rows = rows.as_ref().context("a null row mask")?.view()?;
            let words = slots(words, nwords, "filter words")?;
            let hashes = values(hashes, rows.nrows(), "hashes")?;
            Ok(tessera_kernels::table::counts::add_twice(
                words, hashes, &rows,
            )?)
        })
    }
}

/// `tess_counts_probe_counters`: the rows of a batch whose estimate among
/// the counters reaches `floor`.
///
/// # Safety
///
/// `counters` must point to `nbytes` initialized bytes; `rows` and
/// `found` as for [`LookupMasks::new`], of the same row count; `hashes`
/// to a hash per row; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_probe_counters(
    counters: *const u8,
    nbytes: usize,
    hashes: *const u64,
    floor: u32,
    rows: *const Mask,
    found: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let masks = LookupMasks::new(rows, found)?;
            let counters = values(counters, nbytes, "filter counters")?;
            let hashes = values(hashes, masks.nrows(), "hashes")?;
            // A probe of no rows checks the filter, before `found` changes.
            let mut none = RowMask::try_new(0, &mut [])?;
            tessera_kernels::table::counts::probe_counters(counters, &[], floor, &mut none)?;
            tessera_kernels::table::counts::probe_counters(
                counters,
                hashes,
                floor,
                &mut masks.narrowed()?,
            )?;
            Ok(())
        })
    }
}

/// `tess_counts_probe_twice`: the rows of a batch whose estimate among the
/// keys met twice reaches `floor`.
///
/// # Safety
///
/// `words` must point to `nwords` initialized words; `rows` and `found`
/// as for [`LookupMasks::new`], of the same row count; `hashes` to a hash
/// per row; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_counts_probe_twice(
    words: *const u64,
    nwords: usize,
    hashes: *const u64,
    floor: u32,
    rows: *const Mask,
    found: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let masks = LookupMasks::new(rows, found)?;
            let words = values(words, nwords, "filter words")?;
            let hashes = values(hashes, masks.nrows(), "hashes")?;
            // A probe of no rows checks the filter, before `found` changes.
            let mut none = RowMask::try_new(0, &mut [])?;
            tessera_kernels::table::counts::probe_twice(words, &[], floor, &mut none)?;
            tessera_kernels::table::counts::probe_twice(
                words,
                hashes,
                floor,
                &mut masks.narrowed()?,
            )?;
            Ok(())
        })
    }
}

/// `tess_bloom_shared_words`: the words of a shared Bloom filter, its
/// state word included, for a table of `records` records.
///
/// # Safety
///
/// `nwords` must point to a writable size; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_shared_words(
    records: u64,
    nwords: *mut usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let out = output(nwords, "result")?;
            out.write(tessera_kernels::table::bloom::shared_words_for(records)?);
            Ok(())
        })
    }
}

/// Attach to a shared filter for the length of a call.
///
/// # Safety
///
/// `words` as for [`SharedFilter::attach`] during the call.
unsafe fn shared_filter<'a>(words: *mut u64, nwords: usize) -> Result<SharedFilter<'a>> {
    // SAFETY: the caller's contract.
    unsafe { Ok(SharedFilter::attach(words, nwords)?) }
}

/// `tess_bloom_shared_init`: clear a shared filter before any participant
/// uses it.
///
/// # Safety
///
/// `words` must point to `nwords` words aligned to 8 that only shared
/// filters access and no other participant uses yet; `status` as for
/// every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_shared_init(
    words: *mut u64,
    nwords: usize,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            shared_filter(words, nwords).map(|filter| filter.init())
        })
    }
}

/// `tess_table_try_build_bloom`: build a shared filter of the table's
/// records, in pieces, unless another participant has claimed it; whether
/// this one built it into `built` by the call that ends the pass.
///
/// # Safety
///
/// `table` as for [`attach`] during the call, with no insertion
/// running; `words` as for [`tess_bloom_shared_init`], other participants
/// using it too, the same for every call of a pass; `built` must point to
/// a writable flag; `state`, `state_words`, `pending` and `done` as for
/// [`run_pass`]; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_try_build_bloom(
    table: *const TableRef,
    words: *mut u64,
    nwords: usize,
    built: *mut bool,
    state: *mut u64,
    state_words: usize,
    pending: *const SigAtomic,
    done: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let reader = attach(table)?;
            let filter = shared_filter(words, nwords)?;
            let built = output(built, "result")?;
            let mut outcome = None;
            run_pass(
                table,
                PassKind::SharedBloom,
                state,
                state_words,
                pending,
                done,
                |pass| {
                    outcome = reader.try_build_bloom_piece(&filter, pass)?;
                    Ok(outcome.is_some())
                },
            )?;
            if let Some(outcome) = outcome {
                built.write(outcome);
            }
            Ok(())
        })
    }
}

/// `tess_bloom_shared_ready`: whether a shared filter is built.
///
/// # Safety
///
/// `words` as for [`tess_table_try_build_bloom`]; `ready` must point to a
/// writable flag; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_shared_ready(
    words: *mut u64,
    nwords: usize,
    ready: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let filter = shared_filter(words, nwords)?;
            output(ready, "result")?.write(filter.ready());
            Ok(())
        })
    }
}

/// `tess_bloom_shared_probe`: [`tess_bloom_probe`] against a shared filter,
/// which must be ready.
///
/// # Safety
///
/// `words` as for [`tess_table_try_build_bloom`]; `rows`, `found` and
/// `hashes` as for [`tess_bloom_probe`]; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_bloom_shared_probe(
    words: *mut u64,
    nwords: usize,
    hashes: *const u32,
    rows: *const Mask,
    found: *mut Mask,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let filter = shared_filter(words, nwords)?;
            let masks = LookupMasks::new(rows, found)?;
            let hashes = values(hashes, masks.nrows(), "hashes")?;
            // A probe of no rows checks the filter, before `found` changes.
            tessera_kernels::table::bloom::probe_shared(
                &filter,
                &[],
                &mut RowMask::try_new(0, &mut [])?,
            )?;
            tessera_kernels::table::bloom::probe_shared(&filter, hashes, &mut masks.narrowed()?)?;
            Ok(())
        })
    }
}

/// Attach to a build's counters for the length of a call; null or
/// misaligned counters are refused.
///
/// # Safety
///
/// `counters` is null, misaligned, or aligned to 8 and valid for reads
/// and writes of `TESS_BUILD_COUNTER_WORDS` words for `'a`, which are
/// reached only through build counters, here or in other processes
/// mapping them.
unsafe fn build_counters<'a>(counters: *mut u64) -> Result<SharedCounters<'a>> {
    check_aligned(counters, "build counters")?;
    // SAFETY: the caller's contract; an `AtomicU64` has the size and
    // alignment of a `u64`, and the array of the words their layout.
    let words = unsafe { &*counters.cast::<[AtomicU64; COUNTER_WORDS]>() };
    Ok(SharedCounters::new(words))
}

/// Attach to a table's stop word for the length of a call; a null or
/// misaligned word is refused.
///
/// # Safety
///
/// `word` is null, misaligned, or aligned to 8 and valid for reads and
/// writes for `'a`, cleared before any participant attached to the
/// table, and reached only through stop words, here or in other
/// processes.
pub(super) unsafe fn stop_word<'a>(word: *mut u64) -> Result<StopWord<'a>> {
    check_aligned(word, "a stop word")?;
    // SAFETY: the caller's contract; an `AtomicU64` has the size and
    // alignment of a `u64`.
    Ok(StopWord::new(unsafe { &*word.cast::<AtomicU64>() }))
}

/// `tess_build_counters_init`: clear a shared build's counters before any
/// participant attaches.
///
/// # Safety
///
/// `counters` must point to `TESS_BUILD_COUNTER_WORDS` words aligned to 8
/// that only build counters access; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_counters_init(counters: *mut u64, status: *mut Status) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            build_counters(counters).map(|counters| counters.init())
        })
    }
}

/// `tess_build_report`: add the records a participant appended and the
/// payload words it saw a NULL in.
///
/// # Safety
///
/// As [`tess_build_counters_init`], other participants using them too.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_report(
    counters: *mut u64,
    records: u64,
    null_columns: u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            Ok(build_counters(counters)?.report(records, null_columns)?)
        })
    }
}

/// `tess_build_take_chunk`: the number of a new chunk of a shared build.
///
/// # Safety
///
/// As [`tess_build_report`]; `number` must point to a writable word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_take_chunk(
    counters: *mut u64,
    number: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let counters = build_counters(counters)?;
            let number = output(number, "result")?;
            number.write(counters.take_chunk()?);
            Ok(())
        })
    }
}

/// `tess_build_add_duplicates`: add the duplicates a participant's links
/// found, before it arrives at the barrier after linking.
///
/// # Safety
///
/// As [`tess_build_report`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_add_duplicates(
    counters: *mut u64,
    duplicates: u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            Ok(build_counters(counters)?.add_duplicates(duplicates)?)
        })
    }
}

/// `tess_build_totals`: the records every participant appended, the
/// payload words with a NULL, the chunks numbered and, once linking is
/// over, the duplicates the links found.
///
/// # Safety
///
/// As [`tess_build_report`]; `records`, `null_columns` and `chunks` must
/// point to writable words, `duplicates` be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_totals(
    counters: *mut u64,
    records: *mut u64,
    null_columns: *mut u64,
    chunks: *mut u64,
    duplicates: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let counters = build_counters(counters)?;
            let records = output(records, "result")?;
            let null_columns = output(null_columns, "result")?;
            let chunks = output(chunks, "result")?;
            let duplicates = if duplicates.is_null() {
                None
            } else {
                Some(output(duplicates, "result")?)
            };
            records.write(counters.total_records());
            null_columns.write(counters.nulls());
            chunks.write(counters.total_chunks());
            if let Some(duplicates) = duplicates {
                duplicates.write(counters.total_duplicates());
            }
            Ok(())
        })
    }
}

/// `tess_build_step`: a participant's next action, after the previous one
/// is done, given what its barrier operation returned.
///
/// # Safety
///
/// `participant` must point to a participant this process alone uses,
/// zeroed before its first step; `counters` as for [`tess_build_report`];
/// `action` must point to a writable code; `status` as for every entry
/// point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_step(
    participant: *mut Participant,
    counters: *mut u64,
    reply: u32,
    action: *mut u32,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let participant = participant.as_mut().context("a null participant")?;
            let counters = build_counters(counters)?;
            let action = output(action, "action")?;
            action.write(participant.step(&counters, reply)? as u32);
            Ok(())
        })
    }
}

/// `tess_build_stop`: before a participant of a build or of a round
/// leaves while it probes, its share of the outer side not done, mark
/// `stopped`, the word that table's participants share.
///
/// # Safety
///
/// `participant` must point to a participant this process alone uses;
/// `stopped` to a word as for [`stop_word`]; `status` as for every
/// entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_stop(
    participant: *const Participant,
    stopped: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let participant = participant.as_ref().context("a null participant")?;
            let word = stop_word(stopped)?;
            participant.stop(&word);
            Ok(())
        })
    }
}

/// `tess_build_stopped`: whether a participant of the table left while it
/// probed, read once this one has left.
///
/// # Safety
///
/// `stopped` as for [`tess_build_stop`]; `any` must point to a writable
/// flag; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_build_stopped(
    stopped: *mut u64,
    any: *mut bool,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            let any = output(any, "result")?;
            any.write(stop_word(stopped)?.stopped());
            Ok(())
        })
    }
}

/// `tess_table_fingerprint`: the fingerprint of the table's record layout.
///
/// # Safety
///
/// `table` as for [`attach`] during the call; `fingerprint` must point to
/// a writable word; `status` as for every entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tess_table_fingerprint(
    table: *const TableRef,
    fingerprint: *mut u64,
    status: *mut Status,
) -> Code {
    // SAFETY: the caller's contract.
    unsafe {
        guard(status, || {
            output(fingerprint, "fingerprint")?.write(attach(table)?.fingerprint());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{TableKey, TableRecord, TableStats};

    #[test]
    fn a_participant_is_three_words_of_four_bytes() {
        assert_eq!(size_of::<tessera_kernels::phases::Participant>(), 12);
        assert_eq!(align_of::<tessera_kernels::phases::Participant>(), 4);
    }

    #[test]
    fn layouts_match_the_header() {
        assert_eq!(size_of::<TableKey>(), 24);
        assert_eq!(std::mem::offset_of!(TableKey, prepared), 16);
        assert_eq!(size_of::<TableStats>(), 40);
        assert_eq!(TableStats::MIN_SIZE, 40);
        assert_eq!(size_of::<TableRecord>(), 40);
        assert_eq!(TableRecord::MIN_SIZE, 40);
        assert_eq!(std::mem::offset_of!(TableRecord, payload), 24);
    }
}
