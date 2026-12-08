//! The classes of a collation for tests and counts with no server: the
//! characters of each of the nine classes whose characters PostgreSQL
//! takes from the collation, made by a running server and written to a
//! file.
//!
//! Each class is the core's whole class, asked in one query: the
//! characters that `regexp_replace` with `g` keeps of a string of every
//! Unicode scalar value but U+0000, in order, by `[^[:name:]]+` replaced
//! by nothing. So the core's engine tests each character as it does at
//! match time, by the collation of the call, the characters past those
//! it caches among them.
//!
//! The corpus and the live comparison need only the characters they ask
//! about, and derive the classes among them, [`derived`], by the probe of
//! one character a class.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use pg_regex::{Class, Classes};
use postgres::Client;

use crate::corpus::identifier;

/// The nine classes whose characters PostgreSQL takes from the
/// collation, by their names in a bracket expression.
pub const CLASSES: [&str; 9] = [
    "alnum", "alpha", "digit", "graph", "lower", "print", "punct", "space", "upper",
];

/// A class by its name in a bracket expression, and its characters as
/// ranges, ascending and apart.
pub type NamedClass<'a> = (&'a str, Vec<(char, char)>);

/// The classes of `pg_regex` of the names of [`CLASSES`], in their order.
const KINDS: [Class; 9] = [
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

/// The classes of `classes`, each a name of [`CLASSES`] and its ranges,
/// given to the crate: an error for another name, or ranges out of order.
pub fn given<'a>(classes: &'a [NamedClass<'_>]) -> Result<Classes<'a>> {
    classes
        .iter()
        .try_fold(Classes::new(), |given, (name, ranges)| {
            let Some(at) = CLASSES.iter().position(|known| known == name) else {
                bail!("no class {name:?}");
            };
            given
                .with(KINDS[at], ranges)
                .with_context(|| format!("the class {name} out of order"))
        })
}

/// The characters of `kept`, which ascend strictly, as ranges of
/// consecutive code points, ascending and apart: an error where they do
/// not ascend.
pub fn ranges(kept: &str) -> Result<Vec<(char, char)>> {
    let mut ranges: Vec<(char, char)> = Vec::new();
    for c in kept.chars() {
        match ranges.last_mut() {
            Some((_, last)) if c <= *last => bail!("{c:?} after {last:?}: not ascending"),
            Some((_, last)) if u32::from(c) == u32::from(*last) + 1 => *last = c,
            _ => ranges.push((c, c)),
        }
    }
    Ok(ranges)
}

/// The nine classes under `collation` among `characters` and those of
/// ASCII but U+0000, each as ranges, in the order of [`CLASSES`], derived
/// by the probe `regexp_like(d COLLATE x, '[[:name:]]')`: whether the
/// one character `d` lies in the class `name` under the collation `x`,
/// so that a match is `d` in the core's class. The ranges join only code
/// points that follow one another among the characters asked: a
/// character outside them lies in none, which changes no answer, as no
/// string compared holds it.
pub fn derived(
    client: &mut Client,
    collation: &str,
    characters: &BTreeSet<char>,
) -> Result<Vec<NamedClass<'static>>> {
    // Ascending, as `ranges` reads them.
    let asked: Vec<String> = ('\u{1}'..='\u{7f}')
        .chain(characters.iter().copied().filter(|&c| c != '\0'))
        .collect::<BTreeSet<char>>()
        .iter()
        .map(char::to_string)
        .collect();
    let names: &[&str] = &CLASSES;
    let rows = client.query(
        &format!(
            "SELECT array_agg(d ORDER BY i) FILTER (WHERE regexp_like(d COLLATE {}, '[[:' || n || ':]]')) \
             FROM unnest($1::text[]) WITH ORDINALITY AS c(n, k), unnest($2::text[]) WITH ORDINALITY AS t(d, i) \
             GROUP BY k ORDER BY k",
            identifier(collation)
        ),
        &[&names, &asked],
    )?;
    if rows.len() != CLASSES.len() {
        bail!("{} classes under {collation}", rows.len());
    }
    CLASSES
        .iter()
        .zip(rows)
        .map(|(&name, row)| {
            let kept: Option<Vec<String>> = row.get(0);
            let ranges = ranges(&kept.unwrap_or_default().concat())
                .with_context(|| format!("the class {name} under {collation}"))?;
            Ok((name, ranges))
        })
        .collect()
}

/// The lines of `classes`, a line a range: a class's name and the first
/// and the last character of the range, as code points in hex of at least
/// four digits, joined by tabs; the classes in the order given.
pub fn rows(classes: &[NamedClass<'_>]) -> Vec<String> {
    classes
        .iter()
        .flat_map(|(name, ranges)| {
            ranges.iter().map(move |&(first, last)| {
                format!("{name}\t{:04X}\t{:04X}", u32::from(first), u32::from(last))
            })
        })
        .collect()
}

/// The core's whole class `name` under `collation`, as ranges.
pub fn whole_class(client: &mut Client, collation: &str, name: &str) -> Result<Vec<(char, char)>> {
    // A `RangeInclusive<char>` passes over the surrogates.
    let every: String = ('\u{1}'..=char::MAX).collect();
    let kept: String = client
        .query_one(
            &format!(
                "SELECT regexp_replace($1::text COLLATE {}, $2, '', 'g')",
                identifier(collation)
            ),
            &[&every, &format!("[^[:{name}:]]+")],
        )?
        .get(0);
    ranges(&kept).with_context(|| format!("the class {name} under {collation}"))
}

/// The text of a file of classes: lines of comments, `server` the last,
/// a line `collation`, then a line for each range of each class, its name
/// and its first and last characters as code points in hex, the classes
/// in the order given.
pub fn text(collation: &str, server: &str, classes: &[NamedClass<'_>]) -> String {
    let mut text = format!(
        "# The classes of a collation, each the core's whole class, as ranges.\n\
         # Written by tools/pg-regex-check (cargo pg-regex-check classes).\n\
         # {server}\n\
         collation\t{collation}\n"
    );
    for row in rows(classes) {
        text.push_str(&row);
        text.push('\n');
    }
    text
}

/// Writes to `out` the nine classes under `collation`, each asked of the
/// core in one query, and the server's version and its versions of
/// Unicode, which the classes follow. A collation whose name would break
/// its line is refused, and so is an empty class, which a file would not
/// tell from a missing one.
pub fn write(client: &mut Client, collation: &str, out: &Path) -> Result<()> {
    if collation.contains(['\n', '\r']) {
        bail!("the name of the collation {collation:?} holds the end of a line");
    }
    let mut classes = Vec::with_capacity(CLASSES.len());
    for name in CLASSES {
        let ranges = whole_class(client, collation, name)?;
        if ranges.is_empty() {
            bail!("the class {name} under {collation} holds no character");
        }
        println!("{name}: {} ranges", ranges.len());
        classes.push((name, ranges));
    }
    let server: String = client
        .query_one(
            "SELECT format('PostgreSQL %s, Unicode %s, ICU''s Unicode %s', \
             current_setting('server_version'), unicode_version(), \
             coalesce(icu_unicode_version(), 'none'))",
            &[],
        )?
        .get(0);
    fs::write(out, text(collation, &server, &classes))
        .with_context(|| format!("{}", out.display()))?;
    println!("the classes under {collation} written to {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Consecutive code points join, a gap parts them, and characters
    /// that do not ascend strictly are refused.
    #[test]
    fn the_ranges_of_a_class() {
        assert_eq!(ranges("").unwrap(), []);
        assert_eq!(
            ranges("0123ABCa\u{10FFFF}").unwrap(),
            [
                ('0', '3'),
                ('A', 'C'),
                ('a', 'a'),
                ('\u{10FFFF}', '\u{10FFFF}')
            ]
        );
        // U+D7FF and U+E000 lie apart by the surrogates' code points.
        assert_eq!(
            ranges("\u{D7FF}\u{E000}").unwrap(),
            [('\u{D7FF}', '\u{D7FF}'), ('\u{E000}', '\u{E000}')]
        );
        assert!(ranges("ba").is_err());
        assert!(ranges("aa").is_err());
    }

    /// The file holds the server's versions as its last comment, its
    /// collation, then a line a range, in hex of at least four digits.
    #[test]
    fn the_text_of_a_file_of_classes() {
        let classes = [
            ("alnum", vec![('0', '9'), ('A', 'Z')]),
            ("space", vec![('\t', '\r'), ('\u{3000}', '\u{3000}')]),
            ("upper", vec![('\u{1D400}', '\u{1D419}')]),
        ];
        let text = text("pg_c_utf8", "PostgreSQL 19, Unicode 17.0", &classes);
        assert!(text.contains("\n# PostgreSQL 19, Unicode 17.0\ncollation\t"));
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(
            lines,
            [
                "collation\tpg_c_utf8",
                "alnum\t0030\t0039",
                "alnum\t0041\t005A",
                "space\t0009\t000D",
                "space\t3000\t3000",
                "upper\t1D400\t1D419",
            ]
        );
    }
}
