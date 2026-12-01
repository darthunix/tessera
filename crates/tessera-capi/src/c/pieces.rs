//! The protocol of a call in pieces, as the spec of `bounded-calls` says:
//! the words of the state a caller keeps between the calls, and the flag
//! of a pending interrupt. This is the one file of Rust that reads the
//! flag, by a volatile read through the pointer a call is given; the
//! check of the entry points refuses such a read anywhere else.

use std::ffi::c_int;
use std::slice;

use anyhow::{Result, anyhow, ensure};
use tessera_core::pieces::{self, Step};

/// C's `sig_atomic_t`, of PostgreSQL's flag `InterruptPending`: an `int`
/// on the platforms Tessera builds on, as the static assertions of
/// `tessera/table.h` check.
pub type SigAtomic = c_int;

/// The `words` words of a state at `state`, for a call whose header names
/// `expected`: another count fails before any word is read.
///
/// # Safety
///
/// `state` must point to `words` aligned words, valid for reads and
/// writes for `'a`, that nothing else uses meanwhile.
pub(super) unsafe fn state_words<'a>(
    state: *mut u64,
    words: usize,
    expected: usize,
) -> Result<&'a mut [u64]> {
    ensure!(
        words == expected,
        "a state of {words} words, not {expected}"
    );
    ensure!(!state.is_null(), "a null state");
    ensure!(state.is_aligned(), "a state not aligned");
    // SAFETY: the caller's contract, for `'a`.
    Ok(unsafe { slice::from_raw_parts_mut(state, words) })
}

/// Run `machine` through the driver of `tessera-core`, its count of
/// pieces at `pieces` and their most `most`, testing the flag at
/// `pending` after each piece that leaves work to do: whether the work
/// is done. A null flag runs the work to its end.
///
/// # Errors
///
/// The error of a piece, and a count of pieces at the most before a
/// piece, of a state no call wrote.
///
/// # Safety
///
/// `pending` must be null, or point to a flag valid for reads during
/// the call, which a signal handler of this thread may write.
pub(super) unsafe fn drive<S: Step>(
    machine: &mut S,
    pieces: &mut u64,
    most: u64,
    pending: *const SigAtomic,
) -> Result<bool>
where
    S::Error: Into<anyhow::Error>,
{
    // SAFETY: the caller's contract; a volatile read, since the flag
    // changes under the compiler's feet, and no reference to it is made.
    let set = || !pending.is_null() && unsafe { pending.read_volatile() } != 0;
    pieces::drive(machine, pieces, most, set).map_err(|error| match error {
        pieces::Error::Step(error) => error.into(),
        pieces::Error::TooManyPieces => {
            anyhow!("a state past the {most} pieces its work can take")
        }
    })
}
