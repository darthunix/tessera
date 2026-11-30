// The crate's page is its README.
#![doc = include_str!("../README.md")]
// The crate takes its memory as safe slices and vectors, so the compiler
// alone keeps it sound.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod error;
#[cfg(any(test, feature = "model"))]
#[doc(hidden)]
pub mod model;
mod parse;
mod tree;

#[cfg(test)]
#[path = "../tests/support/corpus.rs"]
mod corpus_reader;

pub use error::{Refusal, RefusalKind};

use parse::Parsed;
use tree::Tree;

/// A compiled pattern of PostgreSQL's advanced regular expressions, read
/// as `regexp_replace` without flags reads it.
#[derive(Clone, Debug)]
pub struct Regex {
    parsed: Parsed,
    #[allow(dead_code, reason = "the search divides a match along it")]
    tree: Tree,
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
    ///   when it has no upper count.
    ///
    /// # Errors
    ///
    /// A [`Refusal`]: [`RefusalKind::Form`] for a pattern with a form not
    /// taken, PostgreSQL's errors of syntax among them, and
    /// [`RefusalKind::Limit`] for one past a limit. Of several reasons the
    /// refusal gives the first met reading the pattern from its start, the
    /// limit of size last. Its [`place`](Refusal::place) is the byte where
    /// the reason was met, from 0 to the pattern's length: where the form
    /// not taken was read, such as the quantifier of a group that
    /// captures, the first end of a range the forms leave out, a `-` that
    /// is neither a member nor makes a range, the `(` or `[` of a group or
    /// a bracket expression not closed, or the pattern's length after an
    /// empty last branch; where a limit of a count is passed, the first
    /// character past 1 000, the parenthesis past 16 deep, the group past
    /// 32; and 0 for the limit of size, which measures the whole pattern.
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
        let parsed = parse::parse(pattern)?;
        let tree = tree::tree(&parsed.node);
        Ok(Regex { parsed, tree })
    }

    /// The number of groups that capture in the pattern.
    #[must_use]
    pub fn groups(&self) -> usize {
        // At most 32.
        self.parsed.groups as usize
    }
}

#[cfg(test)]
mod tests;
