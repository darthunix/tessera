//! The reader of the corpus that `tools/pg-regex-check` writes into
//! `tests/corpus/`, shared by the crate's unit tests and its tests of the
//! public API.
#![allow(
    clippy::panic,
    clippy::expect_used,
    dead_code,
    reason = "a test reports a broken corpus by panicking; each includer uses part of it"
)]

use std::fs;
use std::path::Path;

/// A file of the corpus, its lines of comments left out.
pub fn corpus(name: &str) -> Vec<String> {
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
/// empty string, and `\s` a space, as a token of a world's line of
/// tokens, which spaces part.
pub fn unescape(text: &str) -> String {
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
            Some('s') => out.push(' '),
            other => panic!("a bad escape {other:?} in {text:?}"),
        }
    }
    out
}

/// The tokens and the length a file's world is made of, and the rest of
/// its lines.
pub fn world(lines: &[String]) -> (Vec<String>, usize, &[String]) {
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
pub fn strings(tokens: &[String], length: usize) -> Vec<String> {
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

/// An answer as the corpus writes it: `-` without a match, else the
/// bounds of the match and of each group, `start,end` joined by `;`.
pub fn answer(pieces: Option<&[Option<(usize, usize)>]>) -> String {
    let Some(pieces) = pieces else {
        return "-".to_string();
    };
    pieces
        .iter()
        .map(|piece| match piece {
            Some((start, end)) => format!("{start},{end}"),
            None => "none".to_string(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Every match as the corpus writes it: the answer of each match, joined
/// by spaces, or `-` without one.
pub fn every_answer(matches: &[Vec<Option<(usize, usize)>>]) -> String {
    if matches.is_empty() {
        return "-".to_string();
    }
    let answers: Vec<String> = matches.iter().map(|pieces| answer(Some(pieces))).collect();
    answers.join(" ")
}

/// A start as the corpus writes it, counted in characters from 1 as
/// PostgreSQL counts it, counted from 0 as the crate counts it.
pub fn start(field: &str) -> usize {
    let start: usize = field.parse().expect("a start");
    start.checked_sub(1).expect("a start from 1")
}
