//! The deterministic automata of a pattern and its parts, built by
//! `regex-automata` from expressions of `regex-syntax` made straight from
//! the parsed pattern, and walked a byte at a time without memory.

use regex_automata::dfa::Automaton;
use regex_automata::dfa::StartKind;
use regex_automata::dfa::dense::{self, DFA};
use regex_automata::nfa::thompson::{self, WhichCaptures};
use regex_automata::util::primitives::StateID;
use regex_automata::util::start;
use regex_automata::{Anchored, MatchKind};
use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, Dot, Hir, Repetition};

use crate::error::{Refusal, RefusalKind};
use crate::parse::Node;

/// The memory all the automata of one pattern may keep.
pub(crate) const MEMORY: usize = 4 << 20;

/// The memory the determinizations of one pattern's needed automata may
/// use, shared out among them equally and lessened for alphabets of many
/// classes of bytes, which bounds the time of compiling; the third
/// automata of the concatenations may use a third more.
pub(crate) const BUILDING: usize = 16 << 20;

/// The expression of a parsed part: its language, without groups, which
/// the tree holds.
pub(crate) fn hir(node: &Node) -> Hir {
    match node {
        Node::Char(c) => Hir::literal(c.encode_utf8(&mut [0; 4]).as_bytes()),
        // Any character, a newline among them, as PostgreSQL matches it
        // without flags.
        Node::Any => Hir::dot(Dot::AnyChar),
        Node::Class { ranges, negated } => {
            let mut class = ClassUnicode::new(
                ranges
                    .iter()
                    .map(|&(low, high)| ClassUnicodeRange::new(low, high)),
            );
            if *negated {
                // Every other character, a newline among them.
                class.negate();
            }
            Hir::class(Class::Unicode(class))
        }
        Node::Concat(parts) => Hir::concat(parts.iter().map(hir).collect()),
        Node::Alt(branches) => Hir::alternation(branches.iter().map(hir).collect()),
        Node::Group { node, .. } => hir(node),
        Node::Repeat { node, min, max } => Hir::repetition(Repetition {
            min: *min,
            max: *max,
            greedy: true,
            sub: Box::new(hir(node)),
        }),
    }
}

/// Any bytes, the tail after the pattern where a match may end anywhere.
/// Bytes rather than characters, so that the tail adds no classes of bytes
/// to the automaton: the pattern matches whole characters, so over UTF-8
/// a match it begins starts at a boundary of characters, and an empty one
/// it begins inside a character begins at 0 too, which is further left.
pub(crate) fn any_bytes() -> Hir {
    Hir::repetition(Repetition {
        min: 0,
        max: None,
        greedy: true,
        sub: Box::new(Hir::dot(Dot::AnyByte)),
    })
}

fn too_large() -> Refusal {
    Refusal::new(
        RefusalKind::Limit,
        0,
        "automata past 4 MiB or their building past 16 MiB",
    )
}

/// An automaton that reports every position where a match from its start
/// ends, forward, or, reversed, every position where a match up to its
/// start begins; it is tied to the position it starts from.
#[derive(Clone, Debug)]
pub(crate) struct Walker {
    dfa: DFA<Vec<u32>>,
    start: StateID,
}

impl Walker {
    /// Builds the automaton of `expression` within what is left of the
    /// pattern's memory, `budget`, which it then lessens, its
    /// determinization within `building` for an alphabet of up to four
    /// classes of bytes and a share of it for more: each state's set is
    /// walked once a class, so the time grows as the memory times the
    /// classes. Not `new`, as cargo-mutants mutates no function of that
    /// name.
    pub(crate) fn build(
        expression: &Hir,
        reverse: bool,
        budget: &mut usize,
        building: usize,
    ) -> Result<Walker, Refusal> {
        let nfa = thompson::Compiler::new()
            .configure(
                thompson::Config::new()
                    .which_captures(WhichCaptures::None)
                    .reverse(reverse)
                    .nfa_size_limit(Some(MEMORY)),
            )
            .build_from_hir(expression)
            .map_err(|_| too_large())?;
        let dfa = dense::Builder::new()
            .configure(
                dense::Config::new()
                    .match_kind(MatchKind::All)
                    .start_kind(StartKind::Anchored)
                    .accelerate(false)
                    .minimize(false)
                    .dfa_size_limit(Some(*budget))
                    .determinize_size_limit(Some(
                        building / nfa.byte_classes().alphabet_len().div_ceil(4).max(1),
                    )),
            )
            .build_from_nfa(&nfa)
            .map_err(|_| too_large())?;
        *budget = budget
            .checked_sub(dfa.memory_usage())
            .ok_or_else(too_large)?;
        // The expressions look at no neighbour, so one start state serves
        // every position.
        let start = dfa
            .start_state(&start::Config::new().anchored(Anchored::Yes))
            .map_err(|_| too_large())?;
        Ok(Walker { dfa, start })
    }

    /// Walks forward over `hay[begin..end]`, calling `end_at` with each
    /// position where a match from `begin` ends, in order. A match is
    /// seen a byte late, and the end of the piece shows one that ends
    /// there.
    #[inline]
    pub(crate) fn forward(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        mut end_at: impl FnMut(usize),
    ) {
        let mut state = self.start;
        for (at, &byte) in hay[begin..end].iter().enumerate() {
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    end_at(begin + at);
                } else if self.dfa.is_dead_state(state) {
                    #[cfg(any(test, feature = "model"))]
                    crate::count::add(at + 1, 0);
                    return;
                }
            }
        }
        #[cfg(any(test, feature = "model"))]
        crate::count::add(end - begin + 1, 0);
        state = self.dfa.next_eoi_state(state);
        if self.dfa.is_match_state(state) {
            end_at(end);
        }
    }

    /// Walks forward as [`forward`](Walker::forward), within `budget`
    /// steps, which it lessens: false when the budget runs out before the
    /// walk ends, the end of the piece then not fed.
    #[inline]
    pub(crate) fn forward_within(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        budget: &mut usize,
        mut end_at: impl FnMut(usize),
    ) -> bool {
        let mut state = self.start;
        for (at, &byte) in hay[begin..end].iter().enumerate() {
            if *budget == 0 {
                #[cfg(any(test, feature = "model"))]
                crate::count::add(at, 0);
                return false;
            }
            *budget -= 1;
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    end_at(begin + at);
                } else if self.dfa.is_dead_state(state) {
                    #[cfg(any(test, feature = "model"))]
                    crate::count::add(at + 1, 0);
                    return true;
                }
            }
        }
        if *budget == 0 {
            #[cfg(any(test, feature = "model"))]
            crate::count::add(end - begin, 0);
            return false;
        }
        *budget -= 1;
        #[cfg(any(test, feature = "model"))]
        crate::count::add(end - begin + 1, 0);
        state = self.dfa.next_eoi_state(state);
        if self.dfa.is_match_state(state) {
            end_at(end);
        }
        true
    }

    /// Walks backward over `hay[begin..end]` from `end`, calling `start_at`
    /// with each position where a match up to `end` begins, from the
    /// largest down, until it returns true.
    #[inline]
    pub(crate) fn backward(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        mut start_at: impl FnMut(usize) -> bool,
    ) {
        let mut state = self.start;
        for (at, &byte) in hay[begin..end].iter().enumerate().rev() {
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    if start_at(begin + at + 1) {
                        // The bytes from the last read to the end.
                        #[cfg(any(test, feature = "model"))]
                        crate::count::add(end - (begin + at), 0);
                        return;
                    }
                } else if self.dfa.is_dead_state(state) {
                    #[cfg(any(test, feature = "model"))]
                    crate::count::add(end - (begin + at), 0);
                    return;
                }
            }
        }
        #[cfg(any(test, feature = "model"))]
        crate::count::add(end - begin + 1, 0);
        state = self.dfa.next_eoi_state(state);
        if self.dfa.is_match_state(state) {
            start_at(begin);
        }
    }
}
