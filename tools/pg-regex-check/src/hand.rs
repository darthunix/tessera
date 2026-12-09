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
        // The anchors anywhere: beside a `|` outside every group, where
        // no match can hold them, alone and twice, inside a group beside
        // the flags of an anchor first or last, and `\A` and `\Z` in
        // their places.
        ("^a|b", strings(&["a", "b", "ab", "ba", "/b", "xa", ""])),
        ("a|b$", strings(&["a", "b", "ba", "bb", "b/", "xa", ""])),
        ("^a|b$", strings(&["ab", "ba", "xax", "xb", "a", ""])),
        ("a^b", strings(&["ab", "b", "a^b", ""])),
        ("a$b", strings(&["ab", "a", "a$b", ""])),
        ("^$", strings(&["", "a", "\n"])),
        ("^^a", strings(&["a", "aa", "ba", ""])),
        ("a$$", strings(&["a", "aa", "ab", ""])),
        (
            "(^|/)x",
            strings(&["x", "/x", "ax", "a/x", "xx", "//x", ""]),
        ),
        ("x(,|$)", strings(&["x", "x,", "xa", "ax,b", "x,x", ""])),
        ("(^|/)x$", strings(&["x", "/x", "a/x", "ax", "x/", "/x/x"])),
        (r"\Ahttps?://(?:www\.)?([^/]+)/.*\Z", strings(URLS)),
        (r"\A(a*)", strings(AB)),
        (r"(a*)\Z", strings(AB)),
        (r"\A|b\Z", strings(AB)),
        (r"^\A(a)$\Z", strings(&["a", "aa", ""])),
        // A constraint in a branch changes no preference; one an empty
        // part follows reads the character after its piece.
        ("(^|a)(b?)", strings(&["ab", "b", "aab"])),
        ("(a|^)b", strings(&["xab", "b", "ab"])),
        ("(ab$c?|a)(b*)", strings(&["abx", "ab", "abc", "abcb", "a"])),
        // A quantified group that holds a constraint.
        ("(?:^a)*b", strings(&["ab", "aab", "b", "xab"])),
        ("x(?:$|y)+", strings(&["x", "xy", "xyy", "xa"])),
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
        // A quantified group of an anchor alone, `(?:^)+x`.
        ("(^)+x".into(), strings(&["x", "ax", "xx", ""])),
        // Forty groups side by side, past the crate's limit of groups.
        ("(a)".repeat(40), vec![a(39), a(40), format!("b{}", a(41))]),
    ]
}

/// The patterns that must be refused, whatever PostgreSQL makes of them;
/// with their groups read as groups that do not capture too, but for
/// those of [`tested`].
pub const REFUSED: &[&str] = &[
    "",
    "^*",
    r"\A*",
    r"[\A]",
    r"[\Z]",
    "(^)+x",
    "(a)|b",
    "(a)*",
    "a*?",
    r"(a)\1",
    r"\d+",
    "[[:alpha:]]",
    "(?=a)",
    "(?i)a",
    "***=a",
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

/// The letters each of `[[:upper:]]` and `[[:lower:]]` is matched against
/// without regard to case, which reads both as `[[:alpha:]]`: letters of
/// each case and of title case, letters of no case, a letter by the
/// builtin provider's properties alone, and characters that are none.
const CLASSED_LETTERS: &[&str] = &[
    "a", "A", "é", "É", "ǅ", "ª", "Ⅷ", "ß", "Σ", "σ", "中", "5", "_", " ",
];

/// The characters each of `\W`, `[^\w]` and `[^\W]` is matched against.
const WORDS: &[&str] = &[
    "a_b", "-", "é", "中", " ", "٣", "ǅ", "!", "x\ny", "Ⅷ²", "𝟘", "",
];

/// The patterns matched with the classes of each collation of the worlds
/// of classes, each with its strings and whether it is matched without
/// regard to case: `\s+` over spaces of several kinds, `\d+` over digits
/// of several scripts, a pattern of addresses of mail, a complemented
/// class, `upper` and `lower` without regard to case, `\W` beside `[^\w]`
/// and `[^\W]`, a complemented escape among the members of a bracket
/// expression, a `-` after a class, `graph`, and the names of the classes
/// PostgreSQL fixes and of `word`; and the edges of a bracket expression
/// with a class: with `^`, after a `]` or a `-` first, and before a `-`
/// last.
pub fn with_classes() -> Vec<(&'static str, Vec<String>, bool)> {
    vec![
        (
            r"\s+",
            strings(&[
                "a b",
                "a\tb\nc",
                "a\u{A0}b",
                "a\u{3000}b",
                "a\u{2003}\u{2003}b",
                "\u{85}x",
                "\u{B}\u{C}\r",
                "  lead and trail  ",
                "x\u{200B}y",
                "none",
                "",
            ]),
            false,
        ),
        (
            r"\d+",
            strings(&[
                "abc123",
                "٣٤٥",
                "१२३",
                "１２３",
                "𝟘𝟙",
                "x²y",
                "Ⅷ",
                "12٣4",
                "١٢-3",
                "",
            ]),
            false,
        ),
        (
            r"[\w.-]+@[\w.-]+",
            strings(&[
                "john.doe@example.com",
                "josé-p@exämple.org",
                "a_b@c",
                "@x",
                "x@",
                "名前@例え.jp",
                "a b@c d",
                "ǅ@Ⅷ",
            ]),
            false,
        ),
        (
            "[^[:alnum:]]",
            strings(&["a-b", "é!", "٣.", "中、", "__", "ab12", "Ⅷ ", "²"]),
            false,
        ),
        ("[[:upper:]]", strings(CLASSED_LETTERS), true),
        ("[[:lower:]]", strings(CLASSED_LETTERS), true),
        (r"\W", strings(WORDS), false),
        (r"[^\w]", strings(WORDS), false),
        (r"[^\W]", strings(WORDS), false),
        (r"[a\D]", strings(&["5", "a", "b", "٣", "-", "5a"]), false),
        (
            "[[:alpha:]-]",
            strings(&["-", "a", "é", "5", "ǅ", "Ⅷ", "ª", "_"]),
            false,
        ),
        (
            "[[:xdigit:]]+",
            strings(&["deadBEEF", "0x1F", "ｆ", "٣", "g", "Ａ"]),
            false,
        ),
        (
            "[[:cntrl:]]",
            strings(&["\t", "\u{85}", "\u{7f}", "a", "\u{9f}", "\u{a0}", "\u{1}"]),
            false,
        ),
        (
            "[[:word:]]",
            strings(&["_", "a", "é", "٣", "-", "中", "Ⅷ"]),
            false,
        ),
        (
            "[[:graph:]]+",
            strings(&[
                "a b", "é€", " \t", "中 文", "\u{A0}x", "Ⅷ²", "\u{3000}", "!?", "\u{85}", "",
            ]),
            false,
        ),
        (r"[^\d]", strings(&["5", "٣", "a", "𝟘", "-", "55a"]), false),
        (r"[]\d]", strings(&["]", "5", "٣", "a", "x]5"]), false),
        (
            r"[-\w]",
            strings(&["-", "a", "é", "_", "٣", " ", "!"]),
            false,
        ),
        (
            r"[\s-]",
            strings(&["-", " ", "\t", "\u{A0}", "\u{3000}", "a", "x-y"]),
            false,
        ),
        (
            "[^[:alpha:]-]",
            strings(&["-", "a", "é", "Ⅷ", "5", " ", "a-5"]),
            false,
        ),
    ]
}

/// The patterns that must be refused with the classes of a collation
/// given: a name PostgreSQL does not know, a bound of a word inside a
/// larger bracket expression, a collating element, an equivalence class,
/// and a class at an end of a range, PostgreSQL's errors; a bound of a
/// word quantified, PostgreSQL's error, and its escape in a bracket
/// expression.
pub const CLASSES_REFUSED: &[&str] = &[
    "[[:foo:]]",
    "[[:<:]a]",
    "[[.a.]]",
    "[[=a=]]",
    r"[\w-z]",
    r"[a-\d]",
    r"\y*",
    "[[:>:]]+",
    r"[\y]",
    r"[\m]",
];

/// The patterns with the bounds of a word matched with the classes of
/// `C` alone, whose `alnum` is the letters and digits of ASCII, as the
/// crate takes a bound by no other: each with its strings and whether it
/// is matched without regard to case. `\yword\y` over a word alone, at
/// the start and the end of a sentence, inside a longer word and beside
/// `_`, a digit and `é`; the start and the end of a word; `\Y` between
/// letters, between spaces and beside `é`, inside which it would hold on
/// bytes; a bound an empty part follows; a quantified group of a bound;
/// and `\y` alone, every match of which the list replaces.
pub fn bounds() -> Vec<(&'static str, Vec<String>, bool)> {
    let words = || {
        strings(&[
            "word",
            "a word here",
            "word.",
            "the last word",
            "words",
            "sword",
            "word_x",
            "_word",
            "word1",
            "2word",
            "éwordé",
            "é word é",
            "WORD",
            "",
        ])
    };
    vec![
        (r"\yword\y", words(), false),
        (
            r"\m\w+\M",
            strings(&["ab cd", " a_1 ", "é", "xé y", ""]),
            false,
        ),
        (
            "[[:<:]]a",
            strings(&["a", "ba", " a", "éa", "_a", "1a"]),
            false,
        ),
        (
            "a[[:>:]]",
            strings(&["a", "ab", "a ", "aé", "a_", "a1"]),
            false,
        ),
        (
            r"\Y",
            strings(&["é", "aé", "éa", "ab", "a b", " ", ""]),
            false,
        ),
        (
            r"a\Yb|\s\Y\s",
            strings(&["ab", "a b", "x  y", "aé b"]),
            false,
        ),
        (
            r"(ab\yc?|a)(b*)",
            strings(&["abx", "ab", "abc", "ab c", "abé"]),
            false,
        ),
        (r"(?:\y)?a", strings(&["a", "ba", " a", "éa"]), false),
        (r"\y", strings(&["", " ", "a", "ab cd", "é"]), false),
        (r"\yword\y", words(), true),
        (
            "[[:<:]]A[[:>:]]",
            strings(&["a", "A", "ba", "a b", "Aé"]),
            true,
        ),
    ]
}

/// The patterns with the bounds of a word matched with the classes of
/// each collation of Unicode's classes, whose `alnum` goes past ASCII, so
/// that the crate gives up a string with a character past ASCII where its
/// search would walk it: the start and the end of a word alone, a word
/// between bounds, and `\yword\y`, with its literal, over strings of
/// ASCII and strings with characters past ASCII, with the literal and
/// without it.
pub fn bounds_past_ascii() -> Vec<(&'static str, Vec<String>, bool)> {
    let past = || {
        strings(&[
            "ab cd",
            "a_1 b",
            "",
            " ",
            "\u{e9}",
            "\u{e9}a b",
            "a \u{e9} b",
            "\u{4e2d} x",
            "x \u{1d7d8}",
        ])
    };
    vec![
        ("[[:<:]]", past(), false),
        ("[[:>:]]", past(), false),
        (r"\y\w+\y", past(), false),
        (
            r"\yword\y",
            strings(&[
                "word",
                "a word",
                "\u{e9} word",
                "\u{e9}word\u{e9}",
                "\u{e9} x",
                "\u{4e2d}",
            ]),
            false,
        ),
    ]
}

/// The replacements of every match of the patterns with classes: a space,
/// as `\s+` makes one of a run of spaces, and the match in brackets.
pub const CLASS_REPLACEMENTS: &[&str] = &[" ", r"[\&]"];

/// The replacements of the spec, each written to every string the world
/// of replacements and the list give.
pub const REPLACEMENTS: &[&str] = &[
    r"\1", r"\2\1", r"[\&]", r"\&\&", r"\\", r"\\1", r"\0", r"\9", r"\10", r"\x", r"\é", "x\\",
];

/// The replacements of every match, each written to every string the
/// world of every match gives from its first two starts, and to every
/// case of [`every`].
pub const EVERY: &[&str] = &[r"[\&]", r"<\1>"];

/// The replacements of every match of [`every`] beside [`EVERY`]: none,
/// as the trim removes each match, and `;`, as a list's last field is
/// closed.
pub const EVERY_MORE: &[&str] = &["", ";"];

/// The replacement of every match of [`every_bound`] beside those of
/// [`every`], as the statements of PostgreSQL's answers write it.
pub const EVERY_BOUND: &[&str] = &["X"];

/// The patterns searched for every match, compiled with the classes of
/// `C`, each with strings and the starts each string is searched from,
/// counted in characters from 1 as PostgreSQL counts them: starts on
/// characters of two to four bytes, a start at the end and past it, empty
/// matches between characters of several bytes and at the end, patterns
/// tied by `^` or `$`, Q29's patterns over two addresses, and digits
/// among letters; and the anchors anywhere: the trim, `^` and `$` alone,
/// a search past the first character, where `^` holds nowhere, an empty
/// part before `^`, and an empty match of `$` right after a match.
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
        (
            r"^\s+|\s+$",
            from(
                &[
                    "  a  ",
                    "\t a b \t",
                    "  a",
                    "a  ",
                    "a b",
                    "   ",
                    "",
                    "ab",
                    " ",
                ],
                1,
            ),
        ),
        ("^", all(&["abc", "", "é"])),
        ("$", all(&["abc", "", "é"])),
        ("^$", all(&["", "a"])),
        ("^|$", all(&["AAA", ""])),
        (r"\A|\Z", all(&["ab"])),
        ("^a|b", all(&["ab", "bab", "aab"])),
        (
            "^a",
            [("aaa", 1), ("aXa", 2)]
                .map(|(s, at)| (s.into(), at))
                .into(),
        ),
        ("^b", from(&["ab"], 2)),
        ("(^|/)x", all(&["x/x", "/x/x"])),
        (r"x*^\w+", from(&["abab"], 3)),
        ("(,|$)", from(&["a,b,", "a,b"], 1)),
    ]
}

/// The patterns with the bounds of a word searched for every match,
/// compiled with the classes of `C` alone, as [`bounds`]: every match of
/// `\yab` over `abab` and `ab ab` from the first and the second character,
/// a bound read on the character before the place of a search; `x*\y\w+`
/// from the third character of `abab`, an empty part before the bound;
/// `\y` and `\Y` from every start, `\Y` beside and inside `é`; and a
/// quantified group of a bound.
pub fn every_bound() -> Vec<(&'static str, Vec<(String, i32)>)> {
    let all = |list: &[&str]| every_start(&strings(list));
    let ab: Vec<(String, i32)> = ["abab", "ab ab"]
        .into_iter()
        .flat_map(|s| [1, 2].map(|start| (s.to_string(), start)))
        .collect();
    vec![
        (r"\yab", ab),
        (r"x*\y\w+", from(&["abab", "ab ab"], 3)),
        (r"\y", all(&["ab cd", "é a"])),
        (r"\Y", all(&["aé", "é", "ab", " é "])),
        (r"(?:\y)?a", all(&["aba a"])),
    ]
}

/// Each of `list` searched from `start`.
fn from(list: &[&str], start: i32) -> Vec<(String, i32)> {
    list.iter()
        .map(|&string| (string.to_string(), start))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::{recognize, recognize_without_groups};

    #[test]
    fn the_list_is_of_the_forms() {
        for (pattern, _) in taken() {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
        }
        for (pattern, cases) in every() {
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
            assert!(
                cases.iter().all(|(s, at)| *at >= 1 && !s.contains('\0')),
                "{pattern:?}"
            );
        }
        let tested = tested();
        for (pattern, _) in &tested {
            assert!(recognize_without_groups(pattern, false), "{pattern:?}");
        }
        for pattern in REFUSED {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            let is_tested = tested.iter().any(|(tested, _)| tested == pattern);
            assert_eq!(
                recognize_without_groups(pattern, false),
                is_tested,
                "{pattern:?}"
            );
        }
        for (pattern, _) in case_insensitive() {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
        }
        assert!(!recognize_without_groups(CASE_REFUSED.0, false));
        for (pattern, strings, _) in with_classes() {
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
            assert!(strings.iter().all(|s| !s.contains('\0')), "{pattern:?}");
        }
        for pattern in CLASSES_REFUSED {
            assert!(recognize(pattern, true).is_none(), "{pattern:?}");
            assert!(!recognize_without_groups(pattern, true), "{pattern:?}");
        }
        // The bounds, of the forms with the classes of a collation alone.
        let bounds = bounds().into_iter().chain(bounds_past_ascii());
        let bounds = bounds.map(|(pattern, ..)| pattern);
        for pattern in bounds.chain(every_bound().into_iter().map(|(pattern, _)| pattern)) {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
        }
    }
}
