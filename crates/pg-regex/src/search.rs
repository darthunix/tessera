//! The match of a compiled pattern and its division among the groups, by
//! PostgreSQL's rule, over the automata of the pattern and of the sides of
//! each concatenation of its tree.

use core::fmt;
use core::ops::Range;

use regex_automata::Span;
use regex_automata::util::prefilter::Prefilter;
use regex_syntax::hir::Hir;

use crate::automata::{BUILDING, MEMORY, Walker, Way, any_bytes, hir};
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
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CallError::ScratchTooSmall => "a scratch area too small for the longest string",
            CallError::TooFewSlots => "fewer slots of answers or of ends than strings",
            CallError::BufferTooSmall => "a buffer shorter than the replaced strings",
            CallError::BudgetSpent => "the call's budget of steps ran out",
        })
    }
}

impl std::error::Error for CallError {}

/// Fails with [`CallError::BudgetSpent`] where nothing is left of the
/// call's budget, so that a unit of work starts only while some is left.
#[inline(always)]
pub(crate) fn check(budget: &u64) -> Result<(), CallError> {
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
    crate::count::add(steps, 0);
}

/// Charges a unit's `words` of the scratch area to the call's budget, a
/// step each, and in the tests to their count of words.
#[inline(always)]
fn charge_words(budget: &mut u64, words: usize) {
    *budget = budget.saturating_sub(words as u64);
    #[cfg(any(test, feature = "model"))]
    crate::count::add(0, words);
}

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
        /// The right side, from a candidate, where the memory the other
        /// automata left allowed it.
        right_forward: Option<Walker>,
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
            left_forward: Walker::build(&tree_hir(left), Way::Forward, budget, building)?,
            right_backward: Walker::build(&tree_hir(right), Way::Backward, budget, building)?,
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
            *right_forward =
                Walker::build(&tree_hir(right_tree), Way::ToTheEnd, budget, building).ok();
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
    /// The memory the building charged to the pattern's: the automata,
    /// the bits of their settled states and the searches of the literals.
    charged: usize,
}

impl Node {
    /// The bytes of the boxes of the node's children; their automata are
    /// counted in what the building charged.
    fn boxes(&self) -> usize {
        match self {
            Node::Plain => 0,
            Node::Capture(_, node) => size_of::<Node>() + node.boxes(),
            Node::Concat { left, right, .. } => {
                2 * size_of::<Node>() + left.boxes() + right.boxes()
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
            charged: MEMORY - budget,
        })
    }

    /// The automata built, and the concatenations of the tree.
    #[cfg(any(test, feature = "model"))]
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
        self
    }

    /// The walks over a string at most, a scan of the literals counted as
    /// one, and the passes over a string's words, two a concatenation:
    /// the clearing of its piece's and the look down them for candidates.
    #[cfg(any(test, feature = "model"))]
    pub(crate) fn walks(&self) -> (u64, u64) {
        let (automata, concats) = self.built();
        // The check of the held literal, and the check at the start or
        // the search of the candidates with their walks, within a budget
        // of one walk.
        let scans = u64::from(self.held.is_some())
            + u64::from(self.starts.is_some() || !self.prefix.is_empty());
        (automata + scans, 2 * concats)
    }

    /// The match's start, and its end where the walk that found the start
    /// gave it; none without a match.
    fn start(
        &self,
        hay: &[u8],
        budget: &mut u64,
    ) -> Result<Option<(usize, Option<usize>)>, CallError> {
        let length = hay.len();
        if self.start {
            return Ok(Some((0, None)));
        }
        // No match starts before `from`: the candidates before it found
        // none, and a match begins with a literal.
        let mut from = 0;
        if let (false, Some(starts), Some(whole)) = (self.end, &self.starts, &self.whole) {
            // The candidates, from the left, and their walks, within one
            // walk of the string in steps.
            let mut within = length + 1;
            loop {
                let limit = length.min(from + within);
                // A scan of no bytes does no step and is no unit.
                if from < limit {
                    check(budget)?;
                }
                let Some(span) = starts.find(hay, Span::from(from..limit)) else {
                    charge(budget, limit - from);
                    if limit == length {
                        // No literal a match begins with: no match.
                        return Ok(None);
                    }
                    break;
                };
                // A literal that begins before the candidate and runs past
                // the budget's end was not seen: a candidate after it is
                // the leftmost only where no literal can run past.
                if limit < length && span.start + starts.max_needle_len() > limit {
                    charge(budget, limit - from);
                    break;
                }
                charge(budget, span.start - from);
                within -= span.start - from;
                let mut last = None;
                let ended =
                    whole.forward_within(hay, span.start, length, &mut within, budget, |end| {
                        last = Some(end);
                    })?;
                match (ended, last) {
                    (true, Some(end)) => return Ok(Some((span.start, Some(end)))),
                    // The leftmost start, as no candidate before it
                    // matched; its end from the walk forward.
                    (false, Some(_)) => return Ok(Some((span.start, None))),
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
        let Some(leftmost) = &self.leftmost else {
            return Ok(None);
        };
        let mut first = None;
        leftmost.backward(hay, from, length, budget, |start| {
            first = Some(start);
            false
        })?;
        Ok(first.map(|start| (start, None)))
    }

    /// Writes the answer for one string into `answer`, `bits` holding a
    /// bit for each of its positions, within `budget`; whether the check of
    /// the literal every match holds, made when `held`, refused the string,
    /// or none when the check was not made: when not `held`, or when the
    /// comparison at the start, made only before it, refused the string.
    /// [`CallError::BudgetSpent`] when the budget runs out first, the
    /// answer then of no meaning.
    pub(crate) fn find(
        &self,
        hay: &[u8],
        bits: &mut [u64],
        held: bool,
        answer: &mut Captures,
        budget: &mut u64,
    ) -> Result<Option<bool>, CallError> {
        let length = hay.len();
        // Without the check that follows it, the comparison spares
        // nothing.
        if held && !self.prefix.is_empty() {
            check(budget)?;
            let begins = hay.starts_with(&self.prefix);
            charge(budget, self.prefix.len().min(length) + 1);
            if !begins {
                *answer = Captures::default();
                return Ok(None);
            }
        }
        let checked = if let (true, Some(literal)) = (held, &self.held) {
            check(budget)?;
            let found = literal.find(hay, Span::from(0..length));
            charge(budget, found.map_or(length, |span| span.start) + 1);
            if found.is_none() {
                *answer = Captures::default();
                return Ok(Some(true));
            }
            Some(false)
        } else {
            None
        };
        self.answer(hay, bits, answer, budget)?;
        Ok(checked)
    }

    /// Writes the answer for one string once its literals are found.
    #[inline]
    fn answer(
        &self,
        hay: &[u8],
        bits: &mut [u64],
        answer: &mut Captures,
        budget: &mut u64,
    ) -> Result<(), CallError> {
        *answer = Captures::default();
        let length = hay.len();
        let Some((start, known)) = self.start(hay, budget)? else {
            return Ok(());
        };
        let end = match (known, &self.whole, self.end) {
            (Some(end), ..) => end,
            // Tied to the end, the start found backward from it or the
            // division to check the match.
            (None, None, _) => length,
            (None, Some(whole), true) => {
                let mut matched = false;
                whole.forward_to_end(hay, 0, length, budget, |end| matched |= end == length)?;
                if !matched {
                    return Ok(());
                }
                length
            }
            (None, Some(whole), false) => {
                let mut last = None;
                whole.forward_to_end(hay, start, length, budget, |end| last = Some(end))?;
                let Some(end) = last else {
                    return Ok(());
                };
                end
            }
        };
        answer.len = self.reported;
        answer.set(0, start, end);
        if !divide(&self.root, hay, start, end, bits, answer, budget)? {
            *answer = Captures::default();
        }
        Ok(())
    }
}

/// Divides the piece from `begin` to `end`, which `node` matches unless it
/// is the root with both anchors, and records each group's piece; false
/// when a concatenation finds no place, so that the piece does not match.
/// Each concatenation's clearing of its words, its walks and its looks
/// down the words are units of the call's `budget`.
fn divide(
    node: &Node,
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    captures: &mut Captures,
    budget: &mut u64,
) -> Result<bool, CallError> {
    match node {
        Node::Plain => Ok(true),
        Node::Capture(group, inner) => {
            captures.set(*group, begin, end);
            divide(inner, hay, begin, end, bits, captures, budget)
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
            check(budget)?;
            words.fill(0);
            charge_words(budget, words.len());
            let sides = (left_forward, right_backward);
            let place = match right_forward {
                Some(right_forward) => {
                    in_order(sides, right_forward, hay, begin, end, bits, budget)?
                }
                None => by_two_walks(sides, hay, begin, end, bits, budget)?,
            };
            let Some(middle) = place else {
                return Ok(false);
            };
            Ok(divide(left, hay, begin, middle, bits, captures, budget)?
                && divide(right, hay, middle, end, bits, captures, budget)?)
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
fn in_order(
    (left_forward, right_backward): (&Walker, &Walker),
    right_forward: &Walker,
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    budget: &mut u64,
) -> Result<Option<usize>, CallError> {
    let mut last = None;
    left_forward.forward(hay, begin, end, budget, |middle| {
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
        let walked = right_forward.forward_within(hay, middle, end, &mut within, budget, |at| {
            matched |= at == end;
        })?;
        if !walked {
            let mut found = None;
            right_backward.backward(hay, begin, end, budget, |at| {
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
fn by_two_walks(
    (left_forward, right_backward): (&Walker, &Walker),
    hay: &[u8],
    begin: usize,
    end: usize,
    bits: &mut [u64],
    budget: &mut u64,
) -> Result<Option<usize>, CallError> {
    right_backward.backward(hay, begin, end, budget, |middle| {
        bits[middle / 64] |= 1 << (middle % 64);
        false
    })?;
    let mut chosen = None;
    left_forward.forward(hay, begin, end, budget, |middle| {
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
    budget: &mut u64,
) -> Result<Option<usize>, CallError> {
    let mut word = at / 64;
    let mut set = bits[word] & ((1 << (at % 64)) - 1);
    if set == 0 && word != first {
        check(budget)?;
        let top = word;
        while set == 0 && word != first {
            word -= 1;
            set = bits[word];
        }
        charge_words(budget, top - word);
    }
    if set == 0 {
        return Ok(None);
    }
    Ok(Some(word * 64 + 63 - set.leading_zeros() as usize))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;
    use crate::tree::tree;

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
                        + right_forward.as_ref().map_or(0, Walker::memory_usage)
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
        // A concatenation of two groups: its two boxes and one a group.
        let parsed = parse("^(a)(b)$").unwrap();
        let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
        assert_eq!(engine.root.boxes(), 4 * size_of::<Node>());
        // Groups over concatenations: the two concatenations' four boxes
        // and a box for each of the two groups.
        let parsed = parse("^a(b(c))$").unwrap();
        let engine = Engine::build(&parsed, &tree(&parsed.node)).unwrap();
        assert_eq!(engine.root.boxes(), 6 * size_of::<Node>());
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
            assert!(answers[1].matched(), "{pattern:?}");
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
}
