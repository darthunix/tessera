//! The cases of a collation for counts with no server: the lower and
//! the upper case of the characters of given patterns and of ASCII, made
//! by a running server and written to a file that `count --cases` reads.
//!
//! The corpus and the live comparison derive a character's cases among
//! the characters they compare, which suffices for those strings alone.
//! A count reads strings no server sees, so its table must be complete:
//! for each character `c` the probe of the corpus, `regexp_like(d COLLATE
//! x, c, 'iq')`, asks the candidates `c`, the characters of `lower(c)`,
//! `upper(c)` and `initcap(c)` under the collation, and the 127 of ASCII.
//! The collation's engine maps one character by mappings that lie among
//! them under `C`, `POSIX` and `ucs_basic`, the builtin provider, ICU's
//! root and libc, so these alone are taken: a collation of ICU but the
//! root may tailor its full mappings so that they leave the simple one
//! out, as Lithuanian's.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use pg_regex::Cases;
use postgres::Client;

use crate::corpus::{case_characters, case_row, case_rows, derived_cases, identifier};
use crate::hand::COLLATIONS;

/// A row of a table: a character, its lower and its upper case.
pub type Row = (char, char, char);

/// The locale of `collation` where it is a collation of ICU but the
/// root, which [`table`] refuses: by its own provider, or for `default`
/// by the provider of the database's default collation.
pub fn tailored(client: &mut Client, collation: &str) -> Result<Option<String>> {
    let Some(found) = client.query_opt(
        "SELECT collprovider::text, colllocale FROM pg_collation WHERE oid = to_regcollation($1)",
        &[&identifier(collation)],
    )?
    else {
        bail!("no collation {collation:?}");
    };
    let (mut provider, mut locale): (String, Option<String>) = (found.get(0), found.get(1));
    if provider == "d" {
        let database = client.query_one(
            "SELECT datlocprovider::text, datlocale FROM pg_database WHERE datname = current_database()",
            &[],
        )?;
        (provider, locale) = (database.get(0), database.get(1));
    }
    Ok((provider == "i" && locale.as_deref() != Some("und")).then(|| locale.unwrap_or_default()))
}

/// The cases of `characters` and of ASCII but U+0000 under `collation`,
/// each found by the probe among its candidates, ascending: an error
/// under a collation of ICU but the root, [`tailored`], and for a
/// character the probe finds no case of among its candidates, or more
/// than two. A character one of whose two cases lies outside its
/// candidates is written with the one found as both, an error no cheap
/// check sees: the collations taken, whose mappings of one character lie
/// among the candidates, are the guard, and are not widened lightly.
pub fn table(
    client: &mut Client,
    collation: &str,
    characters: &BTreeSet<char>,
) -> Result<Vec<Row>> {
    if let Some(locale) = tailored(client, collation)? {
        bail!(
            "{collation} is a collation of ICU but the root, {locale:?}, whose full mappings may leave the simple one out"
        );
    }
    let x = identifier(collation);
    let ascii = || '\u{1}'..='\u{7f}';
    let asked: Vec<String> = ascii()
        .chain(characters.iter().copied().filter(|&c| c != '\0'))
        .collect::<BTreeSet<char>>()
        .iter()
        .map(char::to_string)
        .collect();
    let mapped = client.query(
        &format!(
            "SELECT lower(c COLLATE {x}) || upper(c COLLATE {x}) || initcap(c COLLATE {x}) \
             FROM unnest($1::text[]) WITH ORDINALITY AS t(c, i) ORDER BY i"
        ),
        &[&asked],
    )?;
    let (mut probed, mut candidates) = (Vec::new(), Vec::new());
    for (c, row) in asked.iter().zip(&mapped) {
        let mapping: String = row.get(0);
        let each: BTreeSet<char> = c.chars().chain(mapping.chars()).chain(ascii()).collect();
        for d in each {
            probed.push(c.as_str());
            candidates.push(d.to_string());
        }
    }
    let matched = client.query(
        &format!(
            "SELECT regexp_like(d COLLATE {x}, c, 'iq') \
             FROM unnest($1::text[], $2::text[]) WITH ORDINALITY AS t(c, d, i) ORDER BY i"
        ),
        &[&probed, &candidates],
    )?;
    let mut rows = Vec::with_capacity(asked.len());
    let mut at = 0;
    for c in &asked {
        let mut found = Vec::new();
        while probed.get(at) == Some(&c.as_str()) {
            if matched[at].get::<_, bool>(0) {
                found.extend(candidates[at].chars());
            }
            at += 1;
        }
        let Some(character) = c.chars().next() else {
            bail!("an empty character");
        };
        if found.is_empty() {
            bail!("{character:?} under {collation}: no case among its candidates");
        }
        let Some(row) = case_row(character, found.clone()) else {
            bail!("{character:?} under {collation}: more than two cases {found:?}");
        };
        rows.push(row);
    }
    Ok(rows)
}

/// Writes to `out` the table of the cases of the characters of
/// `patterns` and of ASCII under `collation`: a line `collation`, then a
/// line for each row, its three characters as code points in hex. A
/// collation whose name would break its line is refused.
pub fn write(client: &mut Client, collation: &str, patterns: &[String], out: &Path) -> Result<()> {
    if collation.contains(['\n', '\r']) {
        bail!("the name of the collation {collation:?} holds the end of a line");
    }
    let characters = patterns
        .iter()
        .flat_map(|pattern| pattern.chars())
        .collect();
    let rows = table(client, collation, &characters)?;
    let mut text = format!(
        "# The cases of the characters of the patterns and of ASCII under a collation, for count --cases.\n\
         # Written by tools/pg-regex-check (cargo pg-regex-check cases).\n\
         collation\t{collation}\n"
    );
    for row in case_rows(&rows) {
        text.push_str(&row);
        text.push('\n');
    }
    fs::write(out, text).with_context(|| format!("{}", out.display()))?;
    println!(
        "{} rows of the cases under {collation} written to {}",
        rows.len(),
        out.display()
    );
    Ok(())
}

/// The collation and the rows of a file [`write`] wrote, its comments and
/// blank lines passed over: an error for another line, for a second line
/// `collation` or none, and for rows that [`cases`] refuses.
pub fn read(path: &Path) -> Result<(String, Vec<Row>)> {
    let text = fs::read_to_string(path).with_context(|| format!("{}", path.display()))?;
    let (mut collation, mut rows) = (None, Vec::new());
    for (at, line) in text.lines().enumerate() {
        let place = || format!("line {} of {}", at + 1, path.display());
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("collation\t") {
            if collation.replace(name.to_string()).is_some() {
                bail!("{}: a second collation", place());
            }
            continue;
        }
        let character = |field: &str| {
            u32::from_str_radix(field, 16)
                .ok()
                .and_then(char::from_u32)
                .with_context(|| format!("{}: {field:?} is not a character", place()))
        };
        let [c, lower, upper] = line.split('\t').collect::<Vec<_>>()[..] else {
            bail!("{}: not a row of three characters", place());
        };
        rows.push((character(c)?, character(lower)?, character(upper)?));
    }
    let Some(collation) = collation else {
        bail!("{} names no collation", path.display());
    };
    cases(&rows).with_context(|| format!("{}", path.display()))?;
    Ok((collation, rows))
}

/// The rows as `Cases`, or an error where they do not ascend strictly by
/// their character: the one check of a table's order, which [`read`]
/// makes and `count` relies on.
pub fn cases(rows: &[Row]) -> Result<Cases<'_>> {
    Cases::new(rows).context("the rows do not ascend by their character")
}

/// The regression of the table, which `compare` runs before its draws:
/// under ICU's root and `pg_unicode_fast`, whose `upper` of `ᾳ` is `ΑΙ`
/// by Unicode's full mappings, the row of `ᾳ` is `ᾳ` and `ᾼ`, which only
/// `initcap` brings among its candidates, as a probe of `ᾳ`, `ᾼ`, `Α` and
/// `Ι` finds; and under the collations of the corpus the table for the
/// characters of the worlds of case is the cases the corpus derives
/// among them; and a collation of ICU but the root is refused, `default`
/// too where `lithuanian`, a client of a database whose default is ICU's
/// `lt`, asks, but not the root nor the default of `client`'s database.
pub fn regression(client: &mut Client, lithuanian: &mut Client) -> Result<()> {
    let none = BTreeSet::new();
    for (collation, locale) in [
        ("en-US-x-icu", Some("en-US")),
        ("und-x-icu", None),
        ("default", None),
    ] {
        if tailored(client, collation)?.as_deref() != locale {
            bail!("{collation} is not taken as a collation of ICU {locale:?}");
        }
    }
    if tailored(lithuanian, "default")?.as_deref() != Some("lt")
        || table(lithuanian, "default", &none).is_ok()
    {
        bail!("the default collation of ICU's lt is not refused");
    }
    let alpha = BTreeSet::from(['ᾳ']);
    let probed = BTreeSet::from(['ᾳ', 'ᾼ', 'Α', 'Ι']);
    let of_alpha = |rows: &[Row]| rows.iter().find(|row| row.0 == 'ᾳ').copied();
    for collation in ["und-x-icu", "pg_unicode_fast"] {
        let made = of_alpha(&table(client, collation, &alpha)?);
        let found = of_alpha(&derived_cases(client, collation, &probed)?);
        if made != Some(('ᾳ', 'ᾳ', 'ᾼ')) || made != found {
            bail!("the cases of ᾳ under {collation}: the table {made:?}, the probe {found:?}");
        }
    }
    let characters = case_characters();
    for collation in COLLATIONS {
        let made = table(client, collation, &characters)?;
        let derived = derived_cases(client, collation, &characters)?;
        if let Some((made, derived)) = made.iter().zip(&derived).find(|(a, b)| a != b) {
            bail!("the cases under {collation}: the table {made:?}, the corpus {derived:?}");
        }
        if made.len() != derived.len() {
            bail!("the cases under {collation}: rows of other characters");
        }
    }
    println!(
        "the table of cases: ᾳ under und-x-icu and pg_unicode_fast, and the worlds of case under {}, as the core's probe; ICU but the root refused, a default of lt among them",
        COLLATIONS.join(", ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file as `write` writes it reads back, a blank line passed over;
    /// rows out of order, or a character twice, a row of two fields, a
    /// field not a character or not in hex, a second collation, and a file
    /// without its collation are refused.
    #[test]
    fn a_file_of_cases_read_and_refused() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, text: &str| {
            let path = dir.path().join(name);
            fs::write(&path, text).unwrap();
            read(&path)
        };
        let rows = [('S', 's', 'S'), ('s', 's', 'S'), ('ſ', 'ſ', 'S')];
        let mut text = "# a comment\ncollation\tpg_c_utf8\n\n".to_string();
        for row in case_rows(&rows) {
            text.push_str(&row);
            text.push('\n');
        }
        assert_eq!(
            read("good.txt", &text).unwrap(),
            ("pg_c_utf8".to_string(), rows.to_vec())
        );
        let header = "collation\tC\n";
        for (name, body) in [
            ("order.txt", "0073\t0073\t0053\n0053\t0073\t0053\n"),
            ("twice.txt", "0053\t0073\t0053\n0053\t0073\t0053\n"),
            ("short.txt", "0053\t0073\n"),
            ("surrogate.txt", "D800\tD800\tD800\n"),
            ("hex.txt", "00G1\t0073\t0053\n"),
            ("second.txt", "0053\t0073\t0053\ncollation\tC\n"),
        ] {
            assert!(read(name, &format!("{header}{body}")).is_err(), "{name}");
        }
        assert!(read("nameless.txt", "0053\t0073\t0053\n").is_err());
    }
}
