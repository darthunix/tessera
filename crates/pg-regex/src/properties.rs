//! Property tests: the crate against the model, over patterns of the
//! forms and strings drawn past the small worlds of the corpus.

use proptest::prelude::*;

use crate::model::Model;
use crate::{CallError, Captures, Cases, Class, Classes, Options, RefusalKind, Regex};

/// The atoms of the patterns drawn: characters of one to four bytes and
/// bracket expressions.
const ATOMS: &[&str] = &[
    "a", "b", "é", "😀", ".", "[^a]", "[^é]", "[^😀]", "[ab]", "[a-c]", "\\.", "\\n",
];

/// The atoms of the patterns drawn without regard to case: letters of
/// both cases and those whose cases leave them out or are of other
/// lengths in bytes, as `ſ` and the Kelvin sign, ranges of both cases and
/// bracket expressions with `^`.
const CASE_ATOMS: &[&str] = &[
    "a", "A", "b", "é", "É", "s", "S", "ſ", "k", "\u{212a}", "ǅ", "σ", "ς", "Σ", "i", "I", "ı",
    "İ", ".", "[^A]", "[^ſ]", "[aB]", "[a-c]", "[A-C]", "[ǅ]", "\\.",
];

/// The atoms of the patterns drawn with classes: the class escapes and
/// their complements, named classes alone, beside other members and with
/// `^`, `upper` and `lower`, which read `alpha` without regard to case,
/// and characters the classes tell apart.
const CLASS_ATOMS: &[&str] = &[
    r"\d",
    r"\s",
    r"\w",
    r"\D",
    r"\S",
    r"\W",
    "[[:alpha:]]",
    "[[:upper:]]",
    "[[:lower:]]",
    "[^[:alnum:]]",
    "[^[:lower:]]",
    r"[\w.-]",
    r"[a\D]",
    r"[^\W]",
    "[[:space:][:digit:]_]",
    "[[:xdigit:]]",
    "[[:punct:]]",
    "a",
    "A",
    "é",
    "5",
    ".",
];

/// The characters of the strings drawn with classes, ascending: some of
/// each class of `C`, and beyond ASCII a letter, a digit of another
/// script, and characters of three and four bytes.
const CLASS_CHARS: [char; 15] = [
    '\t', '\n', ' ', '-', '.', '5', 'A', 'Z', '_', 'a', 'z', 'é', '٣', '中', '😀',
];

/// The nine classes, in the order of [`Class`].
const NINE: [Class; 9] = [
    Class::Alnum,
    Class::Alpha,
    Class::Digit,
    Class::Graph,
    Class::Lower,
    Class::Print,
    Class::Punct,
    Class::Space,
    Class::Upper,
];

/// The constraints of the patterns drawn, each a part of its own.
const CONSTRAINTS: &[&str] = &["^", "$", r"\A", r"\Z"];

/// The bounds of a word, atoms of [`WORD_ATOMS`] never quantified.
const BOUNDS: &[&str] = &[r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]"];

/// The atoms of the patterns drawn with the bounds of a word by the
/// classes of `C`: the bounds, characters of a word and of none, of one to
/// four bytes, and classes of words.
const WORD_ATOMS: &[&str] = &[
    r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]", "a", "b", "5", "_", " ", "é", "中", ".",
    r"\w", r"\W", "[a-c]", "[^a]",
];

/// [`WORD_ATOMS`] but `\w` and `\W`, which read `alnum` past ASCII, for
/// the patterns drawn by an `alnum` given over ASCII alone.
const BOUND_ATOMS: &[&str] = &[
    r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]", "a", "b", "5", "_", " ", "é", "中", ".",
    "[a-c]", "[^a]",
];

/// The characters of the strings drawn with the bounds of a word: ASCII
/// letters, a digit, `_` and a space, and characters of two to four bytes.
const WORD_CHARS: [char; 9] = ['a', 'b', 'c', '5', '_', ' ', 'é', '中', '😀'];

/// An atom of `atoms` with no group, its quantifier, or none, a bound of
/// a word among them never quantified; or, one time in seven, a
/// constraint, never followed by a quantifier, which the groups around it
/// may have where they capture nothing.
fn piece(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    let atom = prop::sample::select(atoms);
    let quantifier = prop_oneof![
        Just(""),
        Just(""),
        Just("?"),
        Just("*"),
        Just("+"),
        Just("{2}"),
        Just("{0,2}"),
        Just("{1,}"),
    ];
    prop_oneof![
        6 => (atom, quantifier).prop_map(|(atom, quantifier)| {
            let quantifier = if BOUNDS.contains(&atom) { "" } else { quantifier };
            format!("{atom}{quantifier}")
        }),
        1 => prop::sample::select(CONSTRAINTS).prop_map(str::to_string),
    ]
}

/// A part with no group that captures: pieces, groups that do not capture
/// and `|` inside them, quantified or not.
fn plain(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    piece(atoms).prop_recursive(2, 4, 2, |inner| {
        let sequence = prop::collection::vec(inner, 1..3).prop_map(|parts| parts.concat());
        let quantifier = prop_oneof![Just(""), Just("?"), Just("*"), Just("{1,2}")];
        prop_oneof![
            (sequence.clone(), quantifier.clone()).prop_map(|(body, q)| format!("(?:{body}){q}")),
            (sequence.clone(), sequence, quantifier)
                .prop_map(|(left, right, q)| format!("(?:{left}|{right}){q}")),
        ]
    })
}

/// A part that may hold groups that capture: plain parts, groups that
/// capture, and groups that do not capture around them, never quantified.
fn capturing(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    plain(atoms).prop_recursive(3, 8, 3, |inner| {
        let sequence = prop::collection::vec(inner, 1..3).prop_map(|parts| parts.concat());
        prop_oneof![
            3 => sequence.clone().prop_map(|body| format!("({body})")),
            1 => sequence.clone().prop_map(|body| format!("(?:{body})")),
            1 => sequence,
        ]
    })
}

/// A pattern of the forms: one or more parts, with or without anchors
/// first and last, beside those the parts hold.
/// The sizes keep patterns short, some 55 characters, with a group that
/// captures in three of four: a pattern past a bound of memory is rare,
/// and a test of 256 patterns takes about a second.
fn pattern(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    (
        any::<bool>(),
        prop::collection::vec(capturing(atoms), 1..3),
        any::<bool>(),
    )
        .prop_map(|(start, parts, end)| {
            format!(
                "{}{}{}",
                if start { "^" } else { "" },
                parts.concat(),
                if end { "$" } else { "" }
            )
        })
}

/// A part of a pattern for a test of a match: pieces, and groups that
/// capture or do not around them, quantified or not, with a `|` inside
/// or not.
fn tested_part(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    piece(atoms).prop_recursive(3, 8, 3, |inner| {
        let sequence = prop::collection::vec(inner, 1..3).prop_map(|parts| parts.concat());
        let open = prop_oneof![Just("("), Just("(?:")];
        let quantifier = prop_oneof![Just(""), Just("?"), Just("*"), Just("+"), Just("{1,2}")];
        prop_oneof![
            (open.clone(), sequence.clone(), quantifier.clone())
                .prop_map(|(open, body, q)| format!("{open}{body}){q}")),
            (open, sequence.clone(), sequence, quantifier)
                .prop_map(|(open, left, right, q)| format!("{open}{left}|{right}){q}")),
        ]
    })
}

/// A pattern for a test of a match: one or two parts, with or without
/// anchors, or two branches of a `|` outside every group.
fn tested(atoms: &'static [&'static str]) -> impl Strategy<Value = String> {
    let parts = || prop::collection::vec(tested_part(atoms), 1..3).prop_map(|parts| parts.concat());
    prop_oneof![
        (any::<bool>(), parts(), any::<bool>()).prop_map(|(start, body, end)| {
            format!(
                "{}{body}{}",
                if start { "^" } else { "" },
                if end { "$" } else { "" }
            )
        }),
        (parts(), parts()).prop_map(|(left, right)| format!("{left}|{right}")),
    ]
}

/// A string of characters of one to four bytes, newlines among them.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just('a'),
            Just('b'),
            Just('c'),
            Just('é'),
            Just('€'),
            Just('😀'),
            Just('\n'),
            Just('.'),
        ],
        0..64,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

/// A long string over few letters, where a concatenation's right side
/// is tried from many candidates and its walks run past their budget.
fn long_text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop_oneof![Just('a'), Just('b'), Just('é')], 64..200)
        .prop_map(|chars| chars.into_iter().collect())
}

/// A string, short of many letters in three of four, long of few in one.
fn any_text() -> impl Strategy<Value = String> {
    prop_oneof![3 => text(), 1 => long_text()]
}

/// A string of letters of both cases, those of [`CASE_ATOMS`] and their
/// cases among them, of other characters of one to four bytes and of
/// newlines.
fn case_text() -> impl Strategy<Value = String> {
    let letters = "aAbBcCéÉsSſkK\u{212a}ǅǆǄσςΣiIıİ😀.\n";
    prop::collection::vec(
        prop::sample::select(letters.chars().collect::<Vec<_>>()),
        0..64,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

/// The lower and the upper case of a character by the rules of `C`: an
/// ASCII letter has two, any other character itself alone.
pub(crate) fn ascii(c: char) -> (char, char) {
    (c.to_ascii_lowercase(), c.to_ascii_uppercase())
}

/// The lower and the upper case of a character by Unicode's simple
/// mappings, as `pg_c_utf8` and ICU give them: the full mappings of Rust
/// where they give one character, which are the simple ones, and the
/// character itself where they give more but for `İ`, whose simple lower
/// case is `i`. Exact for the characters the tests draw.
pub(crate) fn simple(c: char) -> (char, char) {
    fn one(mut chars: impl Iterator<Item = char>, c: char) -> char {
        match (chars.next(), chars.next()) {
            (Some(only), None) => only,
            _ => c,
        }
    }
    if c == 'İ' {
        return ('i', 'İ');
    }
    (one(c.to_lowercase(), c), one(c.to_uppercase(), c))
}

/// The lower and the upper case of a character by a Turkish collation of
/// libc: `i` and `I` by the Turkish rules, every other by
/// [`simple`].
pub(crate) fn turkish(c: char) -> (char, char) {
    match c {
        'i' => ('i', 'İ'),
        'I' => ('ı', 'I'),
        _ => simple(c),
    }
}

/// The rows a caller gives to compile `pattern` without regard to case
/// by `case`: those of the pattern's characters and of ASCII but U+0000,
/// ascending.
pub(crate) fn rows(pattern: &str, case: fn(char) -> (char, char)) -> Vec<(char, char, char)> {
    let mut chars: Vec<char> = pattern.chars().chain('\u{1}'..='\u{7f}').collect();
    chars.sort_unstable();
    chars.dedup();
    chars
        .into_iter()
        .map(|c| {
            let (lower, upper) = case(c);
            (c, lower, upper)
        })
        .collect()
}

/// The nine classes of `C`, by PostgreSQL's table of ASCII
/// (`pg_char_properties`), each as its ranges.
pub(crate) fn c_classes() -> Vec<(Class, Vec<(char, char)>)> {
    let tests: [fn(char) -> bool; 9] = [
        |c| c.is_ascii_alphanumeric(),
        |c| c.is_ascii_alphabetic(),
        |c| c.is_ascii_digit(),
        |c| c.is_ascii_graphic(),
        |c| c.is_ascii_lowercase(),
        |c| c.is_ascii_graphic() || c == ' ',
        |c| c.is_ascii_punctuation(),
        |c| matches!(c, '\t'..='\r' | ' '),
        |c| c.is_ascii_uppercase(),
    ];
    NINE.into_iter()
        .zip(tests)
        .map(|(class, test)| {
            let mut ranges: Vec<(char, char)> = Vec::new();
            for c in ('\0'..='\x7f').filter(|&c| test(c)) {
                match ranges.last_mut() {
                    Some(last) if u32::from(last.1) + 1 == u32::from(c) => last.1 = c,
                    _ => ranges.push((c, c)),
                }
            }
            (class, ranges)
        })
        .collect()
}

/// The classes of `ranges`, each given.
pub(crate) fn given(ranges: &[(Class, Vec<(char, char)>)]) -> Classes<'_> {
    ranges
        .iter()
        .fold(Classes::new(), |classes, (class, ranges)| {
            classes
                .with(*class, ranges)
                .expect("ranges ascending and apart")
        })
}

/// Classes drawn: those of `C`, or, for each class, the characters of
/// [`CLASS_CHARS`] a mask drawn picks, each a range.
fn drawn_classes() -> impl Strategy<Value = Vec<(Class, Vec<(char, char)>)>> {
    prop_oneof![
        Just(c_classes()),
        any::<[u16; 9]>().prop_map(|masks| {
            NINE.into_iter()
                .zip(masks)
                .map(|(class, mask)| {
                    let picked = CLASS_CHARS
                        .iter()
                        .enumerate()
                        .filter(|&(at, _)| mask >> at & 1 == 1)
                        .map(|(_, &c)| (c, c));
                    (class, picked.collect())
                })
                .collect()
        }),
    ]
}

/// A string of the characters the classes tell apart, newlines among
/// them.
fn class_text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(CLASS_CHARS.to_vec()), 0..48)
        .prop_map(|chars| chars.into_iter().collect())
}

/// A string of [`WORD_CHARS`].
fn word_text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(WORD_CHARS.to_vec()), 0..48)
        .prop_map(|chars| chars.into_iter().collect())
}

/// A string of [`WORD_CHARS`], or of those of ASCII alone.
fn word_text_or_ascii() -> impl Strategy<Value = String> {
    let ascii: Vec<char> = WORD_CHARS.into_iter().filter(char::is_ascii).collect();
    prop_oneof![
        word_text(),
        prop::collection::vec(prop::sample::select(ascii), 0..48)
            .prop_map(|chars| chars.into_iter().collect()),
    ]
}

/// A mapping of case drawn: of `C`, of Unicode's simple mappings, or of a
/// Turkish `i`.
fn mapping() -> impl Strategy<Value = fn(char) -> (char, char)> {
    prop::sample::select(vec![ascii as fn(char) -> (char, char), simple, turkish])
}

/// A replacement of escapes, characters and a `\` at the end or not.
fn replacement() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just(r"\1"),
            Just(r"\2"),
            Just(r"\9"),
            Just(r"\&"),
            Just(r"\\"),
            Just(r"\0"),
            Just(r"\x"),
            Just(r"\é"),
            Just("\\"),
            Just("a"),
            Just("é"),
            Just("1"),
        ],
        0..6,
    )
    .prop_map(|parts| parts.concat())
}

/// The string the crate writes for `text`, alone, and its length asked
/// first.
fn replaced(regex: &Regex, replacement: &crate::Replacement, text: &str) -> String {
    let haystacks = [text.as_bytes()];
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut answers = [crate::Captures::default()];
    regex
        .find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
        .expect("a scratch area of the string's size");
    let (length, _) = replacement
        .length(&haystacks, &answers, &mut { u64::MAX })
        .expect("an answer a string");
    let mut buffer = vec![0; length];
    replacement
        .write(&haystacks, &answers, length, &mut buffer, &mut [0], &mut {
            u64::MAX
        })
        .expect("a buffer of the length");
    String::from_utf8(buffer).expect("UTF-8 from UTF-8")
}

/// An answer as the model gives one: the match, then each group; none
/// without a match.
type Answer = Option<Vec<Option<(usize, usize)>>>;

/// The crate's answer as the model gives one, or the error of a string
/// given up.
fn answer(regex: &Regex, text: &str) -> Result<Answer, CallError> {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let captures = regex.find(text.as_bytes(), &mut scratch, &mut { u64::MAX })?;
    Ok(captures.matched()?.then(|| pieces(regex, &captures)))
}

/// A match as the model gives one: the match, then each group.
fn pieces(regex: &Regex, captures: &Captures) -> Vec<Option<(usize, usize)>> {
    (0..=regex.groups())
        .map(|index| captures.get(index).map(|range| (range.start, range.end)))
        .collect()
}

/// The matches the model gives of a string, one after another.
type Every = Vec<Vec<Option<(usize, usize)>>>;

/// Every match the crate gives of `hay` from its character `start`, over
/// `scratch` and within `budget`, and the error that ended them, if any.
fn every(
    regex: &Regex,
    hay: &[u8],
    start: usize,
    scratch: &mut [u64],
    budget: &mut u64,
) -> (Every, Option<CallError>) {
    let mut matches = regex.matches(hay, start, scratch, budget);
    let mut found = Vec::new();
    loop {
        match matches.next_match() {
            Ok(Some(answer)) => {
                assert_eq!(answer.matched(), Ok(true), "a match given is a match");
                found.push(pieces(regex, &answer));
            }
            Ok(None) => return (found, None),
            Err(error) => return (found, Some(error)),
        }
    }
}

/// Every match of each string from its start by each of `regexes`, a
/// pattern compiled with the automata of the right sides forward and
/// without them, over a scratch area left full, against the model: the
/// model's matches, or, for a string given up, the model's first ones
/// before the error; the work within the bound of every match. And every
/// match replaced by `replacement`, in two calls as a caller that keeps
/// the string makes them, one that counts the bytes and one that copies
/// them within the steps the first took, over the scratch area the first
/// left: the model's string, or the same string given up; the work that
/// of the matches, a step a match and a part, and a step a byte given.
fn every_as_the_model(
    regexes: &[Regex],
    model: &Model,
    pattern: &str,
    texts: &[(String, usize)],
    replacement: &str,
) -> Result<(), TestCaseError> {
    let replacing = crate::Replacement::new(replacement);
    for (text, start) in texts {
        // From the first character to two past the last.
        let start = start % (text.chars().count() + 3);
        let expected = model.matches(text, start);
        for regex in regexes {
            let mut scratch = vec![u64::MAX; Regex::scratch_words(text.len())];
            let ((found, error), count) = crate::count::counted(|| {
                every(regex, text.as_bytes(), start, &mut scratch, &mut {
                    u64::MAX
                })
            });
            let given = found.len().min(expected.len());
            match error {
                None => prop_assert_eq!(
                    &found,
                    &expected,
                    "{:?} on {:?} from {}",
                    pattern,
                    text,
                    start
                ),
                Some(CallError::GaveUp) => prop_assert_eq!(
                    &found[..],
                    &expected[..given],
                    "{:?} given up on {:?} from {}",
                    pattern,
                    text,
                    start
                ),
                Some(error) => prop_assert!(false, "{:?} on {:?}: {}", pattern, text, error),
            }
            let most = crate::count::every_bound(regex, text.len(), found.len());
            prop_assert!(
                count.steps <= most.steps && count.words <= most.words,
                "{:?} on {:?}: {:?} past {:?}",
                pattern,
                text,
                count,
                most
            );
            let mut length = 0;
            let mut counting = u64::MAX;
            let (sized, work) = crate::count::counted(|| {
                replacing.replace_every(
                    regex,
                    text.as_bytes(),
                    start,
                    &mut scratch,
                    &mut counting,
                    |piece| {
                        length += piece.len();
                    },
                )
            });
            // A replacement of six parts at most, within its budget: the
            // string given up only by its search.
            prop_assert_eq!(
                sized.err(),
                error,
                "{:?} {:?} on {:?}",
                pattern,
                replacement,
                text
            );
            prop_assert_eq!(
                work,
                crate::count::Count {
                    steps: count.steps
                        + crate::count::replacement_bound(&replacing, found.len(), length),
                    words: count.words,
                }
            );
            prop_assert_eq!(u64::MAX - counting, work.steps + work.words);
            let mut copying = u64::MAX - counting;
            let mut out = Vec::with_capacity(length);
            let copied = replacing.replace_every(
                regex,
                text.as_bytes(),
                start,
                &mut scratch,
                &mut copying,
                |piece| {
                    out.extend_from_slice(piece);
                },
            );
            prop_assert_eq!((copied, copying, out.len()), (sized, 0, length));
            if error.is_none() {
                prop_assert_eq!(
                    String::from_utf8(out).expect("UTF-8 from UTF-8"),
                    model.replace_every(text, start, replacement),
                    "{:?} {:?} on {:?} from {}",
                    pattern,
                    replacement,
                    text,
                    start
                );
            }
        }
    }
    Ok(())
}

/// The pattern compiled by `compile`, or none when it is past a limit,
/// rare at these sizes; a refusal of form fails, as the generators make
/// only patterns of the forms.
fn compiled(
    pattern: &str,
    compile: impl FnOnce(&str) -> Result<Regex, crate::Refusal>,
) -> Result<Option<Regex>, TestCaseError> {
    match compile(pattern) {
        Ok(regex) => Ok(Some(regex)),
        Err(refusal) => {
            prop_assert_eq!(
                refusal.kind(),
                RefusalKind::Limit,
                "{:?}: {}",
                pattern,
                refusal
            );
            Ok(None)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// The crate gives the model's answer, which is PostgreSQL's rule,
    /// with the right sides' automata forward and without them, and by the
    /// walks that look as by those that do not.
    #[test]
    fn the_crate_answers_as_the_model(
        pattern in pattern(ATOMS),
        texts in prop::collection::vec(any_text(), 1..4),
        replacement in replacement(),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let model = Model::new(&pattern).expect("the model takes what the crate takes");
        let replacing = crate::Replacement::new(&replacement);
        let two_walks = regex.clone().without_forwards();
        let looking = regex.clone().looking();
        for text in &texts {
            let found = model.find(text);
            prop_assert_eq!(answer(&regex, text), Ok(found.clone()), "{:?} on {:?}", pattern, text);
            prop_assert_eq!(answer(&two_walks, text), Ok(found.clone()), "{:?} by two walks on {:?}", pattern, text);
            prop_assert_eq!(answer(&looking, text), Ok(found.clone()), "{:?} looking on {:?}", pattern, text);
            prop_assert_eq!(
                replaced(&regex, &replacing, text),
                Model::replaced(text, found.as_deref(), &replacement),
                "{:?} {:?} on {:?}", pattern, replacement, text
            );
        }
    }

    /// Compiled without groups, the crate gives the model's match, which
    /// is PostgreSQL's rule, and no group, and a replacement reads its
    /// answers as those of any pattern without groups. A pattern past a
    /// limit is skipped: counted once over 20 000 drawn, 56 were, some
    /// 0.3 per cent, long ones with a `|` outside every group.
    #[test]
    fn a_test_answers_as_the_model(
        pattern in tested(ATOMS),
        texts in prop::collection::vec(any_text(), 1..4),
        replacement in replacement(),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new_without_groups)? else {
            return Ok(());
        };
        prop_assert_eq!(regex.groups(), 0, "{:?}", pattern);
        let model = Model::new_without_groups(&pattern).expect("the model takes what the crate takes");
        let replacing = crate::Replacement::new(&replacement);
        for text in &texts {
            let found = model.find(text);
            prop_assert_eq!(answer(&regex, text), Ok(found.clone()), "{:?} on {:?}", pattern, text);
            prop_assert_eq!(
                replaced(&regex, &replacing, text),
                Model::replaced(text, found.as_deref(), &replacement),
                "{:?} {:?} on {:?}", pattern, replacement, text
            );
        }
    }

    /// A batch gives each string the answer of a call over it alone, its
    /// scratch area left as earlier strings left it, and its work stays
    /// within the bound; in half the batches sixteen strings that pass
    /// every check the engine can make come first, so the batch drops its
    /// check for the strings drawn: the common start of the literals a
    /// match begins with, the literal every match holds, and the one it
    /// holds past that start.
    #[test]
    fn a_batch_answers_each_string_alone(pattern in pattern(ATOMS), drawn in prop::collection::vec(any_text(), 0..8), first in 0..2usize) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let node = crate::parse::parse(&pattern).expect("taken").node;
        let prefix = crate::literals::prefix(&crate::automata::hir(&node));
        // Bytes, as the common start may end inside a character.
        let passing = [
            &prefix[..],
            crate::literals::held(&node, b"").unwrap_or_default().as_bytes(),
            crate::literals::held(&node, &prefix).unwrap_or_default().as_bytes(),
        ]
        .concat();
        let mut bits = vec![0; Regex::scratch_words(passing.len())];
        let mut passed = crate::Captures::default();
        let checked = if regex.engine.looks() {
            regex.engine.find::<true>(&passing, crate::search::First, &mut bits, true, &mut passed, &mut { u64::MAX })
        } else {
            regex.engine.find::<false>(&passing, crate::search::First, &mut bits, true, &mut passed, &mut { u64::MAX })
        };
        prop_assert_ne!(checked, Ok(Some(true)));
        let mut texts = vec![passing; 16 * first];
        texts.extend(drawn.into_iter().map(String::into_bytes));
        let haystacks: Vec<&[u8]> = texts.iter().map(Vec::as_slice).collect();
        let longest = texts.iter().map(Vec::len).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![crate::Captures::default(); texts.len()];
        let (done, count) = crate::count::counted(|| regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX }));
        prop_assert_eq!(done, Ok(texts.len()));
        let most = crate::count::bound(&regex, &haystacks);
        prop_assert!(count.steps <= most.steps && count.words <= most.words, "{:?} past {:?}", count, most);
        for (text, batched) in texts.iter().zip(&answers) {
            let mut alone = vec![0; Regex::scratch_words(text.len())];
            prop_assert_eq!(regex.find(text, &mut alone, &mut { u64::MAX }).expect("room enough"), *batched);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// A batch within a budget, from none up to its whole work, answers its
    /// strings from the first, each as alone, and leaves the rest not
    /// finished with nothing of its budget left; it does at most its
    /// budget and one unit, a unit one more step than the longest string
    /// has bytes, and a budget of its whole work answers all. The sizing of
    /// the replaced strings the same, a unit at most the larger of that and
    /// the replacement's text; and the write, given the length and the
    /// steps of a whole sizing, writes every string in those steps.
    #[test]
    fn a_batch_within_a_budget(
        pattern in pattern(ATOMS),
        drawn in prop::collection::vec(any_text(), 0..8),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let haystacks: Vec<&[u8]> = drawn.iter().map(String::as_bytes).collect();
        let strings = haystacks.len();
        let longest = drawn.iter().map(String::len).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let alone: Vec<crate::Captures> = haystacks
            .iter()
            .map(|hay| regex.find(hay, &mut scratch, &mut { u64::MAX }).expect("room enough"))
            .collect();
        let mut answers = vec![crate::Captures::default(); strings];
        let mut left = u64::MAX;
        regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut left).expect("room enough");
        let work = u64::MAX - left;
        let unit = longest as u64 + 1;
        let budgets = |whole: u64| {
            [0, 1, whole.saturating_sub(1), whole]
                .into_iter()
                .chain(cuts.iter().map(move |cut| cut % (whole + 1)))
        };
        for budget in budgets(work) {
            let mut left = budget;
            let (done, count) = crate::count::counted(|| {
                regex.find_batch(&haystacks, &mut scratch, &mut answers, &mut left)
            });
            let answered = done.expect("room enough");
            let spent = count.steps + count.words;
            prop_assert!(spent <= budget + unit, "{} past {} and {}", spent, budget, unit);
            prop_assert_eq!(left, budget.saturating_sub(spent));
            prop_assert_eq!(&answers[..answered], &alone[..answered]);
            if answered < strings {
                prop_assert_eq!(left, 0);
            }
            if budget >= work {
                prop_assert_eq!(answered, strings);
            }
        }
        let replacing = crate::Replacement::new(&replacement);
        let lengths: Vec<usize> = haystacks
            .iter()
            .zip(&alone)
            .map(|(hay, answer)| {
                replacing.length(&[hay], &[*answer], &mut { u64::MAX }).expect("a slot").0
            })
            .collect();
        let mut left = u64::MAX;
        let (length, _) = replacing.length(&haystacks, &alone, &mut left).expect("slots");
        let sizing = u64::MAX - left;
        let unit = unit.max(replacement.len() as u64);
        for budget in budgets(sizing) {
            let mut left = budget;
            let (done, count) = crate::count::counted(|| {
                replacing.length(&haystacks, &alone, &mut left)
            });
            let (measured_length, measured) = done.expect("slots");
            prop_assert!(count.steps <= budget + unit, "{:?} past {} and {}", count, budget, unit);
            prop_assert_eq!(left, budget.saturating_sub(count.steps));
            prop_assert_eq!(measured_length, lengths[..measured].iter().sum::<usize>());
            if measured < strings {
                prop_assert_eq!(left, 0);
            }
            if budget >= sizing {
                prop_assert_eq!(measured, strings);
            }
        }
        let mut buffer = vec![0; length];
        let mut ends = vec![0; strings];
        let mut left = sizing;
        let (done, count) = crate::count::counted(|| {
            replacing.write(&haystacks, &alone, length, &mut buffer, &mut ends, &mut left)
        });
        prop_assert_eq!(done, Ok(()));
        prop_assert_eq!((count.steps, left), (sizing, 0));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Every match the crate gives from a start, from the first character
    /// to two past the last, is the model's, which is PostgreSQL's loop
    /// of `regexp_replace` with the flag `g`, with the right sides'
    /// automata forward and without them, and by the walks that look.
    #[test]
    fn every_match_as_the_model(
        pattern in pattern(ATOMS),
        texts in prop::collection::vec((any_text(), any::<usize>()), 1..4),
        replacement in replacement(),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let model = Model::new(&pattern).expect("the model takes what the crate takes");
        let two_walks = regex.clone().without_forwards();
        let looking = regex.clone().looking();
        every_as_the_model(&[regex, two_walks, looking], &model, &pattern, &texts, &replacement)?;
    }

    /// Compiled without groups, every match is the model's too, and so is
    /// the string with every match replaced.
    #[test]
    fn every_match_of_a_test_as_the_model(
        pattern in tested(ATOMS),
        texts in prop::collection::vec((any_text(), any::<usize>()), 1..4),
        replacement in replacement(),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new_without_groups)? else {
            return Ok(());
        };
        let model = Model::new_without_groups(&pattern).expect("the model takes what the crate takes");
        every_as_the_model(&[regex], &model, &pattern, &texts, &replacement)?;
    }

    /// The matches of a batch of strings, searched one string after
    /// another within one budget of a call, from none up to their whole
    /// work, over one scratch area; and the strings with every match
    /// replaced, one after another the same way. Each string finished gives
    /// its matches or its replaced string as alone, or is given up as
    /// alone; the first not finished gives `BudgetSpent` with nothing of
    /// the budget left; the call does at most its budget and one unit, a
    /// unit one more step than the longest string has bytes, or the
    /// replacement's length where it is longer; and a budget of its whole
    /// work finishes every string.
    #[test]
    fn every_match_within_a_budget(
        pattern in pattern(ATOMS),
        drawn in prop::collection::vec(any_text(), 0..8),
        start in 0..4usize,
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let longest = drawn.iter().map(String::len).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let unit = longest as u64 + 1;
        let search = |text: &str, scratch: &mut [u64], budget: &mut u64| {
            every(&regex, text.as_bytes(), start, scratch, budget)
        };
        one_after_another(&drawn, &mut scratch, unit, &cuts, search)?;
        let replacing = crate::Replacement::new(&replacement);
        let replace = |text: &str, scratch: &mut [u64], budget: &mut u64| {
            let mut out = Vec::new();
            let done = replacing.replace_every(&regex, text.as_bytes(), start, scratch, budget, |piece| {
                out.extend_from_slice(piece);
            });
            // The pieces given before an error have no meaning.
            (done.is_ok().then_some(out), done.err())
        };
        let unit = unit.max(replacement.len() as u64);
        one_after_another(&drawn, &mut scratch, unit, &cuts, replace)?;
    }
}

/// The first match of each of `drawn` from its character `start`, by a
/// batch of `find_batch_from` of each of `regexes`, compiled from
/// `pattern`, over a scratch area left full: the model's first match from
/// that start, and the first that `matches` gives; the call's work within
/// the bound of `find_batch` and a step a byte for the count of the
/// characters, all of it charged to the budget, with no check where the
/// budget covers that bound. Within a budget, from none up to its whole
/// work, the batch answers its strings from the first, as they are
/// answered with no bound, and leaves the rest not finished with nothing
/// of its budget left; it does at most its budget and one unit, a unit
/// one more step than the longest string has bytes; and a budget of its
/// whole work answers all in the same steps, whether it covers the bound,
/// with no check, or each unit is checked.
fn first_from_as_the_model(
    regexes: &[Regex],
    model: &Model,
    pattern: &str,
    drawn: &[String],
    start: usize,
    cuts: &[u64],
) -> Result<(), TestCaseError> {
    let haystacks: Vec<&[u8]> = drawn.iter().map(String::as_bytes).collect();
    let strings = haystacks.len();
    let longest = drawn.iter().map(String::len).max().unwrap_or(0);
    let bytes: usize = drawn.iter().map(String::len).sum();
    for regex in regexes {
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); strings];
        let mut left = u64::MAX;
        let checks = crate::search::checks();
        let (done, count) = crate::count::counted(|| {
            regex.find_batch_from(&haystacks, start, &mut scratch, &mut answers, &mut left)
        });
        prop_assert_eq!(done, Ok(strings));
        // Strings of 200 characters at most: the bound is covered.
        prop_assert_eq!(crate::search::checks(), checks);
        let work = u64::MAX - left;
        prop_assert_eq!(work, count.steps + count.words);
        let most = crate::count::bound(regex, &haystacks);
        prop_assert!(
            count.steps <= most.steps + bytes as u64 && count.words <= most.words,
            "{:?} from {}: {:?} past {:?} and {}",
            pattern,
            start,
            count,
            most,
            bytes
        );
        for (text, answer) in drawn.iter().zip(&answers) {
            let expected = model.matches(text, start).into_iter().next();
            prop_assert_eq!(
                answer
                    .matched()
                    .map(|matched| matched.then(|| pieces(regex, answer))),
                Ok(expected),
                "{:?} on {:?} from {}",
                pattern,
                text,
                start
            );
            let (mut alone, mut budget) = (vec![0; Regex::scratch_words(text.len())], u64::MAX);
            let mut matches = regex.matches(text.as_bytes(), start, &mut alone, &mut budget);
            let first = matches.next_match().map(Option::unwrap_or_default);
            prop_assert_eq!(
                first,
                Ok(*answer),
                "{:?} on {:?} from {}",
                pattern,
                text,
                start
            );
        }
        let unit = longest as u64 + 1;
        let budgets = [0, 1, work.saturating_sub(1), work]
            .into_iter()
            .chain(cuts.iter().map(|cut| cut % (work + 1)));
        let mut within = vec![Captures::default(); strings];
        for budget in budgets {
            let mut left = budget;
            let (done, count) = crate::count::counted(|| {
                regex.find_batch_from(&haystacks, start, &mut scratch, &mut within, &mut left)
            });
            let answered = done.expect("room enough");
            let spent = count.steps + count.words;
            prop_assert!(
                spent <= budget + unit,
                "{} past {} and {}",
                spent,
                budget,
                unit
            );
            prop_assert_eq!(left, budget.saturating_sub(spent));
            prop_assert_eq!(&within[..answered], &answers[..answered]);
            if answered < strings {
                prop_assert_eq!(left, 0);
            }
            if budget >= work {
                prop_assert_eq!((answered, spent), (strings, work));
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// The first match of each string of a batch from a start, from the
    /// first character to two past the last of the longest string, is the
    /// model's first match from it, which is PostgreSQL's, and the first
    /// that `matches` gives, with the right sides' automata forward and
    /// without them and by the walks that look, within the bounds and the
    /// budgets of a call.
    #[test]
    fn the_first_match_from_a_start_as_the_model(
        pattern in pattern(ATOMS),
        drawn in prop::collection::vec(any_text(), 0..8),
        start in any::<usize>(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new)? else {
            return Ok(());
        };
        let model = Model::new(&pattern).expect("the model takes what the crate takes");
        let most = drawn.iter().map(|text| text.chars().count()).max().unwrap_or(0);
        let start = start % (most + 3);
        let two_walks = regex.clone().without_forwards();
        let looking = regex.clone().looking();
        first_from_as_the_model(&[regex, two_walks, looking], &model, &pattern, &drawn, start, &cuts)?;
    }

    /// Compiled without groups, the first match from a start is the
    /// model's too.
    #[test]
    fn the_first_match_of_a_test_from_a_start_as_the_model(
        pattern in tested(ATOMS),
        drawn in prop::collection::vec(any_text(), 0..8),
        start in any::<usize>(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let Some(regex) = compiled(&pattern, Regex::new_without_groups)? else {
            return Ok(());
        };
        let model = Model::new_without_groups(&pattern).expect("the model takes what the crate takes");
        let most = drawn.iter().map(|text| text.chars().count()).max().unwrap_or(0);
        let start = start % (most + 3);
        first_from_as_the_model(&[regex], &model, &pattern, &drawn, start, &cuts)?;
    }
}

/// The checks of a pattern compiled as `options` say, without regard to
/// case or by classes: the first match and the replaced string of each
/// string, every match from a drawn start and every match replaced, and
/// the first match of the batch from a start, each the model's for the
/// same options.
fn options_as_the_model(
    pattern: &str,
    options: Options<'_>,
    texts: &[(String, usize)],
    replacement: &str,
    cuts: &[u64],
) -> Result<(), TestCaseError> {
    let Some(regex) = compiled(pattern, |pattern| Regex::with_options(pattern, options))? else {
        return Ok(());
    };
    let model =
        Model::with_options(pattern, options).expect("the model takes what the crate takes");
    let replacing = crate::Replacement::new(replacement);
    let two_walks = regex.clone().without_forwards();
    for (text, _) in texts {
        let found = model.find(text);
        prop_assert_eq!(
            answer(&regex, text),
            Ok(found.clone()),
            "{:?} on {:?}",
            pattern,
            text
        );
        prop_assert_eq!(
            answer(&two_walks, text),
            Ok(found.clone()),
            "{:?} by two walks on {:?}",
            pattern,
            text
        );
        prop_assert_eq!(
            replaced(&regex, &replacing, text),
            Model::replaced(text, found.as_deref(), replacement),
            "{:?} {:?} on {:?}",
            pattern,
            replacement,
            text
        );
    }
    let regexes = [regex, two_walks];
    every_as_the_model(&regexes, &model, pattern, texts, replacement)?;
    let drawn: Vec<String> = texts.iter().map(|(text, _)| text.clone()).collect();
    let most = drawn
        .iter()
        .map(|text| text.chars().count())
        .max()
        .unwrap_or(0);
    let start = texts.first().map_or(0, |&(_, start)| start % (most + 3));
    first_from_as_the_model(&regexes, &model, pattern, &drawn, start, cuts)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Compiled without regard to case by the rows of a drawn mapping for
    /// the pattern's characters and ASCII, the crate gives the model's
    /// first match, every match and the strings replaced, over strings of
    /// letters of both cases, with the right sides' automata forward and
    /// without them.
    #[test]
    fn case_as_the_model_with_groups(
        pattern in pattern(CASE_ATOMS),
        case in mapping(),
        texts in prop::collection::vec((case_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let rows = rows(&pattern, case);
        let cases = Cases::new(&rows).expect("rows ascending");
        let options = Options::new().case_insensitive(cases);
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }

    /// Compiled without regard to case and without its groups, the crate
    /// gives the model's answers too.
    #[test]
    fn case_as_the_model_without_groups(
        pattern in tested(CASE_ATOMS),
        case in mapping(),
        texts in prop::collection::vec((case_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let rows = rows(&pattern, case);
        let cases = Cases::new(&rows).expect("rows ascending");
        let options = Options::new().without_groups(true).case_insensitive(cases);
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Compiled by the classes of `C` or by classes drawn over the
    /// characters of the strings, with regard to case or without it by the
    /// rows of a drawn mapping, the crate gives the model's first match,
    /// every match and the strings replaced, with the right sides'
    /// automata forward and without them.
    #[test]
    fn classes_as_the_model_with_groups(
        pattern in pattern(CLASS_ATOMS),
        classes in drawn_classes(),
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((class_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().classes(given(&classes));
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }

    /// Compiled by classes and without its groups, the crate gives the
    /// model's answers too.
    #[test]
    fn classes_as_the_model_without_groups(
        pattern in tested(CLASS_ATOMS),
        classes in drawn_classes(),
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((class_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().without_groups(true).classes(given(&classes));
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// With the bounds of a word, by the classes of `C`, with regard to
    /// case or without it by the rows of a drawn mapping, the crate gives
    /// the model's first match, every match, the strings replaced and the
    /// first match from a start, over strings of letters, digits, `_`,
    /// spaces and characters of two to four bytes, with the right sides'
    /// automata forward and without them.
    #[test]
    fn bounds_as_the_model_with_groups(
        pattern in pattern(WORD_ATOMS),
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((word_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let c = c_classes();
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().classes(given(&c));
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }

    /// With the bounds of a word and without its groups, the crate gives
    /// the model's answers too.
    #[test]
    fn bounds_as_the_model_without_groups(
        pattern in tested(WORD_ATOMS),
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((word_text(), any::<usize>()), 1..4),
        replacement in replacement(),
        cuts in prop::collection::vec(any::<u64>(), 4),
    ) {
        let c = c_classes();
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().without_groups(true).classes(given(&c));
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        options_as_the_model(&pattern, options, &texts, &replacement, &cuts)?;
    }
}

/// The checks of a pattern with the bounds of a word compiled as
/// `options` say, its `alnum` holding characters past ASCII or given over
/// ASCII alone, as both callers draw it: its first match, every match
/// from a drawn start, every match replaced from it, and the first match
/// of the batch from the first text's start, by the crate and by the
/// model. Which strings may be given up is told by the drawn pattern, not
/// by the crate: a string of ASCII alone, or any string of a pattern that
/// holds no bound of [`BOUNDS`], gets the model's answers from every
/// call, and the crate checks no string's bytes for it. A string with a
/// byte past ASCII of a pattern with a bound is given up, with
/// `CallError::GaveUp`, or answered with no match, PostgreSQL's answer, by
/// each call, as the check before its first walk decides it.
fn past_ascii_as_the_model(
    pattern: &str,
    options: Options<'_>,
    texts: &[(String, usize)],
    replacement: &str,
) -> Result<(), TestCaseError> {
    let Some(regex) = compiled(pattern, |pattern| Regex::with_options(pattern, options))? else {
        return Ok(());
    };
    let model =
        Model::with_options(pattern, options).expect("the model takes what the crate takes");
    let replacing = crate::Replacement::new(replacement);
    let place = |text: &str, start: usize| start % (text.chars().count() + 2);
    let bounded = BOUNDS.iter().any(|bound| pattern.contains(bound));
    prop_assert_eq!(regex.parsed.past_ascii, bounded, "{:?}", pattern);
    let exact = |text: &str| text.is_ascii() || !bounded;
    for (text, start) in texts {
        let start = place(text, *start);
        let at = format!("{pattern:?} on {text:?} from {start}");
        let found = answer(&regex, text);
        let mut scratch = vec![0; Regex::scratch_words(text.len())];
        let matches = every(&regex, text.as_bytes(), start, &mut scratch, &mut {
            u64::MAX
        });
        let mut out = Vec::new();
        let replaced = replacing.replace_every(
            &regex,
            text.as_bytes(),
            start,
            &mut scratch,
            &mut { u64::MAX },
            |piece| out.extend_from_slice(piece),
        );
        if exact(text) {
            prop_assert_eq!(found, Ok(model.find(text)), "{}", at);
            prop_assert_eq!(matches, (model.matches(text, start), None), "{}", at);
            prop_assert_eq!(replaced, Ok(()), "{}", at);
            let expected = model.replace_every(text, start, replacement);
            prop_assert_eq!(String::from_utf8(out).expect("UTF-8"), expected, "{}", at);
            continue;
        }
        prop_assert!(matches!(found, Ok(None) | Err(CallError::GaveUp)), "{}", at);
        prop_assert!(matches.0.is_empty(), "{}", at);
        prop_assert!(
            matches!(matches.1, None | Some(CallError::GaveUp)),
            "{}",
            at
        );
        match replaced {
            Ok(()) => prop_assert_eq!(&out[..], text.as_bytes(), "{}", at),
            Err(error) => prop_assert_eq!(error, CallError::GaveUp, "{}", at),
        }
    }
    let start = texts.first().map_or(0, |(text, start)| place(text, *start));
    let haystacks: Vec<&[u8]> = texts.iter().map(|(text, _)| text.as_bytes()).collect();
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
    let mut answers = vec![Captures::default(); texts.len()];
    let answered = regex.find_batch_from(&haystacks, start, &mut scratch, &mut answers, &mut {
        u64::MAX
    });
    prop_assert_eq!(answered, Ok(texts.len()));
    for ((text, _), answer) in texts.iter().zip(&answers) {
        let at = format!("{pattern:?} on {text:?} from {start}");
        let found = answer
            .matched()
            .map(|matched| matched.then(|| pieces(&regex, answer)));
        if exact(text) {
            let expected = model.matches(text, start).into_iter().next();
            prop_assert_eq!(found, Ok(expected), "{}", at);
        } else {
            prop_assert!(matches!(found, Ok(None) | Err(CallError::GaveUp)), "{}", at);
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// With the bounds of a word by the classes of `C` but an `alnum` that
    /// holds, beside the letters and digits of ASCII, characters past
    /// ASCII drawn among `é`, `中` and `😀`, with its groups or without,
    /// with regard to case or without it by the rows of a drawn mapping:
    /// a string is given up only where it holds a byte past ASCII, one
    /// that holds such a byte and is answered has no match, and every
    /// string of ASCII gets the model's answers, over strings of letters,
    /// digits, `_`, spaces and characters of two to four bytes, half of
    /// them of ASCII alone.
    #[test]
    fn bounds_past_ascii_as_the_model(
        (pattern, without_groups) in prop_oneof![
            pattern(WORD_ATOMS).prop_map(|pattern| (pattern, false)),
            tested(WORD_ATOMS).prop_map(|pattern| (pattern, true)),
        ],
        past in 1..8_usize,
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((word_text_or_ascii(), any::<usize>()), 1..4),
        replacement in replacement(),
    ) {
        let mut classes = c_classes();
        let words = ['é', '中', '😀']
            .into_iter()
            .enumerate()
            .filter(|&(at, _)| past >> at & 1 == 1)
            .map(|(_, c)| (c, c));
        classes[0].1.extend(words);
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().without_groups(without_groups).classes(given(&classes));
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        past_ascii_as_the_model(&pattern, options, &texts, &replacement)?;
    }

    /// With the bounds of a word by the classes of `C` but an `alnum` of
    /// the letters and digits given over ASCII alone, as Tessera gives it
    /// for a bound outside the C character type, and no form that reads it
    /// past ASCII, with its groups or without, with regard to case or
    /// without it: the same as by an `alnum` that holds characters past
    /// ASCII.
    #[test]
    fn bounds_over_ascii_as_the_model(
        (pattern, without_groups) in prop_oneof![
            pattern(BOUND_ATOMS).prop_map(|pattern| (pattern, false)),
            tested(BOUND_ATOMS).prop_map(|pattern| (pattern, true)),
        ],
        case in prop::option::of(mapping()),
        texts in prop::collection::vec((word_text_or_ascii(), any::<usize>()), 1..4),
        replacement in replacement(),
    ) {
        let classes = c_classes();
        let over_ascii = given(&classes)
            .with_ascii(Class::Alnum, &classes[0].1)
            .expect("within ASCII");
        let rows = case.map(|case| rows(&pattern, case)).unwrap_or_default();
        let mut options = Options::new().without_groups(without_groups).classes(over_ascii);
        if case.is_some() {
            options = options.case_insensitive(Cases::new(&rows).expect("rows ascending"));
        }
        past_ascii_as_the_model(&pattern, options, &texts, &replacement)?;
    }
}

/// The strings of `drawn` worked one after another by `each`, within one
/// budget of a call, from none up to their whole work, over `scratch`, a
/// unit of their work at most `unit` steps: see
/// `every_match_within_a_budget`.
fn one_after_another<T: PartialEq + core::fmt::Debug>(
    drawn: &[String],
    scratch: &mut [u64],
    unit: u64,
    cuts: &[u64],
    mut each: impl FnMut(&str, &mut [u64], &mut u64) -> (T, Option<CallError>),
) -> Result<(), TestCaseError> {
    let alone: Vec<(T, Option<CallError>)> = drawn
        .iter()
        .map(|text| each(text, scratch, &mut { u64::MAX }))
        .collect();
    let mut call = |scratch: &mut [u64], budget: &mut u64| {
        let mut finished = Vec::new();
        for text in drawn {
            let (found, error) = each(text, scratch, budget);
            if error == Some(CallError::BudgetSpent) {
                break;
            }
            finished.push((found, error));
        }
        finished
    };
    let mut left = u64::MAX;
    prop_assert_eq!(&call(scratch, &mut left), &alone);
    let work = u64::MAX - left;
    let budgets = [0, 1, work.saturating_sub(1), work]
        .into_iter()
        .chain(cuts.iter().map(|cut| cut % (work + 1)));
    for budget in budgets {
        let mut left = budget;
        let (finished, count) = crate::count::counted(|| call(scratch, &mut left));
        let spent = count.steps + count.words;
        prop_assert!(
            spent <= budget + unit,
            "{} past {} and {}",
            spent,
            budget,
            unit
        );
        prop_assert_eq!(left, budget.saturating_sub(spent));
        prop_assert_eq!(&finished[..], &alone[..finished.len()]);
        if finished.len() < drawn.len() {
            prop_assert_eq!(left, 0);
        }
        if budget >= work {
            prop_assert_eq!(finished.len(), drawn.len());
        }
    }
    Ok(())
}

/// A compiled pattern serves several threads; a refusal and an answer own
/// no memory.
#[test]
fn shared_and_small() {
    fn shared<T: Send + Sync>() {}
    fn small<T: Copy>() {}
    shared::<Regex>();
    shared::<crate::Replacement>();
    small::<crate::Refusal>();
    small::<crate::Captures>();
}

/// A call refused for its room writes nothing.
#[test]
fn room_too_small() {
    let regex = Regex::new("(a*)").expect("a pattern of the forms");
    let long = [b'a'; 64];
    // A slot that holds an earlier match, unlike any answer to `long`.
    let marked = regex
        .find(b"aa", &mut [0; 1], &mut { u64::MAX })
        .expect("room enough");
    assert_ne!(marked, crate::Captures::default());
    let mut answers = [marked; 1];
    let mut scratch = [u64::MAX; 1];
    let mut budget = u64::MAX;
    assert_eq!(
        regex.find_batch(&[&long], &mut scratch, &mut answers, &mut budget),
        Err(crate::CallError::ScratchTooSmall)
    );
    assert_eq!(
        (answers[0], scratch[0], budget),
        (marked, u64::MAX, u64::MAX)
    );
    let mut none: [crate::Captures; 0] = [];
    let mut scratch = [0; 2];
    assert_eq!(
        regex.find_batch(&[b"a"], &mut scratch, &mut none, &mut budget),
        Err(crate::CallError::TooFewSlots)
    );
    assert_eq!((scratch, budget), ([0; 2], u64::MAX));
    assert_eq!(
        crate::CallError::ScratchTooSmall.to_string(),
        "a scratch area too small for the longest string"
    );
    assert_eq!(
        crate::CallError::TooFewSlots.to_string(),
        "fewer slots of answers or of ends than strings"
    );
}
