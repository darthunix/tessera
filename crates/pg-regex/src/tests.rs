//! Unit tests of the parser and of PostgreSQL's tree.

use crate::parse::{MAX_CHARS, Node, parse, parse_without_groups};
use crate::tree::{Tree, tree};
use crate::{Refusal, RefusalKind, Regex, Replacement};

fn refused(pattern: &str) -> Refusal {
    match Regex::new(pattern) {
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
    let around_nothing = "an anchor around nothing";
    let inside = "an anchor inside the pattern";
    let group = "a group the forms leave out";
    let character = "a character the forms leave out";
    vec![
        ("", 0, "the empty pattern"),
        ("^", 1, around_nothing),
        ("$", 0, around_nothing),
        ("^$", 1, around_nothing),
        ("^|a", 1, around_nothing),
        ("a|$", 2, around_nothing),
        ("^a|b", 2, "^ with a | outside a group"),
        ("a|b$", 3, "$ with a | outside a group"),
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
        ("^*", 1, nothing_before),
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
        (r"\d", 0, escape),
        (r"\w", 0, escape),
        (r"\1", 0, escape),
        (r"\0", 0, escape),
        (r"\x41", 0, escape),
        (r"\y", 0, escape),
        (r"\B", 0, escape),
        (r"\A", 0, escape),
        (r"\Z", 0, escape),
        (r"\m", 0, escape),
        (r"a\é", 1, escape),
        (r"\ü", 0, escape),
        ("a\\", 1, "a \\ at the end"),
        ("[[:alpha:]]", 1, member),
        (r"[\d]", 1, member),
        ("[a[]", 2, member),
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
        ("[a-c-e]", 4, dash),
        ("[0-9-a]", 4, dash),
        ("[a-b--]", 4, dash),
        ("[a-c-e", 4, dash),
        ("[]", 0, unclosed_bracket),
        ("[", 0, unclosed_bracket),
        ("[^]", 0, unclosed_bracket),
        ("[a-", 0, unclosed_bracket),
        ("[a-]]", 4, character),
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
        ("a^b", 1, inside),
        ("a$b", 1, inside),
        ("(a$)", 2, inside),
        ("(?:a$)", 4, inside),
        ("^^a", 1, inside),
        ("a$$", 1, inside),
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
        refused("^a|b").to_string(),
        "^ with a | outside a group at byte 2 of the pattern"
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
    // back over any bytes before the pattern.
    assert!(Regex::new("^(?:a{100}){100}").is_ok());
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
    // Many groups, many automata, each with a small share: 24 groups of
    // `(.+)` joined by `/` are taken, 25 refused.
    let joined = |count| vec!["(.+)"; count].join("/");
    assert!(Regex::new(&joined(24)).is_ok());
    let refusal = refused(&joined(25));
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
    // 25 groups of `(.+)` joined by `/`, which `Regex::new` refuses, are
    // taken.
    let joined = vec!["(.+)"; 25].join("/");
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

#[test]
fn brackets() {
    let class = |pattern| match parse(pattern).unwrap().node {
        Node::Class { ranges, negated } => (ranges, negated),
        other => panic!("{other:?}"),
    };
    assert_eq!(class("[]a]"), (vec![(']', ']'), ('a', 'a')], false));
    assert_eq!(class("[^]a]"), (vec![(']', ']'), ('a', 'a')], true));
    assert_eq!(class("[a-]"), (vec![('a', 'a'), ('-', '-')], false));
    assert_eq!(class("[^-a]"), (vec![('-', '-'), ('a', 'a')], true));
    assert_eq!(class("[--]"), (vec![('-', '-'), ('-', '-')], false));
    assert_eq!(class("[a-z0-9]"), (vec![('a', 'z'), ('0', '9')], false));
    assert_eq!(class("[^^]"), (vec![('^', '^')], true));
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
    // Two branches, the boxes of the count and of the group, and a range
    // of one for each member.
    assert_eq!(
        memory("(?:[ab]){2}|c"),
        2 * node + 2 * node + 2 * size_of::<(char, char)>()
    );
}
