//! The model of the reservation under loom: three participants reserve
//! ranges of the file through the reservation of production, over loom's
//! atomics, in every order of their steps that loom explores within its
//! bound of preemptions, three as `make rust-loom` sets it. The model is
//! not a proof over every order.

use std::cell::Cell;

use ::loom::sync::Arc;
use ::loom::sync::atomic::AtomicU64;
use ::loom::thread;
use std::sync::atomic::Ordering;

use super::tests::covered;
use super::{START, Word, reserve};

/// A participant's view of the shared word: the loom atomic, and the
/// count of the swaps this participant made, so that a refusal is seen
/// to store nothing.
struct Counted<'a> {
    word: &'a AtomicU64,
    swaps: Cell<u32>,
}

impl Word for Counted<'_> {
    fn load(&self) -> u64 {
        self.word.load(Ordering::Relaxed)
    }

    fn compare_exchange_weak(&self, current: u64, new: u64) -> Result<u64, u64> {
        let swapped =
            self.word
                .compare_exchange_weak(current, new, Ordering::AcqRel, Ordering::Relaxed);
        if swapped.is_ok() {
            self.swaps.set(self.swaps.get() + 1);
        }
        swapped
    }
}

/// The ranges a participant reserves, two of `len` bytes or one where it
/// stops after it, as a worker that fails does; each refusal is checked
/// to store nothing, each range given to take one swap.
fn participant(next: &AtomicU64, len: u64, stops: bool, limit: u64) -> (Vec<(u64, u64)>, u32) {
    let counted = Counted {
        word: next,
        swaps: Cell::new(0),
    };
    let mut given = Vec::new();
    let mut refused = 0;
    for _ in 0..if stops { 1 } else { 2 } {
        let before = counted.swaps.get();
        match reserve(&counted, len, limit) {
            Ok(start) => {
                assert_eq!(counted.swaps.get(), before + 1);
                assert!(start >= START && start + len <= limit);
                given.push((start, len));
            }
            Err(error) => {
                assert_eq!(error.sqlstate(), "54000");
                assert_eq!(counted.swaps.get(), before, "a refusal stored");
                refused += 1;
            }
        }
    }
    (given, refused)
}

/// A word moved by a plain load and store, not one atomic step: what
/// the model must catch.
struct Plain<'a>(&'a AtomicU64);

impl Word for Plain<'_> {
    fn load(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    fn compare_exchange_weak(&self, current: u64, new: u64) -> Result<u64, u64> {
        let now = self.0.load(Ordering::Relaxed);
        if now != current {
            return Err(now);
        }
        self.0.store(new, Ordering::Relaxed);
        Ok(current)
    }
}

#[test]
#[should_panic]
fn a_plain_load_and_store_overlaps_ranges() {
    ::loom::model(|| {
        let next = Arc::new(AtomicU64::new(START));
        let threads: Vec<_> = [3, 5]
            .into_iter()
            .map(|len| {
                let next = Arc::clone(&next);
                thread::spawn(move || (reserve(&Plain(&next), len, u64::MAX).unwrap(), len))
            })
            .collect();
        let ranges = threads.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(covered(ranges), Some(next.load(Ordering::Relaxed)));
    });
}

#[test]
fn ranges_reserved_by_several_processes() {
    // 3, 5 and 7 bytes: 27 asked, 16 under the limit, so some are refused
    // in every order.
    const LIMIT: u64 = START + 16;
    ::loom::model(|| {
        let next = Arc::new(AtomicU64::new(START));
        let threads: Vec<_> = [(3, true), (5, false), (7, false)]
            .into_iter()
            .map(|(len, stops)| {
                let next = Arc::clone(&next);
                thread::spawn(move || participant(&next, len, stops, LIMIT))
            })
            .collect();
        let mut ranges = Vec::new();
        let mut refused = 0;
        for thread in threads {
            let (given, refusals) = thread.join().unwrap();
            ranges.extend(given);
            refused += refusals;
        }
        assert!(refused > 0);
        let end = next.load(Ordering::Relaxed);
        assert!(end <= LIMIT);
        assert_eq!(covered(ranges), Some(end));
    });
}
