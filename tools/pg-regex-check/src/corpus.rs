//! The corpus of PostgreSQL's answers: what a running server says of
//! every pattern and string of the small worlds and of the list written
//! by hand, written into the files the crate's tests read.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use postgres::Client;

use crate::classes;
use crate::forms::{
    answers_world, case_world, class_world, constraints_world, recognize, recognize_without_groups,
    replacement_world, tests_world,
};
use crate::hand;

/// The first world of refusals: every pattern of up to four of these
/// characters, which reach PostgreSQL's lexer character by character.
pub const CHARACTERS: &[&str] = &[
    "a", "é", ".", "\\", "[", "]", "-", "^", "$", "(", ")", "?", ":", "|", "*", "+", "{", "}", "1",
    ",", "0", "d",
];
pub const CHARACTERS_LENGTH: usize = 4;
/// The second world of refusals: every pattern of up to five of these
/// tokens, which make the longer forms whole: groups that do not
/// capture, bounds with a comma, ranges, a class escape, a name of a
/// class of the collation and a bound of a word, and the misuses of each.
pub const TOKENS: &[&str] = &[
    "a",
    "(",
    "(?:",
    ")",
    "|",
    "*",
    "?",
    "{1,}",
    "{1,2}",
    "{2,1}",
    "[a-b]",
    "[b-a]",
    "^",
    "$",
    r"\d",
    "[[:alpha:]]",
    r"\y",
];
pub const TOKENS_LENGTH: usize = 5;
/// The characters of the strings of the world of answers.
pub const STRING_ALPHABET: &[&str] = &["a", "b", "é", "\n"];
/// The longest string of the world of answers, in characters.
pub const ANSWER_LENGTH: usize = 3;
/// The characters of the strings of the world of replacements: a
/// replacement reads only the bounds, so a newline adds nothing there.
pub const REPLACEMENT_ALPHABET: &[&str] = &["a", "b", "é"];
/// The longest string of the world of replacements, in characters.
pub const REPLACEMENT_LENGTH: usize = 2;
/// The longest string of the world of every match, in characters, of
/// the characters of the world of replacements, whose patterns it takes.
pub const EVERY_LENGTH: usize = 3;
/// The starts every match of the world is replaced from, counted in
/// characters from 1; it is searched from every start.
const EVERY_STARTS: [i32; 2] = [1, 2];
/// The characters of the strings of the world of constraints: a
/// character of a word, one of none, and one past ASCII.
pub const CONSTRAINT_ALPHABET: &[&str] = &["a", " ", "é"];
/// The longest string of the world of constraints, in characters.
pub const CONSTRAINT_LENGTH: usize = 3;
/// The strings of a world of case of one character.
pub const CASE_LETTERS: &[&str] = &[
    "a", "A", "é", "É", "s", "S", "ſ", "k", "\u{212A}", "ǅ", "ǆ", "Ǆ", "σ", "ς", "Σ",
];
/// The characters of its strings of two, every pair of them.
pub const CASE_PAIRED: &[&str] = &["a", "A", "ſ", "S", "ǅ", "ǆ"];
/// The characters of the strings of a world of classes of one
/// character, which the classes and the providers tell apart: a letter of
/// each case, a digit, `_`, a space, a tab, punctuation, a letter of
/// Latin-1, `ǅ` of title case, `ª` lower by the builtin provider's
/// property alone, `٣` a digit but not a POSIX one, `²`, `Ⅷ` a letter by
/// the builtin provider's properties alone, two spaces of Latin-1 and of
/// a control, `€`, and `中`, `U+3000` and `𝟘`, of three and four bytes.
pub const CLASS_CHARACTERS: &[&str] = &[
    "a", "Z", "5", "_", " ", "\t", ".", "-", "é", "ǅ", "ª", "٣", "²", "Ⅷ", "\u{A0}", "€", "\u{85}",
    "中", "\u{3000}", "𝟘",
];
/// The characters of its strings of two, every pair of them.
pub const CLASS_PAIRED: &[&str] = &["a", "5", " ", "é", "٣", "中"];
/// The collations the worlds of classes are asked under, whose classes
/// do not depend on the machine, each with the name of its file.
pub const CLASS_COLLATIONS: [(&str, &str); 4] = [
    ("C", "classes-c.txt"),
    ("pg_c_utf8", "classes-pg_c_utf8.txt"),
    ("pg_unicode_fast", "classes-pg_unicode_fast.txt"),
    ("und-x-icu", "classes-und-x-icu.txt"),
];
/// The replacement of every match of the worlds of classes.
const CLASS_REPLACEMENT: &str = r"[\&]";
/// The case given to a character the probe finds no case of among the
/// characters it asks about, in both places: a character of the Private
/// Use Area that no string compared holds, so that the character's class
/// matches none of them, as PostgreSQL's does not.
pub const NO_CASE: char = '\u{E000}';

/// How many patterns a query of verdicts takes.
const CHUNK: usize = 20_000;

/// The texts of PostgreSQL's errors of syntax in a pattern
/// (`src/include/regex/regerrs.h`).
const SYNTAX: &[&str] = &[
    "invalid regexp (reg version 0.8)",
    "invalid collating element",
    "invalid character class",
    "invalid escape \\ sequence",
    "invalid backreference number",
    "brackets [] not balanced",
    "parentheses () not balanced",
    "braces {} not balanced",
    "invalid repetition count(s)",
    "invalid character range",
    "quantifier operand invalid",
    "invalid embedded option",
];
/// The texts of its errors of a pattern too large for its automata.
const TOO_COMPLEX: &[&str] = &["regular expression is too complex", "too many colors"];

/// Every string of up to `length` of `tokens`, the shorter first, each
/// length in the order of the tokens, its last token the fastest: the
/// order the crate's tests enumerate them in.
pub fn strings(tokens: &[&str], length: usize) -> Vec<String> {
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

/// A string written as a field of a line: `\`, a tab, a newline and a
/// carriage return as escapes, and the empty string as `\-`, so that no
/// field is empty and no line ends in a tab.
pub fn escape(text: &str) -> String {
    if text.is_empty() {
        return "\\-".to_string();
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// PostgreSQL's verdict on a pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Compiles,
    Syntax,
    TooComplex,
}

/// How PostgreSQL is asked about a pattern: under a collation of the
/// strings, `default` the database's, and with the flag `i` beside those
/// of the call or without it.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub collation: &'a str,
    pub case_insensitive: bool,
}

impl Asked<'_> {
    /// With regard to case, under the database's collation.
    pub const PLAIN: Asked<'static> = Asked {
        collation: "default",
        case_insensitive: false,
    };

    /// The SQL of `string` under the collation.
    pub fn collated(&self, string: &str) -> String {
        format!("{string} COLLATE {}", identifier(self.collation))
    }

    /// The literal of the flags beside those of the call: `i` without
    /// regard to case, else none.
    pub fn flags(&self) -> &'static str {
        if self.case_insensitive {
            "'i'::text"
        } else {
            "''::text"
        }
    }
}

/// `name` quoted as an identifier of SQL.
pub fn identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Defines the session's function of verdicts: the empty string when the
/// pattern compiles as `regexp_replace` compiles it with the given flags
/// under `collation`, else the error's text.
pub fn verdicts_function(client: &mut Client, collation: &str) -> Result<()> {
    client.batch_execute(&format!(
        "CREATE FUNCTION pg_temp.verdict(p text, f text) RETURNS text LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM regexp_replace('' COLLATE {}, p, '', f);
             RETURN '';
         EXCEPTION WHEN invalid_regular_expression THEN
             RETURN SQLERRM;
         END $$",
        identifier(collation)
    ))?;
    Ok(())
}

/// PostgreSQL's verdict on each of `patterns` compiled with the flags of
/// the same place in `flags`.
pub fn verdicts(client: &mut Client, patterns: &[String], flags: &[&str]) -> Result<Vec<Verdict>> {
    let mut all = Vec::with_capacity(patterns.len());
    for (chunk, flags) in patterns.chunks(CHUNK).zip(flags.chunks(CHUNK)) {
        let rows = client.query(
            "SELECT pg_temp.verdict(p, f) FROM unnest($1::text[], $2::text[]) WITH ORDINALITY AS t(p, f, i) ORDER BY i",
            &[&chunk, &flags],
        )?;
        for (row, pattern) in rows.iter().zip(chunk) {
            let message: String = row.get(0);
            all.push(if message.is_empty() {
                Verdict::Compiles
            } else if SYNTAX.iter().any(|text| message.ends_with(text)) {
                Verdict::Syntax
            } else if TOO_COMPLEX.iter().any(|text| message.ends_with(text)) {
                Verdict::TooComplex
            } else {
                // Out of memory, a bug of the engine, or a text not known:
                // no verdict on the pattern.
                bail!("PostgreSQL on {pattern:?}: {message}");
            });
        }
    }
    Ok(all)
}

/// The byte where character `index` of `text` starts, or its length.
fn byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(at, _)| at)
}

/// The answers of `pattern` over `strings`, asked as `asked` says: for
/// each, `-` without a match, else the bounds in bytes of the match and
/// of each group, `start,end` joined by `;`.
pub fn answers(
    client: &mut Client,
    pattern: &str,
    groups: usize,
    strings: &[String],
    asked: Asked,
) -> Result<Vec<String>> {
    let (s, flags) = (asked.collated("s"), asked.flags());
    let columns: Vec<String> = (0..=groups)
        .flat_map(|group| {
            [0, 1].map(|end| format!("regexp_instr({s}, $1, 1, 1, {end}, {flags}, {group})"))
        })
        .collect();
    let query = format!(
        "SELECT ARRAY[{}] FROM unnest($2::text[]) WITH ORDINALITY AS t(s, i) ORDER BY i",
        columns.join(", ")
    );
    let rows = client.query(&query, &[&pattern, &strings])?;
    let mut all = Vec::with_capacity(strings.len());
    for (row, string) in rows.iter().zip(strings) {
        let places: Vec<i32> = row.get(0);
        all.push(if places[0] == 0 {
            "-".to_string()
        } else {
            written(pattern, string, &places)?
        });
    }
    Ok(all)
}

/// One match as the corpus writes it, from the places `regexp_instr`
/// gives in characters, the start and the end of the match and of each
/// group: their bounds in bytes, `start,end` joined by `;`.
fn written(pattern: &str, string: &str, places: &[i32]) -> Result<String> {
    let mut answer = String::new();
    for (group, bounds) in places.chunks(2).enumerate() {
        let [start, end] = bounds else {
            bail!("bounds in pairs")
        };
        // In the forms taken every group of a match takes part in it:
        // a 0 means the forms were misread.
        if *start == 0 || *end == 0 {
            bail!("{pattern:?} on {string:?}: group {group} of a match took no part");
        }
        if group > 0 {
            answer.push(';');
        }
        let start = byte(string, usize::try_from(start - 1)?);
        let end = byte(string, usize::try_from(end - 1)?);
        write!(answer, "{start},{end}")?;
    }
    Ok(answer)
}

/// Every match of `pattern` in each of `cases`, a string and the start
/// PostgreSQL counts in characters from 1, asked as `asked` says: `-`
/// without one, else each match as [`answers`] writes one, joined by
/// spaces. The bounds of match `N` and of its groups are asked of
/// `regexp_instr(s, p, start, N, ...)` for each `N` until it gives 0: up
/// to one past the count `regexp_count` gives, which the loop of both
/// finds.
pub fn every_answers(
    client: &mut Client,
    pattern: &str,
    groups: usize,
    cases: &[(String, i32)],
    asked: Asked,
) -> Result<Vec<String>> {
    let (s, flags) = (asked.collated("s"), asked.flags());
    let columns: Vec<String> = (0..=groups)
        .flat_map(|group| {
            [0, 1].map(|end| format!("regexp_instr({s}, $1, st, n, {end}, {flags}, {group})"))
        })
        .collect();
    // The places of every `N` in one array, `N` after `N`.
    let query = format!(
        "SELECT ARRAY(SELECT x FROM generate_series(1, regexp_count({s}, $1, st, {flags}) + 1) AS n, \
         unnest(ARRAY[{}]) WITH ORDINALITY AS u(x, k) ORDER BY n, k) \
         FROM unnest($2::text[], $3::int[]) WITH ORDINALITY AS t(s, st, i) ORDER BY i",
        columns.join(", ")
    );
    let (strings, starts): (Vec<&str>, Vec<i32>) = cases
        .iter()
        .map(|(string, start)| (string.as_str(), *start))
        .unzip();
    let rows = client.query(&query, &[&pattern, &strings, &starts])?;
    let mut all = Vec::with_capacity(cases.len());
    for (row, (string, start)) in rows.iter().zip(cases) {
        let places: Vec<i32> = row.get(0);
        let mut found = Vec::new();
        let mut each = places.chunks(2 * (groups + 1));
        loop {
            let Some(places) = each.next() else {
                bail!("{pattern:?} on {string:?} from {start}: no N without a match");
            };
            if places[0] == 0 {
                break;
            }
            found.push(written(pattern, string, places)?);
        }
        all.push(if found.is_empty() {
            "-".to_string()
        } else {
            found.join(" ")
        });
    }
    Ok(all)
}

/// The strings `regexp_replace` without flags returns for `pattern` and
/// `replacement` over `strings`.
fn replaced(
    client: &mut Client,
    pattern: &str,
    replacement: &str,
    strings: &[String],
) -> Result<Vec<String>> {
    let rows = client.query(
        "SELECT regexp_replace(s, $1, $3) FROM unnest($2::text[]) WITH ORDINALITY AS t(s, i) ORDER BY i",
        &[&pattern, &strings, &replacement],
    )?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// The strings `regexp_replace(s, pattern, replacement, start, 0)`
/// returns for each of `cases`, a string and a start, asked as `asked`
/// says: every match from the character `start` on replaced.
pub fn replaced_every(
    client: &mut Client,
    pattern: &str,
    replacement: &str,
    cases: &[(String, i32)],
    asked: Asked,
) -> Result<Vec<String>> {
    let (strings, starts): (Vec<&str>, Vec<i32>) = cases
        .iter()
        .map(|(string, start)| (string.as_str(), *start))
        .unzip();
    let query = format!(
        "SELECT regexp_replace({}, $1, $3, st, 0, {}) FROM unnest($2::text[], $4::int[]) WITH ORDINALITY AS t(s, st, i) ORDER BY i",
        asked.collated("s"),
        asked.flags()
    );
    let rows = client.query(&query, &[&pattern, &strings, &replacement, &starts])?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// The header of a file of the corpus.
fn header(what: &str, lines: &[String]) -> String {
    let mut text = format!(
        "# PostgreSQL's answers for pg-regex: {what}.\n\
         # Written by tools/pg-regex-check (cargo pg-regex-check corpus); do not edit.\n"
    );
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// The lines that name a world's tokens and its length, a space among the
/// tokens written `\s`, as they are apart by spaces.
fn world(tokens: &[&str], length: usize) -> Vec<String> {
    let tokens: Vec<String> = tokens
        .iter()
        .map(|token| escape(token).replace(' ', "\\s"))
        .collect();
    vec![
        format!("tokens {}", tokens.join(" ")),
        format!("length {length}"),
    ]
}

/// Writes the files of the corpus into `out`, all of them once every
/// answer is in.
pub fn write(client: &mut Client, out: &Path) -> Result<()> {
    verdicts_function(client, Asked::PLAIN.collation)?;
    let files = [
        (
            "refusals-characters.txt",
            refusals(client, CHARACTERS, CHARACTERS_LENGTH)?,
        ),
        (
            "refusals-tokens.txt",
            refusals(client, TOKENS, TOKENS_LENGTH)?,
        ),
        ("answers.txt", answers_file(client)?),
        ("tests.txt", tests_file(client)?),
        ("replacements.txt", replacements_file(client)?),
        ("every-match.txt", every_file(client)?),
        ("constraints.txt", constraints_file(client)?),
        ("hand.txt", hand_file(client)?),
        ("case-c.txt", case_file(client, hand::COLLATIONS[0])?),
        (
            "case-pg_c_utf8.txt",
            case_file(client, hand::COLLATIONS[1])?,
        ),
        (
            "case-und-x-icu.txt",
            case_file(client, hand::COLLATIONS[2])?,
        ),
    ];
    let mut classed = Vec::with_capacity(CLASS_COLLATIONS.len());
    for (collation, name) in CLASS_COLLATIONS {
        classed.push((name, class_file(client, collation)?));
    }
    fs::create_dir_all(out)?;
    for (name, text) in files.into_iter().chain(classed) {
        fs::write(out.join(name), text).context(name)?;
    }
    Ok(())
}

/// A file of a world of refusals: a letter for each pattern, in the order
/// of [`strings`], of its forms read with no class given and with the
/// classes of the collation `C`, the database's: `T`, PostgreSQL compiles
/// it and it is of the forms; `W`, PostgreSQL compiles it and it is of
/// the forms only with its groups read as groups that do not capture;
/// `O`, PostgreSQL compiles it and it is of neither; `t` and `w`, as `T`
/// and `W` with the classes given and as `O` with none; `S`, PostgreSQL
/// rejects it for its syntax. PostgreSQL reads a pattern's syntax before
/// it drops the groups of a caller that asks for none, and knows its
/// classes whatever they hold, so its verdict is one for every reading.
fn refusals(client: &mut Client, tokens: &[&str], length: usize) -> Result<String> {
    let patterns = strings(tokens, length);
    let verdicts = verdicts(client, &patterns, &vec![""; patterns.len()])?;
    let mut letters = String::with_capacity(patterns.len());
    for (pattern, verdict) in patterns.iter().zip(&verdicts) {
        let forms = |classes| {
            (
                recognize(pattern, classes).is_some(),
                recognize_without_groups(pattern, classes),
            )
        };
        letters.push(match (verdict, forms(false), forms(true)) {
            (Verdict::Compiles, (true, true), (true, true)) => 'T',
            (Verdict::Compiles, (false, true), (false, true)) => 'W',
            (Verdict::Compiles, (false, false), (false, false)) => 'O',
            (Verdict::Compiles, (false, false), (true, true)) => 't',
            (Verdict::Compiles, (false, false), (false, true)) => 'w',
            (Verdict::Compiles, without, with) => bail!(
                "{pattern:?}: of the forms {without:?} with no class and {with:?} with classes, with its groups and without them"
            ),
            (Verdict::Syntax, (false, false), (false, false)) => 'S',
            (Verdict::Syntax, ..) => {
                bail!("{pattern:?} is of the forms, in some reading, and PostgreSQL rejects it")
            }
            // Short patterns never reach PostgreSQL's measure; one that
            // did would need a letter of its own, the crate not following
            // that measure.
            (Verdict::TooComplex, ..) => bail!("PostgreSQL finds {pattern:?} too complex"),
        });
    }
    let mut text = header(
        "the verdict on every pattern of a world of refusals, a letter each",
        &world(tokens, length),
    );
    for line in letters.as_bytes().chunks(64) {
        text.push_str(std::str::from_utf8(line)?);
        text.push('\n');
    }
    Ok(text)
}

/// `answers.txt`: a line for each pattern of the world of answers, the
/// pattern, then the answer for each string of the world, in the order of
/// [`strings`], joined by tabs.
fn answers_file(client: &mut Client) -> Result<String> {
    matches_file(
        client,
        "the match and the groups of every pattern of the world of answers on every string",
        answers_world(),
        |pattern| recognize(pattern, false),
    )
}

/// `tests.txt`: as `answers.txt`, for the world of tests, whose patterns
/// are of the forms only without their groups: the bounds of the match
/// alone, asked of `regexp_instr` with the subexpression 0, for which
/// PostgreSQL compiles a pattern without its groups, as for `~`.
fn tests_file(client: &mut Client) -> Result<String> {
    matches_file(
        client,
        "the match of every pattern of the world of tests, compiled without its groups, on every string",
        tests_world(),
        |pattern| {
            (recognize(pattern, false).is_none() && recognize_without_groups(pattern, false))
                .then_some(0)
        },
    )
}

/// A file of matches over the strings of the world of answers: its
/// header, then a line for each of `patterns`, the pattern, then the
/// answer for each string, in the order of [`strings`], joined by tabs.
/// `groups` gives the groups asked of a pattern, none for one not of the
/// world.
fn matches_file(
    client: &mut Client,
    what: &str,
    patterns: Vec<String>,
    groups: impl Fn(&str) -> Option<usize>,
) -> Result<String> {
    let strings = strings(STRING_ALPHABET, ANSWER_LENGTH);
    let mut text = header(what, &world(STRING_ALPHABET, ANSWER_LENGTH));
    for pattern in patterns {
        let Some(groups) = groups(&pattern) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        text.push_str(&escape(&pattern));
        for answer in answers(client, &pattern, groups, &strings, Asked::PLAIN)? {
            text.push('\t');
            text.push_str(&answer);
        }
        text.push('\n');
    }
    Ok(text)
}

/// `replacements.txt`: a line for each pattern of the world of
/// replacements and each replacement of the spec, the two, then the
/// replaced string for each string of the world, joined by tabs.
fn replacements_file(client: &mut Client) -> Result<String> {
    let strings = strings(REPLACEMENT_ALPHABET, REPLACEMENT_LENGTH);
    let mut text = header(
        "the strings regexp_replace returns over the world of replacements",
        &world(REPLACEMENT_ALPHABET, REPLACEMENT_LENGTH),
    );
    for pattern in replacement_world() {
        for replacement in hand::REPLACEMENTS {
            text.push_str(&escape(&pattern));
            text.push('\t');
            text.push_str(&escape(replacement));
            for string in replaced(client, &pattern, replacement, &strings)? {
                text.push('\t');
                text.push_str(&escape(&string));
            }
            text.push('\n');
        }
    }
    Ok(text)
}

/// Each of `strings` with each start from 1 to two past its characters:
/// the cases of the world of every match, in the order its tests read.
pub fn every_start(strings: &[String]) -> Vec<(String, i32)> {
    strings
        .iter()
        .flat_map(|string| {
            let past = i32::try_from(string.chars().count()).unwrap_or(i32::MAX) + 2;
            (1..=past).map(move |start| (string.clone(), start))
        })
        .collect()
}

/// `every-match.txt`: for each pattern of the world of replacements, a
/// line `match`, the pattern, then every match of each string of the
/// world of every match from each of its starts, in the order of
/// [`strings`] and of the starts; then a line `replace` for each
/// replacement of every match and each of [`EVERY_STARTS`], the pattern,
/// the replacement and the start, then the string `regexp_replace`
/// returns for each string with every match replaced, joined by tabs.
fn every_file(client: &mut Client) -> Result<String> {
    let strings = strings(REPLACEMENT_ALPHABET, EVERY_LENGTH);
    let cases = every_start(&strings);
    let mut text = header(
        "every match of every pattern of the world of replacements on every string from every start, and the strings with every match replaced",
        &world(REPLACEMENT_ALPHABET, EVERY_LENGTH),
    );
    for pattern in replacement_world() {
        let Some(groups) = recognize(&pattern, false) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        text.push_str("match\t");
        text.push_str(&escape(&pattern));
        for answer in every_answers(client, &pattern, groups, &cases, Asked::PLAIN)? {
            text.push('\t');
            text.push_str(&answer);
        }
        text.push('\n');
        for replacement in hand::EVERY {
            for start in EVERY_STARTS {
                write!(
                    text,
                    "replace\t{}\t{}\t{start}",
                    escape(&pattern),
                    escape(replacement)
                )?;
                let from: Vec<(String, i32)> = strings
                    .iter()
                    .map(|string| (string.clone(), start))
                    .collect();
                for string in replaced_every(client, &pattern, replacement, &from, Asked::PLAIN)? {
                    text.push('\t');
                    text.push_str(&escape(&string));
                }
                text.push('\n');
            }
        }
    }
    Ok(text)
}

/// `constraints.txt`: for each pattern of the world of constraints, asked
/// under the database's collation, `C`, a line `match`, the pattern, then
/// the match and the groups on each string of the world, in the order of
/// [`strings`]; a line `every`, the pattern, then every match of each
/// string from the first character and from the second, the starts of a
/// string side by side; and a line `replace`, the pattern, then the string
/// `regexp_replace` returns for each with every match from the first
/// character replaced by `[\&]`; joined by tabs.
fn constraints_file(client: &mut Client) -> Result<String> {
    let strings = strings(CONSTRAINT_ALPHABET, CONSTRAINT_LENGTH);
    let cases: Vec<(String, i32)> = strings
        .iter()
        .flat_map(|string| EVERY_STARTS.map(|start| (string.clone(), start)))
        .collect();
    let from: Vec<(String, i32)> = strings.iter().map(|s| (s.clone(), 1)).collect();
    let mut text = header(
        "the match, every match from two starts and the strings with every match replaced, of every pattern of the world of constraints on every string",
        &world(CONSTRAINT_ALPHABET, CONSTRAINT_LENGTH),
    );
    for pattern in constraints_world() {
        let Some(groups) = recognize(&pattern, true) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        let lines = [
            (
                "match",
                answers(client, &pattern, groups, &strings, Asked::PLAIN)?,
            ),
            (
                "every",
                every_answers(client, &pattern, groups, &cases, Asked::PLAIN)?,
            ),
            (
                "replace",
                replaced_every(client, &pattern, r"[\&]", &from, Asked::PLAIN)?
                    .iter()
                    .map(|string| escape(string))
                    .collect(),
            ),
        ];
        for (kind, fields) in lines {
            write!(text, "{kind}\t{}", escape(&pattern))?;
            for field in fields {
                text.push('\t');
                text.push_str(&field);
            }
            text.push('\n');
        }
    }
    Ok(text)
}

/// `hand.txt`: the list written by hand. A line `refuse`, then a pattern
/// that must be refused; a line `match`, then a pattern, a string and the
/// answer; a line `replace`, then a pattern, a string, a replacement and
/// the replaced string; a line `test`, then a pattern taken only without
/// its groups, a string and the bounds of the match, asked as for
/// `tests.txt`; a line `every`, then a pattern of the forms with the
/// classes of `C`, of [`hand::every`] or [`hand::every_bound`], a string,
/// a start and every match, as `every-match.txt` writes them; a line
/// `replace-every`, then such a pattern, a string, a start, a replacement
/// of [`hand::EVERY`] or [`hand::EVERY_MORE`], or of [`hand::EVERY_BOUND`]
/// for a bound, and the string with every match from the start replaced.
/// Then, under each
/// collation of [`hand::COLLATIONS`], without regard to case: a line
/// `cases` for each row of the cases derived among the characters of the
/// list without regard to case and of ASCII, the collation and the row as
/// [`case_rows`] writes it; a line `match-i`, then the collation, a
/// pattern, a string and the answer with the flag `i`; a line
/// `replace-i`, then the collation, a pattern, a string, a replacement
/// and the string with every match replaced, as with the flags `gi`; and
/// a line `refuse-i`, then the collation, the pattern the crate refuses,
/// a string and PostgreSQL's answer, kept for the change that takes it.
/// Then, under each collation of [`CLASS_COLLATIONS`], with its classes:
/// a line `cases-c` for each row of the cases, and a line `classes` for
/// each range of the nine classes, derived among the characters of the
/// list with classes and of ASCII, the collation and the row or the range
/// as [`case_rows`] and [`classes::rows`] write them; a line `match-c`,
/// then the collation, a pattern, a string and the answer, or `match-ci`
/// for one asked with the flag `i`, compiled without regard to case by
/// the rows of `cases-c`; a line `replace-c` or `replace-ci`, then
/// the collation, a pattern, a string, a replacement and the string with
/// every match replaced, as with the flag `g`; and a line `refuse-c`,
/// then the collation and a pattern the crate refuses with its classes.
/// Under `C` alone, the lines `match-c`, `match-ci`, `replace-c` and
/// `replace-ci` of [`hand::bounds`] too.
fn hand_file(client: &mut Client) -> Result<String> {
    let mut text = header("the list written by hand", &[]);
    for pattern in hand::REFUSED {
        writeln!(text, "refuse\t{}", escape(pattern))?;
    }
    for (pattern, strings) in hand::taken() {
        let Some(groups) = recognize(pattern, false) else {
            bail!("{pattern:?} of the list is not of the forms");
        };
        let answers = answers(client, pattern, groups, &strings, Asked::PLAIN)?;
        for (string, answer) in strings.iter().zip(&answers) {
            writeln!(
                text,
                "match\t{}\t{}\t{answer}",
                escape(pattern),
                escape(string)
            )?;
        }
        for replacement in hand::REPLACEMENTS {
            let replaced = replaced(client, pattern, replacement, &strings)?;
            for (string, result) in strings.iter().zip(&replaced) {
                writeln!(
                    text,
                    "replace\t{}\t{}\t{}\t{}",
                    escape(pattern),
                    escape(string),
                    escape(replacement),
                    escape(result)
                )?;
            }
        }
    }
    for (pattern, strings) in hand::tested() {
        if !recognize_without_groups(&pattern, false) {
            bail!("{pattern:?} of the list is not of the forms of a test");
        }
        let answers = answers(client, &pattern, 0, &strings, Asked::PLAIN)?;
        for (string, answer) in strings.iter().zip(&answers) {
            writeln!(
                text,
                "test\t{}\t{}\t{answer}",
                escape(&pattern),
                escape(string)
            )?;
        }
    }
    let every = hand::every().into_iter().map(|every| (every, &[][..]));
    let bound = hand::every_bound()
        .into_iter()
        .map(|every| (every, hand::EVERY_BOUND));
    for ((pattern, cases), more) in every.chain(bound) {
        let Some(groups) = recognize(pattern, true) else {
            bail!("{pattern:?} of the list is not of the forms with classes");
        };
        let answers = every_answers(client, pattern, groups, &cases, Asked::PLAIN)?;
        for ((string, start), answer) in cases.iter().zip(&answers) {
            writeln!(
                text,
                "every\t{}\t{}\t{start}\t{answer}",
                escape(pattern),
                escape(string)
            )?;
        }
        for replacement in hand::EVERY.iter().chain(hand::EVERY_MORE).chain(more) {
            let replaced = replaced_every(client, pattern, replacement, &cases, Asked::PLAIN)?;
            for ((string, start), result) in cases.iter().zip(&replaced) {
                writeln!(
                    text,
                    "replace-every\t{}\t{}\t{start}\t{}\t{}",
                    escape(pattern),
                    escape(string),
                    escape(replacement),
                    escape(result)
                )?;
            }
        }
    }
    let list = hand::case_insensitive();
    let (refused, refused_strings) = hand::CASE_REFUSED;
    let refused_strings: Vec<String> = refused_strings.iter().map(|&s| s.into()).collect();
    let characters: BTreeSet<char> = list
        .iter()
        .flat_map(|(pattern, strings)| {
            pattern
                .chars()
                .chain(strings.iter().flat_map(|s| s.chars()))
        })
        .chain(refused.chars())
        .chain(refused_strings.iter().flat_map(|s| s.chars()))
        .collect();
    for collation in hand::COLLATIONS {
        let rows = derived_cases(client, collation, &characters)?;
        for row in case_rows(&rows) {
            writeln!(text, "cases\t{collation}\t{row}")?;
        }
        let asked = Asked {
            collation,
            case_insensitive: true,
        };
        for (pattern, strings) in &list {
            let Some(groups) = recognize(pattern, false) else {
                bail!("{pattern:?} of the list is not of the forms");
            };
            let answers = answers(client, pattern, groups, strings, asked)?;
            for (string, answer) in strings.iter().zip(&answers) {
                writeln!(
                    text,
                    "match-i\t{collation}\t{}\t{}\t{answer}",
                    escape(pattern),
                    escape(string)
                )?;
            }
            let from: Vec<(String, i32)> = strings.iter().map(|s| (s.clone(), 1)).collect();
            for replacement in hand::EVERY {
                let replaced = replaced_every(client, pattern, replacement, &from, asked)?;
                for (string, result) in strings.iter().zip(&replaced) {
                    writeln!(
                        text,
                        "replace-i\t{collation}\t{}\t{}\t{}\t{}",
                        escape(pattern),
                        escape(string),
                        escape(replacement),
                        escape(result)
                    )?;
                }
            }
        }
        let answers = answers(client, refused, 0, &refused_strings, asked)?;
        for (string, answer) in refused_strings.iter().zip(&answers) {
            writeln!(
                text,
                "refuse-i\t{collation}\t{}\t{}\t{answer}",
                escape(refused),
                escape(string)
            )?;
        }
    }
    let list = hand::with_classes();
    let characters: BTreeSet<char> = list
        .iter()
        .flat_map(|(pattern, strings, _)| {
            pattern
                .chars()
                .chain(strings.iter().flat_map(|s| s.chars()))
        })
        .collect();
    for (collation, _) in CLASS_COLLATIONS {
        for row in case_rows(&derived_cases(client, collation, &characters)?) {
            writeln!(text, "cases-c\t{collation}\t{row}")?;
        }
        for row in classes::rows(&classes::derived(client, collation, &characters)?) {
            writeln!(text, "classes\t{collation}\t{row}")?;
        }
        // The bounds of a word with the classes of `C`, and past ASCII with
        // those of the others.
        let bounds = if collation == CLASS_COLLATIONS[0].0 {
            hand::bounds()
        } else {
            hand::bounds_past_ascii()
        };
        for (pattern, strings, case_insensitive) in list.iter().chain(&bounds) {
            let Some(groups) = recognize(pattern, true) else {
                bail!("{pattern:?} of the list is not of the forms with classes");
            };
            let asked = Asked {
                collation,
                case_insensitive: *case_insensitive,
            };
            let kind = if *case_insensitive { "ci" } else { "c" };
            let answers = answers(client, pattern, groups, strings, asked)?;
            for (string, answer) in strings.iter().zip(&answers) {
                writeln!(
                    text,
                    "match-{kind}\t{collation}\t{}\t{}\t{answer}",
                    escape(pattern),
                    escape(string)
                )?;
            }
            let from: Vec<(String, i32)> = strings.iter().map(|s| (s.clone(), 1)).collect();
            for replacement in hand::CLASS_REPLACEMENTS {
                let replaced = replaced_every(client, pattern, replacement, &from, asked)?;
                for (string, result) in strings.iter().zip(&replaced) {
                    writeln!(
                        text,
                        "replace-{kind}\t{collation}\t{}\t{}\t{}\t{}",
                        escape(pattern),
                        escape(string),
                        escape(replacement),
                        escape(result)
                    )?;
                }
            }
        }
        for pattern in hand::CLASSES_REFUSED {
            writeln!(text, "refuse-c\t{collation}\t{}", escape(pattern))?;
        }
    }
    Ok(text)
}

/// The cases of `characters` and of ASCII but U+0000 under `collation`,
/// as PostgreSQL's compiler folds a pattern with the flag `i`, derived by
/// the quoted probe: `regexp_like(d COLLATE x, c, 'iq')` asks whether the
/// character `d` lies in the cases of the pattern of the one character
/// `c`, read as a literal, for each pair of them. Rows of a character,
/// its lower and its upper case, ascending, as `pg_regex::Cases` takes
/// them, each made by [`case_row`] from the characters found.
pub fn derived_cases(
    client: &mut Client,
    collation: &str,
    characters: &BTreeSet<char>,
) -> Result<Vec<(char, char, char)>> {
    let asked: BTreeSet<char> = ('\u{1}'..='\u{7f}')
        .chain(characters.iter().copied().filter(|&c| c != '\0'))
        .collect();
    if asked.contains(&NO_CASE) {
        bail!("the character {NO_CASE:?} of no case is among those compared");
    }
    let texts: Vec<String> = asked.iter().map(char::to_string).collect();
    let query = format!(
        "SELECT c, array_agg(d) FILTER (WHERE regexp_like(d COLLATE {}, c, 'iq')) \
         FROM unnest($1::text[]) AS a(c), unnest($1::text[]) AS b(d) GROUP BY c",
        identifier(collation)
    );
    let mut rows = Vec::with_capacity(texts.len());
    for row in client.query(&query, &[&texts])? {
        let c: String = row.get(0);
        let found: Option<Vec<String>> = row.get(1);
        let found: Vec<char> = found
            .unwrap_or_default()
            .iter()
            .flat_map(|d| d.chars())
            .collect();
        let Some(c) = c.chars().next() else {
            bail!("an empty character");
        };
        let Some(row) = case_row(c, found.clone()) else {
            bail!("{c:?} under {collation}: more than two cases {found:?}");
        };
        rows.push(row);
    }
    rows.sort_unstable();
    Ok(rows)
}

/// The row of `c` from the characters the probe found in its cases: two,
/// the lower case the one that is lower case in Unicode, as the crate
/// reads them as one set; one, that one twice; none, [`NO_CASE`] twice.
/// None for more than two, which PostgreSQL's `allcases` never gives.
pub fn case_row(c: char, mut found: Vec<char>) -> Option<(char, char, char)> {
    found.sort_unstable_by_key(|&d| (!d.is_lowercase(), d));
    match found[..] {
        [] => Some((c, NO_CASE, NO_CASE)),
        [one] => Some((c, one, one)),
        [lower, upper] => Some((c, lower, upper)),
        _ => None,
    }
}

/// The rows of `rows` as the corpus writes them: the character, its lower
/// and its upper case as code points in hex, joined by tabs, so that no
/// character of control is written as it is.
pub fn case_rows(rows: &[(char, char, char)]) -> Vec<String> {
    rows.iter()
        .map(|&(c, lower, upper)| {
            format!(
                "{:04X}\t{:04X}\t{:04X}",
                u32::from(c),
                u32::from(lower),
                u32::from(upper)
            )
        })
        .collect()
}

/// The strings of a world of case: the empty string, each of
/// [`CASE_LETTERS`], and every pair of [`CASE_PAIRED`].
pub fn case_strings() -> Vec<String> {
    let mut all = vec![String::new()];
    all.extend(CASE_LETTERS.iter().map(|&letter| letter.to_string()));
    for first in CASE_PAIRED {
        all.extend(CASE_PAIRED.iter().map(|second| format!("{first}{second}")));
    }
    all
}

/// The characters of the patterns and the strings of a world of case.
pub fn case_characters() -> BTreeSet<char> {
    case_world()
        .iter()
        .chain(&case_strings())
        .flat_map(|text| text.chars())
        .collect()
}

/// A file of a world of case under `collation`: a line `collation`; a
/// line `strings`, the strings of the world joined by tabs; a line
/// `cases` for each row of the cases derived among the characters of the
/// world and of ASCII, as [`case_rows`] writes it; then, for each pattern
/// of the world, a line `match`, the pattern and the answer with the flag
/// `i` on each string, and a line `replace`, the pattern and the string
/// `regexp_replace` returns for each string with the flags `gi` and the
/// replacement `[\&]`.
fn case_file(client: &mut Client, collation: &str) -> Result<String> {
    let strings = case_strings();
    let patterns = case_world();
    let rows = derived_cases(client, collation, &case_characters())?;
    let mut text = header(
        &format!("the world of case under the collation {collation}"),
        &[
            format!("collation\t{collation}"),
            format!(
                "strings\t{}",
                strings
                    .iter()
                    .map(|s| escape(s))
                    .collect::<Vec<_>>()
                    .join("\t")
            ),
        ],
    );
    for row in case_rows(&rows) {
        writeln!(text, "cases\t{row}")?;
    }
    let asked = Asked {
        collation,
        case_insensitive: true,
    };
    let from: Vec<(String, i32)> = strings.iter().map(|s| (s.clone(), 1)).collect();
    for pattern in patterns {
        let Some(groups) = recognize(&pattern, false) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        text.push_str("match\t");
        text.push_str(&escape(&pattern));
        for answer in answers(client, &pattern, groups, &strings, asked)? {
            text.push('\t');
            text.push_str(&answer);
        }
        text.push_str("\nreplace\t");
        text.push_str(&escape(&pattern));
        for string in replaced_every(client, &pattern, r"[\&]", &from, asked)? {
            text.push('\t');
            text.push_str(&escape(&string));
        }
        text.push('\n');
    }
    Ok(text)
}

/// The strings of a world of classes: the empty string, each of
/// [`CLASS_CHARACTERS`], and every pair of [`CLASS_PAIRED`].
pub fn class_strings() -> Vec<String> {
    let mut all = vec![String::new()];
    all.extend(CLASS_CHARACTERS.iter().map(|&c| c.to_string()));
    for first in CLASS_PAIRED {
        all.extend(CLASS_PAIRED.iter().map(|second| format!("{first}{second}")));
    }
    all
}

/// The characters of the patterns and the strings of a world of classes.
pub fn class_characters() -> BTreeSet<char> {
    class_world()
        .iter()
        .chain(&class_strings())
        .flat_map(|text| text.chars())
        .collect()
}

/// A file of a world of classes under `collation`: a line `collation`; a
/// line `strings`, the strings of the world joined by tabs; a line
/// `cases` for each row of the cases derived among the characters of the
/// world and of ASCII, as [`case_rows`] writes it; a line `class` for each
/// range of the nine classes derived among them, as [`classes::rows`]
/// writes it; then, for each pattern of the world, a line `match`, the
/// pattern and the answer on each string, and a line `replace`, the
/// pattern and the string `regexp_replace` returns for each with the flag
/// `g` and the replacement `[\&]`; and the two again as `match-i` and
/// `replace-i`, with the flag `i` too.
fn class_file(client: &mut Client, collation: &str) -> Result<String> {
    let strings = class_strings();
    let characters = class_characters();
    let rows = derived_cases(client, collation, &characters)?;
    let classes = classes::derived(client, collation, &characters)?;
    let mut text = header(
        &format!("the world of classes under the collation {collation}"),
        &[
            format!("collation\t{collation}"),
            format!(
                "strings\t{}",
                strings
                    .iter()
                    .map(|s| escape(s))
                    .collect::<Vec<_>>()
                    .join("\t")
            ),
        ],
    );
    for row in case_rows(&rows) {
        writeln!(text, "cases\t{row}")?;
    }
    for row in classes::rows(&classes) {
        writeln!(text, "class\t{row}")?;
    }
    let from: Vec<(String, i32)> = strings.iter().map(|s| (s.clone(), 1)).collect();
    for pattern in class_world() {
        let Some(groups) = recognize(&pattern, true) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        for (suffix, case_insensitive) in [("", false), ("-i", true)] {
            let asked = Asked {
                collation,
                case_insensitive,
            };
            write!(text, "match{suffix}\t{}", escape(&pattern))?;
            for answer in answers(client, &pattern, groups, &strings, asked)? {
                text.push('\t');
                text.push_str(&answer);
            }
            write!(text, "\nreplace{suffix}\t{}", escape(&pattern))?;
            for string in replaced_every(client, &pattern, CLASS_REPLACEMENT, &from, asked)? {
                text.push('\t');
                text.push_str(&escape(&string));
            }
            text.push('\n');
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strings of a world of classes hold no U+0000, which the crate's
    /// answers leave out, and no character of no case.
    #[test]
    fn the_strings_of_a_world_of_classes() {
        let strings = class_strings();
        assert_eq!(strings.len(), 1 + 20 + 36);
        assert!(
            strings
                .iter()
                .all(|s| !s.contains('\0') && !s.contains(NO_CASE))
        );
        assert!(strings.contains(&"\u{85}".to_string()) && strings.contains(&"٣中".to_string()));
    }

    #[test]
    fn a_row_from_the_cases_found() {
        assert_eq!(case_row('a', vec!['A', 'a']), Some(('a', 'a', 'A')));
        assert_eq!(case_row('ǅ', vec!['Ǆ', 'ǆ']), Some(('ǅ', 'ǆ', 'Ǆ')));
        assert_eq!(case_row('.', vec!['.']), Some(('.', '.', '.')));
        assert_eq!(case_row('ǅ', vec![]), Some(('ǅ', NO_CASE, NO_CASE)));
        assert_eq!(case_row('a', vec!['a', 'A', 'b']), None);
        assert_eq!(
            case_rows(&[('\t', '\t', '\t'), ('ſ', 'ſ', 'S')]),
            ["0009\t0009\t0009", "017F\t017F\t0053"]
        );
    }

    #[test]
    fn the_strings_of_a_world_of_case() {
        let strings = case_strings();
        assert_eq!(strings.len(), 52);
        assert!(strings.iter().all(|s| !s.contains(NO_CASE)));
    }
}
