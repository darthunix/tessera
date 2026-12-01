//! The match of a compiled pattern and its division among the groups, by
//! PostgreSQL's rule, over the automata of the pattern and of the sides of
//! each concatenation of its tree.

use core::fmt;
use core::ops::Range;

use regex_syntax::hir::Hir;

use crate::automata::{BUILDING, MEMORY, Walker, any_bytes, hir};
use crate::error::Refusal;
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

/// A compiled pattern's automata.
#[derive(Clone, Debug)]
pub(crate) struct Engine {
    /// Whether `$` ties the match to the string's end.
    end: bool,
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
        let whole_hir = hir(&parsed.node);
        let whole = if forward {
            Some(Walker::build(&whole_hir, false, &mut budget, building)?)
        } else {
            None
        };
        let leftmost = if parsed.start {
            None
        } else if parsed.end {
            Some(Walker::build(&whole_hir, true, &mut budget, building)?)
        } else {
            let then_any = Hir::concat(vec![whole_hir, any_bytes()]);
            Some(Walker::build(&then_any, true, &mut budget, building)?)
        };
        Ok(Engine {
            end: parsed.end,
            whole,
            leftmost,
            root: node(tree, &mut budget, building)?,
            // At most 32 groups.
            reported: u8::try_from(parsed.groups)
                .unwrap_or(u8::MAX)
                .saturating_add(1),
        })
    }

    /// The walks of the automata over a string at most, and the
    /// concatenations, each of which clears its piece's words once.
    #[cfg(any(test, feature = "model"))]
    pub(crate) fn walks(&self) -> (u64, u64) {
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

    /// The answer for one string, `bits` holding a bit for each of its
    /// positions.
    pub(crate) fn find(&self, hay: &[u8], bits: &mut [u64]) -> Captures {
        let length = hay.len();
        let start = match &self.leftmost {
            None => 0,
            Some(leftmost) => {
                // Walking down, the last start seen is the leftmost.
                let mut first = None;
                leftmost.backward(hay, 0, length, |start| first = Some(start));
                let Some(start) = first else {
                    return Captures::default();
                };
                start
            }
        };
        let end = match (&self.whole, self.end) {
            // Tied to the end, the start found backward from it or the
            // division to check the match.
            (None, _) => length,
            (Some(whole), true) => {
                let mut matched = false;
                whole.forward(hay, 0, length, |end| matched |= end == length);
                if !matched {
                    return Captures::default();
                }
                length
            }
            (Some(whole), false) => {
                let mut last = None;
                whole.forward(hay, start, length, |end| last = Some(end));
                let Some(end) = last else {
                    return Captures::default();
                };
                end
            }
        };
        let mut captures = Captures {
            len: self.reported,
            ..Captures::default()
        };
        captures.set(0, start, end);
        if !divide(&self.root, hay, start, end, bits, &mut captures) {
            return Captures::default();
        }
        captures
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
            let (walks, concats) = Engine::build(&parsed, &tree).unwrap().walks();
            assert_eq!(
                (walks, concats),
                (automata_built as u64, concatenations as u64),
                "{pattern:?}"
            );
        }
    }
}
