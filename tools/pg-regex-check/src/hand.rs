//! The list written by hand: patterns that must be taken, with strings
//! chosen for each, and patterns that must be refused. It reaches past
//! the bounds of the small worlds, to the forms and the trees a misreading
//! shared by the recognizer and the crate's parser would hide.

use crate::corpus::every_start;

const URLS: &[&str] = &[
    "http://www.ex.com/a",
    "https://ex.com/",
    "http://www./x",
    "http://x/",
    "https://www.www.x/y/z",
    "ftp://x/",
    "http://ex.com",
    "http:///",
    "",
    "http://пример.рф/путь",
];

const AB: &[&str] = &[
    "", "a", "b", "ab", "ba", "abb", "aab", "abab", "bbb", "aabb",
];

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

/// The patterns that must be taken, each with the strings it is matched
/// against.
pub fn taken() -> Vec<(&'static str, Vec<String>)> {
    let a = |count: usize| "a".repeat(count);
    vec![
        (r"^https?://(?:www\.)?([^/]+)/.*$", strings(URLS)),
        (r"^https?://([^/]+)", strings(URLS)),
        ("^(?:a|b)$", strings(AB)),
        ("^a?(?:ab)?(b*)$", strings(AB)),
        ("^a?(?:ab)?((b*)(b*))$", strings(AB)),
        ("((a*)(b*))(a*)", strings(AB)),
        ("(a*)((b*)(a*))(b*)", strings(AB)),
        ("(a?)(a?)(a?)(a*)", (0..6).map(a).collect()),
        (
            "x((a)(b))y((c)(d))z",
            strings(&["xabycdz", "xxabycdzz", "xaby"]),
        ),
        (
            "(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)",
            strings(&["abcdefghij", "xabcdefghijx", "abcdefghi"]),
        ),
        ("a{0}(b)", strings(&["b", "ab", ""])),
        ("((a{0}))(b*)", strings(&["b", "", "ab"])),
        // The literals before the automata: a literal far in a long
        // string and among characters of several bytes, a search past its
        // budget, and a match from a literal to the end.
        (
            "wiki",
            vec![
                format!("{}wiki", "x".repeat(100)),
                "викиwiki".into(),
                "wik".into(),
                String::new(),
            ],
        ),
        (
            "a[^z]*y",
            vec![
                format!("a{}za{}y", "x".repeat(50), "x".repeat(10)),
                "ay".into(),
                "az".into(),
                "xaxy".into(),
            ],
        ),
        (
            "google[^?]*",
            strings(&["https://www.google.ru/search?q=пример", "googl", "google"]),
        ),
        // A longer literal that begins before a shorter one and runs past
        // the span the budget leaves.
        (
            "(?:xxx[^z]*Y|abcdefghijklmnop|bcd)",
            vec![
                "xxxzzabcdefghijklmnop".into(),
                "bcd".into(),
                "xxxY".into(),
                // Long enough for the packed search of every machine: a
                // candidate refused, then a match past byte 34.
                format!("xxxz{}bcd{}", "q".repeat(40), "q".repeat(30)),
                format!("xxxz{}abcdefghijklmnop{}", "q".repeat(40), "q".repeat(20)),
            ],
        ),
        (
            "[a-h][a-h]cdefghijklmnop",
            vec![
                format!(
                    "abcdefghijklmnoX{}hhcdefghijklmnop{}",
                    "q".repeat(30),
                    "q".repeat(20)
                ),
                "abcdefghijklmnop".into(),
            ],
        ),
        // Divisions from the last candidate down, their walks past the
        // budget and back from the end, and candidates looked for down
        // the words of the bits.
        (
            "^(.*)a*ba*$",
            vec![
                format!("b{}", a(200)),
                format!("{}b{}", a(100), a(100)),
                format!("{}b", a(130)),
                "b".into(),
                a(70),
            ],
        ),
        (
            "^(.*)(x.{70})$",
            vec![
                format!("{}x{}", a(100), a(70)),
                format!("x{}", a(70)),
                format!("{}x{}", a(100), a(69)),
            ],
        ),
        // A root whose right side forward does not fit, divided by two
        // walks, over an inner piece divided in order.
        (
            "^x(.*)(y[a-z]{30})$",
            vec![
                format!("x{}y{}", a(40), a(30)),
                format!("xy{}y{}", a(30), a(30)),
                format!("x{}y{}", a(40), a(29)),
            ],
        ),
        (
            "(a*)(a*b)(a*)",
            vec![format!("{}b{}", a(150), a(150)), format!("x{}", a(150))],
        ),
        // Walks that stop where every rest matches, and states that look
        // like it: a refused `/` further on, refused characters of two to
        // four bytes, and a count that ends before the string does.
        ("^/[^/]*$", strings(&["/a/b", "/ab", "/"])),
        ("^a[^é]*$", strings(&["aXé", "aXè", "a"])),
        ("^a[^é]*", strings(&["aXé", "aXè"])),
        ("^a[^€]*$", strings(&["aX€", "aX₽"])),
        ("^a[^😀]*$", strings(&["aX😀", "aX😁"])),
        ("^a[^😀]*", strings(&["aX😀", "aX😁"])),
        ("^a.?.?$", strings(&["aXYZ", "aXY", "a"])),
        ("^a.?.?", strings(&["aXYZ", "aé€😀"])),
        ("^(a)(.?.?)$", strings(&["aXYZ", "aXY"])),
        ("^abc.*", strings(&["abc😀😀😀", "abé", "abcé€"])),
        ("^.{2}.*", strings(&["é€😀x", "😀😀é", "x", "xé€"])),
        ("(?:a){1}(b)", strings(&["ab", "b"])),
        ("(?:ab){1}c", strings(&["abc", "ababc"])),
        ("^a{254,255}$", vec![a(254), a(255), a(256)]),
        ("^(a{255})(a*)$", vec![a(255), a(300)]),
        ("a{2,}", strings(&["", "a", "aa", "aaaaa"])),
        ("a{3}", strings(&["aa", "aaa", "aaaa"])),
        ("[]a]+", strings(&["]a]", "b", "a]b"])),
        ("[^]a]+", strings(&["]a]", "bcd", "a]b"])),
        ("[a-]+", strings(&["a-a", "b", "-"])),
        ("[-a]+", strings(&["a-a", "b"])),
        ("[--]+", strings(&["--", "a"])),
        ("[]-]+", strings(&["]-]", "a"])),
        ("[é-]+", strings(&["é-é", "e"])),
        ("[a-c0-2]+", strings(&["abc012d", "d", "b1"])),
        (r"a\tb", strings(&["a\tb", "atb", "a b"])),
        (r"a\rb", strings(&["a\rb", "arb"])),
        (r"a\nb", strings(&["a\nb", "anb"])),
        ("a.b", strings(&["a\nb", "a\rb", "ab", "a€b", "a😀b"])),
        ("a[^/]b", strings(&["a\nb", "a/b", "a😀b"])),
        ("a.*b", strings(&["a\nxx\nb", "ab", "a"])),
        ("(.)(.)", strings(&["€😀", "é", "aé€😀"])),
        ("^((a))$", strings(&["a", "b", "aa"])),
        ("^(a)b$", strings(&["ab", "b", "abb"])),
        (r"a\$", strings(&["a$", "a", "xa$x"])),
        (r"a\\$", strings(&[r"a\", r"a\x", "a"])),
        (r"\.\*\(\)", strings(&[".*()", "x"])),
        ("(a|b)(c)", strings(&["ac", "bc", "cc"])),
        ("(?:a|ab)(c|bcd)", strings(&["abcd", "ac", "abc"])),
        ("b*", strings(&["", "a", "abb"])),
        ("(b*)", strings(&["", "a", "abb"])),
        ("a|ab", strings(AB)),
        ("ab|a", strings(AB)),
        ("b|ab|abb", strings(AB)),
        ("a*|b*", strings(AB)),
        ("(a*)(b*)$", strings(AB)),
        ("^(a*)(b*)", strings(AB)),
        ("b*$", strings(AB)),
        ("(b*)$", strings(AB)),
        ("(a+)(b{1,2})", strings(AB)),
        // Three groups side by side: the concatenations nest to the
        // right, which a nesting to the left would divide otherwise.
        ("(a*)((?:ab)*)(b*)", strings(AB)),
    ]
}

/// The patterns taken only for a test of a match, their groups read as
/// groups that do not capture, each with the strings it is matched
/// against: a quantified group, a `|` over a group, and more groups than
/// the crate takes. Those of them in [`REFUSED`] are the ones it refuses
/// with their groups and takes without.
pub fn tested() -> Vec<(String, Vec<String>)> {
    let a = |count: usize| "a".repeat(count);
    vec![
        (r"^https?://(www\.)?([^/]+)/".into(), strings(URLS)),
        (
            "(a|b)+c".into(),
            strings(&["abc", "c", "ac", "bbac", "ab", "xabcx", "aacbc", ""]),
        ),
        ("(a)|b".into(), strings(AB)),
        ("(a)*".into(), strings(AB)),
        // Forty groups side by side, past the crate's limit of groups.
        ("(a)".repeat(40), vec![a(39), a(40), format!("b{}", a(41))]),
    ]
}

/// The patterns that must be refused, whatever PostgreSQL makes of them;
/// with their groups read as groups that do not capture too, but for
/// those of [`tested`].
pub const REFUSED: &[&str] = &[
    "",
    "^a|b",
    "a|b$",
    "^a|b$",
    "(a)|b",
    "(a)*",
    "a*?",
    r"(a)\1",
    r"\d+",
    "[[:alpha:]]",
    r"\y",
    "(?=a)",
    "(?i)a",
    "***=a",
    "a^b",
    "a$b",
    "a{01}",
];

/// The collations the worlds of case and the list without regard to case
/// are asked under, whose cases do not depend on the machine: the rules
/// of `C`, and Unicode's simple mappings by the builtin provider and by
/// ICU's root.
pub const COLLATIONS: [&str; 3] = ["C", "pg_c_utf8", "und-x-icu"];

/// The letters each letter of the list without regard to case is matched
/// against: those whose cases differ by collation or leave the letter out,
/// and their cases.
const LETTERS: &[&str] = &[
    "a", "A", "k", "K", "\u{212A}", "s", "S", "ſ", "i", "I", "ı", "İ", "é", "É", "e", "ǅ", "ǆ",
    "Ǆ", "σ", "ς", "Σ",
];

/// The patterns matched without regard to case under each of
/// [`COLLATIONS`], each with its strings: Q29's pattern in capitals over
/// addresses of both cases, `google` over words of mixed case, ranges and
/// a bracket expression with `^` against both cases, single letters
/// against [`LETTERS`], and a word whose literals of every case pass the
/// crate's 64.
pub fn case_insensitive() -> Vec<(&'static str, Vec<String>)> {
    let mut list = vec![
        (
            r"^HTTPS?://(?:WWW\.)?([^/]+)/.*$",
            strings(&[
                "http://www.ex.com/a",
                "HTTP://WWW.EX.COM/A",
                "Https://Www.Ex.Com/",
                "https://ex.com",
                "FTP://X/",
                "http://www.пример.рф/Путь",
                "",
            ]),
        ),
        (
            "google",
            strings(&[
                "google", "Google", "GOOGLE", "gOoGlE", "googl", "xGoOgLex", "",
            ]),
        ),
        ("[a-f]+", strings(&["abc", "ABC", "fF", "gG", "aG"])),
        ("[A-F]+", strings(&["abc", "ABC", "fF", "gG", "aG"])),
        ("[^a]", strings(&["a", "A", "b", "B", "aA"])),
        (
            "wikipedia",
            strings(&[
                "wikipedia",
                "WikiPedia",
                "WIKIPEDIA",
                "xwIkIpEdIax",
                "wikipedi",
            ]),
        ),
    ];
    for letter in [
        "k", "\u{212A}", "s", "ſ", "i", "I", "ı", "İ", "é", "É", "ǅ", "[ǅ]", "σ", "ς", "Σ",
    ] {
        list.push((letter, strings(LETTERS)));
    }
    list
}

/// A pattern the crate refuses without regard to case, a written range
/// beyond its ranges of ASCII, with its strings: PostgreSQL's answers are
/// kept for the change that takes such ranges.
pub const CASE_REFUSED: (&str, &[&str]) = ("[ǅ-ǅ]", &["ǅ", "ǆ", "Ǆ", "a"]);

/// The replacements of the spec, each written to every string the world
/// of replacements and the list give.
pub const REPLACEMENTS: &[&str] = &[
    r"\1", r"\2\1", r"[\&]", r"\&\&", r"\\", r"\\1", r"\0", r"\9", r"\10", r"\x", r"\é", "x\\",
];

/// The replacements of every match, each written to every string the
/// world of every match gives from its first two starts, and to every
/// case of [`every`].
pub const EVERY: &[&str] = &[r"[\&]", r"<\1>"];

/// The patterns searched for every match, each with strings and the
/// starts each string is searched from, counted in characters from 1 as
/// PostgreSQL counts them: starts on characters of two to four bytes, a
/// start at the end and past it, empty matches between characters of
/// several bytes and at the end, patterns tied by `^` or `$`, Q29's
/// patterns over two addresses, and digits among letters.
pub fn every() -> Vec<(&'static str, Vec<(String, i32)>)> {
    let all = |list: &[&str]| every_start(&strings(list));
    // Two addresses, apart by a space and by a newline, from the first
    // character, the second, and the second address.
    let addresses: Vec<(String, i32)> = [
        ("http://www.ex.com/a", " ", "https://ex.org/b"),
        ("https://ex.com/x", "\n", "http://www.пример.рф/y"),
    ]
    .into_iter()
    .flat_map(|(first, apart, second)| {
        let string = format!("{first}{apart}{second}");
        let next = i32::try_from(first.chars().count()).unwrap_or(i32::MAX) + 2;
        [1, 2, next].map(|start| (string.clone(), start))
    })
    .collect();
    vec![
        // Every start, on characters of one to four bytes, at the end and
        // past it.
        ("(.)(.?)", all(&["aé€😀b", "é€😀"])),
        ("([^a]+)", all(&["aé€a😀b"])),
        // Empty matches between characters of several bytes and at the
        // end.
        ("(b*)", all(&["é€😀", "aéb", ""])),
        ("(é*)", all(&["aéé€é", "é"])),
        // Tied by `^`, a match from the first character alone; by `$`, a
        // match at the end, empty after a longer one there.
        ("^(a*)", all(&["aab", "baa", ""])),
        ("(a*)$", all(&["aab", "baa", "aéa"])),
        ("^(a*)(b*)$", all(&["aab", "ab", ""])),
        // Q29's patterns, one match from the first character alone; and
        // the first without its anchors, a match of each address.
        (r"^https?://(?:www\.)?([^/]+)/.*$", addresses.clone()),
        (r"^https?://([^/]+)", addresses.clone()),
        (r"https?://(?:www\.)?([^/]+)/", addresses),
        // Digits among letters.
        ("([0-9]+)", all(&["a1b22c333", "12ab3", "abc"])),
        ("[0-9]{1,3}", all(&["a1b22c333d4444", "1234567"])),
        ("([a-z]*)([0-9])", all(&["ab1c2d", "12"])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::{recognize, recognize_without_groups};

    #[test]
    fn the_list_is_of_the_forms() {
        let searched = every().into_iter().map(|(pattern, _)| pattern);
        for pattern in taken()
            .into_iter()
            .map(|(pattern, _)| pattern)
            .chain(searched)
        {
            assert!(recognize(pattern).is_some(), "{pattern:?}");
        }
        let tested = tested();
        for (pattern, _) in &tested {
            assert!(recognize_without_groups(pattern), "{pattern:?}");
        }
        for pattern in REFUSED {
            assert!(recognize(pattern).is_none(), "{pattern:?}");
            let is_tested = tested.iter().any(|(tested, _)| tested == pattern);
            assert_eq!(recognize_without_groups(pattern), is_tested, "{pattern:?}");
        }
        for (pattern, _) in case_insensitive() {
            assert!(recognize(pattern).is_some(), "{pattern:?}");
        }
        assert!(!recognize_without_groups(CASE_REFUSED.0));
    }
}
