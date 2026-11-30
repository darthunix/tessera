//! The crate against PostgreSQL's answers, read from the corpus that
//! `tools/pg-regex-check` writes into `tests/corpus/` from a running
//! server (`cargo pg-regex-check corpus`).
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test reports a failure, a broken corpus among them, by panicking"
)]

use std::fs;
use std::path::Path;

use pg_regex::{RefusalKind, Regex};

/// A file of the corpus, its lines of comments left out.
fn corpus(name: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus")
        .join(name);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// A string as the corpus writes it as a field of a line; `\-` is the
/// empty string.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('-') => {}
            other => panic!("a bad escape {other:?} in {text:?}"),
        }
    }
    out
}

/// The tokens and the length a file's world is made of, and the rest of
/// its lines.
fn world(lines: &[String]) -> (Vec<String>, usize, &[String]) {
    let tokens = lines[0].strip_prefix("tokens ").expect("tokens");
    let length = lines[1].strip_prefix("length ").expect("length");
    (
        tokens.split(' ').map(unescape).collect(),
        length.parse().expect("a length"),
        &lines[2..],
    )
}

/// Every string of up to `length` of `tokens`, the shorter first, each
/// length in the order of the tokens, its last token the fastest: the
/// corpus's order.
fn strings(tokens: &[String], length: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut last = vec![String::new()];
    for _ in 0..length {
        last = last
            .iter()
            .flat_map(|prefix| tokens.iter().map(move |token| format!("{prefix}{token}")))
            .collect();
        all.extend(last.iter().cloned());
    }
    all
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

/// The patterns of the world of answers, which the generator of the forms
/// makes, are all taken.
#[test]
fn the_world_of_answers_is_taken() {
    let lines = corpus("answers.txt");
    let (_, _, body) = world(&lines);
    for line in body {
        let pattern = unescape(line.split('\t').next().expect("a pattern"));
        if let Err(refusal) = Regex::new(&pattern) {
            panic!("{pattern:?} was refused: {refusal}");
        }
    }
}

/// The list written by hand: the patterns that must be refused are, and
/// the ones that must be taken are.
#[test]
fn the_list_written_by_hand() {
    for line in corpus("hand.txt") {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        let pattern = unescape(fields.next().expect("a pattern"));
        match kind {
            "refuse" => assert!(Regex::new(&pattern).is_err(), "{pattern:?} was taken"),
            "match" | "replace" => {
                if let Err(refusal) = Regex::new(&pattern) {
                    panic!("{pattern:?} was refused: {refusal}");
                }
            }
            other => panic!("a bad kind {other:?}"),
        }
    }
}
