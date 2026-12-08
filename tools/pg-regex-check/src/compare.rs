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

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write as _;

use anyhow::{Result, bail};
use pg_regex::{CallError, Captures, Cases, Options, RefusalKind, Regex, Replacement};
use postgres::Client;
use tessera_pgtool::run::splitmix;

use crate::classes;
use crate::corpus::{
    Asked, Verdict, answers, derived_cases, every_answers, replaced_every, verdicts,
    verdicts_function,
};
use crate::forms::{CLASS_ATOMS, recognize};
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
    /// of a `|` outside every group, with no anchor and no group in them.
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
    refused: usize,
    too_complex: Vec<String>,
    strings: usize,
    given_up: usize,
    differences: Vec<String>,
}

/// An answer as `answers` writes one: `-` without a match, else the
/// bounds of the match and of each group, `start,end` joined by `;`.
fn written(captures: &Captures, groups: usize) -> String {
    if !captures.matched() {
        return "-".into();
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
/// string from a start drawn from 1 to two past its characters.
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
    for (index, replacement) in REPLACEMENTS.iter().enumerate() {
        let replacing = Replacement::new(replacement);
        let (length, _) = replacing.length(&haystacks, &found, &mut budget)?;
        let mut buffer = vec![0; length];
        let mut ends = vec![0; strings.len()];
        replacing.write(
            &haystacks,
            &found,
            length,
            &mut buffer,
            &mut ends,
            &mut budget,
        )?;
        let mut start = 0;
        for ((string, &end), expected) in strings.iter().zip(&ends).zip(&replaced) {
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
    compare_every(client, pattern, regex, &cases, report, asked)?;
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
/// first ones, and the string given up is counted.
fn compare_every(
    client: &mut Client,
    pattern: &str,
    regex: &Regex,
    cases: &[(String, i32)],
    report: &mut Report,
    asked: Asked,
) -> Result<()> {
    let longest = cases
        .iter()
        .map(|(string, _)| string.len())
        .max()
        .unwrap_or(0);
    let mut scratch = vec![0; Regex::scratch_words(longest)];
    let expected = every_answers(client, pattern, regex.groups(), cases, asked)?;
    for ((string, start), expected) in cases.iter().zip(&expected) {
        let from = usize::try_from(start - 1)?;
        let (found, given_up) = every_written(regex, string, from, &mut scratch)?;
        report.given_up += usize::from(given_up);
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
        for ((string, start), expected) in cases.iter().zip(&expected) {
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
                    report.given_up += 1;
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

    let mut report = Report::default();
    let mut taken = Vec::new();
    for (index, (pattern, strings, insensitive, with_classes)) in cases.iter().enumerate() {
        let is_fixed = index < fixed;
        let mut options = if *insensitive {
            Options::new().case_insensitive(table)
        } else {
            Options::new()
        };
        if *with_classes {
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
        let Some(groups) = recognize(pattern, *with_classes) else {
            bail!("{pattern:?} is not of the forms: a fault of the draw");
        };
        match Regex::with_options(pattern, options) {
            Ok(regex) if regex.groups() == groups => {
                report.drawn_with_classes += usize::from(*with_classes && !is_fixed);
                // Of the forms with classes only, as the four classes
                // PostgreSQL fixes are of them with none.
                report.naming_a_class += usize::from(recognize(pattern, false).is_none());
                taken.push((pattern.clone(), strings, regex, is_fixed, options, asked));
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
        .map(|(.., asked)| if asked.case_insensitive { "i" } else { "" })
        .collect();
    for ((pattern, strings, regex, is_fixed, options, asked), verdict) in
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
    // The list written by hand of every match, which the crate must take,
    // from its own starts.
    for (pattern, cases) in hand::every() {
        let regex = match Regex::new(pattern) {
            Ok(regex) if Some(regex.groups()) == recognize(pattern, false) => regex,
            Ok(_) => bail!("the crate counts the groups of {pattern:?} apart from the forms"),
            Err(refusal) => bail!("the crate refuses {pattern:?}: {refusal}"),
        };
        let asked = Asked {
            collation,
            case_insensitive: false,
        };
        compare_every(client, pattern, &regex, &cases, &mut report, asked)?;
        report.strings += cases.len();
    }

    println!(
        "seed {} under {label}: {} patterns, {} refused by the crate; {} taken, of which {} drawn with classes among their atoms, {} naming a class of the collation, {} too complex for PostgreSQL and {} compared without regard to case; {} strings compared, {} searches of every match given up by the crate, {} differences",
        bounds.seed,
        cases.len(),
        report.refused,
        report.patterns,
        report.drawn_with_classes,
        report.naming_a_class,
        report.too_complex.len(),
        report.case_insensitive,
        report.strings,
        report.given_up,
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

    /// The draw makes mostly patterns the crate takes, with groups, and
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
        let mut draw = Draw::new(bounds.seed);
        let mut taken = 0;
        let mut deep = 0;
        for _ in 0..bounds.patterns {
            let pattern = draw.pattern(&bounds);
            assert!(recognize(&pattern, false).is_some(), "{pattern:?}");
            match Regex::new(&pattern) {
                Ok(regex) => {
                    taken += 1;
                    deep += usize::from(regex.groups() == 3);
                }
                Err(refusal) => assert_eq!(refusal.kind(), RefusalKind::Limit, "{pattern:?}"),
            }
        }
        assert!(taken > 900, "{taken} taken");
        assert!(deep > 50, "{deep} of three groups");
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
        let digits = [('0', '9')];
        let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z')];
        let named = [
            ("alnum", alnum.to_vec()),
            ("alpha", vec![('A', 'Z'), ('a', 'z')]),
            ("digit", digits.to_vec()),
            ("graph", vec![('!', '~')]),
            ("lower", vec![('a', 'z')]),
            ("print", vec![(' ', '~')]),
            ("punct", vec![('!', '/')]),
            ("space", vec![(' ', ' ')]),
            ("upper", vec![('A', 'Z')]),
        ];
        let options = Options::new().classes(classes::given(&named).unwrap());
        let mut draw = Draw::new(bounds.seed);
        draw.classes = true;
        let (mut taken, mut classed) = (0, 0);
        for _ in 0..bounds.patterns {
            let pattern = draw.pattern(&bounds);
            assert!(recognize(&pattern, true).is_some(), "{pattern:?}");
            let names = recognize(&pattern, false).is_none();
            classed += usize::from(names);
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
}
