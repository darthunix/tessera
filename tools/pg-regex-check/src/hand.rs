//! The list written by hand: patterns that must be taken, with strings
//! chosen for each, and patterns that must be refused. It reaches past
//! the bounds of the small worlds, to the forms and the trees a misreading
//! shared by the recognizer and the crate's parser would hide.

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

/// The patterns that must be taken, each with the strings it is matched
/// against.
pub fn taken() -> Vec<(&'static str, Vec<String>)> {
    let strings = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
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

/// The patterns that must be refused, whatever PostgreSQL makes of them.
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

/// The replacements of the spec, each written to every string the world
/// of replacements and the list give.
pub const REPLACEMENTS: &[&str] = &[
    r"\1", r"\2\1", r"[\&]", r"\&\&", r"\\", r"\\1", r"\0", r"\9", r"\10", r"\x", r"\é", "x\\",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::recognize;

    #[test]
    fn the_list_is_of_the_forms() {
        for (pattern, _) in taken() {
            assert!(recognize(pattern).is_some(), "{pattern:?}");
        }
        for pattern in REFUSED {
            assert!(recognize(pattern).is_none(), "{pattern:?}");
        }
    }
}
