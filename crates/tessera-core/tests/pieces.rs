#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test reports a failure by panicking"
)]
#![forbid(unsafe_code)]

//! The driver of a call in pieces over a counting machine: the flag set
//! at every moment, an error at every piece, an empty input, a state at
//! the most with work left, and one that reaches the most while work is
//! left.

use std::cell::RefCell;

use tessera_core::pieces::{self, Error, Step};

/// What a run did, in order: a step with the number of its piece, from
/// 1, or a test of the flag with its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Step(u64),
    Flag(bool),
}

/// Counts its pieces to `end`, an empty count being one piece, and fails
/// at the piece `fail`; each step is written to the log.
struct Count<'a> {
    at: u64,
    end: u64,
    fail: Option<u64>,
    log: &'a RefCell<Vec<Event>>,
}

impl<'a> Count<'a> {
    fn new(end: u64, log: &'a RefCell<Vec<Event>>) -> Self {
        Count {
            at: 0,
            end,
            fail: None,
            log,
        }
    }
}

impl Step for Count<'_> {
    type Error = u64;

    fn step(&mut self) -> Result<bool, u64> {
        self.at += 1;
        self.log.borrow_mut().push(Event::Step(self.at));
        if self.fail == Some(self.at) {
            return Err(self.at);
        }
        Ok(self.at >= self.end)
    }
}

/// The pieces of a count to `end`.
fn pieces_of(end: u64) -> u64 {
    end.max(1)
}

/// Drives `machine` call after call until a call ends the work or fails,
/// with the most `most`; before each call the flag is set when `set`
/// says so of the steps done before it and of the call's number, and a
/// call that returns `false` is followed by the caller's check, which
/// clears it. Gives each call's events and the result of the last.
fn run(
    machine: &mut Count<'_>,
    pieces: &mut u64,
    most: u64,
    log: &RefCell<Vec<Event>>,
    set: impl Fn(u64, usize) -> bool,
) -> (Vec<Vec<Event>>, Result<bool, Error<u64>>) {
    let mut out = Vec::new();
    loop {
        let call = out.len();
        let mut flag = false;
        let result = pieces::drive(machine, pieces, most, || {
            let steps = machine_steps(log);
            flag = flag || set(steps, call);
            log.borrow_mut().push(Event::Flag(flag));
            flag
        });
        out.push(log.take());
        assert!(out.len() < 100, "the work never ends");
        if result != Ok(false) {
            return (out, result);
        }
    }
}

/// The number of the last piece stepped, which the machine counts from
/// the start of the work: the steps before the test of the flag.
fn machine_steps(log: &RefCell<Vec<Event>>) -> u64 {
    log.borrow()
        .iter()
        .rev()
        .find_map(|event| match event {
            Event::Step(piece) => Some(*piece),
            Event::Flag(_) => None,
        })
        .unwrap()
}

/// The flag set at every moment, before the first call or after any
/// piece, and cleared by the caller's check after the call it stops (set
/// before the first call and during the first piece are one case, since
/// the flag is read only after a piece): the
/// call returns after the piece during which the flag was set, or ends
/// the work when that piece was the last; every piece runs once and in
/// order; the flag is tested only after a piece that leaves work to do.
#[test]
fn a_flag_set_at_every_moment() {
    for end in 0..6 {
        let n = pieces_of(end);
        for moment in 0..=n {
            let log = RefCell::new(Vec::new());
            let mut machine = Count::new(end, &log);
            let mut pieces = 0;
            let (calls, result) = run(&mut machine, &mut pieces, n, &log, |steps, call| {
                call == 0 && steps >= moment
            });
            assert_eq!(result, Ok(true), "end {end} moment {moment}");
            assert_eq!((machine.at, pieces), (n, n));
            // The first call stops after the piece at which the flag is
            // seen, the first piece at the earliest; the next runs on.
            let stop = moment.max(1);
            let mut expected = vec![Vec::new()];
            for piece in 1..=n {
                expected.last_mut().unwrap().push(Event::Step(piece));
                if piece == n {
                    break;
                }
                let flag = expected.len() == 1 && piece >= stop;
                expected.last_mut().unwrap().push(Event::Flag(flag));
                if flag {
                    expected.push(Vec::new());
                }
            }
            assert_eq!(calls, expected, "end {end} moment {moment}");
        }
    }
}

/// A flag that stays set: every call does one piece and returns, and the
/// work ends after as many calls as it has pieces.
#[test]
fn a_flag_that_stays_set() {
    for end in 0..6 {
        let n = pieces_of(end);
        let log = RefCell::new(Vec::new());
        let mut machine = Count::new(end, &log);
        let mut pieces = 0;
        let (calls, result) = run(&mut machine, &mut pieces, n, &log, |_, _| true);
        assert_eq!(result, Ok(true));
        assert_eq!(pieces, n);
        let expected: Vec<Vec<Event>> = (1..=n)
            .map(|piece| {
                if piece < n {
                    vec![Event::Step(piece), Event::Flag(true)]
                } else {
                    vec![Event::Step(piece)]
                }
            })
            .collect();
        assert_eq!(calls, expected, "end {end}");
    }
}

/// An error at every piece ends the call at once, with no test of the
/// flag after it and no raise of the count; the pieces before it ran once
/// each, with the flag clear in one call or set in a call each.
#[test]
fn an_error_at_every_piece() {
    for end in 1..6 {
        for fail in 1..=end {
            for stays_set in [false, true] {
                let log = RefCell::new(Vec::new());
                let mut machine = Count::new(end, &log);
                machine.fail = Some(fail);
                let mut pieces = 0;
                let (calls, result) = run(&mut machine, &mut pieces, end, &log, |_, _| stays_set);
                assert_eq!(result, Err(Error::Step(fail)));
                assert_eq!((machine.at, pieces), (fail, fail - 1));
                let events: Vec<Event> = calls.concat();
                let mut expected = Vec::new();
                for piece in 1..fail {
                    expected.extend([Event::Step(piece), Event::Flag(stays_set)]);
                }
                expected.push(Event::Step(fail));
                assert_eq!(events, expected, "end {end} fail {fail}");
                let count = if stays_set { fail } else { 1 };
                assert_eq!(calls.len(), count as usize);
            }
        }
    }
}

/// An empty input is one piece, which ends the work with no test of the
/// flag, set or not.
#[test]
fn an_empty_input() {
    for flag in [false, true] {
        let log = RefCell::new(Vec::new());
        let mut machine = Count::new(0, &log);
        let mut pieces = 0;
        let result = pieces::drive(&mut machine, &mut pieces, 1, || flag);
        assert_eq!(result, Ok(true));
        assert_eq!(pieces, 1);
        assert_eq!(log.take(), [Event::Step(1)]);
    }
}

/// A state whose count has reached the most, or passed it, with work
/// left fails before any piece, with no test of the flag.
#[test]
fn a_state_at_the_most_with_work_left() {
    for (start, most) in [(0, 0), (3, 3), (4, 3), (u64::MAX, 3), (u64::MAX, u64::MAX)] {
        for flag in [false, true] {
            let log = RefCell::new(Vec::new());
            let mut machine = Count::new(10, &log);
            let mut pieces = start;
            let result = pieces::drive(&mut machine, &mut pieces, most, || flag);
            assert_eq!(result, Err(Error::TooManyPieces), "{start} {most}");
            assert_eq!((machine.at, pieces), (0, start));
            assert!(log.take().is_empty());
        }
    }
}

/// A state that reaches the most while work is left runs the pieces up
/// to the most and fails before the next: in one call with the flag
/// clear, or in the call after the last piece with the flag set. Near
/// the largest count the raise does not overflow.
#[test]
fn a_state_that_reaches_the_most_with_work_left() {
    for most in 1..5 {
        let log = RefCell::new(Vec::new());
        let mut machine = Count::new(10, &log);
        let mut pieces = 0;
        let (calls, result) = run(&mut machine, &mut pieces, most, &log, |_, _| false);
        assert_eq!(result, Err(Error::TooManyPieces));
        assert_eq!((machine.at, pieces, calls.len()), (most, most, 1));

        let log = RefCell::new(Vec::new());
        let mut machine = Count::new(10, &log);
        let mut pieces = 0;
        let (calls, result) = run(&mut machine, &mut pieces, most, &log, |_, _| true);
        assert_eq!(result, Err(Error::TooManyPieces));
        assert_eq!((machine.at, pieces), (most, most));
        // A call a piece, and the last call runs none.
        assert_eq!(calls.len() as u64, most + 1);
        assert!(calls.last().unwrap().is_empty());
    }

    let log = RefCell::new(Vec::new());
    let mut machine = Count::new(10, &log);
    let mut pieces = u64::MAX - 2;
    let result = pieces::drive(&mut machine, &mut pieces, u64::MAX, || false);
    assert_eq!(result, Err(Error::TooManyPieces));
    assert_eq!((machine.at, pieces), (2, u64::MAX));
}

/// A run with no flag does the whole work in one call, the count of
/// pieces carried from a state written before.
#[test]
fn no_flag_runs_to_the_end() {
    let log = RefCell::new(Vec::new());
    let mut machine = Count::new(5, &log);
    machine.at = 2;
    let mut pieces = 2;
    assert_eq!(
        pieces::drive(&mut machine, &mut pieces, 5, || false),
        Ok(true)
    );
    assert_eq!((machine.at, pieces), (5, 5));
    assert_eq!(log.take(), [Event::Step(3), Event::Step(4), Event::Step(5)]);
}
