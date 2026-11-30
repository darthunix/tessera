//! The proofs by Kani of the driver of a call in pieces, [`drive`], over
//! a counting machine of at most [`PIECES`] pieces, any of which may
//! fail, with any answers of the flag, any count of pieces done and any
//! most:
//!
//! - **One call.** A count that has reached the most runs no step and
//!   fails. Else the call runs at least one step, never one after the
//!   work ended or a step failed. It tests the flag only after a step that left work to do,
//!   once after each. It returns at once when a step fails, when the work
//!   is done, or when the flag is set and work is left, and it fails when
//!   the count reaches the most with work left. It never runs more steps
//!   than the most less the count allows, and it raises the count by the
//!   steps that did not fail.
//! - **The calls of a work.** From a zeroed state, with a most no less
//!   than the pieces the work needs, the steps over all the calls are
//!   exactly as many as the work has pieces, so that none runs twice and
//!   none is skipped, and the work ends after at most as many calls as
//!   it has pieces, exactly as many when the flag stays set. The order
//!   of the pieces is the machine's: the driver only calls its step.
//!
//! The harness that must fail runs the first proof over a driver that
//! tests the flag before its first step, so that a rig that reaches
//! nothing cannot pass. The loops unwind once a piece and once more.

use std::cell::Cell;

use super::{Error, Step, drive};

/// The most pieces of a work in the proofs.
const PIECES: u64 = 6;

/// What the machine and the test of the flag saw, shared between them.
#[derive(Default)]
struct Seen {
    /// The steps run.
    steps: Cell<u64>,
    /// The tests of the flag.
    tests: Cell<u64>,
    /// The last step left work to do and did not fail.
    left: Cell<bool>,
    /// The flag was tested since the last step.
    tested: Cell<bool>,
    /// A test of the flag answered that it is set.
    set: Cell<bool>,
}

/// Counts its pieces from `at` to `end`; the piece `fail` fails.
struct Model<'a> {
    at: u64,
    end: u64,
    fail: u64,
    failed: bool,
    seen: &'a Seen,
}

impl Step for Model<'_> {
    type Error = u64;

    fn step(&mut self) -> Result<bool, u64> {
        assert!(self.at < self.end, "a step after the end");
        assert!(!self.failed, "a step after an error");
        self.at += 1;
        self.seen.steps.set(self.seen.steps.get() + 1);
        self.seen.tested.set(false);
        if self.at == self.fail {
            self.failed = true;
            self.seen.left.set(false);
            return Err(self.at);
        }
        let done = self.at == self.end;
        self.seen.left.set(!done);
        Ok(done)
    }
}

/// The test of the flag: once after a step that left work to do, any
/// answer, or `true` when the flag stays set.
fn test(seen: &Seen, stays_set: bool) -> bool {
    assert!(seen.left.get(), "a test with no step that left work");
    assert!(!seen.tested.get(), "two tests after one step");
    seen.tested.set(true);
    seen.tests.set(seen.tests.get() + 1);
    let set = stays_set || kani::any();
    seen.set.set(seen.set.get() || set);
    set
}

/// A driver as the proofs call it.
type Driver =
    for<'a> fn(&mut Model<'a>, &mut u64, u64, &mut dyn FnMut() -> bool) -> Result<bool, Error<u64>>;

/// One call of `driver` over any machine with work left, any count of
/// pieces done and any most, with the checks of the first proof; gives
/// the call's result, the count it started from and the most, and the
/// steps it ran, for the covers of the harness that must pass.
fn one_call(driver: Driver) -> (Result<bool, Error<u64>>, u64, u64, u64) {
    let end: u64 = kani::any();
    kani::assume(end >= 1 && end <= PIECES);
    let at: u64 = kani::any();
    kani::assume(at < end);
    let (fail, start, most) = (kani::any(), kani::any(), kani::any());
    let seen = Seen::default();
    let mut machine = Model {
        at,
        end,
        fail,
        failed: false,
        seen: &seen,
    };
    let mut pieces = start;
    let result = driver(&mut machine, &mut pieces, most, &mut || test(&seen, false));
    let (steps, tests) = (seen.steps.get(), seen.tests.get());
    if start >= most {
        assert!(result == Err(Error::TooManyPieces));
        assert!(steps == 0 && tests == 0 && pieces == start);
        return (result, start, most, steps);
    }
    assert!(steps >= 1);
    assert!(steps <= most - start);
    assert!(machine.at == at + steps);
    match result {
        Ok(true) => {
            assert!(machine.at == end && !machine.failed);
            assert!(tests == steps - 1 && !seen.set.get());
            assert!(pieces - start == steps);
        }
        Ok(false) => {
            assert!(machine.at < end && !machine.failed);
            assert!(tests == steps && seen.set.get());
            assert!(pieces - start == steps);
        }
        Err(Error::Step(piece)) => {
            assert!(machine.failed && piece == machine.at && piece == fail);
            assert!(tests == steps - 1 && !seen.set.get());
            assert!(pieces - start == steps - 1);
        }
        Err(Error::TooManyPieces) => {
            assert!(machine.at < end && !machine.failed);
            assert!(tests == steps && !seen.set.get());
            assert!(pieces == most && steps == most - start);
        }
    }
    (result, start, most, steps)
}

/// The first proof, of one call of [`drive`], with a cover of every
/// outcome: a stop by the flag, an end, an error and the most, each
/// after more than one step, and a count at or past the most.
#[kani::proof]
#[kani::unwind(8)]
fn one_call_of_the_driver() {
    let (result, start, most, steps) =
        one_call(|machine, pieces, most, pending| drive(machine, pieces, most, pending));
    kani::cover!(result == Ok(false) && steps > 1);
    kani::cover!(result == Ok(true) && steps > 1);
    kani::cover!(matches!(result, Err(Error::Step(_))) && steps > 1);
    kani::cover!(result == Err(Error::TooManyPieces) && steps > 1);
    kani::cover!(start == most);
    kani::cover!(start > most);
}

/// A driver that tests the flag before its first step: the first proof
/// fails over it.
fn drive_testing_first(
    machine: &mut Model,
    pieces: &mut u64,
    most: u64,
    pending: &mut dyn FnMut() -> bool,
) -> Result<bool, Error<u64>> {
    loop {
        if *pieces >= most {
            return Err(Error::TooManyPieces);
        }
        if pending() {
            return Ok(false);
        }
        let done = machine.step().map_err(Error::Step)?;
        *pieces = pieces.checked_add(1).ok_or(Error::TooManyPieces)?;
        if done {
            return Ok(true);
        }
    }
}

/// The harness that must fail: the first proof over a driver that tests
/// the flag before its first step. It has no cover, which a run that
/// panics would leave unmet.
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_driver_that_tests_first_fails() {
    one_call(drive_testing_first);
}

/// The second proof: the calls of a work from a zeroed state to its end,
/// with any answers of the flag, or a flag that stays set.
#[kani::proof]
#[kani::unwind(8)]
fn the_calls_of_a_work() {
    let end: u64 = kani::any();
    kani::assume(end >= 1 && end <= PIECES);
    let most: u64 = kani::any();
    kani::assume(most >= end);
    let stays_set: bool = kani::any();
    let seen = Seen::default();
    let mut machine = Model {
        at: 0,
        end,
        fail: 0,
        failed: false,
        seen: &seen,
    };
    let mut pieces = 0;
    let mut calls = 0;
    loop {
        assert!(calls < end, "more calls than pieces");
        calls += 1;
        let before = seen.steps.get();
        let result = drive(&mut machine, &mut pieces, most, || test(&seen, stays_set));
        assert!(seen.steps.get() > before);
        if result == Ok(true) {
            break;
        }
        assert!(result == Ok(false));
    }
    assert!(machine.at == end && pieces == end && seen.steps.get() == end);
    if stays_set {
        assert!(calls == end);
    }
    kani::cover!(stays_set && end > 1);
    kani::cover!(!stays_set && calls > 1 && calls < end);
    kani::cover!(!stays_set && calls == 1 && end > 1);
}
