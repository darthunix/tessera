//! The literals of a pattern, searched before its automata by the
//! prefilters of `regex-automata`, on `memchr`'s and `aho-corasick`'s
//! vector code: the literals a match begins with, and a literal every
//! match holds.

use regex_automata::MatchKind;
use regex_automata::util::prefilter::Prefilter;
use regex_syntax::hir::Hir;
use regex_syntax::hir::literal::{ExtractKind, Extractor, Seq};

use crate::parse::Node;

/// The longest literal a match begins with that the crate searches, in
/// bytes; a longer one is cut, which keeps it a literal of the starts.
const LITERAL_LEN: usize = 16;
/// The most literals a match begins with that the crate searches; past
/// them `regex-syntax` cuts the literals shorter, to fewer, a set seldom
/// fast to search, or, in an alternation still past them, gives the set
/// up.
const LITERALS: usize = 64;

/// The literals of which one begins every match of `expression`, an
/// infinite set where they are too many or too long to list.
fn start_literals(expression: &Hir) -> Seq {
    let mut extractor = Extractor::new();
    extractor
        .kind(ExtractKind::Prefix)
        .limit_literal_len(LITERAL_LEN)
        .limit_total(LITERALS);
    let mut literals = extractor.extract(expression);
    // Every literal kept, as `regex-automata` keeps them for
    // `MatchKind::All`: no literal is dropped for another one's sake.
    literals.sort();
    literals.dedup();
    literals
}

/// The search of the literals of which one begins every match of
/// `expression`, when the set is finite and its search fast.
pub(crate) fn starts(expression: &Hir) -> Option<Prefilter> {
    // An empty literal, of a pattern that can match nothing, gives no
    // search.
    let prefilter = Prefilter::new(MatchKind::All, start_literals(expression).literals()?)?;
    prefilter.is_fast().then_some(prefilter)
}

/// The bytes every match of `expression` begins with, of the literals a
/// match begins with: what a pattern tied to the start compares there.
pub(crate) fn prefix(expression: &Hir) -> Box<[u8]> {
    start_literals(expression)
        .longest_common_prefix()
        .unwrap_or_default()
        .into()
}

/// The longest run of characters that every match of `node` holds in
/// that order and that `known` does not hold: the characters of the
/// parts that every match passes through once, through groups, a run
/// broken by any other part; and the runs of a part repeated at least
/// once, each alone.
pub(crate) fn held(node: &Node, known: &[u8]) -> Option<String> {
    let mut run = String::new();
    let mut longest = String::new();
    runs(node, &mut run, &mut longest, known);
    close(&mut run, &mut longest, known);
    (!longest.is_empty()).then_some(longest)
}

/// The search of the literal every match of `node` holds, its first 16
/// bytes, none where `known`, bytes every literal a match begins with
/// holds, holds every such run: the check of `known`, or the search of
/// the literals a match begins with, tells as much.
pub(crate) fn held_search(node: &Node, known: &[u8]) -> Option<Prefilter> {
    let literal = held(node, known)?;
    // A part of a literal every match holds is one too.
    let bytes = &literal.as_bytes()[..literal.len().min(LITERAL_LEN)];
    let prefilter = Prefilter::new(MatchKind::All, &[bytes])?;
    prefilter.is_fast().then_some(prefilter)
}

/// Adds `node`'s characters to `run`, and closes it where a part breaks
/// it, keeping in `longest` the longest run closed that `known` does not
/// hold.
fn runs(node: &Node, run: &mut String, longest: &mut String, known: &[u8]) {
    match node {
        Node::Char(c) => run.push(*c),
        // A constraint holds no character: the characters around it lie
        // side by side in every match.
        Node::Constraint(_) => {}
        Node::Group { node, .. } => runs(node, run, longest, known),
        Node::Concat(parts) => {
            for part in parts {
                runs(part, run, longest, known);
            }
        }
        Node::Repeat {
            node,
            min: 1,
            max: Some(1),
        } => runs(node, run, longest, known),
        Node::Repeat { node, min, .. } if *min >= 1 => {
            close(run, longest, known);
            // Each repetition holds the part's runs, but not those of its
            // neighbours joined to them.
            let mut inner = String::new();
            runs(node, &mut inner, longest, known);
            close(&mut inner, longest, known);
        }
        Node::Any | Node::Class { .. } | Node::Alt(_) | Node::Repeat { .. } => {
            close(run, longest, known);
        }
    }
}

fn close(run: &mut String, longest: &mut String, known: &[u8]) {
    // The bytes searched, a run's first 16.
    let searched = &run.as_bytes()[..run.len().min(LITERAL_LEN)];
    let held = known
        .windows(searched.len().max(1))
        .any(|bytes| bytes == searched);
    if run.len() > longest.len() && !held {
        longest.clone_from(run);
    }
    run.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automata::hir;
    use crate::parse::parse;

    fn held_of(pattern: &str) -> Option<String> {
        held(&parse(pattern).unwrap().node, b"")
    }

    #[test]
    fn the_literal_every_match_holds() {
        assert_eq!(
            held_of(r"^https?://(?:www\.)?([^/]+)/.*$").as_deref(),
            Some("http")
        );
        assert_eq!(held_of("x(?:ab)+y").as_deref(), Some("ab"));
        assert_eq!(held_of("ab{0}c").as_deref(), Some("a"));
        assert_eq!(held_of("(?:abc){0}"), None);
        assert_eq!(held_of("a(?:bc){1}d").as_deref(), Some("abcd"));
        assert_eq!(held_of("(ab)(cd)").as_deref(), Some("abcd"));
        assert_eq!(held_of("ab|cd"), None);
        assert_eq!(held_of("[0-9]+"), None);
        assert_eq!(held_of("é€😀").as_deref(), Some("é€😀"));
        // A run the known start holds gives way to the next.
        let node = |pattern: &str| parse(pattern).unwrap().node;
        assert_eq!(
            held(&node("google.*yandex"), b"google").as_deref(),
            Some("yandex")
        );
        assert_eq!(
            held(&node("https://.*yandex"), b"https://").as_deref(),
            Some("yandex")
        );
        assert_eq!(held(&node("google"), b"google"), None);
        // The first 16 bytes of a longer run are searched, so they are
        // what the known start must not hold.
        let sixteen = b"abcdefghijklmnop";
        assert_eq!(
            held(&node("abcdefghijklmnopq.*Z"), sixteen).as_deref(),
            Some("Z")
        );
        assert_eq!(held(&node("abcdefghijklmnopqrst"), sixteen), None);
    }

    /// The common start of the literals a match begins with, and a held
    /// literal that lies in it needing no search of its own.
    #[test]
    fn the_prefix_and_the_held_literal_it_holds() {
        let node = |pattern: &str| parse(pattern).unwrap().node;
        let prefix_of = |pattern: &str| prefix(&hir(&node(pattern)));
        assert_eq!(&*prefix_of(r"https?://(?:www\.)?([^/]+)/.*$"), b"http");
        assert_eq!(&*prefix_of("google"), b"google");
        assert_eq!(&*prefix_of("(?:ab|cd)x"), b"");
        assert_eq!(&*prefix_of("[^/]+x"), b"");
        let q29 = node(r"https?://(?:www\.)?([^/]+)/.*$");
        // `http` is known, `://` is the next run held.
        assert_eq!(held(&q29, b"http").as_deref(), Some("://"));
        assert!(held_search(&node("google"), b"google").is_none());
        let yandex = node("http.*yandex");
        assert!(held_search(&yandex, b"http").is_some());
    }

    /// Read without regard to case, a word begins with the literals of
    /// every case: 64 for `google`, within the bound and fast to search,
    /// and a longer word's are cut shorter, inexact.
    #[test]
    fn the_literals_of_every_case() {
        use crate::properties::{ascii, rows};
        use crate::{Cases, Options};
        let folded = |pattern: &str| {
            let rows = rows(pattern, ascii);
            let options = Options::new().case_insensitive(Cases::new(&rows).expect("ascending"));
            hir(&crate::parse::parse_with(pattern, options)
                .expect("taken")
                .node)
        };
        let google = start_literals(&folded("google"));
        assert_eq!(google.len(), Some(64));
        assert!(google.is_exact());
        assert!(starts(&folded("google")).is_some());
        let longer = start_literals(&folded("googles"));
        assert!(longer.len().is_some_and(|count| count <= 64));
        assert!(!longer.is_exact());
    }

    #[test]
    fn the_literals_a_match_begins_with() {
        let starts_of = |pattern: &str| starts(&hir(&parse(pattern).unwrap().node));
        assert!(starts_of("google").is_some());
        assert!(starts_of(r"https?://").is_some());
        // A pattern that can match nothing, or one that begins with a
        // class too wide to list, gives no search.
        assert!(starts_of("a*").is_none());
        assert!(starts_of("[^/]+x").is_none());
        // At the caps: 64 literals of 16 bytes are searched; 72 are cut to
        // nine of a byte, whose search is not fast.
        assert!(starts_of("[a-h][a-h]cdefghijklmnop").is_some());
        assert!(starts_of("[a-i][a-h]cdefghijklmnop").is_none());
    }
}
