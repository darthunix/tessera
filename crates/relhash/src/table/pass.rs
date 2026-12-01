//! The passes over a whole table in pieces: the cursor that keeps a
//! pass's place between two pieces, its check, and the pieces that every
//! pass shares, the check of the chunks' headers and the walk over the
//! records.
#![forbid(unsafe_code)]

use crate::error::{Error, Result, Rule, ensure};

use super::header::{CHUNK_HEADER, KEY_SLOT, MAX_CHUNK_LEN, Place, RECORD_HEADER};
use super::record::{Access, records_within};
use super::region::Region;
use super::writer::Cursor;

/// The chunks whose headers one piece of a pass's check reads, as
/// [`TableMut::scan`](super::TableMut::scan) checks the chunk it starts
/// on: a few loads each.
pub const PASS_CHUNKS: usize = 4096;

/// The most records one piece of a pass visits, all of one chunk. Each
/// record of a regrowth or of a filter touches a bucket or a word far
/// apart from the last, so this count, not the chunk, bounds a piece.
pub const PASS_RECORDS: usize = 4096;

/// The most records one chunk can hold: a chunk of the most bytes, of
/// records of one key and no payload.
const CHUNK_RECORDS: usize = (MAX_CHUNK_LEN - CHUNK_HEADER) / (RECORD_HEADER + KEY_SLOT);

/// The bounds of a piece: the chunks of a piece of the check, and the
/// records of a piece of the walk. The proofs take smaller ones, so that
/// their small tables are walked in several pieces.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sizes {
    pub(super) chunks: usize,
    pub(super) records: usize,
}

/// The bounds of a piece of the crate's passes.
pub(super) const SIZES: Sizes = Sizes {
    chunks: PASS_CHUNKS,
    records: PASS_RECORDS,
};

/// The phase of a pass, as its cursor keeps it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum Phase {
    /// The chunks' headers, before any change.
    Check = 0,
    /// The new index or the filter, cleared in one go.
    Zero = 1,
    /// The records, chunk by chunk.
    Records = 2,
    /// The work is done.
    Done = 3,
    /// The claim of a shared filter, which another participant may win.
    Claim = 4,
    /// The publication of a shared filter, once every record is in.
    Publish = 5,
    /// The work is done by another participant, which won the claim.
    Lost = 6,
}

impl Phase {
    // A match, not a search of an array, whose loop of seven would set
    // the bound of every loop of a Kani proof of a piece, the walk's
    // among them, past the two records the walk needs there.
    fn of(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Check),
            1 => Some(Self::Zero),
            2 => Some(Self::Records),
            3 => Some(Self::Done),
            4 => Some(Self::Claim),
            5 => Some(Self::Publish),
            6 => Some(Self::Lost),
            _ => None,
        }
    }

    /// Whether the phase ends a pass.
    fn ends(self) -> bool {
        matches!(self, Self::Done | Self::Lost)
    }
}

/// The phases of a clearing of a key.
pub(super) const CLEAR_KEY: &[Phase] = &[Phase::Check, Phase::Records];

/// The phases of a regrowth.
pub(super) const REGROW: &[Phase] = &[Phase::Check, Phase::Zero, Phase::Records];

/// The phases of the filling of a join's filter.
pub(super) const BLOOM: &[Phase] = &[Phase::Check, Phase::Zero, Phase::Records];

/// The phases of the build of a shared filter.
/// A participant that loses the claim ends its pass lost.
pub(super) const SHARED: &[Phase] = &[
    Phase::Check,
    Phase::Claim,
    Phase::Records,
    Phase::Publish,
    Phase::Lost,
];

/// Where a pass over a whole table stands between two of its pieces: its
/// phase, its place, a chunk and a byte of it, and the records it visited.
///
/// A pass in pieces, [`TableMut::clear_key_piece`],
/// [`TableMut::regrow_piece`], [`Table::bloom_piece`] or
/// [`Table::try_build_bloom_piece`], does one piece a call and keeps its
/// place here. Its phases come in this order, each pass taking those it
/// needs:
///
/// 1. the check of every chunk's header, [`PASS_CHUNKS`] chunks a piece,
///    before the pass changes anything: a wrong chunk fails the pass
///    there, with the table as it was;
/// 2. the clearing of a new index or of a filter, in one piece; or the
///    claim of a shared filter, which a participant that loses it ends
///    its pass with;
/// 3. the records, at most [`PASS_RECORDS`] of one chunk a piece, in the
///    order they were appended; a chunk with no records is a piece of its
///    own;
/// 4. the publication of a shared filter, in one piece.
///
/// The caller starts a pass with [`Pass::start`], or with two words of
/// zeros stored as [`Pass::raw`] gives them, and passes the cursor back
/// unchanged with the same table to every piece until one says the pass
/// is done. A pass ends after at most [`Pass::most_pieces`] pieces.
///
/// Any two words make a cursor ([`Pass::from_raw`]): a piece checks the
/// cursor before it reads, and fails with [`Rule::Phase`] for a phase the
/// pass has not, or with [`Rule::Cursor`] or [`Rule::Boundary`] for a
/// place outside the records. A cursor no pass wrote that passes these
/// checks still ends the pass within the count of pieces, reading and
/// writing nothing but the table's blocks, though what the pass leaves
/// may then be wrong.
///
/// [`TableMut::clear_key_piece`]: super::TableMut::clear_key_piece
/// [`TableMut::regrow_piece`]: super::TableMut::regrow_piece
/// [`Table::bloom_piece`]: super::Table::bloom_piece
/// [`Table::try_build_bloom_piece`]: super::Table::try_build_bloom_piece
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pass {
    phase: u8,
    count: u64,
    place: Cursor,
}

/// The bits of a cursor's first word below its count of records.
const COUNT_SHIFT: u32 = 8;

/// The count of records, as many bits as the first word keeps of it.
const COUNT_MASK: u64 = u64::MAX >> COUNT_SHIFT;

impl Pass {
    /// The cursor of a pass not started: two words of zeros.
    pub fn start() -> Self {
        Self {
            phase: Phase::Check as u8,
            count: 0,
            place: Cursor::from_raw(0),
        }
    }

    /// The cursor a caller stored as two words. Any two words make one,
    /// which the next piece checks.
    pub fn from_raw(raw: [u64; 2]) -> Self {
        Self {
            phase: raw[0] as u8,
            count: raw[0] >> COUNT_SHIFT,
            place: Cursor::from_raw(raw[1]),
        }
    }

    /// The cursor as two words to store.
    pub fn raw(self) -> [u64; 2] {
        [
            // The phase in the byte the shift leaves 0: a sum, whose
            // mutants give other words, where an or's could not.
            (self.count << COUNT_SHIFT) + self.phase as u64,
            self.place.raw(),
        ]
    }

    /// The most pieces a pass over a table of `chunks` chunks takes, of any
    /// record size: the pieces of the check, one of a new index, one for
    /// each chunk and one more for each [`PASS_RECORDS`] records the
    /// largest chunk can hold, and one for the end; a count that does not
    /// fit 64 bits, which no table of [`MAX_CHUNKS`] chunks reaches, is
    /// [`u64::MAX`]. A caller that counts the pieces of a pass may take a
    /// count past it for a cursor no pass wrote.
    ///
    /// [`MAX_CHUNKS`]: crate::MAX_CHUNKS
    pub const fn most_pieces(chunks: usize) -> u64 {
        most_pieces(chunks, SIZES, CHUNK_RECORDS)
    }

    /// The phase, checked against those of the pass, `phases`, and the
    /// place against the phase and the table's `chunks` chunks: a piece's
    /// first step, which reads nothing of the table. The place of the
    /// records is checked further by the walk, against its chunk's used
    /// mark.
    pub(super) fn check(self, phases: &[Phase], chunks: usize) -> Result<Phase> {
        let phase = Phase::of(self.phase)
            .filter(|phase| *phase == Phase::Done || phases.contains(phase))
            .ok_or_else(|| Error::wrong_call(Rule::Phase).with(self.phase))?;
        let (chunk, byte) = (self.place.chunk(), self.place.byte());
        let fits = match phase {
            Phase::Check => byte == 0 && chunk <= chunks,
            Phase::Zero | Phase::Claim => chunk == 0 && byte == CHUNK_HEADER,
            Phase::Records => {
                byte >= CHUNK_HEADER && (chunk < chunks || chunk == chunks && byte == CHUNK_HEADER)
            }
            Phase::Publish => chunk == chunks && byte == CHUNK_HEADER,
            Phase::Done | Phase::Lost => true,
        };
        ensure!(fits, Error::wrong_call(Rule::Cursor).with(chunk).and(byte));
        Ok(phase)
    }

    /// Whether the pass is done, by this participant or by another.
    pub(super) fn done(self) -> bool {
        Phase::of(self.phase).is_some_and(Phase::ends)
    }

    /// Whether the pass is done by another participant, which won the
    /// claim of a shared filter.
    pub(super) fn lost(self) -> bool {
        self.phase == Phase::Lost as u8
    }

    /// The records the pass visited.
    pub(super) fn count(self) -> u64 {
        self.count
    }

    /// Go on to `phase`, at the first record of the first chunk, or past
    /// the last chunk, `chunks`, for a publication and the end.
    pub(super) fn enter(&mut self, phase: Phase, chunks: usize) {
        self.phase = phase as u8;
        let past = phase.ends() || phase == Phase::Publish;
        self.place = Cursor::at(if past { chunks } else { 0 }, CHUNK_HEADER);
    }
}

/// The most pieces of a pass over `chunks` chunks of at most
/// `chunk_records` records each, with pieces of `sizes`, as
/// [`Pass::most_pieces`] says.
pub(super) const fn most_pieces(chunks: usize, sizes: Sizes, chunk_records: usize) -> u64 {
    let chunks = chunks as u64;
    let check = chunks.div_ceil(sizes.chunks as u64);
    let per_chunk = (chunk_records as u64).div_ceil(sizes.records as u64);
    // One more for the check and for the records, which take a piece
    // also over no chunk, and for a chunk of no records; one for a new
    // index and one for the end.
    match chunks.checked_mul(if per_chunk == 0 { 1 } else { per_chunk }) {
        Some(records) => check.saturating_add(records).saturating_add(4),
        None => u64::MAX,
    }
}

/// One piece of the check: the headers of `sizes.chunks` chunks from the
/// cursor's, as a walk checks the chunk it starts on; past the last of the
/// table's `chunks` the pass goes on to `next`.
pub(super) fn check_piece<R: Region>(
    access: &Access<'_, R>,
    chunks: usize,
    sizes: Sizes,
    pass: &mut Pass,
    next: Phase,
) -> Result<()> {
    let first = pass.place.chunk();
    let end = chunks.min(first.saturating_add(sizes.chunks));
    for chunk in first..end {
        access.room(chunk)?;
    }
    if end == chunks {
        pass.enter(next, chunks);
    } else {
        pass.place = Cursor::at(end, 0);
    }
    Ok(())
}

/// One piece over the records: at most `sizes.records` records of the
/// cursor's chunk, each given to `each` with the access, its place and
/// its hash, in order. Past the chunk's last record the cursor moves to the
/// next chunk, and past the last of the table's `chunks` the pass goes on
/// to `next`.
#[inline(always)]
pub(super) fn records_piece<'r, R: Region>(
    access: &mut Access<'r, R>,
    chunks: usize,
    sizes: Sizes,
    pass: &mut Pass,
    next: Phase,
    mut each: impl FnMut(&mut Access<'r, R>, Place, u32) -> Result<()>,
) -> Result<()> {
    let (chunk, from) = (pass.place.chunk(), pass.place.byte());
    if chunk == chunks {
        pass.enter(next, chunks);
        return Ok(());
    }
    let (records, end, last) = records_within(access, chunk, from, sizes.records)?;
    // The cursor moves before the walk, so that nothing of it stays live
    // across the loop: a walk that fails leaves a pass no call goes on
    // with. Every place below the used mark holds a record, which the walk
    // checks: the records are the bytes walked over the record size. A
    // count a cursor no pass wrote holds may wrap: it is only reported.
    let visited = ((end - from) / access.record_size()) as u64;
    pass.count = pass.count.wrapping_add(visited) & COUNT_MASK;
    if !last {
        pass.place = Cursor::at(chunk, end);
    } else if chunk + 1 < chunks {
        pass.place = Cursor::at(chunk + 1, CHUNK_HEADER);
    } else {
        pass.enter(next, chunks);
    }
    for record in records {
        let (byte, hash) = record?;
        each(access, Place { chunk, byte }, hash)?;
    }
    Ok(())
}
