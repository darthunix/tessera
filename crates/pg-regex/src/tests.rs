//! Unit tests of the parser and of PostgreSQL's tree.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
use regex_syntax::utf8::Utf8Sequences;

use crate::automata::{MEMORY, NOTES, Way, hir, nfa, shrunk};
use crate::parse::{
    Constraint, MAX_CHARS, MAX_MEASURE, MAX_RANGES, MAX_SIZE, Node, PAST_MEASURE, Parsed, parse,
    parse_unmeasured, parse_with, parse_without_groups,
};
use crate::properties::{ascii, c_classes, given, rows, simple, turkish};
use crate::tree::{Tree, tree};
use crate::{
    CallError, Captures, Cases, Class, Classes, Options, Refusal, RefusalKind, Regex, Replacement,
};

#[path = "../tests/support/gate.rs"]
mod gate;

use gate::{THE_GATE, spelled};

fn refused(pattern: &str) -> Refusal {
    match Regex::new(pattern) {
        Ok(_) => panic!("{pattern:?} was taken"),
        Err(refusal) => refusal,
    }
}

fn refused_with(pattern: &str, options: Options<'_>) -> Refusal {
    match Regex::with_options(pattern, options) {
        Ok(_) => panic!("{pattern:?} was taken"),
        Err(refusal) => refusal,
    }
}

fn refused_without_groups(pattern: &str) -> Refusal {
    match Regex::new_without_groups(pattern) {
        Ok(_) => panic!("{pattern:?} was taken without groups"),
        Err(refusal) => refusal,
    }
}

/// The kind, the place and the reason of a refusal.
fn verdict(refusal: Refusal) -> (RefusalKind, usize, &'static str) {
    (refusal.kind(), refusal.place(), refusal.reason())
}

/// Patterns of the forms.
const FORMS: &[&str] = &[
    r"^https?://(?:www\.)?([^/]+)/.*$",
    "a",
    "é",
    "^a",
    "a$",
    "^a$",
    "[]a]",
    "[^]a]",
    "[a-]",
    "[-a]",
    "[^-a]",
    "[--]",
    "[]-]",
    "[^]-]",
    "[-a-z]",
    "[a-z-]",
    "[a-z0-9_]",
    "[A-Z]",
    "[a-a]",
    "[^/]",
    "[é-]",
    "[a^]",
    "a{0}",
    "a{0,0}",
    "a{2,2}",
    "a{1,255}",
    "a{3,}",
    "a{255}",
    "(?:a|b)",
    "a|b",
    "(a|b)",
    "((a))",
    r"a\$",
    r"a\\$",
    r"\.",
    r"\_",
    r"\n\r\t",
    r"\ ",
    "(?:ab)*",
    "(?:(a)b)c",
    "(?:a|b)(c)",
    "x(a)(b)y",
    "^(?:a|b)$",
    "^(a|b)$",
    "^a?(?:ab)?((b*)(b*))$",
    // The classes PostgreSQL fixes, which need no class given.
    "[[:xdigit:]]+",
    "[^[:blank:]]",
    "[[:ascii:][:cntrl:]]",
    "[-[:xdigit:]]",
    "[[:blank:]-]",
    "[a[:xdigit:]_]",
    // The anchors anywhere, alone, twice, where they never match, and in
    // a quantified group that does not capture.
    "^",
    "$",
    "^$",
    "^|a",
    "a|$",
    "^^a",
    "a$$",
    "^a|b",
    "a|b$",
    "^a|b$",
    "a^b",
    "a$b",
    "(^|/)x",
    "x(,|$)",
    "(^|/)x$",
    "(^a)",
    r"\Aa\Z",
    r"\A|\Z",
    "(?:^a)*b",
    "(?:$|a)+",
    "(?:^){2}x",
];

#[test]
fn forms_taken() {
    for pattern in FORMS {
        if let Err(refusal) = Regex::new(pattern) {
            panic!("{pattern:?} refused: {refusal}");
        }
    }
}

/// Compiled without groups, every pattern of the forms is taken with no
/// group, and so is each one refused only for its groups that capture.
#[test]
fn forms_taken_without_groups() {
    let forty = "(a)".repeat(40);
    for pattern in FORMS.iter().copied().chain([
        r"^https?://(www\.)?([^/]+)/",
        "(a|b)+c",
        "(a)|b",
        "(?:(a)|b)",
        "((a)|b)",
        "a|(b)",
        "(?:a|b(?:c(d)))",
        "(a)*",
        "(?:(a))?",
        "(b){1}",
        "^(a|(b))*$",
        "(^)+x",
        forty.as_str(),
    ]) {
        match Regex::new_without_groups(pattern) {
            Ok(regex) => assert_eq!(regex.groups(), 0, "{pattern:?}"),
            Err(refusal) => panic!("{pattern:?} refused: {refusal}"),
        }
    }
}

/// The reasons of a refusal for a group that captures.
const FOR_GROUPS: [&str; 3] = [
    "a quantified group that captures",
    "a | over a group that captures",
    "a group that captures under a |",
];

/// The reason of a refusal for a class whose characters are not given.
const NOT_GIVEN: &str = "a class whose characters are not given";

/// The reason of a refusal for a class given over ASCII alone that a
/// form reads past it.
const OVER_ASCII_READ: &str = "a class given over ASCII alone read past it";

/// The reasons of a refusal of a bound of a word: its characters, those
/// of `alnum`, not given; and given, but other than the letters and
/// digits among the characters of ASCII.
const BOUND_NOT_GIVEN: &str = "a bound of a word whose characters are not given";
const BOUND_NOT_ASCII: &str =
    "a bound of a word whose characters of ASCII are not the letters and digits";

/// Patterns not of the forms, each with the place and the reason of its
/// refusal.
fn refusals() -> Vec<(&'static str, usize, &'static str)> {
    let quantifier_after = "a quantifier after a quantifier";
    let [quantified, bar_over, under_bar] = FOR_GROUPS;
    let nothing_before = "a quantifier with nothing before it";
    let bound = "a bound the forms leave out";
    let escape = "an escape the forms leave out";
    let member = "a member the forms leave out";
    let range = "a range the forms leave out";
    let dash = "a - the forms leave out";
    let unclosed_bracket = "a bracket expression not closed";
    let unclosed_group = "a group not closed";
    let unopened = "a ) without its (";
    let empty = "an empty branch";
    let after_constraint = "a quantifier after a constraint";
    let group = "a group the forms leave out";
    let character = "a character the forms leave out";
    let not_given = NOT_GIVEN;
    vec![
        ("", 0, "the empty pattern"),
        ("^*", 1, after_constraint),
        ("$?", 1, after_constraint),
        ("a^+", 2, after_constraint),
        ("^{2}", 1, after_constraint),
        ("^{x", 1, after_constraint),
        (r"\A*", 2, after_constraint),
        (r"x\Z{1,}", 3, after_constraint),
        ("(?:a|$*)", 6, after_constraint),
        ("(^)+", 3, quantified),
        ("(a)|b", 3, bar_over),
        ("(?:(a)|b)", 6, bar_over),
        ("((a)|b)", 4, bar_over),
        ("a|(b)", 2, under_bar),
        ("(?:a|b(?:c(d)))", 10, under_bar),
        ("(a)*", 3, quantified),
        ("(?:(a))?", 7, quantified),
        ("(b){1}", 3, quantified),
        ("(b){x", 3, quantified),
        ("a**", 2, quantifier_after),
        ("a*?", 2, quantifier_after),
        ("a+?", 2, quantifier_after),
        ("a??", 2, quantifier_after),
        ("a{1}?", 4, quantifier_after),
        ("a{1,}?", 5, quantifier_after),
        ("a{2}{3}", 4, quantifier_after),
        ("a*{2}", 2, quantifier_after),
        ("*a", 0, nothing_before),
        ("{1}", 0, nothing_before),
        ("(*)", 1, nothing_before),
        ("***=a", 0, nothing_before),
        ("{", 0, nothing_before),
        ("a{01}", 1, bound),
        ("a{00}", 1, bound),
        ("a{256}", 1, bound),
        ("a{2550}", 1, bound),
        ("a{1,256}", 1, bound),
        ("a{2,1}", 1, bound),
        ("a{,1}", 1, bound),
        ("a{1", 1, bound),
        ("a{1,2", 1, bound),
        ("a{1 }", 1, bound),
        ("a{", 1, bound),
        ("a{x", 1, bound),
        (r"\d", 0, not_given),
        (r"\w", 0, not_given),
        (r"x\S", 1, not_given),
        (r"\1", 0, escape),
        (r"\0", 0, escape),
        (r"\x41", 0, escape),
        (r"\y", 0, BOUND_NOT_GIVEN),
        (r"a\Y", 1, BOUND_NOT_GIVEN),
        (r"\y+", 0, BOUND_NOT_GIVEN),
        (r"\B", 0, escape),
        (r"\b", 0, escape),
        (r"a\z", 1, escape),
        (r"\m", 0, BOUND_NOT_GIVEN),
        (r"(?:a|\M)", 5, BOUND_NOT_GIVEN),
        (r"a\é", 1, escape),
        (r"\ü", 0, escape),
        ("a\\", 1, "a \\ at the end"),
        ("[[:alpha:]]", 1, not_given),
        ("[a[:upper:]]", 2, not_given),
        (r"[\d]", 1, not_given),
        (r"[^.\W]", 3, not_given),
        ("[[:alpha:]", 1, not_given),
        ("[a[]", 2, member),
        ("[[:foo:]]", 1, member),
        ("[[:<:]]", 0, BOUND_NOT_GIVEN),
        ("a[[:>:]]", 1, BOUND_NOT_GIVEN),
        ("[[:<:]a]", 1, member),
        ("[^[:>:]]", 2, member),
        ("[[:<:]", 1, member),
        ("[[.a.]]", 1, member),
        ("[[=a=]]", 1, member),
        ("[[:alpha]", 1, member),
        ("[[:ALPHA:]]", 1, member),
        ("[[::]]", 1, member),
        (r"[\n]", 1, member),
        (r"[\]]", 1, member),
        (r"[\y]", 1, member),
        (r"[a\m]", 2, member),
        (r"[\Y]", 1, member),
        (r"[\A]", 1, member),
        (r"[a\Z]", 2, member),
        ("[\\", 1, member),
        ("[A-z]", 1, range),
        ("[z-a]", 1, range),
        ("[]-a]", 1, range),
        ("[a--]", 1, range),
        ("[--a]", 1, range),
        ("[---]", 1, range),
        ("[+--]", 1, range),
        ("[0-a]", 1, range),
        ("[+-0]", 1, range),
        (r"[z-a\d]", 1, range),
        ("[z-a[:alpha:]]", 1, range),
        (r"[a-\d]", 1, range),
        ("[a-[:xdigit:]]", 1, range),
        ("[a-c-e]", 4, dash),
        ("[0-9-a]", 4, dash),
        ("[a-b--]", 4, dash),
        ("[a-c-e", 4, dash),
        ("[[:xdigit:]-a]", 11, dash),
        ("[x[:blank:]--]", 11, dash),
        ("[]", 0, unclosed_bracket),
        ("[", 0, unclosed_bracket),
        ("[^]", 0, unclosed_bracket),
        ("[a-", 0, unclosed_bracket),
        ("[[:xdigit:]", 0, unclosed_bracket),
        ("[a-]]", 4, character),
        ("[[:cntrl:]]x]", 12, character),
        ("(", 0, unclosed_group),
        ("(a", 0, unclosed_group),
        ("(a|", 0, unclosed_group),
        ("(?:", 0, unclosed_group),
        ("x(?:y(", 5, unclosed_group),
        (")", 0, unopened),
        ("a)", 1, unopened),
        ("a|)", 2, unopened),
        ("()", 1, empty),
        ("(?:)", 3, empty),
        ("a|", 2, empty),
        ("|a", 0, empty),
        ("a||b", 2, empty),
        ("(?=a)", 0, group),
        ("(?i)a", 0, group),
        ("(?#x)a", 0, group),
        ("^(?i)a", 1, group),
        ("]", 0, character),
        ("}", 0, character),
    ]
}

#[test]
fn forms_refused() {
    for (pattern, place, reason) in refusals() {
        assert_eq!(
            verdict(refused(pattern)),
            (RefusalKind::Form, place, reason),
            "{pattern:?}"
        );
    }
    assert_eq!(
        refused("a^*").to_string(),
        "a quantifier after a constraint at byte 2 of the pattern"
    );
}

/// Compiled without groups, each pattern refused for another reason
/// than its groups that capture is refused the same.
#[test]
fn forms_refused_without_groups() {
    let mut same = 0;
    for (pattern, place, reason) in refusals() {
        if !FOR_GROUPS.contains(&reason) {
            assert_eq!(
                verdict(refused_without_groups(pattern)),
                (RefusalKind::Form, place, reason),
                "{pattern:?}"
            );
            same += 1;
        }
    }
    assert!(same > 90, "{same}");
    // Read as `(?:b){x`, a bound the forms leave out, which `Regex::new`
    // does not read past the quantified group.
    assert_eq!(
        verdict(refused_without_groups("(b){x")),
        (RefusalKind::Form, 3, "a bound the forms leave out")
    );
    // A back reference: PostgreSQL keeps the group it names.
    assert_eq!(
        verdict(refused_without_groups(r"(a)\1")),
        (RefusalKind::Form, 3, "an escape the forms leave out")
    );
}

#[test]
fn nodes() {
    let node = |pattern| parse(pattern).unwrap().node;
    assert_eq!(node("."), Node::Any);
    assert_eq!(
        node("a|b"),
        Node::Alt(vec![Node::Char('a'), Node::Char('b')])
    );
    assert_eq!(
        node(r"\n\r\t\."),
        Node::Concat(vec![
            Node::Char('\n'),
            Node::Char('\r'),
            Node::Char('\t'),
            Node::Char('.'),
        ])
    );
    assert_eq!(
        node("(?:a)(b)"),
        Node::Concat(vec![
            Node::Group {
                capture: None,
                node: Box::new(Node::Char('a')),
            },
            Node::Group {
                capture: Some(1),
                node: Box::new(Node::Char('b')),
            },
        ])
    );
    assert_eq!(
        node("[^a-c]"),
        Node::Class {
            ranges: vec![('a', 'c')],
            negated: true,
        }
    );
    // Without groups, `(` is read as `(?:`, and no group is counted.
    let parsed = parse_without_groups("^(a)(?:b)(c|d)*$").unwrap();
    assert_eq!(parsed.node, parse("^(?:a)(?:b)(?:c|d)*$").unwrap().node);
    assert_eq!((parsed.groups, parsed.start, parsed.end), (0, true, true));
}

/// The reason of a refusal for the bounds of memory.
const PAST_MEMORY: &str = "automata past 4 MiB or their building past 16 MiB";

#[test]
fn limits() {
    let long = "a".repeat(MAX_CHARS);
    assert!(Regex::new(&long).is_ok());
    let refusal = refused(&format!("{long}a"));
    assert_eq!(
        (refusal.kind(), refusal.place()),
        (RefusalKind::Limit, 1_000)
    );
    assert_eq!(refusal.reason(), "more than 1 000 characters");
    // A pattern far past the limit is refused at the limit, without
    // reading the rest.
    let refusal = refused(&"a".repeat(4 << 20));
    assert_eq!(
        (refusal.kind(), refusal.place()),
        (RefusalKind::Limit, 1_000)
    );
    // Multibyte characters count once each; the place is in bytes.
    let refusal = refused(&"é".repeat(MAX_CHARS + 1));
    assert_eq!(
        (refusal.kind(), refusal.place()),
        (RefusalKind::Limit, 2_000)
    );
    // A form not taken before the limit is met first, in a bracket and at
    // a quantifier too.
    let refusal = refused(&format!("a**{long}"));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 2));
    let refusal = refused(&format!("[z-a{long}]"));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 1));
    let refusal = refused(&format!("{}(b){{1}}", "a".repeat(996)));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 999));
    let refusal = refused(&format!("a$+{long}"));
    assert_eq!(
        verdict(refusal),
        (RefusalKind::Form, 2, "a quantifier after a constraint")
    );

    let deep = format!("{}a{}", "(?:".repeat(16), ")".repeat(16));
    assert!(Regex::new(&deep).is_ok());
    let deeper = format!("{}a{}", "(?:".repeat(17), ")".repeat(17));
    let refusal = refused(&deeper);
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Limit, 48));
    assert_eq!(refusal.reason(), "parentheses more than 16 deep");
    let nested = format!("{}a{}", "(".repeat(16), ")".repeat(16));
    assert_eq!(Regex::new(&nested).map(|regex| regex.groups()), Ok(16));
    let refusal = refused(&format!("{}a{}", "(".repeat(17), ")".repeat(17)));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Limit, 16));

    let groups = "(a)".repeat(32);
    assert_eq!(Regex::new(&groups).map(|regex| regex.groups()), Ok(32));
    let refusal = refused(&format!("{groups}(a)"));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Limit, 96));
    assert_eq!(refusal.reason(), "more than 32 groups that capture");
    // The 33rd group under a `|`: the limit is met at the same place,
    // first.
    let refusal = refused(&format!("{groups}(?:b|(c))"));
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Limit, 101));

    // At the limit of size; tied to the start, so that no automaton walks
    // back over any bytes before the pattern. The flags count nothing in
    // the size, and a constraint elsewhere counts one, as written.
    assert!(Regex::new("^(?:a{100}){100}").is_ok());
    assert!(Regex::new(r"\A(?:a{100}){100}").is_ok());
    assert_eq!(
        verdict(refused("^^(?:a{100}){100}")),
        (RefusalKind::Limit, 0, "a size past 10 000")
    );
    assert_eq!(parse("^^a$$").unwrap().node.size(), 3);
    assert!(Regex::new("(?:a{50}){100}(?:b{50}){100}$").is_ok());
    // Unanchored, the automaton that finds the leftmost start passes the
    // bound of memory in its building; and a pattern whose automaton of
    // the whole needs some 2^21 states: refused as past a limit too.
    for past in ["(?:a{100}){100}", "(?:a|b)*a(?:a|b){20}"] {
        let refusal = refused(past);
        assert_eq!(
            (refusal.kind(), refusal.place(), refusal.reason()),
            (RefusalKind::Limit, 0, PAST_MEMORY),
            "{past:?}"
        );
    }
    // Well within it: the twelfth from the end; and tied to the end, the
    // pattern whose automaton forward is past the bound has a small one
    // backward, all a match tied to the end needs.
    assert!(Regex::new("(?:a|b)*a(?:a|b){10}").is_ok());
    assert!(Regex::new("(?:a|b)*a(?:a|b){20}$").is_ok());
    // The nondeterministic automaton an automaton is built from has a
    // bound of its own: tied to the end, `.` ten thousand times read
    // backward passes it; a fifth of the count is taken.
    let refusal = refused("(?:.{100}){100}$");
    assert_eq!(
        (refusal.kind(), refusal.place(), refusal.reason()),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
    assert!(Regex::new("(?:.{100}){20}$").is_ok());
    // The building's memory is shared out among the automata: 31 groups
    // before a part whose automata are small but costly to build, which
    // each concatenation's right side holds, are refused, where a bound
    // for each automaton would take them after seconds of building.
    let costly = format!("{}(?:(?:a|b?){{30}}){{30}}", "a(x)".repeat(31));
    let refusal = refused(&costly);
    assert_eq!(
        (refusal.kind(), refusal.place(), refusal.reason()),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
    assert!(Regex::new("^(?:(?:a|b?){30}){30}").is_ok());
    // Many groups, many automata, each with a small share: 21 groups of
    // `(.+.)` joined by `/` are taken, 22 refused. Groups of `(.+)`, whose
    // automata backward are built shrunk, are taken up to the limit of
    // groups.
    let joined = |count| vec!["(.+.)"; count].join("/");
    assert!(Regex::new(&joined(21)).is_ok());
    let refusal = refused(&joined(22));
    assert_eq!(
        (refusal.kind(), refusal.place(), refusal.reason()),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
    // A bracket expression that tells many bytes apart gives the
    // automaton's alphabet many classes, each a walk over every state's
    // set while it is built: its share of the building is smaller.
    let refusal = refused("^[02468ACEGIKMOQSUWYcegikmoqsuwy]?(?:(?:a|b?){70}){70}");
    assert_eq!(
        (refusal.kind(), refusal.place(), refusal.reason()),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
    for past in ["(?:a{100}){100}a", "(?:a{100}){100}|b", "(?:ab{100}){100}"] {
        let refusal = refused(past);
        assert_eq!(
            (refusal.kind(), refusal.place()),
            (RefusalKind::Limit, 0),
            "{past:?}"
        );
        assert_eq!(refusal.reason(), "a size past 10 000");
    }
    // A size past the limit with a form not taken: the form comes first.
    let refusal = refused(r"(?:a{100}){100}\d");
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 15));
    // `*` counts once more than its least count, `+` twice: the parser's
    // size alone, as such patterns may pass the bound of memory of their
    // automata too.
    assert!(parse("(?:(?:a*){100}){100}").is_ok());
    assert!(parse("(?:(?:a+){100}){50}").is_ok());
    let refusal = refused("(?:(?:a+){100}){51}");
    assert_eq!(
        (refusal.kind(), refusal.place(), refusal.reason()),
        (RefusalKind::Limit, 0, "a size past 10 000")
    );
    // A size of 0 that PostgreSQL may find too complex is taken: the
    // crate does not follow that measure.
    assert!(Regex::new("(?:(?:(?:a{0}){255}){255}){255}").is_ok());
}

/// Compiled without groups, the limits of `Regex::new` hold, but that of
/// the groups, over the pattern read without them.
#[test]
fn limits_without_groups() {
    let long = "a".repeat(MAX_CHARS);
    assert!(Regex::new_without_groups(&long).is_ok());
    assert_eq!(
        verdict(refused_without_groups(&format!("{long}a"))),
        (RefusalKind::Limit, 1_000, "more than 1 000 characters")
    );
    // The characters as written: `(a)` counts three, though read as
    // `(?:a)`.
    let groups = format!("{}a", "(a)".repeat(333));
    assert!(Regex::new_without_groups(&groups).is_ok());
    assert_eq!(
        verdict(refused_without_groups(&format!("{groups}a"))),
        (RefusalKind::Limit, 1_000, "more than 1 000 characters")
    );
    // Groups are parentheses still, nested no more than 16 deep.
    let nested = format!("{}a{}", "(".repeat(16), ")".repeat(16));
    assert_eq!(
        Regex::new_without_groups(&nested).map(|regex| regex.groups()),
        Ok(0)
    );
    let deeper = format!("{}a{}", "(".repeat(17), ")".repeat(17));
    assert_eq!(
        verdict(refused_without_groups(&deeper)),
        (RefusalKind::Limit, 16, "parentheses more than 16 deep")
    );
    // No limit of the groups: 33 side by side, and the 33rd under a `|`.
    for many in ["(a)".repeat(33), format!("{}(?:b|(c))", "(a)".repeat(32))] {
        assert!(Regex::new(&many).is_err());
        assert_eq!(
            Regex::new_without_groups(&many).map(|regex| regex.groups()),
            Ok(0),
            "{many:?}"
        );
    }
    // The size of a quantified group, as of one that does not capture.
    assert!(Regex::new_without_groups("^(a{100}){100}").is_ok());
    for past in ["(a{100}){100}a", "(a{100}){100}|b", "(ab{100}){100}"] {
        assert_eq!(
            verdict(refused_without_groups(past)),
            (RefusalKind::Limit, 0, "a size past 10 000"),
            "{past:?}"
        );
    }
    // The memory of the automata, as for the same pattern written with
    // `(?:`: the automaton that finds the leftmost start, and the one of
    // the whole pattern.
    for past in ["(a{100}){100}", "(a|b)*a(a|b){20}"] {
        assert_eq!(
            verdict(refused_without_groups(past)),
            (RefusalKind::Limit, 0, PAST_MEMORY),
            "{past:?}"
        );
    }
    assert!(Regex::new_without_groups("(a|b)*a(a|b){10}").is_ok());
    // Two automata at most, each with a larger share of the building:
    // 22 groups of `(.+.)` joined by `/`, which `Regex::new` refuses, are
    // taken.
    let joined = vec!["(.+.)"; 22].join("/");
    assert_eq!(verdict(refused(&joined)).2, PAST_MEMORY);
    assert!(Regex::new_without_groups(&joined).is_ok());
    // With both anchors, the automaton of the whole pattern checks the
    // match, where `Regex::new` checks it by the sides of the first
    // concatenation: past the bound of memory here, taken there.
    let anchored = "^(.*)a(?:a|b){20}$";
    assert!(Regex::new(anchored).is_ok());
    assert_eq!(
        verdict(refused_without_groups(anchored)),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
}

#[test]
fn anchors_and_escapes() {
    let parsed = parse(r"a\$").unwrap();
    assert!(!parsed.end);
    assert_eq!(
        parsed.node,
        Node::Concat(vec![Node::Char('a'), Node::Char('$')])
    );
    let parsed = parse(r"a\\$").unwrap();
    assert!(parsed.end);
    assert_eq!(
        parsed.node,
        Node::Concat(vec![Node::Char('a'), Node::Char('\\')])
    );
    let parsed = parse("^a$").unwrap();
    assert!(parsed.start && parsed.end);
    assert_eq!(parsed.node, Node::Char('a'));
    assert_eq!(parse(r"\t").unwrap().node, Node::Char('\t'));
}

/// The anchored patterns of the list written by hand parse as they did
/// before the crate took constraints elsewhere: a `^` first and a `$` last
/// are the flags, and the parsed pattern is that of the pattern between
/// them; `\A` and `\Z` in their places read the same. Every other anchor
/// is a node: the flags are taken first `start`, then `end`, each where
/// what is left is not empty.
#[test]
fn the_flags_of_anchored_patterns() {
    for pattern in [
        r"^https?://(?:www\.)?([^/]+)/.*$",
        r"^https?://([^/]+)",
        "^(?:a|b)$",
        "^a?(?:ab)?((b*)(b*))$",
        "^(.*)a*ba*$",
        "^x(.*)(y[a-z]{30})$",
        "^a[^é]*$",
        "^a.?.?",
        "^(a{255})(a*)$",
        "^(a)b$",
        "(a*)(b*)$",
        "b*$",
        r"a\$",
        r"a\\$",
    ] {
        let start = pattern.starts_with('^');
        let body = pattern.strip_prefix('^').unwrap_or(pattern);
        // A `$` after one `\` is escaped, after two it is not.
        let end = body.ends_with('$') && (body.ends_with(r"\\$") || !body.ends_with(r"\$"));
        let body = if end { &body[..body.len() - 1] } else { body };
        let parsed = parse(pattern).unwrap();
        assert_eq!(
            (parsed.start, parsed.end, &parsed.node),
            (start, end, &parse(body).unwrap().node),
            "{pattern:?}"
        );
        let spelled = format!(
            "{}{body}{}",
            if start { r"\A" } else { "" },
            if end { r"\Z" } else { "" }
        );
        assert_eq!(parse(&spelled), Ok(parsed), "{spelled:?}");
    }
    let start = || Node::Constraint(Constraint::Start);
    let end = || Node::Constraint(Constraint::End);
    let captured = |node: Node| Node::Group {
        capture: Some(1),
        node: Box::new(node),
    };
    let start_a = || Node::Concat(vec![start(), Node::Char('a')]);
    for (pattern, flags, node) in [
        ("^", (false, false), start()),
        ("$", (false, false), end()),
        ("^^a", (true, false), start_a()),
        (
            "a$$",
            (false, true),
            Node::Concat(vec![Node::Char('a'), end()]),
        ),
        ("^$", (true, false), end()),
        (r"\A\Z", (true, false), end()),
        (
            "(^|/)x$",
            (false, true),
            Node::Concat(vec![
                captured(Node::Alt(vec![start(), Node::Char('/')])),
                Node::Char('x'),
            ]),
        ),
        (
            "^a|b",
            (false, false),
            Node::Alt(vec![start_a(), Node::Char('b')]),
        ),
        ("(^a)", (false, false), captured(start_a())),
    ] {
        let parsed = parse(pattern).unwrap();
        assert_eq!(
            (parsed.start, parsed.end, parsed.node),
            (flags.0, flags.1, node),
            "{pattern:?}"
        );
    }
}

/// A quantified part that holds a constraint is taken where the forms
/// take any group that does not capture; a quantifier right after a
/// constraint is refused at the quantifier.
#[test]
fn quantified_constraints() {
    for pattern in ["(?:^a)*b", "(?:$|a)+", r"(?:\A){2}x", "x(?:^)?"] {
        assert!(Regex::new(pattern).is_ok(), "{pattern:?}");
    }
    assert_eq!(
        verdict(refused("(^)+x")),
        (RefusalKind::Form, 3, "a quantified group that captures")
    );
    assert_eq!(
        Regex::new_without_groups("(^)+x").map(|regex| regex.groups()),
        Ok(0)
    );
    for (pattern, place) in [("^*", 1), ("x$?", 2), (r"\Z{0}", 2), ("(?:a|^+)", 6)] {
        for refusal in [refused(pattern), refused_without_groups(pattern)] {
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, "a quantifier after a constraint"),
                "{pattern:?}"
            );
        }
    }
}

/// The bounds of a word by the classes of `C`: each a node of a
/// constraint, with its groups and without them, with regard to case and
/// without it, `[[:<:]]` and `[[:>:]]` only as a whole bracket expression;
/// a quantifier right after one refused at the quantifier, and a group
/// that does not capture around one quantified.
#[test]
fn the_bounds_of_a_word() {
    let c = c_classes();
    let of_c = Options::new().classes(given(&c));
    let rows = rows("", ascii);
    let readings = [
        of_c,
        of_c.without_groups(true),
        of_c.case_insensitive(Cases::new(&rows).expect("rows ascending")),
    ];
    for (pattern, constraint) in [
        (r"\y", Constraint::Bound),
        (r"\Y", Constraint::NotBound),
        (r"\m", Constraint::WordStart),
        (r"\M", Constraint::WordEnd),
        ("[[:<:]]", Constraint::WordStart),
        ("[[:>:]]", Constraint::WordEnd),
    ] {
        for options in readings {
            let parsed = parse_with(pattern, options).expect("taken");
            assert_eq!(parsed.node, Node::Constraint(constraint), "{pattern:?}");
            let parsed = parse_with(&format!("{pattern}5{pattern}"), options).expect("taken");
            assert_eq!(
                (parsed.start, parsed.end, parsed.node),
                (
                    false,
                    false,
                    Node::Concat(vec![
                        Node::Constraint(constraint),
                        Node::Char('5'),
                        Node::Constraint(constraint)
                    ])
                ),
                "{pattern:?}"
            );
        }
    }
    for pattern in [r"(?:\y)?a", r"(?:\ya|b)*", "(?:[[:<:]]a){2}", r"\m\w+\M"] {
        assert!(Regex::with_options(pattern, of_c).is_ok(), "{pattern:?}");
    }
    for (pattern, place) in [
        (r"\y+", 2),
        (r"a\M*", 3),
        ("[[:<:]]?", 7),
        (r"(?:a|\Y{2})", 7),
    ] {
        assert_eq!(
            verdict(refused_with(pattern, of_c)),
            (RefusalKind::Form, place, "a quantifier after a constraint"),
            "{pattern:?}"
        );
    }
    let regex = Regex::with_options(r"\yphoto\y", of_c).expect("taken");
    assert_eq!(found_in(&regex, "photos, a photo_1 photo.").0, Some(18..23));
}

/// A bound of a word is refused at its `\` or its `[` where the class
/// `alnum` is not given, as by `Regex::new`; and where it is given but its
/// characters of ASCII are not the letters and digits, empty, less one or
/// plus one. Ranges that touch, as `0-4` and `5-9`, are the same
/// characters as one range, and taken; so is an `alnum` that holds
/// characters past ASCII too, as those of `pg_c_utf8`, `pg_unicode_fast`
/// and `und-x-icu` do, and one of the letters and digits given over ASCII
/// alone, whose pattern gives strings up past ASCII; but an `alnum` given
/// over ASCII alone whose characters are other is refused as one given
/// whole.
#[test]
fn bounds_refused_and_taken() {
    let alnum = |ranges: &'static [(char, char)]| -> Options<'static> {
        let classes = Classes::new()
            .with(Class::Alnum, ranges)
            .expect("ascending and apart");
        Options::new().classes(classes)
    };
    let patterns = [(r"\y", 0), (r"a\m", 1), ("x[[:<:]]", 1), (r"\Ma\M", 0)];
    for (pattern, place) in patterns {
        let not_given = (RefusalKind::Form, place, BOUND_NOT_GIVEN);
        assert_eq!(verdict(refused(pattern)), not_given, "{pattern:?}");
        let refusal = refused_without_groups(pattern);
        assert_eq!(verdict(refusal), not_given, "{pattern:?}");
        let digits = [('0', '9')];
        let classes = Classes::new().with(Class::Digit, &digits).expect("apart");
        let refusal = refused_with(pattern, Options::new().classes(classes));
        assert_eq!(verdict(refusal), not_given, "{pattern:?}");
        for (ranges, reason) in [
            (&[][..], BOUND_NOT_ASCII),
            (&[('0', '9'), ('A', 'Z'), ('a', 'y')], BOUND_NOT_ASCII),
            (
                &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')],
                BOUND_NOT_ASCII,
            ),
        ] {
            let refusal = refused_with(pattern, alnum(ranges));
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, reason),
                "{pattern:?} by {ranges:?}"
            );
        }
        let touching = &[('0', '4'), ('5', '9'), ('A', 'Z'), ('a', 'm'), ('n', 'z')];
        let regex = Regex::with_options(pattern, alnum(touching)).expect("taken");
        assert!(!regex.parsed.past_ascii, "{pattern:?}");
        let past: [&[(char, char)]; 2] = [
            &[('0', '9'), ('A', 'Z'), ('a', 'z'), ('é', 'é')],
            &[('0', '9'), ('A', 'Z'), ('a', 'z'), ('ª', 'ª')],
        ];
        for past in past {
            let regex = Regex::with_options(pattern, alnum(past)).expect("taken");
            assert!(regex.parsed.past_ascii, "{pattern:?} by {past:?}");
        }
        let letters = [('0', '9'), ('A', 'Z'), ('a', 'z')];
        let over_ascii = |ranges: &[(char, char)]| {
            let classes = Classes::new().with_ascii(Class::Alnum, ranges);
            Regex::with_options(pattern, Options::new().classes(classes.expect("ASCII")))
        };
        let regex = over_ascii(&letters).expect("taken");
        assert!(regex.parsed.past_ascii, "{pattern:?} over ASCII alone");
        let refusal = over_ascii(&[('0', '9'), ('A', 'Z'), ('a', 'y')]).expect_err("refused");
        assert_eq!(
            verdict(refusal),
            (RefusalKind::Form, place, BOUND_NOT_ASCII),
            "{pattern:?} over ASCII alone"
        );
        for collation in ["pg_c_utf8", "pg_unicode_fast", "und-x-icu"] {
            let classes = classes_of(collation);
            let given = Classes::new()
                .with(Class::Alnum, &classes["alnum"])
                .expect("ascending and apart");
            let regex = Regex::with_options(pattern, Options::new().classes(given));
            assert!(
                regex.expect("taken").parsed.past_ascii,
                "{pattern:?} under {collation}"
            );
        }
    }
}

/// The answers of `regex` over `haystacks` by each call over strings,
/// each string's as [`CallError::GaveUp`] where it is given up: of
/// `find_batch`, of `find`, of `find_batch_from` from the character 1, of
/// the matches one after another from the start, and of every match
/// replaced by `<\&>`.
type Calls = Vec<(
    Result<Option<Range>, CallError>,
    Result<Option<Range>, CallError>,
    Result<Option<Range>, CallError>,
    Result<Vec<Range>, CallError>,
    Result<String, CallError>,
)>;

/// A piece of a string.
type Range = core::ops::Range<usize>;

fn calls_over(regex: &Regex, haystacks: &[&str]) -> Calls {
    let bytes: Vec<&[u8]> = haystacks.iter().map(|hay| hay.as_bytes()).collect();
    let mut scratch = [0; Regex::scratch_words(64)];
    let first = |answer: &Captures| {
        answer
            .matched()
            .map(|matched| matched.then(|| answer.get(0).expect("a match")))
    };
    let mut answers = vec![Captures::default(); bytes.len()];
    let found = regex.find_batch(&bytes, &mut scratch, &mut answers, &mut { u64::MAX });
    assert_eq!(found, Ok(bytes.len()));
    let mut from = vec![Captures::default(); bytes.len()];
    let found = regex.find_batch_from(&bytes, 1, &mut scratch, &mut from, &mut { u64::MAX });
    assert_eq!(found, Ok(bytes.len()));
    let marked = Replacement::new(r"<\&>");
    bytes
        .iter()
        .zip(answers.iter().zip(&from))
        .map(|(hay, (answer, from))| {
            let alone = regex.find(hay, &mut scratch, &mut { u64::MAX });
            let mut budget = u64::MAX;
            let mut matches = regex.matches(hay, 0, &mut scratch, &mut budget);
            let mut every = Ok(Vec::new());
            while let Ok(found) = &mut every {
                match matches.next_match() {
                    Ok(Some(answer)) => found.push(answer.get(0).expect("a match")),
                    Ok(None) => break,
                    Err(error) => every = Err(error),
                }
            }
            let mut out = Vec::new();
            let replaced = marked
                .replace_every(regex, hay, 0, &mut scratch, &mut { u64::MAX }, |piece| {
                    out.extend_from_slice(piece);
                })
                .map(|()| String::from_utf8(out).expect("UTF-8"));
            (
                first(answer),
                alone.and_then(|alone| first(&alone)),
                first(from),
                every,
                replaced,
            )
        })
        .collect()
}

/// `\yphoto\y`, `\m[a-z]+\M` and `(^|/)\y[a-z]+`, with their groups and
/// without, by the classes of `pg_c_utf8`, whose `alnum` goes past ASCII,
/// and by an `alnum` of the letters and digits given over ASCII alone:
/// every call gives each string of ASCII the answer it gives by the
/// classes of `C`; and gives up each string with `é`, `中` or `𝟘` that its
/// search would walk, or answers it with no match, PostgreSQL's answer,
/// alike by every call. `é photo` and `x/é` are given up, the first by
/// every pattern, as each search walks it; `é x`, which lacks `photo`, is
/// answered by `\yphoto\y`'s search of its literal. Within every budget
/// from none up to the whole work, the batch answers its strings from the
/// first as with no bound. The sizing and the write of an answer given up
/// fail with the error of a string given up, and those of the answers
/// kept, packed, write the strings `C`'s answers give, the sizing within
/// every budget up to its whole sizing the strings from the first. By the classes of `C`, and `(^|/)[a-z]+` by those of
/// `pg_c_utf8` and by `alnum` over ASCII alone, which has no bound, no
/// string is given up.
#[test]
fn strings_given_up_past_ascii() {
    let unicode = classes_of("pg_c_utf8");
    let c = c_classes();
    let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    let over_ascii = Classes::new()
        .with_ascii(Class::Alnum, &alnum)
        .expect("within ASCII");
    let wide_classes = [given_of(&unicode), over_ascii];
    let haystacks = [
        "a photo",
        "photos",
        "photo_1 photo",
        "x/abc",
        "",
        "é photo",
        "中 photo.",
        "a 𝟘 photo",
        "é x",
        "x/é",
    ];
    let compiled = |pattern, without_groups: bool, classes: Classes<'_>| {
        let options = Options::new()
            .without_groups(without_groups)
            .classes(classes);
        Regex::with_options(pattern, options).expect("taken")
    };
    for pattern in [r"\yphoto\y", r"\m[a-z]+\M", r"(^|/)\y[a-z]+"] {
        let readings = [false, true]
            .into_iter()
            .flat_map(|without_groups| wide_classes.map(|wide| (without_groups, wide)));
        for (without_groups, wide) in readings {
            let wide = compiled(pattern, without_groups, wide);
            let ascii = compiled(pattern, without_groups, given(&c));
            let (by_wide, by_ascii) = (
                calls_over(&wide, &haystacks),
                calls_over(&ascii, &haystacks),
            );
            for ((hay, wide), ascii) in haystacks.iter().zip(&by_wide).zip(&by_ascii) {
                let at = format!("{pattern:?} on {hay:?}");
                let given_up = matches!(wide.0, Err(CallError::GaveUp));
                if hay.is_ascii() {
                    assert_eq!(wide, ascii, "{at}");
                    continue;
                }
                let none = (
                    Ok(None),
                    Ok(None),
                    Ok(None),
                    Ok(Vec::new()),
                    Ok((*hay).to_string()),
                );
                let up = (
                    Err(CallError::GaveUp),
                    Err(CallError::GaveUp),
                    Err(CallError::GaveUp),
                    Err(CallError::GaveUp),
                    Err(CallError::GaveUp),
                );
                // One rule for every call: the string is walked by each.
                assert_eq!(*wide, if given_up { up } else { none }, "{at}");
                if *hay == "é photo" || (*hay == "x/é" && pattern.starts_with('(')) {
                    assert!(given_up, "{at}");
                }
                if *hay == "é x" && pattern == r"\yphoto\y" {
                    assert!(!given_up, "{at}");
                }
            }
            // The sizing and the write of an answer given up fail; of the
            // answers kept, packed, they write `C`'s strings.
            let bytes: Vec<&[u8]> = haystacks.iter().map(|hay| hay.as_bytes()).collect();
            let mut scratch = [0; Regex::scratch_words(64)];
            let mut answers = vec![Captures::default(); bytes.len()];
            let mut left = u64::MAX;
            wide.find_batch(&bytes, &mut scratch, &mut answers, &mut left)
                .expect("room enough");
            // Within every budget from none up to the whole work, the
            // strings answered from the first, given up or not, as with no
            // bound, and all within the whole.
            let work = u64::MAX - left;
            let mut within = vec![Captures::default(); bytes.len()];
            for budget in 0..=work {
                let answered = wide
                    .find_batch(&bytes, &mut scratch, &mut within, &mut { budget })
                    .expect("room enough");
                assert_eq!(within[..answered], answers[..answered], "{pattern:?}");
                assert!(answered == bytes.len() || budget < work, "{pattern:?}");
            }
            let marked = Replacement::new(r"<\&>");
            assert_eq!(
                marked.length(&bytes, &answers, &mut { u64::MAX }),
                Err(CallError::GaveUp),
                "{pattern:?}"
            );
            let mut buffer = [0; 256];
            let mut ends = [0; 16];
            let write = marked.write(&bytes, &answers, 0, &mut buffer, &mut ends, &mut {
                u64::MAX
            });
            assert_eq!(write, Err(CallError::GaveUp), "{pattern:?}");
            let (kept, answers): (Vec<&[u8]>, Vec<Captures>) = bytes
                .iter()
                .zip(&answers)
                .filter(|(_, answer)| answer.matched().is_ok())
                .unzip();
            let mut left = u64::MAX;
            let (length, sized) = marked
                .length(&kept, &answers, &mut left)
                .expect("no answer given up");
            assert_eq!(sized, kept.len());
            // The sizing of the answers kept within every budget up to its
            // whole: the lengths of the strings sized from the first.
            let lengths: Vec<usize> = kept
                .iter()
                .zip(&answers)
                .map(|(hay, answer)| {
                    let one = marked.length(&[hay], &[*answer], &mut { u64::MAX });
                    one.expect("no answer given up").0
                })
                .collect();
            let sizing = u64::MAX - left;
            for budget in 0..=sizing {
                let (part, sized) = marked
                    .length(&kept, &answers, &mut { budget })
                    .expect("no answer given up");
                assert_eq!(part, lengths[..sized].iter().sum::<usize>(), "{pattern:?}");
                assert!(sized == kept.len() || budget < sizing, "{pattern:?}");
            }
            marked
                .write(&kept, &answers, length, &mut buffer, &mut ends, &mut {
                    u64::MAX
                })
                .expect("a buffer of the length");
            // `C`'s answers of the strings kept, written the same way.
            let mut by_c = vec![Captures::default(); kept.len()];
            ascii
                .find_batch(&kept, &mut scratch, &mut by_c, &mut { u64::MAX })
                .expect("room enough");
            let mut start = 0;
            for ((hay, &end), by_c) in kept.iter().zip(&ends).zip(&by_c) {
                let mut expected = [0; 64];
                let length = marked
                    .length(&[hay], &[*by_c], &mut { u64::MAX })
                    .expect("no answer given up")
                    .0;
                marked
                    .write(&[hay], &[*by_c], length, &mut expected, &mut [0], &mut {
                        u64::MAX
                    })
                    .expect("a buffer of the length");
                let expected = if hay.is_ascii() {
                    &expected[..length]
                } else {
                    hay
                };
                assert_eq!(&buffer[start..end], expected, "{pattern:?} on {hay:?}");
                start = end;
            }
            // By the classes of `C`, none given up.
            for calls in &by_ascii {
                assert!(
                    calls.0.is_ok() && calls.3.is_ok() && calls.4.is_ok(),
                    "{pattern:?}"
                );
            }
        }
    }
    for wide in wide_classes {
        let plain = compiled(r"(^|/)[a-z]+", false, wide);
        assert!(!plain.parsed.past_ascii);
        for calls in calls_over(&plain, &haystacks) {
            assert!(calls.0.is_ok() && calls.1.is_ok() && calls.3.is_ok() && calls.4.is_ok());
        }
    }
}

/// `\yphoto\y` and `\y[0-9]+\y`, with their groups and without them, by
/// the classes of `C` but an `alnum` given over ASCII alone, as Tessera
/// gives it for a bound outside the C character type: every call gives
/// each string of ASCII the answer of the classes of `C`; gives up a
/// string with `é` and `photo`, or `é` and a digit, as each search walks
/// it; and gives a string with `é` and neither no match, or gives it up,
/// alike by every call.
#[test]
fn bounds_by_an_alnum_over_ascii() {
    let c = c_classes();
    let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    let over_ascii = given(&c)
        .with_ascii(Class::Alnum, &alnum)
        .expect("within ASCII");
    let ascii = [
        "a photo",
        "photos 12",
        "photo_1 2photo 34",
        "x-12.5",
        "",
        "_",
    ];
    let up = (
        Err(CallError::GaveUp),
        Err(CallError::GaveUp),
        Err(CallError::GaveUp),
        Err(CallError::GaveUp),
        Err(CallError::GaveUp),
    );
    for (pattern, given_up) in [(r"\yphoto\y", "é photo"), (r"\y[0-9]+\y", "é 12")] {
        for without_groups in [false, true] {
            let options = Options::new().without_groups(without_groups);
            let by_ascii = Regex::with_options(pattern, options.classes(over_ascii));
            let by_ascii = by_ascii.expect("taken");
            let by_c = Regex::with_options(pattern, options.classes(given(&c))).expect("taken");
            assert!(by_ascii.parsed.past_ascii && !by_c.parsed.past_ascii);
            assert_eq!(
                calls_over(&by_ascii, &ascii),
                calls_over(&by_c, &ascii),
                "{pattern:?}"
            );
            let calls = calls_over(&by_ascii, &[given_up, "é x"]);
            assert_eq!(calls[0], up, "{pattern:?} on {given_up:?}");
            let none = (
                Ok(None),
                Ok(None),
                Ok(None),
                Ok(Vec::new()),
                Ok("é x".into()),
            );
            assert!(
                calls[1] == up || calls[1] == none,
                "{pattern:?}: {:?}",
                calls[1]
            );
        }
    }
}

/// `\y` by the classes the fuzz target draws from an empty replacement,
/// each given with no character: `alnum` holds none of the letters and
/// digits, so the bound is refused, where the classes of `C` take it.
#[test]
fn a_bound_by_other_classes() {
    let none: [Vec<(char, char)>; 9] = Default::default();
    let classes = [
        Class::Alnum,
        Class::Alpha,
        Class::Digit,
        Class::Graph,
        Class::Lower,
        Class::Print,
        Class::Punct,
        Class::Space,
        Class::Upper,
    ]
    .into_iter()
    .zip(&none)
    .fold(Classes::new(), |classes, (class, ranges)| {
        classes.with(class, ranges).expect("apart")
    });
    let refusal = refused_with(r"\y", Options::new().classes(classes));
    assert_eq!(verdict(refusal), (RefusalKind::Form, 0, BOUND_NOT_ASCII));
    assert!(Regex::with_options(r"\y", Options::new().classes(given(&c_classes()))).is_ok());
}

#[test]
fn brackets() {
    let class = |pattern| match parse(pattern).unwrap().node {
        Node::Class { ranges, negated } => (ranges, negated),
        other => panic!("{other:?}"),
    };
    assert_eq!(class("[]a]"), (vec![(']', ']'), ('a', 'a')], false));
    assert_eq!(class("[^]a]"), (vec![(']', ']'), ('a', 'a')], true));
    assert_eq!(class("[^-a]"), (vec![('-', '-'), ('a', 'a')], true));
    assert_eq!(class("[^^]"), (vec![('^', '^')], true));
    // The members sorted, and those that overlap or touch joined.
    assert_eq!(class("[a-]"), (vec![('-', '-'), ('a', 'a')], false));
    assert_eq!(class("[--]"), (vec![('-', '-')], false));
    assert_eq!(class("[a-z0-9]"), (vec![('0', '9'), ('a', 'z')], false));
    assert_eq!(class("[ab]"), (vec![('a', 'b')], false));
    assert_eq!(class("[ac]"), (vec![('a', 'a'), ('c', 'c')], false));
    assert_eq!(class("[d-fa-ec]"), (vec![('a', 'f')], false));
    assert_eq!(class("[a-ca-c]"), (vec![('a', 'c')], false));
}

#[test]
fn quantifiers() {
    let repeat = |pattern| match parse(pattern).unwrap().node {
        Node::Repeat { min, max, .. } => (min, max),
        other => panic!("{other:?}"),
    };
    assert_eq!(repeat("a?"), (0, Some(1)));
    assert_eq!(repeat("a*"), (0, None));
    assert_eq!(repeat("a+"), (1, None));
    assert_eq!(repeat("a{0}"), (0, Some(0)));
    assert_eq!(repeat("a{3}"), (3, Some(3)));
    assert_eq!(repeat("a{2,2}"), (2, Some(2)));
    assert_eq!(repeat("a{3,}"), (3, None));
    assert_eq!(repeat("a{10,255}"), (10, Some(255)));
}

fn plain(text: &str) -> Tree {
    Tree::Plain(parse(text).unwrap().node)
}

fn capture(group: u32, tree: Tree) -> Tree {
    Tree::Capture {
        group,
        tree: Box::new(tree),
    }
}

fn concat(left: Tree, right: Tree) -> Tree {
    Tree::Concat(Box::new(left), Box::new(right))
}

fn tree_of(pattern: &str) -> Tree {
    tree(&parse(pattern).unwrap().node)
}

/// A pattern whose 64 literals of 16 bytes make the largest search of
/// the literals a match begins with compiles within the tenth of a
/// second the limits promise, in a build that optimizes.
#[test]
fn the_literals_compile_fast() {
    let started = std::time::Instant::now();
    assert!(Regex::new("[a-h][a-h]cdefghijklmnop").is_ok());
    let elapsed = started.elapsed();
    // Unoptimized, as the packed crate's tests build it, a guard only.
    let most = if cfg!(debug_assertions) { 5_000 } else { 100 };
    assert!(elapsed.as_millis() < most, "{elapsed:?}");
}

/// Sixteen `.` and a space, on which the fuzz target `pattern` once ran
/// past its timeout: refused each way the target compiles it, past the
/// bound of memory of its automata. The time is a guard only:
/// CI's machines are slower than the one the tenth of a second was
/// measured on, and `fuzz.yml` gives the target's timeout its reasons.
#[test]
fn sixteen_dots_are_refused() {
    let pattern = format!("{} ", ".".repeat(16));
    // The rows of ASCII, and those the target draws from an empty
    // replacement, each character its own cases.
    let (of_ascii, own) = (rows(&pattern, ascii), rows(&pattern, |c| (c, c)));
    let readings = [&of_ascii, &own]
        .map(|rows| Options::new().case_insensitive(Cases::new(rows).expect("rows ascending")));
    let most = if cfg!(debug_assertions) {
        30_000
    } else {
        1_000
    };
    for options in [Options::new()].into_iter().chain(readings) {
        for without_groups in [false, true] {
            let started = std::time::Instant::now();
            let refusal = Regex::with_options(&pattern, options.without_groups(without_groups))
                .expect_err("past a limit");
            let elapsed = started.elapsed();
            assert_eq!(refusal.kind(), RefusalKind::Limit, "{refusal}");
            assert!(refusal.reason().starts_with("automata"), "{refusal}");
            assert!(elapsed.as_millis() < most, "{elapsed:?}");
        }
    }
}

#[test]
fn trees() {
    assert_eq!(
        tree_of(r"^https?://(?:www\.)?([^/]+)/.*$"),
        concat(
            plain(r"https?://(?:www\.)?"),
            concat(capture(1, plain("[^/]+")), plain("/.*"))
        )
    );
    // The plain part `a?(?:ab)?` takes `ab` of `abb` by PostgreSQL's
    // rule; its shape is what decides that.
    assert_eq!(
        tree_of("^a?(?:ab)?(b*)$"),
        concat(plain("a?(?:ab)?"), capture(1, plain("b*")))
    );
    assert_eq!(tree_of("((a))"), capture(1, capture(2, plain("a"))));
    assert_eq!(tree_of("(b)"), capture(1, plain("b")));
    assert_eq!(tree_of("a(b)"), concat(plain("a"), capture(1, plain("b"))));
    assert_eq!(
        tree_of("(a)(b)"),
        concat(capture(1, plain("a")), capture(2, plain("b")))
    );
    assert_eq!(
        tree_of("x(a)(b)y"),
        concat(
            plain("x"),
            concat(
                capture(1, plain("a")),
                concat(capture(2, plain("b")), plain("y"))
            )
        )
    );
    // A group that does not capture, with one inside, is its contents'
    // tree, with no node of its own.
    assert_eq!(
        tree_of("(?:a(b)c)d"),
        concat(
            concat(plain("a"), concat(capture(1, plain("b")), plain("c"))),
            plain("d")
        )
    );
    assert_eq!(
        tree_of("(a(b)c)"),
        capture(
            1,
            concat(plain("a"), concat(capture(2, plain("b")), plain("c")))
        )
    );
    assert_eq!(
        tree_of("(a|b)c"),
        concat(capture(1, plain("a|b")), plain("c"))
    );
    assert_eq!(tree_of("a|b"), plain("a|b"));
    assert_eq!(
        tree_of("a(?:(b)c)"),
        concat(plain("a"), concat(capture(1, plain("b")), plain("c")))
    );
    assert_eq!(
        tree_of("(?:(a))(b)"),
        concat(capture(1, plain("a")), capture(2, plain("b")))
    );
    assert_eq!(tree_of("((?:(a)))"), capture(1, capture(2, plain("a"))));
    assert_eq!(
        tree_of("(a)y(b)"),
        concat(
            capture(1, plain("a")),
            concat(plain("y"), capture(2, plain("b")))
        )
    );
    // PostgreSQL keeps a plain part that matches only the empty piece,
    // `a{0}` here, or a `^` or `$` alone that the crate takes apart; the
    // crate keeps the first and drops the others, which divides every
    // match the same.
    assert_eq!(
        tree_of("a{0}(b)"),
        concat(plain("a{0}"), capture(1, plain("b")))
    );
    assert_eq!(
        tree_of("^(a)b$"),
        concat(capture(1, plain("a")), plain("b"))
    );
    // A constraint elsewhere is a plain leaf of the plain run of its
    // branch, as PostgreSQL's `parseqatom` puts it there.
    assert_eq!(
        tree_of("x^(a)"),
        concat(plain("x^"), capture(1, plain("a")))
    );
    assert_eq!(
        tree_of("(^|/)x"),
        concat(capture(1, plain("^|/")), plain("x"))
    );
    assert_eq!(
        tree_of("(a)$b"),
        concat(capture(1, plain("a")), plain("$b"))
    );
    // Without groups, a pattern is one plain part, which no division
    // walks.
    assert_eq!(
        tree(&parse_without_groups("x(a)(b|c)*y").unwrap().node),
        plain("x(?:a)(?:b|c)*y")
    );
}

/// A compiled pattern and a replacement say how much memory they hold:
/// more for a larger one, and a pattern never past the ceiling of 5 MiB
/// its documentation names, at the bound of its automata or with the
/// most literals its searches take, 64 of 16 bytes; a pattern's is that
/// of its parsed pattern and of its engine.
#[test]
fn the_memory_of_a_compiled_pattern() {
    const CEILING: usize = 5 << 20;
    let groups = Regex::new("^a(b(c))(d)$").unwrap();
    assert!(groups.parsed.node.memory_usage() > 0);
    assert_eq!(
        groups.memory_usage(),
        groups.parsed.node.memory_usage() + groups.engine.memory_usage()
    );
    let small = Regex::new("a").unwrap().memory_usage();
    let large = Regex::new(".*a.{0,11}").unwrap().memory_usage();
    let literals = Regex::new("[ab][ab][ab][ab][ab][ab]0123456789abcdefx")
        .unwrap()
        .memory_usage();
    assert!(small > 0);
    assert!(large > small && large > (4 << 20) / 2, "{large}");
    assert!(large < CEILING && literals < CEILING, "{large} {literals}");
    let short = Replacement::new(r"\1").memory_usage();
    let long = Replacement::new(&r"x\1".repeat(100)).memory_usage();
    assert!(short > 0 && long > short, "{short} {long}");
}

/// A parsed pattern's memory is that of its vectors and boxes, exactly.
#[test]
fn the_memory_of_a_parsed_pattern() {
    let node = size_of::<Node>();
    let memory = |pattern: &str| parse(pattern).unwrap().node.memory_usage();
    assert_eq!(memory("a"), 0);
    assert_eq!(memory("a(b)"), 2 * node + node);
    assert_eq!(memory("((a))"), 2 * node);
    assert_eq!(memory("[a-cx]"), 2 * size_of::<(char, char)>());
    // Two branches, the boxes of the count and of the group, and one
    // range of the members joined.
    assert_eq!(
        memory("(?:[ab]){2}|c"),
        2 * node + 2 * node + size_of::<(char, char)>()
    );
}

/// A mapping of case: a character's lower and upper case.
type Mapping = fn(char) -> (char, char);

/// `pattern` compiled without regard to case by `case`, with the rows of
/// its characters and of ASCII, with its groups or without them.
fn folded(pattern: &str, case: Mapping, without_groups: bool) -> Result<Regex, Refusal> {
    let rows = rows(pattern, case);
    let cases = Cases::new(&rows).expect("rows ascending");
    let options = Options::new()
        .without_groups(without_groups)
        .case_insensitive(cases);
    Regex::with_options(pattern, options)
}

/// The characters of `among` that `pattern`, compiled without regard to
/// case by `case`, matches each alone, the same with its groups and
/// without them.
fn matching(pattern: &str, case: Mapping, among: &str) -> String {
    let [with, without] = [false, true].map(|without_groups| {
        let regex = folded(pattern, case, without_groups).expect("a pattern of the forms");
        among
            .chars()
            .filter(|c| {
                let mut scratch = [0; 1];
                regex
                    .find(c.to_string().as_bytes(), &mut scratch, &mut { u64::MAX })
                    .expect("room enough")
                    .matched()
                    == Ok(true)
            })
            .collect::<String>()
    });
    assert_eq!(with, without, "{pattern:?}");
    with
}

/// Rows out of order, or a character twice, are refused; the order is
/// of the characters alone, whatever their cases.
#[test]
fn cases_ascending() {
    assert!(Cases::new(&[]).is_some());
    assert!(Cases::new(&[('a', 'a', 'A')]).is_some());
    assert!(Cases::new(&[('A', 'a', 'A'), ('a', 'a', 'A')]).is_some());
    assert!(Cases::new(&[('a', 'z', 'Z'), ('b', 'a', 'A')]).is_some());
    assert!(Cases::new(&[('a', 'a', 'A'), ('A', 'a', 'A')]).is_none());
    assert!(Cases::new(&[('a', 'a', 'A'), ('a', 'a', 'A')]).is_none());
    let late = [
        ('A', 'a', 'A'),
        ('a', 'a', 'A'),
        ('b', 'b', 'B'),
        ('a', 'a', 'A'),
    ];
    assert!(Cases::new(&late).is_none());
    assert!(Cases::new(&late[..3]).is_some());
}

/// The parts a pattern read without regard to case is folded into, as
/// PostgreSQL's `allcases` and `range` fold it.
#[test]
fn folded_nodes() {
    let node = |pattern: &str| {
        let rows = rows(pattern, ascii);
        let options = Options::new().case_insensitive(Cases::new(&rows).expect("ascending"));
        parse_with(pattern, options).expect("taken").node
    };
    let pair = |lower, upper| Node::Class {
        ranges: vec![(lower, lower), (upper, upper)],
        negated: false,
    };
    assert_eq!(node("a"), pair('a', 'A'));
    assert_eq!(node("A"), pair('a', 'A'));
    // A character that is both its cases stays plain, under `C` one past
    // ASCII too, and so do the characters of escapes.
    assert_eq!(node("1"), Node::Char('1'));
    assert_eq!(node("é"), Node::Char('é'));
    assert_eq!(
        node(r"a\.\n"),
        Node::Concat(vec![pair('a', 'A'), Node::Char('.'), Node::Char('\n')])
    );
    // A single member is its two cases, `^` kept for after; a range is
    // itself and the two cases of each of its characters; the members
    // sorted and joined, as with regard to case.
    assert_eq!(
        node("[^b]"),
        Node::Class {
            ranges: vec![('B', 'B'), ('b', 'b')],
            negated: true,
        }
    );
    assert_eq!(
        node("[a-z]"),
        Node::Class {
            ranges: vec![('A', 'Z'), ('a', 'z')],
            negated: false,
        }
    );
    assert_eq!(
        node("[a-c1]"),
        Node::Class {
            ranges: vec![('1', '1'), ('A', 'C'), ('a', 'c')],
            negated: false,
        }
    );
    // A character whose two cases are one other character stands for
    // that one alone, plain.
    let rows = [('x', 'y', 'y')];
    let options = Options::new().case_insensitive(Cases::new(&rows).expect("ascending"));
    assert_eq!(
        parse_with("x", options).expect("taken").node,
        Node::Char('y')
    );
    // The size of a folded character is one, as written.
    assert_eq!(
        node("[a-c]a{3}").size(),
        parse("[a-c]a{3}").unwrap().node.size()
    );
}

/// By the rules of `C`, an ASCII letter matches its two cases, any other
/// character itself alone.
#[test]
fn folded_by_the_rules_of_c() {
    assert_eq!(matching("a", ascii, "aAbB"), "aA");
    assert_eq!(matching("B", ascii, "aAbB"), "bB");
    assert_eq!(matching("é", ascii, "eEéÉ"), "é");
    assert_eq!(matching("[^A]", ascii, "aAbB"), "bB");
    assert_eq!(matching("[a-c]", ascii, "aAcCdD"), "aAcC");
    assert_eq!(matching("[A-C]", ascii, "aAcCdD"), "aAcC");
    assert_eq!(matching("[aB]", ascii, "aAbBcC"), "aAbB");
    assert_eq!(matching(".", ascii, "aA"), "aA");
    let google = folded("google", ascii, false).unwrap();
    let mut scratch = [0; 1];
    let found = google.find(b"Search GoOgLe", &mut scratch, &mut { u64::MAX });
    assert_eq!(found.unwrap().get(0), Some(7..13));
}

/// By Unicode's simple mappings, as `pg_c_utf8` and ICU map case: a
/// character matches its lower and upper case, and itself only where it
/// is one of them.
#[test]
fn folded_by_unicode_simple_mappings() {
    let kelvin = '\u{212a}';
    assert_eq!(matching("é", simple, "eéÉ"), "éÉ");
    assert_eq!(matching("k", simple, &format!("kK{kelvin}")), "kK");
    assert_eq!(matching("K", simple, &format!("kK{kelvin}")), "kK");
    assert_eq!(
        matching(&kelvin.to_string(), simple, &format!("kK{kelvin}")),
        format!("k{kelvin}")
    );
    assert_eq!(matching("s", simple, "sSſ"), "sS");
    assert_eq!(matching("S", simple, "sSſ"), "sS");
    assert_eq!(matching("ſ", simple, "sSſ"), "Sſ");
    assert_eq!(matching("[ſ]", simple, "sSſ"), "Sſ");
    assert_eq!(matching("σ", simple, "σςΣ"), "σΣ");
    assert_eq!(matching("ς", simple, "σςΣ"), "ςΣ");
    assert_eq!(matching("Σ", simple, "σςΣ"), "σΣ");
    // A range keeps its characters and the cases of each: neither the
    // Kelvin sign nor `ſ`, whose cases are in it.
    assert_eq!(matching("[a-z]", simple, &format!("kKsS{kelvin}ſ")), "kKsS");
}

/// `ǅ`, a letter of title case, is neither its lower case `ǆ` nor its
/// upper case `Ǆ`: written alone or as a single member it does not match
/// itself, and with `^` it matches itself alone. A range of it is beyond
/// the forms, refused both ways.
#[test]
fn folded_title_case() {
    assert_eq!(matching("ǅ", simple, "ǅǆǄ"), "ǆǄ");
    assert_eq!(matching("[ǅ]", simple, "ǅǆǄ"), "ǆǄ");
    assert_eq!(matching("[^ǅ]", simple, "ǅǆǄ"), "ǅ");
    assert_eq!(matching("ǆ", simple, "ǅǆǄ"), "ǆǄ");
    let range = (RefusalKind::Form, 1, "a range the forms leave out");
    assert_eq!(verdict(refused("[ǅ-ǅ]")), range);
    for without_groups in [false, true] {
        let refusal = folded("[ǅ-ǅ]", simple, without_groups).unwrap_err();
        assert_eq!(verdict(refusal), range);
    }
}

/// By a Turkish collation of libc the upper case of `i` is `İ` and the
/// lower case of `I` is `ı`; by Unicode's simple mappings `I` is the upper
/// case of `i` and of `ı`, and `i` the lower case of `I` and of `İ`.
#[test]
fn folded_by_a_turkish_i() {
    let letters = "iIıİ";
    assert_eq!(matching("i", turkish, letters), "iİ");
    assert_eq!(matching("İ", turkish, letters), "iİ");
    assert_eq!(matching("I", turkish, letters), "Iı");
    assert_eq!(matching("ı", turkish, letters), "Iı");
    assert_eq!(matching("[a-z]", turkish, letters), "iİ");
    assert_eq!(matching("[A-Z]", turkish, letters), "Iı");
    assert_eq!(matching("i", simple, letters), "iI");
    assert_eq!(matching("I", simple, letters), "iI");
    assert_eq!(matching("ı", simple, letters), "Iı");
    assert_eq!(matching("İ", simple, letters), "iİ");
}

/// A character the rows lack refuses the pattern where it is read, or
/// where the range that holds it begins, both ways; a reason met before
/// it is given first.
#[test]
fn a_character_the_rows_lack() {
    let lack = "a character whose cases the rows lack";
    let ascii_rows: Vec<_> = ('\u{1}'..='\u{7f}')
        .map(|c| {
            let (lower, upper) = ascii(c);
            (c, lower, upper)
        })
        .collect();
    let without_q: Vec<_> = ascii_rows
        .iter()
        .copied()
        .filter(|row| row.0 != 'q')
        .collect();
    let without_dot: Vec<_> = ascii_rows
        .iter()
        .copied()
        .filter(|row| row.0 != '.')
        .collect();
    for without_groups in [false, true] {
        let options = |rows| {
            Options::new()
                .without_groups(without_groups)
                .case_insensitive(Cases::new(rows).expect("ascending"))
        };
        let refusal =
            |pattern, rows| verdict(Regex::with_options(pattern, options(rows)).unwrap_err());
        assert!(Regex::with_options("cafe", options(&ascii_rows)).is_ok());
        assert_eq!(
            refusal("caf[eé]", &ascii_rows),
            (RefusalKind::Form, 5, lack)
        );
        assert_eq!(refusal("é", &ascii_rows), (RefusalKind::Form, 0, lack));
        assert_eq!(
            refusal("(?:a|é)", &ascii_rows),
            (RefusalKind::Form, 5, lack)
        );
        assert_eq!(refusal("[^é]", &ascii_rows), (RefusalKind::Form, 2, lack));
        assert_eq!(refusal("x[a-z]", &without_q), (RefusalKind::Form, 2, lack));
        assert_eq!(
            refusal("x[^0-9a-z]", &without_q),
            (RefusalKind::Form, 6, lack)
        );
        assert_eq!(refusal(r"a\.", &without_dot), (RefusalKind::Form, 1, lack));
        // `.` folds nothing.
        assert!(Regex::with_options("a.", options(&without_dot)).is_ok());
        assert_eq!(
            refusal("a**é", &ascii_rows),
            (RefusalKind::Form, 2, "a quantifier after a quantifier")
        );
        assert_eq!(refusal("é**", &ascii_rows), (RefusalKind::Form, 0, lack));
    }
}

/// Without regard to case, by rows that hold every character of the
/// pattern, the forms taken and refused are those with regard to case,
/// refused at the same places for the same reasons, both ways.
#[test]
fn forms_without_regard_to_case() {
    for case in [ascii as Mapping, simple, turkish] {
        for pattern in FORMS {
            let regex = folded(pattern, case, false);
            assert_eq!(
                regex.map(|regex| regex.groups()),
                Regex::new(pattern).map(|regex| regex.groups())
            );
            assert_eq!(
                folded(pattern, case, true).map(|regex| regex.groups()),
                Ok(0)
            );
        }
        for (pattern, place, reason) in refusals() {
            let refusal = folded(pattern, case, false).unwrap_err();
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, reason),
                "{pattern:?}"
            );
            if !FOR_GROUPS.contains(&reason) {
                let refusal = folded(pattern, case, true).unwrap_err();
                assert_eq!(
                    verdict(refusal),
                    (RefusalKind::Form, place, reason),
                    "{pattern:?}"
                );
            }
        }
    }
}

/// Without regard to case, the limits of characters, depth, groups and
/// size are met as with regard to case, both ways; the memory of the
/// automata differs, near its bound.
#[test]
fn limits_without_regard_to_case() {
    let long = "a".repeat(MAX_CHARS);
    let deep = |count| format!("{}a{}", "(?:".repeat(count), ")".repeat(count));
    let nested = |count| format!("{}a{}", "(".repeat(count), ")".repeat(count));
    let patterns = [
        long.clone(),
        format!("{long}a"),
        "é".repeat(MAX_CHARS + 1),
        format!("a**{long}"),
        format!("[z-a{long}]"),
        format!("{}(b){{1}}", "a".repeat(996)),
        deep(16),
        deep(17),
        nested(16),
        nested(17),
        "(a)".repeat(32),
        "(a)".repeat(33),
        format!("{}(?:b|(c))", "(a)".repeat(32)),
        "(?:a{100}){100}a".to_string(),
        "(?:a{100}){100}|b".to_string(),
        "(?:ab{100}){100}".to_string(),
        r"(?:a{100}){100}\d".to_string(),
        "(?:(?:a+){100}){51}".to_string(),
        "(?:a{100}){100}".to_string(),
        "(?:.{100}){100}$".to_string(),
    ];
    let outcome =
        |regex: Result<Regex, Refusal>| regex.map(|regex| regex.groups()).map_err(verdict);
    for pattern in &patterns {
        for case in [ascii as Mapping, simple] {
            assert_eq!(
                outcome(folded(pattern, case, false)),
                outcome(Regex::new(pattern)),
                "{pattern:?}"
            );
            assert_eq!(
                outcome(folded(pattern, case, true)),
                outcome(Regex::new_without_groups(pattern)),
                "{pattern:?}"
            );
        }
    }
    // Near the bound of memory: read without regard to case, `ς` stands
    // for `ς` and `Σ`, and `σ` for `σ` and `Σ`, which the automata must
    // tell apart, so the pattern is taken one way and refused the other.
    let sigmas = "(?:ς|σ)*ς(?:ς|σ){14}";
    assert!(Regex::new(sigmas).is_ok());
    assert_eq!(
        verdict(folded(sigmas, simple, false).unwrap_err()),
        (RefusalKind::Limit, 0, PAST_MEMORY)
    );
}

/// A bracket expression of `ranges`, or its complement.
fn class_of(ranges: &[(char, char)], negated: bool) -> Node {
    Node::Class {
        ranges: ranges.to_vec(),
        negated,
    }
}

/// The match of `regex` in `text`, if any, and of its group 1.
fn found_in(
    regex: &Regex,
    text: &str,
) -> (
    Option<std::ops::Range<usize>>,
    Option<std::ops::Range<usize>>,
) {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let answer = regex
        .find(text.as_bytes(), &mut scratch, &mut { u64::MAX })
        .expect("room enough");
    (answer.get(0), answer.get(1))
}

/// Ranges that end before they start, out of order or that overlap are
/// refused; ranges that touch are apart; a class given again is given
/// anew. Over ASCII alone, ranges within U+007F are taken, up to U+007F
/// itself, and a range past it refused, as are ranges out of order; a
/// class given over ASCII alone and then whole is whole, and the mirror.
#[test]
fn classes_ascending_and_apart() {
    let with = |ranges: &[(char, char)]| Classes::new().with(Class::Alpha, ranges).is_some();
    assert!(with(&[]));
    assert!(with(&[('a', 'a')]));
    assert!(with(&[('a', 'b'), ('c', 'd')]));
    assert!(with(&[('a', 'b'), ('x', 'z'), ('é', 'é')]));
    assert!(!with(&[('b', 'a')]));
    assert!(!with(&[('a', 'a'), ('d', 'c')]));
    assert!(!with(&[('d', 'e'), ('a', 'b')]));
    assert!(!with(&[('a', 'a'), ('c', 'c'), ('b', 'b')]));
    assert!(!with(&[('a', 'c'), ('c', 'd')]));
    assert!(!with(&[('a', 'd'), ('b', 'c')]));
    assert!(!with(&[('a', 'b'), ('a', 'b')]));
    // Given empty, then again with digits: the digits.
    let (none, digits) = ([], [('0', '9')]);
    let classes = Classes::new()
        .with(Class::Digit, &none)
        .and_then(|classes| classes.with(Class::Digit, &digits))
        .expect("ascending and apart");
    let regex = Regex::with_options(r"\d+", Options::new().classes(classes)).expect("given");
    assert_eq!(found_in(&regex, "ab123c").0, Some(2..5));
    // Each class is its own: digits given leave the others not given.
    assert_eq!(classes.of(Class::Digit), Some(&digits[..]));
    assert_eq!(classes.of(Class::Alnum), None);
    let ascii = |ranges: &[(char, char)]| {
        Classes::new()
            .with_ascii(Class::Alnum, ranges)
            .is_some_and(|classes| classes.over_ascii(Class::Alnum))
    };
    assert!(ascii(&[]));
    assert!(ascii(&[('0', '9'), ('A', 'Z'), ('a', 'z')]));
    assert!(ascii(&[('\0', '\x7f')]));
    assert!(!ascii(&[('0', '9'), ('a', '\u{80}')]));
    assert!(!ascii(&[('0', '9'), ('é', 'é')]));
    assert!(!ascii(&[('a', 'z'), ('0', '9')]));
    // Over ASCII alone, then whole, and the mirror; the others whole.
    let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    let whole = Classes::new()
        .with_ascii(Class::Alnum, &alnum)
        .and_then(|classes| classes.with(Class::Alnum, &alnum))
        .and_then(|classes| classes.with(Class::Digit, &digits))
        .expect("ascending and apart");
    assert!(!whole.over_ascii(Class::Alnum) && !whole.over_ascii(Class::Digit));
    assert!(Regex::with_options(r"\w", Options::new().classes(whole)).is_ok());
    let over_ascii = whole
        .with_ascii(Class::Alnum, &alnum)
        .expect("within ASCII");
    assert!(over_ascii.over_ascii(Class::Alnum) && !over_ascii.over_ascii(Class::Digit));
    assert!(Regex::with_options(r"\w", Options::new().classes(over_ascii)).is_err());
    assert!(Regex::with_options(r"\d", Options::new().classes(over_ascii)).is_ok());
}

/// `\d`, `\s` and `\w` alone are their classes, `\w` with `_`, and `\D`,
/// `\S` and `\W` the same complemented; inside a bracket expression a
/// class adds its ranges, and a complemented one every character outside
/// its class, beside the other members.
#[test]
fn class_escapes() {
    let c = c_classes();
    let options = Options::new().classes(given(&c));
    let node = |pattern: &str| parse_with(pattern, options).expect("taken").node;
    let digit = [('0', '9')];
    let space = [('\t', '\r'), (' ', ' ')];
    let word = [('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
    for (escape, ranges) in [('d', &digit[..]), ('s', &space), ('w', &word)] {
        let complement = escape.to_ascii_uppercase();
        assert_eq!(node(&format!(r"\{escape}")), class_of(ranges, false));
        assert_eq!(node(&format!(r"\{complement}")), class_of(ranges, true));
        assert_eq!(node(&format!(r"[\{escape}]")), class_of(ranges, false));
        assert_eq!(node(&format!(r"[^\{escape}]")), class_of(ranges, true));
    }
    let not_digit = [('\0', '/'), (':', char::MAX)];
    assert_eq!(node(r"[\D]"), class_of(&not_digit, false));
    assert_eq!(node(r"[^\D]"), class_of(&not_digit, true));
    assert_eq!(node(r"[a\D]"), class_of(&not_digit, false));
    assert_eq!(node(r"[\Da]"), class_of(&not_digit, false));
    assert_eq!(
        node(r"[5\D]"),
        class_of(&[('\0', '/'), ('5', '5'), (':', char::MAX)], false)
    );
    assert_eq!(node(r"[0-9\D]"), class_of(&[('\0', char::MAX)], false));
    assert_eq!(node(r"[\s\S]"), class_of(&[('\0', char::MAX)], false));
    let not_word = [
        ('\0', '/'),
        (':', '@'),
        ('[', '^'),
        ('`', '`'),
        ('{', char::MAX),
    ];
    assert_eq!(node(r"[\W]"), class_of(&not_word, false));
    assert_eq!(
        node(r"[\W_]"),
        class_of(
            &[('\0', '/'), (':', '@'), ('[', '`'), ('{', char::MAX)],
            false
        )
    );
    let word_dot_dash = [('-', '.'), ('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
    assert_eq!(node(r"[\w.-]"), class_of(&word_dot_dash, false));
    assert_eq!(
        node(r"[\d\s]"),
        class_of(&[('\t', '\r'), (' ', ' '), ('0', '9')], false)
    );
    assert_eq!(
        node(r"\d+"),
        Node::Repeat {
            node: Box::new(class_of(&digit, false)),
            min: 1,
            max: None,
        }
    );
    assert_eq!(
        node(r"(\w)x"),
        Node::Concat(vec![
            Node::Group {
                capture: Some(1),
                node: Box::new(class_of(&word, false)),
            },
            Node::Char('x'),
        ])
    );
    // A complement that ends before the surrogates and one after them.
    let cjk = [('\u{4e00}', '\u{d7ff}')];
    let classes = Classes::new().with(Class::Digit, &cjk).expect("apart");
    let around = parse_with(r"[\D]", Options::new().classes(classes)).expect("taken");
    assert_eq!(
        around.node,
        class_of(&[('\0', '\u{4dff}'), ('\u{e000}', char::MAX)], false)
    );
    // The other escapes of a letter stay refused, alone and inside.
    for (pattern, place) in [(r"\x", 0), (r"\B", 0), (r"[\x]", 1), (r"[\n]", 1)] {
        let refusal = Regex::with_options(pattern, options).expect_err("refused");
        assert_eq!(refusal.kind(), RefusalKind::Form, "{pattern:?}");
        assert_eq!(refusal.place(), place, "{pattern:?}");
    }
}

/// The fourteen names PostgreSQL knows, inside a bracket expression, by
/// the classes of `C`: the nine of the collation as given, `word` as
/// `alnum` and `_`, and the four PostgreSQL fixes; several, beside other
/// members, joined.
#[test]
fn class_names() {
    let c = c_classes();
    let options = Options::new().classes(given(&c));
    let node = |pattern: &str| parse_with(pattern, options).expect("taken").node;
    let names: [(&str, &[(char, char)]); 14] = [
        ("alnum", &[('0', '9'), ('A', 'Z'), ('a', 'z')]),
        ("alpha", &[('A', 'Z'), ('a', 'z')]),
        ("ascii", &[('\0', '\x7f')]),
        ("blank", &[('\t', '\t'), (' ', ' ')]),
        ("cntrl", &[('\0', '\x1f'), ('\x7f', '\u{9f}')]),
        ("digit", &[('0', '9')]),
        ("graph", &[('!', '~')]),
        ("lower", &[('a', 'z')]),
        ("print", &[(' ', '~')]),
        ("punct", &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')]),
        ("space", &[('\t', '\r'), (' ', ' ')]),
        ("upper", &[('A', 'Z')]),
        ("xdigit", &[('0', '9'), ('A', 'F'), ('a', 'f')]),
        ("word", &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')]),
    ];
    for (name, ranges) in names {
        assert_eq!(
            node(&format!("[[:{name}:]]")),
            class_of(ranges, false),
            "{name}"
        );
        assert_eq!(
            node(&format!("[^[:{name}:]]")),
            class_of(ranges, true),
            "{name}"
        );
    }
    assert_eq!(
        node("[[:alpha:][:digit:]_]"),
        class_of(&[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')], false)
    );
    assert_eq!(
        node("[x[:upper:]a-f[:digit:]-]"),
        class_of(
            &[('-', '-'), ('0', '9'), ('A', 'Z'), ('a', 'f'), ('x', 'x')],
            false
        )
    );
    assert_eq!(
        node("^[[:blank:]]*([[:xdigit:]]+)$"),
        Node::Concat(vec![
            Node::Repeat {
                node: Box::new(class_of(names[3].1, false)),
                min: 0,
                max: None,
            },
            Node::Group {
                capture: Some(1),
                node: Box::new(Node::Repeat {
                    node: Box::new(class_of(names[12].1, false)),
                    min: 1,
                    max: None,
                }),
            },
        ])
    );
}

/// `ascii`, `blank`, `cntrl` and `xdigit` are PostgreSQL's whatever the
/// collation: `Regex::new` and `Regex::new_without_groups` take them, and
/// every reading reads them alike, with classes or none and without
/// regard to case, not folded; a class of the collation, `\d` or
/// `[[:alpha:]]`, they refuse.
#[test]
fn the_fixed_classes() {
    let c = c_classes();
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    for name in ["ascii", "blank", "cntrl", "xdigit"] {
        let pattern = format!("[[:{name}:]]+");
        let plain = parse(&pattern).expect("taken");
        assert_eq!(parse_without_groups(&pattern), Ok(plain.clone()));
        for options in [
            Options::new().classes(given(&c)),
            Options::new().case_insensitive(cases),
            Options::new().case_insensitive(cases).classes(given(&c)),
        ] {
            assert_eq!(parse_with(&pattern, options), Ok(plain.clone()), "{name}");
        }
    }
    let blank = Regex::new("[[:blank:]]+").expect("taken");
    assert_eq!(found_in(&blank, "a \t\nb").0, Some(1..3));
    let digits = Regex::new_without_groups("[[:xdigit:]]{2}").expect("taken");
    assert_eq!(found_in(&digits, "xyF0").0, Some(2..4));
    let cntrl = Regex::new("[[:cntrl:]]").expect("taken");
    assert_eq!(found_in(&cntrl, "a\u{85}").0, Some(1..3));
    assert_eq!(found_in(&cntrl, "a\u{a0}").0, None);
    let ascii = Regex::new("[^[:ascii:]]").expect("taken");
    assert_eq!(found_in(&ascii, "a\u{7f}é").0, Some(2..4));
    for (pattern, place) in [(r"\d", 0), ("[[:alpha:]]", 1)] {
        for compiled in [Regex::new(pattern), Regex::new_without_groups(pattern)] {
            let refusal = compiled.expect_err("refused");
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, NOT_GIVEN),
                "{pattern:?}"
            );
        }
    }
}

/// Without regard to case `upper` and `lower` read `alpha`, and a class's
/// characters are not folded, as PostgreSQL's `cclasscvec` builds them:
/// the rows need not hold them; the other members fold as before.
#[test]
fn classes_without_regard_to_case() {
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    let (upper, lower, alpha, alnum) = (
        [('A', 'A')],
        [('z', 'z')],
        [('b', 'b')],
        [('5', '5'), ('b', 'b')],
    );
    let classes = Classes::new()
        .with(Class::Upper, &upper)
        .and_then(|classes| classes.with(Class::Lower, &lower))
        .and_then(|classes| classes.with(Class::Alpha, &alpha))
        .and_then(|classes| classes.with(Class::Alnum, &alnum))
        .expect("apart");
    let with = |pattern: &str| {
        parse_with(pattern, Options::new().classes(classes))
            .expect("taken")
            .node
    };
    let without = |pattern: &str| {
        parse_with(
            pattern,
            Options::new().classes(classes).case_insensitive(cases),
        )
        .expect("taken")
        .node
    };
    assert_eq!(with("[[:upper:]]"), class_of(&upper, false));
    assert_eq!(with("[^[:lower:]]"), class_of(&lower, true));
    assert_eq!(without("[[:upper:]]"), class_of(&alpha, false));
    assert_eq!(without("[^[:lower:]]"), class_of(&alpha, true));
    assert_eq!(without("[[:alpha:]]"), class_of(&alpha, false));
    assert_eq!(
        without(r"\w"),
        class_of(&[('5', '5'), ('_', '_'), ('b', 'b')], false)
    );
    assert_eq!(
        without(r"[a\w]"),
        class_of(&[('5', '5'), ('A', 'A'), ('_', '_'), ('a', 'b')], false)
    );
    // `upper` alone given: taken with regard to case, refused without it,
    // which reads `alpha`; and the reverse.
    let only_upper = Classes::new().with(Class::Upper, &upper).expect("apart");
    let only_alpha = Classes::new().with(Class::Alpha, &alpha).expect("apart");
    assert!(Regex::with_options("[[:upper:]]", Options::new().classes(only_upper)).is_ok());
    let refusal = Regex::with_options(
        "x[[:upper:]]",
        Options::new().classes(only_upper).case_insensitive(cases),
    )
    .expect_err("alpha not given");
    assert_eq!(verdict(refusal), (RefusalKind::Form, 2, NOT_GIVEN));
    let refusal = Regex::with_options("x[[:lower:]]", Options::new().classes(only_alpha))
        .expect_err("lower not given");
    assert_eq!(verdict(refusal), (RefusalKind::Form, 2, NOT_GIVEN));
    let lowered = Options::new().classes(only_alpha).case_insensitive(cases);
    let regex = Regex::with_options("[[:lower:]]", lowered).expect("alpha given");
    assert_eq!(found_in(&regex, "Bb").0, Some(1..2));
    // `é`, a class's character that the rows of ASCII lack: taken, and
    // not folded, so `É` is not matched.
    let accented = [('é', 'é')];
    let classes = Classes::new().with(Class::Alpha, &accented).expect("apart");
    let regex = Regex::with_options(
        "[[:alpha:]]",
        Options::new().classes(classes).case_insensitive(cases),
    )
    .expect("taken");
    assert_eq!(found_in(&regex, "Éé").0, Some(2..4));
}

/// A class given with no character: a bracket expression of it alone is
/// taken and matches nothing, complemented everything; the `]` after it
/// closes its bracket expression and a `-` after it is no member, as
/// PostgreSQL tells the first member by its place.
#[test]
fn classes_given_empty() {
    let none = [];
    let classes = Classes::new()
        .with(Class::Upper, &none)
        .and_then(|classes| classes.with(Class::Digit, &none))
        .expect("apart");
    let options = Options::new().classes(classes);
    for without_groups in [false, true] {
        let compile =
            |pattern: &str| Regex::with_options(pattern, options.without_groups(without_groups));
        for pattern in ["[[:upper:]]", r"\d", r"[\d]", r"[\d[:upper:]]+"] {
            let regex = compile(pattern).expect("taken");
            for text in ["", "A", "a", "5", "AZ09"] {
                assert_eq!(found_in(&regex, text).0, None, "{pattern:?} on {text:?}");
            }
            let (mut scratch, mut budget) = ([0; 1], u64::MAX);
            let mut matches = regex.matches(b"A5", 0, &mut scratch, &mut budget);
            assert_eq!(matches.next_match(), Ok(None), "{pattern:?}");
        }
        for pattern in ["[^[:upper:]]", r"\D", r"[x\D]"] {
            let regex = compile(pattern).expect("taken");
            assert_eq!(found_in(&regex, "A5").0, Some(0..1), "{pattern:?}");
        }
        let regex = compile("a[[:upper:]]*b").expect("taken");
        assert_eq!(found_in(&regex, "xab").0, Some(1..3));
        for (pattern, place, reason) in [
            (r"[\d]x]", 5, "a character the forms leave out"),
            ("[[:upper:]]x]", 12, "a character the forms leave out"),
            ("[[:upper:]-a]", 10, "a - the forms leave out"),
            (r"[\d-a]", 3, "a - the forms leave out"),
            (r"[^\d-a]", 4, "a - the forms leave out"),
        ] {
            let refusal = compile(pattern).expect_err("refused");
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, reason),
                "{pattern:?}"
            );
        }
        for (pattern, text) in [("[[:upper:]-]", "-"), (r"[-\d]", "-"), (r"[^]\d]", "x")] {
            let regex = compile(pattern).expect("taken");
            assert_eq!(found_in(&regex, text).0, Some(0..1), "{pattern:?}");
        }
    }
    let regex = Regex::with_options(r"x(\d?)y", options).expect("taken");
    assert_eq!(found_in(&regex, "xy"), (Some(0..2), Some(1..1)));
}

/// With the classes of `C`, every pattern refused for another reason than
/// a class or the characters of a bound of a word not given is refused at
/// the same place for the same reason,
/// with its groups and without them, with regard to case and without it:
/// a class at an end of a range, another name, `[.`, `[=` and any other
/// `\` in a bracket expression among them; a class not given is refused
/// where it is met, after the reasons met before it.
#[test]
fn refusals_with_classes() {
    let c = c_classes();
    for (pattern, place, reason) in refusals() {
        if reason == NOT_GIVEN || reason == BOUND_NOT_GIVEN {
            continue;
        }
        let rows = rows(pattern, ascii);
        let cases = Cases::new(&rows).expect("ascending");
        let plain = Options::new().classes(given(&c));
        for options in [plain, plain.case_insensitive(cases)] {
            let refusal = Regex::with_options(pattern, options).expect_err("refused");
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, reason),
                "{pattern:?}"
            );
            if !FOR_GROUPS.contains(&reason) {
                let refusal = Regex::with_options(pattern, options.without_groups(true))
                    .expect_err("refused");
                assert_eq!(
                    verdict(refusal),
                    (RefusalKind::Form, place, reason),
                    "{pattern:?}"
                );
            }
        }
    }
    let dash = "a - the forms leave out";
    let range = "a range the forms leave out";
    let options = Options::new().classes(given(&c));
    for (pattern, place, reason) in [
        (r"[\w-z]", 3, dash),
        (r"[\D-a]", 3, dash),
        ("[[:alpha:]-z]", 10, dash),
        (r"[a-\d]", 1, range),
        ("[a-[:alpha:]]", 1, range),
    ] {
        let refusal = Regex::with_options(pattern, options).expect_err("refused");
        assert_eq!(
            verdict(refusal),
            (RefusalKind::Form, place, reason),
            "{pattern:?}"
        );
    }
    // `alnum` given over ASCII alone, which a bound alone reads: refused
    // where a form reads it past ASCII, with its groups and without them,
    // with regard to case and without it; read by a bound, taken.
    let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    let over_ascii = given(&c)
        .with_ascii(Class::Alnum, &alnum)
        .expect("within ASCII");
    let rows = rows("", ascii);
    let plain = Options::new().classes(over_ascii);
    let cased = plain.case_insensitive(Cases::new(&rows).expect("ascending"));
    for options in [plain, cased, plain.without_groups(true)] {
        for (pattern, place) in [
            (r"\w", 0),
            (r"a\W+", 1),
            ("[[:alnum:]]", 1),
            (r"[^\w]", 2),
            ("x[[:word:]_]", 2),
            (r"\y\w+\y", 2),
        ] {
            let refusal = Regex::with_options(pattern, options).expect_err("refused");
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Form, place, OVER_ASCII_READ),
                "{pattern:?}"
            );
        }
        for pattern in [r"\yphoto\y", r"\m[a-z]+\M", r"[[:<:]]\d", r"\Y\s"] {
            assert!(Regex::with_options(pattern, options).is_ok(), "{pattern:?}");
        }
    }
    // A class not given, after the reasons met before it.
    let digits = [('0', '9')];
    let options =
        Options::new().classes(Classes::new().with(Class::Digit, &digits).expect("apart"));
    for (pattern, place, reason) in [
        (r"\d\s", 2, NOT_GIVEN),
        (r"[\d[:space:]]", 3, NOT_GIVEN),
        (r"[^\d\W]", 4, NOT_GIVEN),
        (r"a**\s", 2, "a quantifier after a quantifier"),
        (r"\s**", 0, NOT_GIVEN),
        (r"[\s", 1, NOT_GIVEN),
        (r"[\d", 0, "a bracket expression not closed"),
    ] {
        let refusal = Regex::with_options(pattern, options).expect_err("refused");
        assert_eq!(
            verdict(refusal),
            (RefusalKind::Form, place, reason),
            "{pattern:?}"
        );
    }
}

/// The ranges of `count` characters of four bytes from `from`, one apart.
fn spaced(from: u32, count: u32) -> Vec<(char, char)> {
    (0..count)
        .map(|at| {
            let c = char::from_u32(from + 2 * at).expect("a character");
            (c, c)
        })
        .collect()
}

/// The bracket expressions and class escapes of a pattern hold at most
/// 16 384 ranges in all, as the parser keeps them: a pattern at the
/// limit is taken, and one past it refused as past a limit, at the class
/// whose ranges pass it, alone or joined with those before them, or at
/// the bracket expression whose other members do; ranges that a bracket
/// expression joins count once. Each range weighs one sequence of UTF-8
/// at least, so a pattern that names a class reaches the limit within
/// the measure only where the ranges weigh nothing or join: under `{0}`,
/// or a class and its complement in one bracket expression; read so, it
/// is taken within the memory `Regex::memory_usage` documents. Read once,
/// it is refused by the measure.
#[test]
fn the_limit_of_ranges() {
    let limit = |place| (RefusalKind::Limit, place, "ranges past 16 384");
    let most = MAX_RANGES as u32;
    let (at_most, past) = (spaced(0x1_0000, most), spaced(0x1_0000, most + 1));
    let less = spaced(0x1_0000, most - 1);
    // Two classes of half as many, apart from each other.
    let (half, other_half) = (spaced(0x1_0000, most / 2), spaced(0x2_0000, most / 2));
    let half_past = spaced(0x2_0000, most / 2 + 1);
    // `a` and one range fewer than the limit: as many as it, and one
    // more where `a` is folded.
    let mut with_a = vec![('a', 'a')];
    with_a.extend(&less);
    // `alnum` with `_` among its ranges, which `word` counts once more.
    let mut with_underscore = vec![('_', '_')];
    with_underscore.extend(&less);
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    fn classes<'a>(digits: &'a [(char, char)], spaces: &'a [(char, char)]) -> Options<'a> {
        let classes = Classes::new().with(Class::Digit, digits).expect("apart");
        Options::new().classes(classes.with(Class::Space, spaces).expect("apart"))
    }
    fn alnum(ranges: &[(char, char)]) -> Options<'_> {
        Options::new().classes(Classes::new().with(Class::Alnum, ranges).expect("apart"))
    }
    for without_groups in [false, true] {
        let taken = |pattern: &str, options: Options<'_>| {
            Regex::with_options(pattern, options.without_groups(without_groups))
                .unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"))
        };
        let refused = |pattern: &str, options: Options<'_>| {
            verdict(
                Regex::with_options(pattern, options.without_groups(without_groups))
                    .expect_err("refused"),
            )
        };
        let regex = taken(r"^x\d{0}$", classes(&at_most, &[]));
        assert_eq!(found_in(&regex, "x").0, Some(0..1));
        assert!(regex.memory_usage() <= 5 << 20, "{}", regex.memory_usage());
        assert_eq!(
            refused(r"^\d$", classes(&at_most, &[])),
            (RefusalKind::Limit, 0, PAST_MEASURE)
        );
        assert_eq!(refused(r"^\d$", classes(&past, &[])), limit(1));
        assert_eq!(refused(r"x[\d]", classes(&past, &[])), limit(2));
        assert_eq!(refused("x[a[:digit:]]", classes(&past, &[])), limit(3));
        // A complement holds one range more at most.
        taken(r"^x\D{0}$", classes(&less, &[]));
        assert_eq!(refused(r"\D", classes(&at_most, &[])), limit(0));
        assert_eq!(refused(r"x[a\D]", classes(&at_most, &[])), limit(3));
        // `word` counts `_` beside `alnum`, before they are read, even
        // where `alnum` holds it and the join would hold the limit.
        taken(r"^x\w{0}$", alnum(&less));
        assert_eq!(refused(r"^\w$", alnum(&at_most)), limit(1));
        assert_eq!(refused(r"^\w$", alnum(&with_underscore)), limit(1));
        assert_eq!(refused("^[[:word:]]$", alnum(&with_underscore)), limit(2));
        taken("^x[[:alnum:]]{0}$", alnum(&with_underscore));
        // Two classes: apart, and in a bracket expression joined after
        // each, refused at the one that passes the limit.
        taken(r"^x\d{0}\s{0}$", classes(&half, &other_half));
        assert_eq!(refused(r"^\d\s$", classes(&half, &half_past)), limit(3));
        taken(r"^x[\d\s]{0}$", classes(&half, &other_half));
        assert_eq!(refused(r"^[\d\s]$", classes(&half, &half_past)), limit(4));
        // The same class twice in a bracket expression counts once, and
        // twice apart.
        taken(r"^x[\d\d]{0}$", classes(&at_most, &[]));
        assert_eq!(refused(r"\d|\d", classes(&half_past, &[])), limit(3));
        // A class and its complement join into one range.
        taken(r"^[\d\D]$", classes(&less, &[]));
        // The other members of a bracket expression, at its end.
        taken(r"^x\s{0}[a]$", classes(&[], &less));
        assert_eq!(refused(r"^\s[a]$", classes(&[], &at_most)), limit(3));
        // Folded, `a` is `a` and `A`: one range past the limit.
        taken(r"^x[a\d]{0}$", classes(&with_a, &[]));
        let folded = classes(&with_a, &[]).case_insensitive(cases);
        assert_eq!(refused(r"^[a\d]$", folded), limit(3));
        // Today's patterns, of 1 000 characters, come nowhere near.
        let folded = format!("[{}]", "a-z".repeat(332));
        taken(&folded, Options::new());
        taken(&folded, Options::new().case_insensitive(cases));
    }
}

/// A class of a caller's whose ranges pass the limit by far is refused
/// as past the limit where it is named, the class's `\` or `[`: half a
/// million ranges named by `\d`, and by a bracket expression of 499
/// `\W`. That no copy of them is made first, the test of allocations
/// shows (`tests/alloc.rs`, `a_huge_class_is_not_copied`).
#[test]
fn a_huge_class() {
    let huge = spaced(0x1_0000, 500_000);
    let many = format!("[{}]", r"\W".repeat(499));
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    for (class, pattern, place) in [
        (Class::Digit, r"x\d", 1),
        (Class::Digit, r"x[\d]", 2),
        (Class::Alnum, many.as_str(), 1),
    ] {
        let classes = Classes::new().with(class, &huge).expect("apart");
        let options = Options::new().classes(classes);
        for options in [
            options,
            options.without_groups(true),
            options.case_insensitive(cases),
        ] {
            let refusal = Regex::with_options(pattern, options).expect_err("past the limit");
            assert_eq!(
                verdict(refusal),
                (RefusalKind::Limit, place, "ranges past 16 384"),
                "{pattern:?}"
            );
        }
    }
}

/// The name of a class is read through the limit of characters: one
/// that passes the 1 000th character is refused there, as past the limit,
/// and one that ends at it is taken.
#[test]
fn a_class_name_at_the_limit_of_characters() {
    let at_the_limit = format!("{}[[:ascii:]]", "a".repeat(989));
    assert_eq!(at_the_limit.chars().count(), MAX_CHARS);
    assert!(Regex::new(&at_the_limit).is_ok());
    for before in [990, 992, 994] {
        let pattern = format!("{}[[:ascii:]]", "a".repeat(before));
        assert_eq!(
            verdict(refused(&pattern)),
            (RefusalKind::Limit, MAX_CHARS, "more than 1 000 characters"),
            "{before}"
        );
    }
}

/// The ranges of a class, ascending and apart.
type Ranges = Vec<(char, char)>;

/// The classes PostgreSQL master gives under `collation`, read from the
/// file of `tests/data/` that `pg-regex-check classes` wrote: the nine
/// classes of the collation, each ascending and apart.
fn classes_of(collation: &str) -> BTreeMap<String, Ranges> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(format!("classes-{collation}.txt"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let mut classes: BTreeMap<String, Ranges> = BTreeMap::new();
    let mut named = None;
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let character = |field: &str| {
            u32::from_str_radix(field, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or_else(|| panic!("{path:?}: {line:?}"))
        };
        match fields[..] {
            ["collation", name] => assert!(named.replace(name).is_none(), "{path:?}"),
            [class, first, last] => {
                let (first, last) = (character(first), character(last));
                let ranges = classes.entry(class.into()).or_default();
                let after = ranges.last().map_or(0, |&(_, end)| u32::from(end) + 2);
                assert!(
                    first <= last && u32::from(first) >= after,
                    "{path:?}: {line:?}"
                );
                ranges.push((first, last));
            }
            _ => panic!("{path:?}: {line:?}"),
        }
    }
    assert_eq!(named, Some(collation), "{path:?}");
    let names: Vec<&str> = classes.keys().map(String::as_str).collect();
    let nine = [
        "alnum", "alpha", "digit", "graph", "lower", "print", "punct", "space", "upper",
    ];
    assert_eq!(names, nine, "{path:?}");
    classes
}

/// The nine classes of `classes`, as [`classes_of`] reads them, given.
fn given_of(classes: &BTreeMap<String, Ranges>) -> Classes<'_> {
    classes
        .iter()
        .fold(Classes::new(), |given, (name, ranges)| {
            let class = match name.as_str() {
                "alnum" => Class::Alnum,
                "alpha" => Class::Alpha,
                "digit" => Class::Digit,
                "graph" => Class::Graph,
                "lower" => Class::Lower,
                "print" => Class::Print,
                "punct" => Class::Punct,
                "space" => Class::Space,
                _ => Class::Upper,
            };
            given.with(class, ranges).expect("ascending and apart")
        })
}

/// `ranges` and `more`, sorted and joined as the parser keeps the members
/// of a bracket expression.
fn joined(ranges: &[(char, char)], more: &[(char, char)]) -> Ranges {
    let mut all: Ranges = ranges.iter().chain(more).copied().collect();
    all.sort_unstable();
    all.dedup_by(|next, last| {
        let joined = u32::from(next.0) <= u32::from(last.1) + 1;
        if joined {
            last.1 = last.1.max(next.1);
        }
        joined
    });
    all
}

fn repeat(node: Node, min: u32, max: Option<u32>) -> Node {
    Node::Repeat {
        node: Box::new(node),
        min,
        max,
    }
}

fn plus(node: Node) -> Node {
    repeat(node, 1, None)
}

fn star(node: Node) -> Node {
    repeat(node, 0, None)
}

/// A group that does not capture.
fn uncaptured(node: Node) -> Node {
    Node::Group {
        capture: None,
        node: Box::new(node),
    }
}

/// The groups that capture in `node`.
fn captured(node: &Node) -> u32 {
    match node {
        Node::Char(_) | Node::Any | Node::Class { .. } | Node::Constraint(_) => 0,
        Node::Concat(nodes) | Node::Alt(nodes) => nodes.iter().map(captured).sum(),
        Node::Group { capture, node } => u32::from(capture.is_some()) + captured(node),
        Node::Repeat { node, .. } => captured(node),
    }
}

/// The measure of a pattern that names a class, by classes of Unicode's
/// size, those PostgreSQL gives: its size with each class weighing the
/// sequences of UTF-8 bytes it compiles to and `+`, `*` and `{n,}` the
/// copies their automaton holds, its copies counted wherever they stand,
/// and refused past its limit at 0, once the whole pattern is read and
/// before any automaton; at the limit, taken.
#[test]
fn the_measure_of_classes() {
    let past = (RefusalKind::Limit, 0, PAST_MEASURE);
    for collation in ["pg_c_utf8", "pg_unicode_fast", "und-x-icu"] {
        let classes = classes_of(collation);
        let given = Classes::new()
            .with(Class::Alnum, &classes["alnum"])
            .and_then(|given| given.with(Class::Digit, &classes["digit"]))
            .expect("ascending and apart");
        let options = Options::new().classes(given);
        let measure = |pattern: &str| {
            let (parsed, named) = parse_unmeasured(pattern, options).expect("read");
            assert!(named, "{pattern:?}");
            parsed.node.measure()
        };
        let word = joined(&classes["alnum"], &[('_', '_')]);
        let (w, d) = (measure(r"\w"), measure(r"\d"));
        // Some 900 sequences of UTF-8 for some 750 ranges.
        assert!(w > word.len() as u64, "{collation}");
        // Eight copies of `\w`, however written, and twelve.
        for pattern in [
            r"\w{1,8}$",
            r"\w{1,4}\w{0,4}$",
            r"\w\w?\w?\w?\w?\w?\w?\w?$",
            r"\w\w\w\w\w\w\w\w$",
            r"\w{1,8}",
        ] {
            assert_eq!(measure(pattern), 8 * w, "{collation} {pattern:?}");
            assert_eq!(verdict(refused_with(pattern, options)), past, "{pattern:?}");
        }
        assert_eq!(measure(r"\w{1,6}\w{1,6}$"), 12 * w);
        // `+`, `*` and `{2,}` count the copies their automaton holds; the
        // branches of `|` add up, an overlap twice.
        assert_eq!(measure(r"\w+"), w);
        assert_eq!(measure(r"\w*"), w);
        assert_eq!(measure(r"\w{2,}"), 2 * w);
        assert_eq!(measure(r"(?:\w|\d)"), w + d);
        // Five copies are within the limit, and read; six past it.
        assert!(5 * w <= MAX_MEASURE && 6 * w > MAX_MEASURE, "{collation}");
        assert!(parse_with(r"\w{1,5}$", options).is_ok(), "{collation}");
        assert_eq!(verdict(refused_with(r"\w{1,6}$", options)), past);
        // The class of words cut in seven branches, as `regex-syntax` joins
        // them back, measures what the class measures.
        let cut = Node::Group {
            capture: None,
            node: Box::new(Node::Alt(
                word.chunks(word.len().div_ceil(7))
                    .map(|ranges| Node::Class {
                        ranges: ranges.to_vec(),
                        negated: false,
                    })
                    .collect(),
            )),
        };
        assert_eq!(repeat(cut, 1, Some(8)).measure(), 8 * w);
    }
    // The classes of `C` are of ASCII: `\w` of 4 sequences.
    let c = c_classes();
    let options = Options::new().classes(given(&c));
    let (parsed, _) = parse_unmeasured(r"\w{1,20}$", options).expect("read");
    assert_eq!(parsed.node.measure(), 80);
    assert!(parse_with(r"\w{1,20}$", options).is_ok());
    // At the limit, `\d` of one sequence 5 000 times, taken; one more,
    // refused.
    let at_the_limit = r"^(?:\d{250}){20}";
    let (parsed, _) = parse_unmeasured(at_the_limit, options).expect("read");
    assert_eq!(parsed.node.measure(), MAX_MEASURE);
    assert!(Regex::with_options(at_the_limit, options).is_ok());
    let one_more = format!(r"{at_the_limit}\d");
    assert_eq!(verdict(refused_with(&one_more, options)), past);
}

/// The measure is met last: a pattern that names a class past both the
/// size and the measure is refused for its size, and one past the measure
/// with a form not taken after it for the form, where it is.
#[test]
fn the_measure_is_met_last() {
    let c = c_classes();
    let options = Options::new().classes(given(&c));
    assert_eq!(
        verdict(refused_with(r"(?:\d{100}){101}", options)),
        (RefusalKind::Limit, 0, "a size past 10 000")
    );
    assert_eq!(
        verdict(refused_with(r"(?:\d{250}){21}", options)),
        (RefusalKind::Limit, 0, PAST_MEASURE)
    );
    let refusal = refused_with(r"(?:\d{250}){21}a**", options);
    assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 17));
}

/// A pattern that names no class keeps the limit of size alone, whatever
/// its measure: one of size 10 000 whose bracket expressions hold two
/// ranges is taken, and so is one whose letters, read without regard to
/// case, are classes of two ranges; the same pattern naming one of the
/// fixed classes, which `Regex::new` takes, is refused by the measure.
#[test]
fn the_measure_of_a_pattern_naming_no_class() {
    let two = "^(?:[ac]{100}){100}";
    let (parsed, named) = parse_unmeasured(two, Options::new()).expect("read");
    assert!(!named);
    assert_eq!(
        (parsed.node.size(), parsed.node.measure()),
        (MAX_SIZE, 2 * MAX_SIZE)
    );
    assert!(Regex::new(two).is_ok());
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    let folded = Options::new().case_insensitive(cases);
    let (parsed, named) = parse_unmeasured("^(?:a{100}){100}", folded).expect("read");
    assert!(!named);
    assert_eq!(parsed.node.measure(), 2 * MAX_SIZE);
    assert!(parse_with("^(?:a{100}){100}", folded).is_ok());
    for named in ["^(?:[[:xdigit:]]{100}){100}", "^(?:[a[:blank:]]{100}){100}"] {
        assert_eq!(
            verdict(refused(named)),
            (RefusalKind::Limit, 0, PAST_MEASURE),
            "{named:?}"
        );
    }
}

/// The weighings of the measure: a class by its ranges or by the
/// sequences of UTF-8 bytes it compiles to, its complement's where it is
/// negated, and `+`, `*` and `{n,}` as the size counts them or as the
/// copies their automaton holds; the crate's measure is the second of
/// each, which the weighing apart from it gives.
#[test]
fn the_candidate_weights() {
    let [ranges, utf8, loops, both] = CANDIDATES.map(|(_, by)| by);
    // `a-z` is one sequence, `\u{80}-\u{7ff}` one of two bytes, and
    // `\u{800}-\u{ffff}` four of three, as its first bytes and the
    // surrogates part them.
    let class = |ranges: &[(char, char)], negated| Node::Class {
        ranges: ranges.to_vec(),
        negated,
    };
    let wide = [('a', 'z'), ('\u{80}', '\u{7ff}'), ('\u{800}', '\u{ffff}')];
    assert_eq!(weighed(&class(&wide, false), utf8), 6);
    assert_eq!(weighed(&class(&wide, false), ranges), 3);
    // Negated, every other character: below `a`, `{` to `\u{7f}`, and
    // the planes past `\u{ffff}`, three sequences of four bytes.
    assert_eq!(weighed(&class(&wide, true), utf8), 5);
    assert_eq!(weighed(&class(&wide, true), ranges), 3);
    // A class of no character weighs one, also by its sequences.
    assert_eq!(weighed(&class(&[], false), utf8), 1);
    let a = || Node::Char('a');
    for (node, size, by_loops) in [
        (plus(a()), 2, 1),
        (star(a()), 1, 1),
        (repeat(a(), 3, None), 4, 3),
        (repeat(a(), 3, Some(5)), 5, 5),
        (repeat(class(&wide, true), 0, Some(0)), 0, 0),
    ] {
        assert_eq!(weighed(&node, ranges), size, "{node:?}");
        assert_eq!(weighed(&node, utf8), size, "{node:?}");
        assert_eq!(weighed(&node, loops), by_loops, "{node:?}");
        assert_eq!(weighed(&node, both), by_loops, "{node:?}");
    }
    for node in [
        class(&wide, false),
        class(&wide, true),
        plus(class(&wide, true)),
    ] {
        assert_eq!(node.measure(), weighed(&node, both), "{node:?}");
    }
}

/// (b4): the nondeterministic automaton of a walk backward is built
/// shrunk where, built first without it, it stays within its bound, as
/// that of `\w+` by PostgreSQL's classes; that of `\w{1,8}` passes it
/// and is built unshrunk, as is every automaton walked forward.
#[test]
fn backward_automata_shrunk_within_a_bound() {
    let word = Node::Class {
        ranges: joined(&classes_of("pg_c_utf8")["alnum"], &[('_', '_')]),
        negated: false,
    };
    for (node, within) in [
        (plus(word.clone()), true),
        (repeat(word, 1, Some(8)), false),
    ] {
        let expression = hir(&node);
        assert_eq!(shrunk(&expression, Way::Backward), within, "{node:?}");
        assert!(!shrunk(&expression, Way::Forward));
        assert!(!shrunk(&expression, Way::ToTheEnd));
        let states = |shrink| {
            nfa(&expression, Way::Backward, shrink, MEMORY)
                .expect("within the memory")
                .states()
                .len()
        };
        assert!(states(true) < states(false), "{node:?}");
    }
}

/// A weighing of the measure, which the gate prints for a calibration:
/// a class by the sequences of UTF-8 bytes it compiles to or by its
/// ranges, and `+`, `*` and `{n,}` as the copies their automaton holds
/// or as the size counts them.
#[derive(Clone, Copy, Debug)]
struct Weighing {
    utf8: bool,
    loops: bool,
}

/// The design's candidate weighings, the crate's measure last.
const CANDIDATES: [(&str, Weighing); 4] = [
    (
        "size in ranges",
        Weighing {
            utf8: false,
            loops: false,
        },
    ),
    (
        "utf-8",
        Weighing {
            utf8: true,
            loops: false,
        },
    ),
    (
        "loops",
        Weighing {
            utf8: false,
            loops: true,
        },
    ),
    (
        "utf-8 and loops",
        Weighing {
            utf8: true,
            loops: true,
        },
    ),
];

/// The measure of `node` by `by`, saturating, made apart from the
/// crate's: the complement and the sequences by `regex-syntax`.
fn weighed(node: &Node, by: Weighing) -> u64 {
    match node {
        Node::Char(_) | Node::Any | Node::Constraint(_) => 1,
        Node::Class { ranges, negated } if by.utf8 => {
            let mut class = ClassUnicode::new(
                ranges
                    .iter()
                    .map(|&(first, last)| ClassUnicodeRange::new(first, last)),
            );
            if *negated {
                class.negate();
            }
            let sequences = class
                .ranges()
                .iter()
                .map(|range| Utf8Sequences::new(range.start(), range.end()).count() as u64);
            sequences.sum::<u64>().max(1)
        }
        Node::Class { ranges, .. } => (ranges.len() as u64).max(1),
        Node::Concat(nodes) | Node::Alt(nodes) => nodes
            .iter()
            .fold(0, |sum, node| sum.saturating_add(weighed(node, by))),
        Node::Group { node, .. } => weighed(node, by),
        Node::Repeat { node, min, max } => {
            let times = match max {
                Some(max) => u64::from(*max),
                None if by.loops => u64::from(*min).max(1),
                None => u64::from(*min) + 1,
            };
            weighed(node, by).saturating_mul(times)
        }
    }
}

/// The patterns of the gate, parsed by hand as the parser will read them
/// by `classes`, with their groups or, as a filter, without them: each
/// named as written, `^` first and `$` last its flags but around a `|`
/// outside every group, every other anchor a node.
fn the_gate(classes: &BTreeMap<String, Ranges>, groups: bool) -> Vec<(String, Parsed)> {
    let set = |name: &str| -> Ranges {
        match name {
            "word" => joined(&classes["alnum"], &[('_', '_')]),
            name => classes[name].clone(),
        }
    };
    let class = |name: &str| Node::Class {
        ranges: set(name),
        negated: false,
    };
    let not = |name: &str| Node::Class {
        ranges: set(name),
        negated: true,
    };
    let w = || class("word");
    let group = |number: u32, node: Node| Node::Group {
        capture: groups.then_some(number),
        node: Box::new(node),
    };
    let word_dot_dash = || joined(&set("word"), &[('-', '.')]);
    // `www.` without regard to case: each letter its lower and its upper
    // case, as the parser folds a character that stands for itself.
    let www = |folded: bool| -> Vec<Node> {
        "www."
            .chars()
            .map(|c| match c {
                'w' if folded => Node::Class {
                    ranges: vec![('w', 'w'), ('W', 'W')],
                    negated: false,
                },
                c => Node::Char(c),
            })
            .collect()
    };
    let url = |folded: bool| {
        let mut parts = vec![
            group(1, plus(w())),
            Node::Char(':'),
            Node::Char('/'),
            Node::Char('/'),
        ];
        parts.push(repeat(uncaptured(Node::Concat(www(folded))), 0, Some(1)));
        parts.push(plus(Node::Class {
            ranges: vec![('/', '/')],
            negated: true,
        }));
        parts.push(Node::Char('/'));
        parts.push(group(2, plus(w())));
        Node::Concat(parts)
    };
    // Fields of `\w` quantified by `+`, `*` or `?`, apart by `\s+`.
    let fields = |count: u32, quantifier: char| {
        let field = |number| {
            let node = match quantifier {
                '+' => plus(w()),
                '*' => star(w()),
                _ => repeat(w(), 0, Some(1)),
            };
            group(number, node)
        };
        let mut parts = vec![field(1)];
        for number in 2..=count {
            parts.push(plus(class("space")));
            parts.push(field(number));
        }
        Node::Concat(parts)
    };
    let field = || uncaptured(Node::Concat(vec![plus(w()), plus(class("space"))]));
    // The class of words cut in seven classes, branches of `|`.
    let cut = || {
        let word = set("word");
        let parts = word
            .chunks(word.len().div_ceil(7))
            .map(|ranges| Node::Class {
                ranges: ranges.to_vec(),
                negated: false,
            })
            .collect();
        uncaptured(Node::Alt(parts))
    };
    let mut gate: Vec<(String, Node)> = vec![
        // The thirty of the design's first run.
        (r"\w".into(), w()),
        (r"\w+".into(), plus(w())),
        (r"\W+".into(), plus(not("word"))),
        (r"\s+".into(), plus(class("space"))),
        (r"\S+".into(), plus(not("space"))),
        (r"\d+".into(), plus(class("digit"))),
        (r"\D+".into(), plus(not("digit"))),
        ("[[:alpha:]]+".into(), plus(class("alpha"))),
        ("[^[:alpha:]]+".into(), plus(not("alpha"))),
        ("[[:upper:]]+".into(), plus(class("upper"))),
        ("[[:lower:]]+".into(), plus(class("lower"))),
        ("[[:alnum:]]+".into(), plus(class("alnum"))),
        ("[^[:alnum:]]+".into(), plus(not("alnum"))),
        ("[[:punct:]]+".into(), plus(class("punct"))),
        ("[[:print:]]+".into(), plus(class("print"))),
        ("[[:graph:]]+".into(), plus(class("graph"))),
        (
            r"x\w+".into(),
            Node::Concat(vec![Node::Char('x'), plus(w())]),
        ),
        (
            r"[\w.-]+@[\w.-]+".into(),
            Node::Concat(vec![
                plus(Node::Class {
                    ranges: word_dot_dash(),
                    negated: false,
                }),
                Node::Char('@'),
                plus(Node::Class {
                    ranges: word_dot_dash(),
                    negated: false,
                }),
            ]),
        ),
        (r"\w{1,20}".into(), repeat(w(), 1, Some(20))),
        (
            r"(\w+)@(\w+)\.(\w+)".into(),
            Node::Concat(vec![
                group(1, plus(w())),
                Node::Char('@'),
                group(2, plus(w())),
                Node::Char('.'),
                group(3, plus(w())),
            ]),
        ),
        (r"^\w+$".into(), plus(w())),
        ("^[[:alpha:]]+".into(), plus(class("alpha"))),
        (
            "^[^[:alpha:]]*([[:upper:]][[:lower:]]+)".into(),
            Node::Concat(vec![
                star(not("alpha")),
                group(1, Node::Concat(vec![class("upper"), plus(class("lower"))])),
            ]),
        ),
        (
            r"^\s*(\d+)\s+(\w+)".into(),
            Node::Concat(vec![
                star(class("space")),
                group(1, plus(class("digit"))),
                plus(class("space")),
                group(2, plus(w())),
            ]),
        ),
        (r"\w+$".into(), plus(w())),
        (
            r"^\W*(\w+)".into(),
            Node::Concat(vec![star(not("word")), group(1, plus(w()))]),
        ),
        (r"\w{1,20}$".into(), repeat(w(), 1, Some(20))),
        (r"^(\w+)://(?:www\.)?[^/]+/(\w+)".into(), url(false)),
        (r"^(\w+)://(?:www\.)?[^/]+/(\w+) with i".into(), url(true)),
        // Without regard to case `upper` and `lower` read as `alpha`.
        ("[[:upper:]]+ with i".into(), plus(class("alpha"))),
        ("[[:lower:]]+ with i".into(), plus(class("alpha"))),
    ];
    // The bounded repetitions of the second run near or past the tenth.
    for n in 4..=7 {
        gate.push((format!(r"\w{{1,{n}}}"), repeat(w(), 1, Some(n))));
    }
    gate.push((r"\w{5}".into(), repeat(w(), 5, Some(5))));
    for n in 3..=4 {
        gate.push((
            format!("[^[:alnum:]]{{1,{n}}}"),
            repeat(not("alnum"), 1, Some(n)),
        ));
    }
    for n in 6..=12 {
        gate.push((format!(r"\w{{1,{n}}}$"), repeat(w(), 1, Some(n))));
    }
    for n in 5..=16 {
        gate.push((format!(r"\D{{1,{n}}}"), repeat(not("digit"), 1, Some(n))));
    }
    gate.push((r"\w{2,}".into(), repeat(w(), 2, None)));
    // The third run: the shapes a count by class misses, fields, the
    // middle classes, the counts of 7 and the negated brackets.
    let mut optional = vec![w()];
    optional.extend((0..7).map(|_| repeat(w(), 0, Some(1))));
    gate.extend([
        (
            r"\w{1,6}\w{1,6}$".into(),
            Node::Concat(vec![repeat(w(), 1, Some(6)), repeat(w(), 1, Some(6))]),
        ),
        (
            r"\w{1,4}\w{0,4}$".into(),
            Node::Concat(vec![repeat(w(), 1, Some(4)), repeat(w(), 0, Some(4))]),
        ),
        (
            r"\w{1,4}\w{0,4}".into(),
            Node::Concat(vec![repeat(w(), 1, Some(4)), repeat(w(), 0, Some(4))]),
        ),
        (r"\w\w?\w?\w?\w?\w?\w?\w?$".into(), Node::Concat(optional)),
        (
            r"\w\w\w\w\w\w\w\w$".into(),
            Node::Concat((0..8).map(|_| w()).collect()),
        ),
        (
            r"\w{1,6}[[:alpha:]]{1,6}$".into(),
            Node::Concat(vec![
                repeat(w(), 1, Some(6)),
                repeat(class("alpha"), 1, Some(6)),
            ]),
        ),
        (r"(?:\w cut in 7){1,8}$".into(), repeat(cut(), 1, Some(8))),
        (r"(?:\w cut in 7)+".into(), plus(cut())),
        (r"^(?:\w+\s+){3}".into(), repeat(field(), 3, Some(3))),
        (r"(?:\w+\s+){3}".into(), repeat(field(), 3, Some(3))),
    ]);
    for name in ["punct", "upper", "lower"] {
        for n in 4..=8 {
            let node = || repeat(class(name), 1, Some(n));
            gate.push((format!("[[:{name}:]]{{1,{n}}}"), node()));
            gate.push((format!("[[:{name}:]]{{1,{n}}}$"), node()));
        }
    }
    for n in [12, 16] {
        gate.push((
            format!("[[:punct:]]{{1,{n}}}$"),
            repeat(class("punct"), 1, Some(n)),
        ));
    }
    for n in [8, 16, 32, 64] {
        gate.push((format!(r"\D{{1,{n}}}$"), repeat(not("digit"), 1, Some(n))));
    }
    gate.extend([
        (r"\w{7}".into(), repeat(w(), 7, Some(7))),
        ("[^[:alpha:]]{1,4}".into(), repeat(not("alpha"), 1, Some(4))),
        (
            "[^[:alpha:]]{1,6}$".into(),
            repeat(not("alpha"), 1, Some(6)),
        ),
        ("[^[:upper:]]+".into(), plus(not("upper"))),
        (
            r"[^\w.-]+".into(),
            plus(Node::Class {
                ranges: word_dot_dash(),
                negated: true,
            }),
        ),
    ]);
    // The shapes the runs left untimed, which the calibration times: the
    // negated classes of middle size in series, with `$` and without.
    for (written, name) in [
        ("[^[:punct:]]", "punct"),
        ("[^[:upper:]]", "upper"),
        ("[^[:lower:]]", "lower"),
        (r"\W", "word"),
    ] {
        for n in 2..=8 {
            let node = || repeat(not(name), 1, Some(n));
            gate.push((format!("{written}{{1,{n}}}"), node()));
            gate.push((format!("{written}{{1,{n}}}$"), node()));
        }
    }
    // Fields of `\w` with `+`, `*` and `?`, three to six, with `^` and
    // without.
    for quantifier in ['+', '*', '?'] {
        for count in 3..=6 {
            let written = vec![format!(r"(\w{quantifier})"); count as usize].join(r"\s+");
            gate.push((format!("^{written}"), fields(count, quantifier)));
            gate.push((written, fields(count, quantifier)));
        }
    }
    // The copies of `\w` written out seven times.
    let mut seven = vec![w()];
    seven.extend((0..6).map(|_| repeat(w(), 0, Some(1))));
    gate.extend([
        (r"\w{7}$".into(), repeat(w(), 7, Some(7))),
        (r"\w\w?\w?\w?\w?\w?\w?$".into(), Node::Concat(seven)),
        (
            r"\w{1,4}\w{0,3}$".into(),
            Node::Concat(vec![repeat(w(), 1, Some(4)), repeat(w(), 0, Some(3))]),
        ),
    ]);
    // Constraints beside the classes, as assertions of the automata: a
    // word after the start or a space, before a space or the end, the
    // trim, a segment after the start or a `/`, and near the limits.
    let start = || Node::Constraint(Constraint::Start);
    let end = || Node::Constraint(Constraint::End);
    let start_or = |other: Node| uncaptured(Node::Alt(vec![start(), other]));
    gate.extend([
        (
            r"(?:^|\s)(\w+)".into(),
            Node::Concat(vec![start_or(class("space")), group(1, plus(w()))]),
        ),
        (
            r"(\w+)(?:\s|$)".into(),
            Node::Concat(vec![
                group(1, plus(w())),
                uncaptured(Node::Alt(vec![class("space"), end()])),
            ]),
        ),
        (
            r"^\s+|\s+$".into(),
            Node::Alt(vec![
                Node::Concat(vec![start(), plus(class("space"))]),
                Node::Concat(vec![plus(class("space")), end()]),
            ]),
        ),
        (
            r"(^|/)(\w+)/".into(),
            Node::Concat(vec![
                group(1, Node::Alt(vec![start(), Node::Char('/')])),
                group(2, plus(w())),
                Node::Char('/'),
            ]),
        ),
    ]);
    for n in [4, 5] {
        gate.push((
            format!(r"(?:^|x)\w{{1,{n}}}"),
            Node::Concat(vec![start_or(Node::Char('x')), repeat(w(), 1, Some(n))]),
        ));
    }
    // The bounds of a word beside `\w`, whose `alnum` is a class of
    // Unicode's size in the same automata as the bounds' bytes of ASCII:
    // a word between bounds, and near the limits.
    let bound = || Node::Constraint(Constraint::Bound);
    gate.extend([
        (
            r"\y\w+\y".into(),
            Node::Concat(vec![bound(), plus(w()), bound()]),
        ),
        (
            r"\y\w{1,20}\y".into(),
            Node::Concat(vec![bound(), repeat(w(), 1, Some(20)), bound()]),
        ),
    ]);
    for n in [4, 5] {
        gate.push((
            format!(r"\y\w{{1,{n}}}"),
            Node::Concat(vec![bound(), repeat(w(), 1, Some(n))]),
        ));
    }
    // Evidence only: patterns of `.`, which name no class and which the
    // measure leaves out; sixteen `.` and a space, an input of the fuzz
    // target, among them.
    gate.push((
        format!("{} ", ".".repeat(16)),
        Node::Concat(
            (0..16)
                .map(|_| Node::Any)
                .chain([Node::Char(' ')])
                .collect(),
        ),
    ));
    for n in [4, 8, 16, 32] {
        gate.push((format!(".{{1,{n}}}"), repeat(Node::Any, 1, Some(n))));
    }
    // Evidence too: patterns that name no class at the edges of the tests
    // of limits, where the walks backward of `.` are built shrunk, many
    // groups among them, written as `part ×count by separator`.
    let copies = |part: &dyn Fn() -> Node, count: u32, separator: Option<char>| {
        let mut parts = Vec::new();
        for number in 1..=count {
            if number > 1 {
                parts.extend(separator.map(Node::Char));
            }
            parts.push(group(number, part()));
        }
        Node::Concat(parts)
    };
    let dots = || plus(Node::Any);
    let dots_and_one = || Node::Concat(vec![plus(Node::Any), Node::Any]);
    for count in [24, 28, 32] {
        gate.push((
            format!("(.+) ×{count} by /"),
            copies(&dots, count, Some('/')),
        ));
    }
    for count in [20, 21, 22] {
        gate.push((
            format!("(.+.) ×{count} by /"),
            copies(&dots_and_one, count, Some('/')),
        ));
    }
    gate.extend([
        ("(a) ×32".into(), copies(&|| Node::Char('a'), 32, None)),
        (
            "(a+) ×32 by -".into(),
            copies(&|| plus(Node::Char('a')), 32, Some('-')),
        ),
        (
            "(?:.{100}){20}$".into(),
            repeat(uncaptured(repeat(Node::Any, 100, Some(100))), 20, Some(20)),
        ),
        (
            "^(.*)a(?:a|b){20}$".into(),
            Node::Concat(vec![
                group(1, star(Node::Any)),
                Node::Char('a'),
                repeat(
                    uncaptured(Node::Alt(vec![Node::Char('a'), Node::Char('b')])),
                    20,
                    Some(20),
                ),
            ]),
        ),
    ]);
    gate.into_iter()
        .map(|(name, node)| {
            // A `|` outside every group leaves the anchors nodes.
            let flags = !matches!(node, Node::Alt(_));
            let parsed = Parsed {
                start: flags && name.starts_with('^'),
                end: flags && name.ends_with('$'),
                groups: captured(&node),
                // The `alnum` of each of the three collations goes past
                // ASCII.
                past_ascii: name.contains(r"\y"),
                node,
            };
            (name, parsed)
        })
        .collect()
}

/// The gate of the classes of Unicode: each pattern of the design's runs
/// and of its calibration, parsed by hand with the classes PostgreSQL
/// master gives under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, is
/// read by the parser as parsed by hand, given those classes as
/// [`Classes`], and compiled by `Regex::with_options` with them, or, the
/// class of words cut in seven, which no pattern writes, by the engine
/// from the pattern parsed by hand, behind the measure as the parser
/// would apply it to the class it cuts; each is taken within the memory
/// `Regex::memory_usage` documents, refused by the measure or refused by
/// the bounds of the automata, as [`THE_GATE`] pins. A pattern the
/// measure refuses is also compiled past it, for the calibration.
/// With `--nocapture` it prints for each its measure under each of the
/// design's candidate weights, its outcome, the bound that refused it,
/// the automata built shrunk, and the time of compiling or refusing it,
/// and of compiling it past the measure: of one try, or, with the
/// variable `PG_REGEX_GATE_TIMES=1` set, the median of nine, the times
/// to read in a build that optimizes on a quiet machine. With
/// `PG_REGEX_GATE_COLLATION` set to one of the three, it runs that
/// collation alone and checks its pins alone, so that nine tries of each
/// case keep a run within some two minutes. The build that optimizes
/// runs it, and the tests' builds, the mutants' among them, leave it
/// out.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "1 302 cases, run in a build that optimizes"
)]
fn the_classes_of_unicode() {
    // One try a case, so that the checks pay one compiling of each.
    let timed = std::env::var("PG_REGEX_GATE_TIMES").is_ok_and(|value| value == "1");
    let tries = if timed { 9 } else { 1 };
    // One collation alone where `PG_REGEX_GATE_COLLATION` names it, so
    // that a timed run is cut into runs of under five minutes.
    let only = std::env::var("PG_REGEX_GATE_COLLATION").ok();
    let collations = ["pg_c_utf8", "pg_unicode_fast", "und-x-icu"];
    assert!(
        only.as_ref()
            .is_none_or(|only| collations.contains(&only.as_str())),
        "{only:?}"
    );
    println!("the times: the median of {tries} tries, in ms");
    // Each compiling tried, its median time, its outcome and the notes
    // of the automata of its last try.
    let run = |compile: &dyn Fn() -> Result<Regex, Refusal>| {
        let mut times = Vec::with_capacity(tries);
        let mut last = None;
        for _ in 0..tries {
            NOTES.set(Some(Vec::new()));
            let started = Instant::now();
            let regex = compile();
            times.push(started.elapsed());
            last = Some((regex, NOTES.take().unwrap_or_default()));
        }
        times.sort_unstable();
        let (regex, notes) = last.expect("one try at least");
        (regex, notes, times[tries / 2].as_secs_f64() * 1e3)
    };
    let described = |regex: &Result<Regex, Refusal>, notes: &[String]| {
        let outcome = match regex {
            Ok(regex) => format!("taken, {} KiB", regex.memory_usage() / 1024),
            Err(refusal) => format!("refused: {}", refusal.reason()),
        };
        if notes.is_empty() {
            return outcome;
        }
        // A run of the same note once, with its count.
        let mut runs: Vec<(&String, usize)> = Vec::new();
        for note in notes {
            match runs.last_mut() {
                Some((last, count)) if *last == note => *count += 1,
                _ => runs.push((note, 1)),
            }
        }
        let runs: Vec<String> = runs
            .into_iter()
            .map(|(note, count)| match count {
                1 => note.clone(),
                count => format!("{note} ×{count}"),
            })
            .collect();
        format!("{outcome} ({})", runs.join(", "))
    };
    let mut found: BTreeMap<String, Vec<char>> = BTreeMap::new();
    let rows = rows("", ascii);
    let cases = Cases::new(&rows).expect("ascending");
    for (column, collation) in collations.into_iter().enumerate() {
        if only.as_ref().is_some_and(|only| only != collation) {
            continue;
        }
        let classes = classes_of(collation);
        let sizes: Vec<String> = classes
            .iter()
            .map(|(name, ranges)| format!("{name} {}", ranges.len()))
            .collect();
        println!("{collation}: ranges {}", sizes.join(", "));
        let given = given_of(&classes);
        for groups in [true, false] {
            let mode = if groups { "groups" } else { "filter" };
            for (name, parsed) in the_gate(&classes, groups) {
                assert!(parsed.node.size() <= MAX_SIZE, "{name}");
                // The pattern as written, read by the classes given, and
                // without regard to case by the rows of ASCII.
                let spelled = spelled(&name);
                let written = (!name.contains(" cut in 7")).then(|| {
                    let options = Options::new().without_groups(!groups).classes(given);
                    match spelled.strip_suffix(" with i") {
                        Some(pattern) => (pattern, options.case_insensitive(cases)),
                        None => (spelled.as_str(), options),
                    }
                });
                // Read as parsed by hand; the patterns of the evidence,
                // which name no class, are left out by the measure.
                if let Some((pattern, options)) = written {
                    let names = name.contains('\\') || name.contains("[:");
                    assert_eq!(
                        parse_unmeasured(pattern, options),
                        Ok((parsed.clone(), names)),
                        "{name}"
                    );
                }
                let (compiled, notes, time) = run(&|| match written {
                    Some((pattern, options)) => Regex::with_options(pattern, options),
                    None if parsed.node.measure() > MAX_MEASURE => {
                        Err(Refusal::new(RefusalKind::Limit, 0, PAST_MEASURE))
                    }
                    None => Regex::compile(parsed.clone()),
                });
                let mut line = format!("{} | {time:.2} ms", described(&compiled, &notes));
                let code = match compiled {
                    Ok(regex) => {
                        let memory = regex.memory_usage();
                        assert!(memory <= 5 << 20, "{collation} {mode} {name}: {memory}");
                        'T'
                    }
                    Err(refusal) if refusal.reason() == PAST_MEASURE => {
                        assert_eq!(
                            verdict(refusal),
                            (RefusalKind::Limit, 0, PAST_MEASURE),
                            "{collation} {mode} {name}"
                        );
                        let (past, notes, past_time) = run(&|| Regex::compile(parsed.clone()));
                        if let Ok(regex) = &past {
                            assert!(regex.memory_usage() <= 5 << 20, "{name}");
                        }
                        line = format!(
                            "{line} | past the measure: {} | {past_time:.2} ms",
                            described(&past, &notes)
                        );
                        'M'
                    }
                    Err(refusal) => {
                        assert_eq!(
                            verdict(refusal),
                            (RefusalKind::Limit, 0, PAST_MEMORY),
                            "{collation} {mode} {name}"
                        );
                        'R'
                    }
                };
                assert_eq!(
                    parsed.node.measure(),
                    weighed(&parsed.node, CANDIDATES[3].1),
                    "{name}"
                );
                let measures: Vec<String> = CANDIDATES
                    .iter()
                    .map(|&(label, by)| format!("{label} {}", weighed(&parsed.node, by)))
                    .collect();
                println!(
                    "{collation} | {mode} | {name} | {} | {line}",
                    measures.join(", ")
                );
                found.entry(name).or_insert_with(|| vec!['-'; 6])
                    [2 * column + usize::from(!groups)] = code;
            }
        }
    }
    let found: Vec<(String, String)> = found
        .into_iter()
        .map(|(name, codes)| {
            let codes: Vec<String> = codes.chunks(2).map(String::from_iter).collect();
            (name, codes.join(" "))
        })
        .collect();
    // The pins of the collations run, the others' left out.
    let mut pinned: Vec<(String, String)> = THE_GATE
        .iter()
        .map(|&(name, codes)| {
            let codes = codes
                .split(' ')
                .zip(collations)
                .map(|(codes, collation)| match &only {
                    Some(only) if only != collation => "--",
                    _ => codes,
                });
            (name.into(), codes.collect::<Vec<_>>().join(" "))
        })
        .collect();
    pinned.sort_unstable();
    let differ: Vec<String> = found
        .iter()
        .filter(|found| !pinned.contains(found))
        .map(|(name, codes)| format!("    ({name:?}, {codes:?}),"))
        .collect();
    assert!(
        differ.is_empty() && found.len() == pinned.len(),
        "{} pinned, {} found; found otherwise than pinned:\n{}",
        pinned.len(),
        found.len(),
        differ.join("\n")
    );
}
