//! The crate against PostgreSQL's answers, read from the corpus that
//! `tools/pg-regex-check` writes into `tests/corpus/` from a running
//! server (`cargo pg-regex-check corpus`).
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test reports a failure, a broken corpus among them, by panicking"
)]

use std::collections::HashSet;

use pg_regex::{Captures, RefusalKind, Regex, Replacement};

#[path = "support/corpus.rs"]
mod reader;

use reader::{answer, corpus, every_answer, start, strings, unescape, world};

/// The bounds of a match and of each group, as the corpus reads them.
fn pieces(regex: &Regex, captures: &Captures) -> Vec<Option<(usize, usize)>> {
    let pieces = (0..=regex.groups())
        .map(|index| captures.get(index).map(|range| (range.start, range.end)))
        .collect();
    assert_eq!(
        captures.get(regex.groups() + 1),
        None,
        "a group past the last"
    );
    pieces
}

/// The crate's answer as the corpus writes it.
fn found(regex: &Regex, text: &str) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let captures: Captures = regex
        .find(text.as_bytes(), &mut scratch, &mut { u64::MAX })
        .expect("a scratch area of the string's size");
    if !captures.matched() {
        return answer(None);
    }
    answer(Some(&pieces(regex, &captures)))
}

/// Every match the crate gives from the character `start`, 0 the first,
/// as the corpus writes them.
fn every(regex: &Regex, text: &str, start: usize) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut budget = u64::MAX;
    let mut matches = regex.matches(text.as_bytes(), start, &mut scratch, &mut budget);
    let mut found = Vec::new();
    while let Some(captures) = matches.next_match().expect("within the budgets") {
        found.push(pieces(regex, &captures));
    }
    every_answer(&found)
}

/// The string the crate gives with every match from the character
/// `start`, 0 the first, replaced.
fn replaced_every(regex: &Regex, replacement: &str, text: &str, start: usize) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut out = Vec::new();
    Replacement::new(replacement)
        .replace_every(
            regex,
            text.as_bytes(),
            start,
            &mut scratch,
            &mut { u64::MAX },
            |piece| out.extend_from_slice(piece),
        )
        .expect("within the budgets");
    String::from_utf8(out).expect("UTF-8 from UTF-8")
}

/// The first match of each string of `cases` from its start, by one
/// batch of `find_batch_from` a start over every string searched from it,
/// against the first of the matches the corpus gives, `expected`, in the
/// order of `cases`.
fn first_from(regex: &Regex, pattern: &str, cases: &[(&String, usize)], expected: &[&str]) {
    let longest = cases.iter().map(|(text, _)| text.len()).max().unwrap_or(0);
    let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
    let starts = cases.iter().map(|&(_, start)| start).max().unwrap_or(0);
    for start in 0..=starts {
        let (texts, firsts): (Vec<&[u8]>, Vec<&str>) = cases
            .iter()
            .zip(expected)
            .filter(|((_, from), _)| *from == start)
            .map(|((text, _), every)| (text.as_bytes(), every.split(' ').next().unwrap_or("-")))
            .unzip();
        let mut answers = vec![Captures::default(); texts.len()];
        let answered =
            regex.find_batch_from(&texts, start, &mut scratch, &mut answers, &mut { u64::MAX });
        assert_eq!(answered, Ok(texts.len()), "{pattern:?} from {start}");
        for ((text, captures), first) in texts.iter().zip(&answers).zip(firsts) {
            let found = answer(
                captures
                    .matched()
                    .then(|| pieces(regex, captures))
                    .as_deref(),
            );
            assert_eq!(found, first, "{pattern:?} on {text:?} from {start}");
        }
    }
}

/// The match of an answer of the corpus, its groups left out.
fn the_match(expected: &str) -> &str {
    expected.split(';').next().unwrap_or_default()
}

/// `pattern`, taken by `Regex::new`, compiled for a test of a match too:
/// with no group, or none when refused for a limit alone, as the automata
/// of the whole pattern may need more than its divided parts (see
/// `Regex::new_without_groups`).
fn without_groups(pattern: &str) -> Option<Regex> {
    match Regex::new_without_groups(pattern) {
        Ok(regex) => {
            assert_eq!(regex.groups(), 0, "{pattern:?}");
            Some(regex)
        }
        Err(refusal) if refusal.kind() == RefusalKind::Limit => None,
        Err(refusal) => panic!("{pattern:?} is taken with its groups, not without: {refusal}"),
    }
}

/// `pattern` compiled for a test of a match, which must take it.
fn tested(pattern: &str) -> Regex {
    let regex = Regex::new_without_groups(pattern)
        .unwrap_or_else(|refusal| panic!("{pattern:?} without groups: {refusal}"));
    assert_eq!(regex.groups(), 0, "{pattern:?}");
    regex
}

/// Every pattern of a world of refusals as PostgreSQL and the forms
/// judge it, compiled by `Regex::new` and for a test of a match: each one
/// PostgreSQL rejects for its syntax is refused both ways, each one of the
/// forms is taken both ways, each one of the forms only without its groups
/// is taken that way alone, and each one PostgreSQL compiles that is of
/// neither is refused both ways.
fn world_of_refusals(name: &str) {
    let lines = corpus(name);
    let (tokens, length, body) = world(&lines);
    let letters: String = body.concat();
    let patterns = strings(&tokens, length);
    assert_eq!(letters.chars().count(), patterns.len(), "{name}");
    let mut counts = [0; 4];
    for (pattern, letter) in patterns.iter().zip(letters.chars()) {
        let (kind, taken, tested) = match letter {
            'T' => (0, true, true),
            'W' => (1, false, true),
            'O' => (2, false, false),
            'S' => (3, false, false),
            other => panic!("a bad letter {other:?}"),
        };
        counts[kind] += 1;
        for (way, compiled, take) in [
            ("", Regex::new(pattern), taken),
            (
                " without groups",
                Regex::new_without_groups(pattern),
                tested,
            ),
        ] {
            match compiled {
                Ok(_) if take => {}
                Ok(_) => panic!("{pattern:?} ({letter}) was taken{way}"),
                Err(refusal) if take => {
                    panic!("{pattern:?} ({letter}) was refused{way}: {refusal}")
                }
                Err(refusal) => assert_eq!(refusal.kind(), RefusalKind::Form, "{pattern:?}{way}"),
            }
        }
    }
    // Each kind of verdict is met, so the world reaches what it means to;
    // the forms of a test alone need groups, which short patterns seldom
    // hold.
    assert!(
        counts
            .iter()
            .zip([1_000, 10, 1_000, 1_000])
            .all(|(&count, least)| count > least),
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
/// takes, every one, and its match without the groups against
/// PostgreSQL's match.
#[test]
fn the_world_of_answers() {
    let lines = corpus("answers.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    assert!(!body.is_empty());
    let mut limited = 0;
    for line in body {
        let mut fields = line.split('\t');
        let pattern = unescape(fields.next().expect("a pattern"));
        let regex = Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
        let test = without_groups(&pattern);
        limited += usize::from(test.is_none());
        let fields: Vec<&str> = fields.collect();
        assert_eq!(fields.len(), texts.len(), "{pattern:?}");
        for (text, expected) in texts.iter().zip(fields) {
            assert_eq!(found(&regex, text), expected, "{pattern:?} on {text:?}");
            if let Some(test) = &test {
                let matched = found(test, text);
                assert_eq!(matched, the_match(expected), "{pattern:?} on {text:?}");
            }
        }
    }
    // No pattern of the small world nears a limit either way.
    assert_eq!(limited, 0, "refused without groups for a limit");
}

/// The crate's test of a match against PostgreSQL's over the world of
/// tests, whose patterns it takes only without their groups: whether each
/// string matches, and the bounds of the match.
#[test]
fn the_world_of_tests() {
    let lines = corpus("tests.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    assert!(body.len() > 1_000, "{}", body.len());
    for line in body {
        let mut fields = line.split('\t');
        let pattern = unescape(fields.next().expect("a pattern"));
        let regex = tested(&pattern);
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
        .find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
        .expect("a scratch area of the string's size");
    let replacement = Replacement::new(replacement);
    let (length, _) = replacement
        .length(&haystacks, &answers, &mut { u64::MAX })
        .expect("an answer a string");
    let mut buffer = vec![0; length];
    let mut ends = [0];
    replacement
        .write(&haystacks, &answers, length, &mut buffer, &mut ends, &mut {
            u64::MAX
        })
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

/// The crate's every match against PostgreSQL's over the world of every
/// match, each string from every start, and its strings with every match
/// replaced from the first two starts.
#[test]
fn the_world_of_every_match() {
    let lines = corpus("every-match.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    // Each string from each start, 0 the first, to two past its end.
    let cases: Vec<(&String, usize)> = texts
        .iter()
        .flat_map(|text| (0..text.chars().count() + 2).map(move |start| (text, start)))
        .collect();
    let (mut searched, mut replaced) = (0, 0);
    for line in body {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        let pattern = unescape(fields.next().expect("a pattern"));
        let regex = Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
        match kind {
            "match" => {
                let fields: Vec<&str> = fields.collect();
                assert_eq!(fields.len(), cases.len(), "{pattern:?}");
                for (&(text, start), expected) in cases.iter().zip(&fields) {
                    assert_eq!(
                        every(&regex, text, start),
                        *expected,
                        "{pattern:?} on {text:?} from {start}"
                    );
                }
                first_from(&regex, &pattern, &cases, &fields);
                searched += 1;
            }
            "replace" => {
                let replacement = unescape(fields.next().expect("a replacement"));
                let start = start(fields.next().expect("a start"));
                let fields: Vec<&str> = fields.collect();
                assert_eq!(fields.len(), texts.len(), "{pattern:?} {replacement:?}");
                for (text, expected) in texts.iter().zip(fields) {
                    assert_eq!(
                        replaced_every(&regex, &replacement, text, start),
                        unescape(expected),
                        "{pattern:?} {replacement:?} on {text:?} from {start}"
                    );
                }
                replaced += 1;
            }
            other => panic!("a bad kind {other:?}"),
        }
    }
    // Each pattern replaced by two replacements from two starts.
    assert!(searched > 0);
    assert_eq!(replaced, 4 * searched);
}

/// The list written by hand: the patterns that must be refused are, the
/// ones that must be taken are, with PostgreSQL's answers and replaced
/// strings, and their matches without the groups too; the ones taken only
/// for a test of a match are refused by `Regex::new` and taken that way,
/// with PostgreSQL's matches, and every other refused pattern is refused
/// that way too; and the ones searched for every match from a start give
/// PostgreSQL's matches and strings with every match replaced.
#[test]
fn the_list_written_by_hand() {
    let lines = corpus("hand.txt");
    let tests: HashSet<String> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("test\t"))
        .map(|line| unescape(line.split('\t').next().expect("a pattern")))
        .collect();
    assert!(tests.len() >= 5, "{tests:?}");
    let mut limited = HashSet::new();
    let mut searched = 0;
    for line in &lines {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        let pattern = unescape(fields.next().expect("a pattern"));
        match kind {
            "refuse" => {
                assert!(Regex::new(&pattern).is_err(), "{pattern:?} was taken");
                let test = Regex::new_without_groups(&pattern);
                assert_eq!(test.is_ok(), tests.contains(&pattern), "{pattern:?}");
            }
            "match" => {
                let regex =
                    Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
                let text = unescape(fields.next().expect("a string"));
                let expected = fields.next().expect("an answer");
                assert_eq!(found(&regex, &text), expected, "{pattern:?} on {text:?}");
                match without_groups(&pattern) {
                    Some(test) => {
                        let matched = found(&test, &text);
                        assert_eq!(matched, the_match(expected), "{pattern:?} on {text:?}");
                    }
                    None => _ = limited.insert(pattern),
                }
            }
            "test" => {
                assert!(Regex::new(&pattern).is_err(), "{pattern:?} was taken");
                let text = unescape(fields.next().expect("a string"));
                let expected = fields.next().expect("an answer");
                let matched = found(&tested(&pattern), &text);
                assert_eq!(matched, expected, "{pattern:?} on {text:?}");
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
            "every" => {
                let regex =
                    Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
                let text = unescape(fields.next().expect("a string"));
                let start = start(fields.next().expect("a start"));
                let expected = fields.next().expect("every match");
                assert_eq!(
                    every(&regex, &text, start),
                    expected,
                    "{pattern:?} on {text:?} from {start}"
                );
                searched += 1;
            }
            "replace-every" => {
                let regex =
                    Regex::new(&pattern).unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
                let text = unescape(fields.next().expect("a string"));
                let start = start(fields.next().expect("a start"));
                let replacement = unescape(fields.next().expect("a replacement"));
                let expected = unescape(fields.next().expect("a replaced string"));
                assert_eq!(
                    replaced_every(&regex, &replacement, &text, start),
                    expected,
                    "{pattern:?} {replacement:?} on {text:?} from {start}"
                );
            }
            other => panic!("a bad kind {other:?}"),
        }
    }
    assert!(searched > 100, "{searched} searched for every match");
    // Only the two near the bound of memory with both anchors, where the
    // automaton of the whole pattern needs more than the divided parts.
    let expected: HashSet<String> = [r"^(.*)(x.{70})$", r"^x(.*)(y[a-z]{30})$"]
        .map(String::from)
        .into();
    assert_eq!(limited, expected, "refused without groups for a limit");
}
