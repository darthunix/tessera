//! Any text as a pattern and a replacement, and any bytes as a batch of
//! strings, the pattern compiled both ways: with its groups, and without
//! them for a test of a match. The crate must not panic; a refusal's
//! place lies within the pattern; a pattern taken with its groups is
//! taken without them unless it passes a limit, and one refused without
//! them for its form is refused with them; each answer of a batch is the
//! string's alone, its bounds within the string, between characters over
//! UTF-8, and each group's within its match; the work of a call stays
//! within the bound the crate promises; the replaced strings fill the
//! length given first, keeping the text around each match, and over valid
//! UTF-8 they are the model's replacement of the answers; each call is
//! charged the work it did, and the write the steps of its sizing; and
//! over short strings of valid UTF-8 the answers are the model's.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pg_regex::count::{bound, counted, replacement_bound};
use pg_regex::model::Model;
use pg_regex::{Captures, RefusalKind, Regex, Replacement};

/// The model is slow: it judges strings of up to this many characters,
/// enough to reach past the first word of the scratch area.
const MODEL_CHARS: usize = 80;

/// The strings of a batch, at most.
const STRINGS: usize = 8;

/// The bytes after `data`'s first, as many as that byte says, and the
/// rest. A first byte of 255 is followed by two more, a longer length,
/// so that patterns past the limit of characters and strings of many
/// words of the scratch area are reached, and short ones stay common.
fn take(data: &[u8]) -> (&[u8], &[u8]) {
    let (length, rest) = match data {
        [] => return (&[], &[]),
        [255, high, low, rest @ ..] => (usize::from(u16::from_be_bytes([*high, *low])), rest),
        [length, rest @ ..] => (usize::from(*length), rest),
    };
    rest.split_at(length.min(rest.len()))
}

/// An answer as the model gives one: the match, then each group.
fn pieces(answer: &Captures, groups: usize) -> Option<Vec<Option<(usize, usize)>>> {
    answer.matched().then(|| {
        (0..=groups)
            .map(|index| answer.get(index).map(|range| (range.start, range.end)))
            .collect()
    })
}

fuzz_target!(|data: &[u8]| {
    let (pattern, rest) = take(data);
    let (replacement, mut rest) = take(rest);
    let pattern = String::from_utf8_lossy(pattern);
    let replacement = String::from_utf8_lossy(replacement);
    let mut haystacks = Vec::new();
    while !rest.is_empty() && haystacks.len() < STRINGS {
        let (hay, after) = take(rest);
        haystacks.push(hay);
        rest = after;
    }
    let with_groups = Regex::new(&pattern);
    let without_groups = Regex::new_without_groups(&pattern);
    if let Err(refusal) = &with_groups {
        assert!(refusal.place() <= pattern.len());
    }
    // Without its groups a pattern is refused for its form only where it
    // is refused with them; past a limit, as of memory, it may be alone.
    if let Err(refusal) = &without_groups {
        assert!(refusal.place() <= pattern.len());
        assert!(
            refusal.kind() != RefusalKind::Form || with_groups.is_err(),
            "{pattern:?}"
        );
    }
    if let Ok(regex) = &with_groups {
        let model = Model::new(&pattern).expect("the model takes what the crate takes");
        check(regex, &model, &pattern, &replacement, &haystacks);
    }
    if let Ok(regex) = &without_groups {
        assert_eq!(regex.groups(), 0);
        let model =
            Model::new_without_groups(&pattern).expect("the model takes what the crate takes");
        check(regex, &model, &pattern, &replacement, &haystacks);
    }
});

/// The checks of one compiled pattern over the batch.
fn check(regex: &Regex, model: &Model, pattern: &str, replacement: &str, haystacks: &[&[u8]]) {
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
    let mut answers = vec![Captures::default(); haystacks.len()];
    let mut budget = u64::MAX;
    let (done, work) =
        counted(|| regex.find_batch(haystacks, &mut scratch, &mut answers, &mut budget));
    assert_eq!(done, Ok(haystacks.len()), "room enough");
    assert_eq!(u64::MAX - budget, work.steps + work.words);
    let most = bound(regex, haystacks);
    assert!(
        work.steps <= most.steps && work.words <= most.words,
        "{work:?} past {most:?}"
    );

    let replacing = Replacement::new(replacement);
    let mut sizing = u64::MAX;
    let (length, measured) = replacing
        .length(haystacks, &answers, &mut sizing)
        .expect("an answer a string");
    assert_eq!(measured, haystacks.len());
    let steps = u64::MAX - sizing;
    let mut buffer = vec![0; length];
    let mut ends = vec![0; haystacks.len()];
    let mut writing = steps;
    let (done, work) = counted(|| {
        replacing.write(
            haystacks,
            &answers,
            length,
            &mut buffer,
            &mut ends,
            &mut writing,
        )
    });
    done.expect("a buffer of the length and the sizing's steps");
    assert_eq!((work.steps, writing), (steps, 0));
    let most = replacement_bound(&replacing, haystacks.len(), length);
    assert!(
        work.steps <= most && work.words == 0,
        "{work:?} past {most}"
    );
    assert_eq!(ends.last().copied().unwrap_or(0), length);

    // Each string alone, over a clean scratch area, as the batch over
    // one full of ones.
    let mut alone = vec![0; scratch.len()];
    let mut start = 0;
    for ((hay, answer), &end) in haystacks.iter().zip(&answers).zip(&ends) {
        assert!(start <= end);
        let replaced = &buffer[start..end];
        let text = std::str::from_utf8(hay).ok();
        alone.fill(0);
        assert_eq!(regex.find(hay, &mut alone, &mut { u64::MAX }), Ok(*answer));
        assert!(answer.get(regex.groups() + 1).is_none());
        if let Some(whole) = answer.get(0) {
            assert!(whole.start <= whole.end && whole.end <= hay.len());
            // Every group of a pattern the crate takes takes part in a
            // match; over UTF-8 each bound lies between characters.
            for group in 0..=regex.groups() {
                let piece = answer.get(group).expect("a piece of each group");
                assert!(whole.start <= piece.start && piece.start <= piece.end);
                assert!(piece.end <= whole.end);
                if let Some(text) = text {
                    assert!(text.is_char_boundary(piece.start) && text.is_char_boundary(piece.end));
                }
            }
            // The text around the match is kept.
            let (before, after) = (&hay[..whole.start], &hay[whole.end..]);
            assert!(replaced.len() >= before.len() + after.len());
            assert!(replaced.starts_with(before) && replaced.ends_with(after));
        } else {
            assert_eq!(replaced, *hay);
        }
        if let Some(text) = text {
            let found = pieces(answer, regex.groups());
            // The model's replacement of the crate's answer, at any
            // length: the writer does not look at the encoding, so valid
            // strings reach all its ways.
            let expected = Model::replaced(text, found.as_deref(), replacement);
            assert_eq!(
                replaced,
                expected.as_bytes(),
                "{pattern:?} {replacement:?} on {text:?}"
            );
            // The strings a `text` holds: valid UTF-8 without U+0000.
            if !text.contains('\0') && text.chars().count() <= MODEL_CHARS {
                assert_eq!(found, model.find(text), "{pattern:?} on {text:?}");
            }
        }
        start = end;
    }
}
