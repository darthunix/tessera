//! The match of a compiled pattern and its division among the groups, by
//! PostgreSQL's rule, over the automata of the pattern and of the sides of
//! each concatenation of its tree.

use core::fmt;
use core::ops::Range;

use regex_automata::Span;
use regex_automata::util::prefilter::Prefilter;
use regex_syntax::hir::{Hir, Look};

use crate::automata::{BUILDING, MEMORY, Walker, Way, any_bytes, hir};
use crate::error::Refusal;
use crate::literals;
use crate::parse::{MAX_GROUPS, Parsed};
use crate::tree::Tree;

/// The match of a string and the piece of each of its groups, in bytes
/// of the string; no match; or the answer of a string given up.
///
/// A value that owns no memory, of some 530 bytes. Index 0 is the match,
/// 1 and on the groups that capture by their numbers, up to the 32 a
/// pattern may have. Every group of a pattern the crate takes takes part
/// in each match, so each of its groups has a piece when there is a
/// match. [`matched`](Captures::matched) tells the three apart: an answer
/// given up, which [`Regex::find_batch`](crate::Regex::find_batch) writes
/// for a string it leaves to PostgreSQL, holds no answer of the crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Captures {
    /// The pieces; without a match, the first is [`GIVEN_UP`] for an
    /// answer given up and `(0, 0)` otherwise.
    spans: [(usize, usize); MAX_GROUPS as usize + 1],
    /// 0 without a match, else one more than the pattern's groups.
    len: u8,
}

/// The first piece of an answer given up, which has no match: no piece of
/// a string starts at `usize::MAX`. Held in the fields an answer already
/// has: a field more would add a byte to every answer a search clears.
const GIVEN_UP: (usize, usize) = (usize::MAX, usize::MAX);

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
    /// The answer of a string given up.
    pub(crate) fn given_up() -> Captures {
        let mut answer = Captures::default();
        answer.spans[0] = GIVEN_UP;
        answer
    }

    /// Whether the string matched.
    ///
    /// # Errors
    ///
    /// [`CallError::GaveUp`] for the answer of a string given up, which
    /// the crate did not answer: the caller leaves the string to another
    /// way, such as PostgreSQL's own function.
    pub const fn matched(&self) -> Result<bool, CallError> {
        if self.len > 0 {
            return Ok(true);
        }
        if self.spans[0].0 == GIVEN_UP.0 {
            return Err(CallError::GaveUp);
        }
        Ok(false)
    }

    /// The piece of the match, index 0, or of a group, 1 and on: none
    /// without a match, or for a group the pattern does not have. Read
    /// only after [`matched`](Captures::matched) gave `Ok(true)`: the
    /// answer of a string given up gives none, as one without a match,
    /// and fails a debug assertion.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Range<usize>> {
        debug_assert!(self.matched().is_ok(), "the piece of an answer given up");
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

/// Why a call over strings did not run, or did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CallError {
    /// The scratch area is shorter than
    /// [`Regex::scratch_words`](crate::Regex::scratch_words) for the
    /// longest string.
    ScratchTooSmall,
    /// Fewer slots of answers, or of ends, than strings.
    TooFewSlots,
    /// A buffer shorter than the replaced strings, or than the length a
    /// write is given.
    BufferTooSmall,
    /// The call's budget of steps ran out before it finished a string. The
    /// work done on that string is lost: a call over it again takes it from
    /// its start, and finishes it only under a budget of at least its own
    /// steps (see "The budget of a call" at
    /// [`Regex::find_batch`](crate::Regex::find_batch)).
    BudgetSpent,
    /// The string was given up: it passed its own budget of work, which
    /// its length and the pattern fix, and the replacement for
    /// [`Replacement::replace_every`](crate::Replacement::replace_every)
    /// (see "The budgets of a string" there and at
    /// [`Regex::matches`](crate::Regex::matches)); or, for a pattern whose
    /// bounds of a word read an `alnum` that holds characters past ASCII or
    /// is given over ASCII alone, it holds a byte past ASCII and its search
    /// would walk it (see "The
    /// strings given up" at [`Regex::find_batch`](crate::Regex::find_batch)).
    /// No budget of a call changes either, so the caller leaves the string
    /// to another way, such as PostgreSQL's own function.
    GaveUp,
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CallError::ScratchTooSmall => "a scratch area too small for the longest string",
            CallError::TooFewSlots => "fewer slots of answers or of ends than strings",
            CallError::BufferTooSmall => "a buffer shorter than the replaced strings",
            CallError::BudgetSpent => "the call's budget of steps ran out",
            CallError::GaveUp => {
                "the string was given up: past its own budget of work, or a byte past ASCII the bounds of a word cannot read"
            }
        })
    }
}

impl std::error::Error for CallError {}

#[cfg(test)]
std::thread_local! {
    /// The checks of a budget made on this thread, for the tests of where a
    /// call checks it.
    static CHECKS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// The checks of a budget made on this thread so far.
#[cfg(test)]
pub(crate) fn checks() -> u64 {
    CHECKS.with(core::cell::Cell::get)
}

/// Fails with [`CallError::BudgetSpent`] where nothing is left of the
/// call's budget, so that a unit of work starts only while some is left.
#[inline(always)]
pub(crate) fn check(budget: &u64) -> Result<(), CallError> {
    #[cfg(test)]
    CHECKS.with(|checks| checks.set(checks.get() + 1));
    if *budget == 0 {
        return Err(CallError::BudgetSpent);
    }
    Ok(())
}

/// Charges a unit's `steps` to the call's budget, after the unit, and in
/// the tests to their count of steps.
#[inline(always)]
pub(crate) fn charge(budget: &mut u64, steps: usize) {
    *budget = budget.saturating_sub(steps as u64);
    #[cfg(any(test, feature = "model"))]
    crate::count::add(steps as u64, 0);
}

/// [`charge`] of `steps` counted as `u64`, as a sum over the strings of a
/// call may pass `usize` on a target of 32 bits.
#[inline(always)]
pub(crate) fn charge_steps(budget: &mut u64, steps: u64) {
    *budget = budget.saturating_sub(steps);
    #[cfg(any(test, feature = "model"))]
    crate::count::add(steps, 0);
}

/// Charges a unit's `words` of the scratch area to the call's budget, a
/// step each, and in the tests to their count of words.
#[inline(always)]
fn charge_words(budget: &mut u64, words: usize) {
    *budget = budget.saturating_sub(words as u64);
    #[cfg(any(test, feature = "model"))]
    crate::count::add(0, words as u64);
}

/// The call's budget as the units of a search see it: checked before each
/// unit and charged after it, or, as [`Covered`], only charged.
pub(crate) trait Budget {
    /// Whether a unit checks the budget before it starts.
    const CHECKED: bool;

    /// The steps left.
    fn left(&mut self) -> &mut u64;

    /// [`check`], where the units are checked.
    #[inline(always)]
    fn check(&mut self) -> Result<(), CallError> {
        if Self::CHECKED {
            check(self.left())?;
        }
        Ok(())
    }

    /// [`charge`].
    #[inline(always)]
    fn charge(&mut self, steps: usize) {
        charge(self.left(), steps);
    }

    /// [`charge_words`].
    #[inline(always)]
    fn charge_words(&mut self, words: usize) {
        charge_words(self.left(), words);
    }
}

impl Budget for u64 {
    const CHECKED: bool = true;

    #[inline(always)]
    fn left(&mut self) -> &mut u64 {
        self
    }
}

/// The budget left where it covers the most work of a batch's searches
/// ([`Engine::covers`]): no unit of them could find it spent, so none is
/// checked, and each is charged as it is checked or not.
pub(crate) struct Covered(pub(crate) u64);

impl Budget for Covered {
    const CHECKED: bool = false;

    #[inline(always)]
    fn left(&mut self) -> &mut u64 {
        &mut self.0
    }
}

/// The longest string whose search a budget that covers its most work
/// leaves unchecked ([`Engine::covers`]): some 200 walks of 4 KiB at most,
/// the costliest pattern's, about a million steps a string.
const SHORT: usize = 4096;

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
        left_forward: Box<Walker>,
        /// The right side, back from the piece's end.
        right_backward: Box<Walker>,
        /// The right side, from a candidate, where the memory the other
        /// automata left allowed it.
        right_forward: Option<Box<Walker>>,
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

/// The walker of `tree` by `way`, built as [`Walker::build`] builds it,
/// in a box. Out of line, so that the recursion over the tree holds a
/// pointer at each level, not the automata it builds: an automaton held
/// in the frame of [`node`] took some 18 KB of the stack a level, and the
/// tree is some 80 levels deep at most.
#[inline(never)]
fn boxed(
    tree: &Tree,
    way: Way,
    budget: &mut usize,
    building: usize,
) -> Result<Box<Walker>, Refusal> {
    Walker::build(&tree_hir(tree), way, budget, building).map(Box::new)
}

fn node(tree: &Tree, budget: &mut usize, building: usize) -> Result<Node, Refusal> {
    Ok(match tree {
        Tree::Plain(_) => Node::Plain,
        Tree::Capture { group, tree } => {
            Node::Capture(*group, Box::new(node(tree, budget, building)?))
        }
        Tree::Concat(left, right) => Node::Concat {
            left_forward: boxed(left, Way::Forward, budget, building)?,
            right_backward: boxed(right, Way::Backward, budget, building)?,
            right_forward: None,
            left: Box::new(node(left, budget, building)?),
            right: Box::new(node(right, budget, building)?),
        },
    })
}

/// Gives each concatenation, from the top down, the automaton of its right
/// side forward, from the memory left in `budget` and within `building`;
/// one past either is given up, and its division walks the piece twice.
fn add_forwards(node: &mut Node, tree: &Tree, budget: &mut usize, building: usize) {
    match (node, tree) {
        (Node::Capture(_, node), Tree::Capture { tree, .. }) => {
            add_forwards(node, tree, budget, building);
        }
        (
            Node::Concat {
                left,
                right,
                right_forward,
                ..
            },
            Tree::Concat(left_tree, right_tree),
        ) => {
            *right_forward = boxed(right_tree, Way::ToTheEnd, budget, building).ok();
            add_forwards(left, left_tree, budget, building);
            add_forwards(right, right_tree, budget, building);
        }
        _ => {}
    }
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

/// The concatenations of a tree, each of which has two automata, and a
/// third where the memory allows.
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

/// The automata the engine needs, among which the memory of building is
/// shared out: the whole pattern forward, the leftmost start without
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
    /// The steps of the walks to the ends each match of a string adds to
    /// the string's budget of them: `4 * min(s, 16) + 4`, `s` the
    /// pattern's size.
    allowance: u64,
    /// The memory the building charged to the pattern's: the automata,
    /// the bits of their settled states and the searches of the literals.
    charged: usize,
    /// The most walks of a string and passes over its words a search of
    /// it takes ([`walks`](Engine::walks)), for [`covers`](Engine::covers).
    most: (u64, u64),
    /// Whether the pattern holds a constraint, so that a walker may look
    /// at the bytes beside its piece: its calls search by the walks that
    /// look ([`looks`](Engine::looks)).
    looks: bool,
    /// Whether the pattern holds `\Y`, which alone of the forms matches
    /// the empty piece between two bytes of a character, neither a byte
    /// of a word: in a search that looks, the walk back takes a start only
    /// where a character begins or at the string's end ([`begins`]).
    inside: bool,
    /// Whether a bound of a word reads an `alnum` past ASCII: a string
    /// with a byte past ASCII is given up before its first walk
    /// ([`ascii`]).
    past_ascii: bool,
}

impl Node {
    /// The bytes of the boxes of the node's children and walkers; their
    /// automata are counted in what the building charged.
    fn boxes(&self) -> usize {
        match self {
            Node::Plain => 0,
            Node::Capture(_, node) => size_of::<Node>() + node.boxes(),
            Node::Concat {
                left,
                right,
                right_forward,
                ..
            } => {
                let walkers = 2 + usize::from(right_forward.is_some());
                2 * size_of::<Node>() + walkers * size_of::<Walker>() + left.boxes() + right.boxes()
            }
        }
    }
}

impl Engine {
    /// The bytes of memory the engine holds beside itself: what its
    /// building charged to the pattern's memory, the prefix, and the
    /// boxes of its tree.
    pub(crate) fn memory_usage(&self) -> usize {
        self.charged + self.prefix.len() + self.root.boxes()
    }

    /// Not `new`, as cargo-mutants mutates no function of that name.
    pub(crate) fn build(parsed: &Parsed, tree: &Tree) -> Result<Engine, Refusal> {
        let forward = forward(parsed, tree);
        let building = BUILDING / automata(parsed, tree).max(1);
        let mut budget = MEMORY;
        let expression = hir(&parsed.node);
        let looks = !expression.properties().look_set().is_empty();
        let inside = expression
            .properties()
            .look_set()
            .contains(Look::WordAsciiNegate);
        let whole = if forward {
            Some(Walker::build(
                &expression,
                Way::ToTheEnd,
                &mut budget,
                building,
            )?)
        } else {
            None
        };
        let leftmost = if parsed.start {
            None
        } else if parsed.end {
            Some(Walker::build(
                &expression,
                Way::Backward,
                &mut budget,
                building,
            )?)
        } else {
            let then_any = Hir::concat(vec![expression.clone(), any_bytes()]);
            Some(Walker::build(
                &then_any,
                Way::Backward,
                &mut budget,
                building,
            )?)
        };
        let mut root = node(tree, &mut budget, building)?;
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
        // Last, the right sides forward, with what is left of the memory
        // and each the share of building it would have among all the
        // automata: the memory of the buildings grows by a third at most.
        let optional = BUILDING / (automata(parsed, tree) + concats(tree)).max(1);
        add_forwards(&mut root, tree, &mut budget, optional);
        let mut engine = Engine {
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
            allowance: 4 * parsed.node.size().min(16) + 4,
            charged: MEMORY - budget,
            most: (0, 0),
            looks,
            inside,
            past_ascii: parsed.past_ascii,
        };
        engine.most = engine.walks();
        Ok(engine)
    }

    /// The automata built, and the concatenations of the tree.
    fn built(&self) -> (u64, u64) {
        /// The concatenations and their automata.
        fn concats(node: &Node) -> (u64, u64) {
            match node {
                Node::Plain => (0, 0),
                Node::Capture(_, node) => concats(node),
                Node::Concat {
                    left,
                    right,
                    right_forward,
                    ..
                } => {
                    let (left, left_automata) = concats(left);
                    let (right, right_automata) = concats(right);
                    (
                        1 + left + right,
                        2 + u64::from(right_forward.is_some()) + left_automata + right_automata,
                    )
                }
            }
        }
        let (concats, automata) = concats(&self.root);
        let searches = u64::from(self.whole.is_some()) + u64::from(self.leftmost.is_some());
        (searches + automata, concats)
    }

    /// The steps of the walks to the ends a match adds to a string's
    /// budget of them, the concatenations of the tree, and the checks for
    /// a byte past ASCII a search of every match makes, one at most.
    #[cfg(any(test, feature = "model"))]
    pub(crate) fn every(&self) -> (u64, u64, u64) {
        (self.allowance, self.built().1, u64::from(self.past_ascii))
    }

    /// The engine without the right sides forward, each division made
    /// by two walks, as where they do not fit.
    #[cfg(test)]
    pub(crate) fn without_forwards(mut self) -> Engine {
        fn strip(node: &mut Node) {
            match node {
                Node::Plain => {}
                Node::Capture(_, node) => strip(node),
                Node::Concat {
                    left,
                    right,
                    right_forward,
                    ..
                } => {
                    *right_forward = None;
                    strip(left);
                    strip(right);
                }
            }
        }
        strip(&mut self.root);
        self.most = self.walks();
        self
    }

    /// The engine searched by the walks that look, as for a pattern that
    /// holds a constraint: for a pattern that holds none the answers are
    /// the same.
    #[cfg(test)]
    pub(crate) fn looking(mut self) -> Engine {
        self.looks = true;
        self
    }

    /// The walks over a string at most, a scan of the literals or of the
    /// bytes counted as one, and the passes over a string's words, two a
    /// concatenation: the clearing of its piece's and the look down them
    /// for candidates.
    pub(crate) fn walks(&self) -> (u64, u64) {
        let (automata, concats) = self.built();
        // The check of the held literal, the check at the start or the
        // search of the candidates with their walks, within a budget of
        // one walk, and the check for a byte past ASCII.
        let scans = u64::from(self.held.is_some())
            + u64::from(self.starts.is_some() || !self.prefix.is_empty())
            + u64::from(self.past_ascii);
        (automata + scans, 2 * concats)
    }

    /// Whether the pattern holds a constraint, which a walker may read by
    /// the bytes beside its piece. A call chooses its search by it once:
    /// the walks of a search that looks, `LOOKS`, test what each walker
    /// looks at and give it those bytes; those of any other search test
    /// nothing, as for walkers that look at nothing, and serve only a
    /// pattern that holds no constraint.
    #[inline]
    pub(crate) fn looks(&self) -> bool {
        self.looks
    }

    /// Whether `budget` covers the most work the searches of `strings`
    /// strings of `bytes` bytes in all take, the longest of `longest`
    /// bytes, the bound [`walks`](Engine::walks) gives: for each walk, a
    /// step a byte and one a string; for each pass over the words, a word
    /// for each 64 bytes of the strings together and one a string. Where
    /// it does, no unit of the searches could find the budget spent. Only
    /// for strings of at most [`SHORT`] bytes, so that a search left
    /// unchecked, were that bound ever wrong, would pass the budget by
    /// little; and never where the bound passes `u64`.
    #[inline]
    pub(crate) fn covers(&self, strings: u64, bytes: u64, longest: usize, budget: u64) -> bool {
        let (walks, passes) = self.most;
        let most = || {
            let steps = walks.checked_mul(bytes.checked_add(strings)?)?;
            steps.checked_add(passes.checked_mul(bytes / 64 + strings)?)
        };
        longest <= SHORT && most().is_some_and(|most| most <= budget)
    }

    /// [`find`](Engine::find), out of line where every unit is checked: a
    /// string the budget does not cover, rare and long, pays a call, and
    /// the search of a batch the budget covers, the common one, keeps its
    /// copy inlined and the registers of its walks. A search from a
    /// character is out of line too: inlined into the loop over the
    /// strings, which then holds the character, its walks kept four of
    /// their values on the stack, a load each a byte.
    #[inline(always)]
    pub(crate) fn find_each<const LOOKS: bool, B: Budget, P: Place>(
        &self,
        hay: &[u8],
        place: P,
        bits: &mut [u64],
        held: bool,
        answer: &mut Captures,
        budget: &mut B,
    ) -> Result<Option<bool>, CallError> {
        if B::CHECKED {
            return self.find_apart::<LOOKS, B, P>(hay, place, bits, held, answer, budget);
        }
        if P::APART {
            return self.find_apart::<LOOKS, B, P>(hay, place, bits, held, answer, budget);
        }
        self.find::<LOOKS>(hay, place, bits, held, answer, budget)
    }

    /// [`find`](Engine::find) out of line, for
    /// [`find_each`](Engine::find_each).
    #[inline(never)]
    fn find_apart<const LOOKS: bool, B: Budget, P: Place>(
        &self,
        hay: &[u8],
        place: P,
        bits: &mut [u64],
        held: bool,
        answer: &mut Captures,
        budget: &mut B,
    ) -> Result<Option<bool>, CallError> {
        self.find::<LOOKS>(hay, place, bits, held, answer, budget)
    }

    /// The match's start at or after the byte `from`, and its end where the
    /// walk that found the start gave it; none without a match. With `^`,
    /// `from` is 0.
    fn start<const LOOKS: bool>(
        &self,
        hay: &[u8],
        from: impl Into<usize>,
        budget: &mut impl Budget,
    ) -> Result<Option<(usize, Option<usize>)>, CallError> {
        let length = hay.len();
        let mut unchecked = LOOKS && self.past_ascii;
        if self.start {
            // The walk from the start, or a division, follows.
            if unchecked {
                ascii(hay, budget)?;
            }
            return Ok(Some((0, None)));
        }
        // No match starts before `from`: the candidates before it found
        // none, and a match begins with a literal.
        let mut from = from.into();
        if let (false, Some(starts), Some(whole)) = (self.end, &self.starts, &self.whole) {
            // Within one walk of the string in steps.
            match candidates::<LOOKS>(
                starts,
                whole,
                hay,
                from,
                &mut (length + 1),
                unchecked,
                budget,
            )? {
                Candidates::Found(found) => return Ok(found),
                // Within a whole walk of the string, only after a walk
                // of a candidate, and the check before it.
                Candidates::Back(at) => {
                    from = at;
                    unchecked = false;
                }
            }
        }
        // Walking down from the end to `from`, the last start seen is the
        // leftmost.
        let Some(leftmost) = &self.leftmost else {
            return Ok(None);
        };
        if unchecked {
            ascii(hay, budget)?;
        }
        let start = if LOOKS && self.inside {
            leftmost_start::<true, true>(leftmost, hay, from, budget)?
        } else {
            leftmost_start::<LOOKS, false>(leftmost, hay, from, budget)?
        };
        Ok(start.map(|start| (start, None)))
    }

    /// Writes the answer for one string into `answer`, its first match
    /// from `place`, `bits` holding a bit for each of its positions, within
    /// `budget`; whether the check of the literal every match holds, made
    /// when `held`, refused the string, or none when the check was not
    /// made: when not `held`, when the place leaves no match, or when the
    /// comparison at the start, made only before it, refused the string.
    /// [`CallError::BudgetSpent`] when the budget runs out first, the
    /// answer then of no meaning.
    pub(crate) fn find<const LOOKS: bool>(
        &self,
        hay: &[u8],
        place: impl Place,
        bits: &mut [u64],
        held: bool,
        answer: &mut Captures,
        budget: &mut impl Budget,
    ) -> Result<Option<bool>, CallError> {
        debug_assert!(
            LOOKS || !self.looks,
            "a pattern that holds a constraint searched by the walks that look"
        );
        let length = hay.len();
        let Some(at) = place.of(self, hay, budget)? else {
            *answer = Captures::default();
            return Ok(None);
        };
        let from: usize = at.into();
        // Without the check that follows it, the comparison spares
        // nothing. Only `^` keeps a prefix, and `from` is then 0.
        if held && !self.prefix.is_empty() {
            budget.check()?;
            let begins = hay.starts_with(&self.prefix);
            budget.charge(self.prefix.len().min(length) + 1);
            if !begins {
                *answer = Captures::default();
                return Ok(None);
            }
        }
        let checked = if let (true, Some(literal)) = (held, &self.held) {
            budget.check()?;
            let found = literal.find(hay, Span::from(from..length));
            budget.charge(found.map_or(length, |span| span.start) - from + 1);
            if found.is_none() {
                *answer = Captures::default();
                return Ok(Some(true));
            }
            Some(false)
        } else {
            None
        };
        self.answer::<LOOKS>(hay, at, bits, answer, budget)?;
        Ok(checked)
    }

    /// Writes the answer for one string from the byte `from` once its
    /// literals are found.
    #[inline]
    fn answer<const LOOKS: bool>(
        &self,
        hay: &[u8],
        from: impl Into<usize>,
        bits: &mut [u64],
        answer: &mut Captures,
        budget: &mut impl Budget,
    ) -> Result<(), CallError> {
        *answer = Captures::default();
        let length = hay.len();
        let Some((start, known)) = self.start::<LOOKS>(hay, from, budget)? else {
            return Ok(());
        };
        let end = match (known, &self.whole, self.end) {
            (Some(end), ..) => end,
            // Tied to the end, the start found backward from it or the
            // division to check the match.
            (None, None, _) => length,
            (None, Some(whole), true) => {
                let mut matched = false;
                whole.forward_to_end::<LOOKS>(hay, 0, length, budget, |end| {
                    matched |= end == length;
                })?;
                if !matched {
                    return Ok(());
                }
                length
            }
            (None, Some(whole), false) => {
                let mut last = None;
                whole
                    .forward_to_end::<LOOKS>(hay, start, length, budget, |end| last = Some(end))?;
                let Some(end) = last else {
                    return Ok(());
                };
                end
            }
        };
        answer.len = self.reported;
        answer.set(0, start, end);
        if !divide::<LOOKS>(&self.root, hay, start, end, bits, answer, budget)? {
            *answer = Captures::default();
        }
        Ok(())
    }

    /// The next match of a string's search, `bits` holding a bit for each
    /// of its positions, within the call's `budget`: see
    /// [`Regex::matches`](crate::Regex::matches). With `^`, the one match
    /// is the first, which `first` gives: the call of the first match, so
    /// that [`find`](Engine::find) keeps `find_batch` as its one caller,
    /// which inlines it. After an error or the last match, every later call
    /// gives the same.
    pub(crate) fn next_match<const LOOKS: bool>(
        &self,
        hay: &[u8],
        searching: &mut Searching,
        bits: &mut [u64],
        budget: &mut u64,
        first: impl FnOnce(&[u8], &mut [u64], &mut u64) -> Result<Captures, CallError>,
    ) -> Result<Option<Captures>, CallError> {
        let found = self.next_of::<LOOKS>(hay, searching, bits, budget, first);
        match found {
            Err(error) => searching.next = Next::Failed(error),
            Ok(None) => searching.next = Next::Done,
            Ok(Some(_)) => {}
        }
        found
    }

    /// The next match and the place of the search after it.
    fn next_of<const LOOKS: bool>(
        &self,
        hay: &[u8],
        searching: &mut Searching,
        bits: &mut [u64],
        budget: &mut u64,
        first: impl FnOnce(&[u8], &mut [u64], &mut u64) -> Result<Captures, CallError>,
    ) -> Result<Option<Captures>, CallError> {
        debug_assert!(
            LOOKS || !self.looks,
            "a pattern that holds a constraint searched by the walks that look"
        );
        let length = hay.len();
        let place = match searching.next {
            Next::Failed(error) => return Err(error),
            Next::Done => return Ok(None),
            Next::At(place) => place,
            Next::Count(start) => {
                if bits.len() < crate::Regex::scratch_words(length) {
                    return Err(CallError::ScratchTooSmall);
                }
                // `^` matches at the string's start alone: from a start
                // past it, nothing to count.
                if self.start && start > 0 {
                    return Ok(None);
                }
                let Some(place) = place_of(hay, start, budget)? else {
                    return Ok(None);
                };
                place
            }
        };
        let mut answer = Captures::default();
        if self.start {
            // `^` ties every match to the string's start: one at most.
            if place > 0 {
                return Ok(None);
            }
            answer = first(hay, bits, budget)?;
            if !answer.matched()? {
                return Ok(None);
            }
        } else {
            let Some((start, end)) =
                self.bounds_from::<LOOKS>(hay, place, searching, bits, budget)?
            else {
                return Ok(None);
            };
            answer.len = self.reported;
            answer.set(0, start, end);
            // A division clears the words of its piece. The marks of the
            // starts at and past its end, which the next searches read,
            // lie in the word of the end and after it: that word is kept
            // whole, as no search reads its bits below the end.
            let kept = bits[end / 64];
            let divided = divide::<LOOKS>(&self.root, hay, start, end, bits, &mut answer, budget);
            bits[end / 64] = kept;
            if !divided? {
                return Ok(None);
            }
        }
        let (start, end) = answer.spans[0];
        debug_assert!(
            place <= start && start <= end && end <= length,
            "a match at or after its search's place, within the string"
        );
        searching.next = if start < end {
            Next::At(end)
        } else if end < length {
            // Past an empty match, a character further.
            Next::At(end + width(hay, end))
        } else {
            Next::Done
        };
        debug_assert!(
            match searching.next {
                Next::At(next) => place < next && next <= length,
                _ => true,
            },
            "the next search begins past this one's place"
        );
        Ok(Some(answer))
    }

    /// The leftmost match at or after `place` and the longest there, for
    /// a pattern without `^`; none without a match.
    fn bounds_from<const LOOKS: bool>(
        &self,
        hay: &[u8],
        place: usize,
        searching: &mut Searching,
        bits: &mut [u64],
        budget: &mut u64,
    ) -> Result<Option<(usize, usize)>, CallError> {
        let length = hay.len();
        // A literal every match holds, looked for once, from the first
        // search's place.
        if !searching.held {
            if let Some(literal) = &self.held {
                check(budget)?;
                let found = literal.find(hay, Span::from(place..length));
                charge(budget, found.map_or(length, |span| span.start) - place + 1);
                if found.is_none() {
                    return Ok(None);
                }
            }
            searching.held = true;
        }
        let Some(start) = self.start_from::<LOOKS>(hay, place, searching, bits, budget)? else {
            return Ok(None);
        };
        let end = match (start, &self.whole) {
            ((_, Some(end)), _) => end,
            // Tied to the end, the start found backward from it.
            ((_, None), None) => length,
            ((start, None), Some(whole)) => {
                let mut last = None;
                let steps = whole
                    .forward_to_end::<LOOKS>(hay, start, length, budget, |end| last = Some(end))?;
                searching.walks = searching
                    .walks
                    .checked_sub(steps as u64)
                    .ok_or(CallError::GaveUp)?;
                let Some(end) = last else {
                    return Ok(None);
                };
                end
            }
        };
        Ok(Some((start.0, end)))
    }

    /// The leftmost start at or after `place`, and its end where the walk
    /// that found the start gave it; none without a match. Until the
    /// literals a match begins with leave it to the walk back from the
    /// end, the candidates give the start, within one walk of the string
    /// over all its searches; that walk is made once, and marks in `bits`
    /// every start from the place of the search that needs it on.
    fn start_from<const LOOKS: bool>(
        &self,
        hay: &[u8],
        place: usize,
        searching: &mut Searching,
        bits: &mut [u64],
        budget: &mut u64,
    ) -> Result<Option<(usize, Option<usize>)>, CallError> {
        let length = hay.len();
        let mut from = place;
        if !searching.marked {
            if let (false, Some(starts), Some(whole)) = (self.end, &self.starts, &self.whole) {
                let unchecked = LOOKS && searching.unchecked;
                let found = candidates::<LOOKS>(
                    starts,
                    whole,
                    hay,
                    place,
                    &mut searching.within,
                    unchecked,
                    budget,
                )?;
                // Checked after the candidates: until the first walk,
                // which they check before, `within` covers the string, so
                // they give `Back` only after a walk, and with no walk no
                // match and no later search.
                if LOOKS {
                    searching.unchecked = false;
                }
                match found {
                    Candidates::Found(found) => return Ok(found),
                    Candidates::Back(at) => from = at,
                }
            }
            let Some(leftmost) = &self.leftmost else {
                return Ok(None);
            };
            if LOOKS && searching.unchecked {
                searching.unchecked = false;
                ascii(hay, budget)?;
            }
            let words = &mut bits[from / 64..=length / 64];
            check(budget)?;
            words.fill(0);
            charge_words(budget, words.len());
            let characters = LOOKS && self.inside;
            leftmost.backward::<LOOKS>(hay, from, length, budget, |start| {
                if !characters || begins(hay, start) {
                    bits[start / 64] |= 1 << (start % 64);
                }
                false
            })?;
            searching.marked = true;
        }
        Ok(above(bits, from, length / 64, budget)?.map(|start| (start, None)))
    }
}

/// What a string's search keeps between its matches.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Searching {
    next: Next,
    /// The steps left of the candidates' walks, one walk of the string
    /// over all its searches.
    within: usize,
    /// The steps left of the string's budget of the walks to the ends.
    walks: u64,
    /// Whether the walk back from the end marked every start from a place
    /// at or before the next search's.
    marked: bool,
    /// Whether the literal every match holds, if any, was found.
    held: bool,
    /// Whether the string's bytes are still to be checked for a byte past
    /// ASCII before its first walk ([`ascii`]).
    unchecked: bool,
}

/// What the next call of a string's search does.
#[derive(Clone, Copy, Debug)]
enum Next {
    /// Counts the characters before the first search.
    Count(usize),
    /// Searches from this byte.
    At(usize),
    /// Gives no match: the string has no more.
    Done,
    /// Gives the error again.
    Failed(CallError),
}

impl Searching {
    /// The search of a string of `length` bytes from its character
    /// `start` on.
    pub(crate) fn new(engine: &Engine, length: usize, start: usize) -> Searching {
        Searching {
            next: Next::Count(start),
            within: length + 1,
            walks: (length as u64 + 1).saturating_mul(engine.allowance),
            marked: false,
            held: false,
            unchecked: engine.past_ascii,
        }
    }
}

/// The leftmost start of a match in `hay` at or after `from`, the last
/// start the walk back from the string's end sees, where a character
/// begins ([`begins`]) for a pattern with `\Y`, `CHARACTERS`; none without
/// one. Out of line: the search that would inline it holds the walk's
/// values on the stack, two loads a byte more.
#[inline(never)]
fn leftmost_start<const LOOKS: bool, const CHARACTERS: bool>(
    leftmost: &Walker,
    hay: &[u8],
    from: usize,
    budget: &mut impl Budget,
) -> Result<Option<usize>, CallError> {
    let mut first = None;
    leftmost.backward::<LOOKS>(hay, from, hay.len(), budget, |start| {
        if !CHARACTERS || begins(hay, start) {
            first = Some(start);
        }
        false
    })?;
    Ok(first)
}

/// The check of `hay`'s bytes for a byte past ASCII, made once a string,
/// before its first walk, for a pattern that gives strings up, as a bound
/// of a word that reads an `alnum` past ASCII cannot be read on bytes
/// beside such a byte: [`CallError::GaveUp`] where the string holds one.
/// The steps before the first walk read no bound. A unit of the call's
/// `budget`, a step a byte up to the first byte past ASCII and one more,
/// at most one more step than the string has bytes. Only a search that
/// looks makes it, as only a pattern with a bound needs it.
#[inline(always)]
fn ascii(hay: &[u8], budget: &mut impl Budget) -> Result<(), CallError> {
    budget.check()?;
    let past = hay.iter().position(|byte| !byte.is_ascii());
    budget.charge(past.unwrap_or(hay.len()) + 1);
    if past.is_some() {
        return Err(CallError::GaveUp);
    }
    Ok(())
}

/// Whether a character begins at `at` of `hay`, or `at` is its end: a
/// match starts there. The walk back reads bytes, so it sees the empty
/// match of `\Y` between two bytes of a character too, which PostgreSQL,
/// whose places are characters, never sees; every other part reads whole
/// characters, and every other constraint holds beside a byte of a word
/// or an end of the string alone.
fn begins(hay: &[u8], at: usize) -> bool {
    hay.get(at).is_none_or(|&byte| byte & 0xc0 != 0x80)
}

/// Where the search of each string of a batch begins: its first byte, for
/// [`Regex::find_batch`](crate::Regex::find_batch), or a character past
/// the first, for [`Regex::find_batch_from`](crate::Regex::find_batch_from).
/// Each is a type of its own, so that the search of the first byte keeps
/// its code, the place a constant there.
pub(crate) trait Place: Copy {
    /// The byte where a string's search begins, found: [`First`] itself,
    /// a constant 0, for the first byte, else a number.
    type At: Into<usize> + Copy;

    /// Whether each string's search is a call of its own, also where the
    /// budget is not checked ([`Engine::find_each`]).
    const APART: bool;

    /// The most steps the places of strings of `bytes` bytes in all take.
    fn most(self, bytes: u64) -> u64;

    /// The byte of `hay` where its search begins, within the call's
    /// `budget`; none where no match lies from there.
    fn of(
        self,
        engine: &Engine,
        hay: &[u8],
        budget: &mut impl Budget,
    ) -> Result<Option<Self::At>, CallError>;
}

/// The first byte: no step.
#[derive(Clone, Copy)]
pub(crate) struct First;

impl Place for First {
    type At = First;
    const APART: bool = false;

    #[inline(always)]
    fn most(self, _: u64) -> u64 {
        0
    }

    #[inline(always)]
    fn of(self, _: &Engine, _: &[u8], _: &mut impl Budget) -> Result<Option<First>, CallError> {
        Ok(Some(First))
    }
}

/// The first byte is 0.
impl From<First> for usize {
    #[inline(always)]
    fn from(_: First) -> usize {
        0
    }
}

/// The byte where this character begins, past the first: the count of
/// the characters before it, [`place_of`], a step a byte at most.
#[derive(Clone, Copy)]
pub(crate) struct Character(pub(crate) usize);

impl Place for Character {
    type At = usize;
    const APART: bool = true;

    #[inline(always)]
    fn most(self, bytes: u64) -> u64 {
        bytes
    }

    #[inline(always)]
    fn of(
        self,
        engine: &Engine,
        hay: &[u8],
        budget: &mut impl Budget,
    ) -> Result<Option<usize>, CallError> {
        // `^` matches at the string's start alone: from a character past
        // it, no match, and nothing to count.
        if engine.start {
            return Ok(None);
        }
        place_of(hay, self.0, budget)
    }
}

/// The byte where the character `start` of `hay` begins, a byte other
/// than 0x80 to 0xBF beginning one; the string's length for a start at
/// its count of characters, none past it. A unit of the call's `budget`,
/// a step a byte of the characters before the start; a count of none,
/// or over the empty string, does no step and is no unit.
fn place_of(
    hay: &[u8],
    start: usize,
    budget: &mut impl Budget,
) -> Result<Option<usize>, CallError> {
    if start == 0 {
        return Ok(Some(0));
    }
    if hay.is_empty() {
        return Ok(None);
    }
    budget.check()?;
    let mut chars = 0;
    for (at, &byte) in hay.iter().enumerate() {
        if byte & 0xc0 != 0x80 {
            if chars == start {
                budget.charge(at);
                return Ok(Some(at));
            }
            chars += 1;
        }
    }
    budget.charge(hay.len());
    Ok((chars == start).then_some(hay.len()))
}

/// The bytes of the character at `at`, one where they are not UTF-8.
fn width(hay: &[u8], at: usize) -> usize {
    hay[at..hay.len().min(at + 4)]
        .utf8_chunks()
        .next()
        .and_then(|chunk| chunk.valid().chars().next())
        .map_or(1, char::len_utf8)
}

/// What the literals a match begins with tell of its leftmost start.
enum Candidates {
    /// The start, and its end where the candidate's walk gave it; or no
    /// match.
    Found(Option<(usize, Option<usize>)>),
    /// No match starts before this place, and the walk back from the end
    /// gives the start.
    Back(usize),
}

/// The candidates, the literals a match begins with, from `from` on, and
/// their walks forward, within `within` steps, which they lessen; where
/// `unchecked`, the string's bytes are checked for a byte past ASCII
/// ([`ascii`]) before the first walk.
#[inline(always)]
fn candidates<const LOOKS: bool>(
    starts: &Prefilter,
    whole: &Walker,
    hay: &[u8],
    mut from: usize,
    within: &mut usize,
    mut unchecked: bool,
    budget: &mut impl Budget,
) -> Result<Candidates, CallError> {
    let length = hay.len();
    loop {
        let limit = length.min(from + *within);
        // A scan of no bytes does no step and is no unit.
        if from < limit {
            budget.check()?;
        }
        let Some(span) = starts.find(hay, Span::from(from..limit)) else {
            budget.charge(limit - from);
            if limit == length {
                // No literal a match begins with: no match.
                return Ok(Candidates::Found(None));
            }
            return Ok(Candidates::Back(from));
        };
        // A literal that begins before the candidate and runs past the
        // budget's end was not seen: a candidate after it is the leftmost
        // only where no literal can run past.
        if limit < length && span.start + starts.max_needle_len() > limit {
            budget.charge(limit - from);
            return Ok(Candidates::Back(from));
        }
        budget.charge(span.start - from);
        *within -= span.start - from;
        if LOOKS && unchecked {
            unchecked = false;
            ascii(hay, budget)?;
        }
        let mut last = None;
        let ended =
            whole.forward_within::<LOOKS>(hay, span.start, length, within, budget, |end| {
                last = Some(end);
            })?;
        match (ended, last) {
            (true, Some(end)) => return Ok(Candidates::Found(Some((span.start, Some(end))))),
            // The leftmost start, as no candidate before it matched; its
            // end from the walk forward.
            (false, Some(_)) => return Ok(Candidates::Found(Some((span.start, None)))),
            (true, None) => from = span.start + 1,
            (false, None) => return Ok(Candidates::Back(span.start)),
        }
    }
}

/// Divides the piece from `begin` to `end`, which `node` matches unless it
/// is the root with both anchors, and records each group's piece; false
/// when a concatenation finds no place, so that the piece does not match.
/// Each concatenation's clearing of its words, its walks and its looks
/// down the words are units of the call's `budget`.
fn divide<const LOOKS: bool>(
    node: &Node,
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    captures: &mut Captures,
    budget: &mut impl Budget,
) -> Result<bool, CallError> {
    match node {
        Node::Plain => Ok(true),
        Node::Capture(group, inner) => {
            captures.set(*group, begin, end);
            divide::<LOOKS>(inner, hay, begin, end, bits, captures, budget)
        }
        Node::Concat {
            left,
            right,
            left_forward,
            right_backward,
            right_forward,
        } => {
            // The words of the piece's positions only, so that a long
            // string before costs a short one nothing.
            let words = &mut bits[begin / 64..=end / 64];
            budget.check()?;
            words.fill(0);
            budget.charge_words(words.len());
            let sides = (&**left_forward, &**right_backward);
            let place = match right_forward.as_deref() {
                Some(right_forward) => {
                    in_order::<LOOKS>(sides, right_forward, hay, begin, end, bits, budget)?
                }
                None => by_two_walks::<LOOKS>(sides, hay, begin, end, bits, budget)?,
            };
            let Some(middle) = place else {
                return Ok(false);
            };
            Ok(
                divide::<LOOKS>(left, hay, begin, middle, bits, captures, budget)?
                    && divide::<LOOKS>(right, hay, middle, end, bits, captures, budget)?,
            )
        }
    }
}

/// The steps a walk from a candidate is charged for its start, beside its
/// own: about the instructions of its call and of the look for the
/// candidate, so that candidates that fail at once spend the budget too.
const START: usize = 4;

/// The place of a concatenation in `begin..end`, by PostgreSQL's order:
/// the candidates, the ends of the left side's matches from `begin`, and
/// from the last down the first after which the right side matches the
/// rest, the walks within one walk of the piece; past it, the largest
/// start of the right side back from the end that is a candidate.
fn in_order<const LOOKS: bool>(
    (left_forward, right_backward): (&Walker, &Walker),
    right_forward: &Walker,
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    budget: &mut impl Budget,
) -> Result<Option<usize>, CallError> {
    let mut last = None;
    left_forward.forward::<LOOKS>(hay, begin, end, budget, |middle| {
        bits[middle / 64] |= 1 << (middle % 64);
        last = Some(middle);
    })?;
    let Some(mut middle) = last else {
        return Ok(None);
    };
    // Each walk is charged for its start, which the budget holds for the
    // first.
    let mut within = end - begin + 1 + START;
    loop {
        within = within.saturating_sub(START);
        let mut matched = false;
        let walked =
            right_forward.forward_within::<LOOKS>(hay, middle, end, &mut within, budget, |at| {
                matched |= at == end;
            })?;
        if !walked {
            let mut found = None;
            right_backward.backward::<LOOKS>(hay, begin, end, budget, |at| {
                let candidate = bits[at / 64] >> (at % 64) & 1 == 1;
                if candidate {
                    found = Some(at);
                }
                candidate
            })?;
            return Ok(found);
        }
        if matched {
            return Ok(Some(middle));
        }
        let Some(next) = below(bits, begin / 64, middle, budget)? else {
            return Ok(None);
        };
        middle = next;
    }
}

/// The place of a concatenation in `begin..end` where its right side has
/// no automaton forward: the starts of the right side, back from the end,
/// then the last end of the left side among them, two walks of the piece.
fn by_two_walks<const LOOKS: bool>(
    (left_forward, right_backward): (&Walker, &Walker),
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    budget: &mut impl Budget,
) -> Result<Option<usize>, CallError> {
    right_backward.backward::<LOOKS>(hay, begin, end, budget, |middle| {
        bits[middle / 64] |= 1 << (middle % 64);
        false
    })?;
    let mut chosen = None;
    left_forward.forward::<LOOKS>(hay, begin, end, budget, |middle| {
        if bits[middle / 64] >> (middle % 64) & 1 == 1 {
            chosen = Some(middle);
        }
    })?;
    Ok(chosen)
}

/// The largest candidate below `at` in `bits`, among the words from
/// `first` up, which hold no other bit; the words passed, a unit of the
/// call's `budget` where it passes any, are charged a step each.
fn below(
    bits: &[u64],
    first: usize,
    at: usize,
    budget: &mut impl Budget,
) -> Result<Option<usize>, CallError> {
    let mut word = at / 64;
    let mut set = bits[word] & ((1 << (at % 64)) - 1);
    if set == 0 && word != first {
        budget.check()?;
        let top = word;
        while set == 0 && word != first {
            word -= 1;
            set = bits[word];
        }
        budget.charge_words(top - word);
    }
    if set == 0 {
        return Ok(None);
    }
    Ok(Some(word * 64 + 63 - set.leading_zeros() as usize))
}

/// The first mark at or after `at` in `bits`, among the words up to
/// `last`, which hold no bit past the string's end; the words passed, a
/// unit of the call's `budget` where it passes any, are charged a step
/// each.
fn above(
    bits: &[u64],
    at: usize,
    last: usize,
    budget: &mut u64,
) -> Result<Option<usize>, CallError> {
    let mut word = at / 64;
    let mut set = bits[word] & (u64::MAX << (at % 64));
    if set == 0 && word != last {
        check(budget)?;
        let bottom = word;
        while set == 0 && word != last {
            let passed = word;
            word += 1;
            debug_assert!(word > passed, "the look up the marks moves on");
            set = bits[word];
        }
        charge_words(budget, word - bottom);
    }
    if set == 0 {
        return Ok(None);
    }
    let found = word * 64 + set.trailing_zeros() as usize;
    debug_assert!(found >= at, "a mark at or after the place");
    Ok(Some(found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;
    use crate::tree::tree;

    /// The bound of a covered batch in `u64`, past what 32 bits hold:
    /// covered at its exact value and not a step below; never where it
    /// passes `u64`, nor over a string past 4 KiB.
    #[test]
    fn the_bound_of_a_covered_batch() {
        let regex = crate::Regex::new("(a*)(b)").expect("a pattern of the forms");
        let engine = &regex.engine;
        let (walks, passes) = engine.walks();
        let (strings, bytes) = (1_u64 << 20, 1_u64 << 32);
        let most = walks * (bytes + strings) + passes * (bytes / 64 + strings);
        assert!(most > u64::from(u32::MAX));
        assert!(engine.covers(strings, bytes, 4096, most));
        assert!(!engine.covers(strings, bytes, 4096, most - 1));
        assert!(!engine.covers(strings, bytes, 4097, u64::MAX));
        assert!(!engine.covers(1, u64::MAX, 0, u64::MAX));
        assert!(!engine.covers(u64::MAX, 0, 0, u64::MAX));
    }

    /// Steps charged in `u64` are counted as charged, past what 32 bits
    /// hold.
    #[test]
    fn steps_past_32_bits_counted_as_charged() {
        let mut budget = u64::MAX;
        let steps = (1_u64 << 33) + 7;
        let ((), count) = crate::count::counted(|| charge_steps(&mut budget, steps));
        assert_eq!((count.steps, u64::MAX - budget), (steps, steps));
    }

    /// A pattern without a constraint, whatever its anchors, groups,
    /// classes and branches, searches by the walks that look at nothing.
    #[test]
    fn a_pattern_without_a_constraint_looks_at_nothing() {
        for pattern in [
            "^(a)(b)$",
            "^abc(x+)y",
            "google(x)",
            "(a)b$",
            "[^a]|b*",
            "x(,|y)",
        ] {
            let parsed = parse(pattern).unwrap();
            let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
            assert!(!engine.looks(), "{pattern}");
        }
    }

    /// The memory a building charged is that of its automata, the bits
    /// of their settled states and the searches of its literals; an
    /// engine adds its prefix and the boxes of its tree to it.
    #[test]
    fn the_memory_an_engine_holds() {
        fn walkers(node: &Node) -> usize {
            match node {
                Node::Plain => 0,
                Node::Capture(_, node) => walkers(node),
                Node::Concat {
                    left,
                    right,
                    left_forward,
                    right_backward,
                    right_forward,
                } => {
                    walkers(left)
                        + walkers(right)
                        + left_forward.memory_usage()
                        + right_backward.memory_usage()
                        + right_forward.as_deref().map_or(0, Walker::memory_usage)
                }
            }
        }
        for pattern in [
            "^(a)(b)$",
            "^abc(x+)y",
            "google(x)",
            "(a)b$",
            "[ab][ab]0123(.*)",
        ] {
            let parsed = parse(pattern).unwrap();
            let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
            let searches = engine.starts.as_ref().map_or(0, Prefilter::memory_usage)
                + engine.held.as_ref().map_or(0, Prefilter::memory_usage);
            let automata = engine.whole.as_ref().map_or(0, Walker::memory_usage)
                + engine.leftmost.as_ref().map_or(0, Walker::memory_usage)
                + walkers(&engine.root);
            assert_eq!(engine.charged, automata + searches, "{pattern}");
            assert_eq!(
                engine.memory_usage(),
                engine.charged + engine.prefix.len() + engine.root.boxes(),
                "{pattern}"
            );
        }
        // A concatenation of two groups: its two boxes, one a group's, and
        // a box for each of its three walkers.
        let parsed = parse("^(a)(b)$").unwrap();
        let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
        assert_eq!(
            engine.root.boxes(),
            4 * size_of::<Node>() + 3 * size_of::<Walker>()
        );
        // Groups over concatenations: the two concatenations' four boxes
        // and six of their walkers, and a box for each of the two groups.
        let parsed = parse("^a(b(c))$").unwrap();
        let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
        assert_eq!(
            engine.root.boxes(),
            6 * size_of::<Node>() + 6 * size_of::<Walker>()
        );
        // A prefix kept, so that the engine's sum counts it.
        let parsed = parse("^abc(x+)y").unwrap();
        let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
        assert!(!engine.prefix.is_empty());
    }

    fn bounds(pattern: &str, hay: &str) -> Option<core::ops::Range<usize>> {
        let regex = crate::Regex::new(pattern).unwrap();
        let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(hay.len())];
        regex
            .find(hay.as_bytes(), &mut scratch, &mut { u64::MAX })
            .unwrap()
            .get(0)
    }

    /// A walk to the end stops only where every rest of valid UTF-8
    /// matches: not after `/` in `^/[^/]*$`, which a second `/` refuses,
    /// nor before a refused character of two to four bytes, nor where a
    /// single look ahead would keep the state but the largest set does
    /// not, as with `.?.?` before the end.
    #[test]
    fn walks_stop_only_where_every_rest_matches() {
        assert_eq!(bounds("^/[^/]*$", "/a/b"), None);
        assert_eq!(bounds("^/[^/]*$", "/ab"), Some(0..3));
        for (refused, hay) in [("é", "aXé"), ("€", "aX€"), ("😀", "aX😀")] {
            assert_eq!(bounds(&format!("^a[^{refused}]*$"), hay), None, "{hay}");
            assert_eq!(
                bounds(&format!("^a[^{refused}]*"), hay),
                Some(0..2),
                "{hay}"
            );
        }
        assert_eq!(bounds("^a.?.?$", "aXYZ"), None);
        assert_eq!(bounds("^a.?.?", "aXYZ"), Some(0..3));
        assert_eq!(bounds("^(a)(.?.?)$", "aXYZ"), None);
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
                .find_batch(&first, &mut scratch, &mut answers, &mut { u64::MAX })
                .unwrap();
            assert_eq!(answers[1].matched(), Ok(true), "{pattern:?}");
            let second: [&[u8]; 2] = [matched.as_bytes(), refused.as_bytes()];
            regex
                .find_batch(&second, &mut scratch, &mut answers, &mut { u64::MAX })
                .unwrap();
            let alone = regex
                .find(refused.as_bytes(), &mut scratch, &mut { u64::MAX })
                .unwrap();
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
            .find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            .unwrap();
        for (hay, answer) in haystacks.iter().zip(&answers) {
            let alone = regex.find(hay, &mut scratch, &mut { u64::MAX }).unwrap();
            assert_eq!(*answer, alone, "{hay:?}");
        }
        assert_eq!(answers[18].get(0), Some(2..9));
    }

    /// A piece that begins past 0 looks for its candidates backwards:
    /// `^x(.*)(y[a-z]{30})$`, the inner piece from 1, its candidates
    /// looked for from the word of the end down into the word of its
    /// start, and across the word of position 4 096.
    #[test]
    fn candidates_down_to_the_word_of_the_piece() {
        let regex = crate::Regex::new("^x(.*)(y[a-z]{30})$").unwrap();
        for before in [40, 4080] {
            let hay = format!("x{}y{}", "a".repeat(before), "a".repeat(30));
            let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(hay.len())];
            let answer = regex
                .find(hay.as_bytes(), &mut scratch, &mut { u64::MAX })
                .unwrap();
            let y = before + 1;
            assert_eq!(
                (answer.get(1), answer.get(2)),
                (Some(1..y), Some(y..y + 31)),
                "{before}"
            );
        }
    }

    /// The automata and the concatenations counted on the tree, by which
    /// the memory of building is shared out, are those the engine needs
    /// and whose divisions walk, under each pair of anchors; each
    /// concatenation has the right side forward too where it fits, which
    /// the root of `^x(.*)(y[a-z]{30})$`, `.*` before 30 letters that a
    /// `y` begins, does not, nor, past its share of building, a part as
    /// costly to build as `(?:(?:a|b?){36}){36}`, which a share of a
    /// half would build.
    #[test]
    fn the_automata_counted_are_those_built() {
        for (pattern, needed, built, concatenations) in [
            ("a", 2, 2, 0),
            ("^a", 1, 1, 0),
            ("a$", 1, 1, 0),
            ("^a$", 1, 1, 0),
            ("(a)(b)", 4, 5, 1),
            ("^(a)(b)", 3, 4, 1),
            ("(a)(b)$", 3, 4, 1),
            ("^(a)(b)$", 2, 3, 1),
            ("^((a)(b))$", 2, 3, 1),
            ("(a)(b)(c)", 6, 8, 2),
            ("((a)(b))((c)(d))", 8, 11, 3),
            (r"^https?://(?:www\.)?([^/]+)/.*$", 4, 6, 2),
            ("^x(.*)(y[a-z]{30})$", 4, 5, 2),
            ("^(x)((?:(?:a|b?){36}){36})$", 2, 2, 1),
        ] {
            let parsed = parse(pattern).unwrap();
            let tree = tree(&parsed.node);
            assert_eq!(automata(&parsed, &tree), needed, "{pattern:?}");
            assert_eq!(concats(&tree), concatenations, "{pattern:?}");
            let (walks, concats) = Engine::build(&parsed, &tree).unwrap().built();
            assert_eq!(
                (walks, concats),
                (built, concatenations as u64),
                "{pattern:?}"
            );
        }
    }

    /// The bounds of every match of `pattern` over `hay` from its
    /// character `start`, over a scratch area left full.
    fn every(pattern: &str, hay: &[u8], start: usize) -> Vec<core::ops::Range<usize>> {
        let regex = crate::Regex::new(pattern).unwrap();
        let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(hay.len())];
        let mut budget = u64::MAX;
        let mut matches = regex.matches(hay, start, &mut scratch, &mut budget);
        let mut found = Vec::new();
        while let Some(answer) = matches.next_match().unwrap() {
            assert_eq!(answer.matched(), Ok(true), "a match given is a match");
            found.push(answer.get(0).unwrap());
        }
        assert_eq!(matches.next_match(), Ok(None), "{pattern:?}");
        found
    }

    /// `\Y` holds between the two bytes of `é`, neither a byte of a word,
    /// which the walk back reads; but a match starts where a character
    /// begins or at the string's end, as PostgreSQL's places are
    /// characters: the first match from the second character of `aé`, and
    /// every match of it, is the empty piece at its end, not inside `é`;
    /// as are the first match of `\Y` from that character by a batch and
    /// every match of `\Y$`.
    #[test]
    #[allow(
        clippy::single_range_in_vec_init,
        reason = "the bounds of one match, not a range of values"
    )]
    fn the_starts_of_no_bound_at_characters() {
        let c = crate::properties::c_classes();
        let options = crate::Options::new().classes(crate::properties::given(&c));
        let every_of = |pattern: &str, hay: &str, start: usize| {
            let regex = crate::Regex::with_options(pattern, options).unwrap();
            let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(hay.len())];
            let mut budget = u64::MAX;
            let mut matches = regex.matches(hay.as_bytes(), start, &mut scratch, &mut budget);
            let mut found = Vec::new();
            while let Some(answer) = matches.next_match().unwrap() {
                found.push(answer.get(0).unwrap());
            }
            found
        };
        assert_eq!(every_of(r"\Y", "aé", 0), [3..3]);
        assert_eq!(every_of(r"\Y", "aé", 1), [3..3]);
        assert_eq!(every_of(r"\Y", "é", 0), [0..0, 2..2]);
        assert_eq!(every_of(r"\Y$", "aé€", 1), [6..6]);
        assert!(every_of(r"x?\Y", "a€b", 0).is_empty());
        assert!(every_of(r"a\Y", "aé", 0).is_empty());
        let regex = crate::Regex::with_options(r"\Y", options).unwrap();
        let haystacks: [&[u8]; 3] = ["aé".as_bytes(), "a€".as_bytes(), b"ab"];
        let mut scratch = [u64::MAX; 1];
        let mut answers = [crate::Captures::default(); 3];
        let found =
            regex.find_batch_from(&haystacks, 1, &mut scratch, &mut answers, &mut { u64::MAX });
        assert_eq!(found, Ok(3));
        assert_eq!(
            answers.map(|answer| answer.get(0)),
            [Some(3..3), Some(4..4), Some(1..1)]
        );
        let mut answers = [crate::Captures::default(); 1];
        regex
            .find_batch(&["€".as_bytes()], &mut scratch, &mut answers, &mut {
                u64::MAX
            })
            .unwrap();
        assert_eq!(answers[0].get(0), Some(0..0));
    }

    /// A start counts characters: on characters of two to four bytes,
    /// where a start in bytes would fall inside one, the first search
    /// begins at the byte where the character begins. A start at the
    /// string's count of characters searches once, at its end, and one
    /// past it finds nothing; an empty match steps a character of one to
    /// four bytes, or a byte where the bytes are not UTF-8.
    #[test]
    #[allow(
        clippy::single_range_in_vec_init,
        reason = "the bounds of one match, not a range of values"
    )]
    fn starts_on_characters_of_several_bytes() {
        // `a`, `é`, `€`, `😀` and `b`: one, two, three, four and one bytes.
        let hay = "aé€😀b".as_bytes();
        let ends = [1, 3, 6, 10, 11];
        for start in 0..5 {
            let begins = [0, 1, 3, 6, 10];
            let all: Vec<_> = (start..5).map(|at| begins[at]..ends[at]).collect();
            assert_eq!(every(".", hay, start), all, "{start}");
        }
        assert!(every(".", hay, 5).is_empty());
        assert_eq!(every("x*", hay, 5), [11..11]);
        assert!(every("x*", hay, 6).is_empty());
        assert!(every("x*", hay, 99).is_empty());
        assert_eq!(
            every("x*", hay, 0),
            [0..0, 1..1, 3..3, 6..6, 10..10, 11..11]
        );
        assert_eq!(every("x*", hay, 3), [6..6, 10..10, 11..11]);
        // `^` once, from 0 alone; `$` at the end.
        assert_eq!(every("^.", hay, 0), [0..1]);
        assert!(every("^.", hay, 1).is_empty());
        assert_eq!(every("^x*", hay, 0), [0..0]);
        assert_eq!(every(".$", hay, 2), [10..11]);
        assert_eq!(every("x*$", hay, 3), [11..11]);
        // The empty string: one search from 0, none past it.
        assert_eq!(every("x*", b"", 0), [0..0]);
        assert!(every("x*", b"", 1).is_empty());
        assert_eq!(every("x*", "é€a".as_bytes(), 0), [0..0, 2..2, 5..5, 6..6]);
        // Bytes that are not UTF-8: a byte a step.
        assert_eq!(
            every("x*", &[0xff, 0xc3, b'a'], 0),
            [0..0, 1..1, 2..2, 3..3]
        );
        // A match from the start's character to the end, and the empty
        // match after it.
        assert_eq!(every("[^a]*", hay, 1), [1..11, 11..11]);
    }

    /// The marks of the starts, made once by the walk back from the end,
    /// stay past each division, which clears the words of its piece: over
    /// 130 letters `(.)(.)`, whose matches end inside a word and at its
    /// edge, from 0 and from 1; and `(a*)(x?)` over 63 `a`, `x` and ten
    /// `ya`, a match to the edge of the first word, then an empty match
    /// at each `y` and a match of each `a`.
    #[test]
    fn the_marks_kept_past_a_division() {
        let hay = "ab".repeat(65);
        let pairs: Vec<_> = (0..65).map(|at| 2 * at..2 * at + 2).collect();
        assert_eq!(every("(.)(.)", hay.as_bytes(), 0), pairs);
        let from_one: Vec<_> = (0..64).map(|at| 2 * at + 1..2 * at + 3).collect();
        assert_eq!(every("(.)(.)", hay.as_bytes(), 1), from_one);
        let hay = format!("{}x{}", "a".repeat(63), "ya".repeat(10));
        let mut expected = Vec::new();
        expected.push(0..64);
        for y in (64..84).step_by(2) {
            expected.extend([y..y, y + 1..y + 2]);
        }
        expected.push(84..84);
        assert_eq!(every("(a*)(x?)", hay.as_bytes(), 0), expected);
    }

    /// The first match of each of `haystacks` from the character `start`
    /// by one batch, over a scratch area left full, each against the first
    /// that `matches` gives: the bounds of each match, none without one.
    fn first_from(
        pattern: &str,
        haystacks: &[&[u8]],
        start: usize,
    ) -> Vec<Option<core::ops::Range<usize>>> {
        let regex = crate::Regex::new(pattern).unwrap();
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; crate::Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        let found = regex.find_batch_from(haystacks, start, &mut scratch, &mut answers, &mut {
            u64::MAX
        });
        assert_eq!(found, Ok(haystacks.len()), "{pattern:?}");
        for (hay, answer) in haystacks.iter().zip(&answers) {
            let mut budget = u64::MAX;
            let mut matches = regex.matches(hay, start, &mut scratch, &mut budget);
            let first = matches.next_match().unwrap().unwrap_or_default();
            assert_eq!(*answer, first, "{pattern:?} on {hay:?} from {start}");
        }
        answers.iter().map(|answer| answer.get(0)).collect()
    }

    /// The first match from a start, by a batch: from 0, as `find_batch`;
    /// from 1, and from characters of two to four bytes, at the byte where
    /// each begins; at a string's count of characters, once at its end,
    /// and past it none, the strings of a batch each at its own count; `^`
    /// from 0 alone; `$` at the end; and groups divided as the first match
    /// of `matches` divides them.
    #[test]
    #[allow(
        clippy::single_range_in_vec_init,
        reason = "the bounds of one match, not a range of values"
    )]
    fn the_first_match_from_a_start() {
        // `a`, `é`, `€`, `😀` and `b`: one, two, three, four and one bytes.
        let several = "aé€😀b".as_bytes();
        let begins = [0, 1, 3, 6, 10, 11];
        let ends = [1, 3, 6, 10, 11];
        for start in 0..5 {
            let at = begins[start];
            assert_eq!(first_from(".", &[several], start), [Some(at..ends[start])]);
            assert_eq!(first_from("x*", &[several], start), [Some(at..at)]);
            assert_eq!(
                first_from("[^a]+", &[several], start),
                [Some(at.max(1)..11)]
            );
        }
        let batch: [&[u8]; 4] = [several, b"ab", b"", "é".as_bytes()];
        assert_eq!(
            first_from("x*", &batch, 1),
            [Some(1..1), Some(1..1), None, Some(2..2)]
        );
        assert_eq!(
            first_from("x*", &batch, 2),
            [Some(3..3), Some(2..2), None, None]
        );
        assert_eq!(
            first_from("x*", &batch, 5),
            [Some(11..11), None, None, None]
        );
        assert_eq!(first_from("x*", &batch, 6), [None, None, None, None]);
        assert_eq!(
            first_from("x*", &batch, usize::MAX),
            [None, None, None, None]
        );
        assert_eq!(
            first_from("x*", &batch, 0),
            [Some(0..0), Some(0..0), Some(0..0), Some(0..0)]
        );
        assert_eq!(
            first_from("^.", &batch, 0),
            [Some(0..1), Some(0..1), None, Some(0..2)]
        );
        assert_eq!(first_from("^x*", &batch, 1), [None, None, None, None]);
        assert_eq!(first_from("^x*$", &[b""], 1), [None]);
        assert_eq!(
            first_from(".$", &batch, 1),
            [Some(10..11), Some(1..2), None, None]
        );
        assert_eq!(
            first_from("b$", &batch, 4),
            [Some(10..11), None, None, None]
        );
        let regex = crate::Regex::new("([a-c])(b*)").unwrap();
        let hay: &[u8] = b"cabbab";
        let mut scratch = [0; 1];
        let mut answers = [Captures::default()];
        regex
            .find_batch_from(&[hay], 2, &mut scratch, &mut answers, &mut { u64::MAX })
            .unwrap();
        assert_eq!(
            (0..=2)
                .map(|group| answers[0].get(group))
                .collect::<Vec<_>>(),
            [Some(2..4), Some(2..3), Some(3..4)]
        );
        assert_eq!(first_from("(a)(b+)", &[hay], 2), [Some(4..6)]);
        assert_eq!(first_from("(a)(b+)", &[hay], 1), [Some(1..4)]);
    }

    /// A call from a start refused for its room writes nothing, as
    /// `find_batch`'s: a scratch area too short for the longest string,
    /// and fewer slots than strings.
    #[test]
    fn the_room_of_a_call_from_a_start() {
        let regex = crate::Regex::new("(a*)").unwrap();
        let marked = regex.find(b"aa", &mut [0], &mut { u64::MAX }).unwrap();
        let long = [b'a'; 64];
        let mut answers = [marked; 2];
        let (mut scratch, mut budget) = ([u64::MAX; 1], u64::MAX);
        assert_eq!(
            regex.find_batch_from(&[b"a", &long], 3, &mut scratch, &mut answers, &mut budget),
            Err(CallError::ScratchTooSmall)
        );
        assert_eq!(
            (answers, scratch, budget),
            ([marked; 2], [u64::MAX], u64::MAX)
        );
        let mut scratch = [u64::MAX; 2];
        assert_eq!(
            regex.find_batch_from(
                &[b"a", &long],
                3,
                &mut scratch,
                &mut answers[..1],
                &mut budget
            ),
            Err(CallError::TooFewSlots)
        );
        assert_eq!(
            (answers, scratch, budget),
            ([marked; 2], [u64::MAX; 2], u64::MAX)
        );
    }
}
