//! A call over a batch takes no memory, and compiling with a caller's
//! huge class makes no copy of it: with `--cfg count_allocations` the test
//! links the allocator of `alloc-count`, which counts each thread's
//! allocations and their bytes; without it, as in the crate's package
//! alone, the same calls run uncounted.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use pg_regex::{CallError, Captures, Cases, Class, Classes, Options, Regex, Replacement};

#[cfg(count_allocations)]
use alloc_count::{allocated_bytes, allocations};

/// No allocation is counted without the allocator of `alloc-count`.
#[cfg(not(count_allocations))]
fn allocations() -> usize {
    0
}

/// No byte is counted without the allocator of `alloc-count`.
#[cfg(not(count_allocations))]
fn allocated_bytes() -> usize {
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

/// The nine classes of `C`, by its table of ASCII, as a caller gives
/// them for a pattern with classes under `C`.
fn c_classes() -> Vec<(Class, Vec<(char, char)>)> {
    type Test = fn(char) -> bool;
    let tests: [(Class, Test); 9] = [
        (Class::Alnum, |c| c.is_ascii_alphanumeric()),
        (Class::Alpha, |c| c.is_ascii_alphabetic()),
        (Class::Digit, |c| c.is_ascii_digit()),
        (Class::Graph, |c| c.is_ascii_graphic()),
        (Class::Lower, |c| c.is_ascii_lowercase()),
        (Class::Print, |c| c.is_ascii_graphic() || c == ' '),
        (Class::Punct, |c| c.is_ascii_punctuation()),
        (Class::Space, |c| matches!(c, '\t'..='\r' | ' ')),
        (Class::Upper, |c| c.is_ascii_uppercase()),
    ];
    tests
        .into_iter()
        .map(|(class, test)| {
            let mut ranges: Vec<(char, char)> = Vec::new();
            for c in ('\u{1}'..='\u{7f}').filter(|&c| test(c)) {
                match ranges.last_mut() {
                    Some(last) if u32::from(last.1) + 1 == u32::from(c) => last.1 = c,
                    _ => ranges.push((c, c)),
                }
            }
            (class, ranges)
        })
        .collect()
}

/// The patterns compiled the four ways: with their groups and without
/// them, `with_groups` and `without_groups`, each with regard to case and
/// without it, by the rows and the classes of `C`; each with whether a
/// budget of one step may answer the first string, as for a pattern read
/// without regard to case, or for any where `loose`.
fn four_ways(with_groups: &[&str], without_groups: &[&str], loose: bool) -> Vec<(Regex, bool)> {
    let rows = ascii_rows();
    let cases = Cases::new(&rows).unwrap();
    let c = c_classes();
    let classes = c.iter().fold(Classes::new(), |classes, (class, ranges)| {
        classes.with(*class, ranges).unwrap()
    });
    let plain = Options::new().classes(classes);
    let ignoring = plain.case_insensitive(cases);
    let groups = with_groups.iter().flat_map(|pattern| {
        [
            (Regex::with_options(pattern, plain), loose),
            (Regex::with_options(pattern, ignoring), true),
        ]
    });
    let tests = without_groups.iter().flat_map(|pattern| {
        [
            (
                Regex::with_options(pattern, plain.without_groups(true)),
                loose,
            ),
            (
                Regex::with_options(pattern, ignoring.without_groups(true)),
                true,
            ),
        ]
    });
    groups
        .chain(tests)
        .map(|(regex, loose)| (regex.unwrap(), loose))
        .collect()
}

/// Matching and replacing take no memory, for calls that succeed and calls
/// refused for a scratch area, slots or a buffer too small, or stopped by
/// their budget, with patterns compiled the four ways, with classes among
/// them.
#[test]
fn a_call_takes_no_memory() {
    let haystacks: [&[u8]; 4] = [b"http://www.example.com/a", b"", b"ftp://x/", &[0xff; 100]];
    let mut regexes = four_ways(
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
        false,
    );
    regexes.extend(four_ways(
        &[
            r"^(\w+)://(?:www\.)?([^/]+)/",
            r"^\s*(\d+)\s+(\w+)",
            r"[\w.-]+@[\w.-]+",
            r"(\W+)(\w*)$",
            "[[:upper:]][[:lower:]]+",
            "[^[:alnum:][:blank:]]",
            // Anchors anywhere, whose walks read the bytes beside them.
            r"^\s+|\s+$",
            r"(^|/)(\w+)",
            "x(,|$)",
            // The bounds of a word, by the classes of `C`.
            r"\yexample\y",
            r"(\w+)\M",
            r"[[:<:]]w\Y",
        ],
        &[
            r"(\d)+",
            "[[:punct:]]|(\\s)",
            r"(www\.)?\w+",
            r"(^)+\w",
            "(?:^a)*b",
            r"(\y\w)+",
        ],
        true,
    ));
    for (regex, loose) in &regexes {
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
            let most = if *loose { within } else { 0 };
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
                Ok(Some(answer)) => {
                    assert_eq!(answer.matched(), Ok(true), "a match given is a match")
                }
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
/// the four ways, with classes among them.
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
    let mut regexes = four_ways(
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
        false,
    );
    regexes.extend(four_ways(
        &[
            r"\d+",
            r"\w*",
            "[[:alpha:]]+",
            r"(\S)(\s)",
            r"x\W*z|x",
            r"^\s+|\s+$",
            r"(^|/)\w+",
            "(,|$)",
            "^|$",
            // The bounds of a word, `\Y` between the bytes of a character
            // among them.
            r"\y\w+\y",
            r"\Y",
            r"[[:<:]]\w",
        ],
        &[r"(\d|\s)+", r"(\w)|(\D)", r"(^)+\w", r"(\Y.)+"],
        true,
    ));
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
    let classes = [r"[\w]google", r"^x\s.*google", r"(\w)(?:oo)(\S+)"];
    let readings = four_ways(&patterns, &patterns, false)
        .into_iter()
        .chain(four_ways(&classes, &classes, true));
    for (regex, _) in readings {
        let mut scratch = vec![0; Regex::scratch_words(10)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        quiet(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX }))
            .unwrap();
    }
}

/// Strings given up past ASCII take no memory: patterns with the bounds
/// of a word by the classes of `C` but an `alnum` that holds `é`, over a
/// batch of strings of ASCII, strings with `é` that a search walks and is
/// given up, and bytes past ASCII that are no UTF-8, by the first match,
/// from a start, one string alone, every match and its replacement, and
/// the sizing and the write of the answers, which fail on an answer given
/// up and succeed on those kept.
#[test]
fn strings_given_up_take_no_memory() {
    let mut c = c_classes();
    c[0].1.push(('é', 'é'));
    let classes = c.iter().fold(Classes::new(), |classes, (class, ranges)| {
        classes.with(*class, ranges).unwrap()
    });
    let haystacks: [&[u8]; 4] = [
        b"an example.",
        "\u{e9} example wx".as_bytes(),
        &[0xff; 20],
        b"wx",
    ];
    let patterns = [r"\yexample\y", r"(\w+)\M", r"[[:<:]]w\Y"];
    for pattern in patterns {
        for without_groups in [false, true] {
            let options = Options::new()
                .without_groups(without_groups)
                .classes(classes);
            let regex = Regex::with_options(pattern, options).unwrap();
            let mut scratch = vec![u64::MAX; Regex::scratch_words(100)];
            let mut answers = [Captures::default(); 4];
            let found = quiet(|| {
                regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            });
            assert_eq!(found, Ok(4));
            assert_eq!(answers[1].matched(), Err(CallError::GaveUp), "{pattern:?}");
            let alone = quiet(|| regex.find(haystacks[1], &mut scratch, &mut { u64::MAX }));
            assert_eq!(alone, Err(CallError::GaveUp));
            let mut from = [Captures::default(); 4];
            let found = quiet(|| {
                regex.find_batch_from(&haystacks, 1, &mut scratch, &mut from, &mut { u64::MAX })
            });
            assert_eq!(found, Ok(4));
            let errors = every(&regex, &haystacks, 0, &mut { u64::MAX });
            assert!(errors.contains(&CallError::GaveUp), "{pattern:?}");
            let replacement = Replacement::new(r"[\1\&\\x]");
            for &hay in &haystacks {
                let mut budget = u64::MAX;
                let replaced = quiet(|| {
                    replacement.replace_every(&regex, hay, 0, &mut scratch, &mut budget, |_| {})
                });
                assert!(replaced.is_ok() || replaced == Err(CallError::GaveUp));
            }
            let sized = quiet(|| replacement.length(&haystacks, &answers, &mut { u64::MAX }));
            assert_eq!(sized, Err(CallError::GaveUp));
            let mut buffer = [0; 64];
            let mut ends = [0; 4];
            let written = quiet(|| {
                replacement.write(&haystacks, &answers, 0, &mut buffer, &mut ends, &mut {
                    u64::MAX
                })
            });
            assert_eq!(written, Err(CallError::GaveUp));
            let (kept, answers): (Vec<&[u8]>, Vec<Captures>) = haystacks
                .iter()
                .zip(answers)
                .filter(|(_, answer)| answer.matched().is_ok())
                .unzip();
            assert!(kept.contains(&haystacks[0]), "{pattern:?}");
            let (length, _) =
                quiet(|| replacement.length(&kept, &answers, &mut { u64::MAX })).unwrap();
            quiet(|| {
                replacement.write(&kept, &answers, length, &mut buffer, &mut ends, &mut {
                    u64::MAX
                })
            })
            .unwrap();
        }
    }
}

/// An allocation under [`quiet`] fails the test.
#[cfg(count_allocations)]
#[test]
#[should_panic(expected = "took memory")]
fn an_allocation_of_a_call_is_seen() {
    quiet(|| std::hint::black_box(vec![0_u8; 8]));
}

/// A class of a caller's whose ranges pass the limit of ranges by far is
/// refused before they are read: compiling `x\d`, `x[\d]` and a bracket
/// expression of 499 `\W` by a class of half a million ranges, 4 MB,
/// asks for the parser's own few kilobytes, 28 KiB for the longest, its
/// characters, and no copy of the class.
#[test]
fn a_huge_class_is_not_copied() {
    // Far below one copy of the class, with room above what the
    // refusals ask for.
    const MOST: usize = 64 << 10;
    let huge: Vec<(char, char)> = (0..500_000)
        .map(|at| {
            let c = char::from_u32(0x1_0000 + 2 * at).unwrap();
            (c, c)
        })
        .collect();
    let many = format!("[{}]", r"\W".repeat(499));
    for (class, pattern) in [
        (Class::Digit, r"x\d"),
        (Class::Digit, r"x[\d]"),
        (Class::Alnum, many.as_str()),
    ] {
        let classes = Classes::new().with(class, &huge).unwrap();
        let before = allocated_bytes();
        let compiled = Regex::with_options(pattern, Options::new().classes(classes));
        let bytes = allocated_bytes() - before;
        assert!(compiled.is_err(), "{pattern:?}");
        assert!(bytes <= MOST, "{pattern:?}: {bytes} bytes");
    }
}
