//! A call over a batch takes no memory: with `--cfg count_allocations`
//! the test links the allocator of `alloc-count`, which counts each
//! thread's allocations; without it, as in the crate's package alone, the
//! same calls run uncounted.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use pg_regex::{CallError, Captures, Regex, Replacement};

#[cfg(count_allocations)]
use alloc_count::allocations;

/// No allocation is counted without the allocator of `alloc-count`.
#[cfg(not(count_allocations))]
fn allocations() -> usize {
    0
}

/// Run `calls`, calls of the crate alone, and check that they allocate
/// nothing, also when they fail.
#[track_caller]
fn quiet<T>(calls: impl FnOnce() -> T) -> T {
    let before = allocations();
    let out = calls();
    assert_eq!(allocations(), before, "a call of the crate took memory");
    out
}

/// Matching and replacing take no memory, for calls that succeed and calls
/// refused for a scratch area, slots or a buffer too small, or stopped by
/// their budget, with patterns compiled either way.
#[test]
fn a_call_takes_no_memory() {
    let haystacks: [&[u8]; 4] = [b"http://www.example.com/a", b"", b"ftp://x/", &[0xff; 100]];
    let with_groups = [
        r"^https?://(?:www\.)?([^/]+)/.*$",
        "(a*)(b*)c",
        "x",
        "(.)(.)(.)$",
        // The searches of literals: one byte, a substring, several
        // literals, with no literal held before them; the string "" and
        // `ftp://x/` shorter than the packed search of several literals
        // takes.
        "w[0-9]*",
        "example",
        "(?:ftp|www|xyz)",
    ]
    .map(|pattern| Regex::new(pattern).unwrap());
    // For a test of a match: quantified groups and a `|` over one.
    let without_groups = [r"^https?://(www\.)?([^/]+)/", "(a|b)+c", "(x)|(w+)"]
        .map(|pattern| Regex::new_without_groups(pattern).unwrap());
    for regex in with_groups.iter().chain(&without_groups) {
        let mut scratch = vec![u64::MAX; Regex::scratch_words(100)];
        let mut answers = [Captures::default(); 4];
        let mut budget = u64::MAX;
        quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut budget)).unwrap();
        quiet(|| regex.find(haystacks[0], &mut scratch, &mut { u64::MAX })).unwrap();
        assert_eq!(
            quiet(|| regex.find_batch(&haystacks, &mut scratch[..1], &mut answers, &mut budget)),
            Err(CallError::ScratchTooSmall)
        );
        assert_eq!(
            quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers[..3], &mut budget)),
            Err(CallError::TooFewSlots)
        );
        // Budgets that stop the call before its first unit, and after it.
        for within in [0, 1] {
            let mut budget = within;
            let answered =
                quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut budget));
            assert_eq!(answered, Ok(0));
        }
        assert_eq!(
            quiet(|| regex.find(haystacks[0], &mut scratch, &mut 0)),
            Err(CallError::BudgetSpent)
        );
        let replacement = Replacement::new(r"[\1\&\\x]");
        quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX }))
            .unwrap();
        let mut sizing = u64::MAX;
        let (length, _) = quiet(|| replacement.length(&haystacks, &answers, &mut sizing)).unwrap();
        let steps = u64::MAX - sizing;
        let mut buffer = vec![0; length];
        let mut ends = [0; 4];
        let mut budget = steps;
        quiet(|| {
            replacement.write(
                &haystacks,
                &answers,
                length,
                &mut buffer,
                &mut ends,
                &mut budget,
            )
        })
        .unwrap();
        let mut budget = u64::MAX;
        assert_eq!(
            quiet(|| replacement.write(
                &haystacks,
                &answers,
                length,
                &mut buffer[1..],
                &mut ends,
                &mut budget
            )),
            Err(CallError::BufferTooSmall)
        );
        assert_eq!(
            quiet(|| replacement.write(
                &haystacks,
                &answers,
                length,
                &mut buffer,
                &mut ends[..3],
                &mut budget
            )),
            Err(CallError::TooFewSlots)
        );
        // A sizing and a write stopped by their budget, and a write given
        // a length shorter than its strings, which fails past its first
        // byte.
        assert_eq!(
            quiet(|| replacement.length(&haystacks, &answers, &mut 1)),
            Ok((0, 0))
        );
        assert_eq!(
            quiet(|| replacement.write(
                &haystacks,
                &answers,
                length,
                &mut buffer,
                &mut ends,
                &mut 1
            )),
            Err(CallError::BudgetSpent)
        );
        assert_eq!(
            quiet(|| replacement.write(
                &haystacks,
                &answers,
                1,
                &mut buffer[..1],
                &mut ends,
                &mut budget
            )),
            Err(CallError::BufferTooSmall)
        );
    }
}

/// Every match of each string from a start, until its last match or its
/// error, over one scratch area: the matches as the strings and the
/// starts give them.
fn every(regex: &Regex, haystacks: &[&[u8]], start: usize, budget: &mut u64) -> Vec<CallError> {
    let mut scratch = vec![u64::MAX; Regex::scratch_words(100)];
    let mut errors = Vec::new();
    for hay in haystacks {
        let mut matches = regex.matches(hay, start, &mut scratch, budget);
        loop {
            match quiet(|| matches.next_match()) {
                Ok(Some(answer)) => assert!(answer.matched(), "a match given is a match"),
                Ok(None) => break,
                Err(error) => {
                    errors.push(error);
                    break;
                }
            }
        }
    }
    errors
}

/// The search of every match takes no memory, from starts at, inside and
/// past the strings, for strings it finishes, a string given up, calls
/// stopped by their budget and a scratch area too small, with patterns
/// compiled either way.
#[test]
fn every_match_takes_no_memory() {
    let late = [b'x'; 64];
    let haystacks: [&[u8]; 6] = [
        b"http://www.example.com/a",
        b"",
        "a\u{e9}b\u{20ac}c".as_bytes(),
        &[0xff; 100],
        b"12ab345cd6",
        &late,
    ];
    let with_groups = [
        r"^https?://(?:www\.)?([^/]+)/.*$",
        "(a*)(b*)c",
        "x*",
        "(.)(.)$",
        "[0-9]+",
        "w[0-9]*",
        "(?:ftp|www|xyz)",
        "x[^y]*z|x",
    ]
    .map(|pattern| Regex::new(pattern).unwrap());
    let without_groups =
        ["(a|b)+c", "(x)|(w+)"].map(|pattern| Regex::new_without_groups(pattern).unwrap());
    for regex in with_groups.iter().chain(&without_groups) {
        for start in [0, 2, 200] {
            let errors = every(regex, &haystacks, start, &mut { u64::MAX });
            assert!(errors.iter().all(|error| *error == CallError::GaveUp));
        }
        for budget in [0, 1, 50] {
            every(regex, &haystacks, 0, &mut { budget });
        }
        let (mut scratch, mut budget) = ([u64::MAX; 1], 0);
        let mut matches = regex.matches(&[0xff; 100], 0, &mut scratch, &mut budget);
        assert_eq!(
            quiet(|| matches.next_match()),
            Err(CallError::ScratchTooSmall)
        );
    }
    // The string of 64 `x` given up.
    let late_regex = Regex::new("x[^y]*z|x").unwrap();
    assert_eq!(
        every(&late_regex, &[&late], 0, &mut { u64::MAX }),
        [CallError::GaveUp]
    );
}

/// A batch that drops the check of the literal every match holds after
/// sixteen strings takes no memory either.
#[test]
fn a_long_batch_takes_no_memory() {
    let mut haystacks: Vec<&[u8]> = vec![b"x google y"; 16];
    haystacks.extend([&b"no literal"[..], b"google", b"fo"]);
    for pattern in [
        "[a-z]google",
        "^x.*google",
        "[a-z ](goo)(gle)",
        "(?:foo|bar|baz)",
    ] {
        let regex = Regex::new(pattern).unwrap();
        let mut scratch = vec![0; Regex::scratch_words(10)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX }))
            .unwrap();
    }
}

/// An allocation under [`quiet`] fails the test.
#[cfg(count_allocations)]
#[test]
#[should_panic(expected = "took memory")]
fn an_allocation_of_a_call_is_seen() {
    quiet(|| std::hint::black_box(vec![0_u8; 8]));
}
