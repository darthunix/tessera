//! The count of a call's work, in the tests and under the feature
//! `model`: the steps of the automata and the words of the scratch area
//! cleared or passed looking down them for candidates, so that the tests
//! hold a call to the bound the crate promises. Every build charges the
//! same steps and words to the budget of a call; this count adds them up
//! on each thread, and a build without the tests or the feature has none
//! of this module.

use core::cell::Cell;

use crate::{Regex, Replacement};

/// Work counted on one thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Steps of the automata: a byte read, or the end of a piece.
    pub steps: u64,
    /// Words of the scratch area cleared, and passed looking down them
    /// for candidates.
    pub words: u64,
}

std::thread_local! {
    /// The work counted on this thread so far.
    static COUNT: Cell<Count> = const { Cell::new(Count { steps: 0, words: 0 }) };
}

/// Adds work to this thread's count.
pub(crate) fn add(steps: u64, words: u64) {
    COUNT.with(|count| {
        let Count {
            steps: all_steps,
            words: all_words,
        } = count.get();
        count.set(Count {
            steps: all_steps + steps,
            words: all_words + words,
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
/// one at the end, and each concatenation passes twice at most over the
/// words of a string's bits, to clear them and to look down them for
/// candidates, which are counted over the strings together, a word for
/// each 64 of their bytes and one a string, as `find_batch` counts them
/// to know whether a budget covers the call.
#[must_use]
pub fn bound(regex: &Regex, haystacks: &[&[u8]]) -> Count {
    let (walks, passes) = regex.engine.walks();
    let bytes: u64 = haystacks.iter().map(|hay| hay.len() as u64 + 1).sum();
    let strings = haystacks.len() as u64;
    let words = (bytes - strings) / 64 + strings;
    Count {
        steps: walks * bytes,
        words: passes * words,
    }
}

/// The most work the crate promises for every match of `regex` over a
/// string of `length` bytes that has `matches` of them, at most `length +
/// 1`, from any start: the count of the characters before the start, the
/// check of a held literal, the scans of the literals a match begins with,
/// the walks from them and the walk back that marks the starts, and the
/// check for a byte past ASCII of a pattern that gives strings up, each a
/// walk of the string at most; the walks to the ends, within the string's
/// budget of them and one walk; for each concatenation, three walks of the
/// bytes the matches take and three steps a match; and the words of the
/// marks cleared and passed looking up them, and for each concatenation
/// those of its pieces cleared and passed looking down them, twice the
/// string's words and a word a match.
#[must_use]
pub fn every_bound(regex: &Regex, length: usize, matches: usize) -> Count {
    let (allowance, concats, checks) = regex.engine.every();
    let walk = length as u64 + 1;
    let matches = matches as u64;
    let words = Regex::scratch_words(length) as u64;
    Count {
        steps: (5 + checks + allowance + 1) * walk + 3 * concats * (length as u64 + matches),
        words: 2 * words + concats * (2 * words + matches),
    }
}

/// The most steps the crate promises for a sizing or a write of
/// `replacement` over `strings` strings whose replaced strings are
/// `written` bytes: a step a byte, and for each string a step and one for
/// each part of the replacement. Of every match replaced, the steps of the
/// replacement past those of the search, `strings` the matches replaced
/// and `written` the bytes given.
#[must_use]
pub fn replacement_bound(replacement: &Replacement, strings: usize, written: usize) -> u64 {
    written as u64 + strings as u64 * (1 + replacement.parts() as u64)
}

/// The budget of the replacement of every match of a string of `length`
/// bytes, the most steps its matches and the parts of `replacement` take
/// together: 64 a byte and one, and the parts of one match, so that the
/// replacement of one match always fits.
#[must_use]
pub fn every_replacement_bound(replacement: &Replacement, length: usize) -> u64 {
    64 * (length as u64 + 1) + replacement.parts() as u64
}

#[cfg(test)]
mod tests {
    use super::{Count, bound, counted, every_bound, every_replacement_bound, replacement_bound};
    use crate::{CallError, Captures, Regex, Replacement};

    /// The work of one call over `haystacks`, its scratch area left as
    /// full as it can be, held to the bound.
    fn work(pattern: &str, haystacks: &[&[u8]]) -> Count {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        bounded(&regex, pattern, haystacks)
    }

    /// The work of one call of `regex`, compiled from `pattern`, as
    /// [`work`].
    fn bounded(regex: &Regex, pattern: &str, haystacks: &[&[u8]]) -> Count {
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![crate::Captures::default(); haystacks.len()];
        let mut budget = u64::MAX;
        let (done, count) =
            counted(|| regex.find_batch(haystacks, &mut scratch, &mut answers, &mut budget));
        assert_eq!(done, Ok(haystacks.len()), "{pattern:?}: room enough");
        // The budget is charged the steps and the words the tests count.
        assert_eq!(u64::MAX - budget, count.steps + count.words, "{pattern:?}");
        let most = bound(regex, haystacks);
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
        // Both anchors and a concatenation on top: its left side forward
        // over the string and the end, 3, the right side from the one
        // candidate, 1, over a byte and the end, 2; the word of its bits
        // cleared.
        assert_eq!(work("^(a)(b)$", &[b"ab"]), Count { steps: 5, words: 1 });
        // A string of 64 bytes has 65 positions, two words.
        let long = [b'a'; 64];
        assert_eq!(work("^(a*)(a*)$", &[&long]).words, 2);
        // A match that starts inside the string: the search of the
        // candidates to 2, 2, which also tells the literal every match
        // holds is there; the walk from the candidate over 2 and the end,
        // 3, which gives the end.
        assert_eq!(work("ab", &[b"xxab"]), Count { steps: 5, words: 0 });
        // A division of a piece from 1 to 3: the search to the
        // candidate, 1, and its walk, 3; the left side forward to 3, 3;
        // the right side from the candidate at 2, 2.
        assert_eq!(work("(a)(b)", &[b"xab"]), Count { steps: 9, words: 1 });
        // Pieces that start past 0, a match seen a byte late: the
        // literal every match holds, `x`, found at 0, 1; the two
        // searches, 6 steps each; the root's left side forward over `xaa`,
        // dead at the third byte, 3, its right side from the candidate at
        // 1 over all 4 bytes and the end, 5; the inner concatenation over
        // 1 to 5, its left side over all 4 bytes and the end, 5, its right
        // side from the last candidate, 4, over `b` and the end, 2; a word
        // cleared by each concatenation.
        assert_eq!(
            work("x(a*)(b)", &[b"xaaab"]),
            Count {
                steps: 28,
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

    /// A division tries the right side from the candidates down, as
    /// PostgreSQL does, its walks within one walk of the piece, each
    /// charged four steps more for its start, and past it walks the right
    /// side back from the end. `^(.*)a*ba*$` over `b` and 1 000 `a`,
    /// which PostgreSQL's order alone walks in steps of the square of the
    /// length: the literal `b` found at 0, 1; the left side forward over
    /// the 1 001 bytes and the end, 1 002; the right side from the
    /// candidates down, 40 walks of 1, 2 and on to 40, and 22 steps of the
    /// 41st, where the 1 006 steps are spent with the charges; back from
    /// the end to 0, the one start of the right side, 1 002. The 16 words
    /// of the piece cleared.
    #[test]
    fn a_division_past_its_budget() {
        let hay = format!("b{}", "a".repeat(1000));
        assert_eq!(
            work("^(.*)a*ba*$", &[hay.as_bytes()]),
            Count {
                steps: 1 + 1002 + 820 + 22 + 1002,
                words: 16
            }
        );
        let regex = Regex::new("^(.*)a*ba*$").unwrap();
        let mut scratch = vec![0; Regex::scratch_words(hay.len())];
        let answer = regex
            .find(hay.as_bytes(), &mut scratch, &mut { u64::MAX })
            .unwrap();
        assert_eq!((answer.get(0), answer.get(1)), (Some(0..1001), Some(0..0)));
    }

    /// A division of a piece that begins past 0, past its budget, whose
    /// walk back stops at a candidate inside the piece: `^xxxxx(.*)a*ba*$`
    /// over 5 `x`, 20 `c`, `b` and 100 `a`, 126 bytes. The comparison of
    /// the 5 `x`, 6, and `b` found at 25, 26; the root's left side dead at
    /// the seventh byte, 7, its right side from 5 over the 121 bytes and
    /// the end, 122; the inner piece from 5, its left side over the 121
    /// bytes and the end, 122, its right side from the candidates down,
    /// 12 walks of 1, 2 and on to 12, 78, which spend the 126 steps with
    /// their charges, and back from the end over the `a`, the `b` and a
    /// `c`, where the start at 25, a candidate, is seen, 102. Two words
    /// cleared by each division.
    #[test]
    fn a_division_inside_the_string_past_its_budget() {
        let pattern = "^xxxxx(.*)a*ba*$";
        let hay = format!("xxxxx{}b{}", "c".repeat(20), "a".repeat(100));
        assert_eq!(
            work(pattern, &[hay.as_bytes()]),
            Count {
                steps: 6 + 26 + 7 + 122 + 122 + 78 + 102,
                words: 4
            }
        );
        let regex = Regex::new(pattern).unwrap();
        let mut scratch = vec![0; Regex::scratch_words(hay.len())];
        let answer = regex
            .find(hay.as_bytes(), &mut scratch, &mut { u64::MAX })
            .unwrap();
        assert_eq!((answer.get(0), answer.get(1)), (Some(0..126), Some(5..25)));
    }

    /// A concatenation whose right side forward does not fit divides by
    /// two walks: `^x(.*)(y[a-z]{30})$`, whose root's right side forward
    /// would keep where each `y` of the last 31 bytes was, over `x`, 40
    /// `a`, `y` and 30 `a`, 72 bytes. The comparison of `x`, 2, and `y`
    /// found at 41, 42; the root's right side back from the end to the
    /// start, 73, its left side `x` dead at the third byte, 3; the inner
    /// piece from 1 in order, its left side over the 71 bytes and the
    /// end, 72, its right side from 72 down to 58, a step each and four
    /// for its start, 15, till the 76 steps are spent, and back from the
    /// end to the start at 41, a candidate, 32. Two words cleared by each
    /// division, and one passed looking down.
    #[test]
    fn a_division_by_two_walks() {
        let hay = format!("x{}y{}", "a".repeat(40), "a".repeat(30));
        assert_eq!(
            work("^x(.*)(y[a-z]{30})$", &[hay.as_bytes()]),
            Count {
                steps: 2 + 42 + 73 + 3 + 72 + 15 + 32,
                words: 5
            }
        );
    }

    /// The right side's walks from the candidates down, within their
    /// budget, look down the words of the bits: `^(.*)(x.{10})$` over 120
    /// `a`, `x` and 10 `a`, the literal `x` found at 120, 121; the left
    /// side over the 131 bytes and the end, 132; the right side from 131
    /// down to 121, a step each, 11, and from 120 over the 11 bytes and
    /// the end, 12, within the 136 steps with the charges. Three words
    /// cleared, one passed looking down from 128 to 127.
    #[test]
    fn candidates_looked_for_down_the_words() {
        let hay = format!("{}x{}", "a".repeat(120), "a".repeat(10));
        assert_eq!(
            work("^(.*)(x.{10})$", &[hay.as_bytes()]),
            Count {
                steps: 121 + 132 + 11 + 12,
                words: 4
            }
        );
        let regex = Regex::new("^(.*)(x.{10})$").unwrap();
        let mut scratch = vec![0; Regex::scratch_words(hay.len())];
        let answer = regex
            .find(hay.as_bytes(), &mut scratch, &mut { u64::MAX })
            .unwrap();
        assert_eq!(
            (answer.get(1), answer.get(2)),
            (Some(0..120), Some(120..131))
        );
    }

    /// A walk to the end stops a byte after a state from which every
    /// rest matches, whatever the width of the characters after it:
    /// `^abc.*` over `abc` and ten characters of one to four bytes, 4
    /// steps; `^.{2}.*`, the state reached after characters of several
    /// bytes, over `é€😀x`, 6, `😀😀é`, 9, and `xé€`, 4.
    #[test]
    fn walks_that_stop_where_every_rest_matches() {
        for tail in ["x", "é", "€", "😀"] {
            let hay = format!("abc{}", tail.repeat(10));
            assert_eq!(work("^abc.*", &[hay.as_bytes()]).steps, 4, "{tail}");
        }
        for (hay, steps) in [("é€😀x", 6), ("😀😀é", 9), ("xé€", 4)] {
            assert_eq!(work("^.{2}.*", &[hay.as_bytes()]).steps, steps, "{hay}");
        }
    }

    /// Q29's pattern over a URL: the comparison of `http`, 5, `://` found
    /// at 4, 5; the root's left side dead a byte past its end at 7, 9,
    /// its right side from 7 over the domain and `/`, stopped a byte
    /// later, 8; the inner piece's left side, dead a byte past the `/`,
    /// 8, its right side from the `/` at 13, 2. A word cleared by each
    /// division.
    #[test]
    fn q29_over_a_url() {
        assert_eq!(
            work(
                r"^https?://(?:www\.)?([^/]+)/.*$",
                &[b"http://ex.com/path/to/page"]
            ),
            Count {
                steps: 5 + 5 + 9 + 8 + 8 + 2,
                words: 2
            }
        );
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
    /// made but the walk back of each division, as the right side's walk
    /// from the one candidate takes it, and each division clears its word
    /// and looks down none: the bound less a walk and a word for each
    /// concatenation, of three, three and two, one in a left side.
    #[test]
    fn a_batch_of_empty_strings() {
        let empty: [&[u8]; 64] = [b""; 64];
        for (pattern, concats) in [
            ("(a*)(b*)(c*)(d*)", 3),
            ("((a*)(b*))((c*)(d*))", 3),
            ("^(a*)(b*)(c*)$", 2),
        ] {
            let regex = Regex::new(pattern).expect("a pattern the crate takes");
            let most = bound(&regex, &empty);
            assert_eq!(
                work(pattern, &empty),
                Count {
                    steps: most.steps - concats * 64,
                    words: most.words - concats * 64
                },
                "{pattern:?}"
            );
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
    /// `pattern`, held to the bound, and the bytes written. The sizing is
    /// charged the steps the tests count, and the write, given its length
    /// and the steps it took, takes the same steps and every string.
    fn replacing(pattern: &str, replacement: &str, haystacks: &[&[u8]]) -> (Count, usize) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![0; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        regex
            .find_batch(haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(replacement);
        let mut sizing = u64::MAX;
        let (done, sized) = counted(|| replacement.length(haystacks, &answers, &mut sizing));
        let (length, measured) = done.expect("slots enough");
        assert_eq!(measured, haystacks.len());
        assert_eq!(u64::MAX - sizing, sized.steps);
        let mut buffer = vec![0; length];
        let mut ends = vec![0; haystacks.len()];
        let mut writing = u64::MAX - sizing;
        let (done, count) = counted(|| {
            replacement.write(
                haystacks,
                &answers,
                length,
                &mut buffer,
                &mut ends,
                &mut writing,
            )
        });
        done.expect("a buffer of the length and the sizing's steps");
        assert_eq!((count, writing), (sized, 0), "{replacement:?}");
        let most = replacement_bound(&replacement, haystacks.len(), length);
        assert!(
            count.steps <= most && count.words == 0,
            "{replacement:?}: {count:?} past {most}"
        );
        (count, length)
    }

    /// A replacement that writes nothing costs a step a string and one a
    /// part, in its sizing and in its write; strings with no match a step
    /// each.
    #[test]
    fn replacements_that_write_nothing() {
        let empty: [&[u8]; 64] = [b""; 64];
        for (replacement, steps) in [("", 64), (r"\5", 128), (r"\1\&", 192)] {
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
                    steps: 64,
                    words: 0
                },
                0
            )
        );
    }

    /// The bytes written are steps too, as the bytes the sizing counts.
    #[test]
    fn replacements_that_write() {
        let haystacks: [&[u8]; 3] = [b"http://www.example.com/a", b"ftp://x/", b""];
        let (count, written) = replacing(r"^https?://(?:www\.)?([^/]+)/.*$", r"\1", &haystacks);
        // `example.com` and the two strings without a match, 19 bytes;
        // each string a step, and the matched one a step more for its one
        // part.
        assert_eq!(
            (count, written),
            (
                Count {
                    steps: 19 + 3 + 1,
                    words: 0
                },
                19
            )
        );
        let long = b"ab".repeat(2048);
        replacing("(a)(b)", r"\2\1\&\&x", &[&long, b"ab", b""]);
    }

    /// The strings a call of `pattern` answers of `haystacks` within
    /// `budget`, and its work, its steps and words together, which the
    /// budget is charged down to 0.
    fn within(pattern: &str, haystacks: &[&[u8]], budget: u64) -> (usize, u64) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        let mut left = budget;
        let (done, count) =
            counted(|| regex.find_batch(haystacks, &mut scratch, &mut answers, &mut left));
        let answered = done.expect("room enough");
        let work = count.steps + count.words;
        assert_eq!(left, budget.saturating_sub(work), "{pattern:?} at {budget}");
        (answered, work)
    }

    /// A budget that leaves nothing right before a unit of a first match
    /// does not start it, and the string is not finished; one that leaves
    /// a step runs it whole. Each kind of unit: the comparison of `http`,
    /// the bytes every match of `^http.*yandex` begins with, its first
    /// unit, 5 steps; the check of the held literal `yandex`, found at 7,
    /// 8; the search for the candidate of `ab` at 2 in `xxab`, 2; the walk
    /// from it over 2 bytes and the end, 3, the string's last unit; the
    /// clearing of the word of `^(a)(b)$` over `ab`, its first unit; and,
    /// for `^(.*)(x.{10})$` over 120 `a`, `x` and 10 `a`, the look down
    /// from 128 to 127, a word, after the check of `x`, 121, the three
    /// words cleared, the left side's walk, 132, and the right side's
    /// walks from 131 down to 128, a step each.
    #[test]
    fn a_budget_before_each_unit() {
        let candidates = format!("{}x{}", "a".repeat(120), "a".repeat(10));
        for (pattern, hay, before, unit, last) in [
            ("^http.*yandex", "http://yandex", 0, 5, false),
            ("^http.*yandex", "http://yandex", 5, 8, false),
            ("ab", "xxab", 0, 2, false),
            ("ab", "xxab", 2, 3, true),
            ("^(a)(b)$", "ab", 0, 1, false),
            ("^(.*)(x.{10})$", &candidates, 121 + 3 + 132 + 4, 1, false),
        ] {
            let haystacks = [hay.as_bytes()];
            assert_eq!(
                within(pattern, &haystacks, before),
                (0, before),
                "{pattern:?} with nothing left"
            );
            assert_eq!(
                within(pattern, &haystacks, before + 1),
                (usize::from(last), before + unit),
                "{pattern:?} with a step left"
            );
        }
        // A string alone, its budget spent: an error of its own.
        let regex = Regex::new("ab").expect("a pattern of the forms");
        assert_eq!(
            regex.find(b"xxab", &mut [0], &mut 2),
            Err(CallError::BudgetSpent)
        );
        assert!(regex.find(b"xxab", &mut [0], &mut 3).is_ok());
    }

    /// A budget of a call's whole work answers every string, also where
    /// the last unit does no step and so is not checked: the search for
    /// the literal of `a[^z]*[yw]` over nothing left of `xa`, past the
    /// walk from its candidate, and over the empty string; and the look
    /// down from the last candidate of `^(a*)(b)$` over `aaa`, with no word
    /// to pass: no check comes after a call's last step.
    #[test]
    fn a_budget_of_the_whole_work() {
        let cases: [(&str, &[&[u8]]); 4] = [
            ("a[^z]*[yw]", &[b"xa", b""]),
            ("^(a*)(b)$", &[b"aaa"]),
            (
                r"^https?://(?:www\.)?([^/]+)/.*$",
                &[b"http://ex.com/path/to/page", b"ftp://x/", b""],
            ),
            ("(a*)(b*)(c*)", &[b"aabbcc", b"cba", b""]),
        ];
        for (pattern, haystacks) in cases {
            let (answered, work) = within(pattern, haystacks, u64::MAX);
            assert_eq!(answered, haystacks.len(), "{pattern:?}");
            assert_eq!(
                within(pattern, haystacks, work),
                (haystacks.len(), work),
                "{pattern:?}"
            );
        }
        assert_eq!(within("a[^z]*[yw]", &[b"xa"], 3), (1, 3));
        // A string is not a step: the empty string, which no literal a
        // match begins with fits in, is answered with nothing left.
        assert_eq!(within("a[^z]*[yw]", &[b""], 0), (1, 0));
    }

    /// The sizing of `replacement` over `x` matched by `^x` within
    /// `budget`: the strings measured and the steps taken, which the
    /// budget is charged down to 0.
    fn sized(replacement: &str, budget: u64) -> (usize, u64) {
        let answers = [Regex::new("^x")
            .expect("a pattern of the forms")
            .find(b"x", &mut [0], &mut { u64::MAX })
            .expect("room enough")];
        let replacing = Replacement::new(replacement);
        let mut left = budget;
        let (done, count) = counted(|| replacing.length(&[b"x"], &answers, &mut left));
        let (length, measured) = done.expect("slots enough");
        assert_eq!(left, budget.saturating_sub(count.steps));
        if measured == 0 {
            assert_eq!(length, 0, "the length of no string");
        }
        (measured, count.steps)
    }

    /// The write of `replacement` over `x` matched by `^x`, given the
    /// length its sizing found, within `budget`: its result, the bytes
    /// written and the steps taken.
    fn write_within(replacement: &str, budget: u64) -> (Result<(), CallError>, Vec<u8>, u64) {
        let answers = [Regex::new("^x")
            .expect("a pattern of the forms")
            .find(b"x", &mut [0], &mut { u64::MAX })
            .expect("room enough")];
        let replacing = Replacement::new(replacement);
        let (length, _) = replacing
            .length(&[b"x"], &answers, &mut { u64::MAX })
            .expect("slots enough");
        let mut buffer = vec![b'.'; length];
        let mut left = budget;
        let (done, count) = counted(|| {
            replacing.write(&[b"x"], &answers, length, &mut buffer, &mut [0], &mut left)
        });
        assert_eq!(left, budget.saturating_sub(count.steps));
        (done, buffer, count.steps)
    }

    /// A budget that leaves nothing right before a unit of a replacement
    /// does not start it, and one that leaves a step runs it whole. `x` by
    /// `^x` and ten `\&`: the string's step, then ten parts, each a step
    /// and its piece of one byte, 21 steps; the sizing and the write alike.
    /// `x` by `^x` and a literal of 4 000 bytes: the string's step, the
    /// part's, and the piece, one unit of 4 000 steps.
    #[test]
    fn a_budget_before_each_unit_of_a_replacement() {
        let ten = r"\&".repeat(10);
        assert_eq!(sized(&ten, u64::MAX), (1, 21));
        // Before the string's step; before the fifth part, after the
        // string and four parts with their pieces; before its piece.
        for (before, unit) in [(0, 1), (9, 1), (10, 1)] {
            assert_eq!(sized(&ten, before), (0, before));
            assert_eq!(sized(&ten, before + 1), (0, before + unit));
            let (done, buffer, steps) = write_within(&ten, before);
            assert_eq!((done, steps), (Err(CallError::BudgetSpent), before));
            // The pieces before the unit written, as `x`.
            let pieces = usize::try_from(before.saturating_sub(1) / 2).expect("small");
            assert_eq!(
                buffer,
                [b"x".repeat(pieces), b".".repeat(10 - pieces)].concat()
            );
        }
        assert_eq!(write_within(&ten, 21), (Ok(()), b"x".repeat(10), 21));
        let literal = "y".repeat(4000);
        assert_eq!(sized(&literal, 2), (0, 2));
        assert_eq!(sized(&literal, 3), (1, 4002));
    }

    /// `x` by `^x` and 600 `\&`: its sizing, a step for the string, 600
    /// for the parts and 600 for the bytes of the result, does not finish
    /// within 1 000; at the 1 201 steps it took, the write writes all.
    #[test]
    fn a_write_at_its_sizings_budget() {
        let many = r"\&".repeat(600);
        assert_eq!(sized(&many, 1000), (0, 1000));
        assert_eq!(sized(&many, u64::MAX), (1, 1201));
        assert_eq!(write_within(&many, 1201), (Ok(()), b"x".repeat(600), 1201));
        assert_eq!(write_within(&many, 1200).0, Err(CallError::BudgetSpent));
    }

    /// The checks of the budget a call of `pattern` over `haystacks` makes
    /// within `budget`, and the strings it answers.
    fn checked(pattern: &str, haystacks: &[&[u8]], budget: u64) -> (u64, usize) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![0; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        let before = crate::search::checks();
        let answered = regex
            .find_batch(haystacks, &mut scratch, &mut answers, &mut { budget })
            .expect("room enough");
        (crate::search::checks() - before, answered)
    }

    /// A batch of strings of at most 4 KiB whose most work, the bound the
    /// crate promises, the budget left covers is searched with no check of
    /// the budget, as none could find it spent; a step less, or a string
    /// of one byte more, and each unit is checked, every string answered
    /// either way. The steps charged are the same, as the count's tests of
    /// a call's work hold.
    #[test]
    fn a_covered_batch_unchecked() {
        let cases: [(&str, &[&[u8]]); 5] = [
            (
                r"^https?://(?:www\.)?([^/]+)/.*$",
                &[b"http://ex.com/path/to/page"],
            ),
            ("(a*)(b)", &[b"aaab"]),
            ("a[^z]*[yw]", &[b"xay", b"za"]),
            ("^(a)(b)$", &[b"ab", b"a", b""]),
            // The words of the batch's 126 bytes together, a word for 64
            // of them and one a string, as the bound counts them.
            ("^(a*)(a*)$", &[&[b'a'; 63], &[b'a'; 63]]),
        ];
        for (pattern, haystacks) in cases {
            let regex = Regex::new(pattern).expect("a pattern the crate takes");
            let most = bound(&regex, haystacks);
            let most = most.steps + most.words;
            let all = haystacks.len();
            assert_eq!(checked(pattern, haystacks, most), (0, all), "{pattern:?}");
            let (checks, answered) = checked(pattern, haystacks, most - 1);
            assert!(checks > 0 && answered == all, "{pattern:?}");
        }
        let short = b"a".repeat(4096);
        assert_eq!(checked("a+b", &[&short], u64::MAX), (0, 1));
        let long = b"a".repeat(4097);
        assert!(checked("a+b", &[&long], u64::MAX).0 > 0);
    }

    /// The checks of the budget a call of `pattern` from the character
    /// `start` over `haystacks` makes within `budget`, the strings it
    /// answers, and its work, its steps and words together, which the
    /// budget is charged down to 0.
    fn checked_from(
        pattern: &str,
        haystacks: &[&[u8]],
        start: usize,
        budget: u64,
    ) -> (u64, usize, u64) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![0; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        let mut left = budget;
        let before = crate::search::checks();
        let (done, count) = counted(|| {
            regex.find_batch_from(haystacks, start, &mut scratch, &mut answers, &mut left)
        });
        let answered = done.expect("room enough");
        let work = count.steps + count.words;
        assert_eq!(left, budget.saturating_sub(work), "{pattern:?} at {budget}");
        (crate::search::checks() - before, answered, work)
    }

    /// A call from a start whose bound, that of `find_batch` grown by a
    /// step a byte for the count of the characters before the start, the
    /// budget left covers searches a batch of strings of at most 4 KiB
    /// with no check of the budget; a step less, or a string of one byte
    /// more, and each unit is checked, every string answered in the same
    /// steps either way. `[a-z]+` from the character 8 of an address,
    /// after a count of its 8 bytes before it, and of a shorter one whole;
    /// groups from a character past two of two bytes; and an empty match
    /// from past every string, after a count of each whole.
    #[test]
    fn a_covered_batch_from_a_start_unchecked() {
        let cases: [(&str, &[&[u8]], usize); 3] = [
            ("[a-z]+", &[b"http://www.example.com/a", b"ftp://x"], 8),
            ("(a*)(b)", &["\u{e9}\u{e9}aab".as_bytes(), b"aab", b""], 2),
            ("x*", &[b"xyz", "\u{20ac}".as_bytes()], 9),
        ];
        for (pattern, haystacks, start) in cases {
            let regex = Regex::new(pattern).expect("a pattern the crate takes");
            let most = bound(&regex, haystacks);
            let bytes: u64 = haystacks.iter().map(|hay| hay.len() as u64).sum();
            let most = most.steps + most.words + bytes;
            let all = haystacks.len();
            let (checks, answered, work) = checked_from(pattern, haystacks, start, most);
            assert_eq!((checks, answered), (0, all), "{pattern:?}");
            let (checks, answered, steps) = checked_from(pattern, haystacks, start, most - 1);
            assert!(checks > 0, "{pattern:?}");
            assert_eq!((answered, steps), (all, work), "{pattern:?}");
        }
        let short = b"a".repeat(4096);
        assert_eq!(checked_from("a+b", &[&short], 1, u64::MAX).0, 0);
        let long = b"a".repeat(4097);
        assert!(checked_from("a+b", &[&long], 1, u64::MAX).0 > 0);
    }

    /// The count of the characters before a start is a unit: with nothing
    /// left before it, it does not start; with a step left, it runs whole,
    /// a step a byte before the start's character, 8 for `[a-z]+` from the
    /// character 8 of an address, and the search after it does not start.
    /// A budget that ends inside the second string answers the first. `^`
    /// from a start past 0, and the empty string, take no step and no
    /// check: they are answered with nothing left.
    #[test]
    fn a_budget_before_the_count() {
        let address: &[u8] = b"http://www.example.com/a";
        assert_eq!(checked_from("[a-z]+", &[address], 8, 0), (1, 0, 0));
        assert_eq!(checked_from("[a-z]+", &[address], 8, 1).1, 0);
        assert_eq!(checked_from("[a-z]+", &[address], 8, 1).2, 8);
        let (_, _, first) = checked_from("[a-z]+", &[address], 8, u64::MAX);
        let (_, answered, work) = checked_from("[a-z]+", &[address, address], 8, first + 1);
        assert!(answered == 1 && work > first, "{work} after {first}");
        assert_eq!(checked_from("^[a-z]+", &[address], 8, 0), (0, 1, 0));
        assert_eq!(checked_from("[a-z]+", &[b""], 8, 0), (0, 1, 0));
        // The check of a held literal from the start's byte: `google` of
        // `[a-z ](goo)(gle)` looked for over `abcdefgh` from the
        // character 3, after the count of 3 bytes, 6 steps, the 5 bytes
        // from the start and the end.
        assert_eq!(
            checked_from("[a-z ](goo)(gle)", &[b"abcdefgh"], 3, u64::MAX).2,
            3 + 6
        );
    }

    /// A string whose most steps of a sizing the budget left covers,
    /// which the sizing knows before it visits a part, is measured with no
    /// check, and a write whose most steps, a step a string and a part and
    /// a step a byte of its buffer, the budget covers is made with none.
    /// `x` by `^x` and ten `\&`: the sizing's bound is 42, the string's
    /// step and ten parts, its byte, the 20 bytes of the text and the byte
    /// again for each of the ten references, its work 21; the write's
    /// bound is its work, 21. A step less and each unit is checked: the
    /// sizing at 41 still measures the string, and the write at 20 runs
    /// out. A sizing at no budget of a replacement of a million `\9`
    /// makes one check, before the string's step, and visits no part.
    #[test]
    fn a_covered_replacement_unchecked() {
        let ten = r"\&".repeat(10);
        let before = crate::search::checks();
        assert_eq!(sized(&ten, 42), (1, 21));
        assert_eq!(write_within(&ten, 21), (Ok(()), b"x".repeat(10), 21));
        assert_eq!(crate::search::checks(), before);
        assert_eq!(sized(&ten, 41), (1, 21));
        assert!(crate::search::checks() > before);
        assert_eq!(write_within(&ten, 20).0, Err(CallError::BudgetSpent));
        let million = r"\9".repeat(1_000_000);
        let (checks, visits) = (crate::search::checks(), crate::replace::visits());
        assert_eq!(sized(&million, 0), (0, 0));
        let after = crate::replace::visits();
        assert_eq!(
            (
                crate::search::checks() - checks,
                after.0 - visits.0,
                after.1 - visits.1
            ),
            (1, 0, 0)
        );
    }

    /// The check of a string's bytes for a byte past ASCII, of `\yphoto\y`
    /// by an `alnum` that holds `é`, is a unit before the first walk:
    /// over `x photo é`, after the search of `photo` at 2, 2 steps, a
    /// budget of 2 leaves nothing for it, and the string is not finished;
    /// one of 3 runs it whole, 9 steps, up to `é` at 8 and one more, and
    /// the string is given up, answered. The bound of a batch grows by
    /// the check, a step a byte and one a string, over the bound by the
    /// classes of `C`; the work of a batch of strings of ASCII and past it
    /// stays within it, and the batch at its bound is searched with no
    /// check of the budget, a step less with checks. The bound of every
    /// match of a string grows by a walk of it.
    #[test]
    fn a_budget_of_the_check_past_ascii() {
        let compiled = |alnum: &'static [(char, char)]| {
            let classes = crate::Classes::new()
                .with(crate::Class::Alnum, alnum)
                .expect("ascending and apart");
            Regex::with_options(r"\yphoto\y", crate::Options::new().classes(classes))
                .expect("taken")
        };
        let past = compiled(&[('0', '9'), ('A', 'Z'), ('a', 'z'), ('é', 'é')]);
        let ascii = compiled(&[('0', '9'), ('A', 'Z'), ('a', 'z')]);
        let run = |haystacks: &[&[u8]], budget: u64| {
            let mut scratch = [0; Regex::scratch_words(64)];
            let mut answers = [Captures::default(); 4];
            let mut left = budget;
            let checks = crate::search::checks();
            let (done, count) =
                counted(|| past.find_batch(haystacks, &mut scratch, &mut answers, &mut left));
            let answered = done.expect("room enough");
            assert_eq!(left, budget.saturating_sub(count.steps + count.words));
            let given_up = answers[..answered]
                .iter()
                .filter(|answer| answer.matched().is_err())
                .count();
            let checked = crate::search::checks() - checks;
            (answered, given_up, count.steps + count.words, checked)
        };
        let hay: &[u8] = "x photo \u{e9}".as_bytes();
        assert_eq!(run(&[hay], 2), (0, 0, 2, 2));
        assert_eq!(run(&[hay], 3), (1, 1, 11, 2));
        let batch: [&[u8]; 3] = [b"a photo.", hay, b"photos"];
        let bytes: u64 = batch.iter().map(|hay| hay.len() as u64 + 1).sum();
        let (wide, narrow) = (bound(&past, &batch), bound(&ascii, &batch));
        assert_eq!(
            (wide.steps, wide.words),
            (narrow.steps + bytes, narrow.words)
        );
        bounded(&past, r"\yphoto\y", &batch);
        let most = wide.steps + wide.words;
        let (answered, given_up, _, checked) = run(&batch, most);
        assert_eq!((answered, given_up, checked), (3, 1, 0));
        let (answered, given_up, _, checked) = run(&batch, most - 1);
        assert!(answered == 3 && given_up == 1 && checked > 0, "{checked}");
        // The bound of every match grows by the check, a walk.
        let (wide, narrow) = (every_bound(&past, 9, 2), every_bound(&ascii, 9, 2));
        assert_eq!((wide.steps, wide.words), (narrow.steps + 10, narrow.words));
    }

    /// A pattern compiled without groups has no concatenation: a call
    /// walks the whole pattern and clears no word. A test of a domain
    /// over a URL: the comparison of `http`, 5, and `://` found at 4, 5,
    /// as for Q29's pattern; then the walk of the whole pattern from 0,
    /// which sees the end of the match at 14 a byte late and dies at the
    /// byte after, 16. Patterns slow for backtracking, their groups
    /// quantified, stay within the bound.
    #[test]
    fn a_test_of_a_match() {
        let tested = |pattern: &str, haystacks: &[&[u8]]| {
            let regex = Regex::new_without_groups(pattern).expect("a pattern of a test");
            bounded(&regex, pattern, haystacks)
        };
        assert_eq!(
            tested(
                r"^https?://(www\.)?([^/]+)/",
                &[b"http://ex.com/path/to/page"]
            ),
            Count {
                steps: 5 + 5 + 16,
                words: 0
            }
        );
        for length in [16, 256, 4096] {
            let a = b"a".repeat(length);
            let x = b"x".repeat(length);
            for (pattern, hay) in [
                ("(a+)+b", &a),
                ("(a|aa)*c", &a),
                ("(a*)*b", &a),
                ("(a*)(a*)(a*)b", &a),
                ("(x+x+)+y", &x),
            ] {
                assert_eq!(tested(pattern, &[hay]).words, 0, "{pattern:?}");
            }
        }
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

    /// Every match of `regex`, compiled from `pattern`, over `hay` from
    /// its character `start`, its scratch area left as full as it can be,
    /// within `budget`: the bounds of the matches given, the error that
    /// ended them if any, and the work, which the budget is charged and
    /// which stays within the bound of every match.
    fn every_within(
        regex: &Regex,
        pattern: &str,
        hay: &[u8],
        start: usize,
        budget: u64,
    ) -> (Vec<core::ops::Range<usize>>, Option<CallError>, Count) {
        let mut scratch = vec![u64::MAX; Regex::scratch_words(hay.len())];
        let mut left = budget;
        let ((found, error), count) = counted(|| {
            let mut matches = regex.matches(hay, start, &mut scratch, &mut left);
            let mut found = Vec::new();
            loop {
                match matches.next_match() {
                    Ok(Some(answer)) => found.push(answer.get(0).expect("a match")),
                    Ok(None) => return (found, None),
                    Err(error) => return (found, Some(error)),
                }
            }
        });
        assert_eq!(
            left,
            budget.saturating_sub(count.steps + count.words),
            "{pattern:?}"
        );
        let most = every_bound(regex, hay.len(), found.len());
        assert!(
            count.steps <= most.steps && count.words <= most.words,
            "{pattern:?}: {count:?} past {most:?}"
        );
        (found, error, count)
    }

    /// Every match of `pattern` over `hay` from its character `start`,
    /// with no budget of a call: as [`every_within`].
    fn every(
        pattern: &str,
        hay: &[u8],
        start: usize,
    ) -> (Vec<core::ops::Range<usize>>, Option<CallError>, Count) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        every_within(&regex, pattern, hay, start, u64::MAX)
    }

    /// The count of every match: the units of a search from a place, each
    /// once for the string where it is made once. `x*` over `ab`: the
    /// word of the marks cleared; the walk back from the end over the 2
    /// bytes and the start, 3, which marks 0, 1 and 2; the walk from 0,
    /// which sees the empty match a byte late and dies at the next, 2,
    /// from 1, its byte and the end, 2, and from 2, the end, 1. From the
    /// character 1 of `éa`: the count of `é`, 2; the word cleared; the
    /// walk back from the end down to 2, 2; the walks from 2 and from 3,
    /// 2 and 1. `ab` over `xabyab`: the search to the candidate at 1, 1;
    /// its walk over `aby`, dead at the next `a`, 4, which gives the end
    /// and leaves 2 of the 7 steps of the candidates; the search from 3,
    /// cut at 5, where `ab` at 4 would end past it, 2; the word of the
    /// marks cleared; the walk back down to 3, 4; the walk from the mark
    /// at 4 over `ab` and the end, 3. `^x*` over `xxy`: one search, the
    /// walk from 0, dead a byte past the match seen late, 4; from the
    /// character 1, none, with no count of characters. The literal every
    /// match of `[a-z]google` holds, looked for once, from the first
    /// search's place: from the character 2 of `x agoogle bgoogle`, the
    /// count, 2, `google` found at 3, 2, the word of the marks cleared, the
    /// walk back from the end down to 2, which never dies, 16, and the
    /// walks from the marks at 2 and 10, 9 and 8; over `xxxx`, not found,
    /// from 0 and from 2.
    #[test]
    #[allow(
        clippy::single_range_in_vec_init,
        reason = "the bounds of one match, not a range of values"
    )]
    fn the_count_of_every_match() {
        let count = |steps, words| Count { steps, words };
        assert_eq!(
            every("x*", b"ab", 0),
            (vec![0..0, 1..1, 2..2], None, count(8, 1))
        );
        assert_eq!(
            every("x*", "éa".as_bytes(), 1),
            (vec![2..2, 3..3], None, count(7, 1))
        );
        assert_eq!(
            every("ab", b"xabyab", 0),
            (vec![1..3, 4..6], None, count(14, 1))
        );
        assert_eq!(every("^x*", b"xxy", 0), (vec![0..2], None, count(4, 0)));
        assert_eq!(every("^x*", b"xxy", 1), (vec![], None, count(0, 0)));
        let held = |hay: &str, start| every("[a-z]google", hay.as_bytes(), start);
        assert_eq!(
            held("x agoogle bgoogle", 2),
            (vec![2..9, 10..17], None, count(2 + 2 + 16 + 9 + 8, 1))
        );
        assert_eq!(held("xxxx", 0), (vec![], None, count(5, 0)));
        assert_eq!(held("xxxx", 2), (vec![], None, count(2 + 3, 0)));
    }

    /// The bound of every match, term by term: `x*`, of size 1, an
    /// allowance of 8 steps a match and no concatenation, over 2 bytes with
    /// 3 matches, five walks of 3 steps and its budget of the walks, 3
    /// times 8, and a walk more, and the two passes over the string's word;
    /// `(a)(b)`, of size 2, an allowance of 12 and one concatenation, over
    /// 200 bytes with 3 matches, its walks of 201 steps, and the
    /// concatenation's three walks of the 200 bytes and three steps a
    /// match, and its passes over the four words and a word a match.
    #[test]
    fn the_bound_of_every_match() {
        let regex = |pattern| Regex::new(pattern).expect("a pattern of the forms");
        assert_eq!(
            every_bound(&regex("x*"), 2, 3),
            Count {
                steps: 5 * 3 + 3 * 8 + 3,
                words: 2
            }
        );
        assert_eq!(
            every_bound(&regex("(a)(b)"), 200, 3),
            Count {
                steps: 5 * 201 + 201 * 12 + 201 + 3 * (200 + 3),
                words: 2 * 4 + (2 * 4 + 3)
            }
        );
    }

    /// The strings the budget of the walks to the ends keeps, all their
    /// matches given, and those it gives up, the work of each within the
    /// bound of every match. Kept: `x*` over a long string, of empty
    /// matches and of one match; 32 groups that may be empty, over empty
    /// matches; 32 groups `y?(y?)` before an `x` over a long string of `x`;
    /// `.{10}|.` over `abcdefghi`, whose walks take 54 steps, 10 to 2 from
    /// each start, where four times the string's length and one would
    /// allow 40, and over a long string; `.{100}|.` over a long string,
    /// matches of 100 characters and a tail of matches of one;
    /// `.{16}|.` over characters of four bytes; `x{67}z|x` over a long
    /// string of `x`, 68 steps a match of one byte, the most its allowance
    /// keeps; `[0-9]{1,3}` over digits; Q29's pattern over two addresses;
    /// and `x[^y]*z|x` over 40 `x`. Given up: `x[^y]*z|x` over 41 and 64
    /// `x`, whose walks read to the end for each match of one `x`;
    /// `x{100}z|x` over a long string of `x`, 101 steps a match of one
    /// byte; and `x{68}z|x` over a longer one, a step a match past its
    /// allowance, which the walks from the literals and the short walks
    /// of the tail make up for over 1 000 `x`. Kept too, a group over each
    /// of many matches, digits among letters, and the patterns that make
    /// backtracking engines slow.
    #[test]
    fn strings_kept_and_given_up() {
        let x = |n: usize| "x".repeat(n);
        let kept: [(String, String, usize); 15] = [
            ("x*".into(), "y".repeat(4096), 4097),
            ("x*".into(), x(4096), 2),
            ("(x?)".repeat(32), "y".repeat(1000), 1001),
            (format!("{}x", "y?(y?)".repeat(32)), x(1000), 1000),
            (".{10}|.".into(), "abcdefghi".into(), 9),
            (".{10}|.".into(), "abcdefghij".repeat(100), 100),
            (".{100}|.".into(), x(1099), 109),
            (".{16}|.".into(), "😀".repeat(1000), 70),
            ("x{67}z|x".into(), x(10_000), 10_000),
            ("x{68}z|x".into(), x(1000), 1000),
            ("[0-9]{1,3}".into(), "0123456789".repeat(300), 1000),
            (
                r"^https?://(?:www\.)?([^/]+)/.*$".into(),
                "http://ex.com/a http://www.ex.org/b".into(),
                1,
            ),
            ("x[^y]*z|x".into(), x(40), 40),
            ("(x)".into(), x(1000), 1000),
            ("[0-9]+".into(), "12ab345cd6e".repeat(100), 300),
        ];
        for (pattern, hay, matches) in &kept {
            let (found, error, _) = every(pattern, hay.as_bytes(), 0);
            assert_eq!((found.len(), error), (*matches, None), "{pattern:?}");
        }
        let (_, _, abc) = every(".{10}|.", b"abcdefghi", 0);
        // The walk back and the word of the marks besides the walks.
        assert_eq!(
            abc,
            Count {
                steps: 54 + 10,
                words: 1
            }
        );
        let given_up = [
            ("x[^y]*z|x", x(41)),
            ("x[^y]*z|x", x(64)),
            ("x{100}z|x", x(1000)),
            ("x{68}z|x", x(10_000)),
        ];
        // Patterns that make backtracking engines slow, each string kept.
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
                assert_eq!(every(pattern, hay, 0).1, None, "{pattern:?}");
            }
        }
        for (pattern, hay) in &given_up {
            let (_, error, _) = every(pattern, hay.as_bytes(), 0);
            assert_eq!(error, Some(CallError::GaveUp), "{pattern:?}");
        }
    }

    /// The string `replacing` gives for every match of `pattern` over
    /// `hay` from its character `start`, its scratch area left as full as
    /// it can be, within `budget`: the bytes given, the error that ended
    /// them if any, and the work, which the budget is charged.
    fn replaced_within(
        pattern: &str,
        replacing: &str,
        hay: &[u8],
        start: usize,
        budget: u64,
    ) -> (Vec<u8>, Option<CallError>, Count) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let replacing = Replacement::new(replacing);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(hay.len())];
        let mut left = budget;
        let mut given = Vec::new();
        let (done, count) = counted(|| {
            replacing.replace_every(&regex, hay, start, &mut scratch, &mut left, |piece| {
                given.extend_from_slice(piece);
            })
        });
        assert_eq!(
            left,
            budget.saturating_sub(count.steps + count.words),
            "{pattern:?}"
        );
        (given, done.err(), count)
    }

    /// The count of every match replaced: the search's, then a step a
    /// match and a part, and a step a byte given. `x*` over `ab` with `-`:
    /// the 8 steps and the word of its matches, three matches of one part,
    /// 6, and the bytes of `-a-b-`, 5. `b` over `abc` with `<\&>`: the scan
    /// to the candidate at 1, 1, and its walk, 3; for the second search, the
    /// word of the marks cleared and the walk back from the end down to 2,
    /// 2; a match of three parts, 4; and `a<b>c`, 5. With no match, the
    /// string itself: `z` over `ab`, the scan of the string, 2, and its
    /// bytes, 2; `^x*` from the character 1 of `xxy`, no search, and its
    /// bytes, 3.
    #[test]
    fn the_count_of_every_replacement() {
        let count = |steps, words| Count { steps, words };
        let replaced = |pattern, replacing, hay: &str, start| {
            let (given, error, work) =
                replaced_within(pattern, replacing, hay.as_bytes(), start, u64::MAX);
            (String::from_utf8(given).expect("UTF-8"), error, work)
        };
        let kept = |given: &str, work| (given.to_string(), None, work);
        assert_eq!(replaced("x*", "-", "ab", 0), kept("-a-b-", count(19, 1)));
        assert_eq!(
            replaced("b", r"<\&>", "abc", 0),
            kept("a<b>c", count(4 + 2 + 4 + 5, 1))
        );
        assert_eq!(replaced("z", "-", "ab", 0), kept("ab", count(4, 0)));
        assert_eq!(replaced("^x*", "-", "xxy", 1), kept("xxy", count(3, 0)));
    }

    /// `(x)(y*)` over 1 000 `x` has 1 000 matches of one `x`, group 2 empty
    /// in each. With `<\2>`, three parts, the string is kept: its work is
    /// that of its matches, 4 steps a match and a step a byte of the 2 000
    /// given. With 2 000 `\2`, 2 001 steps a match, the matches share
    /// 64 * 1 001 + 2 000 steps, 66 064: 33 are replaced, 66 033 steps, and
    /// the string is given up before the replacement of the 34th, after its
    /// search, within the bound of 34 matches.
    #[test]
    fn a_replacement_of_many_parts_over_many_matches() {
        let hay = [b'x'; 1000];
        let (found, error, search) = every("(x)(y*)", &hay, 0);
        assert_eq!((found.len(), error), (1000, None));
        let (given, error, work) = replaced_within("(x)(y*)", r"<\2>", &hay, 0, u64::MAX);
        assert_eq!((given, error), (b"<>".repeat(1000), None));
        assert_eq!(
            work,
            Count {
                steps: search.steps + 1000 * 4 + 2000,
                words: search.words,
            }
        );
        let first = first_matches("(x)(y*)", &hay, 34);
        let many = r"\2".repeat(2000);
        let (_, error, work) = replaced_within("(x)(y*)", &many, &hay, 0, u64::MAX);
        assert_eq!(error, Some(CallError::GaveUp));
        assert_eq!(
            work,
            Count {
                steps: first.steps + 33 * 2001,
                words: first.words,
            }
        );
        let budget = every_replacement_bound(&Replacement::new(&many), hay.len());
        assert_eq!(budget, 66_064);
        let regex = Regex::new("(x)(y*)").expect("a pattern of the forms");
        let most = every_bound(&regex, hay.len(), 34);
        assert!(first.steps <= most.steps && first.words <= most.words);
    }

    /// The work of the search of the first `k` matches of `pattern` over
    /// `hay`, each a match.
    fn first_matches(pattern: &str, hay: &[u8], k: usize) -> Count {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let mut scratch = vec![u64::MAX; Regex::scratch_words(hay.len())];
        let mut budget = u64::MAX;
        let (_, work) = counted(|| {
            let mut matches = regex.matches(hay, 0, &mut scratch, &mut budget);
            for _ in 0..k {
                assert!(matches!(matches.next_match(), Ok(Some(_))));
            }
        });
        work
    }

    /// The budget of the replacement to its last step, `64 * (n + 1) + p`
    /// for a string of `n` bytes and a replacement of `p` parts. The
    /// replacement of one match always fits: `x*` over the empty string,
    /// and `(x)(y*)` over `x`, are kept with 2 000 `\2`. A string of `n`
    /// bytes has at most `n + 1` matches, so 63 parts, 64 steps a match,
    /// always fit: `x*` over 1 000 `y` has 1 001 empty matches, and is kept
    /// with 63 `\2`. With 64, 65 steps a match, 986 matches are replaced,
    /// 64 090 steps of the 64 128, and the string is given up before the
    /// 987th: over `x*` and 1 000 `y`, its pieces of a `y` before the second
    /// to the 986th given; over `(x)(y*)` and 1 000 `x`, nothing else.
    /// `x*` over `y`, two matches, takes 126 parts, 254 steps of the 254,
    /// and is given up with 127 before the second match.
    #[test]
    fn the_budget_of_the_replacement() {
        let many = r"\2".repeat(2000);
        let (given, error, _) = replaced_within("x*", &many, b"", 0, u64::MAX);
        assert_eq!((given, error), (vec![], None));
        let (given, error, work) = replaced_within("(x)(y*)", &many, b"x", 0, u64::MAX);
        let first = first_matches("(x)(y*)", b"x", 1);
        assert_eq!((given, error), (vec![], None));
        assert_eq!(work.steps, first.steps + 2001);
        let y = [b'y'; 1000];
        let (given, error, _) = replaced_within("x*", &r"\2".repeat(63), &y, 0, u64::MAX);
        assert_eq!((given, error), (y.to_vec(), None));
        let (_, error, work) = replaced_within("x*", &r"\2".repeat(64), &y, 0, u64::MAX);
        let first = first_matches("x*", &y, 987);
        assert_eq!(error, Some(CallError::GaveUp));
        assert_eq!(
            work,
            Count {
                steps: first.steps + 986 * 65 + 985,
                words: first.words,
            }
        );
        let x = [b'x'; 1000];
        let (_, error, work) = replaced_within("(x)(y*)", &r"\2".repeat(64), &x, 0, u64::MAX);
        let first = first_matches("(x)(y*)", &x, 987);
        assert_eq!(error, Some(CallError::GaveUp));
        assert_eq!(
            work,
            Count {
                steps: first.steps + 986 * 65,
                words: first.words,
            }
        );
        let first = first_matches("x*", b"y", 2);
        let (given, error, work) = replaced_within("x*", &r"\2".repeat(126), b"y", 0, u64::MAX);
        assert_eq!((given, error), (b"y".to_vec(), None));
        assert_eq!(work.steps, first.steps + 2 * 127 + 1);
        let (_, error, work) = replaced_within("x*", &r"\2".repeat(127), b"y", 0, u64::MAX);
        assert_eq!(error, Some(CallError::GaveUp));
        assert_eq!(work.steps, first.steps + 128);
    }

    /// A budget that leaves nothing right before a unit of every match
    /// replaced does not start it, and the string is not finished; one
    /// that leaves a step runs it whole. `x` by `^x` and ten `\&`: the
    /// search, the comparison of `x`, 2; the match's step; then ten parts,
    /// each a step and its piece of one byte, 23 steps in all; before the
    /// match's step, before the fifth part, and before its piece. `b` over
    /// `abc` with `\&`: the search, 4, and the match's step, then the
    /// piece `a` before the match; and the piece `c` after the last match,
    /// the string's last unit, past the second search.
    #[test]
    fn a_budget_before_each_unit_of_every_replacement() {
        let ten = r"\&".repeat(10);
        assert_eq!(
            replaced_within("^x", &ten, b"x", 0, u64::MAX),
            (
                b"x".repeat(10),
                None,
                Count {
                    steps: 23,
                    words: 0
                }
            )
        );
        for (pattern, replacing, hay, before, last) in [
            ("^x", ten.as_str(), "x", 2, false),
            ("^x", &ten, "x", 11, false),
            ("^x", &ten, "x", 12, false),
            ("b", r"\&", "abc", 5, false),
            ("b", r"\&", "abc", 11, true),
        ] {
            let hay = hay.as_bytes();
            let (_, error, work) = replaced_within(pattern, replacing, hay, 0, before);
            assert_eq!(
                (error, work.steps + work.words),
                (Some(CallError::BudgetSpent), before),
                "{pattern:?} with nothing left"
            );
            let (_, error, work) = replaced_within(pattern, replacing, hay, 0, before + 1);
            let left = (!last).then_some(CallError::BudgetSpent);
            assert_eq!(
                (error, work.steps + work.words),
                (left, before + 1),
                "{pattern:?} with a step left"
            );
        }
    }

    /// The strings of `haystacks` a call of `pattern` finishes within
    /// `budget`, every match of each from its character `start` replaced by
    /// `replacing`, one string after another over one scratch area, a
    /// string given up finished; and the call's work, which the budget is
    /// charged down to 0.
    fn replaced_batch(
        pattern: &str,
        replacing: &str,
        haystacks: &[&[u8]],
        start: usize,
        budget: u64,
    ) -> (usize, u64) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let replacing = Replacement::new(replacing);
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut left = budget;
        let (finished, count) = counted(|| {
            for (finished, hay) in haystacks.iter().enumerate() {
                match replacing.replace_every(&regex, hay, start, &mut scratch, &mut left, |_| {}) {
                    Ok(()) | Err(CallError::GaveUp) => {}
                    Err(error) => {
                        assert_eq!(error, CallError::BudgetSpent, "{pattern:?}");
                        return finished;
                    }
                }
            }
            haystacks.len()
        });
        let work = count.steps + count.words;
        assert_eq!(left, budget.saturating_sub(work), "{pattern:?} at {budget}");
        (finished, work)
    }

    /// A budget of the whole work of a batch's every match replaced
    /// finishes every string, strings given up by the walks and by the
    /// replacement among them, as giving up does no step.
    #[test]
    fn a_budget_of_the_whole_work_of_every_replacement() {
        let late = "x".repeat(64);
        let long = "x".repeat(1000);
        let many = r"\2".repeat(2000);
        let cases: [(&str, &str, Vec<&[u8]>, usize); 5] = [
            ("x*", "-", vec![b"ab", b"", "é".as_bytes()], 0),
            ("x*", r"<\&>", vec![b"ab", b"", "é".as_bytes()], 2),
            ("b", r"\&", vec![b"abc", b"b"], 0),
            ("x[^y]*z|x", r"<\&>", vec![b"xx", late.as_bytes()], 0),
            ("(x)(y*)", &many, vec![b"", long.as_bytes()], 0),
        ];
        for (pattern, replacing, haystacks, start) in cases {
            let (finished, work) = replaced_batch(pattern, replacing, &haystacks, start, u64::MAX);
            assert_eq!(finished, haystacks.len(), "{pattern:?}");
            assert_eq!(
                replaced_batch(pattern, replacing, &haystacks, start, work),
                (haystacks.len(), work),
                "{pattern:?}"
            );
        }
    }

    /// The strings of `haystacks` a call of `pattern` finishes within
    /// `budget`, searching every match of each from its character `start`,
    /// one string after another over one scratch area, a string given up
    /// finished; and the call's work, which the budget is charged down to
    /// 0.
    fn every_batch(pattern: &str, haystacks: &[&[u8]], start: usize, budget: u64) -> (usize, u64) {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut left = budget;
        let (finished, count) = counted(|| {
            for (finished, hay) in haystacks.iter().enumerate() {
                let mut matches = regex.matches(hay, start, &mut scratch, &mut left);
                loop {
                    match matches.next_match() {
                        Ok(Some(answer)) => assert_eq!(answer.matched(), Ok(true), "{pattern:?}"),
                        Ok(None) | Err(CallError::GaveUp) => break,
                        Err(error) => {
                            assert_eq!(error, CallError::BudgetSpent, "{pattern:?}");
                            return finished;
                        }
                    }
                }
            }
            haystacks.len()
        });
        let work = count.steps + count.words;
        assert_eq!(left, budget.saturating_sub(work), "{pattern:?} at {budget}");
        (finished, work)
    }

    /// A budget that leaves nothing right before a unit of a search from a
    /// place does not start it, and the string is not finished; one that
    /// leaves a step runs it whole. The count of the characters before a
    /// start past the end of every string of a batch, `ab`, `é` and `xyz`,
    /// their 2, 2 and 3 bytes; over the empty string it counts nothing and
    /// is no unit. Then: the check of the literal every match of
    /// `[a-z]google` holds, found at 1, 2; the search for the candidate of
    /// `ab` at 2 in `xxab`, 2, and its walk over `ab` and the end, 3, the
    /// string's last unit; for `x*` over `ab`, the word of the marks
    /// cleared, the walk back, 3, and the walk from 0, 2; the look up the
    /// marks of `a$` over 100 `x` and `a` from 0 to the word of 100, past
    /// the two words cleared and the walk back over the `a`, which sees the
    /// start a byte late and dies at the next, 3; and
    /// the word of the division of `(a)(b)` over `xab` cleared, past the
    /// search, 1, and the walk, 3.
    #[test]
    fn a_budget_before_each_unit_of_every_match() {
        let batch: [&[u8]; 3] = [b"ab", "é".as_bytes(), b"xyz"];
        for (before, unit, finished) in [(0, 2, 0), (2, 2, 1), (4, 3, 2)] {
            assert_eq!(every_batch("x*", &batch, 5, before), (finished, before));
            assert_eq!(
                every_batch("x*", &batch, 5, before + 1),
                (finished + 1, before + unit)
            );
        }
        assert_eq!(every_batch("x*", &[b""], 5, 0), (1, 0));
        let marks = format!("{}a", "x".repeat(100));
        for (pattern, hay, before, unit, last) in [
            ("[a-z]google", "agoogle", 0, 2, false),
            ("ab", "xxab", 0, 2, false),
            ("ab", "xxab", 2, 3, true),
            ("x*", "ab", 0, 1, false),
            ("x*", "ab", 1, 3, false),
            ("x*", "ab", 4, 2, false),
            ("a$", &marks, 5, 1, true),
            ("(a)(b)", "xab", 4, 1, false),
        ] {
            let haystacks = [hay.as_bytes()];
            assert_eq!(
                every_batch(pattern, &haystacks, 0, before),
                (0, before),
                "{pattern:?} with nothing left"
            );
            assert_eq!(
                every_batch(pattern, &haystacks, 0, before + 1),
                (usize::from(last), before + unit),
                "{pattern:?} with a step left"
            );
        }
        // A string alone, its budget spent: an error of its own, and the
        // same at every later call.
        let regex = Regex::new("ab").expect("a pattern of the forms");
        let (mut scratch, mut budget) = ([0], 2);
        let mut matches = regex.matches(b"xxab", 0, &mut scratch, &mut budget);
        assert_eq!(matches.next_match(), Err(CallError::BudgetSpent));
        assert_eq!(matches.next_match(), Err(CallError::BudgetSpent));
    }

    /// A budget of the whole work of a batch's every match finishes every
    /// string, a string given up among them, also where the last unit of
    /// a string does no step and so is not checked: the count over the
    /// empty string, and the look up the marks past the last match.
    #[test]
    fn a_budget_of_the_whole_work_of_every_match() {
        let marks = format!("{}a", "x".repeat(100));
        let late = "x".repeat(64);
        let cases: [(&str, Vec<&[u8]>, usize); 5] = [
            ("x*", vec![b"ab", b"", "é".as_bytes()], 0),
            ("x*", vec![b"ab", b"", "é".as_bytes()], 2),
            ("a$", vec![marks.as_bytes(), b"a"], 0),
            ("x[^y]*z|x", vec![b"xx", late.as_bytes(), b"x"], 0),
            ("(a*)(b*)", vec![b"aabbab", b""], 1),
        ];
        for (pattern, haystacks, start) in cases {
            let (finished, work) = every_batch(pattern, &haystacks, start, u64::MAX);
            assert_eq!(finished, haystacks.len(), "{pattern:?}");
            assert_eq!(
                every_batch(pattern, &haystacks, start, work),
                (haystacks.len(), work),
                "{pattern:?}"
            );
        }
    }
}
