//! The deterministic automata of a pattern and its parts, built by
//! `regex-automata` from expressions of `regex-syntax` made straight from
//! the parsed pattern, and walked a byte at a time without memory, each
//! walk over a piece of a string given the bytes beside the piece.

use regex_automata::dfa::Automaton;
use regex_automata::dfa::StartKind;
use regex_automata::dfa::dense::{self, DFA};
use regex_automata::nfa::thompson::{self, WhichCaptures};
use regex_automata::util::alphabet::Unit;
use regex_automata::util::primitives::StateID;
use regex_automata::util::start;
use regex_automata::{Anchored, MatchKind};
use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, Dot, Hir, Look, Repetition};
use regex_syntax::utf8::Utf8Sequences;

use crate::error::{Refusal, RefusalKind};
use crate::parse::{Constraint, Node};
use core::hint::black_box;

use crate::search::{Budget, CallError};

/// The memory all the automata of one pattern may keep.
pub(crate) const MEMORY: usize = 4 << 20;

/// The memory the determinizations of one pattern's needed automata may
/// use, shared out among them equally and lessened for alphabets of many
/// classes of bytes, which bounds the time of compiling; the third
/// automata of the concatenations may use a third more.
pub(crate) const BUILDING: usize = 16 << 20;

/// The bound within which the nondeterministic automaton of a walk
/// backward, built first without `shrink`, is built again with it.
/// Read backward, a class of Unicode's size makes many states, which
/// `shrink` joins, so that the automaton of one class of letters fits
/// its share of building: its nondeterministic automaton is some 32 to
/// 111 KiB unshrunk. A bounded repetition of such a class is larger,
/// and shrinking a large one costs more than the refusal by its share
/// it mostly ends in, so past the bound it is built as before.
/// `regex-automata` counts the bound while it builds, above what the
/// automaton reports once built: by the classes PostgreSQL gives, 192
/// KiB shrinks those that report up to 147 KiB and leaves unshrunk those
/// from 149 KiB, so `\w{1,4}` is shrunk by a class of words of 763
/// ranges, 143 KiB, and not by one of 808, 149 KiB. Lower, below the
/// slow refusals of `[^[:alpha:]]{1,4}` and its kin, 130 to 140 KiB, it
/// would lose `\w{1,4}`, `[^[:upper:]]{1,6}` and `[^[:punct:]]{1,8}`;
/// higher, to shrink `[^[:lower:]]{1,7}`, 170 KiB, it would shrink
/// `\W{1,5}` and `[^[:alnum:]]{1,5}` too, 168 to 175 KiB, refused slowly
/// once shrunk. No bound parts them.
pub(crate) const SHRINK_WITHIN: usize = 192 << 10;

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
        // The bounds of a word read ASCII's bytes of a word, which the
        // parser takes only where they are the collation's characters of
        // a word.
        Node::Constraint(constraint) => Hir::look(match constraint {
            Constraint::Start => Look::Start,
            Constraint::End => Look::End,
            Constraint::Bound => Look::WordAscii,
            Constraint::NotBound => Look::WordAsciiNegate,
            Constraint::WordStart => Look::WordStartAscii,
            Constraint::WordEnd => Look::WordEndAscii,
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

/// The refusal of an automaton walked by `way` past a bound; in the
/// tests, noted with the bound `why` names.
fn past(_way: Way, _why: impl FnOnce() -> &'static str) -> Refusal {
    #[cfg(test)]
    note(_way, &format!("refused by {}", _why()));
    too_large()
}

#[cfg(test)]
thread_local! {
    /// While the gate of the classes of Unicode collects them, a note of
    /// each automaton its thread builds shrunk and of the bound that
    /// refused one; none collected elsewhere.
    pub(crate) static NOTES: core::cell::RefCell<Option<Vec<String>>> =
        const { core::cell::RefCell::new(None) };
}

#[cfg(test)]
fn note(way: Way, what: &str) {
    NOTES.with_borrow_mut(|notes| {
        if let Some(notes) = notes {
            notes.push(format!("{way:?}: {what}"));
        }
    });
}

/// Whether the nondeterministic automaton of `expression`, walked by
/// `way`, is built shrunk: backward, where built without `shrink` it
/// stays within [`SHRINK_WITHIN`]. `regex-automata` shrinks only an
/// automaton read backward.
pub(crate) fn shrunk(expression: &Hir, way: Way) -> bool {
    way == Way::Backward && nfa(expression, way, false, SHRINK_WITHIN).is_some()
}

/// The nondeterministic automaton of `expression`, walked by `way`,
/// without groups, shrunk where `shrink` says; none past `limit` bytes
/// as `regex-automata` counts them while it builds.
pub(crate) fn nfa(expression: &Hir, way: Way, shrink: bool, limit: usize) -> Option<thompson::NFA> {
    thompson::Compiler::new()
        .configure(
            thompson::Config::new()
                .which_captures(WhichCaptures::None)
                .reverse(way == Way::Backward)
                .shrink(shrink)
                .nfa_size_limit(Some(limit)),
        )
        .build_from_hir(expression)
        .ok()
}

/// How a walker walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Forward, every end of a match told.
    Forward,
    /// Forward, for the last end or whether a match reaches the piece's
    /// end, stopping where every rest matches.
    ToTheEnd,
    /// Backward, every start of a match told.
    Backward,
}

/// An automaton that reports every position where a match from its start
/// ends, forward, or, reversed, every position where a match up to its
/// start begins; it is tied to the position it starts from. In the search
/// of a pattern that holds a constraint, `LOOKS`, a walk over a piece of
/// a string gives the automaton the bytes beside the piece where the
/// walker looks at them, as the string's ends and the bounds of a word of
/// its expression read them; the walks of any other search test nothing,
/// as their walkers look at nothing.
#[derive(Clone, Debug)]
pub(crate) struct Walker {
    dfa: DFA<Vec<u32>>,
    /// Walking to the end, the states from which every rest of valid
    /// UTF-8 matches, a bit each by the state's index; else none.
    settled: Box<[u64]>,
    /// Whether the walker looks behind: its start states after no byte, a
    /// byte of a word and another byte differ, so that a walk of a search
    /// that looks starts in the one of the byte before its piece, forward,
    /// or after it, backward.
    behind: bool,
    /// Whether the walker looks ahead: a walk of a search that looks that
    /// ends inside the string takes its last step on the byte after its
    /// piece, forward, or before it, backward, in place of the end of the
    /// input.
    ahead: bool,
    /// The start states by the index [`start_after`](Walker::start_after)
    /// gives: after no byte, a byte of a word and another byte. The first
    /// is the start state of a walk where the walker does not look behind,
    /// and of every walk of a search that does not look. Three: the
    /// compiler lays them after the automaton, where the walks of a search
    /// that does not look read the first as they read the one start state
    /// of a walker that has no other; an array of four, for an index of
    /// two bits, it lays first, moving every field those walks read.
    starts: [StateID; 3],
}

impl Walker {
    /// The bytes of memory the walker holds beside itself: its automaton
    /// and the bits of its settled states.
    #[cfg(test)]
    pub(crate) fn memory_usage(&self) -> usize {
        self.dfa.memory_usage() + size_of_val(&*self.settled)
    }

    /// Builds the automaton of `expression` within what is left of the
    /// pattern's memory, `budget`, which it then lessens, its
    /// determinization within `building` for an alphabet of up to four
    /// classes of bytes and a share of it for more: each state's set is
    /// walked once a class, so the time grows as the memory times the
    /// classes. The nondeterministic automaton it is built from, which
    /// neither counts, is bounded alone by the pattern's whole memory, and
    /// is shrunk where [`shrunk`] says.
    /// Not `new`, as cargo-mutants mutates no function of that name.
    pub(crate) fn build(
        expression: &Hir,
        way: Way,
        budget: &mut usize,
        building: usize,
    ) -> Result<Walker, Refusal> {
        let shrink = shrunk(expression, way);
        #[cfg(test)]
        if shrink {
            note(way, "shrunk");
        }
        // Not taken from the budget: each may be as large as the pattern's
        // whole memory.
        let nfa = nfa(expression, way, shrink, MEMORY)
            .ok_or_else(|| past(way, || "its nondeterministic automaton"))?;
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
            .map_err(|error| {
                past(way, || {
                    // Only its message tells the share from the memory.
                    if error.to_string().contains("determinization") {
                        "its share of building"
                    } else {
                        "the memory of the automata"
                    }
                })
            })?;
        // The start states after no byte, a byte of a word and another
        // byte: all the assertions of the expressions, the string's ends
        // and the bounds of a word of ASCII, tell apart. `regex-automata`
        // gives equal states one id, so they are one where every match
        // begins with no assertion.
        let start_after = |byte: Option<u8>| {
            dfa.start_state(
                &start::Config::new()
                    .anchored(Anchored::Yes)
                    .look_behind(byte),
            )
            .map_err(|_| past(way, || "its start"))
        };
        let starts = [
            start_after(None)?,
            start_after(Some(b'a'))?,
            start_after(Some(b' '))?,
        ];
        let behind = starts[0] != starts[1] || starts[0] != starts[2];
        // Wider than exact, and safe: an assertion the end of a walk may
        // decide, anywhere in the expression, as `\y` in `ab\yc?`. Read
        // backward, the automaton reverses `Start` into `End`.
        let looks = expression.properties().look_set();
        let ahead = looks.contains_word_ascii()
            || looks.contains(if way == Way::Backward {
                Look::Start
            } else {
                Look::End
            });
        let settled = if way == Way::ToTheEnd {
            settled(&dfa, &starts, ahead)
        } else {
            Box::default()
        };
        // Taken together, so that a walker refused takes nothing.
        *budget = budget
            .checked_sub(dfa.memory_usage() + size_of_val(&*settled))
            .ok_or_else(|| past(way, || "the memory of the automata"))?;
        Ok(Walker {
            dfa,
            settled,
            behind,
            ahead,
            starts,
        })
    }

    /// The index in `starts` of the start state of a walk whose neighbour
    /// on the side it starts from is `byte`, none at that end of the
    /// string, for a walker that looks behind. Out of line, so that in a
    /// search that looks the walk of a walker that does not look behind
    /// pays a load of a field and a branch; an index rather than a state,
    /// which the walk loads itself, so that the state entering its loop
    /// over the bytes is a load, as for that walker.
    #[inline(never)]
    fn start_after(byte: Option<u8>) -> usize {
        match byte {
            None => 0,
            Some(byte) if regex_syntax::is_word_byte(byte) => 1,
            Some(_) => 2,
        }
    }

    /// The state a walk forward from `begin` starts in, in a search that
    /// looks: the start state of the byte before the piece, none at 0,
    /// where the walker looks behind, else its one start state.
    #[inline(always)]
    fn start_forward(&self, hay: &[u8], begin: usize) -> StateID {
        if self.behind {
            self.starts[Walker::start_after(begin.checked_sub(1).map(|at| hay[at])).min(2)]
        } else {
            self.starts[0]
        }
    }

    /// The state a walk back from `end` starts in, in a search that looks:
    /// the start state of the byte after the piece, none at the string's
    /// end, where the walker looks behind, else its one start state.
    #[inline(always)]
    fn start_backward(&self, hay: &[u8], end: usize) -> StateID {
        if self.behind {
            self.starts[Walker::start_after(hay.get(end).copied()).min(2)]
        } else {
            self.starts[0]
        }
    }

    /// The last step of a walk forward from `state` at `end`, in a search
    /// that looks: on the byte after the piece where the walker looks
    /// ahead and the piece ends inside the string, else on the end of the
    /// input.
    #[inline(always)]
    fn end_forward(&self, state: StateID, hay: &[u8], end: usize) -> StateID {
        if self.ahead
            && let Some(&byte) = hay.get(end)
        {
            self.dfa.next_state(state, byte)
        } else {
            self.dfa.next_eoi_state(state)
        }
    }

    /// The last step of a walk back from `state` at `begin`, in a search
    /// that looks: on the byte before the piece where the walker looks
    /// ahead and the piece begins past 0, else on the end of the input.
    #[inline(always)]
    fn end_backward(&self, state: StateID, hay: &[u8], begin: usize) -> StateID {
        if self.ahead
            && let Some(at) = begin.checked_sub(1)
        {
            self.dfa.next_state(state, hay[at])
        } else {
            self.dfa.next_eoi_state(state)
        }
    }

    /// Whether every rest of valid UTF-8 matches from `state`.
    #[inline]
    fn is_settled(&self, state: StateID) -> bool {
        let index = state.as_usize() >> self.dfa.stride2();
        self.settled
            .get(index / 64)
            .is_some_and(|word| word >> (index % 64) & 1 == 1)
    }

    /// Walks forward over `hay[begin..end]`, calling `end_at` with each
    /// position where a match from `begin` ends, in order. A match is
    /// seen a byte late, and the last step, on the byte after the piece or
    /// on the end of the input, shows one that ends there; the bytes
    /// beside the piece are those of `hay` where the search `LOOKS`
    /// ([`walk`](Walker::walk)). The walk is a unit of the call's
    /// `budget`, its steps each byte read and the end of the piece where
    /// the walk reaches it.
    #[inline]
    pub(crate) fn forward<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        budget: &mut impl Budget,
        end_at: impl FnMut(usize),
    ) -> Result<(), CallError> {
        budget.check()?;
        budget.charge(self.walk::<false, LOOKS>(hay, begin, end, end_at) - black_box(begin));
        Ok(())
    }

    /// Walks forward as [`forward`](Walker::forward), but where every rest
    /// of valid UTF-8 matches calls `end_at` with `end` alone and stops:
    /// for the last end, or whether a match reaches the piece's end. Gives
    /// the walk's steps.
    #[inline]
    pub(crate) fn forward_to_end<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        budget: &mut impl Budget,
        end_at: impl FnMut(usize),
    ) -> Result<usize, CallError> {
        budget.check()?;
        let steps = self.walk::<true, LOOKS>(hay, begin, end, end_at) - begin;
        budget.charge(steps);
        Ok(steps)
    }

    /// The walk forward, and where it stopped: one past the last byte it
    /// read, or one past the end of the piece where it reached it, so that
    /// its steps are that place less `begin`. In a search for a pattern
    /// that looks, `LOOKS`, it starts in the start state of the byte
    /// before the piece where the walker looks behind
    /// ([`start_forward`](Walker::start_forward)), and its last step is on
    /// the byte after the piece where the walker looks ahead and the piece
    /// ends inside the string ([`end_forward`](Walker::end_forward)), the
    /// walker's fields tested outside the loop over the bytes; in any
    /// other search it starts in the walker's one start state and its last
    /// step is on the end of the input. The steps of a walk are known only
    /// once it ends, so the call's budget is checked before a walk and
    /// charged after it, never inside its loop. [`forward`](Walker::forward)
    /// subtracts a `begin` the compiler cannot see through (`black_box`):
    /// from a plain one it derives the count of steps and keeps it as a
    /// second index of the loop, an instruction more a byte, where the
    /// place is the loop's own index. The walk to the end keeps its loop
    /// with a plain one, so [`forward_to_end`](Walker::forward_to_end)
    /// subtracts that, sparing the store and the load of `begin` a walk.
    #[inline]
    fn walk<const TO_THE_END: bool, const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        mut end_at: impl FnMut(usize),
    ) -> usize {
        let mut state = if LOOKS {
            self.start_forward(hay, begin)
        } else {
            self.starts[0]
        };
        for (at, &byte) in hay[begin..end].iter().enumerate() {
            let before = state;
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    // A match is seen a byte late, so the state before
                    // is the one the match ends in.
                    if TO_THE_END && self.is_settled(before) {
                        end_at(end);
                        return begin + at + 1;
                    }
                    end_at(begin + at);
                } else if self.dfa.is_dead_state(state) {
                    return begin + at + 1;
                }
            }
        }
        state = if LOOKS {
            self.end_forward(state, hay, end)
        } else {
            self.dfa.next_eoi_state(state)
        };
        if self.dfa.is_match_state(state) {
            end_at(end);
        }
        end + 1
    }

    /// Walks forward as [`forward_to_end`](Walker::forward_to_end),
    /// within `within` steps, which it lessens: false when they run out
    /// before the walk ends, the end of the piece then not fed. Its steps
    /// are those it takes of `within`, charged to the call's `budget`.
    /// Inlined into each caller, as the searches of the first match and of
    /// every match share the walks from the candidates.
    #[inline(always)]
    pub(crate) fn forward_within<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        within: &mut usize,
        budget: &mut impl Budget,
        end_at: impl FnMut(usize),
    ) -> Result<bool, CallError> {
        budget.check()?;
        let (ended, stop) = self.walk_within::<LOOKS>(hay, begin, end, within, end_at);
        budget.charge(stop - begin);
        Ok(ended)
    }

    /// The walk within `within`, whether it ended, and where it stopped,
    /// as for [`walk`](Walker::walk), which gives its automaton the same
    /// bytes beside the piece: its steps, those it took of `within`,
    /// are that place less a plain `begin`, as its loop counts `within`
    /// down already. Inlined, as [`forward_within`](Walker::forward_within)
    /// is.
    #[inline(always)]
    fn walk_within<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        within: &mut usize,
        mut end_at: impl FnMut(usize),
    ) -> (bool, usize) {
        let mut state = if LOOKS {
            self.start_forward(hay, begin)
        } else {
            self.starts[0]
        };
        for (at, &byte) in hay[begin..end].iter().enumerate() {
            if *within == 0 {
                return (false, begin + at);
            }
            *within -= 1;
            let before = state;
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    if self.is_settled(before) {
                        end_at(end);
                        return (true, begin + at + 1);
                    }
                    end_at(begin + at);
                } else if self.dfa.is_dead_state(state) {
                    return (true, begin + at + 1);
                }
            }
        }
        if *within == 0 {
            return (false, end);
        }
        *within -= 1;
        state = if LOOKS {
            self.end_forward(state, hay, end)
        } else {
            self.dfa.next_eoi_state(state)
        };
        if self.dfa.is_match_state(state) {
            end_at(end);
        }
        (true, end + 1)
    }

    /// Walks backward over `hay[begin..end]` from `end`, calling `start_at`
    /// with each position where a match up to `end` begins, from the
    /// largest down, until it returns true; the bytes beside the piece are
    /// those of `hay` where the search `LOOKS`
    /// ([`walk_back`](Walker::walk_back)). The walk is a unit of the
    /// call's `budget`, its steps each byte read and the start of the
    /// piece where the walk reaches it.
    #[inline]
    pub(crate) fn backward<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        budget: &mut impl Budget,
        start_at: impl FnMut(usize) -> bool,
    ) -> Result<(), CallError> {
        budget.check()?;
        let steps = self
            .walk_back::<LOOKS>(hay, begin, end, start_at)
            .map_or(end - begin + 1, |last| black_box(end) - last);
        budget.charge(steps);
        Ok(())
    }

    /// The walk backward, and the last byte it read where it stopped
    /// before the start of the piece, none where it reached it: a place
    /// rather than a count, its steps taken from an `end` the compiler
    /// cannot see through, as for [`walk`](Walker::walk). It gives its
    /// automaton the bytes beside the piece as [`walk`](Walker::walk) does,
    /// mirrored, in a search that looks: it starts in the start state of
    /// the byte after the piece ([`start_backward`](Walker::start_backward)),
    /// and its last step is on the byte before the piece where the walker
    /// looks ahead and the piece begins past 0
    /// ([`end_backward`](Walker::end_backward)).
    #[inline]
    fn walk_back<const LOOKS: bool>(
        &self,
        hay: &[u8],
        begin: usize,
        end: usize,
        mut start_at: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        let mut state = if LOOKS {
            self.start_backward(hay, end)
        } else {
            self.starts[0]
        };
        for (at, &byte) in hay[begin..end].iter().enumerate().rev() {
            state = self.dfa.next_state(state, byte);
            if self.dfa.is_special_state(state) {
                if self.dfa.is_match_state(state) {
                    if start_at(begin + at + 1) {
                        return Some(begin + at);
                    }
                } else if self.dfa.is_dead_state(state) {
                    return Some(begin + at);
                }
            }
        }
        state = if LOOKS {
            self.end_backward(state, hay, begin)
        } else {
            self.dfa.next_eoi_state(state)
        };
        if self.dfa.is_match_state(state) {
            start_at(begin);
        }
        None
    }
}

/// The states of `dfa`, reached from `starts`, from which every rest of
/// valid UTF-8 matches, a bit each by the state's index: the largest set
/// of states whose end of input matches, after which, where the walker
/// looks `ahead`, the first byte of every character ends a match, so that
/// one ends there also at the end of a piece inside the string, and from
/// which every character, read byte by byte, leads to a state of the set
/// again. Without a look ahead the second follows from the first.
fn settled(dfa: &DFA<Vec<u32>>, starts: &[StateID], ahead: bool) -> Box<[u64]> {
    let stride2 = dfa.stride2();
    let index = |state: StateID| state.as_usize() >> stride2;
    let classes = dfa.byte_classes();
    let every: Vec<u8> = classes
        .representatives(..)
        .filter_map(Unit::as_u8)
        .collect();
    // The states reached, as a walk can reach them.
    let mut reached = Vec::new();
    let mut seen = vec![false; starts.iter().map(|&start| index(start)).max().unwrap_or(0) + 1];
    for &start in starts {
        if !seen[index(start)] {
            seen[index(start)] = true;
            reached.push(start);
        }
    }
    let mut next = 0;
    while let Some(&state) = reached.get(next) {
        next += 1;
        for &byte in &every {
            let to = dfa.next_state(state, byte);
            if dfa.is_dead_state(to) {
                continue;
            }
            if seen.len() <= index(to) {
                seen.resize(index(to) + 1, false);
            }
            if !seen[index(to)] {
                seen[index(to)] = true;
                reached.push(to);
            }
        }
    }
    // Each character as its bytes: the classes each byte of each run of
    // sequences of UTF-8 meets.
    let characters: Vec<Vec<Vec<u8>>> = Utf8Sequences::new('\0', char::MAX)
        .map(|sequence| {
            sequence
                .as_slice()
                .iter()
                .map(|range| {
                    classes
                        .representatives(range.start..=range.end)
                        .filter_map(Unit::as_u8)
                        .collect()
                })
                .collect()
        })
        .collect();
    let mut kept = vec![false; seen.len()];
    for &state in &reached {
        kept[index(state)] = dfa.is_match_state(dfa.next_eoi_state(state))
            && (!ahead
                || characters.iter().all(|bytes| {
                    bytes.first().is_none_or(|first| {
                        first
                            .iter()
                            .all(|&byte| dfa.is_match_state(dfa.next_state(state, byte)))
                    })
                }));
    }
    // The states each kept one leads to by a character, or none where a
    // character leads to no match.
    let mut before: Vec<Vec<usize>> = vec![Vec::new(); seen.len()];
    let mut refused = Vec::new();
    // The states a character's bytes reach so far and after the next
    // byte, and the states after whole characters, kept for every state.
    let (mut states, mut moved, mut after) = (Vec::new(), Vec::new(), Vec::new());
    for &state in &reached {
        if !kept[index(state)] {
            continue;
        }
        after.clear();
        let mut alive = true;
        'characters: for bytes in &characters {
            states.clear();
            states.push(state);
            for byte_classes in bytes {
                moved.clear();
                for &from in &states {
                    for &byte in byte_classes {
                        let to = dfa.next_state(from, byte);
                        if dfa.is_dead_state(to) {
                            alive = false;
                            break 'characters;
                        }
                        if !moved.contains(&to) {
                            moved.push(to);
                        }
                    }
                }
                std::mem::swap(&mut states, &mut moved);
            }
            for &to in &states {
                if !after.contains(&index(to)) {
                    after.push(index(to));
                }
            }
        }
        if !alive || after.iter().any(|&to| !kept[to]) {
            refused.push(index(state));
        } else {
            for &to in &after {
                before[to].push(index(state));
            }
        }
    }
    // A state that leads to one refused is refused, down to the largest
    // set.
    while let Some(state) = refused.pop() {
        if !std::mem::replace(&mut kept[state], false) {
            continue;
        }
        refused.extend(before[state].iter().filter(|&&from| kept[from]));
    }
    let mut words = vec![0u64; kept.len().div_ceil(64)];
    for (state, _) in kept.iter().enumerate().filter(|(_, kept)| **kept) {
        words[state / 64] |= 1 << (state % 64);
    }
    words.into_boxed_slice()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;

    /// The states from which every rest matches are found in a small part
    /// of the time of building the automaton, in a build that optimizes,
    /// as the building of `regex-automata` is optimized in every build
    /// and the finding is not: `.*a.{0,11}`, near the bound of memory
    /// with many states that match at the end, and `(?:.{0,250}){2}`, a
    /// long chain of them; none is settled, as a character leads past an
    /// `a` or past the count, and all but the last are refused in turn.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "times a build that optimizes")]
    fn the_settled_states_are_found_in_a_part_of_the_building() {
        for (pattern, memory) in [(".*a.{0,11}", MEMORY / 2), ("(?:.{0,250}){2}", 0)] {
            let expression = hir(&parse(pattern).unwrap().node);
            let mut budget = MEMORY;
            let started = std::time::Instant::now();
            let walker = Walker::build(&expression, Way::Forward, &mut budget, BUILDING).unwrap();
            let building = started.elapsed();
            assert!(MEMORY - budget > memory, "{pattern}");
            let started = std::time::Instant::now();
            let found = settled(&walker.dfa, &walker.starts[..1], false);
            let finding = started.elapsed();
            assert!(found.iter().all(|word| *word == 0), "{pattern}");
            assert!(
                finding * 4 < building,
                "{pattern}: {finding:?} against {building:?}"
            );
        }
    }

    /// A walker whose automaton fits the budget but whose bits do not is
    /// refused and takes nothing of it.
    #[test]
    fn a_walker_refused_takes_no_memory() {
        let expression = hir(&parse("/.*").unwrap().node);
        let mut budget = MEMORY;
        Walker::build(&expression, Way::Forward, &mut budget, BUILDING).unwrap();
        let automaton = MEMORY - budget;
        let mut budget = automaton;
        assert!(Walker::build(&expression, Way::ToTheEnd, &mut budget, BUILDING).is_err());
        assert_eq!(budget, automaton);
        let mut budget = automaton + size_of::<u64>();
        let walker = Walker::build(&expression, Way::ToTheEnd, &mut budget, BUILDING).unwrap();
        assert_eq!(budget, 0);
        assert!(walker.settled.iter().any(|word| *word != 0));
    }

    /// The expression of a pattern the crate parses, to stand beside the
    /// assertions of regex-syntax built by hand.
    fn parsed(pattern: &str) -> Hir {
        hir(&parse(pattern).unwrap().node)
    }

    /// A budget no walk spends.
    fn unbounded() -> u64 {
        u64::MAX
    }

    fn built(parts: &[Hir], way: Way) -> Walker {
        let mut budget = MEMORY;
        Walker::build(&Hir::concat(parts.to_vec()), way, &mut budget, BUILDING).unwrap()
    }

    /// Every end of a match from `begin` over `hay[begin..end]` by the
    /// walker of `parts` forward, after the last of which the walks to the
    /// end, of the whole piece and within a count, find the same last end.
    fn ends(parts: &[Hir], hay: &str, begin: usize, end: usize) -> Vec<usize> {
        let hay = hay.as_bytes();
        let mut every = Vec::new();
        built(parts, Way::Forward)
            .forward::<true>(hay, begin, end, &mut unbounded(), |at| every.push(at))
            .unwrap();
        let to_the_end = built(parts, Way::ToTheEnd);
        let (mut last, mut within) = (None, None);
        to_the_end
            .forward_to_end::<true>(hay, begin, end, &mut unbounded(), |at| last = Some(at))
            .unwrap();
        let ended = to_the_end
            .forward_within::<true>(
                hay,
                begin,
                end,
                &mut { usize::MAX },
                &mut unbounded(),
                |at| {
                    within = Some(at);
                },
            )
            .unwrap();
        assert!(ended);
        assert_eq!((last, within), (every.last().copied(), last));
        every
    }

    /// Every start of a match up to `end` over `hay[begin..end]` by the
    /// walker of `parts` backward, from the largest down.
    fn starts(parts: &[Hir], hay: &str, begin: usize, end: usize) -> Vec<usize> {
        let mut every = Vec::new();
        built(parts, Way::Backward)
            .backward::<true>(hay.as_bytes(), begin, end, &mut unbounded(), |at| {
                every.push(at);
                false
            })
            .unwrap();
        every
    }

    /// A walk over a piece inside a string sees the bytes beside the
    /// piece, forward and back: the string's start from a place past 0 and
    /// its end before its last byte hold nowhere, and a bound of a word
    /// reads the byte before the piece and the byte after it, none at the
    /// string's ends.
    #[test]
    fn the_walks_see_the_bytes_beside_their_piece() {
        let (start, end) = (Hir::look(Look::Start), Hir::look(Look::End));
        let (bound, a, b) = (Hir::look(Look::WordAscii), parsed("a"), parsed("b"));
        let start_a = [start, a.clone()];
        let a_end = [a.clone(), end];
        let bound_b = [bound.clone(), b];
        let a_bound = [a, bound];
        for (parts, hay, begin, end, forward, backward) in [
            (&start_a, "aa", 0, 1, vec![1], vec![0]),
            (&start_a, "aa", 1, 2, vec![], vec![]),
            (&a_end, "aa", 0, 1, vec![], vec![]),
            (&a_end, "aa", 1, 2, vec![2], vec![1]),
            (&bound_b, "b", 0, 1, vec![1], vec![0]),
            (&bound_b, "ab", 1, 2, vec![], vec![]),
            (&bound_b, " b", 1, 2, vec![2], vec![1]),
            (&bound_b, "_b", 1, 2, vec![], vec![]),
            (&a_bound, "a", 0, 1, vec![1], vec![0]),
            (&a_bound, "ab", 0, 1, vec![], vec![]),
            (&a_bound, "a b", 0, 1, vec![1], vec![0]),
            (&a_bound, "a9", 0, 1, vec![], vec![]),
        ] {
            let piece = format!("{hay:?} {begin}..{end}");
            assert_eq!(ends(parts, hay, begin, end), forward, "{piece}");
            assert_eq!(starts(parts, hay, begin, end), backward, "{piece}");
        }
    }

    /// A constraint beside a part that may be empty is still decided by
    /// the byte beside the piece, so the walker looks there: `ab\yc?` over
    /// the piece `0..2` ends no match at 2 where `x` follows, as `bx` is
    /// no bound, and ends one where a space follows, where a walker that
    /// looks at nothing, fed the end of the input, would end one in both;
    /// and `x*^a` back over the piece `1..2` of `ba` finds no start at 1,
    /// as the string's start lies before the `b`, and over `xa` none at
    /// all, as the start lies before the `x` too.
    #[test]
    fn a_constraint_beside_a_part_that_may_be_empty() {
        let bound = [parsed("ab"), Hir::look(Look::WordAscii), parsed("c?")];
        assert!(built(&bound, Way::Forward).ahead);
        assert_eq!(ends(&bound, "abx", 0, 2), Vec::<usize>::new());
        assert_eq!(ends(&bound, "ab x", 0, 2), vec![2]);
        assert_eq!(ends(&bound, "abc", 0, 3), Vec::<usize>::new());
        let start = [parsed("x*"), Hir::look(Look::Start), parsed("a")];
        assert!(built(&start, Way::Backward).ahead);
        assert_eq!(starts(&start, "ba", 1, 2), Vec::<usize>::new());
        assert_eq!(starts(&start, "xa", 1, 2), Vec::<usize>::new());
        assert_eq!(starts(&start, "a", 0, 1), vec![0]);
        assert_eq!(starts(&start, "xa", 0, 2), Vec::<usize>::new());
    }

    /// A state of a walker that looks ahead is settled only where a match
    /// ends there whatever character follows. `a.*$` has none, where `a.*`
    /// has some. `a.*(?:\y|[^a-z])` matches at the end of the input after
    /// every rest, but over the piece `0..3` of `a bc` its matches end at 1
    /// and 2, and none at 3, as `bc` is no bound and `b` is a letter; a
    /// state settled by the end of the input alone would stop the walk at
    /// the space with an end at 3. `ab\y.*` settles once the bound is
    /// read: over the piece `0..5` of `ab cde` the walk ends a match at 2,
    /// then stops at the `c` with the end of the piece, in 4 steps.
    #[test]
    fn the_settled_states_of_a_walker_that_looks_ahead() {
        let settles = |walker: &Walker| walker.settled.iter().any(|word| *word != 0);
        let a_any = parsed("a.*");
        assert!(settles(&built(std::slice::from_ref(&a_any), Way::ToTheEnd)));
        let walker = built(&[a_any.clone(), Hir::look(Look::End)], Way::ToTheEnd);
        assert!(walker.ahead && !settles(&walker));
        let either = Hir::alternation(vec![Hir::look(Look::WordAscii), parsed("[^a-z]")]);
        let walker = built(&[a_any, either], Way::ToTheEnd);
        assert!(walker.ahead && !settles(&walker));
        let mut every = Vec::new();
        let steps = walker
            .forward_to_end::<true>(b"a bc", 0, 3, &mut unbounded(), |at| every.push(at))
            .unwrap();
        assert_eq!((every, steps), (vec![1, 2], 4));
        let bound_then_any = [parsed("ab"), Hir::look(Look::WordAscii), parsed(".*")];
        let walker = built(&bound_then_any, Way::ToTheEnd);
        assert!(walker.ahead && settles(&walker));
        let mut every = Vec::new();
        let steps = walker
            .forward_to_end::<true>(b"ab cde", 0, 5, &mut unbounded(), |at| every.push(at))
            .unwrap();
        assert_eq!((every, steps), (vec![2, 5], 4));
    }

    /// A walker of an expression with no assertion keeps one start state
    /// and the end of the input, every way; so does one of `photo\y`
    /// forward, whose matches begin with no assertion, though it looks
    /// ahead; backward its bound comes first, and it looks both ways.
    #[test]
    fn a_walker_that_looks_at_nothing_keeps_one_start() {
        let one = |walker: &Walker| {
            walker.starts.iter().all(|&start| start == walker.starts[0]) && !walker.behind
        };
        for way in [Way::Forward, Way::ToTheEnd, Way::Backward] {
            let walker = built(&[parsed("[ab]x*")], way);
            assert!(one(&walker) && !walker.ahead, "{way:?}");
        }
        let photo = [parsed("photo"), Hir::look(Look::WordAscii)];
        for way in [Way::Forward, Way::ToTheEnd] {
            let walker = built(&photo, way);
            assert!(one(&walker) && walker.ahead, "{way:?}");
        }
        let walker = built(&photo, Way::Backward);
        assert!(walker.behind && walker.ahead);
    }
}
