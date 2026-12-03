//! The corpus of PostgreSQL's answers: what a running server says of
//! every pattern and string of the small worlds and of the list written
//! by hand, written into the files the crate's tests read.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use postgres::Client;

use crate::forms::{
    answers_world, recognize, recognize_without_groups, replacement_world, tests_world,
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
/// capture, bounds with a comma, ranges, and the misuses of each.
pub const TOKENS: &[&str] = &[
    "a", "(", "(?:", ")", "|", "*", "?", "{1,}", "{1,2}", "{2,1}", "[a-b]", "[b-a]", "^", "$",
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

/// Defines the session's function of verdicts: the empty string when the
/// pattern compiles as `regexp_replace` without flags compiles it, else
/// the error's text.
pub fn verdicts_function(client: &mut Client) -> Result<()> {
    client.batch_execute(
        "CREATE FUNCTION pg_temp.verdict(p text) RETURNS text LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM regexp_replace('', p, '');
             RETURN '';
         EXCEPTION WHEN invalid_regular_expression THEN
             RETURN SQLERRM;
         END $$",
    )?;
    Ok(())
}

pub fn verdicts(client: &mut Client, patterns: &[String]) -> Result<Vec<Verdict>> {
    let mut all = Vec::with_capacity(patterns.len());
    for chunk in patterns.chunks(CHUNK) {
        let rows = client.query(
            "SELECT pg_temp.verdict(p) FROM unnest($1::text[]) WITH ORDINALITY AS t(p, i) ORDER BY i",
            &[&chunk],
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

/// The answers of `pattern` over `strings`: for each, `-` without a
/// match, else the bounds in bytes of the match and of each group,
/// `start,end` joined by `;`.
pub fn answers(
    client: &mut Client,
    pattern: &str,
    groups: usize,
    strings: &[String],
) -> Result<Vec<String>> {
    let columns: Vec<String> = (0..=groups)
        .flat_map(|group| {
            [0, 1].map(|end| format!("regexp_instr(s, $1, 1, 1, {end}, '', {group})"))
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
/// PostgreSQL counts in characters from 1: `-` without one, else each
/// match as [`answers`] writes one, joined by spaces. The bounds of
/// match `N` and of its groups are asked of `regexp_instr(s, p, start,
/// N, ...)` for each `N` until it gives 0: up to one past the count
/// `regexp_count` gives, which the loop of both finds.
pub fn every_answers(
    client: &mut Client,
    pattern: &str,
    groups: usize,
    cases: &[(String, i32)],
) -> Result<Vec<String>> {
    let columns: Vec<String> = (0..=groups)
        .flat_map(|group| {
            [0, 1].map(|end| format!("regexp_instr(s, $1, st, n, {end}, '', {group})"))
        })
        .collect();
    // The places of every `N` in one array, `N` after `N`.
    let query = format!(
        "SELECT ARRAY(SELECT x FROM generate_series(1, regexp_count(s, $1, st) + 1) AS n, \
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
/// returns for each of `cases`, a string and a start: every match from
/// the character `start` on replaced.
pub fn replaced_every(
    client: &mut Client,
    pattern: &str,
    replacement: &str,
    cases: &[(String, i32)],
) -> Result<Vec<String>> {
    let (strings, starts): (Vec<&str>, Vec<i32>) = cases
        .iter()
        .map(|(string, start)| (string.as_str(), *start))
        .unzip();
    let rows = client.query(
        "SELECT regexp_replace(s, $1, $3, st, 0) FROM unnest($2::text[], $4::int[]) WITH ORDINALITY AS t(s, st, i) ORDER BY i",
        &[&pattern, &strings, &replacement, &starts],
    )?;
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

/// The lines that name a world's tokens and its length.
fn world(tokens: &[&str], length: usize) -> Vec<String> {
    let tokens: Vec<String> = tokens.iter().map(|token| escape(token)).collect();
    vec![
        format!("tokens {}", tokens.join(" ")),
        format!("length {length}"),
    ]
}

/// Writes the files of the corpus into `out`, all of them once every
/// answer is in.
pub fn write(client: &mut Client, out: &Path) -> Result<()> {
    verdicts_function(client)?;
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
        ("hand.txt", hand_file(client)?),
    ];
    fs::create_dir_all(out)?;
    for (name, text) in files {
        fs::write(out.join(name), text).context(name)?;
    }
    Ok(())
}

/// A file of a world of refusals: a letter for each pattern, in the order
/// of [`strings`]: `T`, PostgreSQL compiles it and it is of the forms;
/// `W`, PostgreSQL compiles it and it is of the forms only with its
/// groups read as groups that do not capture; `O`, PostgreSQL compiles
/// it and it is of neither; `S`, PostgreSQL rejects it for its syntax.
/// PostgreSQL reads a pattern's syntax before it drops the groups of a
/// caller that asks for none, so its verdict is one for both readings.
fn refusals(client: &mut Client, tokens: &[&str], length: usize) -> Result<String> {
    let patterns = strings(tokens, length);
    let verdicts = verdicts(client, &patterns)?;
    let mut letters = String::with_capacity(patterns.len());
    for (pattern, verdict) in patterns.iter().zip(&verdicts) {
        let taken = recognize(pattern).is_some();
        let tested = recognize_without_groups(pattern);
        letters.push(match (verdict, taken, tested) {
            (Verdict::Compiles, true, true) => 'T',
            (Verdict::Compiles, false, true) => 'W',
            (Verdict::Compiles, false, false) => 'O',
            (Verdict::Compiles, true, false) => {
                bail!("{pattern:?} is of the forms with its groups and not without them")
            }
            (Verdict::Syntax, false, false) => 'S',
            (Verdict::Syntax, ..) => {
                bail!("{pattern:?} is of the forms, with or without its groups, and PostgreSQL rejects it")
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
        recognize,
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
        |pattern| (recognize(pattern).is_none() && recognize_without_groups(pattern)).then_some(0),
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
        for answer in answers(client, &pattern, groups, &strings)? {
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
        let Some(groups) = recognize(&pattern) else {
            bail!("{pattern:?} of the world is not of its forms");
        };
        text.push_str("match\t");
        text.push_str(&escape(&pattern));
        for answer in every_answers(client, &pattern, groups, &cases)? {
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
                for string in replaced_every(client, &pattern, replacement, &from)? {
                    text.push('\t');
                    text.push_str(&escape(&string));
                }
                text.push('\n');
            }
        }
    }
    Ok(text)
}

/// `hand.txt`: the list written by hand. A line `refuse`, then a pattern
/// that must be refused; a line `match`, then a pattern, a string and the
/// answer; a line `replace`, then a pattern, a string, a replacement and
/// the replaced string; a line `test`, then a pattern taken only without
/// its groups, a string and the bounds of the match, asked as for
/// `tests.txt`; a line `every`, then a pattern, a string, a start and
/// every match, as `every-match.txt` writes them; a line
/// `replace-every`, then a pattern, a string, a start, a replacement and
/// the string with every match from the start replaced.
fn hand_file(client: &mut Client) -> Result<String> {
    let mut text = header("the list written by hand", &[]);
    for pattern in hand::REFUSED {
        writeln!(text, "refuse\t{}", escape(pattern))?;
    }
    for (pattern, strings) in hand::taken() {
        let Some(groups) = recognize(pattern) else {
            bail!("{pattern:?} of the list is not of the forms");
        };
        let answers = answers(client, pattern, groups, &strings)?;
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
        if !recognize_without_groups(&pattern) {
            bail!("{pattern:?} of the list is not of the forms of a test");
        }
        let answers = answers(client, &pattern, 0, &strings)?;
        for (string, answer) in strings.iter().zip(&answers) {
            writeln!(
                text,
                "test\t{}\t{}\t{answer}",
                escape(&pattern),
                escape(string)
            )?;
        }
    }
    for (pattern, cases) in hand::every() {
        let Some(groups) = recognize(pattern) else {
            bail!("{pattern:?} of the list is not of the forms");
        };
        let answers = every_answers(client, pattern, groups, &cases)?;
        for ((string, start), answer) in cases.iter().zip(&answers) {
            writeln!(
                text,
                "every\t{}\t{}\t{start}\t{answer}",
                escape(pattern),
                escape(string)
            )?;
        }
        for replacement in hand::EVERY {
            let replaced = replaced_every(client, pattern, replacement, &cases)?;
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
    Ok(text)
}
