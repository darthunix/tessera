// The crate's page is its README.
#![doc = include_str!("../README.md")]
// The crate takes its memory as safe slices and vectors, so the compiler
// alone keeps it sound.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod automata;
#[cfg(any(test, feature = "model"))]
#[doc(hidden)]
pub mod count;
mod error;
mod literals;
#[cfg(any(test, feature = "model"))]
#[doc(hidden)]
pub mod model;
mod parse;
mod replace;
mod search;
mod tree;

#[cfg(test)]
#[path = "../tests/support/corpus.rs"]
mod corpus_reader;

pub use error::{Refusal, RefusalKind};
pub use replace::Replacement;
pub use search::{CallError, Captures};

use parse::Parsed;
use search::Engine;

/// A compiled pattern of PostgreSQL's advanced regular expressions: read
/// as `regexp_replace` without flags reads it, by [`new`](Regex::new), or
/// without its groups, as `~` reads it, by
/// [`new_without_groups`](Regex::new_without_groups).
///
/// A compiled pattern is read-only: it serves any number of calls, from
/// several threads at once, and a call takes no memory (see
/// [`find_batch`](Regex::find_batch)).
#[derive(Clone, Debug)]
pub struct Regex {
    parsed: Parsed,
    engine: Engine,
}

#[cfg(test)]
impl Regex {
    /// The pattern compiled without the right sides forward.
    pub(crate) fn without_forwards(self) -> Regex {
        Regex {
            parsed: self.parsed,
            engine: self.engine.without_forwards(),
        }
    }
}

impl Regex {
    /// Compiles `pattern`, or refuses it.
    ///
    /// # The forms taken
    ///
    /// A pattern is compiled only when the whole of it, which is not
    /// empty, is made of these forms:
    ///
    /// - a character other than `\ ^ $ . [ ] ( ) | * + ? { }`, standing
    ///   for itself;
    /// - `\` followed by an ASCII character that is neither a letter nor
    ///   a digit, standing for that character, and `\n`, `\r`, `\t`,
    ///   standing for a newline, a carriage return and a tab;
    /// - `.`, any character, a newline among them;
    /// - a bracket expression `[...]`, any one of its members, or with `^`
    ///   first, `[^...]`, any character that is none of them, a newline
    ///   among them; a member is a character other than `\` and `[`, or a
    ///   range `x-y` of two ASCII letters of one case or two digits, `x`
    ///   not after `y`; a `]` first, or first after `^`, is a member, and a
    ///   `-` is a member when it is first, first after `^`, or last;
    /// - a quantifier after a character, a `.`, a bracket expression or a
    ///   group with no group that captures inside it: `?`, `*`, `+`,
    ///   `{m}`, `{m,}` or `{m,n}`, its numbers written in decimal digits
    ///   without a leading zero but for 0 itself, `m` not above `n` and
    ///   neither above 255, never followed by `?` or another quantifier;
    /// - a group that captures, `(...)`, or does not, `(?:...)`, around a
    ///   pattern of these forms that is not empty; a group that captures
    ///   is never quantified;
    /// - `|` between patterns of these forms that are not empty, where no
    ///   group that captures lies in any of its branches;
    /// - `^` as the first character of the whole pattern, a `$` that is
    ///   not part of an escape as its last, or both, which tie the match
    ///   to the start and the end of the string, around a pattern of these
    ///   forms that is not empty and has no `|` outside a group.
    ///
    /// Groups that capture are numbered from 1 in the order of their `(`.
    ///
    /// # Limits
    ///
    /// A pattern of the forms is refused, as [`RefusalKind::Limit`], past
    /// these limits:
    ///
    /// - more than 1 000 characters;
    /// - parentheses of either kind nested more than 16 deep;
    /// - more than 32 groups that capture;
    /// - a size above 10 000, where a character, a `.` and a bracket
    ///   expression are of size one, a group, a concatenation and a `|`
    ///   of the sum of their parts, and a quantified part of its size
    ///   times its upper count, or times one more than its lower count
    ///   when it has no upper count;
    /// - automata past 4 MiB of memory, all of the pattern's together:
    ///   the automaton of the whole pattern, with a bit for each of its
    ///   states that tells whether every rest matches from it, one to
    ///   find the leftmost start, and two for each concatenation of
    ///   PostgreSQL's tree of it, as the pattern's anchors need them;
    /// - the nondeterministic automaton one of them is built from, a list
    ///   of states with several moves for a byte, past 4 MiB alone: so
    ///   `(?:.{100}){100}$` is refused, as the nondeterministic automaton
    ///   of the walk backward that finds its start is past 4 MiB;
    /// - a building of one of the automata past its share of 16 MiB: the
    ///   16 MiB are shared out among the automata equally, and an automaton
    ///   whose alphabet has more than four classes of bytes, characters its
    ///   expression never tells apart, gets a share divided by a quarter of
    ///   their number, as its building takes time with the classes. This
    ///   bounds the time of compiling to about a tenth of a second. A
    ///   pattern whose automata are small may need much memory to build
    ///   them: unanchored, `(?:a{100}){100}` is refused, as the automaton
    ///   that finds its leftmost start keeps, while it is built, sets of
    ///   states that grow as the square of the count, and
    ///   `^(?:a{100}){100}` is taken; a pattern of many groups has many
    ///   automata, each with a small share, so 25 groups of `(.+)` joined
    ///   by `/` are refused, and 24 taken. Each concatenation also gets,
    ///   where it fits in what the others left and within the share it
    ///   would have among them all, a third automaton that spares walks,
    ///   and goes without it where it does not, as the root of
    ///   `^x(.*)(y[a-z]{30})$`, whose right side forward keeps where each
    ///   `y` of the last 31 bytes was; so the memory their buildings may
    ///   use grows by a third at most, to some 21 MiB in all, and the third
    ///   automata refuse no pattern.
    ///
    /// The memory is counted as `regex-automata` counts it, closely but
    /// not to the byte.
    ///
    /// Beside the automata, a compiled pattern keeps the searches of its
    /// literals, which a call makes before any automaton: of the literals
    /// a match begins with, up to 64 of up to 16 bytes, and of a literal
    /// every match holds. Their memory comes from what the automata left
    /// of the 4 MiB; a search past it is given up, never the pattern.
    ///
    /// # Errors
    ///
    /// A [`Refusal`]: [`RefusalKind::Form`] for a pattern with a form not
    /// taken, PostgreSQL's errors of syntax among them, and
    /// [`RefusalKind::Limit`] for one past a limit. Of several reasons the
    /// refusal gives the first met reading the pattern from its start, the
    /// limits of size and of memory last. Its [`place`](Refusal::place) is
    /// the byte where the reason was met, from 0 to the pattern's length:
    /// where the form not taken was read, such as the quantifier of a group
    /// that captures, the first end of a range the forms leave out, a `-`
    /// that is neither a member nor makes a range, the `(` or `[` of a
    /// group or a bracket expression not closed, or the pattern's length
    /// after an empty last branch; where a limit of a count is passed, the
    /// first character past 1 000, the parenthesis past 16 deep, the group
    /// past 32; and 0 for the limits of size and of memory, which measure
    /// the whole pattern.
    ///
    /// PostgreSQL also rejects some patterns it finds too complex for its
    /// own automata, "regular expression is too complex"; the crate does
    /// not follow that measure, so a caller that must give PostgreSQL's
    /// errors compiles each pattern in PostgreSQL as well.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{Regex, RefusalKind};
    ///
    /// let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
    /// assert_eq!(domain.groups(), 1);
    ///
    /// // PostgreSQL reads this as `^a` or `b`: left to PostgreSQL.
    /// let refusal = Regex::new("^a|b").unwrap_err();
    /// assert_eq!(refusal.kind(), RefusalKind::Form);
    /// assert_eq!(refusal.place(), 2);
    /// # Ok::<(), pg_regex::Refusal>(())
    /// ```
    pub fn new(pattern: &str) -> Result<Regex, Refusal> {
        Regex::compile(parse::parse(pattern)?)
    }

    /// Compiles `pattern` for a test of a match, or refuses it: every
    /// group in it is read as a group that does not capture, as PostgreSQL
    /// compiles a pattern whose caller asks for no group, such as the
    /// pattern of `~`, of `regexp_like`, or of `regexp_instr` with the
    /// subexpression 0.
    ///
    /// # The forms taken
    ///
    /// The forms of [`new`](Regex::new), with every `(` not followed by
    /// `?:` read as `(?:`. So the forms that `new` refuses only for its
    /// groups that capture are taken: a quantified group, as `(www\.)?`,
    /// and a `|` over a group or inside one, as `(a|b)+c` or `(a)|b`. A
    /// back reference, as `(a)\1`, is refused, as by `new`.
    ///
    /// # Limits
    ///
    /// The limits of [`new`](Regex::new) but that of the groups: of its
    /// characters as written, so `(a)` counts three, and of the depth of
    /// its parentheses of either kind; and, on the pattern so read, of its
    /// size and of the memory of its automata and of their building. A
    /// pattern without groups has no concatenation of PostgreSQL's tree,
    /// so it needs two automata at most: the one of the whole pattern, and
    /// the one that finds the leftmost start. So a pattern that `new`
    /// refuses for their memory may be taken, as 25 groups of `(.+)`
    /// joined by `/`. The reverse is rare, near the bound of memory: with
    /// both anchors, `new` may check a match by the sides of its tree's
    /// first concatenation, where this way needs the automaton of the
    /// whole pattern. So `^(.*)a(?:a|b){20}$` is taken by `new`, and
    /// refused here as past a limit, as the automaton of the whole pattern
    /// forward needs some 2^21 states.
    ///
    /// # The value
    ///
    /// An ordinary [`Regex`] with no group: [`groups`](Regex::groups)
    /// gives 0. For each string, [`find_batch`](Regex::find_batch) and
    /// [`find`](Regex::find) give whether it holds a match, and in
    /// [`Captures::get`] of 0 the bounds of the match: the leftmost start
    /// and the longest match there, PostgreSQL's for the pattern compiled
    /// without its groups, on the terms `find_batch` states. `get` of 1
    /// and on gives none. A [`Replacement`] may read these answers as it
    /// reads those of any pattern without groups: `\&` copies the match,
    /// and `\1` to `\9` copy nothing.
    ///
    /// # Errors
    ///
    /// A [`Refusal`], of the kinds and places [`new`](Regex::new) names,
    /// none of them for a group that captures.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{Regex, RefusalKind};
    ///
    /// // A quantified group: refused by `new`, read here as `(?:www\.)?`.
    /// let site = r"^https?://(www\.)?([^/]+)/";
    /// assert!(Regex::new(site).is_err());
    /// let site = Regex::new_without_groups(site)?;
    /// assert_eq!(site.groups(), 0);
    /// let mut scratch = [0; Regex::scratch_words(24)];
    /// let found = site.find(b"http://www.example.com/a", &mut scratch)?;
    /// assert_eq!((found.get(0), found.get(1)), (Some(0..23), None));
    ///
    /// // Back references are PostgreSQL's alone, either way.
    /// let refusal = Regex::new_without_groups(r"(a)\1").unwrap_err();
    /// assert_eq!(refusal.kind(), RefusalKind::Form);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new_without_groups(pattern: &str) -> Result<Regex, Refusal> {
        Regex::compile(parse::parse_without_groups(pattern)?)
    }

    /// The engine of a parsed pattern, or the refusal of its limits of
    /// memory.
    fn compile(parsed: Parsed) -> Result<Regex, Refusal> {
        let engine = Engine::build(&parsed, &tree::tree(&parsed.node))?;
        Ok(Regex { parsed, engine })
    }

    /// The number of groups that capture in the pattern.
    #[must_use]
    pub fn groups(&self) -> usize {
        // At most 32.
        self.parsed.groups as usize
    }

    /// The bytes of memory the compiled pattern holds beside the value
    /// itself: its automata and the bits of their settled states, the
    /// searches of its literals, and the parsed pattern and its tree.
    ///
    /// At most 5 MiB: the automata, their bits and the searches of the
    /// literals within the 4 MiB that the limits of [`new`](Regex::new)
    /// name, and a pattern of at most 1 000 characters with its tree
    /// within some hundreds of kilobytes.
    /// A caller that keeps compiled patterns, as a cache, can bound their
    /// memory by it. The searches of the literals count as
    /// `regex-automata` counts them, without the small blocks, some
    /// hundreds of bytes, that hold them.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::Regex;
    ///
    /// let literal = Regex::new("google")?;
    /// let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
    /// assert!(literal.memory_usage() > 0);
    /// assert!(domain.memory_usage() < 5 << 20);
    /// # Ok::<(), pg_regex::Refusal>(())
    /// ```
    #[must_use]
    pub fn memory_usage(&self) -> usize {
        self.parsed.node.memory_usage() + self.engine.memory_usage()
    }

    /// The words of the scratch area a call over strings of up to
    /// `longest` bytes needs: a bit for each position of the longest
    /// string, its end among them, in 64-bit words.
    #[must_use]
    pub const fn scratch_words(longest: usize) -> usize {
        longest / 64 + 1
    }

    /// PostgreSQL's answer for one string: see
    /// [`find_batch`](Regex::find_batch), of which this is a batch of
    /// one.
    ///
    /// # Errors
    ///
    /// [`CallError::ScratchTooSmall`] when `scratch` is shorter than
    /// [`scratch_words`](Regex::scratch_words) of the string's length.
    pub fn find(&self, haystack: &[u8], scratch: &mut [u64]) -> Result<Captures, CallError> {
        let mut answer = [Captures::default()];
        self.find_batch(&[haystack], scratch, &mut answer)?;
        Ok(answer[0])
    }

    /// PostgreSQL's answer for each string of a batch, in the slot of the
    /// same index: the match `regexp_replace` without flags finds, the
    /// leftmost start and of the matches there the longest, divided among
    /// the pattern's groups by PostgreSQL's tree of the pattern, each
    /// concatenation giving its left side the longest piece that lets the
    /// right side match the rest, before the parts inside either side are
    /// divided, and each group covering the piece its part was given; or
    /// no match. An empty match is a match, at the leftmost position it
    /// can start.
    ///
    /// The answers are PostgreSQL's for strings of valid UTF-8 without the
    /// character U+0000, the strings a `text` of a server in UTF-8 can
    /// hold, under a deterministic collation. For other bytes the call
    /// does not panic, and its bounds lie within the string, at the
    /// boundaries of characters where the bytes are UTF-8.
    ///
    /// The call takes no memory: `scratch`, of at least
    /// [`scratch_words`](Regex::scratch_words) of the longest string, is
    /// its only room, and its content before and after the call has no
    /// meaning. Its steps grow at most as the bytes and the number of the
    /// strings times a constant of the pattern.
    ///
    /// # Errors
    ///
    /// [`CallError::ScratchTooSmall`] when `scratch` is too short for the
    /// longest string, and [`CallError::TooFewSlots`] when `answers` has
    /// fewer slots than `haystacks` has strings; the call then writes
    /// nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::Regex;
    ///
    /// let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
    /// let addresses: [&[u8]; 2] = [b"http://www.example.com/a", b"ftp://x/"];
    /// let mut scratch = vec![0; Regex::scratch_words(24)];
    /// let mut answers = [Default::default(); 2];
    /// domain.find_batch(&addresses, &mut scratch, &mut answers)?;
    /// assert_eq!(answers[0].get(1), Some(11..22));
    /// assert!(!answers[1].matched());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn find_batch(
        &self,
        haystacks: &[&[u8]],
        scratch: &mut [u64],
        answers: &mut [Captures],
    ) -> Result<(), CallError> {
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        if scratch.len() < Regex::scratch_words(longest) {
            return Err(CallError::ScratchTooSmall);
        }
        if answers.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        // The check of the literal every match holds costs a scan of each
        // string: once it refused none of the first sixteen strings it was
        // made on, the rest of the batch goes without it, as the answers
        // are the same.
        let mut held = true;
        let mut checked = 0;
        let mut refused = false;
        for (hay, answer) in haystacks.iter().zip(answers) {
            if let Some(refusal) = self.engine.find(hay, scratch, held, answer) {
                checked += 1;
                refused |= refusal;
                held = refused || checked < 16;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests;
