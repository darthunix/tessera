//! A call over a batch takes no memory: with `--cfg count_allocations`
//! the test links the allocator of `alloc-count`, which counts each
//! thread's allocations; without it, as in the crate's package alone, the
//! same calls run uncounted.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use pg_regex::{CallError, Captures, Cases, Options, Regex, Replacement};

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

/// The rows of the rules of `C` for ASCII, as a caller gives them for a
/// pattern of ASCII read without regard to case.
fn ascii_rows() -> Vec<(char, char, char)> {
    ('\u{1}'..='\u{7f}')
        .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
        .collect()
}

/// The patterns compiled the four ways: with their groups and without
/// them, `with_groups` and `without_groups`, each with regard to case and
/// without it, by the rows of `C`; each with whether it is read without
/// regard to case.
fn four_ways(with_groups: &[&str], without_groups: &[&str]) -> Vec<(Regex, bool)> {
    let rows = ascii_rows();
    let cases = Cases::new(&rows).unwrap();
    let ignoring = Options::new().case_insensitive(cases);
    let groups = with_groups.iter().flat_map(|pattern| {
        [
            (Regex::new(pattern), false),
            (Regex::with_options(pattern, ignoring), true),
        ]
    });
    let tests = without_groups.iter().flat_map(|pattern| {
        [
            (Regex::new_without_groups(pattern), false),
            (
                Regex::with_options(pattern, ignoring.without_groups(true)),
                true,
            ),
        ]
    });
    groups
        .chain(tests)
        .map(|(regex, folded)| (regex.unwrap(), folded))
        .collect()
}

/// Matching and replacing take no memory, for calls that succeed and calls
/// refused for a scratch area, slots or a buffer too small, or stopped by
/// their budget, with patterns compiled the four ways.
#[test]
fn a_call_takes_no_memory() {
    let haystacks: [&[u8]; 4] = [b"http://www.example.com/a", b"", b"ftp://x/", &[0xff; 100]];
    let regexes = four_ways(
        &[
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
        ],
        // For a test of a match: quantified groups and a `|` over one.
        &[r"^https?://(www\.)?([^/]+)/", "(a|b)+c", "(x)|(w+)"],
    );
    for (regex, folded) in &regexes {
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
        // A unit charges a step at least, so the one a budget of 1 lets
        // start answers no string past the first. Read without regard to
        // case, `(a|b)+c` has no literal to search, and its one walk
        // answers the first address; with regard to case, the check of
        // the `c` every match holds comes first and finds one there.
        for within in [0, 1] {
            let mut budget = within;
            let answered =
                quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut budget));
            let most = if *folded { within } else { 0 };
            assert!(
                answered.is_ok_and(|count| count as u64 <= most),
                "{regex:?}"
            );
        }
        // The first match from a start, the count of the characters before
        // it among the units, within budgets that end inside the batch and
        // past it, and its error.
        for start in [1, 9, 200] {
            for within in [30, u64::MAX] {
                let mut budget = within;
                let found = quiet(|| {
                    regex.find_batch_from(
                        &haystacks,
                        start,
                        &mut scratch,
                        &mut answers,
                        &mut budget,
                    )
                });
                assert!(found.is_ok());
            }
        }
        assert_eq!(
            quiet(|| regex.find_batch_from(
                &haystacks,
                9,
                &mut scratch[..1],
                &mut answers,
                &mut budget
            )),
            Err(CallError::ScratchTooSmall)
        );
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

/// Every match of each string from a start replaced by `replacement`,
/// until its end or its error, over one scratch area: the bytes given
/// counted, not kept.
fn replace_every(
    regex: &Regex,
    replacement: &Replacement,
    haystacks: &[&[u8]],
    start: usize,
    budget: &mut u64,
) -> Vec<CallError> {
    let mut scratch = vec![u64::MAX; Regex::scratch_words(1000)];
    let mut errors = Vec::new();
    for hay in haystacks {
        let mut given = 0;
        let done = quiet(|| {
            replacement.replace_every(regex, hay, start, &mut scratch, budget, |piece| {
                given += piece.len();
            })
        });
        if let Err(error) = done {
            errors.push(error);
        }
    }
    errors
}

/// The search of every match takes no memory, nor its replacement, from
/// starts at, inside and past the strings, for strings it finishes,
/// strings given up by the walks and by the replacement, calls stopped by
/// their budget and a scratch area too small, with patterns compiled
/// the four ways.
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
    let regexes = four_ways(
        &[
            r"^https?://(?:www\.)?([^/]+)/.*$",
            "(a*)(b*)c",
            "x*",
            "(.)(.)$",
            "[0-9]+",
            "w[0-9]*",
            "(?:ftp|www|xyz)",
            "x[^y]*z|x",
        ],
        &["(a|b)+c", "(x)|(w+)"],
    );
    let replacement = Replacement::new(r"[\1\&\\x]");
    for (regex, _) in &regexes {
        for start in [0, 2, 200] {
            let errors = every(regex, &haystacks, start, &mut { u64::MAX });
            assert!(errors.iter().all(|error| *error == CallError::GaveUp));
            let errors = replace_every(regex, &replacement, &haystacks, start, &mut { u64::MAX });
            assert!(errors.iter().all(|error| *error == CallError::GaveUp));
        }
        for budget in [0, 1, 50] {
            every(regex, &haystacks, 0, &mut { budget });
            replace_every(regex, &replacement, &haystacks, 0, &mut { budget });
        }
        let (mut scratch, mut budget) = ([u64::MAX; 1], 0);
        let mut matches = regex.matches(&[0xff; 100], 0, &mut scratch, &mut budget);
        assert_eq!(
            quiet(|| matches.next_match()),
            Err(CallError::ScratchTooSmall)
        );
        // No piece before the error, with nothing left of the budget or
        // all of it, and nothing of the budget taken.
        for within in [0, u64::MAX] {
            let mut budget = within;
            assert_eq!(
                quiet(|| replacement.replace_every(
                    regex,
                    &[0xff; 100],
                    0,
                    &mut scratch,
                    &mut budget,
                    |_| panic!("a piece given before the error")
                )),
                Err(CallError::ScratchTooSmall)
            );
            assert_eq!(budget, within);
        }
    }
    // The string of 64 `x` given up, by the walks, and 1 000 `x` by a
    // replacement of 2 000 parts.
    let late_regex = Regex::new("x[^y]*z|x").unwrap();
    assert_eq!(
        every(&late_regex, &[&late], 0, &mut { u64::MAX }),
        [CallError::GaveUp]
    );
    assert_eq!(
        replace_every(&late_regex, &replacement, &[&late], 0, &mut { u64::MAX }),
        [CallError::GaveUp]
    );
    let many = Replacement::new(&r"\2".repeat(2000));
    let pairs = Regex::new("(x)(y*)").unwrap();
    assert_eq!(
        replace_every(&pairs, &many, &[&[b'x'; 1000]], 0, &mut { u64::MAX }),
        [CallError::GaveUp]
    );
}

/// A batch that drops the check of the literal every match holds after
/// sixteen strings takes no memory either.
#[test]
fn a_long_batch_takes_no_memory() {
    let mut haystacks: Vec<&[u8]> = vec![b"x google y"; 16];
    haystacks.extend([&b"no literal"[..], b"google", b"fo"]);
    let patterns = [
        "[a-z]google",
        "^x.*google",
        "[a-z ](goo)(gle)",
        "(?:foo|bar|baz)",
    ];
    for (regex, _) in four_ways(&patterns, &patterns) {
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
