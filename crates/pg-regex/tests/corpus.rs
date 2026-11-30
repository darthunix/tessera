//! The crate against PostgreSQL's answers, read from the corpus that
//! `tools/pg-regex-check` writes into `tests/corpus/` from a running
//! server (`cargo pg-regex-check corpus`).
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test reports a failure, a broken corpus among them, by panicking"
)]

use pg_regex::{Captures, RefusalKind, Regex, Replacement};

#[path = "support/corpus.rs"]
mod reader;

use reader::{answer, corpus, strings, unescape, world};

/// The crate's answer as the corpus writes it.
fn found(regex: &Regex, text: &str) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let captures: Captures = regex
        .find(text.as_bytes(), &mut scratch)
        .expect("a scratch area of the string's size");
    if !captures.matched() {
        return answer(None);
    }
    let pieces: Vec<Option<(usize, usize)>> = (0..=regex.groups())
        .map(|index| captures.get(index).map(|range| (range.start, range.end)))
        .collect();
    answer(Some(&pieces))
}

/// Every pattern of a world of refusals as PostgreSQL and the forms
/// judge it: each one PostgreSQL rejects for its syntax is refused, each
/// one of the forms is taken, and each one PostgreSQL compiles that is not
/// of the forms is refused.
fn world_of_refusals(name: &str) {
    let lines = corpus(name);
    let (tokens, length, body) = world(&lines);
    let letters: String = body.concat();
    let patterns = strings(&tokens, length);
    assert_eq!(letters.chars().count(), patterns.len(), "{name}");
    let mut counts = [0; 3];
    for (pattern, letter) in patterns.iter().zip(letters.chars()) {
        let compiled = Regex::new(pattern);
        match letter {
            'T' => {
                counts[0] += 1;
                if let Err(refusal) = compiled {
                    panic!("{pattern:?} is of the forms and was refused: {refusal}");
                }
            }
            'O' | 'S' => {
                counts[usize::from(letter == 'S') + 1] += 1;
                match compiled {
                    Ok(_) => panic!("{pattern:?} ({letter}) was taken"),
                    Err(refusal) => assert_eq!(refusal.kind(), RefusalKind::Form, "{pattern:?}"),
                }
            }
            other => panic!("a bad letter {other:?}"),
        }
    }
    // Each kind of verdict is met, so the world reaches what it means to.
    assert!(
        counts.iter().all(|&count| count > 1_000),
        "{name}: {counts:?}"
    );
}

#[test]
fn the_world_of_refusals_by_characters() {
    world_of_refusals("refusals-characters.txt");
}

#[test]
fn the_world_of_refusals_by_tokens() {
    world_of_refusals("refusals-tokens.txt");
}

/// The crate's match and groups against PostgreSQL's over the world of
/// answers, whose patterns the generator of the forms makes and the crate
/// takes, every one.
#[test]
fn the_world_of_answers() {
    let lines = corpus("answers.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    assert!(!body.is_empty());
    for line in body {
        let mut fields = line.split('\t');
        let pattern = unescape(fields.next().expect("a pattern"));
        let regex = Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
        let fields: Vec<&str> = fields.collect();
        assert_eq!(fields.len(), texts.len(), "{pattern:?}");
        for (text, expected) in texts.iter().zip(fields) {
            assert_eq!(found(&regex, text), expected, "{pattern:?} on {text:?}");
        }
    }
}

/// The string the crate writes for a string, a pattern and a replacement,
/// its length asked first.
fn replaced(regex: &Regex, replacement: &str, text: &str) -> String {
    let haystacks = [text.as_bytes()];
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut answers = [Captures::default()];
    regex
        .find_batch(&haystacks, &mut scratch, &mut answers)
        .expect("a scratch area of the string's size");
    let replacement = Replacement::new(replacement);
    let length = replacement
        .length(&haystacks, &answers)
        .expect("an answer a string");
    let mut buffer = vec![0; length];
    let mut ends = [0];
    replacement
        .write(&haystacks, &answers, &mut buffer, &mut ends)
        .expect("a buffer of the length");
    assert_eq!(ends[0], length);
    String::from_utf8(buffer).expect("UTF-8 from UTF-8")
}

/// The crate's replaced strings against PostgreSQL's over the world of
/// replacements.
#[test]
fn the_world_of_replacements() {
    let lines = corpus("replacements.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    assert!(!body.is_empty());
    for line in body {
        let mut fields = line.split('\t');
        let pattern = unescape(fields.next().expect("a pattern"));
        let replacement = unescape(fields.next().expect("a replacement"));
        let regex = Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
        let fields: Vec<&str> = fields.collect();
        assert_eq!(fields.len(), texts.len(), "{pattern:?} {replacement:?}");
        for (text, expected) in texts.iter().zip(fields) {
            assert_eq!(
                replaced(&regex, &replacement, text),
                unescape(expected),
                "{pattern:?} {replacement:?} on {text:?}"
            );
        }
    }
}

/// The list written by hand: the patterns that must be refused are, and
/// the ones that must be taken are, with PostgreSQL's answers and
/// replaced strings.
#[test]
fn the_list_written_by_hand() {
    for line in corpus("hand.txt") {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        let pattern = unescape(fields.next().expect("a pattern"));
        match kind {
            "refuse" => assert!(Regex::new(&pattern).is_err(), "{pattern:?} was taken"),
            "match" => {
                let regex =
                    Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
                let text = unescape(fields.next().expect("a string"));
                let expected = fields.next().expect("an answer");
                assert_eq!(found(&regex, &text), expected, "{pattern:?} on {text:?}");
            }
            "replace" => {
                let regex =
                    Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
                let text = unescape(fields.next().expect("a string"));
                let replacement = unescape(fields.next().expect("a replacement"));
                let expected = unescape(fields.next().expect("a replaced string"));
                assert_eq!(
                    replaced(&regex, &replacement, &text),
                    expected,
                    "{pattern:?} {replacement:?} on {text:?}"
                );
            }
            other => panic!("a bad kind {other:?}"),
        }
    }
}
