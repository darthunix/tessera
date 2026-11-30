//! The count of a call's work, in the tests and under the feature
//! `model`: the steps of the automata and the words of the scratch area
//! cleared, so that the tests hold a call to the bound the crate promises.
//! A build without either counts nothing and has none of this module.

use core::cell::Cell;

use crate::{Regex, Replacement};

/// Work counted on one thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Steps of the automata: a byte read, or the end of a piece.
    pub steps: u64,
    /// Words of the scratch area cleared.
    pub words: u64,
}

std::thread_local! {
    /// The work counted on this thread so far.
    static COUNT: Cell<Count> = const { Cell::new(Count { steps: 0, words: 0 }) };
}

/// Adds work to this thread's count.
pub(crate) fn add(steps: usize, words: usize) {
    COUNT.with(|count| {
        let Count {
            steps: all_steps,
            words: all_words,
        } = count.get();
        count.set(Count {
            steps: all_steps + steps as u64,
            words: all_words + words as u64,
        });
    });
}

/// Runs `calls` and gives their result with the work they did on this
/// thread.
pub fn counted<T>(calls: impl FnOnce() -> T) -> (T, Count) {
    let before = COUNT.with(Cell::get);
    let out = calls();
    let after = COUNT.with(Cell::get);
    (
        out,
        Count {
            steps: after.steps - before.steps,
            words: after.words - before.words,
        },
    )
}

/// The most work the crate promises for a call of `regex` over
/// `haystacks`: each of its walks over a string takes a step a byte and
/// one at the end, and each concatenation clears the words of a string's
/// bits once.
#[must_use]
pub fn bound(regex: &Regex, haystacks: &[&[u8]]) -> Count {
    let (walks, concats) = regex.engine.walks();
    let bytes: u64 = haystacks.iter().map(|hay| hay.len() as u64 + 1).sum();
    let words: u64 = haystacks
        .iter()
        .map(|hay| Regex::scratch_words(hay.len()) as u64)
        .sum();
    Count {
        steps: walks * bytes,
        words: concats * words,
    }
}

/// The most steps the crate promises for a call of `replacement` over
/// `strings` strings that writes `written` bytes: a step a byte written,
/// and, for each string, a step and one for each part of the replacement,
/// once to find the length and once to write.
#[must_use]
pub fn replacement_bound(replacement: &Replacement, strings: usize, written: usize) -> u64 {
    written as u64 + 2 * strings as u64 * (1 + replacement.parts() as u64)
}

#[cfg(test)]
mod tests {
    use super::{Count, bound, counted, replacement_bound};
    use crate::{Captures, Regex, Replacement};

    /// The work of one call over `haystacks`, its scratch area left as
    /// full as it can be, held to the bound.
    fn work(pattern: &str, haystacks: &[&[u8]]) -> Count {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![crate::Captures::default(); haystacks.len()];
        let (done, count) = counted(|| regex.find_batch(haystacks, &mut scratch, &mut answers));
        done.expect("room enough");
        let most = bound(&regex, haystacks);
        assert!(
            count.steps <= most.steps && count.words <= most.words,
            "{pattern:?}: {count:?} past {most:?}"
        );
        count
    }

    /// The count is the walks' bytes and ends, and the words cleared.
    #[test]
    fn the_count_of_a_call() {
        // Back from the end over 4 bytes and the start, then forward
        // from 0 the same.
        assert_eq!(
            work("a*", &[b"aaaa"]),
            Count {
                steps: 10,
                words: 0
            }
        );
        // Forward from 0, dead at its second byte.
        assert_eq!(work("^ab", &[b"axxx"]), Count { steps: 2, words: 0 });
        // Back from the end, dead at its second byte from the end.
        assert_eq!(work("ab$", &[b"xxxb"]), Count { steps: 2, words: 0 });
        // Both anchors and a concatenation on top: its two walks over
        // the string, and the word of its bits cleared.
        assert_eq!(work("^(a)(b)$", &[b"ab"]), Count { steps: 6, words: 1 });
        // A string of 64 bytes has 65 positions, two words.
        let long = [b'a'; 64];
        assert_eq!(work("^(a*)(a*)$", &[&long]).words, 2);
        // A match that starts inside the string: back over all 4 bytes
        // and the start, then forward from 2 over 2 and the end.
        assert_eq!(work("ab", &[b"xxab"]), Count { steps: 8, words: 0 });
        // A division of a piece from 1 to 3, both its walks to the
        // piece's other end: back over all 3 bytes and the start, 4;
        // forward from 1, 3; the right side back to 1, 3; the left side
        // forward to 3, 3.
        assert_eq!(
            work("(a)(b)", &[b"xab"]),
            Count {
                steps: 13,
                words: 1
            }
        );
        // Pieces that start past 0, a match seen a byte late: the two
        // searches, 6 steps each; the root's right side back over all 5
        // bytes and the start, 6, its left side forward over `xaa`, dead
        // at the third byte, 3; the inner concatenation over 1 to 5, its
        // right side back over `baa`, dead at the third, 3, its left side
        // over all 4 bytes and the end, 5; a word cleared by each
        // concatenation.
        assert_eq!(
            work("x(a*)(b)", &[b"xaaab"]),
            Count {
                steps: 29,
                words: 2
            }
        );
    }

    /// Strings with nothing to read cost a step a walk each. Where every
    /// part matches the empty string, every walk and every division is
    /// made, and the count is the bound: two and three concatenations,
    /// one of them in a left side.
    #[test]
    fn a_batch_of_empty_strings() {
        let empty: [&[u8]; 64] = [b""; 64];
        for pattern in ["(a*)(b*)(c*)(d*)", "((a*)(b*))((c*)(d*))", "^(a*)(b*)(c*)$"] {
            let regex = Regex::new(pattern).expect("a pattern the crate takes");
            assert_eq!(work(pattern, &empty), bound(&regex, &empty), "{pattern:?}");
        }
        for pattern in [
            r"^https?://(?:www\.)?([^/]+)/.*$",
            "(a*)(b*)",
            "a",
            "^a*$",
            "(a)(b)(c)",
            "x*",
        ] {
            work(pattern, &empty);
        }
    }

    /// A long string before short ones costs them nothing: a division
    /// clears only its piece's words.
    #[test]
    fn a_long_string_among_short_ones() {
        let long = [b"a".repeat(10_000), b"b".to_vec()].concat();
        let short: Vec<&[u8]> = vec![b"ab"; 63];
        let batch: Vec<&[u8]> = std::iter::once(long.as_slice())
            .chain(short.iter().copied())
            .collect();
        for pattern in [
            "(a*)(a*)b",
            "^(a+)(b?)$",
            "(a)(b)",
            r"^https?://(?:www\.)?([^/]+)/.*$",
        ] {
            let alone = work(pattern, &[&long]);
            let shorts = work(pattern, &short);
            let both = work(pattern, &batch);
            assert_eq!(
                both,
                Count {
                    steps: alone.steps + shorts.steps,
                    words: alone.words + shorts.words,
                },
                "{pattern:?}"
            );
        }
    }

    /// The work of writing `replacement` over `haystacks` matched by
    /// `pattern`, held to the bound, and the bytes written.
    fn replacing(pattern: &str, replacement: &str, haystacks: &[&[u8]]) -> (Count, usize) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![0; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        regex
            .find_batch(haystacks, &mut scratch, &mut answers)
            .expect("room enough");
        let replacement = Replacement::new(replacement);
        let length = replacement
            .length(haystacks, &answers)
            .expect("slots enough");
        let mut buffer = vec![0; length];
        let mut ends = vec![0; haystacks.len()];
        let (done, count) =
            counted(|| replacement.write(haystacks, &answers, &mut buffer, &mut ends));
        done.expect("a buffer of the length");
        let most = replacement_bound(&replacement, haystacks.len(), length);
        assert!(
            count.steps <= most && count.words == 0,
            "{replacement:?}: {count:?} past {most}"
        );
        (count, length)
    }

    /// A replacement that writes nothing costs a step a string and one a
    /// part, twice; strings with no match a step each, twice.
    #[test]
    fn replacements_that_write_nothing() {
        let empty: [&[u8]; 64] = [b""; 64];
        for (replacement, steps) in [("", 128), (r"\5", 256), (r"\1\&", 384)] {
            assert_eq!(
                replacing("a*", replacement, &empty),
                (Count { steps, words: 0 }, 0),
                "{replacement:?}"
            );
        }
        assert_eq!(
            replacing("b", r"\&\&", &empty),
            (
                Count {
                    steps: 128,
                    words: 0
                },
                0
            )
        );
    }

    /// The bytes written are steps too.
    #[test]
    fn replacements_that_write() {
        let haystacks: [&[u8]; 3] = [b"http://www.example.com/a", b"ftp://x/", b""];
        let (count, written) = replacing(r"^https?://(?:www\.)?([^/]+)/.*$", r"\1", &haystacks);
        // `example.com` and the two strings without a match, 19 bytes;
        // each string a step to find the length and one to write, and the
        // matched one a step more each time for its one part.
        assert_eq!(
            (count, written),
            (
                Count {
                    steps: 19 + 6 + 2,
                    words: 0
                },
                19
            )
        );
        let long = b"ab".repeat(2048);
        replacing("(a)(b)", r"\2\1\&\&x", &[&long, b"ab", b""]);
    }

    /// Patterns and strings that make engines that backtrack take time
    /// exponential or quadratic in the length stay within the bound.
    #[test]
    fn patterns_slow_for_backtracking() {
        for length in [16, 256, 4096] {
            let a = b"a".repeat(length);
            let x = b"x".repeat(length);
            let b_then_a = [b"b".to_vec(), b"a".repeat(length)].concat();
            let cases: [(&str, &[u8]); 8] = [
                ("(?:a+)+b", &a),
                ("(?:a|aa)*c", &a),
                ("(?:a*)*b", &a),
                ("(a*)(a*)(a*)b", &a),
                ("(a*)(a*)(a*)", &a),
                ("^(.*)a*ba*$", &b_then_a),
                ("(?:x+x+)+y", &x),
                (".*.*.*=.*", &x),
            ];
            for (pattern, hay) in cases {
                work(pattern, &[hay]);
            }
        }
    }
}
