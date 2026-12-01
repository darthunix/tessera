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
        // Forward from 0, dead at its second byte; the literal `ab` is
        // not compared at the start, as no check of a held literal
        // follows.
        assert_eq!(work("^ab", &[b"axxx"]), Count { steps: 2, words: 0 });
        // Back from the end, dead at its second byte from the end: with
        // `$` and no `^` no literal is looked for first.
        assert_eq!(work("ab$", &[b"xxxb"]), Count { steps: 2, words: 0 });
        // The common start `http` compared before the check of the held
        // literal `yandex`: refused there, its four bytes and one; passed,
        // 5, and `yandex` looked for over all 8 bytes and one, 9.
        assert_eq!(work("^http.*yandex", &[b"ftp://x"]).steps, 5);
        assert_eq!(work("^http.*yandex", &[b"http://x"]).steps, 14);
        // The comparison and the check are each a scan of the bound:
        // `^ab.*c` over `abc`, the comparison of `ab`, 3, `c` found at 2,
        // 3, and the walk, 4, past two walks of the string.
        assert_eq!(work("^ab.*c", &[b"abc"]).steps, 10);
        // Both anchors and a concatenation on top: its two walks over
        // the string, and the word of its bits cleared.
        assert_eq!(work("^(a)(b)$", &[b"ab"]), Count { steps: 6, words: 1 });
        // A string of 64 bytes has 65 positions, two words.
        let long = [b'a'; 64];
        assert_eq!(work("^(a*)(a*)$", &[&long]).words, 2);
        // A match that starts inside the string: the search of the
        // candidates to 2, 2, which also tells the literal every match
        // holds is there; the walk from the candidate over 2 and the end,
        // 3, which gives the end.
        assert_eq!(work("ab", &[b"xxab"]), Count { steps: 5, words: 0 });
        // A division of a piece from 1 to 3, both its walks to the
        // piece's other end: the search to the candidate, 1, and its walk,
        // 3; the right side back to 1, 3; the left side forward to 3, 3.
        assert_eq!(
            work("(a)(b)", &[b"xab"]),
            Count {
                steps: 10,
                words: 1
            }
        );
        // Pieces that start past 0, a match seen a byte late: the
        // literal every match holds, `x`, found at 0, 1; the two
        // searches, 6 steps each; the root's right side back over all 5
        // bytes and the start, 6, its left side forward over `xaa`, dead
        // at the third byte, 3; the inner concatenation over 1 to 5, its
        // right side back over `baa`, dead at the third, 3, its left side
        // over all 4 bytes and the end, 5; a word cleared by each
        // concatenation.
        assert_eq!(
            work("x(a*)(b)", &[b"xaaab"]),
            Count {
                steps: 30,
                words: 2
            }
        );
    }

    /// A batch drops the check of the literal every match holds once
    /// it refused none of the first sixteen strings, and keeps it once it
    /// refused one. `[a-z]google`, whose starts are too many to search:
    /// `agoogle`, 18 steps, the literal found at 1, 2, the walk from the
    /// end over 7 bytes and the start, 8, forward from 0, 8; `google`,
    /// with no match, 7 by the walk from the end and 1 more with the
    /// check, the literal found at 0; `xxxx`, refused by the check, 5.
    #[test]
    fn the_check_of_the_literal_in_a_batch() {
        let mut dropped: Vec<&[u8]> = vec![b"agoogle"; 16];
        dropped.extend([&b"google"[..]; 4]);
        assert_eq!(work("[a-z]google", &dropped).steps, 16 * 18 + 4 * 7);
        let mut kept: Vec<&[u8]> = vec![b"xxxx"];
        kept.extend(dropped);
        assert_eq!(work("[a-z]google", &kept).steps, 5 + 16 * 18 + 4 * 8);
        // Strings refused by the comparison at the start are not of the
        // sixteen: the check is still made on `http://x` after sixteen
        // `ftp://x`, 5 each, then 14.
        let mut refused: Vec<&[u8]> = vec![b"ftp://x"; 16];
        refused.push(b"http://x");
        assert_eq!(work("^http.*yandex", &refused).steps, 16 * 5 + 14);
        // The comparison at the start goes with the check it comes
        // before: `httpyandex`, the comparison, 5, `yandex` found at 4, 5,
        // and the walk, 11; past the sixteenth, the walk alone.
        let passing: Vec<&[u8]> = vec![b"httpyandex"; 20];
        assert_eq!(work("^http.*yandex", &passing).steps, 16 * 21 + 4 * 11);
    }

    /// The candidates' walks stop where their budget, the string's length
    /// and one, runs out, and the start is then found from the end, down
    /// to the first candidate not refused. The literal every match holds,
    /// `a`, is that of the starts, so the search of the candidates tells
    /// it, and no other literal is held. `a[^z]*[yw]` over `aza`, 10 bytes
    /// and `y`, 14 bytes: the walk from the candidate at 0 dead at its
    /// second byte, 2; the search to the candidate at 2, 1; its walk over
    /// all 12 bytes with the budget left, 12, the end of input past it;
    /// the walk from the end down to 2, 13; forward from 2, 13. Over `a`,
    /// 10 bytes, `za`, 60 bytes and `y`, 74 bytes: the walk from 0 dead at
    /// `z`, 12; the search to 12, 11; the walk from 12 cut after the 52
    /// steps left; from the end down to 12, 63; forward from 12, 63.
    #[test]
    fn candidates_past_the_budget() {
        let after = format!("aza{}y", "x".repeat(10));
        assert_eq!(work("a[^z]*[yw]", &[after.as_bytes()]).steps, 41);
        let inside = format!("a{}za{}y", "x".repeat(10), "x".repeat(60));
        assert_eq!(work("a[^z]*[yw]", &[inside.as_bytes()]).steps, 201);
        // `aax`: the walk from 0 over all 3 bytes and the end, 4, which
        // spends the budget; the search from 1 with none left, 0; from
        // the end down to 1, 3.
        assert_eq!(work("a[^z]*[yw]", &[b"aax"]).steps, 7);
        // `azaxy`: the walk dead at `z`, 2; the search to 2, 1; the walk
        // from 2 cut after the 3 steps left; from the end down to 2, 4;
        // forward from 2, 4.
        assert_eq!(work("a[^z]*[yw]", &[b"azaxy"]).steps, 14);
        // `azayz`: the walk dead at `z`, 2; the search to the next
        // candidate, a byte past the last, at 2, 1; its walk over the
        // last 3 bytes, the match to 4 seen at the last `z`, the end of
        // input cut by the budget, 3: the start is known; forward from 2,
        // 4.
        assert_eq!(work("a[^z]*[yw]", &[b"azayz"]).steps, 10);
    }

    /// A candidate found in the span the budget leaves is the leftmost
    /// only where no literal that begins before it can run past the span;
    /// else the start is found from the end. `(?:xxx[^z]*Y|...|bcd)`, whose
    /// longest literal is of 16 bytes: over `xxbcd`, no span cut, the
    /// search to 2, 2, and the walk, 4; over `xxxz`, 2 bytes, `bcd` and 15
    /// bytes, the walk from 0 dead at `z`, 4, the span to 22 cut but `bcd`
    /// at 6 with 16 bytes of room, so the search, 5, and the walk dead a
    /// byte past the match, 5; over `xxxzzabcdefghijklmnop`, the walk from
    /// 0, 4, the span to 19 where `bcd` at 6 has too little room, the
    /// search over it, 18, from the end down to 1, 21, forward from 5, 17.
    #[test]
    fn longer_literals_past_the_budget() {
        let pattern = "(?:xxx[^z]*Y|abcdefghijklmnop|bcd)";
        assert_eq!(work(pattern, &[b"xxbcd"]).steps, 6);
        let room = format!("xxxzyybcd{}", "y".repeat(15));
        assert_eq!(work(pattern, &[room.as_bytes()]).steps, 14);
        assert_eq!(work(pattern, &[b"xxxzzabcdefghijklmnop"]).steps, 60);
    }

    /// A match from a literal to the end takes one walk: `ab[^z]*` over
    /// `ab` and 20 bytes, the search of the candidates, which tells the
    /// literal every match holds, at 0, 0, and the walk from the
    /// candidate over all 22 bytes and the end, 23.
    #[test]
    fn a_candidate_that_runs_to_the_end() {
        let hay = format!("ab{}", "x".repeat(20));
        assert_eq!(
            work("ab[^z]*", &[hay.as_bytes()]),
            Count {
                steps: 23,
                words: 0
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
    /// clears only its piece's words. A batch's steps are those of its
    /// strings apart, less the checks it drops and more those it keeps.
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
            // No more steps than the strings apart here: the batch drops
            // the check of the literal every match holds after sixteen
            // strings, and no string is refused.
            assert!(
                both.steps <= alone.steps + shorts.steps
                    && both.words == alone.words + shorts.words,
                "{pattern:?}: {both:?} past {alone:?} and {shorts:?}"
            );
        }
        // A string the check refuses keeps the check for those after it,
        // which a batch of them alone drops: `[a-z]google` over 64 `x`,
        // refused after its 64 bytes and the end, then 20 `agoogle`, 18
        // each with the check and 16 without, more steps together than
        // apart, within the bound still.
        let refused = [b'x'; 64];
        let matched: Vec<&[u8]> = vec![b"agoogle"; 20];
        let together: Vec<&[u8]> = std::iter::once(&refused[..])
            .chain(matched.iter().copied())
            .collect();
        let apart = work("[a-z]google", &[&refused]).steps + work("[a-z]google", &matched).steps;
        assert_eq!(apart, 65 + 16 * 18 + 4 * 16);
        assert_eq!(work("[a-z]google", &together).steps, 65 + 20 * 18);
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
