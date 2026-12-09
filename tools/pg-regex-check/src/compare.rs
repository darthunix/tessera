//! The live comparison: the crate against a running server, without a
//! file, over patterns and strings drawn past the bounds of the small
//! worlds, and over fixed patterns: at each of the crate's limits, and
//! those of the list written by hand, so that the nights compare them
//! with that night's master too. For every pattern the crate takes,
//! PostgreSQL's match, groups and replaced strings must be the crate's,
//! and so must every match of each string from a drawn start, and the
//! string with every match from it replaced; where the crate gives a
//! string up, the matches it gave before must be PostgreSQL's first
//! ones, and the string is counted. A drawn pattern PostgreSQL finds too
//! complex is counted and shown, as the crate does not follow that
//! measure. Half the patterns drawn, and the list written by hand without
//! regard to case, are compiled without regard to case, with the cases
//! of the characters compared derived from the server as the corpus
//! derives them, and asked of it with the flag `i`. Half the patterns
//! drawn draw classes of the collation among their atoms, and characters
//! the classes tell apart among those of their strings; they and the list
//! written by hand with classes are compiled with the classes derived
//! from the server among the characters compared, as the corpus derives
//! them. Every pattern is compiled without its groups too, its match
//! compared.
//!
//! The patterns drawn hold constraints as the crate's property tests draw
//! them: the anchors and the bounds of a word, each a part of its own and
//! never followed by a quantifier, inside groups and beside a `|`, a
//! group that holds one quantified only where it captures nothing. A
//! pattern that reads a bound, drawn or of the list written by hand, is
//! compiled with the classes derived, and judged by the `alnum` derived,
//! [`Words`], not by the collation's name: where its characters of ASCII
//! are the letters and digits, the crate must take it, a drawn one but
//! for a limit, and answer every string of ASCII alone; where it holds
//! characters past ASCII too, an answer of a string that holds one, a
//! first match or a search of every match, is either given up, and
//! counted, or answered and compared; where its characters of ASCII
//! differ, the crate must refuse it as a form, for that reason. An answer
//! given up otherwise is a difference: a first match has no budget of its
//! own, and a search of every match gives a string up past its own budget
//! only after a match, [`GiveUp`], counted apart.
//!
//! The run fails on any difference, and on a refusal where the pattern is
//! fixed, where a drawn one is refused as a form, and where a pattern with
//! a bound is refused otherwise than the words ask, or taken where they
//! ask a refusal. Its line counts the patterns, fixed and drawn; those the
//! crate refused, drawn ones for a limit and those whose bounds the words
//! refuse; among those taken, those drawn with classes, those that name a
//! class of the collation, those that read a bound, those too complex for
//! PostgreSQL and those compared without regard to case; the strings
//! compared, those whose answers were given up among them; the answers
//! given up past ASCII, first matches with their groups and without,
//! searches of every match and their replacements; and the searches of
//! every match, and their replacements, given up past their own budget.
//!
//! Before its draws, [`gate`] keeps the gate of the crate's classes of
//! Unicode, its test `the_classes_of_unicode`, on the server compared: the
//! test's patterns, compiled by the classes the server gives, taken or
//! refused as the test pins where those classes are the test's.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Result, bail};
use pg_regex::{CallError, Captures, Cases, Options, Refusal, RefusalKind, Regex, Replacement};
use postgres::Client;
use tessera_pgtool::run::splitmix;

use crate::classes::{self, ClassFile, NamedClass};
use crate::corpus::{
    Asked, CLASS_COLLATIONS, Verdict, answers, class_characters, derived_cases, every_answers,
    replaced_every, verdicts, verdicts_function,
};
use crate::forms::{CLASS_ATOMS, Reading, reads, recognize};
use crate::gate::{THE_GATE, spelled};
use crate::hand::{self, EVERY, REPLACEMENTS};

/// The bounds of what is drawn.
#[derive(Clone, Copy, Debug, clap::Args)]
pub struct Bounds {
    /// The seed of the draw.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// How many patterns are drawn.
    #[arg(long, default_value_t = 2000)]
    pub patterns: usize,
    /// How many strings each pattern is matched against.
    #[arg(long, default_value_t = 30)]
    pub strings: usize,
    /// The longest string drawn, in characters.
    #[arg(long, default_value_t = 12)]
    pub length: usize,
    /// The most groups that capture in a pattern.
    #[arg(long, default_value_t = 3)]
    pub groups: usize,
    /// The deepest nesting of parentheses in a pattern.
    #[arg(long, default_value_t = 3)]
    pub depth: usize,
    /// The most parts side by side inside a pair of parentheses, or at
    /// the top of a pattern.
    #[arg(long, default_value_t = 3)]
    pub parts: usize,
}

/// The atoms of the patterns drawn: characters of one to four bytes, a
/// `.`, escapes and bracket expressions; `a` and `b` twice, so that
/// patterns match the strings drawn often; capitals, and letters whose
/// cases differ by collation or leave the letter out.
const ATOMS: &[&str] = &[
    "a",
    "a",
    "b",
    "b",
    "é",
    "€",
    "😀",
    "/",
    ".",
    r"\n",
    r"\.",
    "[ab]",
    "[^a]",
    "[a-c]",
    "[^/]",
    "[é€😀]",
    "A",
    "[A-C]",
    "ſ",
    "\u{212A}",
    "ǅ",
    "[ǅ]",
    "σ",
    "İ",
    "ı",
];
/// The constraints, each drawn as a part of its own and never followed by
/// a quantifier, as PostgreSQL rejects one so: the anchors, and the
/// bounds of a word, which read the collation's `alnum`.
const CONSTRAINTS: &[&str] = &[
    "^", "$", r"\A", r"\Z", r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]",
];
/// The quantifiers, none most often.
const QUANTIFIERS: &[&str] = &[
    "", "", "", "", "?", "*", "+", "{0}", "{1}", "{2}", "{1,}", "{0,2}",
];
/// The characters of the strings drawn: of one to four bytes, a newline,
/// capitals, and the cases of the letters of [`ATOMS`].
const CHARACTERS: &[&str] = &[
    "a", "a", "b", "b", "c", "é", "€", "😀", "/", ".", "\n", "A", "B", "É", "s", "S", "ſ", "k",
    "\u{212A}", "ǅ", "ǆ", "Ǆ", "σ", "ς", "Σ", "i", "I", "ı", "İ",
];
/// The characters the strings of a pattern with classes draw beside those
/// of [`CHARACTERS`], as often: of the classes of digits, of spaces, of
/// words and of punctuation, and those the classes and the providers
/// tell apart, as the worlds of classes hold them.
const CLASS_CHARACTERS: &[&str] = &[
    "5", "_", " ", "\t", "-", "!", "Z", "ª", "٣", "²", "Ⅷ", "\u{A0}", "\u{85}", "中", "\u{3000}",
    "𝟘",
];
/// The differences shown, at most.
const SHOWN: usize = 20;

/// A draw of SplitMix64.
struct Draw {
    state: u64,
    /// Whether the atoms of a pattern and the characters of its strings
    /// draw from those of classes too, half the time each.
    classes: bool,
}

impl Draw {
    fn new(seed: u64) -> Draw {
        Draw {
            state: seed,
            classes: false,
        }
    }

    fn below(&mut self, count: usize) -> usize {
        // A count of a few thousand at most: the bias of the modulus is
        // nothing to a draw of test cases.
        usize::try_from(splitmix(&mut self.state) % count as u64).unwrap_or(0)
    }

    /// `items`, or, while the draw is of classes, half the time `classed`.
    fn pick_classed<'a>(&mut self, items: &[&'a str], classed: &[&'a str]) -> &'a str {
        if self.classes && self.below(2) == 0 {
            self.pick(classed)
        } else {
            self.pick(items)
        }
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    /// A pattern: anchors or not around parts, or two or three branches
    /// of a `|` outside every group, with no group that captures in them.
    fn pattern(&mut self, bounds: &Bounds) -> String {
        if self.below(8) == 0 {
            return self.branches(bounds, 0);
        }
        let start = if self.below(3) == 0 { "^" } else { "" };
        let end = if self.below(3) == 0 { "$" } else { "" };
        let parts = self.parts(bounds, 0, &mut 0, bounds.groups);
        format!("{start}{parts}{end}")
    }

    /// One to `bounds.parts` parts side by side, inside `depth` pairs of
    /// parentheses, with up to `most` groups that capture in the
    /// pattern, `groups` counting them.
    fn parts(&mut self, bounds: &Bounds, depth: usize, groups: &mut usize, most: usize) -> String {
        let mut text = String::new();
        let deeper = depth < bounds.depth;
        for _ in 0..=self.below(bounds.parts.max(1)) {
            match self.below(8) {
                // A group that captures, never quantified, around parts or
                // around branches of a `|` with no group in them.
                0 | 1 if deeper && *groups < most => {
                    *groups += 1;
                    let inner = if self.below(4) == 0 {
                        self.branches(bounds, depth + 1)
                    } else {
                        self.parts(bounds, depth + 1, groups, most)
                    };
                    text.push('(');
                    text.push_str(&inner);
                    text.push(')');
                }
                // A group that does not capture, quantified when no group
                // that captures lies in it.
                2 if deeper => {
                    let before = *groups;
                    let inner = self.parts(bounds, depth + 1, groups, most);
                    text.push_str("(?:");
                    text.push_str(&inner);
                    text.push(')');
                    if *groups == before {
                        text.push_str(self.pick(QUANTIFIERS));
                    }
                }
                // A `|` in a group that does not capture, with no group
                // that captures in its branches.
                3 if deeper => {
                    let branches = self.branches(bounds, depth + 1);
                    text.push_str("(?:");
                    text.push_str(&branches);
                    text.push(')');
                    text.push_str(self.pick(QUANTIFIERS));
                }
                // A constraint, one time in eight: a part of its own,
                // never quantified, which a group around it may be where it
                // captures nothing.
                _ if self.below(8) == 0 => text.push_str(self.pick(CONSTRAINTS)),
                _ => {
                    text.push_str(self.pick_classed(ATOMS, CLASS_ATOMS));
                    text.push_str(self.pick(QUANTIFIERS));
                }
            }
        }
        text
    }

    /// Two or three branches of a `|`, inside `depth` pairs of
    /// parentheses, with no group that captures in them.
    fn branches(&mut self, bounds: &Bounds, depth: usize) -> String {
        let count = 2 + self.below(2);
        let branches: Vec<String> = (0..count)
            .map(|_| self.parts(bounds, depth, &mut 0, 0))
            .collect();
        branches.join("|")
    }

    /// A string of up to `length` characters.
    fn string(&mut self, length: usize) -> String {
        (0..self.below(length + 1))
            .map(|_| self.pick_classed(CHARACTERS, CLASS_CHARACTERS))
            .collect()
    }
}

/// Patterns at each of the crate's limits, which it takes, with strings
/// for each.
fn at_the_limits() -> Vec<(String, Vec<String>)> {
    let a = |count: usize| "a".repeat(count);
    let segments = |count: usize| vec!["é€"; count].join("/");
    vec![
        // 1 000 characters.
        (
            format!("(a*){}", "b?".repeat(498)),
            vec![String::new(), a(3), format!("aa{}", "b".repeat(600))],
        ),
        // Parentheses 16 deep, each a group that captures.
        (
            format!("{}a{}", "(".repeat(16), ")".repeat(16)),
            vec![String::new(), "a".into(), "ba".into()],
        ),
        // 32 groups.
        ("(a?)".repeat(32), vec![a(0), a(5), a(32), a(40)]),
        // A size of 10 000.
        (
            "^((?:a{100}){100})$".into(),
            vec![a(9_999), a(10_000), a(10_001)],
        ),
        // The largest count.
        ("(a{255})(a*)".into(), vec![a(254), a(255), a(300)]),
        // Many automata near the bound of their building.
        (
            vec!["(.+.)"; 21].join("/"),
            vec![segments(20), segments(21), segments(30)],
        ),
    ]
}

/// What a comparison found.
#[derive(Default)]
struct Report {
    patterns: usize,
    case_insensitive: usize,
    /// Patterns drawn with classes among their atoms.
    drawn_with_classes: usize,
    /// Patterns that name a class of the collation.
    naming_a_class: usize,
    /// Patterns that read a bound of a word.
    reading_a_bound: usize,
    refused: usize,
    too_complex: Vec<String>,
    strings: usize,
    /// Answers given up past ASCII where a bound allows it: first
    /// matches, with their groups and without, searches of every match and
    /// their replacements.
    past_ascii: usize,
    /// Searches of every match, and their replacements, given up past the
    /// search's own budget after a match.
    past_budget: usize,
    differences: Vec<String>,
}

impl Report {
    /// Counts an answer of `string` given up past ASCII, `what` naming it:
    /// a difference unless the string holds a character past ASCII and
    /// `past_ascii` says that the pattern's bounds read an `alnum` past
    /// ASCII. A first match has no budget of its own, so this is the one
    /// reason it is given up with no bound of the call's budget.
    fn given_up_past_ascii(&mut self, past_ascii: bool, string: &str, what: String) {
        if past_ascii && !string.is_ascii() {
            self.past_ascii += 1;
        } else {
            self.differences
                .push(format!("{what}: given up by the crate"));
        }
    }

    /// Counts a search of every match of `string` given up, by its kind,
    /// `what` naming it.
    fn given_up_every(&mut self, kind: GiveUp, past_ascii: bool, string: &str, what: String) {
        match kind {
            GiveUp::PastAscii => self.given_up_past_ascii(past_ascii, string, what),
            GiveUp::Budget => self.past_budget += 1,
        }
    }
}

/// Why a search of every match gave a string up, by what it found first.
/// By the rustdoc of `Regex::matches`, a string is given up past ASCII at
/// the first search that would walk it, after steps that answer no match,
/// so with no match found; and past the search's own budget only after a
/// match, as that budget is charged only by the walks from the matches'
/// starts, and the first, at most the string's bytes and a step, is
/// within `(n + 1) * (4 * min(s, 16) + 4)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GiveUp {
    PastAscii,
    Budget,
}

impl GiveUp {
    /// The kind of a search given up after it found `found` matches.
    fn after(found: usize) -> GiveUp {
        if found == 0 {
            GiveUp::PastAscii
        } else {
            GiveUp::Budget
        }
    }
}

/// The crate's reason for a bound of a word where `alnum` is not given.
const NOT_GIVEN: &str = "a bound of a word whose characters are not given";
/// The crate's reason for a bound of a word where the characters of ASCII
/// of `alnum` are not the letters and digits.
const NOT_LETTERS: &str =
    "a bound of a word whose characters of ASCII are not the letters and digits";

/// What the crate must do with a pattern that reads a bound of a word, by
/// the `alnum` a run derived among the characters compared, not by the
/// collation's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Words {
    /// The reason of the refusal the crate must give a pattern that reads
    /// a bound: none where the characters of ASCII of `alnum` are the
    /// letters and digits, so that the crate takes it.
    refusal: Option<&'static str>,
    /// It holds a character past ASCII: the crate may give up a string
    /// that holds one.
    past: bool,
}

impl Words {
    /// The words of `classes`, by their `alnum`.
    fn of(classes: &[NamedClass<'_>]) -> Words {
        let Some((_, alnum)) = classes.iter().find(|(name, _)| *name == "alnum") else {
            return Words {
                refusal: Some(NOT_GIVEN),
                past: false,
            };
        };
        let ascii: String = alnum
            .iter()
            .flat_map(|&(first, last)| first..=last.min('\x7f'))
            .collect();
        let letters = ascii == "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        Words {
            refusal: (!letters).then_some(NOT_LETTERS),
            past: alnum.iter().any(|&(_, last)| !last.is_ascii()),
        }
    }

    /// How a pattern that reads as `reading` is compiled and judged,
    /// `with_classes` whether its draw or its list gives it the classes:
    /// whether with the classes derived, as a bound reads them and no
    /// other; and whether the crate may give up a string with a character
    /// past ASCII, as its bounds read an `alnum` past ASCII.
    fn read(self, reading: Reading, with_classes: bool) -> (bool, bool) {
        (with_classes || reading.bound, reading.bound && self.past)
    }
}

/// Whether `compiled`, the crate's reading of `pattern`, is the refusal
/// `words` ask of a pattern that reads a bound of a word, as `bound` says:
/// a refusal of a form, for the reason of `words`, where the `alnum`
/// derived does not hold among the characters of ASCII the letters and
/// digits, which no core known here derives. An error where the crate
/// takes such a pattern or refuses it otherwise; false for every other
/// pattern, which is judged as any other.
fn refused_by_words(
    pattern: &str,
    bound: bool,
    words: Words,
    compiled: &Result<Regex, Refusal>,
) -> Result<bool> {
    let Some(reason) = words.refusal.filter(|_| bound) else {
        return Ok(false);
    };
    match compiled {
        Err(refusal) if refusal.kind() == RefusalKind::Form && refusal.reason() == reason => {
            Ok(true)
        }
        Err(refusal) => bail!("the crate refuses {pattern:?}, not as {reason:?}: {refusal}"),
        Ok(_) => bail!("the crate takes {pattern:?}, whose bounds read {reason:?}"),
    }
}

/// An answer as `answers` writes one: `-` without a match, else the
/// bounds of the match and of each group, `start,end` joined by `;`. An
/// answer given up, which no caller reads further, is
/// [`CallError::GaveUp`]'s text.
fn written(captures: &Captures, groups: usize) -> String {
    match captures.matched() {
        Ok(true) => {}
        Ok(false) => return "-".into(),
        Err(error) => return error.to_string(),
    }
    let mut text = String::new();
    for group in 0..=groups {
        if group > 0 {
            text.push(';');
        }
        if let Some(piece) = captures.get(group) {
            let _ = write!(text, "{},{}", piece.start, piece.end);
        }
    }
    text
}

/// The matches of `regex` in `string` from the character `start`, 0 the
/// first, each as `every_answers` writes one, and whether the crate gave
/// the string up after them.
fn every_written(
    regex: &Regex,
    string: &str,
    start: usize,
    scratch: &mut [u64],
) -> Result<(Vec<String>, bool)> {
    let mut budget = u64::MAX;
    let mut matches = regex.matches(string.as_bytes(), start, scratch, &mut budget);
    let mut found = Vec::new();
    loop {
        match matches.next_match() {
            Ok(Some(captures)) => found.push(written(&captures, regex.groups())),
            Ok(None) => return Ok((found, false)),
            Err(CallError::GaveUp) => return Ok((found, true)),
            Err(error) => return Err(error.into()),
        }
    }
}

/// Whether the crate's matches, each as `every_answers` writes one, are
/// PostgreSQL's, `expected` as `every_answers` writes them: all of them,
/// or their first ones when the crate gave the string up after them.
fn agrees(expected: &str, found: &[String], given_up: bool) -> bool {
    let theirs: Vec<&str> = expected
        .split(' ')
        .filter(|&answer| answer != "-")
        .collect();
    if given_up {
        theirs
            .get(..found.len())
            .is_some_and(|first| first == found)
    } else {
        theirs == found
    }
}

/// For each string, the strings `regexp_replace` without flags, or with
/// `i` as `asked` says, returns for `pattern` and each replacement, in
/// their order.
fn replaced_all(
    client: &mut Client,
    pattern: &str,
    strings: &[String],
    asked: Asked,
) -> Result<Vec<Vec<String>>> {
    let query = format!(
        "SELECT ARRAY(SELECT regexp_replace({}, $1, r, {}) FROM unnest($3::text[]) WITH ORDINALITY AS u(r, j) ORDER BY j) \
         FROM unnest($2::text[]) WITH ORDINALITY AS t(s, i) ORDER BY i",
        asked.collated("s"),
        asked.flags()
    );
    let rows = client.query(&query, &[&pattern, &strings, &REPLACEMENTS])?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// Compares the crate's answers and replaced strings for one pattern it
/// takes, compiled as `options` say, with PostgreSQL's, asked as `asked`
/// says, and its match without the groups; and its every match of each
/// string from a start drawn from 1 to two past its characters. A first
/// match given up is counted, and a difference unless `past_ascii` and
/// the string holds a character past ASCII.
#[allow(clippy::too_many_arguments, reason = "the parts of one comparison")]
fn compare_one(
    client: &mut Client,
    pattern: &str,
    regex: &Regex,
    options: Options,
    strings: &[String],
    draw: &mut Draw,
    report: &mut Report,
    asked: Asked,
    past_ascii: bool,
) -> Result<()> {
    let expected = answers(client, pattern, regex.groups(), strings, asked)?;
    let haystacks: Vec<&[u8]> = strings.iter().map(|string| string.as_bytes()).collect();
    let longest = strings.iter().map(String::len).max().unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let mut found = vec![Captures::default(); strings.len()];
    // No bound of the crate's steps: a budget past any work.
    let mut budget = u64::MAX;
    regex.find_batch(&haystacks, &mut scratch, &mut found, &mut budget)?;
    for ((string, expected), found) in strings.iter().zip(&expected).zip(&found) {
        // A string given up is PostgreSQL's to answer, and counted.
        if found.matched().is_err() {
            let what = format!("{pattern:?} on {string:?}{}", case(asked));
            report.given_up_past_ascii(past_ascii, string, what);
            continue;
        }
        let found = written(found, regex.groups());
        if found != *expected {
            report.differences.push(format!(
                "{pattern:?} on {string:?}{}: PostgreSQL {expected}, the crate {found}",
                case(asked)
            ));
        }
    }
    // Without its groups, the match alone; a refusal for a limit alone is
    // the crate's to make, as the automata of the whole pattern may need
    // more than its divided parts.
    match Regex::with_options(pattern, options.without_groups(true)) {
        Ok(test) => {
            let mut matched = vec![Captures::default(); strings.len()];
            test.find_batch(&haystacks, &mut scratch, &mut matched, &mut budget)?;
            for ((string, expected), matched) in strings.iter().zip(&expected).zip(&matched) {
                if matched.matched().is_err() {
                    let what = format!("{pattern:?} on {string:?} without groups{}", case(asked));
                    report.given_up_past_ascii(past_ascii, string, what);
                    continue;
                }
                let expected = expected.split(';').next().unwrap_or_default();
                let matched = written(matched, 0);
                if matched != expected {
                    report.differences.push(format!(
                        "{pattern:?} on {string:?} without groups{}: PostgreSQL {expected}, the crate {matched}",
                        case(asked)
                    ));
                }
            }
        }
        Err(refusal) if refusal.kind() == RefusalKind::Limit => {}
        Err(refusal) => {
            bail!("the crate takes {pattern:?} with its groups and refuses it without: {refusal}")
        }
    }
    let replaced = replaced_all(client, pattern, strings, asked)?;
    // The answers kept and their strings, the answers given up and their
    // strings left out together, as a caller sizes and writes them; each
    // kept with the place of its string.
    let kept: Vec<(usize, &[u8], Captures)> = haystacks
        .iter()
        .zip(&found)
        .enumerate()
        .filter(|(_, (_, answer))| answer.matched().is_ok())
        .map(|(at, (&hay, &answer))| (at, hay, answer))
        .collect();
    let kept_strings: Vec<&[u8]> = kept.iter().map(|&(_, hay, _)| hay).collect();
    let kept_answers: Vec<Captures> = kept.iter().map(|&(_, _, answer)| answer).collect();
    for (index, replacement) in REPLACEMENTS.iter().enumerate() {
        let replacing = Replacement::new(replacement);
        let (length, _) = replacing.length(&kept_strings, &kept_answers, &mut budget)?;
        let mut buffer = vec![0; length];
        let mut ends = vec![0; kept.len()];
        replacing.write(
            &kept_strings,
            &kept_answers,
            length,
            &mut buffer,
            &mut ends,
            &mut budget,
        )?;
        let mut start = 0;
        for (&(at, ..), &end) in kept.iter().zip(&ends) {
            let (string, expected) = (&strings[at], &replaced[at]);
            let ours = String::from_utf8_lossy(&buffer[start..end]);
            if ours != expected[index] {
                report.differences.push(format!(
                    "{pattern:?} on {string:?} by {replacement:?}{}: PostgreSQL {:?}, the crate {ours:?}",
                    case(asked),
                    expected[index]
                ));
            }
            start = end;
        }
    }
    let cases: Vec<(String, i32)> = strings
        .iter()
        .map(|string| {
            let start = 1 + draw.below(string.chars().count() + 2);
            Ok((string.clone(), i32::try_from(start)?))
        })
        .collect::<Result<_>>()?;
    compare_every(client, pattern, regex, &cases, report, asked, past_ascii)?;
    report.strings += strings.len();
    Ok(())
}

/// How a difference names a pattern asked without regard to case; the
/// run's line names the collation.
fn case(asked: Asked) -> &'static str {
    if asked.case_insensitive {
        " with i"
    } else {
        ""
    }
}

/// Compares the crate's every match of each of `cases`, a string and a
/// start counted in characters from 1, and its strings with every match
/// from the start replaced, with PostgreSQL's. The matches the crate
/// gives before it gives a string up are compared with PostgreSQL's
/// first ones, and the string given up is counted by its kind,
/// [`GiveUp`]: past ASCII, a difference unless `past_ascii` and the
/// string holds a character past ASCII; past the search's own budget. A
/// replacement is given up as its search of every match was, as its
/// matches are the search's and the few parts of [`EVERY`] never pass
/// its own budget; given up otherwise, a difference.
#[allow(clippy::too_many_arguments, reason = "the parts of one comparison")]
fn compare_every(
    client: &mut Client,
    pattern: &str,
    regex: &Regex,
    cases: &[(String, i32)],
    report: &mut Report,
    asked: Asked,
    past_ascii: bool,
) -> Result<()> {
    let longest = cases
        .iter()
        .map(|(string, _)| string.len())
        .max()
        .unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let expected = every_answers(client, pattern, regex.groups(), cases, asked)?;
    let mut kinds = Vec::with_capacity(cases.len());
    for ((string, start), expected) in cases.iter().zip(&expected) {
        let from = usize::try_from(start - 1)?;
        let (found, given_up) = every_written(regex, string, from, &mut scratch)?;
        let kind = given_up.then(|| GiveUp::after(found.len()));
        if let Some(kind) = kind {
            let what = format!(
                "{pattern:?} on {string:?} from {start}, every match{}",
                case(asked)
            );
            report.given_up_every(kind, past_ascii, string, what);
        }
        kinds.push(kind);
        if !agrees(expected, &found, given_up) {
            let up = if given_up { ", then given up" } else { "" };
            report.differences.push(format!(
                "{pattern:?} on {string:?} from {start}, every match{}: PostgreSQL {expected}, the crate {}{up}",
                case(asked),
                found.join(" ")
            ));
        }
    }
    for replacement in EVERY {
        let replacing = Replacement::new(replacement);
        let expected = replaced_every(client, pattern, replacement, cases, asked)?;
        for (((string, start), expected), kind) in cases.iter().zip(&expected).zip(&kinds) {
            let from = usize::try_from(start - 1)?;
            let mut ours = Vec::new();
            let piece = |piece: &[u8]| ours.extend_from_slice(piece);
            match replacing.replace_every(
                regex,
                string.as_bytes(),
                from,
                &mut scratch,
                &mut { u64::MAX },
                piece,
            ) {
                Ok(()) => {}
                Err(CallError::GaveUp) => {
                    let what = format!(
                        "{pattern:?} on {string:?} from {start} by {replacement:?}, every match{}",
                        case(asked)
                    );
                    match kind {
                        Some(kind) => report.given_up_every(*kind, past_ascii, string, what),
                        None => report.differences.push(format!(
                            "{what}: given up by the crate, where its search of every match was not"
                        )),
                    }
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
            let ours = String::from_utf8_lossy(&ours);
            if ours != *expected {
                report.differences.push(format!(
                    "{pattern:?} on {string:?} from {start} by {replacement:?}, every match{}: PostgreSQL {expected:?}, the crate {ours:?}",
                    case(asked)
                ));
            }
        }
    }
    Ok(())
}

/// The collations whose outcomes the gate's test pins, in the order of
/// its columns: the builtin provider's two, then ICU's root.
const PINNED: [&str; 3] = ["pg_c_utf8", "pg_unicode_fast", "und-x-icu"];
/// The reasons of the crate's refusals that the gate tells apart, as its
/// test reads them: past the measure, `M`, and past the bounds of the
/// automata, `R`.
const PAST_MEASURE: &str = "a measure past 5 000";
const PAST_MEMORY: &str = "automata past 4 MiB or their building past 16 MiB";

/// A pattern of the gate, by its name in the test: its pins and its
/// outcomes by the classes given, with its groups then as a filter.
type Outcome = (&'static str, &'static str, String);

/// The patterns of `gate`, the test's names and pins, compiled by
/// `classes`: for each, its name, its pins, and its outcomes in the
/// test's codes, with its groups then as a filter: `T` taken, `M` refused
/// by the measure, `R` refused by the bounds of the automata, and `?`
/// refused otherwise. Without regard to case by the cases of ASCII, as
/// the test reads them. The class of words cut in seven, which no pattern
/// writes and the test builds by hand, is left out.
fn outcomes(
    classes: &[NamedClass<'_>],
    gate: &[(&'static str, &'static str)],
) -> Result<Vec<Outcome>> {
    let given = classes::given(classes)?;
    let rows: Vec<(char, char, char)> = ('\0'..='\u{7f}')
        .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
        .collect();
    let Some(ascii) = Cases::new(&rows) else {
        bail!("the cases of ASCII out of order");
    };
    Ok(gate
        .iter()
        .filter(|(name, _)| !name.contains(" cut in 7"))
        .map(|&(name, pins)| {
            let spelled = spelled(name);
            let options = Options::new().classes(given);
            let (pattern, options) = match spelled.strip_suffix(" with i") {
                Some(pattern) => (pattern, options.case_insensitive(ascii)),
                None => (spelled.as_str(), options),
            };
            let codes = [false, true].map(|filter| {
                match Regex::with_options(pattern, options.without_groups(filter)) {
                    Ok(_) => 'T',
                    Err(refusal) if refusal.reason() == PAST_MEASURE => 'M',
                    Err(refusal) if refusal.reason() == PAST_MEMORY => 'R',
                    Err(_) => '?',
                }
            });
            (name, pins, String::from_iter(codes))
        })
        .collect())
}

/// The file of classes at `path`, which must be of `collation`.
fn read_of(path: &Path, collation: &str) -> Result<ClassFile> {
    let file = classes::read(path)?;
    if file.collation != collation {
        bail!(
            "{}: the classes of {}, not of {collation}",
            path.display(),
            file.collation
        );
    }
    Ok(file)
}

/// The gate's word on a collation: the line that says what it found, the
/// patterns it reports, and whether it only reports, the pins not held.
struct Word {
    line: String,
    reported: Vec<String>,
    reports_only: bool,
}

/// The gate's word under `collation`, one its test pins, on `found`, the
/// outcomes of its patterns by the classes of `server`, written from the
/// server, against `kept`, the test's file of the collation. Where the
/// classes are the test's, the pins hold: a pattern taken or refused
/// otherwise fails. Classes other than the test's fail under the test's
/// version of Unicode, the builtin provider's or ICU's as the collation
/// follows one, and only report under another, the patterns taken or
/// refused otherwise than pinned among the report.
fn judged(
    collation: &str,
    found: &[Outcome],
    server: &ClassFile,
    kept: &ClassFile,
) -> Result<Word> {
    let Some(column) = PINNED.iter().position(|&pinned| pinned == collation) else {
        bail!("the gate's test pins nothing under {collation}");
    };
    let file = classes::kept(collation);
    let reported: Vec<String> = found
        .iter()
        .filter_map(|(name, pins, codes)| {
            let pin = pins.split(' ').nth(column).unwrap_or_default();
            (pin != codes).then(|| format!("  {name}: {codes}, pinned {pin}"))
        })
        .collect();
    let counted = format!(
        "{} of {} patterns, with their groups then as filters, taken or refused otherwise than its test pins",
        reported.len(),
        found.len()
    );
    if server.classes == kept.classes {
        let line = format!("the gate under {collation}, by the classes of {file}: {counted}");
        if !reported.is_empty() {
            bail!("{line}:\n{}", reported.join("\n"));
        }
        return Ok(Word {
            line,
            reported,
            reports_only: false,
        });
    }
    let version = |file: &ClassFile| match collation {
        "und-x-icu" => file.icu.clone(),
        _ => file.unicode.clone(),
    };
    let (ours, theirs) = (version(server), version(kept));
    if ours == theirs {
        bail!(
            "the gate under {collation}: the server's classes are not those of {file}, under the same Unicode {ours}"
        );
    }
    Ok(Word {
        line: format!(
            "the gate under {collation} only reports, as the server's Unicode {ours} is not the {theirs} of {file}: {counted}"
        ),
        reported,
        reports_only: true,
    })
}

/// The gate's word under the collation of libc, which its test does not
/// pin, on `found`, against `builtin`, the outcomes under the builtin
/// provider's collations: it only reports the patterns taken or refused
/// otherwise than under them.
fn beside(label: &str, found: &[Outcome], builtin: &[(&str, Vec<Outcome>)]) -> Word {
    let reported: Vec<String> = found
        .iter()
        .enumerate()
        .filter(|&(at, (.., codes))| builtin.iter().any(|(_, other)| other[at].2 != *codes))
        .map(|(at, (name, _, codes))| {
            let others: Vec<String> = builtin
                .iter()
                .map(|(collation, other)| format!("{collation} {}", other[at].2))
                .collect();
            format!("  {name}: {codes}, {}", others.join(", "))
        })
        .collect();
    Word {
        line: format!(
            "the gate under {label} only reports, as its test pins no collation of libc: {} of {} patterns, with their groups then as filters, taken or refused otherwise than under the builtin provider",
            reported.len(),
            found.len()
        ),
        reports_only: !reported.is_empty(),
        reported,
    }
}

/// The gate, before the draws. First the classes that `classes` writes
/// under `C`, `pg_c_utf8`, `pg_unicode_fast`, `und-x-icu` where the
/// server has ICU, and the collation of libc `libc` where the run is
/// given one, the run's `label`, each written to the tool's directory and
/// read back, of the collation asked; under the corpus's collations,
/// those classes among the characters of the worlds of classes must be
/// the classes the corpus derives among them. Then the patterns of the
/// gate, compiled by the classes of each but `C`, and judged: by
/// [`judged`] under a collation the test pins, against the test's file;
/// by [`beside`] under libc's. Where the gate only reports, and a run of
/// CI sets `GITHUB_ACTIONS`, its line is a warning of CI too.
pub fn gate(client: &mut Client, libc: Option<&str>, label: &str) -> Result<()> {
    let icu: bool = client
        .query_one("SELECT icu_unicode_version() IS NOT NULL", &[])?
        .get(0);
    let ci = std::env::var_os("GITHUB_ACTIONS").is_some();
    let written = crate::root().join("target/pg-regex-check");
    let characters = class_characters();
    let collations = CLASS_COLLATIONS
        .iter()
        .map(|&(collation, _)| collation)
        .filter(|&collation| icu || collation != "und-x-icu")
        .chain(libc);
    // The outcomes under the builtin provider, beside which libc's are
    // reported.
    let mut builtin: Vec<(&str, Vec<Outcome>)> = Vec::new();
    for collation in collations {
        let path = written.join(format!("classes-{collation}.txt"));
        classes::write(client, collation, &path)?;
        let server = read_of(&path, collation)?;
        if Some(collation) != libc {
            if classes::among(&server.classes, &characters)?
                != classes::derived(client, collation, &characters)?
            {
                bail!(
                    "the classes under {collation} among the characters of the worlds of classes are not those the corpus derives"
                );
            }
            println!(
                "the classes under {collation} among the characters of the worlds of classes: those the corpus derives"
            );
        }
        if collation == "C" {
            continue;
        }
        let found = outcomes(&server.classes, THE_GATE)?;
        let word = if PINNED.contains(&collation) {
            let kept = read_of(&crate::root().join(classes::kept(collation)), collation)?;
            judged(collation, &found, &server, &kept)?
        } else {
            beside(label, &found, &builtin)
        };
        let listed = if word.reported.is_empty() {
            ""
        } else {
            ", reported:"
        };
        println!("{}{listed}", word.line);
        for line in &word.reported {
            println!("{line}");
        }
        if ci && word.reports_only {
            println!("::warning::{}", word.line);
        }
        if PINNED[..2].contains(&collation) {
            builtin.push((collation, found));
        }
    }
    Ok(())
}

/// Compares the crate with the server `client` is connected to, its
/// strings under `collation`, `default` the database's, which the run's
/// line names by `label`, over the fixed patterns and those drawn within
/// `bounds`, and fails on any difference.
pub fn run(client: &mut Client, bounds: &Bounds, collation: &str, label: &str) -> Result<()> {
    verdicts_function(client, collation)?;
    // The fixed patterns, which the crate must take and PostgreSQL
    // compile, then those drawn, half of them without regard to case and
    // half of them with classes: each a pattern, its strings, whether
    // without regard to case, and whether with classes.
    let mut cases: Vec<(String, Vec<String>, bool, bool)> = at_the_limits()
        .into_iter()
        .map(|(pattern, strings)| (pattern, strings, false, false))
        .collect();
    cases.extend(
        hand::taken()
            .into_iter()
            .map(|(pattern, strings)| (pattern.to_string(), strings, false, false)),
    );
    cases.extend(
        hand::case_insensitive()
            .into_iter()
            .map(|(pattern, strings)| (pattern.to_string(), strings, true, false)),
    );
    cases.extend(
        hand::with_classes()
            .into_iter()
            .chain(hand::bounds())
            .chain(hand::bounds_past_ascii())
            .map(|(pattern, strings, insensitive)| {
                (pattern.to_string(), strings, insensitive, true)
            }),
    );
    let fixed = cases.len();
    let mut draw = Draw::new(bounds.seed);
    let mut seen = HashSet::new();
    for _ in 0..bounds.patterns {
        draw.classes = draw.below(2) == 0;
        let pattern = draw.pattern(bounds);
        let strings = (0..bounds.strings)
            .map(|_| draw.string(bounds.length))
            .collect();
        let insensitive = draw.below(2) == 0;
        if seen.insert(pattern.clone()) {
            cases.push((pattern, strings, insensitive, draw.classes));
        }
    }
    // The cases and the classes of every character of the patterns and
    // strings compared, and of ASCII, under the collation, as the corpus
    // derives them.
    let characters: BTreeSet<char> = cases
        .iter()
        .flat_map(|(pattern, strings, ..)| {
            pattern
                .chars()
                .chain(strings.iter().flat_map(|string| string.chars()))
        })
        .collect();
    let rows = derived_cases(client, collation, &characters)?;
    let Some(table) = Cases::new(&rows) else {
        bail!("the cases derived under {collation} out of order");
    };
    let derived = classes::derived(client, collation, &characters)?;
    let given = classes::given(&derived)?;
    let words = Words::of(&derived);

    let mut report = Report::default();
    let mut taken = Vec::new();
    for (index, (pattern, strings, insensitive, with_classes)) in cases.iter().enumerate() {
        let is_fixed = index < fixed;
        // A bound of a word is read by the classes derived, as the crate
        // takes a bound by no other.
        let reading = reads(pattern).unwrap_or_default();
        let (classed, past_ascii) = words.read(reading, *with_classes);
        let mut options = if *insensitive {
            Options::new().case_insensitive(table)
        } else {
            Options::new()
        };
        if classed {
            options = options.classes(given);
        }
        let asked = Asked {
            collation,
            case_insensitive: *insensitive,
        };
        // Every pattern is of the forms, by the tool's recognizer, written
        // apart from the crate's parser: the crate may refuse a drawn one
        // for a limit alone, and must count its groups as the recognizer
        // does.
        let Some(groups) = recognize(pattern, classed) else {
            bail!("{pattern:?} is not of the forms: a fault of the draw");
        };
        let compiled = Regex::with_options(pattern, options);
        if refused_by_words(pattern, reading.bound, words, &compiled)? {
            report.refused += 1;
            continue;
        }
        match compiled {
            Ok(regex) if regex.groups() == groups => {
                report.drawn_with_classes += usize::from(*with_classes && !is_fixed);
                report.naming_a_class += usize::from(reading.named);
                report.reading_a_bound += usize::from(reading.bound);
                taken.push((
                    pattern.clone(),
                    strings,
                    regex,
                    is_fixed,
                    options,
                    asked,
                    past_ascii,
                ));
            }
            Ok(regex) => bail!(
                "the crate counts {} groups in {pattern:?}, the forms {groups}",
                regex.groups()
            ),
            Err(refusal) if is_fixed || refusal.kind() == RefusalKind::Form => {
                bail!("the crate refuses {pattern:?}: {refusal}")
            }
            Err(_) => report.refused += 1,
        }
    }
    let patterns: Vec<String> = taken.iter().map(|(pattern, ..)| pattern.clone()).collect();
    let flags: Vec<&str> = taken
        .iter()
        .map(|(.., asked, _)| if asked.case_insensitive { "i" } else { "" })
        .collect();
    for ((pattern, strings, regex, is_fixed, options, asked, past_ascii), verdict) in
        taken.iter().zip(verdicts(client, &patterns, &flags)?)
    {
        match verdict {
            Verdict::Compiles => {
                compare_one(
                    client,
                    pattern,
                    regex,
                    *options,
                    strings,
                    &mut draw,
                    &mut report,
                    *asked,
                    *past_ascii,
                )?;
                report.case_insensitive += usize::from(asked.case_insensitive);
            }
            Verdict::TooComplex if *is_fixed => {
                bail!("PostgreSQL finds {pattern:?}, a fixed pattern, too complex")
            }
            Verdict::TooComplex => report.too_complex.push(pattern.clone()),
            Verdict::Syntax => bail!("the crate takes {pattern:?}, which PostgreSQL rejects"),
        }
        report.patterns += 1;
    }
    // The list written by hand of every match, with its bounds, which the
    // crate must take with the classes of the run's collation, but where
    // the words ask a refusal, from its own starts.
    for (pattern, cases) in hand::every().into_iter().chain(hand::every_bound()) {
        let reading = reads(pattern).unwrap_or_default();
        let (_, past_ascii) = words.read(reading, true);
        let compiled = Regex::with_options(pattern, Options::new().classes(given));
        if refused_by_words(pattern, reading.bound, words, &compiled)? {
            report.refused += 1;
            continue;
        }
        let regex = match compiled {
            Ok(regex) if Some(regex.groups()) == recognize(pattern, true) => regex,
            Ok(_) => bail!("the crate counts the groups of {pattern:?} apart from the forms"),
            Err(refusal) => bail!("the crate refuses {pattern:?}: {refusal}"),
        };
        let asked = Asked {
            collation,
            case_insensitive: false,
        };
        compare_every(
            client,
            pattern,
            &regex,
            &cases,
            &mut report,
            asked,
            past_ascii,
        )?;
        report.strings += cases.len();
    }

    println!(
        "seed {} under {label}: {} patterns, {} refused by the crate; {} taken, of which {} drawn with classes among their atoms, {} naming a class of the collation, {} reading a bound of a word, {} too complex for PostgreSQL and {} compared without regard to case; {} strings compared; given up by the crate: {} answers past ASCII, where a bound allows it, and {} searches of every match past their own budget, the replacements of every match among both; {} differences",
        bounds.seed,
        cases.len(),
        report.refused,
        report.patterns,
        report.drawn_with_classes,
        report.naming_a_class,
        report.reading_a_bound,
        report.too_complex.len(),
        report.case_insensitive,
        report.strings,
        report.past_ascii,
        report.past_budget,
        report.differences.len()
    );
    for pattern in &report.too_complex {
        println!("too complex for PostgreSQL: {pattern:?}");
    }
    if report.differences.is_empty() {
        return Ok(());
    }
    for difference in report.differences.iter().take(SHOWN) {
        eprintln!("{difference}");
    }
    bail!(
        "{} answers differ from PostgreSQL's",
        report.differences.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Classes of ASCII alone, `alnum` its letters and digits, as the
    /// classes derived under `C` among characters of ASCII.
    fn ascii_classes() -> Vec<NamedClass<'static>> {
        vec![
            ("alnum", vec![('0', '9'), ('A', 'Z'), ('a', 'z')]),
            ("alpha", vec![('A', 'Z'), ('a', 'z')]),
            ("digit", vec![('0', '9')]),
            ("graph", vec![('!', '~')]),
            ("lower", vec![('a', 'z')]),
            ("print", vec![(' ', '~')]),
            ("punct", vec![('!', '/')]),
            ("space", vec![(' ', ' ')]),
            ("upper", vec![('A', 'Z')]),
        ]
    }

    /// The constraints the draw is to make, written apart from
    /// [`CONSTRAINTS`], so that one left out of it is missed.
    const DRAWN: [&str; 10] = [
        "^", "$", r"\A", r"\Z", r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]",
    ];

    /// Where the constraints of a drawn pattern stand, outside bracket
    /// expressions.
    #[derive(Default)]
    struct Places {
        /// How many of each of [`DRAWN`], but a `^` first and a `$` last,
        /// which the draw also puts around a whole pattern.
        counts: [usize; DRAWN.len()],
        /// One lies in a quantified group that captures nothing.
        quantified: bool,
        /// One lies in a group that captures.
        captured: bool,
        /// One lies at the top of a pattern with a `|` there.
        beside_a_bar: bool,
    }

    /// The places of the constraints of `pattern`, a drawn one.
    fn places(pattern: &str) -> Places {
        let chars: Vec<char> = pattern.chars().collect();
        let mut places = Places::default();
        // The groups open: whether each captures, and holds a constraint.
        let mut open: Vec<(bool, bool)> = Vec::new();
        let (mut top, mut bar) = (false, false);
        let mut at = 0;
        while at < chars.len() {
            let rest: String = chars[at..].iter().collect();
            if let Some(kind) = DRAWN.iter().position(|c| rest.starts_with(c)) {
                let around = (at == 0 && kind == 0) || rest == "$";
                if !around {
                    places.counts[kind] += 1;
                    top |= open.is_empty();
                    places.captured |= open.iter().any(|&(captures, _)| captures);
                    open.iter_mut().for_each(|group| group.1 = true);
                }
                at += DRAWN[kind].chars().count();
                continue;
            }
            match chars[at] {
                '\\' => at += 2,
                // To the `]` that closes it, past an escape and a class.
                '[' => {
                    at += 1 + usize::from(chars.get(at + 1) == Some(&'^'));
                    while chars[at] != ']' {
                        at += match (chars[at], chars.get(at + 1)) {
                            ('\\', _) => 2,
                            ('[', Some(':')) => {
                                3 + chars[at + 2..].iter().position(|&c| c == ']').unwrap()
                            }
                            _ => 1,
                        };
                    }
                    at += 1;
                }
                '(' => {
                    let captures = chars.get(at + 1) != Some(&'?');
                    open.push((captures, false));
                    at += if captures { 1 } else { 3 };
                }
                ')' => {
                    let (captures, holds) = open.pop().unwrap();
                    at += 1;
                    places.quantified |=
                        holds && !captures && matches!(chars.get(at), Some('?' | '*' | '+' | '{'));
                }
                '|' => {
                    bar |= open.is_empty();
                    at += 1;
                }
                _ => at += 1,
            }
        }
        places.beside_a_bar = top && bar;
        places
    }

    #[test]
    fn the_places_of_constraints() {
        let found = places(r"^a\y(?:[^a]$)*(\Y[[:alpha:]^]|b)$");
        assert_eq!(found.counts, [0, 1, 0, 0, 1, 1, 0, 0, 0, 0]);
        assert!(found.quantified && found.captured && !found.beside_a_bar);
        let found = places("[[:<:]]a|(b)[[:>:]]^");
        assert_eq!(found.counts, [1, 0, 0, 0, 0, 0, 0, 0, 1, 1]);
        assert!(!found.quantified && !found.captured && found.beside_a_bar);
    }

    /// The draw makes mostly patterns the crate takes, with groups and
    /// with every constraint, inside a quantified group that captures
    /// nothing, inside a group that captures and beside a `|` at the top,
    /// a bound of a word among them taken by the classes of ASCII; and
    /// strings of every width of character.
    #[test]
    fn the_draw_reaches_what_it_is_for() {
        let bounds = Bounds {
            seed: 1,
            patterns: 1000,
            strings: 30,
            length: 12,
            groups: 3,
            depth: 3,
            parts: 3,
        };
        let ascii = ascii_classes();
        let classes = Options::new().classes(classes::given(&ascii).unwrap());
        let mut draw = Draw::new(bounds.seed);
        let (mut taken, mut deep, mut bound) = (0, 0, 0);
        let mut counts = [0; DRAWN.len()];
        let (mut quantified, mut captured, mut beside_a_bar) = (0, 0, 0);
        for _ in 0..bounds.patterns {
            let pattern = draw.pattern(&bounds);
            let reading = reads(&pattern).unwrap_or_else(|| panic!("{pattern:?}"));
            assert!(!reading.named, "{pattern:?}");
            assert!(recognize(&pattern, reading.bound).is_some(), "{pattern:?}");
            let found = places(&pattern);
            for (count, found) in counts.iter_mut().zip(found.counts) {
                *count += found;
            }
            quantified += usize::from(found.quantified);
            captured += usize::from(found.captured);
            beside_a_bar += usize::from(found.beside_a_bar);
            bound += usize::from(reading.bound);
            let options = if reading.bound {
                classes
            } else {
                Options::new()
            };
            match Regex::with_options(&pattern, options) {
                Ok(regex) => {
                    taken += 1;
                    deep += usize::from(regex.groups() == 3);
                }
                Err(refusal) => assert_eq!(refusal.kind(), RefusalKind::Limit, "{pattern:?}"),
            }
        }
        assert!(taken > 900, "{taken} taken");
        assert!(deep > 50, "{deep} of three groups");
        for (constraint, count) in DRAWN.iter().zip(counts) {
            assert!(count > 20, "{constraint} drawn {count} times");
        }
        assert!(quantified > 20, "{quantified} in a quantified group");
        assert!(captured > 20, "{captured} in a group that captures");
        assert!(beside_a_bar > 20, "{beside_a_bar} beside a | at the top");
        assert!(bound > 200, "{bound} with a bound of a word");
        let text: String = (0..100).map(|_| draw.string(12)).collect();
        assert!(text.contains('😀') && text.contains('€') && text.contains('é'));
        assert!(!text.contains('٣'), "a character of classes without them");
    }

    /// A draw of classes makes patterns of the forms with classes, most
    /// of them taken with classes given and many naming one, and strings
    /// with the characters the classes tell apart.
    #[test]
    fn the_draw_of_classes() {
        let bounds = Bounds {
            seed: 2,
            patterns: 1000,
            strings: 30,
            length: 12,
            groups: 3,
            depth: 3,
            parts: 3,
        };
        let named = ascii_classes();
        let options = Options::new().classes(classes::given(&named).unwrap());
        let mut draw = Draw::new(bounds.seed);
        draw.classes = true;
        let (mut taken, mut classed) = (0, 0);
        for _ in 0..bounds.patterns {
            let pattern = draw.pattern(&bounds);
            let reading = reads(&pattern).unwrap_or_else(|| panic!("{pattern:?}"));
            classed += usize::from(reading.named);
            match Regex::with_options(&pattern, options) {
                Ok(_) => taken += 1,
                Err(refusal) => assert_eq!(refusal.kind(), RefusalKind::Limit, "{pattern:?}"),
            }
        }
        assert!(taken > 900, "{taken} taken");
        assert!(classed > 400, "{classed} naming a class");
        let text: String = (0..100).map(|_| draw.string(12)).collect();
        assert!(text.contains('٣') && text.contains('𝟘') && text.contains('a'));
    }

    /// The patterns at the limits are of the forms and taken, so that
    /// a refusal fails the run, not a comparison that compares nothing.
    #[test]
    fn the_crate_takes_the_patterns_at_its_limits() {
        for (pattern, _) in at_the_limits() {
            let groups = recognize(&pattern, false).expect("of the forms");
            assert_eq!(
                Regex::new(&pattern).expect("taken").groups(),
                groups,
                "{pattern:?}"
            );
        }
    }

    /// The words by the `alnum` derived, not by a collation's name: taken
    /// where its characters of ASCII are the letters and digits, given as
    /// ranges that touch too, and refused where one is missing or one
    /// more, or where `alnum` is not given; past ASCII where a character
    /// past it is among them. A pattern with a bound is compiled with the
    /// classes, and may give a string up past ASCII only where they are
    /// past ASCII; where they are not taken, it must be refused as a form
    /// for their reason; any other is judged as before.
    #[test]
    fn the_words_by_the_alnum_derived() {
        let words =
            |alnum: &[(char, char)]| Words::of(&[("digit", vec![]), ("alnum", alnum.into())]);
        let ascii = [('0', '9'), ('A', 'Z'), ('a', 'z')];
        let c = Words {
            refusal: None,
            past: false,
        };
        assert_eq!(words(&ascii), c);
        assert_eq!(Words::of(&ascii_classes()), c);
        let touching = [('0', '4'), ('5', '9'), ('A', 'Z'), ('a', 'z')];
        assert_eq!(words(&touching), c);
        let past = [('0', '9'), ('A', 'Z'), ('a', 'z'), ('ª', 'ª'), ('é', 'é')];
        let unicode = Words {
            refusal: None,
            past: true,
        };
        assert_eq!(words(&past), unicode);
        let fewer = [('0', '9'), ('A', 'Z'), ('a', 'y'), ('é', 'é')];
        let more = [('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
        let other = Words {
            refusal: Some(NOT_LETTERS),
            past: false,
        };
        assert_eq!(
            words(&fewer),
            Words {
                refusal: Some(NOT_LETTERS),
                past: true
            }
        );
        assert_eq!(words(&more), other);
        let missing = Words {
            refusal: Some(NOT_GIVEN),
            past: false,
        };
        assert_eq!(Words::of(&[]), missing);

        // Compiled with the classes where drawn so or where a bound reads
        // them; given up past ASCII only by a bound of words past ASCII.
        let bound = Reading {
            bound: true,
            ..Reading::default()
        };
        let plain = Reading::default();
        assert_eq!(unicode.read(bound, false), (true, true));
        assert_eq!(unicode.read(plain, true), (true, false));
        assert_eq!(unicode.read(plain, false), (false, false));
        assert_eq!(c.read(bound, false), (true, false));

        // The refusal of the form for the words' reason, and no other.
        let words_of = |alnum: &[(char, char)]| {
            Regex::with_options(
                r"\y",
                Options::new().classes(classes::given(&[("alnum", alnum.to_vec())]).unwrap()),
            )
        };
        let not_letters = words_of(&more);
        let not_given = Regex::new(r"\y");
        let taken = Regex::new("a");
        assert!(refused_by_words(r"\y", true, other, &not_letters).unwrap());
        assert!(refused_by_words(r"\y", true, missing, &not_given).unwrap());
        assert!(refused_by_words(r"\y", true, other, &not_given).is_err());
        assert!(refused_by_words(r"\y", true, missing, &not_letters).is_err());
        assert!(refused_by_words("a**", true, other, &Regex::new("a**")).is_err());
        assert!(refused_by_words(r"\y", true, other, &taken).is_err());
        assert!(!refused_by_words(r"\y", true, c, &taken).unwrap());
        assert!(!refused_by_words(r"\y", true, unicode, &words_of(&past)).unwrap());
        assert!(!refused_by_words("a", false, other, &taken).unwrap());
    }

    /// An answer given up past ASCII is counted where the pattern's bounds
    /// read an `alnum` past ASCII and the string holds a character past
    /// ASCII, else a difference; a search of every match given up with no
    /// match found is so, and one given up after a match is counted past
    /// its budget.
    #[test]
    fn the_answers_given_up() {
        let mut report = Report::default();
        report.given_up_past_ascii(true, "é a", "past".into());
        assert!(report.differences.is_empty());
        report.given_up_past_ascii(true, "a b", "ascii".into());
        report.given_up_past_ascii(false, "é a", "no bound".into());
        assert_eq!(GiveUp::after(0), GiveUp::PastAscii);
        assert_eq!(GiveUp::after(1), GiveUp::Budget);
        report.given_up_every(GiveUp::PastAscii, true, "é", "every".into());
        report.given_up_every(GiveUp::PastAscii, true, "a", "every ascii".into());
        report.given_up_every(GiveUp::Budget, false, "a", "budget".into());
        assert_eq!((report.past_ascii, report.past_budget), (2, 1));
        assert_eq!(
            report.differences,
            [
                "ascii: given up by the crate",
                "no bound: given up by the crate",
                "every ascii: given up by the crate"
            ]
        );
    }

    /// The matches before a string given up are kept, and compared with
    /// PostgreSQL's first ones.
    #[test]
    fn the_matches_before_a_string_given_up() {
        let regex = Regex::new("a[^/]*b|a").unwrap();
        let mut scratch = vec![0; Regex::scratch_words(64)];
        let (found, given_up) = every_written(&regex, &"a".repeat(64), 0, &mut scratch).unwrap();
        assert!(given_up);
        assert_eq!(found[..2], ["0,1", "1,2"]);
        let ours = |answers: &[&str]| {
            answers
                .iter()
                .map(|&answer| answer.to_string())
                .collect::<Vec<_>>()
        };
        assert!(agrees("0,1 1,2", &ours(&["0,1", "1,2"]), false));
        assert!(agrees("-", &[], false));
        assert!(agrees("0,1 1,2", &ours(&["0,1"]), true));
        assert!(agrees("0,1", &[], true));
        assert!(!agrees("0,1 1,2", &ours(&["0,1"]), false));
        assert!(!agrees("0,1 1,2", &ours(&["1,2"]), true));
        assert!(!agrees("0,1", &ours(&["0,1", "1,2"]), true));
        assert!(!agrees("-", &ours(&["0,0"]), true));
    }

    #[test]
    fn an_answer_is_written_as_answers_writes_it() {
        let regex = Regex::new("(a)(b)").unwrap();
        let mut scratch = vec![0; Regex::scratch_words(3)];
        let found = regex.find(b"xab", &mut scratch, &mut { u64::MAX }).unwrap();
        assert_eq!(written(&found, 2), "1,3;1,2;2,3");
        let found = regex.find(b"x", &mut scratch, &mut { u64::MAX }).unwrap();
        assert_eq!(written(&found, 2), "-");
    }

    /// The gate's word by the test's files of classes, on a few cheap
    /// pins: the test's classes and Unicode pass where every pin holds and
    /// fail on a pin moved; other classes fail under the test's Unicode,
    /// the builtin provider's under `pg_unicode_fast`, ICU's under
    /// `und-x-icu`, and only report under another, the moved pin among
    /// the report; a file of another collation is refused.
    #[test]
    fn the_gates_word() {
        let kept = |collation: &str| {
            read_of(&crate::root().join(classes::kept(collation)), collation).unwrap()
        };
        let pins = [(r"\s+", "TT TT TT"), (r"\d+", "TT TT TT")];
        // The pin of `\d+` moved in the column of the collation.
        for (collation, moved) in [
            (
                "pg_unicode_fast",
                [(r"\s+", "TT TT TT"), (r"\d+", "TT RT TT")],
            ),
            ("und-x-icu", [(r"\s+", "TT TT TT"), (r"\d+", "TT TT RT")]),
        ] {
            let test = kept(collation);
            let held = outcomes(&test.classes, &pins).unwrap();
            let word = judged(collation, &held, &test, &test).unwrap();
            assert!(
                word.reported.is_empty() && !word.reports_only,
                "{collation}"
            );
            let found = outcomes(&test.classes, &moved).unwrap();
            assert!(
                judged(collation, &found, &test, &test).is_err(),
                "{collation}"
            );
            // `space` without its last range, under the test's Unicode.
            let mut server = test.clone();
            server.classes[7].1.pop();
            assert!(
                judged(collation, &held, &server, &test).is_err(),
                "{collation}"
            );
            // Under another version of Unicode: that of the collation, or
            // the other, which it does not follow.
            let (mut builtin, mut icu) = (server.clone(), server.clone());
            builtin.unicode = "16.0".into();
            icu.icu = "16.0".into();
            let (other, same) = match collation {
                "und-x-icu" => (icu, builtin),
                _ => (builtin, icu),
            };
            assert!(
                judged(collation, &found, &same, &test).is_err(),
                "{collation}"
            );
            let word = judged(collation, &found, &other, &test).unwrap();
            assert!(word.reports_only, "{collation}");
            assert_eq!(word.reported, [r"  \d+: TT, pinned RT"], "{collation}");
        }
        let path = crate::root().join(classes::kept("pg_unicode_fast"));
        assert!(read_of(&path, "pg_c_utf8").is_err());
    }
}
