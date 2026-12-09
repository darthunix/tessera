//! The proofs by Kani of the outcomes of a call over a word, [`outcomes`],
//! by which `tess_text_regexp_find`, `tess_text_regexp_filter`,
//! `tess_text_regexp_match` and `tess_text_regexp_find_from` make their
//! masks and pack the answers they keep. A call gives `outcomes` the rows
//! in place, a string for each of their lowest rows, and the rows of the
//! strings it gave up: every row's string, for the find, the filter and
//! the match; for the find from a start, those of one part, its later
//! parts' rows in place but not its strings. With any rows, any part of
//! them, any strings answered, any of them given up and any count
//! finished of those kept:
//!
//! - the rows answered, given up and not finished lie apart; the rows
//!   answered and given up lie within the rows of the strings answered,
//!   and with the rows not finished they are every row in place, or,
//!   where the part's every string is answered and those kept are
//!   finished, the part's rows;
//! - the rows not finished are every row in place from the first one on,
//!   none where the part is finished, and the rows given up are exactly
//!   those given before it, the order of the masks;
//! - the rows answered are as many as the strings kept the call finished,
//!   past their count as many as were kept;
//! - the k-th answer kept, at `answers[k]`, belongs to the k-th string
//!   answered and not given up, its string beside it, and the rows
//!   answered are the rows of the first ones finished, in their order,
//!   so that a writer that gathers the strings of those rows zips them
//!   with the packed answers;
//! - only word `word` of a mask of two words is written when the masks are
//!   set after the work.
//!
//! How the callers find the rows given up, in the pass they make over the
//! answers, is shown by the tests of `tests/text.rs`.
//!
//! Bounds. Each harness has its own unwinding, the least its longest loop
//! needs: one more than that loop's most turns. The time of a proof grows
//! fast with the strings, as each turn of `outcomes`'s loops over them
//! clears a bit of a word whose every bit is drawn, so the strings are
//! few and the rows are not: the masks over up to 8 strings at any rows
//! of the 64, any rows of later parts above them, any of the strings
//! answered given up and any counts, unwound 9 times; the map of the
//! packed answers over up to 8 strings at any rows, unwound 9 times; and a
//! mask of two words, 65 to 128 rows, either word set to any bits within
//! its rows, unwound 3 times. Each turn of the loops does the same for
//! every string, so more strings add turns, not cases. [`outcomes`] builds
//! no error: the entry points' own checks build `anyhow` ones, which Kani
//! 0.68 cannot compile, and are shown by the tests that CI's strict Miri
//! runs.

use std::cell::Cell;

use tessera_core::RowMask;

use super::{Outcomes, outcomes};

/// The most strings a harness of `outcomes` draws.
const STRINGS: usize = 8;

/// The lowest row of `rows`, as a bit; 0 for none.
fn lowest(rows: u64) -> u64 {
    rows & rows.wrapping_neg()
}

/// The rows below row `end`, `end` at most 64: every row at 64.
fn below(end: u32) -> u64 {
    if end >= 64 { u64::MAX } else { (1 << end) - 1 }
}

/// What a call drawn over `rows` did: its outcomes, the rows of the part's
/// strings, of those answered and of those given up, the strings kept, as
/// `finish` saw them, and the count it finished.
struct Drawn {
    outcome: Outcomes,
    part: u64,
    done: u64,
    given: u64,
    kept: usize,
    finished: usize,
}

/// A call's outcomes over `rows` with a string for each row of the part,
/// the rows below a drawn row, at most `N` of them, the answer of string
/// `i` the byte `i`; the strings answered those below another drawn row,
/// any of them given up; `finish` gives any count up to the strings, also
/// past those kept. The rows are drawn as masks below a row, so that the
/// harness itself walks no word.
fn drawn<S: Copy, const N: usize>(rows: u64, strings: &mut [S; N], answers: &mut [u8; N]) -> Drawn {
    let (end, last): (u32, u32) = (kani::any(), kani::any());
    kani::assume(last <= end && end <= 64);
    let (part, done) = (rows & below(end), rows & below(last));
    let count = part.count_ones() as usize;
    kani::assume(count <= N);
    let answered = done.count_ones() as usize;
    let given = done & kani::any::<u64>();
    let finished: usize = kani::any();
    kani::assume(finished <= count);
    let kept = Cell::new(usize::MAX);
    let outcome = outcomes(
        rows,
        &mut strings[..count],
        &mut answers[..count],
        answered,
        given,
        |strings: &[S], answers: &[u8]| {
            assert!(strings.len() == answers.len());
            kept.set(answers.len());
            Ok::<_, ()>(finished)
        },
    );
    let Ok(outcome) = outcome else { panic!() };
    Drawn {
        outcome,
        part,
        done,
        given,
        kept: kept.get(),
        finished,
    }
}

/// The masks of a word or of a part of it: three sets apart that cover
/// the rows in place, or the part's rows where it is finished; the rows
/// not finished every row from the first one on; the rows given up those
/// given before it; and as many rows answered as strings finished of
/// those kept.
#[kani::proof]
#[kani::unwind(9)]
fn the_masks_of_a_word() {
    let rows: u64 = kani::any();
    let mut strings = [(); STRINGS];
    let mut answers = [0_u8; STRINGS];
    let Drawn {
        outcome,
        part,
        done,
        given,
        kept,
        finished,
    } = drawn(rows, &mut strings, &mut answers);
    let Outcomes {
        answered,
        given_up,
        unfinished,
    } = outcome;
    assert!(answered & given_up == 0 && answered & unfinished == 0 && given_up & unfinished == 0);
    assert!((answered | given_up) & !done == 0);
    let every = if unfinished == 0 { part } else { rows };
    assert!(answered | given_up | unfinished == every);
    assert!((unfinished == 0) == (done == part && finished >= kept));
    let before = lowest(unfinished).wrapping_sub(1);
    assert!(unfinished == rows & !before);
    assert!(given_up == given & before);
    assert!(kept == (done & !given).count_ones() as usize);
    assert!(answered.count_ones() as usize == finished.min(kept));
    kani::cover!(unfinished != 0 && given_up != 0 && answered != 0);
    kani::cover!(unfinished == 0 && given_up != 0 && answered != 0);
    kani::cover!(unfinished != 0 && given != given_up);
    kani::cover!(part == rows && unfinished == 0 && rows >> 63 == 1);
    kani::cover!(part != rows && unfinished == 0 && given_up != 0);
    kani::cover!(part != rows && unfinished & !part != 0);
    kani::cover!(finished > kept);
}

/// The answers packed: the k-th answer kept is the k-th string answered
/// and not given up, its string beside it, and the rows answered are the
/// rows of the first ones finished, in their order.
#[kani::proof]
#[kani::unwind(9)]
fn the_answers_packed() {
    let rows: u64 = kani::any();
    let mut strings: [u8; STRINGS] = [0, 1, 2, 3, 4, 5, 6, 7];
    let mut answers = strings;
    let Drawn {
        outcome,
        done,
        given,
        kept,
        finished,
        ..
    } = drawn(rows, &mut strings, &mut answers);
    // The strings answered in the order of their rows: those kept, the
    // next answer packed each, and the rows of the first ones finished.
    let first = finished.min(kept);
    let (mut left, mut next, mut expected) = (done, 0, 0);
    for index in 0..STRINGS as u8 {
        if left == 0 {
            break;
        }
        let row = lowest(left);
        left &= left - 1;
        if given & row == 0 {
            assert!(answers[next] == index && strings[next] == index);
            if next < first {
                expected |= row;
            }
            next += 1;
        }
    }
    assert!(next == kept && outcome.answered == expected);
    kani::cover!(finished < kept && given != 0 && answers[0] != 0);
    kani::cover!(kept == STRINGS);
}

/// A mask set after the work: word `word` of two gets the bits, within
/// its rows, and the other word is left as it was.
#[kani::proof]
#[kani::unwind(3)]
fn only_its_word_is_written() {
    let nrows: usize = kani::any();
    kani::assume(nrows > 64 && nrows <= 128);
    let mut words: [u64; 2] = kani::any();
    let valid = if nrows == 128 {
        u64::MAX
    } else {
        (1 << (nrows - 64)) - 1
    };
    words[1] &= valid;
    let before = words;
    let word: usize = kani::any();
    kani::assume(word < 2);
    let bits: u64 = kani::any::<u64>() & if word == 1 { valid } else { u64::MAX };
    let Ok(mut mask) = RowMask::try_new(nrows, &mut words) else {
        panic!()
    };
    assert!(mask.set_word(word, bits).is_ok());
    assert!(words[word] == bits && words[1 - word] == before[1 - word]);
    kani::cover!(word == 1 && nrows < 128);
}
