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

/// The ranges of `alnum` among `classes` within ASCII, as the step builds
/// it over U+0001 to U+007F for a bound of a word outside the C character
/// type; none where `alnum` holds no character past ASCII, as under the C
/// character type, where the step gives it whole, or is not among them.
pub fn alnum_over_ascii(classes: &[NamedClass<'_>]) -> Option<Vec<(char, char)>> {
    let (_, alnum) = classes.iter().find(|(name, _)| *name == "alnum")?;
    let past = alnum.last().is_some_and(|&(_, last)| !last.is_ascii());
    past.then(|| {
        alnum
            .iter()
            .filter(|(first, _)| first.is_ascii())
            .map(|&(first, last)| (first, last.min('\x7f')))
            .collect()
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

/// `characters` and those of ASCII, but U+0000: the characters
/// [`derived`] asks about.
fn asked(characters: &BTreeSet<char>) -> BTreeSet<char> {
    ('\u{1}'..='\u{7f}')
        .chain(characters.iter().copied().filter(|&c| c != '\0'))
        .collect()
}

/// The classes of `whole` among `characters` and those of ASCII but
/// U+0000, as [`derived`] gives them: the characters of each class among
/// them, as ranges of code points that follow one another.
pub fn among<'a>(
    whole: &[NamedClass<'a>],
    characters: &BTreeSet<char>,
) -> Result<Vec<NamedClass<'a>>> {
    let asked = asked(characters);
    whole
        .iter()
        .map(|(name, class)| {
            let kept: String = asked
                .iter()
                .filter(|&&c| class.iter().any(|&(first, last)| first <= c && c <= last))
                .collect();
            Ok((*name, ranges(&kept)?))
        })
        .collect()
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
    let asked: Vec<String> = asked(characters).iter().map(char::to_string).collect();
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
/// Unicode, which the classes follow. A collation whose name is empty or
/// would break its line or its fields is refused, as [`read`] would
/// refuse the file, and so is an empty class, which a file would not tell
/// from a missing one.
pub fn write(client: &mut Client, collation: &str, out: &Path) -> Result<()> {
    if collation.is_empty() || collation.contains(['\n', '\r', '\t']) {
        bail!("the name of the collation {collation:?} cannot stand on a line of the file");
    }
    let mut classes = Vec::with_capacity(CLASSES.len());
    for name in CLASSES {
        let ranges = whole_class(client, collation, name)?;
        if ranges.is_empty() {
            bail!("the class {name} under {collation} holds no character");
        }
        classes.push((name, ranges));
    }
    let sizes: Vec<String> = classes
        .iter()
        .map(|(name, ranges)| format!("{name} {}", ranges.len()))
        .collect();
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
    println!(
        "the classes under {collation}, in ranges {}, written to {}",
        sizes.join(", "),
        out.display()
    );
    Ok(())
}

/// The file of the classes of `collation` that the crate's gate test
/// reads, kept in the repository, by its path from the root.
pub fn kept(collation: &str) -> String {
    format!("crates/pg-regex/tests/data/classes-{collation}.txt")
}

/// A file of classes as [`write`] writes it, read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassFile {
    /// The collation whose classes the file holds.
    pub collation: String,
    /// The server's version of Unicode, which the builtin provider's
    /// classes follow.
    pub unicode: String,
    /// ICU's version of Unicode, which ICU's classes follow: `none` where
    /// the server has no ICU.
    pub icu: String,
    /// The nine classes, in the order of [`CLASSES`].
    pub classes: Vec<NamedClass<'static>>,
}

/// The file at `path` as [`write`] writes it, and in no other form: its
/// lines of comments, the last naming the server's versions; its line
/// `collation` with a name; then a line for each range of the nine
/// classes of [`CLASSES`] in their order, in hex as [`write`] writes it,
/// each class's ranges ascending with a gap between two, as each is
/// written whole, and U+0000 in none. An error otherwise: the one check
/// of the ranges' order, which `count` and `compare` rely on, and by
/// which two files of the same characters are the same.
pub fn read(path: &Path) -> Result<ClassFile> {
    let at = || path.display().to_string();
    let content = fs::read_to_string(path).with_context(at)?;
    let mut lines = content.lines();
    let server = lines
        .nth(2)
        .and_then(|line| line.strip_prefix("# "))
        .with_context(|| format!("{}: no line of the server's versions", at()))?;
    let Some((unicode, icu)) = server
        .strip_prefix("PostgreSQL ")
        .and_then(|rest| rest.split_once(", Unicode "))
        .and_then(|(_, rest)| rest.split_once(", ICU's Unicode "))
    else {
        bail!("{}: {server:?} names no versions of Unicode", at());
    };
    let collation = lines
        .next()
        .and_then(|line| line.strip_prefix("collation\t"))
        .with_context(|| format!("{}: no line collation after the comments", at()))?;
    if collation.is_empty() || collation.contains('\t') {
        bail!("{}: the collation {collation:?}", at());
    }
    let mut classes: Vec<NamedClass<'static>> = Vec::new();
    for line in lines {
        let character = |field: &str| {
            u32::from_str_radix(field, 16)
                .ok()
                .and_then(char::from_u32)
                .with_context(|| format!("{}: {field:?} is not a character", at()))
        };
        let [name, first, last] = line.split('\t').collect::<Vec<_>>()[..] else {
            bail!("{}: {line:?} is not a class and a range", at());
        };
        let range = (character(first)?, character(last)?);
        match classes.last_mut() {
            Some((known, ranges)) if *known == name => ranges.push(range),
            _ => {
                let Some(&known) = CLASSES.iter().find(|&&known| known == name) else {
                    bail!("{}: no class {name:?}", at());
                };
                classes.push((known, vec![range]));
            }
        }
    }
    let names: Vec<&str> = classes.iter().map(|&(name, _)| name).collect();
    if names != CLASSES {
        bail!("{}: the classes {names:?}, not the nine in order", at());
    }
    for (name, ranges) in &classes {
        let apart = ranges.first().is_some_and(|&(first, _)| first != '\0')
            && ranges.iter().all(|&(first, last)| first <= last)
            && ranges
                .windows(2)
                .all(|pair| u32::from(pair[1].0) >= u32::from(pair[0].1) + 2);
        if !apart {
            bail!(
                "{}: the class {name} not ascending with a gap between its ranges, or with U+0000",
                at()
            );
        }
    }
    // The rest of the form: the comments, the hex, the ends of the lines.
    let written = text(collation, server, &classes);
    if written != content {
        let line = content
            .split('\n')
            .zip(written.split('\n'))
            .take_while(|(read, written)| read == written)
            .count();
        bail!("{}: line {} is not as `classes` writes it", at(), line + 1);
    }
    Ok(ClassFile {
        collation: collation.to_string(),
        unicode: unicode.to_string(),
        icu: icu.to_string(),
        classes,
    })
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

    /// A file as `write` writes it reads back, its collation and its
    /// versions of Unicode with it; any other form is refused: ranges out
    /// of order, overlapping, touching, backward or with U+0000; a class
    /// not of the nine, missing, twice or out of their order; a row of two
    /// fields; a character not one, or in hex as `write` does not write
    /// it; a collation with no name, more fields, last, in a class or
    /// missing; lines of comments not `write`'s, the versions among them;
    /// a blank line, the ends of lines of CR and LF, and no end to the last.
    #[test]
    fn a_file_of_classes_read_and_refused() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, text: &str| {
            let path = dir.path().join(name);
            fs::write(&path, text).unwrap();
            read(&path)
        };
        let classes: Vec<NamedClass<'static>> = CLASSES
            .iter()
            .map(|&name| (name, vec![('0', '9'), ('\u{1D400}', '\u{1D419}')]))
            .collect();
        let server = "PostgreSQL 19, Unicode 17.0, ICU's Unicode 15.1";
        let good = text("pg_c_utf8", server, &classes);
        assert_eq!(
            read("good.txt", &good).unwrap(),
            ClassFile {
                collation: "pg_c_utf8".into(),
                unicode: "17.0".into(),
                icu: "15.1".into(),
                classes,
            }
        );
        let alnum = "alnum\t0030\t0039\nalnum\t1D400\t1D419\n";
        let alpha = "alpha\t0030\t0039\nalpha\t1D400\t1D419\n";
        let collation = "collation\tpg_c_utf8\n";
        let upper = "upper\t0030\t0039\nupper\t1D400\t1D419\n";
        let changed = |from: &str, to: &str| good.replacen(from, to, 1);
        for (name, text) in [
            (
                "order.txt",
                changed(alnum, "alnum\t1D400\t1D419\nalnum\t0030\t0039\n"),
            ),
            ("overlap.txt", changed("alnum\t1D400", "alnum\t0039")),
            ("touching.txt", changed("alnum\t1D400", "alnum\t003A")),
            (
                "backward.txt",
                changed("alnum\t0030\t0039", "alnum\t0039\t0030"),
            ),
            ("nul.txt", changed("alnum\t0030", "alnum\t0000")),
            ("word.txt", good.replace("alnum\t", "word\t")),
            ("short.txt", changed("alnum\t0030\t0039", "alnum\t0030")),
            (
                "surrogate.txt",
                changed("alnum\t1D400\t1D419", "alnum\tD800\tD800"),
            ),
            (
                "lower.txt",
                changed("alnum\t1D400\t1D419", "alnum\t1d400\t1d419"),
            ),
            ("sign.txt", changed("alnum\t0030", "alnum\t+030")),
            ("narrow.txt", changed("alnum\t0030", "alnum\t30")),
            ("wide.txt", changed("alnum\t1D400", "alnum\t01D400")),
            ("nameless.txt", changed(collation, "collation\t\n")),
            (
                "fields.txt",
                changed(collation, "collation\tpg_c_utf8\tC\n"),
            ),
            ("last.txt", format!("{}{collation}", changed(collation, ""))),
            (
                "inside.txt",
                changed(collation, "").replacen(alnum, &format!("{alnum}{collation}"), 1),
            ),
            ("none.txt", changed(collation, "")),
            ("versions.txt", changed(server, "PostgreSQL 19")),
            ("comment.txt", changed("# The classes", "# Classes")),
            ("blank.txt", changed(collation, &format!("{collation}\n"))),
            ("crlf.txt", good.replace('\n', "\r\n")),
            ("end.txt", good.trim_end().to_string()),
            ("missing.txt", changed(upper, "")),
            ("twice.txt", format!("{good}{alnum}")),
            (
                "swapped.txt",
                changed(alnum, "").replacen(alpha, &format!("{alpha}{alnum}"), 1),
            ),
        ] {
            assert_ne!(text, good, "{name}");
            assert!(read(name, &text).is_err(), "{name}");
        }
    }

    /// A whole class among characters keeps those of them it holds, ASCII
    /// among them, joined only where their code points follow one another.
    #[test]
    fn whole_classes_among_characters() {
        let whole = [
            ("digit", vec![('0', '9'), ('\u{660}', '\u{669}')]),
            ("space", vec![('\u{3000}', '\u{3000}')]),
        ];
        let characters = BTreeSet::from(['\u{663}', '\u{664}', '\u{666}', '中']);
        assert_eq!(
            among(&whole, &characters).unwrap(),
            [
                (
                    "digit",
                    vec![('0', '9'), ('\u{663}', '\u{664}'), ('\u{666}', '\u{666}')]
                ),
                ("space", vec![]),
            ]
        );
    }
}
