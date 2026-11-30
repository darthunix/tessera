//! The driver of a call in pieces.
//!
//! PostgreSQL ends a query that a user cancels only at a check for
//! interrupts, which comes in C, between two calls into Rust. Some work
//! grows with a whole input, such as the sort of every item or a pass over
//! every record of a table, and done in one call it would keep the check
//! away for as long as the input is large. Such work is a **call in
//! pieces**: a sequence of **pieces**, each bounded by a fixed count of its
//! unit, and between two calls a **state** that the caller holds and passes
//! back keeps the work's place.
//!
//! A machine does one piece a [`Step`], over its input and its state.
//! [`drive`] runs the steps of one call, and keeps these rules:
//!
//! - Before each step it compares the state's count of pieces with the
//!   most that the machine's input can need, and fails with
//!   [`Error::TooManyPieces`] once the count has reached it. So a call
//!   ends after a bounded count of steps whatever the words of its state,
//!   and a state at the most with work left runs no step.
//! - An error of a step ends the call at once, as [`Error::Step`].
//! - After a step it raises the count of pieces.
//! - When the step ended the work, the call returns `true`, whatever the
//!   flag says.
//! - Else it tests the flag of a pending interrupt. If it is set, the call
//!   returns `false`, so that the caller can check and call again; if not,
//!   the next step runs.
//!
//! The flag is tested only after a step that leaves work to do. So a call
//! with room in its count does at least one step, and a flag that stays
//! set, as PostgreSQL's does while it holds interrupts off, does not keep
//! the work from ending: each call does one step, and the work ends after
//! as many calls as it has pieces. The driver does not read the flag
//! itself: its caller gives the test, which in Tessera's entry points is a
//! volatile read of PostgreSQL's `InterruptPending` through the pointer
//! the entry point was given, since this crate has no unsafe code.
//!
//! ```
//! use tessera_core::pieces::{self, Step};
//!
//! /// Counts to `end`, one a piece; an empty count is one piece.
//! struct Count {
//!     at: u64,
//!     end: u64,
//! }
//!
//! impl Step for Count {
//!     type Error = ();
//!
//!     fn step(&mut self) -> Result<bool, ()> {
//!         self.at += 1;
//!         Ok(self.at >= self.end)
//!     }
//! }
//!
//! let mut count = Count { at: 0, end: 3 };
//! let mut done = 0;
//! // A flag that stays set: one piece a call.
//! assert_eq!(pieces::drive(&mut count, &mut done, 3, || true), Ok(false));
//! assert_eq!(pieces::drive(&mut count, &mut done, 3, || true), Ok(false));
//! assert_eq!(pieces::drive(&mut count, &mut done, 3, || true), Ok(true));
//! assert_eq!((count.at, done), (3, 3));
//!
//! // No flag: the whole work in one call.
//! let mut count = Count { at: 0, end: 3 };
//! let mut done = 0;
//! assert_eq!(pieces::drive(&mut count, &mut done, 3, || false), Ok(true));
//!
//! // A state whose count has reached the most runs no step.
//! assert_eq!(
//!     pieces::drive(&mut Count { at: 0, end: 3 }, &mut 3, 3, || false),
//!     Err(pieces::Error::TooManyPieces)
//! );
//! ```

/// One piece of a call in pieces: a machine over its input and its state,
/// which a call of [`drive`] steps until the work is done or the flag of a
/// pending interrupt is set.
///
/// A step does at most the fixed count of its unit that the call's header
/// names, or one piece of work that the call's spec bounds by an accepted
/// bound, such as the zeroing of an index in one go; it keeps in the
/// machine what the next step needs. A machine that `step` failed is not
/// stepped again: the call that drove it fails, and its work starts again
/// only from a zeroed state.
pub trait Step {
    /// The error of a piece that fails.
    type Error;

    /// Does one piece, and says whether it ended the work. Even an empty
    /// input takes a piece, or as many as the machine's phases need.
    ///
    /// # Errors
    ///
    /// The machine's error when the piece fails, such as a state that
    /// names a place outside its input.
    fn step(&mut self) -> Result<bool, Self::Error>;
}

/// Why [`drive`] failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// A step failed with this error.
    Step(E),
    /// The count of pieces had reached the most before a step: a state
    /// no call wrote, or a most below the pieces the work needs, which an
    /// entry point reports as an invalid argument. A call stopped by the
    /// flag with the count at the most and work left returns `false`, and
    /// the next call fails so, before any step.
    TooManyPieces,
}

/// Runs the steps of one call in pieces, as the [module](self) says, and
/// says whether the work is done: `true` when a step ended it, `false`
/// when `pending` said, after a step that left work to do, that an
/// interrupt is pending.
///
/// `pieces` is the state's count of the pieces done, which the driver
/// raises after each step, and `most` the most pieces the machine's input
/// can need, at least 1, since even an empty input takes a piece. `pending` is the test of the flag of a pending interrupt,
/// called only after a step that left work to do; a test that always
/// answers `false` runs the work to its end in one call.
///
/// # Errors
///
/// [`Error::TooManyPieces`] before a step when `pieces` is not below
/// `most`, and [`Error::Step`] with the error of a step that failed, at
/// once. After an error the state is used by no other call.
pub fn drive<S: Step>(
    machine: &mut S,
    pieces: &mut u64,
    most: u64,
    mut pending: impl FnMut() -> bool,
) -> Result<bool, Error<S::Error>> {
    loop {
        if *pieces >= most {
            return Err(Error::TooManyPieces);
        }
        let done = machine.step().map_err(Error::Step)?;
        // Below the most, so below u64::MAX: the count cannot overflow,
        // and the checked raise says so without a path to a panic.
        *pieces = pieces.checked_add(1).ok_or(Error::TooManyPieces)?;
        if done {
            return Ok(true);
        }
        if pending() {
            return Ok(false);
        }
    }
}

#[cfg(kani)]
mod proofs;
