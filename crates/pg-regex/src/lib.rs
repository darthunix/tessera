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
use search::{Budget, Character, Covered, Engine, First, Place, Searching};

/// A compiled pattern of PostgreSQL's advanced regular expressions: read
/// as `regexp_replace` without flags reads it, by [`new`](Regex::new), or
/// without its groups, as `~` reads it, by
/// [`new_without_groups`](Regex::new_without_groups); or either way
/// without regard to case, as with the flag `i`, or by the classes of a
/// collation, by [`with_options`](Regex::with_options).
///
/// A compiled pattern is read-only: it serves any number of calls, from
/// several threads at once, and a call takes no memory (see
/// [`find_batch`](Regex::find_batch)).
#[derive(Clone, Debug)]
pub struct Regex {
    parsed: Parsed,
    engine: Engine,
}

/// The lower and the upper case of characters under a collation, as its
/// caller read them: rows of a character, its lower case and its upper
/// case, ascending by the character, which
/// [`Options::case_insensitive`] reads a pattern by. Borrowed: it owns no
/// memory, and a pattern compiled by it keeps nothing of it.
///
/// A row is the collation's mapping of one character, the one PostgreSQL
/// reads when it compiles a pattern with the flag `i`: the lower case
/// its `tolower` of one character gives and the upper case its `toupper`
/// gives, which PostgreSQL 19 exports as `pg_towlower` and `pg_towupper`
/// of `utils/pg_locale.h`. A character that is its own case has itself
/// in that place, as a digit has itself in both. These are not the
/// mappings of whole strings that `lower` and `upper` of SQL apply, which
/// may give several characters for one: by Unicode's simple mappings, the
/// upper case of `ß` is `ß` itself, where `upper('ß')` may give `SS`.
///
/// The rows hold the characters a pattern folds, as
/// [`Regex::with_options`] states; a row of a character the pattern does
/// not fold is read by nothing. The rows of the pattern's characters and
/// of the 128 ASCII characters hold every character the forms fold.
///
/// # Examples
///
/// ```
/// use pg_regex::Cases;
///
/// // The rules of `C`: an ASCII letter has two cases, any other
/// // character itself alone.
/// let rows: Vec<_> = ('\0'..='\u{7f}')
///     .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
///     .collect();
/// assert!(Cases::new(&rows).is_some());
///
/// // Out of order, or a character twice: refused.
/// assert!(Cases::new(&[('b', 'b', 'B'), ('a', 'a', 'A')]).is_none());
/// assert!(Cases::new(&[('a', 'a', 'A'), ('a', 'a', 'A')]).is_none());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Cases<'a> {
    rows: &'a [(char, char, char)],
}

impl<'a> Cases<'a> {
    /// The rows, or none where they do not ascend strictly by their first
    /// character: each character once, the rows sorted by it. The check
    /// passes the rows once.
    #[must_use]
    pub fn new(rows: &'a [(char, char, char)]) -> Option<Cases<'a>> {
        Cases::ascending(rows)
    }

    /// The check of [`new`](Cases::new), a function of its own as
    /// cargo-mutants mutates no function named `new`.
    fn ascending(rows: &'a [(char, char, char)]) -> Option<Cases<'a>> {
        rows.is_sorted_by(|before, after| before.0 < after.0)
            .then_some(Cases { rows })
    }

    /// The lower and the upper case of `c`, none where the rows lack it.
    pub(crate) fn of(self, c: char) -> Option<(char, char)> {
        let at = self.rows.binary_search_by_key(&c, |&(c, _, _)| c).ok()?;
        self.rows.get(at).map(|&(_, lower, upper)| (lower, upper))
    }
}

/// A class of characters whose members PostgreSQL takes from the
/// collation: the characters for which the collation's test of one
/// character says yes, the test of `iswalpha` and its siblings, which
/// PostgreSQL 19 exports as `pg_iswalpha` and its siblings of
/// `utils/pg_locale.h`. [`Classes`] gives their characters, and
/// [`Regex::with_options`] says which class each form of a pattern reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Class {
    /// `alnum`, letters and digits.
    Alnum,
    /// `alpha`, letters.
    Alpha,
    /// `digit`, of `\d`.
    Digit,
    /// `graph`, the characters printed with a mark.
    Graph,
    /// `lower`, the letters of lower case.
    Lower,
    /// `print`, the characters printed, a space among them.
    Print,
    /// `punct`, punctuation.
    Punct,
    /// `space`, of `\s`.
    Space,
    /// `upper`, the letters of upper case.
    Upper,
}

/// The characters of the classes of a collation, as its caller read
/// them: for each [`Class`] given, ranges of characters from a first to a
/// last, ascending and apart, which [`Options::classes`] reads a pattern
/// by. Borrowed: it owns no memory, and a pattern compiled by it keeps
/// nothing of it.
///
/// A class given with no range holds no character. A class not given
/// refuses a pattern that reads it, so that its caller leaves the pattern
/// to PostgreSQL. A class given over ASCII alone, by
/// [`with_ascii`](Classes::with_ascii), is read by the bounds of a word
/// alone. `Classes::new()`, the default, gives none.
///
/// # Examples
///
/// ```
/// use pg_regex::{Class, Classes};
///
/// // The digits and the spaces of `C`.
/// let (digits, spaces) = ([('0', '9')], [('\t', '\r'), (' ', ' ')]);
/// let classes = Classes::new().with(Class::Digit, &digits);
/// assert!(classes.and_then(|classes| classes.with(Class::Space, &spaces)).is_some());
///
/// // Out of order, or overlapping: refused.
/// assert!(Classes::new().with(Class::Alpha, &[('a', 'z'), ('A', 'Z')]).is_none());
/// assert!(Classes::new().with(Class::Alnum, &[('0', '9'), ('9', 'z')]).is_none());
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Classes<'a> {
    /// The ranges of each class given, by its place in [`Class`].
    given: [Option<&'a [(char, char)]>; 9],
    /// Whether each class is given over ASCII alone, by its place.
    ascii: [bool; 9],
}

impl<'a> Classes<'a> {
    /// No class given.
    #[must_use]
    pub const fn new() -> Classes<'a> {
        Classes {
            given: [None; 9],
            ascii: [false; 9],
        }
    }

    /// These classes with `class` given as the characters of `ranges`, in
    /// place of any given for it before; or none where a range ends before
    /// it starts, or does not begin after the end of the range before it.
    /// Ranges that touch, as `('a', 'b')` and `('c', 'd')`, are apart.
    #[must_use]
    pub fn with(self, class: Class, ranges: &'a [(char, char)]) -> Option<Classes<'a>> {
        let apart = ranges.iter().all(|&(first, last)| first <= last)
            && ranges.is_sorted_by(|before, after| before.1 < after.0);
        apart.then(|| {
            let mut classes = self;
            classes.given[class as usize] = Some(ranges);
            classes.ascii[class as usize] = false;
            classes
        })
    }

    /// These classes with `class` given as the characters of `ranges` over
    /// ASCII alone, U+0000 to U+007F, in place of any given for it before;
    /// or none where a range passes U+007F, or where
    /// [`with`](Classes::with) refuses the ranges.
    ///
    /// A class given so holds the characters of `ranges` among those of
    /// ASCII, and says nothing past them: its caller did not read the
    /// collation's class there, which may hold more. A class given by
    /// `with` is the collation's whole class, which any form reads. This
    /// one is read by the bounds of a word alone, `\y`, `\Y`, `\m`, `\M`,
    /// `[[:<:]]` and `[[:>:]]` for `alnum`, which read it on the bytes of
    /// the string (see "The bounds of a word" at
    /// [`Regex::with_options`]): a pattern whose bounds read `alnum` so
    /// gives up a string with a byte past ASCII where its search would walk
    /// it, as for an `alnum` that holds characters past ASCII. Every other
    /// form that reads the class reads it past ASCII, as `\w`, `\W` and
    /// `[[:alnum:]]` read `alnum`, and refuses the pattern, so that a class
    /// known over ASCII alone is never read as a whole one.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{CallError, Class, Classes, Options, Regex};
    ///
    /// // `alnum` over ASCII alone, for a bound of a word.
    /// let ascii = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    /// let words = Classes::new().with_ascii(Class::Alnum, &ascii).ok_or("past ASCII")?;
    /// let photo = Regex::with_options(r"\yphoto\y", Options::new().classes(words))?;
    /// let mut scratch = [0; Regex::scratch_words(16)];
    /// let found = photo.find(b"a photo", &mut scratch, &mut { u64::MAX })?;
    /// assert_eq!(found.get(0), Some(2..7));
    /// let given_up = photo.find("é photo".as_bytes(), &mut scratch, &mut { u64::MAX });
    /// assert_eq!(given_up, Err(CallError::GaveUp));
    ///
    /// // `\w` would read `alnum` past ASCII: refused.
    /// assert!(Regex::with_options(r"\y\w+\y", Options::new().classes(words)).is_err());
    ///
    /// // A range past U+007F: none.
    /// assert!(Classes::new().with_ascii(Class::Alnum, &[('a', 'é')]).is_none());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn with_ascii(self, class: Class, ranges: &'a [(char, char)]) -> Option<Classes<'a>> {
        // The ranges ascend apart, so the last ends past the others.
        let within = ranges.last().is_none_or(|&(_, last)| last.is_ascii());
        let mut classes = self.with(class, ranges).filter(|_| within)?;
        classes.ascii[class as usize] = true;
        Some(classes)
    }

    /// The ranges of `class`, none where it is not given.
    pub(crate) fn of(self, class: Class) -> Option<&'a [(char, char)]> {
        self.given[class as usize]
    }

    /// Whether `class` is given over ASCII alone.
    pub(crate) fn over_ascii(self, class: Class) -> bool {
        self.ascii[class as usize]
    }
}

/// How [`Regex::with_options`] reads a pattern: with its groups or
/// without them, with regard to case or without it, and by the characters
/// of the classes of a collation or with none. `Options::new()`, the
/// default, is the reading of [`Regex::new`]: the groups that capture
/// kept, case mattering, and no class given. Each choice gives the options
/// changed, so that they are written one after another.
///
/// # Examples
///
/// ```
/// use pg_regex::{Cases, Options, Regex};
///
/// let rows = [('a', 'a', 'A'), ('b', 'b', 'B')];
/// let cases = Cases::new(&rows).ok_or("rows out of order")?;
/// // As `~*` reads `(a)b`: without its groups, without regard to case.
/// let test = Options::new().without_groups(true).case_insensitive(cases);
/// assert_eq!(Regex::with_options("(a)b", test)?.groups(), 0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> {
    without_groups: bool,
    cases: Option<Cases<'a>>,
    classes: Classes<'a>,
}

impl<'a> Options<'a> {
    /// The reading of [`Regex::new`].
    #[must_use]
    pub const fn new() -> Options<'a> {
        Options {
            without_groups: false,
            cases: None,
            classes: Classes::new(),
        }
    }

    /// Without the pattern's groups when `yes`, every group read as one
    /// that does not capture, as [`Regex::new_without_groups`] reads it;
    /// with them when not, the default.
    #[must_use]
    pub const fn without_groups(self, yes: bool) -> Options<'a> {
        Options {
            without_groups: yes,
            ..self
        }
    }

    /// Without regard to case, by the lower and the upper case of the
    /// characters `cases` gives, as PostgreSQL reads a pattern with the
    /// flag `i` under the collation they come from (see
    /// [`Regex::with_options`]).
    #[must_use]
    pub const fn case_insensitive(self, cases: Cases<'a>) -> Options<'a> {
        Options {
            cases: Some(cases),
            ..self
        }
    }

    /// By the characters of the classes `classes` gives, as PostgreSQL
    /// reads a pattern's classes under the collation they come from (see
    /// [`Regex::with_options`]); with none, the default, a pattern that
    /// reads a class of [`Class`] is refused.
    #[must_use]
    pub const fn classes(self, classes: Classes<'a>) -> Options<'a> {
        Options { classes, ..self }
    }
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

    /// The pattern searched by the walks that look.
    pub(crate) fn looking(self) -> Regex {
        Regex {
            parsed: self.parsed,
            engine: self.engine.looking(),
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
    ///   standing for a newline, a carriage return and a tab; `\A` and
    ///   `\Z` are anchors, below;
    /// - `.`, any character, a newline among them;
    /// - a bracket expression `[...]`, any one of its members, or with `^`
    ///   first, `[^...]`, any character that is none of them, a newline
    ///   among them; a member is a character other than `\` and `[`, a
    ///   range `x-y` of two ASCII letters of one case or two digits, `x`
    ///   not after `y`, or a class PostgreSQL fixes whatever the collation:
    ///   `[:ascii:]`, U+0000 to U+007F; `[:blank:]`, a tab and a space;
    ///   `[:cntrl:]`, U+0000 to U+001F and U+007F to U+009F; and
    ///   `[:xdigit:]`, `0-9`, `A-F` and `a-f`; a `]` first, or first after
    ///   `^`, is a member, and a `-` is a member when it is first, first
    ///   after `^`, or last; a class is never an end of a range;
    /// - a quantifier after a character, a `.`, a bracket expression or a
    ///   group with no group that captures inside it, never after an
    ///   anchor, PostgreSQL's error, though a group around one may have
    ///   one, as `(?:^a)*`: `?`, `*`, `+`,
    ///   `{m}`, `{m,}` or `{m,n}`, its numbers written in decimal digits
    ///   without a leading zero but for 0 itself, `m` not above `n` and
    ///   neither above 255, never followed by `?` or another quantifier;
    /// - a group that captures, `(...)`, or does not, `(?:...)`, around a
    ///   pattern of these forms that is not empty; a group that captures
    ///   is never quantified;
    /// - `|` between patterns of these forms that are not empty, where no
    ///   group that captures lies in any of its branches;
    /// - the anchors `^` and `\A`, the start of the string, and `$` and
    ///   `\Z`, its end, anywhere a part may stand: beside a `|`, as
    ///   `^\s+|\s+$`; inside a group, as `(^|/)x` or `x(,|$)`; alone or
    ///   around nothing, as `^`, `$` and `^$`; twice, as `^^a`; and where
    ///   no match can hold them, as `a^b`. An anchor matches the empty
    ///   piece where it holds in the whole string, whatever the place a
    ///   search begins, so from a place past the first character `^`
    ///   matches nowhere. Without the flags `n`, `p` and `w`, which the
    ///   crate does not take, `^` is `\A` and `$` is `\Z`.
    ///
    /// Groups that capture are numbered from 1 in the order of their `(`.
    /// The classes whose characters depend on the collation, as `\d` or
    /// `[[:alpha:]]`, and the bounds of a word, as `\y`, which read the
    /// class `alnum`, are taken only where their caller gives them, by
    /// [`with_options`](Regex::with_options).
    ///
    /// # Limits
    ///
    /// A pattern of the forms is refused, as [`RefusalKind::Limit`], past
    /// these limits:
    ///
    /// - more than 1 000 characters;
    /// - parentheses of either kind nested more than 16 deep;
    /// - more than 32 groups that capture;
    /// - more than 16 384 ranges of characters in its bracket expressions
    ///   and class escapes all together, as the parser keeps them: a
    ///   bracket expression its members, ranges and classes, sorted and
    ///   joined where they overlap or touch, and a class escape, as `\w`
    ///   of [`with_options`](Regex::with_options), the ranges of its
    ///   class; so that they keep at most 128 KiB of ranges, beside the
    ///   two of each character folded without regard to case. The parser
    ///   bounds its work as it reads. A class, alone or in a bracket
    ///   expression, is refused before its ranges are read where the
    ///   ranges its caller gives, plus one for `_` where it is `word`, plus
    ///   one where it is complemented, are more than 16 384, though they
    ///   may join into fewer: `\w` by an `alnum` that holds `_` and 16 383
    ///   other ranges is refused. A bracket expression is checked after
    ///   each class, its members joined, with the ranges before it; so
    ///   `[\d\D]`, which joins into one range, is taken where `digit` has
    ///   fewer ranges than the limit. Each range weighs one sequence of
    ///   UTF-8 at least in the measure below, so a pattern that names a
    ///   class reaches this limit only where its classes weigh nothing or
    ///   join, under `{0}` or as `[\d\D]`, and is refused by the measure
    ///   long before it otherwise; the limit bounds the parser's work and
    ///   the memory of the parsed pattern whatever the measure;
    /// - a size above 10 000, where a character, a `.`, a bracket
    ///   expression, a class escape, an anchor and a bound of a word of
    ///   [`with_options`](Regex::with_options) are of size one, but for
    ///   a `^` or `\A` first and a `$` or `\Z` last of a pattern with no
    ///   `|` outside a group, each of size none where the rest is not
    ///   empty, as the match is tied by them alone, a group, a
    ///   concatenation and a `|` of the sum of their parts, and a
    ///   quantified part of its size times its upper count, or times one
    ///   more than its lower count when it has no upper count;
    /// - where it names a class, by an escape or a name, a measure above
    ///   5 000. The measure is the size above, but a bracket expression
    ///   and a class escape weigh the sequences of UTF-8 bytes their
    ///   characters compile to, those of every other character where they
    ///   have `^` or are `\D`, `\S` or `\W` alone, one at least; and a part
    ///   quantified with no upper count, by `+`, `*` or `{n,}`, counts its
    ///   lower count of copies, one at least, as its automata hold them,
    ///   where the size counts one more. The automata of a class of
    ///   Unicode's size grow, and take longer to build or to refuse, with
    ///   the copies of it a pattern writes out, so such a pattern is
    ///   refused before any automaton is built. The weights and the limit
    ///   were set so that the patterns timed by the classes PostgreSQL
    ///   gives under its builtin collations and ICU compile or are
    ///   refused within 90 ms: by a class of words of some 900 sequences,
    ///   `\w{1,5}$` is taken and `\w{1,6}$` refused. A class of a caller's
    ///   whose characters scatter over sequences of four bytes makes more
    ///   states a sequence, up to some four against some 1.7 for `\w`, so
    ///   a pattern of it may take longer to compile within the same bounds
    ///   of memory. A pattern that names no class keeps the limit of size
    ///   alone;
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
    ///   bounds the time of compiling to about a tenth of a second for the
    ///   patterns the crate's tests time. A
    ///   pattern whose automata are small may need much memory to build
    ///   them: unanchored, `(?:a{100}){100}` is refused, as the automaton
    ///   that finds its leftmost start keeps, while it is built, sets of
    ///   states that grow as the square of the count, and
    ///   `^(?:a{100}){100}` is taken; a pattern of many groups has many
    ///   automata, each with a small share, so 22 groups of `(.+.)`
    ///   joined by `/` are refused, and 21 taken. Each concatenation also
    ///   gets, where it fits in what the others left and within the share
    ///   it would have among them all, a third automaton that spares
    ///   walks, and goes without it where it does not, as the root of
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
    /// # Stack
    ///
    /// Compiling a pattern within these limits, by any constructor, and
    /// each call over strings of a compiled pattern or a replacement take
    /// at most 256 KiB of the caller's stack in a build that optimizes the
    /// crate and its dependencies, as a release build does, so that a
    /// caller whose process cannot catch an overflow, as a database's
    /// backend, can bound what it leaves below its own check of the stack.
    /// Two recursions stack: compiling walks PostgreSQL's tree of the
    /// pattern, two levels for each group side by side and three for each
    /// group nested, and, at the bottom of that tree, the compiler of the
    /// automata walks the expression of a part nested up to 16 deep; a
    /// call that divides a match walks the same tree. A search for the
    /// patterns that take the most found these, measured on one machine
    /// in a release build: 32 groups `x(a)` side by side before 5 levels
    /// `(?:x…|b){2}` inside 11 of `(?:x…|b)?`, read without regard to
    /// case, took some 102 KiB to compile; 15 levels `(?:x…y)` not
    /// capturing around the 32 groups took some 33 KiB in a call. The
    /// search is no proof, so the bound keeps a margin for shapes it did
    /// not try and for other targets. A build that does not optimize
    /// takes more, and the crate promises no bound for it: with its
    /// dependencies unoptimized too, the 32 groups before a part nested 16
    /// deep as `(?:x…|b)*` over `.*` took some 560 KiB to compile.
    ///
    /// # Errors
    ///
    /// A [`Refusal`]: [`RefusalKind::Form`] for a pattern with a form not
    /// taken, PostgreSQL's errors of syntax among them, and
    /// [`RefusalKind::Limit`] for one past a limit. Of several reasons the
    /// refusal gives the first met reading the pattern from its start, the
    /// limits of size, of the measure and of memory last. Its
    /// [`place`](Refusal::place) is the byte where the reason was met, from
    /// 0 to the pattern's length: where the form not taken was read, such
    /// as the quantifier of a group that captures or of an anchor, the
    /// first end of a range
    /// the forms leave out, a `-` that is neither a member nor makes a
    /// range, the `(` or `[` of a group or a bracket expression not closed,
    /// or the pattern's length after an empty last branch; where a limit of
    /// a count is passed, the first character past 1 000, the parenthesis
    /// past 16 deep, the group past 32, the `\` or the `[` of the class, or
    /// the `[` of the bracket expression, whose ranges pass 16 384; and 0
    /// for the limits of size, of the measure and of memory, which measure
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
    /// // PostgreSQL reads this as `^a` or `b`, `^` the string's start.
    /// let branch = Regex::new("^a|b")?;
    /// let found = |hay: &[u8]| branch.find(hay, &mut [0; 1], &mut { u64::MAX });
    /// assert_eq!(found(b"ab")?.get(0), Some(0..1));
    /// assert_eq!(found(b"/b")?.get(0), Some(1..2));
    /// assert!(!found(b"/a")?.matched()?);
    ///
    /// // A quantifier right after an anchor, PostgreSQL's error: refused
    /// // at the quantifier.
    /// let refusal = Regex::new("a|^*").unwrap_err();
    /// assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 3));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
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
    /// refuses for their memory may be taken, as 22 groups of `(.+.)`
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
    /// let mut budget = u64::MAX;
    /// let found = site.find(b"http://www.example.com/a", &mut scratch, &mut budget)?;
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

    /// Compiles `pattern` read as `options` say, or refuses it: with its
    /// groups, as [`new`](Regex::new) reads it, or without them, as
    /// [`new_without_groups`](Regex::new_without_groups) reads it; with
    /// regard to case, as those read it, or without it, as PostgreSQL
    /// reads a pattern with the flag `i`; and with the classes of
    /// characters of a collation, as `\d` and `[[:alpha:]]`, by their
    /// characters its caller gives, or with none, as those read it.
    ///
    /// # Without regard to case
    ///
    /// With [`Options::case_insensitive`], the pattern is read by the
    /// lower and the upper case of characters that its [`Cases`] give, as
    /// PostgreSQL's compiler reads it with `REG_ICASE` by its collation's
    /// mapping of one character. The pattern is folded, not the string: a
    /// part of the pattern stands for a set of characters, and a character
    /// of the string matches where it lies in that set, compared as it is.
    ///
    /// - A character that stands for itself, written as itself or as an
    ///   escape, and a member of a bracket expression that is not a range,
    ///   stand for their lower case and their upper case, and for the
    ///   character itself only where it is one of them. A character that is
    ///   both its cases, as a digit, stands for itself.
    /// - A range `x-y` stands for its characters and for the lower and the
    ///   upper case of each.
    /// - A bracket expression with `^` stands for every character that none
    ///   of its members, read so, stands for.
    /// - `.` stands for any character, as with regard to case.
    ///
    /// So, by Unicode's simple mappings, which PostgreSQL's builtin
    /// collation `pg_c_utf8` and its collations of ICU follow: `k` matches
    /// `k` and `K`, not the Kelvin sign `K`, whose lower case is
    /// `k`; the Kelvin sign matches `k` and itself; `ſ`, whose upper case
    /// is `S`, matches `ſ` and `S`, not `s`; and `ǅ`, a letter of title
    /// case whose lower case is `ǆ` and upper case `Ǆ`, matches `ǆ` and
    /// `Ǆ` but not `ǅ`, as `[ǅ]` does. PostgreSQL's range `[ǅ-ǅ]`
    /// matches all three; it is beyond ASCII, a range the forms leave
    /// out. By a Turkish collation of libc, whose upper case of `i` is `İ`
    /// and lower case of `I` is `ı`, `i` matches `i` and `İ`, not `I`.
    ///
    /// The rows hold each character read so: each character outside a
    /// range, and each character of each range. A pattern with a character
    /// the rows lack is refused, so that its caller leaves it to
    /// PostgreSQL. The rows of the pattern's characters and of the 128
    /// ASCII characters hold every one, as the ranges the forms take are of
    /// ASCII. The cases are read only while compiling: no code of the
    /// caller runs then, and the compiled pattern keeps nothing of them.
    ///
    /// # The classes of a collation
    ///
    /// With [`Options::classes`], the pattern also takes the classes whose
    /// characters PostgreSQL takes from the collation, by the characters
    /// its [`Classes`] give for each [`Class`], as PostgreSQL's compiler
    /// reads them by its collation's test of one character:
    ///
    /// - `\d`, `\s` and `\w`, the classes `digit`, `space` and `word`,
    ///   and `\D`, `\S` and `\W`, every character outside them, as parts a
    ///   quantifier may follow;
    /// - the same escapes as members of a bracket expression, as in
    ///   `[\w.-]`, where `\D`, `\S` and `\W` add every character outside
    ///   their class: `[a\D]` is `a` and every character that is not a
    ///   digit, and `[^\D]` the digits;
    /// - `[:alnum:]`, `[:alpha:]`, `[:digit:]`, `[:graph:]`, `[:lower:]`,
    ///   `[:print:]`, `[:punct:]`, `[:space:]`, `[:upper:]` and
    ///   `[:word:]` as members of a bracket expression, beside the four
    ///   classes `new` takes, as in `[[:alpha:][:digit:]_]` and
    ///   `[^[:alnum:]]`.
    ///
    /// `word` is `alnum` and `_`. A class stands for its characters as
    /// they are given, not folded: without regard to case, `\d` is `\d`,
    /// and `upper` and `lower` read as `alpha`, as PostgreSQL reads them
    /// with `REG_ICASE`, so the rows need not hold a class's characters.
    /// These are the classes of [`Class`] a pattern **reads**. Whether a
    /// `]` or a `-` is the first member of a bracket expression is told by
    /// its place after `[` or `[^`: a class given with no character holds
    /// none, so `[[:upper:]]` then matches nothing, and the `]` after it
    /// closes the bracket expression.
    ///
    /// A pattern that reads a class its [`Classes`] do not give is
    /// refused, so that its caller leaves it to PostgreSQL, and so is one
    /// that reads by a form above a class given over ASCII alone, by
    /// [`Classes::with_ascii`], which the bounds of a word alone read, as
    /// each of these forms reads its class past ASCII too. Refused too,
    /// as by `new`: a class at an end of a range, as `[\w-z]` or `[a-\d]`,
    /// PostgreSQL's error; any other name, as `[[:foo:]]`, and `[:<:]` and
    /// `[:>:]` inside a larger bracket expression, as `[[:<:]a]`,
    /// PostgreSQL's error; a collating element or an equivalence class, as
    /// `[[.a.]]` or `[[=a=]]`; a `[` as a plain member; and any other `\`
    /// inside a bracket expression, as `[\n]` or `[\y]`.
    ///
    /// # The bounds of a word
    ///
    /// With [`Options::classes`], the pattern also takes the bounds of a
    /// word, constraints that match the empty piece where the characters
    /// beside it, in the whole string, whatever the place a search begins,
    /// are of a word or not: `\y`, a bound, a character of a word on one
    /// side and none, or an end of the string, on the other; `\Y`, a place
    /// that is no bound; `\m` and `[[:<:]]`, the start of a word, no
    /// character of a word before and one after; and `\M` and `[[:>:]]`,
    /// the end of a word, the mirror. `[[:<:]]` and `[[:>:]]` are taken
    /// only as a whole bracket expression of seven characters. Like the
    /// anchors, a bound is never followed by a quantifier, PostgreSQL's
    /// error, though a group around one may have one, as `(?:\y)?a`. A
    /// character of a word is one of the class `alnum` or `_`, as
    /// PostgreSQL reads it whatever the case: `\y` reads `alnum` as `\w`
    /// does. The crate reads a bound on the bytes of the string, ASCII's
    /// letters, digits and `_` the bytes of a word and every byte past
    /// ASCII none, so it takes one only where the characters of ASCII of
    /// the `alnum` its [`Classes`] give are the letters and the digits,
    /// compared as characters, so `0-4` and `5-9` are the digits. Where
    /// `alnum` holds no character past ASCII, as under a collation of the C
    /// character type, every bound is read exactly. Where it holds some, as
    /// under the collations of Unicode's classes, or is given over ASCII
    /// alone, by [`Classes::with_ascii`], so that the crate does not know it
    /// past ASCII, a bound is exact over strings of ASCII alone, and a
    /// string with a byte past ASCII is given up where its search would
    /// walk it (see "The strings given up" at
    /// [`find_batch`](Regex::find_batch)). Elsewhere the crate refuses the
    /// bound, so that its caller leaves the pattern to PostgreSQL: where
    /// `alnum` is not given, as by `new` and `new_without_groups`, and where
    /// its characters of ASCII are other than the letters and the digits.
    /// The classes are read only while compiling: no code of the caller
    /// runs then, and the compiled pattern keeps nothing of them but the
    /// characters of the classes it reads, as its bracket expressions.
    ///
    /// # The forms taken and the limits
    ///
    /// The forms and the limits of `new`, or those of `new_without_groups`
    /// without the groups, the same with regard to case and without it, and
    /// a pattern refused at the same place for the same reason: a character
    /// read so is one part of size one, as it is written. Only the memory
    /// of the automata may differ, as a pattern read so has other automata,
    /// and, with classes, the limit of ranges and the measure, as a member
    /// folded adds the cases of its characters: near their bounds, a
    /// pattern may be taken one way and refused the other. The literals a
    /// match begins with are those of every case, within the same bound of
    /// 64 literals of up to 16 bytes: a match of `google` begins with one
    /// of 64, from `google` to `GOOGLE`, and a longer word is cut shorter.
    /// A literal every match holds is a run of characters that are their
    /// own cases alone, as `://`. With classes, the forms above besides,
    /// each class escape a part of size one, as a bracket expression is,
    /// and their classes counted in the limit of ranges and weighed in
    /// the measure `new` names; a class of many ranges makes large
    /// automata, so a pattern of the classes of Unicode may pass the limits
    /// of their memory, as `\w{1,5}` does by the classes of words
    /// PostgreSQL gives, or of the measure, as `\w{1,6}$` does.
    ///
    /// # The answers
    ///
    /// Each call over strings of a pattern so compiled gives the answers
    /// PostgreSQL gives for the pattern, with the flag `i` beside the flags
    /// the call names where it was compiled without regard to case, on the
    /// terms the call states, under a deterministic collation whose lower
    /// and upper case of each character the pattern folds are those of the
    /// rows, and whose classes the pattern reads hold the characters its
    /// [`Classes`] give. So a caller that gives each pattern the cases and
    /// the classes of its call's collation, by PostgreSQL's mapping of one
    /// character and its test of one character, gets PostgreSQL's answers
    /// under that collation: without its groups for `~`, `~*` and
    /// `regexp_like`, with them for `regexp_match` and `regexp_replace`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`], of the kinds and at the places that
    /// [`new`](Regex::new) names, and without the groups those of
    /// [`new_without_groups`](Regex::new_without_groups); without regard
    /// to case, [`RefusalKind::Form`] at the byte where a character whose
    /// cases the rows lack is read, or its `\` where it is written as an
    /// escape, or where a range that holds one begins; and
    /// [`RefusalKind::Form`] at the `\` of a class escape or the `[` of a
    /// `[:name:]` whose class is not given or is given over ASCII alone,
    /// and at the `\` or the first `[` of a bound of a word refused for its
    /// `alnum`.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{CallError, Cases, Class, Classes, Options, Regex, RefusalKind};
    ///
    /// // The rules of `C`, for the pattern's characters and ASCII.
    /// let rows: Vec<_> = ('\0'..='\u{7f}')
    ///     .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
    ///     .collect();
    /// let c = Options::new().case_insensitive(Cases::new(&rows).ok_or("out of order")?);
    /// let domain = Regex::with_options(r"^HTTPS?://(?:WWW\.)?([^/]+)/.*$", c)?;
    /// let addresses: [&[u8]; 2] = [b"http://www.Example.com/a", b"HTTP://example.com/"];
    /// let mut scratch = [0; Regex::scratch_words(24)];
    /// let mut answers = [Default::default(); 2];
    /// domain.find_batch(&addresses, &mut scratch, &mut answers, &mut { u64::MAX })?;
    /// assert_eq!(answers.map(|answer| answer.get(1)), [Some(11..22), Some(7..18)]);
    ///
    /// // A Turkish `i`: its upper case is `İ`, and `I` is that of `ı`.
    /// let turkish = [('I', 'ı', 'I'), ('i', 'i', 'İ')];
    /// let turkish = Options::new().case_insensitive(Cases::new(&turkish).ok_or("out of order")?);
    /// let i = Regex::with_options("i", turkish)?;
    /// assert!(i.find("İ".as_bytes(), &mut scratch, &mut { u64::MAX })?.matched()?);
    /// assert!(!i.find(b"I", &mut scratch, &mut { u64::MAX })?.matched()?);
    ///
    /// // `é` has no row among those of ASCII: refused, for PostgreSQL.
    /// let refusal = Regex::with_options("caf[eé]", c).unwrap_err();
    /// assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 5));
    ///
    /// // `\w` by the letters and digits of a collation that holds `é`, as
    /// // `pg_c_utf8` does, here of ASCII and `é` alone.
    /// let alnum = [('0', '9'), ('A', 'Z'), ('a', 'z'), ('é', 'é')];
    /// let classes = Classes::new().with(Class::Alnum, &alnum).ok_or("out of order")?;
    /// let word = Regex::with_options(r"\w+", Options::new().classes(classes))?;
    /// let found = word.find("-café-".as_bytes(), &mut scratch, &mut { u64::MAX })?;
    /// assert_eq!(found.get(0), Some(1..6));
    ///
    /// // `\d` reads `digit`, which these classes do not give: refused.
    /// let refusal = Regex::with_options(r"\w\d", Options::new().classes(classes)).unwrap_err();
    /// assert_eq!((refusal.kind(), refusal.place()), (RefusalKind::Form, 2));
    ///
    /// // A bound of a word by the letters and digits of ASCII, as under
    /// // `C`: `photo` alone, not inside `photos`.
    /// let ascii = [('0', '9'), ('A', 'Z'), ('a', 'z')];
    /// let words = Classes::new().with(Class::Alnum, &ascii).ok_or("out of order")?;
    /// let photo = Regex::with_options(r"\yphoto\y", Options::new().classes(words))?;
    /// let found = photo.find(b"photos, a photo.", &mut scratch, &mut { u64::MAX })?;
    /// assert_eq!(found.get(0), Some(10..15));
    ///
    /// // By the `alnum` above, which holds `é`: exact over ASCII, and a
    /// // string with a byte past ASCII that its search walks given up.
    /// let photo = Regex::with_options(r"\yphoto\y", Options::new().classes(classes))?;
    /// let found = photo.find(b"a photo", &mut scratch, &mut { u64::MAX })?;
    /// assert_eq!(found.get(0), Some(2..7));
    /// let given_up = photo.find("é photo".as_bytes(), &mut scratch, &mut { u64::MAX });
    /// assert_eq!(given_up, Err(CallError::GaveUp));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_options(pattern: &str, options: Options<'_>) -> Result<Regex, Refusal> {
        Regex::compile(parse::parse_with(pattern, options)?)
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
    /// one, within `budget` steps, which it lessens.
    ///
    /// # Errors
    ///
    /// [`CallError::ScratchTooSmall`] when `scratch` is shorter than
    /// [`scratch_words`](Regex::scratch_words) of the string's length, and
    /// [`CallError::BudgetSpent`] when the budget runs out before the
    /// string is answered: its work is then lost, and a call again finishes
    /// it only under a budget of at least its own steps (see "The budget of
    /// a call" at [`find_batch`](Regex::find_batch)); and
    /// [`CallError::GaveUp`] for a string given up (see "The strings given
    /// up" there).
    pub fn find(
        &self,
        haystack: &[u8],
        scratch: &mut [u64],
        budget: &mut u64,
    ) -> Result<Captures, CallError> {
        let mut answer = [Captures::default()];
        if self.find_batch(&[haystack], scratch, &mut answer, budget)? == 0 {
            return Err(CallError::BudgetSpent);
        }
        answer[0].matched()?;
        Ok(answer[0])
    }

    /// PostgreSQL's answer for each string of a batch, in the slot of the
    /// same index: the match `regexp_replace` without flags finds, or with
    /// the flag `i` for a pattern compiled without regard to case, and
    /// under the collation of its classes for one compiled with classes
    /// (see [`with_options`](Regex::with_options)): the leftmost start and of
    /// the matches there the longest, divided among the pattern's groups
    /// by PostgreSQL's tree of the pattern, each concatenation giving its
    /// left side the longest piece that lets the right side match the
    /// rest, before the parts inside either side are divided, and each
    /// group covering the piece its part was given; or no match. An empty
    /// match is a match, at the leftmost position it can start. The call
    /// answers the strings in order, within `budget`, and gives the count
    /// of the strings it answered, from the first: all of them unless the
    /// budget runs out first, the strings given up among them. The first
    /// match from a character past the first is
    /// [`find_batch_from`](Regex::find_batch_from)'s.
    ///
    /// An anchor reads the whole string: `^` and `\A` hold at its start
    /// alone, and `$` and `\Z` at its end alone, wherever they stand in the
    /// pattern.
    ///
    /// The answers are PostgreSQL's for strings of valid UTF-8 without the
    /// character U+0000, the strings a `text` of a server in UTF-8 can
    /// hold, under a deterministic collation: for a pattern compiled
    /// without regard to case, one whose lower and upper case of each
    /// character the pattern folds are those it was compiled by; for a
    /// pattern compiled with classes, one whose classes the pattern reads
    /// hold the characters it was compiled by. For other
    /// bytes the call does not panic, and its bounds lie within the string,
    /// at the boundaries of characters where the bytes are UTF-8.
    ///
    /// The call takes no memory: `scratch`, of at least
    /// [`scratch_words`](Regex::scratch_words) of the longest string, is
    /// its only room, and its content before and after the call has no
    /// meaning. Its steps grow at most as the bytes and the number of the
    /// strings times a constant of the pattern.
    ///
    /// # The strings given up
    ///
    /// A pattern whose bounds of a word read an `alnum` that holds
    /// characters past ASCII, or that is given over ASCII alone (see "The
    /// bounds of a word" at [`with_options`](Regex::with_options)), cannot
    /// read a bound beside a
    /// byte past ASCII. So the search checks a string's bytes for one just
    /// before its first walk of an automaton, the first step that can read
    /// a bound, and gives the string up where it holds one: its slot gets
    /// an answer given up, which [`Captures::matched`] gives as
    /// [`CallError::GaveUp`], and the call goes on to the next string. The
    /// steps before the check read no bound, and each answers no match
    /// exactly, as each looks for a literal every match holds: the count of
    /// the characters before a start, for
    /// [`find_batch_from`](Regex::find_batch_from); for a pattern tied to
    /// the start, the comparison of the bytes every match begins with; the
    /// check of a literal every match holds; and the search of the literals
    /// a match begins with, up to its first candidate. Not every step is
    /// made for every string: a batch drops the check of the held literal
    /// once it refused none of its first sixteen strings, a pattern tied to
    /// the end alone has neither search, and a search the memory cannot
    /// hold is not built. So which strings with a byte past ASCII are given
    /// up, and which are answered with no match, PostgreSQL's answer, the
    /// crate does not promise: the same string may be answered in one
    /// batch and given up in another. A string of ASCII alone is never
    /// given up so, and a pattern whose bounds read no character past
    /// ASCII, or that has no bound, gives no string up.
    ///
    /// # The budget of a call
    ///
    /// A call works within `budget`, a number of **steps** that it lessens
    /// by the steps it does, down to 0. A step is a byte an automaton reads
    /// or the end of a piece it reaches, a byte a search of literals passes
    /// or compares, and a word of the scratch area a division clears or
    /// passes looking for its next candidate. The call's work is a
    /// sequence of **units**: the comparison of the bytes every match
    /// begins with, the check of a literal every match holds, a search for
    /// the literals a match begins with from one place to the next, the
    /// check of a string's bytes for a byte past ASCII, a step a byte up to
    /// the first such byte and one more, a walk of an automaton, the
    /// clearing of a division's words, and a look down them for its next
    /// candidate. A string is not a step itself: a string
    /// whose answer needs no step, as the empty string for a pattern whose
    /// every match begins with a literal, is answered even with nothing
    /// left.
    ///
    /// The call checks the budget before each unit, and does not start the
    /// unit where nothing is left; it charges the unit's steps after it,
    /// what the unit did, not what it might have done. No check comes after
    /// the last step of a call's work: a unit that may end a string's work
    /// without a step, as a search for literals over nothing left of the
    /// string or a look down with no word to pass, is not checked. So a
    /// call does at most its budget and one unit, a unit at most one more
    /// step than the longest string has bytes, and a budget of at least the
    /// call's steps answers every string.
    ///
    /// Where what is left covers the most work the strings can take, the
    /// bound above, which their lengths give before any unit (for each
    /// walk of the pattern, and for the check of the bytes of a pattern
    /// that gives strings up, a step a byte and one a string, and for each
    /// pass over the words, a word for each 64 bytes of the strings
    /// together and one a string), and
    /// no string is longer than 4 KiB, the call checks the budget once,
    /// before the first string, and no unit after: none could find it
    /// spent, so the strings answered and the steps charged are those of a
    /// check before each unit.
    ///
    /// Where the budget runs out, the strings answered keep the answers
    /// they have alone, and the slots from their count on hold nothing of
    /// meaning. The work done on the string the call did not finish is
    /// lost: a call over the rest with a new budget takes that string again
    /// from its start, and finishes it only under a budget of at least that
    /// string's own steps. So a caller that calls again and again with the
    /// same small budget over a string whose steps pass it never ends: it
    /// gives such a string a larger budget, or leaves it to another way. A
    /// caller that bounds nothing gives `u64::MAX`.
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
    /// let mut budget = u64::MAX;
    /// let answered = domain.find_batch(&addresses, &mut scratch, &mut answers, &mut budget);
    /// assert_eq!(answered, Ok(2));
    /// assert_eq!(answers[0].get(1), Some(11..22));
    /// assert!(!answers[1].matched()?);
    ///
    /// // The first address takes 53 steps: a budget of 53 answers it
    /// // alone, and a call with a new budget answers the rest.
    /// let mut budget = 53;
    /// let answered = domain.find_batch(&addresses, &mut scratch, &mut answers, &mut budget);
    /// assert_eq!((answered, budget), (Ok(1), 0));
    /// let (rest, answers) = (&addresses[1..], &mut answers[1..]);
    /// let mut budget = 53;
    /// assert_eq!(domain.find_batch(rest, &mut scratch, answers, &mut budget), Ok(1));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn find_batch(
        &self,
        haystacks: &[&[u8]],
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError> {
        self.find_batch_at(haystacks, First, scratch, answers, budget)
    }

    /// The search of [`find_batch`](Regex::find_batch) and of
    /// [`find_batch_from`](Regex::find_batch_from), each string from
    /// `place`: the search of a pattern that looks
    /// ([`Engine::looks`](search::Engine::looks)) or of one that does not,
    /// chosen once a call, before anything else the call does. The search
    /// of a pattern that looks is a call out of line on a path marked cold,
    /// so that the choice, a test and a branch, changes nothing in the
    /// code of the search of a pattern that does not look.
    #[inline(always)]
    fn find_batch_at(
        &self,
        haystacks: &[&[u8]],
        place: impl Place,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError> {
        if self.engine.looks() {
            core::hint::cold_path();
            return self.find_batch_looking(haystacks, place, scratch, answers, budget);
        }
        self.search_batch::<false>(haystacks, place, scratch, answers, budget)
    }

    /// [`search_batch`](Regex::search_batch) for a pattern that looks, out
    /// of line.
    #[inline(never)]
    fn find_batch_looking(
        &self,
        haystacks: &[&[u8]],
        place: impl Place,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError> {
        self.search_batch::<true>(haystacks, place, scratch, answers, budget)
    }

    /// The search of [`find_batch_at`](Regex::find_batch_at) for a pattern
    /// that `LOOKS` or for one that does not.
    #[inline(always)]
    fn search_batch<const LOOKS: bool>(
        &self,
        haystacks: &[&[u8]],
        place: impl Place,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError> {
        // The bytes in `u64`; a sum that would pass it stays at its
        // largest, which nothing covers.
        let (longest, bytes) = haystacks.iter().fold((0, 0_u64), |(longest, bytes), hay| {
            (
                hay.len().max(longest),
                bytes.saturating_add(hay.len() as u64),
            )
        });
        if scratch.len() < Regex::scratch_words(longest) {
            return Err(CallError::ScratchTooSmall);
        }
        if answers.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        // The bound of the searches, grown by the most steps of the
        // places.
        let covered = budget.checked_sub(place.most(bytes)).is_some_and(|left| {
            self.engine
                .covers(haystacks.len() as u64, bytes, longest, left)
        });
        if covered {
            return Ok(self.answer_covered::<LOOKS>(haystacks, place, scratch, answers, budget));
        }
        Ok(self.answer_each::<LOOKS>(haystacks, place, scratch, answers, budget))
    }

    /// The answers of `haystacks` in order, each from `place`, within
    /// `budget`, and the count of the strings answered: the loop of
    /// [`find_batch`](Regex::find_batch), its arguments checked.
    #[inline(always)]
    fn answer_each<const LOOKS: bool>(
        &self,
        haystacks: &[&[u8]],
        place: impl Place,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut impl Budget,
    ) -> usize {
        // The check of the literal every match holds costs a scan of each
        // string: once it refused none of the first sixteen strings it was
        // made on, the rest of the batch goes without it, as the answers
        // are the same, but that a string the dropped check would have
        // answered may be given up instead.
        let mut held = true;
        let mut checked = 0;
        let mut refused = false;
        for (answered, (hay, answer)) in haystacks.iter().zip(answers).enumerate() {
            let found = match self
                .engine
                .find_each::<LOOKS, _, _>(hay, place, scratch, held, answer, budget)
            {
                Ok(found) => found,
                // Only a pattern with a bound, which looks, gives a string
                // up, and the batch goes on.
                Err(CallError::GaveUp) if LOOKS => {
                    *answer = Captures::given_up();
                    continue;
                }
                // The only other error of a string is the budget's.
                Err(_) => return answered,
            };
            if let Some(refusal) = found {
                checked += 1;
                refused |= refusal;
                held = refused || checked < 16;
            }
        }
        haystacks.len()
    }

    /// [`answer_each`](Regex::answer_each) where `budget` covers the most
    /// work of the batch, no unit checked, out of line: two copies of the
    /// search in one function would keep the walks' values on the stack.
    #[inline(never)]
    fn answer_covered<const LOOKS: bool>(
        &self,
        haystacks: &[&[u8]],
        place: impl Place,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> usize {
        let mut covered = Covered(*budget);
        let answered = self.answer_each::<LOOKS>(haystacks, place, scratch, answers, &mut covered);
        *budget = covered.0;
        answered
    }

    /// PostgreSQL's first match of each string of a batch from its
    /// character `start` on, 0 for the first, in the slot of the same
    /// index: the first match that [`matches`](Regex::matches) gives from
    /// that start, with its groups, or no match. It is the match that
    /// `regexp_replace` with a start and without the flag `g` replaces,
    /// with the flag `i` for a pattern compiled without regard to case,
    /// and under the collation of its classes for one compiled with
    /// classes (see [`with_options`](Regex::with_options)). From 0 the call is
    /// [`find_batch`](Regex::find_batch).
    ///
    /// # The rules
    ///
    /// The start counts characters, as for `matches`. The search of a
    /// string begins at the byte where the character `start` begins, a
    /// byte other than 0x80 to 0xBF beginning one. A start at the string's
    /// count of characters searches once, at its end; past it, there is no
    /// match. An anchor reads the whole string, not the piece from the
    /// start: `^` and `\A` hold at the string's start alone, so a pattern
    /// that begins with one has no match from a start past 0, and `^a|b`
    /// matches only `b` there; `$` and `\Z` hold at its end. The match
    /// starts at the leftmost position at or after that byte and is the
    /// longest there, divided among the groups as `find_batch` divides
    /// its match.
    /// The answers are PostgreSQL's on the terms `find_batch` states, a
    /// string given up as "The strings given up" there says, after the
    /// count of the characters before the start, and the call takes no
    /// memory: `scratch` is as for `find_batch`.
    ///
    /// # The budget of a call
    ///
    /// The call answers the strings in order within `budget`, and gives
    /// the count of the strings it answered, from the first, as
    /// `find_batch` does. Its steps, its units, its check before each unit
    /// and what a budget that runs out leaves are those of "The budget of
    /// a call" there, with one more unit a string: the count of the
    /// characters before the start, made before the string's search, a
    /// step a byte it passes. A count over the empty string, or for a
    /// pattern that begins with `^`, does no step and is no unit.
    ///
    /// So the bound of a call's work, which `find_batch` compares with
    /// the budget left before the first string, grows by a step a byte of
    /// the strings. Where what is left covers the bound grown so, and no
    /// string is longer than 4 KiB, the call checks the budget once,
    /// before the first string, and no unit after.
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
    /// let word = Regex::new("[a-z]+")?;
    /// let strings: [&[u8]; 3] = [b"http://www.example.com/a", b"ftp://x/", "\u{e9}t\u{e9}x".as_bytes()];
    /// let mut scratch = vec![0; Regex::scratch_words(24)];
    /// let mut answers = [Default::default(); 3];
    /// let mut budget = u64::MAX;
    ///
    /// // From the character 8: `regexp_replace` with a start of 9. The
    /// // second string has 8 characters, and the third fewer.
    /// let answered = word.find_batch_from(&strings, 8, &mut scratch, &mut answers, &mut budget);
    /// assert_eq!(answered, Ok(3));
    /// assert_eq!(answers[0].get(0), Some(8..10));
    /// assert!(!answers[1].matched()? && !answers[2].matched()?);
    ///
    /// // From the character 1, the byte 2 of the third string, past `é`.
    /// word.find_batch_from(&strings, 1, &mut scratch, &mut answers, &mut budget)?;
    /// assert_eq!(answers.map(|answer| answer.get(0)), [Some(1..4), Some(1..3), Some(2..3)]);
    ///
    /// // `^` matches at the start alone.
    /// let scheme = Regex::new("^[a-z]+")?;
    /// scheme.find_batch_from(&strings, 1, &mut scratch, &mut answers, &mut budget)?;
    /// assert!(answers.iter().all(|answer| answer.matched() == Ok(false)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn find_batch_from(
        &self,
        haystacks: &[&[u8]],
        start: usize,
        scratch: &mut [u64],
        answers: &mut [Captures],
        budget: &mut u64,
    ) -> Result<usize, CallError> {
        if start == 0 {
            return self.find_batch(haystacks, scratch, answers, budget);
        }
        self.find_batch_at(haystacks, Character(start), scratch, answers, budget)
    }

    /// PostgreSQL's matches of `haystack` one after another, from its
    /// character `start` on, 0 for the first: the matches that
    /// `regexp_replace` with the flag `g` replaces, with `gi` for a pattern
    /// compiled without regard to case, and under the collation of its
    /// classes for one compiled with classes (see
    /// [`with_options`](Regex::with_options)), and that `regexp_count`,
    /// `regexp_instr` and the other functions that read the matches after
    /// the first find. The call only sets the search up; each
    /// [`Matches::next_match`] gives the next match with its groups.
    /// [`Replacement::replace_every`] replaces them. Of a batch of strings
    /// whose first match alone is asked, as `regexp_replace` with a start
    /// and without `g` asks it, [`find_batch_from`](Regex::find_batch_from)
    /// gives the same first match of each, and keeps nothing for a next
    /// search.
    ///
    /// # The rules
    ///
    /// - **The start counts characters.** The first search begins at the
    ///   byte where the character `start` begins, a byte other than 0x80
    ///   to 0xBF beginning one. A start at the string's count of
    ///   characters searches once, at its end; past it, there is no match.
    /// - **Each match** starts at the leftmost position at or after the
    ///   place of its search and is the longest there, divided among the
    ///   groups as [`find_batch`](Regex::find_batch) divides the first
    ///   match. An anchor reads the whole string, also before the place a
    ///   search begins: `^` and `\A` tie a match to the string's start
    ///   alone, so a pattern that begins with one has one match at most,
    ///   and none from a start past 0, and in any other place hold in the
    ///   first search alone, as every match of `^|$` over `ab` is the
    ///   empty piece at 0 and at 2; `$` and `\Z` tie a match to the
    ///   string's end.
    /// - **The next search** begins at the match's end. After an empty
    ///   match it begins at the byte past the character there, one to four
    ///   bytes, one where the bytes are not UTF-8, and there is none past
    ///   the string's end. So the matches do not overlap, and a string of
    ///   `n` bytes has at most `n + 1` of them.
    ///
    /// The matches are PostgreSQL's on the terms `find_batch` states, a
    /// string given up as "The strings given up" there says, with
    /// [`CallError::GaveUp`] at its first search that would walk it. A
    /// search takes no memory: `scratch`, of at least
    /// [`scratch_words`](Regex::scratch_words) of the string's length, is
    /// its only room. Once it has marked there a bit for each position
    /// where a match starts, it keeps those marks between the searches of
    /// the string, so the caller leaves `scratch` alone until the last.
    ///
    /// # The budgets of a string
    ///
    /// The walks forward from the matches' starts to their ends can
    /// overlap: a walk goes on past the match's end while a longer match
    /// may still follow, and may pass the starts of the next matches. So
    /// they share a budget of their own, `(n + 1) * (4 * min(s, 16) + 4)`
    /// steps for a string of `n` bytes, `s` the pattern's size as the
    /// limits of [`new`](Regex::new) measure it. A walk is charged the
    /// bytes it reads and the step at its end, and nothing for its start.
    /// Past this budget the search gives the string up, with
    /// [`CallError::GaveUp`]: the caller then leaves the string to another
    /// way, such as PostgreSQL's own function, which does the same work.
    /// The walks from the literals a match begins with are not charged to
    /// it: they share one walk of the string, as "The bound" says.
    ///
    /// Any pattern of a size up to 16 without `*`, `+` or `{m,}` stays
    /// within the budget, and over ASCII any such pattern up to a size of
    /// 66: its matches are at most `s` characters, so a walk reads at most
    /// `4 * s + 2` bytes and ends. A pattern gives a string up only where
    /// a long branch keeps each walk alive past a short match and fails
    /// late: `x[^y]*z|x` over some 40 `x` and more, whose walks each read
    /// to the string's end for a match of one `x`, or `x{100}z|x` over a
    /// long string of `x`, whose walks read 101 bytes for a match of one.
    /// `x{67}z|x` is the costliest such pattern kept over a string of `x`,
    /// 68 steps a match of one byte; `.{100}|.` is kept, as its matches
    /// take 100 characters each.
    ///
    /// # The budget of a call
    ///
    /// `budget` is the call's, as for `find_batch`: its steps, its units
    /// and its check are those that "The budget of a call" at
    /// [`find_batch`](Regex::find_batch) states; a step is also a byte of
    /// the characters a count passes, and a word of `scratch` cleared for
    /// the marks of the starts or passed looking up them. A caller that
    /// searches several strings gives them all the same budget, which
    /// bounds their work together. The units of a search from a place are:
    /// the count of the characters before the start, made once; the check
    /// of a literal every match holds, made once, from the first search's
    /// place; a search for the literals a match begins with, from one
    /// place to the next; the check of the string's bytes for a byte past
    /// ASCII, made once, before its first walk; a walk of an automaton; the
    /// clearing of the words of the marks or of a division; and a look up
    /// the marks for the next start, or down a division's words for its
    /// next candidate. A unit is
    /// at most one more step than the string has bytes. Where the call's
    /// budget runs out, [`Matches::next_match`] gives
    /// [`CallError::BudgetSpent`]: the matches it gave are PostgreSQL's,
    /// and a search of the string again, with a new budget, begins at the
    /// start, as the work done is lost.
    ///
    /// # The bound
    ///
    /// All the matches of a string of `n` bytes take at most `n + 1` times
    /// a constant of the pattern, in steps and in words of `scratch`: the
    /// count of the characters, the check of a held literal, the check for
    /// a byte past ASCII, the literals a
    /// match begins with and the walks from them, within one walk of the
    /// string over all the searches, and the walk back that marks the
    /// starts, a few walks of the string, with the words of the marks
    /// cleared and passed, twice the string's words; the walks to the ends,
    /// within the budget above and one walk past it; and the divisions of
    /// the matches, each concatenation of the pattern at most three walks
    /// of the bytes the matches take and three steps a match, and twice the
    /// string's words and a word a match.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{CallError, Regex};
    ///
    /// let digits = Regex::new("[0-9]+")?;
    /// let mut scratch = [0; Regex::scratch_words(9)];
    /// let mut budget = u64::MAX;
    /// let mut matches = digits.matches(b"a1b22c333", 0, &mut scratch, &mut budget);
    /// let mut found = Vec::new();
    /// while let Some(answer) = matches.next_match()? {
    ///     found.push(answer.get(0));
    /// }
    /// assert_eq!(found, [Some(1..2), Some(3..5), Some(6..9)]);
    ///
    /// // From the character 1, `é` of two bytes; an empty match steps a
    /// // character.
    /// let none = Regex::new("x*")?;
    /// let mut matches = none.matches("aéb".as_bytes(), 1, &mut scratch, &mut budget);
    /// let mut next = || matches.next_match().map(|found| found.and_then(|answer| answer.get(0)));
    /// assert_eq!((next()?, next()?, next()?), (Some(1..1), Some(3..3), Some(4..4)));
    /// assert_eq!(next()?, None);
    ///
    /// // Each walk from a match of one `x` reads to the end: given up.
    /// let late = Regex::new("x[^y]*z|x")?;
    /// let mut scratch = [0; Regex::scratch_words(64)];
    /// let mut matches = late.matches(&[b'x'; 64], 0, &mut scratch, &mut budget);
    /// while let Ok(Some(_)) = matches.next_match() {}
    /// assert_eq!(matches.next_match(), Err(CallError::GaveUp));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn matches<'a>(
        &'a self,
        haystack: &'a [u8],
        start: usize,
        scratch: &'a mut [u64],
        budget: &'a mut u64,
    ) -> Matches<'a> {
        Matches {
            regex: self,
            hay: haystack,
            scratch,
            budget,
            searching: Searching::new(&self.engine, haystack.len(), start),
        }
    }
}

/// The search of a string's matches one after another, from a start: see
/// [`Regex::matches`]. It owns no memory: the string, the scratch area and
/// the call's budget are its caller's, borrowed for as long as it lives.
///
/// Not an [`Iterator`]: an iterator that gave its error again after a
/// string given up would make `flatten` or `count` never end, and one that
/// ended after it would let `take_while` or `skip` pass over the error as
/// if the string had no more matches. [`next_match`](Matches::next_match)
/// gives the error at each call.
#[derive(Debug)]
pub struct Matches<'a> {
    regex: &'a Regex,
    hay: &'a [u8],
    scratch: &'a mut [u64],
    budget: &'a mut u64,
    searching: Searching,
}

impl Matches<'_> {
    /// The next match with its groups, as [`Regex::matches`] states, or
    /// `None` after the last.
    ///
    /// # Errors
    ///
    /// [`CallError::ScratchTooSmall`] before any work, when the scratch
    /// area is shorter than [`Regex::scratch_words`] of the string's
    /// length; [`CallError::BudgetSpent`] when the call's budget runs out;
    /// [`CallError::GaveUp`] when the string passes its own budget, or is
    /// given up past ASCII (see "The strings given up" at
    /// [`Regex::find_batch`]). After
    /// an error, or after the last match, every later call gives the same.
    pub fn next_match(&mut self) -> Result<Option<Captures>, CallError> {
        // Chosen once a call, the search of a pattern that looks a call
        // out of line on a path marked cold, so that the choice, a test
        // and a branch, changes nothing in the code of the search of a
        // pattern that does not look.
        if self.regex.engine.looks() {
            core::hint::cold_path();
            return self.next_looking();
        }
        self.next_of::<false>()
    }

    /// [`next_of`](Matches::next_of) for a pattern that looks
    /// ([`Engine::looks`](search::Engine::looks)), out of line.
    #[inline(never)]
    fn next_looking(&mut self) -> Result<Option<Captures>, CallError> {
        self.next_of::<true>()
    }

    /// The next match by the search of a pattern that `LOOKS` or of one
    /// that does not.
    #[inline(always)]
    fn next_of<const LOOKS: bool>(&mut self) -> Result<Option<Captures>, CallError> {
        let regex = self.regex;
        regex.engine.next_match::<LOOKS>(
            self.hay,
            &mut self.searching,
            self.scratch,
            self.budget,
            |hay, scratch, budget| regex.find(hay, scratch, budget),
        )
    }
}

#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests;
