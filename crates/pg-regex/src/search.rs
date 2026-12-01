//! The match of a compiled pattern and its division among the groups, by
//! PostgreSQL's rule, over the automata of the pattern and of the sides of
//! each concatenation of its tree.

use core::fmt;
use core::ops::Range;

use regex_automata::Span;
use regex_automata::util::prefilter::Prefilter;
use regex_syntax::hir::Hir;

use crate::automata::{BUILDING, MEMORY, Walker, any_bytes, hir};
use crate::error::Refusal;
use crate::literals;
use crate::parse::{MAX_GROUPS, Parsed};
use crate::tree::Tree;

/// The match of a string and the piece of each of its groups, in bytes
/// of the string; or no match.
///
/// A value that owns no memory, of some 530 bytes. Index 0 is the match,
/// 1 and on the groups that capture by their numbers, up to the 32 a
/// pattern may have. Every group of a pattern the crate takes takes part
/// in each match, so each of its groups has a piece when there is a
/// match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Captures {
    spans: [(usize, usize); MAX_GROUPS as usize + 1],
    /// 0 without a match, else one more than the pattern's groups.
    len: u8,
}

/// No match.
impl Default for Captures {
    fn default() -> Captures {
        Captures {
            spans: [(0, 0); MAX_GROUPS as usize + 1],
            len: 0,
        }
    }
}

impl Captures {
    /// Whether the string matched.
    #[must_use]
    pub const fn matched(&self) -> bool {
        self.len > 0
    }

    /// The piece of the match, index 0, or of a group, 1 and on: none
    /// without a match, or for a group the pattern does not have.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Range<usize>> {
        if index >= usize::from(self.len) {
            return None;
        }
        self.spans.get(index).map(|&(start, end)| start..end)
    }

    fn set(&mut self, index: u32, start: usize, end: usize) {
        if let Some(span) = self.spans.get_mut(index as usize) {
            *span = (start, end);
        }
    }
}

/// Why a call over strings did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CallError {
    /// The scratch area is shorter than
    /// [`Regex::scratch_words`](crate::Regex::scratch_words) for the
    /// longest string.
    ScratchTooSmall,
    /// Fewer slots of answers, or of ends, than strings.
    TooFewSlots,
    /// A buffer shorter than the replaced strings.
    BufferTooSmall,
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CallError::ScratchTooSmall => "a scratch area too small for the longest string",
            CallError::TooFewSlots => "fewer slots of answers or of ends than strings",
            CallError::BufferTooSmall => "a buffer shorter than the replaced strings",
        })
    }
}

impl std::error::Error for CallError {}

/// A node of the tree with the automata its division walks.
#[allow(
    clippy::large_enum_variant,
    reason = "a pattern has a few dozen nodes at most, built once; a box would add a load to each division"
)]
#[derive(Clone, Debug)]
enum Node {
    Plain,
    Capture(u32, Box<Node>),
    Concat {
        left: Box<Node>,
        right: Box<Node>,
        /// The left side, from the piece's start.
        left_forward: Walker,
        /// The right side, back from the piece's end.
        right_backward: Walker,
    },
}

/// The expression of a tree's whole.
fn tree_hir(tree: &Tree) -> Hir {
    match tree {
        Tree::Plain(node) => hir(node),
        Tree::Capture { tree, .. } => tree_hir(tree),
        Tree::Concat(left, right) => Hir::concat(vec![tree_hir(left), tree_hir(right)]),
    }
}

fn node(tree: &Tree, budget: &mut usize, building: usize) -> Result<Node, Refusal> {
    Ok(match tree {
        Tree::Plain(_) => Node::Plain,
        Tree::Capture { group, tree } => {
            Node::Capture(*group, Box::new(node(tree, budget, building)?))
        }
        Tree::Concat(left, right) => Node::Concat {
            left_forward: Walker::build(&tree_hir(left), false, budget, building)?,
            right_backward: Walker::build(&tree_hir(right), true, budget, building)?,
            left: Box::new(node(left, budget, building)?),
            right: Box::new(node(right, budget, building)?),
        },
    })
}

/// Whether the tree's topmost node, under its capture nodes, is a
/// concatenation, whose division over the whole string checks the match.
fn concat_on_top(tree: &Tree) -> bool {
    match tree {
        Tree::Plain(_) => false,
        Tree::Capture { tree, .. } => concat_on_top(tree),
        Tree::Concat(..) => true,
    }
}

/// The concatenations of a tree, each of which has two automata.
fn concats(tree: &Tree) -> usize {
    match tree {
        Tree::Plain(_) => 0,
        Tree::Capture { tree, .. } => concats(tree),
        Tree::Concat(left, right) => 1 + concats(left) + concats(right),
    }
}

/// Whether the engine walks the whole pattern forward: for the last end
/// without `$`, and with both anchors for the check of a match that no
/// division checks.
fn forward(parsed: &Parsed, tree: &Tree) -> bool {
    let divided = parsed.start && parsed.end && concat_on_top(tree);
    !parsed.end || (parsed.start && !divided)
}

/// The automata the engine builds, among which the memory of building
/// is shared out: the whole pattern forward, the leftmost start without
/// `^`, and two for each concatenation.
fn automata(parsed: &Parsed, tree: &Tree) -> usize {
    usize::from(forward(parsed, tree)) + usize::from(!parsed.start) + 2 * concats(tree)
}

/// A compiled pattern's automata and the searches of its literals.
#[derive(Clone, Debug)]
pub(crate) struct Engine {
    /// Whether `^` ties the match to the string's start.
    start: bool,
    /// Whether `$` ties the match to the string's end.
    end: bool,
    /// With `^` and a held literal, the bytes every match begins with,
    /// compared at the start before the literal's check: the common start
    /// of the literals a match begins with.
    prefix: Box<[u8]>,
    /// With neither anchor, the search of the literals a match begins
    /// with, the only places a match can start.
    starts: Option<Prefilter>,
    /// A literal every match holds, unless the prefix or the literals a
    /// match begins with hold it.
    held: Option<Prefilter>,
    /// The pattern forward from the start: for the last end without `$`,
    /// and with both anchors for the check of the match when no division
    /// checks it; else none.
    whole: Option<Walker>,
    /// Without `^`, the walk that finds the leftmost start: back from the
    /// string's end over the pattern, followed by any bytes unless `$`
    /// ties the match to the end.
    leftmost: Option<Walker>,
    root: Node,
    /// One more than the pattern's groups.
    reported: u8,
}

impl Engine {
    /// Not `new`, as cargo-mutants mutates no function of that name.
    pub(crate) fn build(parsed: &Parsed, tree: &Tree) -> Result<Engine, Refusal> {
        let forward = forward(parsed, tree);
        let building = BUILDING / automata(parsed, tree).max(1);
        let mut budget = MEMORY;
        let expression = hir(&parsed.node);
        let whole = if forward {
            Some(Walker::build(&expression, false, &mut budget, building)?)
        } else {
            None
        };
        let leftmost = if parsed.start {
            None
        } else if parsed.end {
            Some(Walker::build(&expression, true, &mut budget, building)?)
        } else {
            let then_any = Hir::concat(vec![expression.clone(), any_bytes()]);
            Some(Walker::build(&then_any, true, &mut budget, building)?)
        };
        let root = node(tree, &mut budget, building)?;
        // The searches of the literals take what the automata left of the
        // memory; one past it is given up, never the pattern.
        let mut take = |search: Option<Prefilter>| {
            search.filter(|search| match budget.checked_sub(search.memory_usage()) {
                Some(left) => {
                    budget = left;
                    true
                }
                None => false,
            })
        };
        let (prefix, starts) = if parsed.start {
            (literals::prefix(&expression), None)
        } else if parsed.end {
            (Box::default(), None)
        } else {
            let starts = take(literals::starts(&expression));
            // A literal every match holds that every literal a match
            // begins with holds needs no check of its own: the search of
            // the candidates tells as much.
            let known = if starts.is_some() {
                literals::prefix(&expression)
            } else {
                Box::default()
            };
            (known, starts)
        };
        // With `$` and no `^` the walk from the end, which comes first,
        // stops where no match can start, mostly in a byte or two: a scan
        // for a held literal would cost more than it spares.
        let held = if parsed.end && !parsed.start {
            None
        } else {
            take(literals::held_search(&parsed.node, &prefix))
        };
        // The comparison at the start pays only before the check of a
        // held literal: alone, the walk from the start refuses a string
        // that begins otherwise as soon.
        let prefix = if parsed.start && held.is_some() {
            prefix
        } else {
            Box::default()
        };
        Ok(Engine {
            start: parsed.start,
            end: parsed.end,
            prefix,
            starts,
            held,
            whole,
            leftmost,
            root,
            // At most 32 groups.
            reported: u8::try_from(parsed.groups)
                .unwrap_or(u8::MAX)
                .saturating_add(1),
        })
    }

    /// The automata built, and the concatenations of the tree.
    #[cfg(any(test, feature = "model"))]
    fn built(&self) -> (u64, u64) {
        fn concats(node: &Node) -> u64 {
            match node {
                Node::Plain => 0,
                Node::Capture(_, node) => concats(node),
                Node::Concat { left, right, .. } => 1 + concats(left) + concats(right),
            }
        }
        let concats = concats(&self.root);
        let searches = u64::from(self.whole.is_some()) + u64::from(self.leftmost.is_some());
        (searches + 2 * concats, concats)
    }

    /// The walks over a string at most, a scan of the literals counted as
    /// one, and the concatenations, each of which clears its piece's
    /// words once.
    #[cfg(any(test, feature = "model"))]
    pub(crate) fn walks(&self) -> (u64, u64) {
        let (automata, concats) = self.built();
        // The check of the held literal, and the check at the start or
        // the search of the candidates with their walks, within a budget
        // of one walk.
        let scans = u64::from(self.held.is_some())
            + u64::from(self.starts.is_some() || !self.prefix.is_empty());
        (automata + scans, concats)
    }

    /// The match's start, and its end where the walk that found the start
    /// gave it; none without a match.
    fn start(&self, hay: &[u8]) -> Option<(usize, Option<usize>)> {
        let length = hay.len();
        if self.start {
            return Some((0, None));
        }
        // No match starts before `from`: the candidates before it found
        // none, and a match begins with a literal.
        let mut from = 0;
        if let (false, Some(starts), Some(whole)) = (self.end, &self.starts, &self.whole) {
            // The candidates, from the left, and their walks, within one
            // walk of the string in steps.
            let mut budget = length + 1;
            loop {
                let limit = length.min(from + budget);
                let Some(span) = starts.find(hay, Span::from(from..limit)) else {
                    #[cfg(any(test, feature = "model"))]
                    crate::count::add(limit - from, 0);
                    if limit == length {
                        // No literal a match begins with: no match.
                        return None;
                    }
                    break;
                };
                // A literal that begins before the candidate and runs past
                // the budget's end was not seen: a candidate after it is
                // the leftmost only where no literal can run past.
                if limit < length && span.start + starts.max_needle_len() > limit {
                    #[cfg(any(test, feature = "model"))]
                    crate::count::add(limit - from, 0);
                    break;
                }
                #[cfg(any(test, feature = "model"))]
                crate::count::add(span.start - from, 0);
                budget -= span.start - from;
                let mut last = None;
                let ended = whole.forward_within(hay, span.start, length, &mut budget, |end| {
                    last = Some(end);
                });
                match (ended, last) {
                    (true, Some(end)) => return Some((span.start, Some(end))),
                    // The leftmost start, as no candidate before it
                    // matched; its end from the walk forward.
                    (false, Some(_)) => return Some((span.start, None)),
                    (true, None) => from = span.start + 1,
                    (false, None) => {
                        from = span.start;
                        break;
                    }
                }
            }
        }
        // Walking down from the end to `from`, the last start seen is the
        // leftmost.
        let leftmost = self.leftmost.as_ref()?;
        let mut first = None;
        leftmost.backward(hay, from, length, |start| first = Some(start));
        first.map(|start| (start, None))
    }

    /// Writes the answer for one string into `answer`, `bits` holding a
    /// bit for each of its positions; whether the check of the literal
    /// every match holds, made when `held`, refused the string, or none
    /// when the check was not made: when not `held`, or when the
    /// comparison at the start, made only before it, refused the string.
    pub(crate) fn find(
        &self,
        hay: &[u8],
        bits: &mut [u64],
        held: bool,
        answer: &mut Captures,
    ) -> Option<bool> {
        let length = hay.len();
        // Without the check that follows it, the comparison spares
        // nothing.
        if held && !self.prefix.is_empty() {
            #[cfg(any(test, feature = "model"))]
            crate::count::add(self.prefix.len().min(length) + 1, 0);
            if !hay.starts_with(&self.prefix) {
                *answer = Captures::default();
                return None;
            }
        }
        let checked = if let (true, Some(literal)) = (held, &self.held) {
            let found = literal.find(hay, Span::from(0..length));
            #[cfg(any(test, feature = "model"))]
            crate::count::add(found.map_or(length, |span| span.start) + 1, 0);
            if found.is_none() {
                *answer = Captures::default();
                return Some(true);
            }
            Some(false)
        } else {
            None
        };
        self.answer(hay, bits, answer);
        checked
    }

    /// Writes the answer for one string once its literals are found.
    #[inline]
    fn answer(&self, hay: &[u8], bits: &mut [u64], answer: &mut Captures) {
        *answer = Captures::default();
        let length = hay.len();
        let Some((start, known)) = self.start(hay) else {
            return;
        };
        let end = match (known, &self.whole, self.end) {
            (Some(end), ..) => end,
            // Tied to the end, the start found backward from it or the
            // division to check the match.
            (None, None, _) => length,
            (None, Some(whole), true) => {
                let mut matched = false;
                whole.forward(hay, 0, length, |end| matched |= end == length);
                if !matched {
                    return;
                }
                length
            }
            (None, Some(whole), false) => {
                let mut last = None;
                whole.forward(hay, start, length, |end| last = Some(end));
                let Some(end) = last else {
                    return;
                };
                end
            }
        };
        answer.len = self.reported;
        answer.set(0, start, end);
        if !divide(&self.root, hay, start, end, bits, answer) {
            *answer = Captures::default();
        }
    }
}

/// Divides the piece from `begin` to `end`, which `node` matches unless it
/// is the root with both anchors, and records each group's piece; false
/// when a concatenation finds no place, so that the piece does not match.
fn divide(
    node: &Node,
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    captures: &mut Captures,
) -> bool {
    match node {
        Node::Plain => true,
        Node::Capture(group, inner) => {
            captures.set(*group, begin, end);
            divide(inner, hay, begin, end, bits, captures)
        }
        Node::Concat {
            left,
            right,
            left_forward,
            right_backward,
        } => {
            // The words of the piece's positions only, so that a long
            // string before costs a short one nothing.
            let words = &mut bits[begin / 64..=end / 64];
            #[cfg(any(test, feature = "model"))]
            crate::count::add(0, words.len());
            words.fill(0);
            right_backward.backward(hay, begin, end, |middle| {
                bits[middle / 64] |= 1 << (middle % 64);
            });
            let mut chosen = None;
            left_forward.forward(hay, begin, end, |middle| {
                if bits[middle / 64] >> (middle % 64) & 1 == 1 {
                    chosen = Some(middle);
                }
            });
            let Some(middle) = chosen else {
                return false;
            };
            divide(left, hay, begin, middle, bits, captures)
                && divide(right, hay, middle, end, bits, captures)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;
    use crate::tree::tree;

    fn bounds(pattern: &str, hay: &str) -> Option<core::ops::Range<usize>> {
        let regex = crate::Regex::new(pattern).unwrap();
        let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(hay.len())];
        regex.find(hay.as_bytes(), &mut scratch).unwrap().get(0)
    }

    /// The literals a match begins with give its start: candidates that
    /// overlap, `$` that leaves them out, and a search past its budget
    /// that goes back to the walk from the end.
    #[test]
    fn the_start_from_the_literals() {
        assert_eq!(bounds("aab", "aaab"), Some(1..4));
        assert_eq!(bounds("ab$", "abXab"), Some(3..5));
        assert_eq!(bounds("google[^?]*", "x google.ru?q"), Some(2..11));
        let past = format!("a{}za{}y", "x".repeat(50), "x".repeat(10));
        assert_eq!(bounds("a[^z]*y", &past), Some(52..64));
        let none = format!("a{}a{}", "x".repeat(50), "x".repeat(50));
        assert_eq!(bounds("a[^z]*z", &none), None);
        // A longer literal begins before a shorter one found in the span
        // the budget leaves, and runs past its end.
        assert_eq!(
            bounds(
                "(?:xxx[^z]*Y|abcdefghijklmnop|bcd)",
                "xxxzzabcdefghijklmnop"
            ),
            Some(5..21)
        );
    }

    /// A slot that held an answer is written again on every path that
    /// refuses a string: the start compared, the held literal, a walk.
    #[test]
    fn slots_written_again() {
        for (pattern, matched, refused) in [
            ("^http.*yandex", "http://yandex", "ftp://yandex"),
            ("^http.*yandex", "http://yandex", "http://x"),
            ("[a-z]google", "agoogle", "xxxx"),
            ("(a)(b)c$", "abc", "abd"),
            ("google", "google", "googl"),
        ] {
            let regex = crate::Regex::new(pattern).unwrap();
            let mut scratch = vec![u64::MAX; 1];
            let mut answers = [Captures::default(); 2];
            let first: [&[u8]; 2] = [matched.as_bytes(), matched.as_bytes()];
            regex
                .find_batch(&first, &mut scratch, &mut answers)
                .unwrap();
            assert!(answers[1].matched(), "{pattern:?}");
            let second: [&[u8]; 2] = [matched.as_bytes(), refused.as_bytes()];
            regex
                .find_batch(&second, &mut scratch, &mut answers)
                .unwrap();
            let alone = regex.find(refused.as_bytes(), &mut scratch).unwrap();
            assert_eq!(answers[1], alone, "{pattern:?} on {refused:?}");
            assert_eq!(alone, Captures::default(), "{pattern:?} on {refused:?}");
        }
    }

    /// A batch whose first sixteen strings all hold the literal every
    /// match holds drops its check, and answers each later string as
    /// alone, one without the literal among them.
    #[test]
    fn a_batch_past_sixteen_strings() {
        // Starts too many to search, so `google` is checked.
        let regex = crate::Regex::new("[a-z ](goo)(gle)").unwrap();
        assert!(regex.engine.held.is_some());
        let mut haystacks: Vec<&[u8]> = vec![b"x google y"; 16];
        haystacks.extend([&b"no literal"[..], b"goo gle", b"googoogle"]);
        let mut scratch = vec![u64::MAX; 1];
        let mut answers = vec![Captures::default(); haystacks.len()];
        regex
            .find_batch(&haystacks, &mut scratch, &mut answers)
            .unwrap();
        for (hay, answer) in haystacks.iter().zip(&answers) {
            assert_eq!(*answer, regex.find(hay, &mut scratch).unwrap(), "{hay:?}");
        }
        assert_eq!(answers[18].get(0), Some(2..9));
    }

    /// The automata and the concatenations counted on the tree, by which
    /// the memory of building is shared out, are those the engine builds
    /// and whose divisions walk, under each pair of anchors.
    #[test]
    fn the_automata_counted_are_those_built() {
        for (pattern, automata_built, concatenations) in [
            ("a", 2, 0),
            ("^a", 1, 0),
            ("a$", 1, 0),
            ("^a$", 1, 0),
            ("(a)(b)", 4, 1),
            ("^(a)(b)", 3, 1),
            ("(a)(b)$", 3, 1),
            ("^(a)(b)$", 2, 1),
            ("^((a)(b))$", 2, 1),
            ("(a)(b)(c)", 6, 2),
            ("((a)(b))((c)(d))", 8, 3),
            (r"^https?://(?:www\.)?([^/]+)/.*$", 4, 2),
        ] {
            let parsed = parse(pattern).unwrap();
            let tree = tree(&parsed.node);
            assert_eq!(automata(&parsed, &tree), automata_built, "{pattern:?}");
            assert_eq!(concats(&tree), concatenations, "{pattern:?}");
            let (walks, concats) = Engine::build(&parsed, &tree).unwrap().built();
            assert_eq!(
                (walks, concats),
                (automata_built as u64, concatenations as u64),
                "{pattern:?}"
            );
        }
    }
}
