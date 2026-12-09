//! The crate against PostgreSQL's answers, read from the corpus that
//! `tools/pg-regex-check` writes into `tests/corpus/` from a running
//! server (`cargo pg-regex-check corpus`).
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test reports a failure, a broken corpus among them, by panicking"
)]

use std::collections::{HashMap, HashSet};

use pg_regex::{
    CallError, Captures, Cases, Class, Classes, Options, RefusalKind, Regex, Replacement,
};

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

/// What the crate gives for a string it gives up, in place of an answer
/// of the corpus.
const GIVEN_UP: &str = "given up";

/// The crate's answer as the corpus writes it, or [`GIVEN_UP`].
fn found(regex: &Regex, text: &str) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let captures: Captures = match regex.find(text.as_bytes(), &mut scratch, &mut { u64::MAX }) {
        Err(CallError::GaveUp) => return GIVEN_UP.into(),
        found => found.expect("a scratch area of the string's size"),
    };
    if captures.matched() != Ok(true) {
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
/// `start`, 0 the first, replaced, or [`GIVEN_UP`].
fn replaced_every(regex: &Regex, replacement: &str, text: &str, start: usize) -> String {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut out = Vec::new();
    let replaced = Replacement::new(replacement).replace_every(
        regex,
        text.as_bytes(),
        start,
        &mut scratch,
        &mut { u64::MAX },
        |piece| out.extend_from_slice(piece),
    );
    if replaced == Err(CallError::GaveUp) {
        return GIVEN_UP.into();
    }
    replaced.expect("within the budgets");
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
            let matched = captures.matched().expect("no string given up");
            let found = answer(matched.then(|| pieces(regex, captures)).as_deref());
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
/// judge it, compiled by `Regex::new` and for a test of a match, and both
/// ways again by `Regex::with_options` with the classes of `C`: each one
/// PostgreSQL rejects for its syntax is refused every way, each one of the
/// forms is taken both ways, each one of the forms only without its groups
/// is taken that way alone, each one of the forms only with classes is
/// taken with them as it is of them and refused with none, and each one
/// PostgreSQL compiles that is of none is refused every way. `least` holds the
/// fewest patterns of each verdict, in the order of the letters `T`,
/// `W`, `O`, `t`, `w` and `S`.
fn world_of_refusals(name: &str, least: [usize; 6]) {
    let lines = corpus(name);
    let (tokens, length, body) = world(&lines);
    let letters: String = body.concat();
    let patterns = strings(&tokens, length);
    assert_eq!(letters.chars().count(), patterns.len(), "{name}");
    let c = class_world("classes-c.txt");
    assert_eq!(c.collation, "C");
    let classes = Options::new().classes(given(&c.classes));
    let mut counts = [0; 6];
    for (pattern, letter) in patterns.iter().zip(letters.chars()) {
        // Taken with groups and without, with no class and with classes.
        let (kind, [taken, tested, taken_classed, tested_classed]) = match letter {
            'T' => (0, [true; 4]),
            'W' => (1, [false, true, false, true]),
            'O' => (2, [false; 4]),
            't' => (3, [false, false, true, true]),
            'w' => (4, [false, false, false, true]),
            'S' => (5, [false; 4]),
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
            (
                " with classes",
                Regex::with_options(pattern, classes),
                taken_classed,
            ),
            (
                " with classes without groups",
                Regex::with_options(pattern, classes.without_groups(true)),
                tested_classed,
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
            .zip(least)
            .all(|(&count, least)| count >= least),
        "{name}: {counts:?}"
    );
}

#[test]
fn the_world_of_refusals_by_characters() {
    // Four characters hold no group of a test alone around `\d`.
    world_of_refusals("refusals-characters.txt", [1_000, 10, 1_000, 100, 0, 1_000]);
}

#[test]
fn the_world_of_refusals_by_tokens() {
    world_of_refusals(
        "refusals-tokens.txt",
        [1_000, 100, 1_000, 1_000, 100, 1_000],
    );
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

/// The crate against PostgreSQL over the world of constraints, each
/// pattern compiled by the classes of `C`, with its groups and without
/// them: the match and the groups, and the match alone without them;
/// every match from the first and the second character, and the first of
/// them by a batch from each; and the strings with every match from the
/// first character replaced by `[\&]`, both ways. No match begins or ends
/// between the bytes of `é`, as the answers are in bytes of characters.
#[test]
fn the_world_of_constraints() {
    let lines = corpus("constraints.txt");
    let (tokens, length, body) = world(&lines);
    let texts = strings(&tokens, length);
    assert_eq!(texts.len(), 40);
    let cases: Vec<(&String, usize)> = texts
        .iter()
        .flat_map(|text| [(text, 0), (text, 1)])
        .collect();
    let c = class_world("classes-c.txt");
    let mut counts = HashMap::<&str, usize>::new();
    for line in body {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        let pattern = unescape(fields.next().expect("a pattern"));
        let (regex, test) = both(&pattern, Options::new().classes(given(&c.classes)));
        let fields: Vec<&str> = fields.collect();
        match kind {
            "match" => {
                assert_eq!(fields.len(), texts.len(), "{pattern:?}");
                for (text, expected) in texts.iter().zip(&fields) {
                    assert_eq!(found(&regex, text), *expected, "{pattern:?} on {text:?}");
                    assert_eq!(
                        found(&test, text),
                        the_match(expected),
                        "{pattern:?} on {text:?}"
                    );
                }
            }
            "every" => {
                assert_eq!(fields.len(), cases.len(), "{pattern:?}");
                for (&(text, start), expected) in cases.iter().zip(&fields) {
                    assert_eq!(
                        every(&regex, text, start),
                        *expected,
                        "{pattern:?} on {text:?} from {start}"
                    );
                }
                first_from(&regex, &pattern, &cases, &fields);
            }
            "replace" => {
                assert_eq!(fields.len(), texts.len(), "{pattern:?}");
                for (text, expected) in texts.iter().zip(&fields) {
                    let expected = unescape(expected);
                    for compiled in [&regex, &test] {
                        assert_eq!(
                            replaced_every(compiled, r"[\&]", text, 0),
                            expected,
                            "{pattern:?} on {text:?}"
                        );
                    }
                }
            }
            other => panic!("a bad kind {other:?}"),
        }
        *counts.entry(kind).or_default() += 1;
    }
    // Each pattern each way, the world whole.
    let patterns = counts["match"];
    assert!(patterns > 500, "{patterns}");
    assert_eq!((counts["every"], counts["replace"]), (patterns, patterns));
}

/// A character of a file of the corpus, written as a code point in hex.
fn code_point(field: &str) -> char {
    u32::from_str_radix(field, 16)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or_else(|| panic!("a bad character {field:?}"))
}

/// A row of the cases of a file of the corpus: a character, its lower and
/// its upper case, written as code points in hex.
fn case_row(fields: &[&str]) -> (char, char, char) {
    match fields {
        [character, lower, upper] => (code_point(character), code_point(lower), code_point(upper)),
        other => panic!("a bad row {other:?}"),
    }
}

/// `pattern` compiled without regard to case by `cases`, with its groups
/// and without them, both of which must take it.
fn case_insensitive(pattern: &str, cases: Cases) -> (Regex, Regex) {
    both(pattern, Options::new().case_insensitive(cases))
}

/// `pattern` compiled as `options` say, with its groups and without them,
/// both of which must take it.
fn both(pattern: &str, options: Options) -> (Regex, Regex) {
    let compile = |options| {
        Regex::with_options(pattern, options)
            .unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"))
    };
    let test = compile(options.without_groups(true));
    assert_eq!(test.groups(), 0, "{pattern:?}");
    (compile(options), test)
}

/// The nine classes of a collation, by their names in a bracket
/// expression.
const NINE: [(&str, Class); 9] = [
    ("alnum", Class::Alnum),
    ("alpha", Class::Alpha),
    ("digit", Class::Digit),
    ("graph", Class::Graph),
    ("lower", Class::Lower),
    ("print", Class::Print),
    ("punct", Class::Punct),
    ("space", Class::Space),
    ("upper", Class::Upper),
];

/// The ranges of the nine classes, in the order of [`NINE`], from `rows`,
/// each a class's name and the first and the last character of a range,
/// as code points in hex, joined by tabs; a class with no row holds no
/// character.
fn class_ranges<'a>(rows: impl Iterator<Item = &'a str>) -> [Vec<(char, char)>; 9] {
    let mut ranges: [Vec<(char, char)>; 9] = Default::default();
    for row in rows {
        let [name, first, last] = row.split('\t').collect::<Vec<_>>()[..] else {
            panic!("a bad range {row:?}");
        };
        let at = NINE
            .iter()
            .position(|&(known, _)| known == name)
            .unwrap_or_else(|| panic!("no class {name:?}"));
        ranges[at].push((code_point(first), code_point(last)));
    }
    ranges
}

/// Every class of [`NINE`] given as `ranges` holds it.
fn given(ranges: &[Vec<(char, char)>; 9]) -> Classes<'_> {
    NINE.iter()
        .zip(ranges)
        .fold(Classes::new(), |classes, (&(_, class), ranges)| {
            classes
                .with(class, ranges)
                .expect("ranges ascending and apart")
        })
}

/// A file of a world of classes: its collation, its strings, the rows of
/// its cases, the ranges of its classes, and its lines of answers.
struct ClassWorld {
    collation: String,
    texts: Vec<String>,
    rows: Vec<(char, char, char)>,
    classes: [Vec<(char, char)>; 9],
    lines: Vec<String>,
}

fn class_world(name: &str) -> ClassWorld {
    let lines = corpus(name);
    let field = |at: usize, key: &str| -> String {
        lines[at]
            .strip_prefix(key)
            .unwrap_or_else(|| panic!("{name}: no {key:?}"))
            .to_string()
    };
    let collation = field(0, "collation\t");
    let texts = field(1, "strings\t").split('\t').map(unescape).collect();
    let rows = lines
        .iter()
        .filter_map(|line| line.strip_prefix("cases\t"))
        .map(|row| case_row(&row.split('\t').collect::<Vec<_>>()))
        .collect();
    let classes = class_ranges(lines.iter().filter_map(|line| line.strip_prefix("class\t")));
    let lines = lines[2..]
        .iter()
        .filter(|line| !line.starts_with("cases\t") && !line.starts_with("class\t"))
        .cloned()
        .collect();
    ClassWorld {
        collation,
        texts,
        rows,
        classes,
        lines,
    }
}

/// The crate with the classes of a collation against PostgreSQL under it
/// over the worlds of classes, by the classes and the cases derived from
/// it: with regard to case and without it, with the flag `i`, the match
/// and the groups of each pattern compiled with its groups, the match of
/// each compiled without them, and the strings with every match replaced
/// by `[\&]`, both ways.
#[test]
fn the_worlds_of_classes() {
    for (name, asked) in [
        ("classes-c.txt", "C"),
        ("classes-pg_c_utf8.txt", "pg_c_utf8"),
        ("classes-pg_unicode_fast.txt", "pg_unicode_fast"),
        ("classes-und-x-icu.txt", "und-x-icu"),
    ] {
        let world = class_world(name);
        let collation = &world.collation;
        assert_eq!(collation, asked, "{name}");
        assert_eq!(world.texts.len(), 57, "{name}");
        let cases = Cases::new(&world.rows).expect("rows ascending");
        let classes = Options::new().classes(given(&world.classes));
        let mut counts = HashMap::<&str, usize>::new();
        for line in &world.lines {
            let mut fields = line.split('\t');
            let kind = fields.next().expect("a kind");
            let pattern = unescape(fields.next().expect("a pattern"));
            let options = match kind.strip_suffix("-i") {
                Some(_) => classes.case_insensitive(cases),
                None => classes,
            };
            let (regex, test) = both(&pattern, options);
            let fields: Vec<&str> = fields.collect();
            assert_eq!(
                fields.len(),
                world.texts.len(),
                "{pattern:?} under {collation}"
            );
            for (text, expected) in world.texts.iter().zip(fields) {
                let at = format!("{kind} {pattern:?} on {text:?} under {collation}");
                match kind.trim_end_matches("-i") {
                    "match" => {
                        assert_eq!(found(&regex, text), expected, "{at}");
                        assert_eq!(found(&test, text), the_match(expected), "{at}");
                    }
                    "replace" => {
                        let expected = unescape(expected);
                        assert_eq!(replaced_every(&regex, r"[\&]", text, 0), expected, "{at}");
                        assert_eq!(replaced_every(&test, r"[\&]", text, 0), expected, "{at}");
                    }
                    other => panic!("a bad kind {other:?}"),
                }
            }
            *counts.entry(kind).or_default() += 1;
        }
        // Each pattern of the world, each way.
        let each: HashMap<&str, usize> = ["match", "match-i", "replace", "replace-i"]
            .map(|kind| (kind, 408))
            .into();
        assert_eq!(counts, each, "{name}");
    }
}

/// The crate without regard to case against PostgreSQL with the flag `i`
/// over the worlds of case, under each collation by the cases derived from
/// it: the match and the groups of each pattern compiled with its groups,
/// the match of each compiled without them, and the strings with every
/// match replaced by `[\&]`, both ways.
#[test]
fn the_worlds_of_case() {
    for name in ["case-c.txt", "case-pg_c_utf8.txt", "case-und-x-icu.txt"] {
        let lines = corpus(name);
        let collation = lines[0].strip_prefix("collation\t").expect("a collation");
        let texts: Vec<String> = lines[1]
            .strip_prefix("strings\t")
            .expect("strings")
            .split('\t')
            .map(unescape)
            .collect();
        assert_eq!(texts.len(), 52, "{name}");
        let rows: Vec<(char, char, char)> = lines
            .iter()
            .filter_map(|line| line.strip_prefix("cases\t"))
            .map(|row| case_row(&row.split('\t').collect::<Vec<_>>()))
            .collect();
        let cases = Cases::new(&rows).expect("rows ascending");
        let (mut matched, mut replaced) = (0, 0);
        for line in &lines[2..] {
            let mut fields = line.split('\t');
            let kind = fields.next().expect("a kind");
            if kind == "cases" {
                continue;
            }
            let pattern = unescape(fields.next().expect("a pattern"));
            let (regex, test) = case_insensitive(&pattern, cases);
            let fields: Vec<&str> = fields.collect();
            assert_eq!(fields.len(), texts.len(), "{pattern:?} under {collation}");
            for (text, expected) in texts.iter().zip(fields) {
                let at = format!("{pattern:?} on {text:?} under {collation}");
                match kind {
                    "match" => {
                        assert_eq!(found(&regex, text), expected, "{at}");
                        assert_eq!(found(&test, text), the_match(expected), "{at}");
                    }
                    "replace" => {
                        let expected = unescape(expected);
                        assert_eq!(replaced_every(&regex, r"[\&]", text, 0), expected, "{at}");
                        assert_eq!(replaced_every(&test, r"[\&]", text, 0), expected, "{at}");
                    }
                    other => panic!("a bad kind {other:?}"),
                }
            }
            match kind {
                "match" => matched += 1,
                _ => replaced += 1,
            }
        }
        assert_eq!((matched, replaced), (360, 360), "{name}");
    }
}

/// A line of the list written by hand without regard to case: its kind,
/// without `-i`, and its fields after it, the collation first, whose cases
/// the rows of `cases` give.
fn hand_case(kind: &str, fields: &[&str], cases: &HashMap<&str, Vec<(char, char, char)>>) {
    let [collation, pattern, text, rest @ ..] = fields else {
        panic!("a bad line {fields:?}");
    };
    let rows = Cases::new(&cases[collation]).expect("rows ascending");
    let (pattern, text) = (unescape(pattern), unescape(text));
    let at = format!("{pattern:?} on {text:?} under {collation}");
    if kind == "refuse" {
        // PostgreSQL's answer is kept for the change that takes the form.
        assert_eq!(rest.len(), 1, "{at}");
        let with = Options::new().case_insensitive(rows);
        for options in [with, with.without_groups(true)] {
            let refusal = Regex::with_options(&pattern, options).expect_err(&at);
            assert_eq!(refusal.kind(), RefusalKind::Form, "{at}");
        }
        return;
    }
    let (regex, test) = case_insensitive(&pattern, rows);
    match (kind, rest) {
        ("match", [expected]) => {
            assert_eq!(found(&regex, &text), *expected, "{at}");
            assert_eq!(found(&test, &text), the_match(expected), "{at}");
        }
        ("replace", [replacement, expected]) => {
            let (replacement, expected) = (unescape(replacement), unescape(expected));
            assert_eq!(
                replaced_every(&regex, &replacement, &text, 0),
                expected,
                "{at}"
            );
        }
        other => panic!("a bad line {other:?}"),
    }
}

/// A line of the list written by hand with the classes of a collation:
/// its kind, without `-c` or `-ci`, whether it is asked without regard to
/// case, and its fields after it, the collation first, whose classes the
/// ranges of `classes` give, and whose cases the rows of `cases`, those
/// of the lines `cases-c`.
fn hand_classes(
    kind: &str,
    insensitive: bool,
    fields: &[&str],
    cases: &HashMap<&str, Vec<(char, char, char)>>,
    classes: &HashMap<&str, [Vec<(char, char)>; 9]>,
) {
    let [collation, pattern, rest @ ..] = fields else {
        panic!("a bad line {fields:?}");
    };
    let rows = Cases::new(&cases[collation]).expect("rows ascending");
    let with = Options::new().classes(given(&classes[collation]));
    let pattern = unescape(pattern);
    if kind == "refuse" {
        assert!(rest.is_empty(), "{rest:?}");
        let insensitive = with.case_insensitive(rows);
        for options in [with, insensitive] {
            for options in [options, options.without_groups(true)] {
                let at = format!("{pattern:?} under {collation}");
                let refusal = Regex::with_options(&pattern, options).expect_err(&at);
                assert_eq!(refusal.kind(), RefusalKind::Form, "{at}");
            }
        }
        return;
    }
    let options = if insensitive {
        with.case_insensitive(rows)
    } else {
        with
    };
    let (regex, test) = both(&pattern, options);
    // A pattern with a bound of a word, whose `alnum` goes past ASCII,
    // may give up a string with a byte past ASCII; the crate's every other
    // answer is the core's.
    let bounded = [r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]"]
        .iter()
        .any(|bound| pattern.contains(bound));
    let past = classes[collation][0]
        .last()
        .is_some_and(|&(_, last)| !last.is_ascii());
    let judged = |found: String, text: &str, expected: &str| {
        if found == GIVEN_UP && bounded && past && !text.is_ascii() {
            expected.to_string()
        } else {
            found
        }
    };
    match (kind, rest) {
        ("match", [text, expected]) => {
            let (text, at) = (
                unescape(text),
                format!("{pattern:?} on {text:?} under {collation}"),
            );
            let matched = the_match(expected);
            assert_eq!(
                judged(found(&regex, &text), &text, expected),
                *expected,
                "{at}"
            );
            assert_eq!(judged(found(&test, &text), &text, matched), matched, "{at}");
        }
        ("replace", [text, replacement, expected]) => {
            let (text, replacement) = (unescape(text), unescape(replacement));
            let at = format!("{pattern:?} {replacement:?} on {text:?} under {collation}");
            let expected = unescape(expected);
            for regex in [&regex, &test] {
                let replaced = replaced_every(regex, &replacement, &text, 0);
                assert_eq!(judged(replaced, &text, &expected), expected, "{at}");
            }
        }
        other => panic!("a bad line {other:?}"),
    }
}

/// The list written by hand: the patterns that must be refused are, the
/// ones that must be taken are, with PostgreSQL's answers and replaced
/// strings, and their matches without the groups too; the ones taken only
/// for a test of a match are refused by `Regex::new` and taken that way,
/// with PostgreSQL's matches, and every other refused pattern is refused
/// that way too; the ones searched for every match from a start, by the
/// classes of `C`, give PostgreSQL's matches and strings with every match
/// replaced; and,
/// without regard to case under each collation by the cases derived from
/// it, the ones taken give PostgreSQL's matches with the flag `i`, both
/// ways, and strings with every match replaced, and the one refused is;
/// and, with the classes of each collation, derived from it, and its
/// cases where without regard to case, the ones taken give PostgreSQL's
/// matches, both ways, and strings with every match replaced, the bounds
/// of a word under `C` among them, and the ones refused are, every way.
#[test]
fn the_list_written_by_hand() {
    let lines = corpus("hand.txt");
    let tests: HashSet<String> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("test\t"))
        .map(|line| unescape(line.split('\t').next().expect("a pattern")))
        .collect();
    assert!(tests.len() >= 5, "{tests:?}");
    let mut cases: HashMap<&str, Vec<(char, char, char)>> = HashMap::new();
    for row in lines.iter().filter_map(|line| line.strip_prefix("cases\t")) {
        let fields: Vec<&str> = row.split('\t').collect();
        let (collation, row) = fields.split_first().expect("a collation");
        cases.entry(collation).or_default().push(case_row(row));
    }
    assert_eq!(cases.len(), 3, "{:?}", cases.keys());
    // The list with classes keeps its own rows of cases, of its own
    // characters, under its own collations.
    let mut class_cases: HashMap<&str, Vec<(char, char, char)>> = HashMap::new();
    for row in lines
        .iter()
        .filter_map(|line| line.strip_prefix("cases-c\t"))
    {
        let fields: Vec<&str> = row.split('\t').collect();
        let (collation, row) = fields.split_first().expect("a collation");
        class_cases
            .entry(collation)
            .or_default()
            .push(case_row(row));
    }
    let mut ranges: HashMap<&str, Vec<&str>> = HashMap::new();
    for row in lines
        .iter()
        .filter_map(|line| line.strip_prefix("classes\t"))
    {
        let (collation, range) = row.split_once('\t').expect("a collation");
        ranges.entry(collation).or_default().push(range);
    }
    // Each line of the list with classes, by its kind and its collation.
    let mut classed = HashMap::<(&str, &str), usize>::new();
    for (&collation, rows) in &ranges {
        classed.insert(("classes", collation), rows.len());
    }
    let classes: HashMap<&str, [Vec<(char, char)>; 9]> = ranges
        .into_iter()
        .map(|(collation, rows)| (collation, class_ranges(rows.into_iter())))
        .collect();
    // The list of every match, by the classes of `C`.
    let c = class_world("classes-c.txt");
    let of_c = Options::new().classes(given(&c.classes));
    let mut limited = HashSet::new();
    let mut searched = 0;
    let mut insensitive = HashMap::<&str, usize>::new();
    for line in &lines {
        let mut fields = line.split('\t');
        let kind = fields.next().expect("a kind");
        if matches!(kind, "cases" | "cases-c" | "classes") {
            continue;
        }
        let with_classes = (kind.strip_suffix("-c").map(|kind| (kind, false)))
            .or_else(|| kind.strip_suffix("-ci").map(|kind| (kind, true)));
        if let Some((plain, case_insensitive)) = with_classes {
            let fields: Vec<&str> = fields.collect();
            hand_classes(plain, case_insensitive, &fields, &class_cases, &classes);
            *classed.entry((kind, fields[0])).or_default() += 1;
            continue;
        }
        if let Some(kind) = kind.strip_suffix("-i") {
            hand_case(kind, &fields.collect::<Vec<_>>(), &cases);
            *insensitive.entry(kind).or_default() += 1;
            continue;
        }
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
                let regex = Regex::with_options(&pattern, of_c)
                    .unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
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
                let regex = Regex::with_options(&pattern, of_c)
                    .unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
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
    // The one refused against four strings under each collation.
    assert_eq!(insensitive.get("refuse"), Some(&12), "{insensitive:?}");
    assert!(insensitive.get("match") > Some(&500), "{insensitive:?}");
    // Under each collation of the list with classes: the ranges of its
    // classes among the list's characters; 149 strings of the patterns
    // with regard to case, and 28 of `upper` and `lower` without it, each
    // matched once and replaced twice, and under `C` 56 and 19 more of the
    // bounds of a word, under the others 33 more of the bounds past ASCII;
    // and the ten refused.
    let mut each = HashMap::new();
    for (collation, ranges, bounds) in [
        ("C", 16, (56, 19)),
        ("pg_c_utf8", 118, (33, 0)),
        ("pg_unicode_fast", 130, (33, 0)),
        ("und-x-icu", 124, (33, 0)),
    ] {
        let (cased, insensitive) = (149 + bounds.0, 28 + bounds.1);
        for (kind, count) in [
            ("classes", ranges),
            ("match-c", cased),
            ("match-ci", insensitive),
            ("replace-c", 2 * cased),
            ("replace-ci", 2 * insensitive),
            ("refuse-c", 10),
        ] {
            each.insert((kind, collation), count);
        }
    }
    assert_eq!(classed, each);
    // Only the two near the bound of memory with both anchors, where the
    // automaton of the whole pattern needs more than the divided parts.
    let expected: HashSet<String> = [r"^(.*)(x.{70})$", r"^x(.*)(y[a-z]{30})$"]
        .map(String::from)
        .into();
    assert_eq!(limited, expected, "refused without groups for a limit");
}
