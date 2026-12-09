//! The replacement: the string `regexp_replace` returns for a string, its
//! match and a replacement text, without flags or with every match
//! replaced.

use crate::Regex;
use crate::search::{CallError, Captures, charge, charge_steps, check};

/// A part of a replacement: bytes of its text, or the piece of a group,
/// 0 for the whole match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Text { start: usize, end: usize },
    Group(usize),
}

#[cfg(test)]
std::thread_local! {
    /// The parts of a replacement a sizing or a write visited on this
    /// thread, and the bytes of the pieces it gave, for the tests of what
    /// a call does before its budget or its buffer stops it.
    static VISITS: core::cell::Cell<(u64, u64)> = const { core::cell::Cell::new((0, 0)) };
}

/// The parts visited and the bytes given on this thread so far.
#[cfg(test)]
pub(crate) fn visits() -> (u64, u64) {
    VISITS.with(core::cell::Cell::get)
}

/// Adds bytes of the text, joined to bytes of the text right before.
fn push_text(parts: &mut Vec<Part>, start: usize, end: usize) {
    if start == end {
        return;
    }
    if let Some(Part::Text { end: last, .. }) = parts.last_mut()
        && *last == start
    {
        *last = end;
        return;
    }
    parts.push(Part::Text { start, end });
}

/// A replacement text, parsed once, as PostgreSQL's `regexp_replace`
/// reads it.
///
/// For a string the pattern does not match, `regexp_replace` returns the
/// string itself; for one it matches, the part before the match, the
/// replacement, and the part after it. Over the matches of a pattern
/// compiled without regard to case (see
/// [`Regex::with_options`](crate::Regex::with_options)), the strings are
/// those `regexp_replace` returns with the flag `i` beside the others,
/// under the collation whose cases the pattern was compiled by; over
/// those of a pattern compiled with classes, those it returns under the
/// collation whose classes the pattern was compiled by.
///
/// In the text, `\1` to `\9` stand for the piece of that group, and for
/// nothing when the pattern has no such group; `\&` stands for the whole
/// match; `\\` for one `\`; and a `\` before any other character, or at
/// the end, is itself, the character after it read in its turn: `\0` is
/// `\0`, and `\10` is group 1 then `0`. Every text is a replacement, so
/// making one cannot fail.
///
/// A replacement is read-only: it serves any number of calls, from
/// several threads at once, with any compiled pattern, and a call takes
/// no memory. A batch is replaced in two calls over the strings and the
/// answers [`Regex::find_batch`](crate::Regex::find_batch) gave for them:
/// [`length`](Replacement::length) gives the bytes of all the replaced
/// strings, so that the caller can give a buffer of that size, and
/// [`write`](Replacement::write), given that length, writes them into it
/// one after another. For one string,
/// [`replace_every`](Replacement::replace_every) gives the string with
/// every match from a start replaced, a piece at a time, as
/// `regexp_replace` with the flag `g` returns it. Each call works within a
/// budget of steps, as `find_batch` does.
///
/// # Examples
///
/// ```
/// use pg_regex::{Captures, Regex, Replacement};
///
/// let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
/// let addresses: [&[u8]; 2] = [b"http://www.example.com/a", b"ftp://x/"];
/// let mut scratch = vec![0; Regex::scratch_words(24)];
/// let mut answers = [Captures::default(); 2];
/// let mut budget = u64::MAX;
/// domain.find_batch(&addresses, &mut scratch, &mut answers, &mut budget)?;
///
/// let first = Replacement::new(r"\1");
/// // The sizing's steps, which its write takes again.
/// let mut sizing = 1_000;
/// let (length, measured) = first.length(&addresses, &answers, &mut sizing)?;
/// assert_eq!((length, measured), (19, 2));
/// let mut writing = 1_000 - sizing;
/// let mut buffer = vec![0; length];
/// let mut ends = [0; 2];
/// first.write(&addresses, &answers, length, &mut buffer, &mut ends, &mut writing)?;
/// assert_eq!(writing, 0);
/// assert_eq!(&buffer[..ends[0]], b"example.com");
/// // No match: the string itself.
/// assert_eq!(&buffer[ends[0]..ends[1]], b"ftp://x/");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct Replacement {
    text: Box<[u8]>,
    parts: Box<[Part]>,
    /// The parts that are references to groups.
    groups: usize,
}

impl Replacement {
    /// The bytes of memory the replacement holds beside the value itself:
    /// its text and its parts, which grow with the text's length.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::Replacement;
    ///
    /// let short = Replacement::new(r"\1");
    /// let long = Replacement::new(&r"x\1".repeat(100));
    /// assert!(short.memory_usage() > 0);
    /// assert!(long.memory_usage() > short.memory_usage());
    /// ```
    #[must_use]
    pub fn memory_usage(&self) -> usize {
        self.text.len() + size_of_val(&*self.parts)
    }

    /// The replacement of `text`, read as PostgreSQL reads it.
    #[must_use]
    pub fn new(text: &str) -> Replacement {
        Replacement::read(text)
    }

    /// The reading of [`new`](Replacement::new), a function of its own as
    /// cargo-mutants mutates no function named `new`.
    fn read(text: &str) -> Replacement {
        let bytes = text.as_bytes();
        let mut parts = Vec::new();
        let mut at = 0;
        // A `\` is a byte that no byte of a character of several bytes
        // equals, so the text is read a byte at a time.
        while let Some(found) = bytes[at..].iter().position(|&byte| byte == b'\\') {
            let slash = at + found;
            push_text(&mut parts, at, slash);
            at = match bytes.get(slash + 1) {
                Some(&digit @ b'1'..=b'9') => {
                    parts.push(Part::Group(usize::from(digit - b'0')));
                    slash + 2
                }
                Some(b'&') => {
                    parts.push(Part::Group(0));
                    slash + 2
                }
                // One `\`, the first of the two.
                Some(b'\\') => {
                    push_text(&mut parts, slash, slash + 1);
                    slash + 2
                }
                // The `\` itself; what follows is read in its turn.
                _ => {
                    push_text(&mut parts, slash, slash + 1);
                    slash + 1
                }
            };
        }
        push_text(&mut parts, at, bytes.len());
        let groups = parts
            .iter()
            .filter(|part| matches!(part, Part::Group(_)))
            .count();
        Replacement {
            text: bytes.into(),
            parts: parts.into(),
            groups,
        }
    }

    /// The parts of the replacement, each a step for a string matched.
    #[cfg(any(test, feature = "model"))]
    pub(crate) fn parts(&self) -> usize {
        self.parts.len()
    }

    /// Gives `emit` the pieces of the string `regexp_replace` returns for
    /// `hay` and its answer, in order: the string itself without a match;
    /// else the bytes before the match, the replacement, the bytes after.
    /// An answer that is not one of `hay`'s, its bounds past the string,
    /// gives the string itself, and a group's piece past it nothing.
    /// The first error of the budget or of `emit` ends the string. The
    /// string's step, each part's and each piece that is not empty are
    /// units, a piece a step a byte: `CHECKED`, each is checked against
    /// the call's `budget` and charged to it; else their steps are added
    /// to `budget`, a count of them that the caller charges, up to the
    /// piece `emit` failed on.
    fn pieces<const CHECKED: bool>(
        &self,
        hay: &[u8],
        answer: &Captures,
        budget: &mut u64,
        mut emit: impl FnMut(&[u8]) -> Result<(), CallError>,
    ) -> Result<(), CallError> {
        let whole = answer
            .get(0)
            .filter(|range| range.end <= hay.len() && range.start <= range.end);
        step::<CHECKED>(budget)?;
        let Some(whole) = whole else {
            return piece::<CHECKED>(hay, budget, &mut emit);
        };
        piece::<CHECKED>(&hay[..whole.start], budget, &mut emit)?;
        for part in &self.parts {
            #[cfg(test)]
            VISITS.with(|visits| visits.set((visits.get().0 + 1, visits.get().1)));
            step::<CHECKED>(budget)?;
            match *part {
                Part::Text { start, end } => {
                    piece::<CHECKED>(&self.text[start..end], budget, &mut emit)?;
                }
                Part::Group(group) => {
                    if let Some(bytes) = answer.get(group).and_then(|range| hay.get(range)) {
                        piece::<CHECKED>(bytes, budget, &mut emit)?;
                    }
                }
            }
        }
        piece::<CHECKED>(&hay[whole.end..], budget, &mut emit)
    }

    /// The most steps the replaced string of a string of `length` bytes
    /// takes, known without a visit of the parts: its step and a step a
    /// part, and its bytes, at most the string's, the replacement's text
    /// and, for each reference to a group, the string again. In `u128`,
    /// which no such sum passes, and which no budget of `u64` covers
    /// where it passes `u64`.
    fn most_steps(&self, length: usize) -> u128 {
        (self.groups as u128 + 1) * length as u128
            + self.text.len() as u128
            + self.parts.len() as u128
            + 1
    }

    /// The bytes of the strings `regexp_replace` returns for `haystacks`
    /// and their answers, as [`write`](Replacement::write) writes them, at
    /// most `usize::MAX`, which no buffer reaches; and the count of the
    /// strings measured, from the first, all of them unless `budget` runs
    /// out first.
    ///
    /// `answers[i]` is the answer of `haystacks[i]`, as
    /// [`Regex::find_batch`](crate::Regex::find_batch) gives it; an answer
    /// of another string gives strings of no meaning, but the call does not
    /// panic. Its steps grow at most as the bytes of the replaced strings
    /// and the strings times a constant of the replacement.
    ///
    /// # The budget of a call
    ///
    /// The call measures within `budget` steps, which it lessens by the
    /// steps it does, as [`Regex::find_batch`](crate::Regex::find_batch)
    /// does. Its steps are a step a string, a step a part of the
    /// replacement for a string matched (a run of its text, or a reference
    /// to a group), and a step a byte of the replaced strings. Its units
    /// are the step of a string, the step of a part, and the bytes of a
    /// piece of a replaced string that is not empty: the bytes before the
    /// match, a run of the text, a group's piece, the bytes after it, or
    /// the string itself without a match. The budget is checked before each
    /// unit, and the unit does not start where nothing is left; its steps
    /// are charged after it. A piece of no bytes is no unit, so no check
    /// comes after the last step of a call. Before it visits a part of a
    /// string the call knows the most steps the string can take: its step
    /// and a step a part, and its bytes, at most the string's, the
    /// replacement's text and the string again for each reference to a
    /// group. Where what is left covers them, it checks the budget once for
    /// the string and charges the steps it took together, as none of its
    /// units could find the budget spent. So the call does at most its
    /// budget and one unit, a unit at
    /// most the larger of one more step than the longest string has bytes
    /// and the replacement's longest run of text; and a budget of at least
    /// the call's steps measures every string. The
    /// length is then that of the strings measured, and a caller measures
    /// the rest with a new budget, from the first string not measured: the
    /// work done on that string is lost, as for `find_batch`.
    ///
    /// [`write`](Replacement::write) charges its copies the same steps, so
    /// that the write of the strings measured, given what this call found,
    /// takes the steps this call took.
    ///
    /// # Errors
    ///
    /// [`CallError::TooFewSlots`] when `answers` has fewer slots than
    /// `haystacks` has strings, and [`CallError::GaveUp`] at an answer of a
    /// string given up (see "The strings given up" at
    /// [`Regex::find_batch`](crate::Regex::find_batch)), which is no answer
    /// to size: a caller sizes the answers of the strings it keeps.
    pub fn length(
        &self,
        haystacks: &[&[u8]],
        answers: &[Captures],
        budget: &mut u64,
    ) -> Result<(usize, usize), CallError> {
        if answers.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        let mut length: usize = 0;
        for (count, (hay, answer)) in haystacks.iter().zip(answers).enumerate() {
            // An answer given up is no answer of the crate to size.
            answer.matched()?;
            let mut one: u64 = 0;
            let mut add = |piece: &[u8]| {
                one = one.saturating_add(piece.len() as u64);
                Ok(())
            };
            // Where the most steps of the string, known before a part is
            // visited, fit what is left, no unit could find the budget
            // spent: none is checked, and the steps are charged together.
            if self.most_steps(hay.len()) <= u128::from(*budget) {
                let mut steps = 0;
                self.pieces::<false>(hay, answer, &mut steps, &mut add)?;
                charge_steps(budget, steps);
            } else if self.pieces::<true>(hay, answer, budget, &mut add).is_err() {
                return Ok((length, count));
            }
            length = length.saturating_add(usize::try_from(one).unwrap_or(usize::MAX));
        }
        Ok((length, haystacks.len()))
    }

    /// Writes the strings `regexp_replace` returns for `haystacks` and
    /// their answers into `buffer`, one after another from its start, and
    /// the end of each, in bytes from the buffer's start, into the slot of
    /// `ends` of the same index; the buffer's bytes past the last end are
    /// left as they were.
    ///
    /// `answers[i]` is the answer of `haystacks[i]`, as for
    /// [`length`](Replacement::length), and `length` the length that call
    /// found for the same strings and answers. The call checks `buffer`
    /// against `length` before it writes a byte, and each piece against
    /// what is left of the buffer as it copies it. So, given the length its
    /// sizing found, a buffer shorter than that length is left untouched;
    /// given another length, the call may write a part of the strings
    /// before its error, and never writes past the buffer. Its steps grow
    /// at most as the bytes written and the strings times a constant of
    /// the replacement.
    ///
    /// # The budget of a call
    ///
    /// The call writes within `budget` steps, which it lessens, with the
    /// steps and the units of [`length`](Replacement::length), its copies
    /// a step a byte: a write given the length and the budget its sizing
    /// found and took, over the same strings and answers, takes the same
    /// steps, and so writes every string. Where what is left covers the
    /// most steps the call can take, a step a string and a step a part of
    /// the replacement for each, and a step a byte of `buffer`, which holds
    /// every byte it writes, the call checks the budget once, before the
    /// first string, and charges the steps it took after the last. A piece
    /// past the buffer, which only a length other than the sizing's
    /// brings, then ends the call as it ends a write that checks each
    /// unit: the steps before that piece charged, and
    /// [`CallError::BudgetSpent`] where they reach the budget, else
    /// [`CallError::BufferTooSmall`].
    ///
    /// # Errors
    ///
    /// [`CallError::TooFewSlots`] when `answers` or `ends` has fewer slots
    /// than `haystacks` has strings, and [`CallError::BufferTooSmall`]
    /// when `buffer` is shorter than `length`: the call then writes
    /// nothing. [`CallError::BufferTooSmall`] also when a piece does not
    /// fit what is left of the buffer, and [`CallError::BudgetSpent`] when
    /// the budget runs out before the last string is written, as can
    /// happen only with a length or a budget other than its sizing's: the
    /// buffer and the ends of the strings before may then hold a part of
    /// the answer. [`CallError::GaveUp`] at an answer of a string given up,
    /// which its sizing fails on too, the strings before it written.
    pub fn write(
        &self,
        haystacks: &[&[u8]],
        answers: &[Captures],
        length: usize,
        buffer: &mut [u8],
        ends: &mut [usize],
        budget: &mut u64,
    ) -> Result<(), CallError> {
        if answers.len() < haystacks.len() || ends.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        if buffer.len() < length {
            return Err(CallError::BufferTooSmall);
        }
        // The most steps the call can take, a step a string and a step a
        // part of each, and a step a byte of the buffer, which holds every
        // byte it writes: where the budget left covers them, no unit could
        // find it spent, and none is checked.
        let strings = haystacks.len() as u64;
        let most = strings
            .checked_mul(self.parts.len() as u64 + 1)
            .and_then(|most| most.checked_add(buffer.len() as u64));
        if most.is_some_and(|most| most <= *budget) {
            let mut steps = 0;
            let copied = self.copies::<false>(haystacks, answers, buffer, ends, &mut steps);
            // A piece past the buffer, as arguments other than the
            // sizing's can bring, ends it with the steps before that piece
            // counted, which never pass the budget: a write that checks
            // each unit charges the same, and fails there too, or, where
            // they reach the budget, finds it spent at that piece first.
            let spent = copied == Err(CallError::BufferTooSmall) && steps >= *budget;
            charge_steps(budget, steps);
            return if spent {
                Err(CallError::BudgetSpent)
            } else {
                copied
            };
        }
        self.copies::<true>(haystacks, answers, buffer, ends, budget)
    }

    /// The copies of [`write`](Replacement::write), its arguments
    /// checked: the strings written one after another from the buffer's
    /// start, each unit, as [`pieces`](Replacement::pieces) has it,
    /// checked and charged to `budget`, `CHECKED`, or its steps added to
    /// it.
    fn copies<const CHECKED: bool>(
        &self,
        haystacks: &[&[u8]],
        answers: &[Captures],
        buffer: &mut [u8],
        ends: &mut [usize],
        budget: &mut u64,
    ) -> Result<(), CallError> {
        let mut written = 0;
        for ((hay, answer), end) in haystacks.iter().zip(answers).zip(ends) {
            // An answer given up is no answer of the crate to write.
            answer.matched()?;
            let copy = |piece: &[u8]| {
                // Within the buffer, as `written` is: no sum overflows.
                let place = buffer
                    .get_mut(written..written + piece.len())
                    .ok_or(CallError::BufferTooSmall)?;
                place.copy_from_slice(piece);
                written += piece.len();
                Ok(())
            };
            self.pieces::<CHECKED>(hay, answer, budget, copy)?;
            *end = written;
        }
        Ok(())
    }

    /// Gives `emit`, a piece at a time and in order, the string
    /// `regexp_replace` returns for `haystack` with every match of `regex`
    /// from its character `start` on replaced, as with the flag `g` or a
    /// count of 0, and `i` for a pattern compiled without regard to case,
    /// under the collation of its classes for one compiled with classes:
    /// the bytes before the first match, those before the start among
    /// them; the replacement of each match, read for that match as for the
    /// first; the bytes between the matches; and the bytes after the last.
    /// The matches are those [`Regex::matches`](crate::Regex::matches)
    /// gives, on its terms and over `scratch`, the call's only room: an
    /// anchor reads the whole string, also before the start, so `^`
    /// replaces nothing from a start past 0. A string with no match from
    /// the start, as from a start past its end, is given whole.
    ///
    /// The call takes no memory and writes no buffer. A caller that keeps
    /// the string calls it twice: once to count the bytes of the pieces,
    /// and once to copy them into memory of that size. The two calls, over
    /// the same string, start, pattern and replacement, give the same
    /// pieces and take the same steps, whatever `scratch` held, so the
    /// second needs no more budget than the first took.
    ///
    /// # The budgets of a string
    ///
    /// The search of the matches keeps the string's budget of its walks,
    /// as "The budgets of a string" at `Regex::matches` states. The
    /// replacement has a budget of its own: each match costs a step, and a
    /// step for each part of the replacement, a run of its text or a
    /// reference to a group, whatever the part gives. The matches of a
    /// string of `n` bytes share `64 * (n + 1) + p` of these steps, `p` the
    /// replacement's parts, so that the replacement of one match always
    /// fits. A string has at most `n + 1` matches, so a replacement of up
    /// to 63 parts never passes this budget. One of more passes it only
    /// where the matches are many: those after the first take more than
    /// `64 * n + 63` steps. So 2 000 `\2` replace one match of any string,
    /// and `(x)(y*)` over 1 000 `x` with them, 2 001 parts a match of one
    /// byte that write nothing, is given up after 33 matches. The budget is
    /// checked before each match's replacement, which does not start past
    /// it. Past either budget the call gives the string up, with
    /// [`CallError::GaveUp`].
    ///
    /// # The budget of a call
    ///
    /// `budget` is the call's, as for `Regex::matches`, whose units the
    /// search does. The replacement adds the units of
    /// [`length`](Replacement::length): the step of each match and of each
    /// part of its replacement, and the bytes of each piece given that is
    /// not empty, a step a byte: the bytes before a match, a run of the
    /// text, a group's piece, or the bytes after the last match. The budget
    /// is checked before each unit and charged after it, and a piece of no
    /// bytes is no unit. So the call does at most its budget and one unit, a
    /// unit at most the larger of one more step than the string has bytes
    /// and the replacement's longest run of text, and a budget of at least
    /// the call's steps finishes the string. A caller that replaces several
    /// strings gives them all the same budget. Where it runs out, the call
    /// gives [`CallError::BudgetSpent`]: the work done is lost, and a call
    /// again, with a new budget, begins at the start.
    ///
    /// # The bound
    ///
    /// The steps and the words of the scratch area of a call over a string
    /// of `n` bytes are those of its matches, within the bound at
    /// `Regex::matches`; a step a match and a step a part, at most
    /// `64 * (n + 1) + p`; and a step a byte given.
    ///
    /// # Errors
    ///
    /// [`CallError::ScratchTooSmall`] when `scratch` is shorter than
    /// [`Regex::scratch_words`](crate::Regex::scratch_words) of the
    /// string's length: the call then gives no piece.
    /// [`CallError::GaveUp`] past a budget of the string, or for a string
    /// the search gives up past ASCII (see "The strings given up" at
    /// [`Regex::find_batch`](crate::Regex::find_batch)), and
    /// [`CallError::BudgetSpent`] when the call's budget runs out: the
    /// pieces given before have no meaning.
    ///
    /// # Examples
    ///
    /// ```
    /// use pg_regex::{CallError, Regex, Replacement};
    ///
    /// // `regexp_replace('a1b22c333', '[0-9]+', '<\&>', 'g')`.
    /// let digits = Regex::new("[0-9]+")?;
    /// let marked = Replacement::new(r"<\&>");
    /// let hay = b"a1b22c333";
    /// let mut scratch = [0; Regex::scratch_words(9)];
    ///
    /// // One call counts the bytes; one copies them, within the steps the
    /// // first took.
    /// let mut counting = u64::MAX;
    /// let mut length = 0;
    /// marked.replace_every(&digits, hay, 0, &mut scratch, &mut counting, |piece| {
    ///     length += piece.len();
    /// })?;
    /// let mut copying = u64::MAX - counting;
    /// let mut replaced = Vec::with_capacity(length);
    /// marked.replace_every(&digits, hay, 0, &mut scratch, &mut copying, |piece| {
    ///     replaced.extend_from_slice(piece);
    /// })?;
    /// assert_eq!((&replaced[..], copying), (&b"a<1>b<22>c<333>"[..], 0));
    ///
    /// // From the character 3, the first `2`; past the end, the string.
    /// let mut from = |start| {
    ///     let mut out = Vec::new();
    ///     let mut budget = u64::MAX;
    ///     let piece = |piece: &[u8]| out.extend_from_slice(piece);
    ///     marked.replace_every(&digits, hay, start, &mut scratch, &mut budget, piece)?;
    ///     Ok::<_, CallError>(out)
    /// };
    /// assert_eq!(from(3)?, b"a1b<22>c<333>");
    /// assert_eq!(from(10)?, hay);
    ///
    /// // 2 001 parts a match of one byte: the string given up.
    /// let pairs = Regex::new("(x)(y*)")?;
    /// let many = Replacement::new(&r"\2".repeat(2000));
    /// let mut scratch = [0; Regex::scratch_words(1000)];
    /// let given_up = many.replace_every(&pairs, &[b'x'; 1000], 0, &mut scratch, &mut u64::MAX, |_| {});
    /// assert_eq!(given_up, Err(CallError::GaveUp));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn replace_every(
        &self,
        regex: &Regex,
        haystack: &[u8],
        start: usize,
        scratch: &mut [u64],
        budget: &mut u64,
        mut emit: impl FnMut(&[u8]),
    ) -> Result<(), CallError> {
        let mut emit = |bytes: &[u8]| {
            emit(bytes);
            Ok(())
        };
        // The budget of the replacement: a step a match and one a part,
        // 64 a byte and one, and room for one match's parts.
        let parts = self.parts.len() as u64;
        let each = parts + 1;
        let mut replacing = (haystack.len() as u64 + 1)
            .saturating_mul(64)
            .saturating_add(parts);
        let mut matches = regex.matches(haystack, start, scratch, budget);
        let mut copied = 0;
        while let Some(answer) = matches.next_match()? {
            // No check of the call's budget: giving up does no step.
            replacing = replacing.checked_sub(each).ok_or(CallError::GaveUp)?;
            let Some(whole) = answer.get(0) else {
                break;
            };
            let budget = &mut *matches.budget;
            check(budget)?;
            charge(budget, 1);
            // The match is at or after the place of its search, the end of
            // the one before.
            piece::<true>(&haystack[copied..whole.start], budget, &mut emit)?;
            // The loop of the parts of `pieces`, written again: shared, it
            // changed the machine code of `length` and `write`.
            for part in &self.parts {
                check(budget)?;
                charge(budget, 1);
                match *part {
                    Part::Text { start, end } => {
                        piece::<true>(&self.text[start..end], budget, &mut emit)?;
                    }
                    Part::Group(group) => {
                        if let Some(bytes) = answer.get(group).and_then(|range| haystack.get(range))
                        {
                            piece::<true>(bytes, budget, &mut emit)?;
                        }
                    }
                }
            }
            copied = whole.end;
        }
        piece::<true>(&haystack[copied..], matches.budget, &mut emit)
    }
}

/// The step of a string or of a part, a unit: `CHECKED`, checked against
/// the call's `budget` and charged to it; else added to `budget`, a count.
fn step<const CHECKED: bool>(budget: &mut u64) -> Result<(), CallError> {
    if CHECKED {
        check(budget)?;
        charge(budget, 1);
    } else {
        *budget += 1;
    }
    Ok(())
}

/// Gives `emit` one piece of a replaced string, a unit of a step a byte
/// once given: `CHECKED`, checked against the call's `budget` and charged
/// to it; else added to `budget`, a count. A piece of no bytes does no
/// step and is no unit.
fn piece<const CHECKED: bool>(
    bytes: &[u8],
    budget: &mut u64,
    emit: &mut impl FnMut(&[u8]) -> Result<(), CallError>,
) -> Result<(), CallError> {
    if bytes.is_empty() {
        return Ok(());
    }
    if CHECKED {
        check(budget)?;
    }
    emit(bytes)?;
    #[cfg(test)]
    VISITS.with(|visits| visits.set((visits.get().0, visits.get().1 + bytes.len() as u64)));
    if CHECKED {
        charge(budget, bytes.len());
    } else {
        *budget += bytes.len() as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Replacement;
    use crate::{CallError, Captures, Regex};

    /// A replacement's memory is that of its text and its parts, exactly.
    #[test]
    fn the_memory_of_a_replacement() {
        assert_eq!(Replacement::new("").memory_usage(), 0);
        // The text and two parts: a piece of the text and group 1.
        assert_eq!(
            Replacement::new(r"x\1").memory_usage(),
            3 + 2 * size_of::<super::Part>()
        );
    }

    /// The strings written for `haystacks` matched by `pattern`, its length
    /// asked first.
    fn written(pattern: &str, replacement: &str, haystacks: &[&[u8]]) -> Vec<Vec<u8>> {
        let regex = Regex::new(pattern).expect("a pattern the crate takes");
        let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
        let mut scratch = vec![0; Regex::scratch_words(longest)];
        let mut answers = vec![Captures::default(); haystacks.len()];
        regex
            .find_batch(haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(replacement);
        let (length, _) = replacement
            .length(haystacks, &answers, &mut { u64::MAX })
            .expect("slots enough");
        let mut buffer = vec![0; length];
        let mut ends = vec![0; haystacks.len()];
        replacement
            .write(haystacks, &answers, length, &mut buffer, &mut ends, &mut {
                u64::MAX
            })
            .expect("a buffer of the length");
        assert_eq!(ends.last().copied().unwrap_or(0), length);
        let mut start = 0;
        ends.iter()
            .map(|&end| {
                let string = buffer[start..end].to_vec();
                start = end;
                string
            })
            .collect()
    }

    /// Each escape, over `xaby`, whose match is `ab`, group 1 `a` and group
    /// 2 `b`.
    #[test]
    fn each_escape() {
        for (replacement, expected) in [
            (r"\1", "xay"),
            (r"\2\1", "xbay"),
            (r"[\&]", "x[ab]y"),
            (r"\&\&", "xababy"),
            (r"\\", r"x\y"),
            (r"\\1", r"x\1y"),
            (r"\\\1", r"x\ay"),
            (r"\0", r"x\0y"),
            (r"\9", "xy"),
            (r"\3", "xy"),
            (r"\10", "xa0y"),
            (r"\x", r"x\xy"),
            (r"\é", r"x\éy"),
            ("a\\", "xa\\y"),
            ("\\", "x\\y"),
            ("", "xy"),
            ("é€😀", "xé€😀y"),
        ] {
            assert_eq!(
                written("(a)(b)", replacement, &[b"xaby"]),
                [expected.as_bytes()],
                "{replacement:?}"
            );
        }
    }

    /// Without a match the string itself; a batch writes each string
    /// after the one before.
    #[test]
    fn a_batch_of_strings() {
        let haystacks: [&[u8]; 4] = [b"zz", b"", b"ab", b"aab"];
        assert_eq!(
            written("a(b)", r"<\1>", &haystacks),
            [&b"zz"[..], b"", b"<b>", b"a<b>"]
        );
        // An empty match before the string.
        assert_eq!(written("x*", "-", &[b"ab"]), [b"-ab"]);
    }

    /// Room to spare: the strings are written from the buffer's start,
    /// and the bytes past the last end and the slots past the last string
    /// are left as they were.
    #[test]
    fn room_to_spare() {
        let regex = Regex::new("(b)").expect("a pattern of the forms");
        let haystacks: [&[u8]; 2] = [b"ab", b"c"];
        let mut scratch = [0; 2];
        let mut answers = [Captures::default(); 3];
        regex
            .find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(r"<\1>");
        assert_eq!(
            replacement.length(&haystacks, &answers, &mut { u64::MAX }),
            Ok((5, 2))
        );
        let mut buffer = [b'.'; 8];
        let mut ends = [9; 3];
        replacement
            .write(&haystacks, &answers, 5, &mut buffer, &mut ends, &mut {
                u64::MAX
            })
            .expect("room to spare");
        assert_eq!((&buffer, ends), (b"a<b>c...", [4, 5, 9]));
    }

    /// Answers of other strings give strings of no meaning, but no panic.
    #[test]
    fn answers_of_other_strings() {
        let regex = Regex::new("(a+)(b)").expect("a pattern of the forms");
        let long: &[u8] = b"xxxxaaaab";
        let mut scratch = vec![0; Regex::scratch_words(long.len())];
        let mut answers = [Captures::default()];
        regex
            .find_batch(&[long], &mut scratch, &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(r"\&\1\2");
        for short in [&b""[..], b"ab", b"xxxxa"] {
            let (length, _) = replacement
                .length(&[short], &answers, &mut { u64::MAX })
                .expect("slots enough");
            let mut buffer = vec![0; length];
            replacement
                .write(&[short], &answers, length, &mut buffer, &mut [0], &mut {
                    u64::MAX
                })
                .expect("a buffer of the length");
        }
    }

    /// The most steps of a replaced string, known without a visit of the
    /// parts, past `usize` on any target: `a\1` over a string as long as
    /// `usize` counts, its step and two parts, the string, the three bytes
    /// of the text and the string again for its one reference. Past what
    /// 32 bits hold and past `u64` where `usize` has 64 bits: the same
    /// over 2^40 bytes.
    #[test]
    fn the_most_steps_of_a_string() {
        let replacement = Replacement::new(r"a\1");
        let longest = usize::MAX as u128;
        assert_eq!(replacement.most_steps(usize::MAX), 2 * longest + 6);
        assert!(replacement.most_steps(usize::MAX) > longest);
        #[cfg(target_pointer_width = "64")]
        {
            let most = 3 + (1_u128 << 40) + 3 + (1_u128 << 40);
            assert_eq!(replacement.most_steps(1_usize << 40), most);
            assert!(replacement.most_steps(usize::MAX) > u128::from(u64::MAX));
            let two = Replacement::new(r"\1\2");
            assert!(two.most_steps(usize::MAX / 2 + 1) > u128::from(u64::MAX));
        }
    }

    /// A write whose budget covers its most steps but whose buffer, given
    /// a length other than its sizing's, is too short ends at the piece
    /// past the buffer with the error and the budget a write that checks
    /// each unit leaves, and does not copy again: `x` by `^x` and 1 000
    /// `\&`, given the length 999, a buffer of 999 bytes and the budget
    /// 2 000, its most steps, visits the 1 000 parts once and copies 999
    /// bytes; the steps before the last piece reach the budget, so the
    /// budget is spent, as for a write that checks each unit.
    #[test]
    fn a_covered_write_past_its_buffer() {
        let regex = Regex::new("^x").expect("a pattern of the forms");
        let haystacks: [&[u8]; 1] = [b"x"];
        let mut answers = [Captures::default()];
        regex
            .find_batch(&haystacks, &mut [0], &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(&r"\&".repeat(1000));
        for (budget, error, left) in [
            (2000, CallError::BudgetSpent, 0),
            (u64::MAX, CallError::BufferTooSmall, u64::MAX - 2000),
        ] {
            let mut buffer = vec![b'.'; 999];
            let mut budget = budget;
            let before = super::visits();
            assert_eq!(
                replacement.write(
                    &haystacks,
                    &answers,
                    999,
                    &mut buffer,
                    &mut [9],
                    &mut budget
                ),
                Err(error)
            );
            let after = super::visits();
            assert_eq!((after.0 - before.0, after.1 - before.1), (1000, 999));
            assert_eq!((buffer, budget), (b"x".repeat(999), left));
        }
    }

    /// What a write of `replacement` over `haystacks` matched by `^x`,
    /// given `length`, a buffer of `room` dots, `ends` of 9 and `budget`,
    /// ends with: its result, the budget left, the buffer, the ends, the
    /// steps it charged and the parts and bytes it visited; by `write`,
    /// whose budget covers its most steps here, and by the copies that
    /// check each unit, on the same arguments.
    #[allow(clippy::type_complexity, reason = "the outcome of a test")]
    fn written_both(
        replacement: &str,
        haystacks: &[&[u8]],
        length: usize,
        room: usize,
        budget: u64,
    ) -> [(
        Result<(), CallError>,
        u64,
        Vec<u8>,
        Vec<usize>,
        u64,
        (u64, u64),
    ); 2] {
        let regex = Regex::new("^x").expect("a pattern of the forms");
        let mut answers = vec![Captures::default(); haystacks.len()];
        regex
            .find_batch(haystacks, &mut [0], &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(replacement);
        [false, true].map(|checked| {
            let (mut buffer, mut ends, mut left) =
                (vec![b'.'; room], vec![9; haystacks.len()], budget);
            let before = super::visits();
            let (done, count) = crate::count::counted(|| {
                if checked {
                    replacement.copies::<true>(
                        haystacks,
                        &answers,
                        &mut buffer,
                        &mut ends,
                        &mut left,
                    )
                } else {
                    replacement.write(
                        haystacks,
                        &answers,
                        length,
                        &mut buffer,
                        &mut ends,
                        &mut left,
                    )
                }
            });
            let after = super::visits();
            let visits = (after.0 - before.0, after.1 - before.1);
            (done, left, buffer, ends, count.steps, visits)
        })
    }

    /// A covered write that fails at the tail of its second string: `x`
    /// and `xy` by `^x` and `a`, whose strings are `a` and `ay`, given the
    /// length 2 and a buffer of 2 bytes. The first string's end is set,
    /// the second's left; `y` does not fit, after the steps of both
    /// strings, both parts and both `a`, 6, which a write that checks each
    /// unit charges and ends at the same way.
    #[test]
    fn a_covered_write_past_its_buffer_in_a_tail() {
        let [covered, checked] = written_both("a", &[b"x", b"xy"], 2, 2, 100);
        assert_eq!(
            covered,
            (
                Err(CallError::BufferTooSmall),
                94,
                b"aa".to_vec(),
                vec![1, 9],
                6,
                (2, 2)
            )
        );
        assert_eq!(checked, covered);
    }

    /// Both limits at once, a budget left: `x` and `x` by `^x` and
    /// `abcd`, given the length 6, a buffer of 6 bytes and the budget 10,
    /// its most steps. The first `abcd` and its end are written; the
    /// second does not fit, after 8 steps, the strings' and the parts'
    /// four and the first piece's four, so 2 are left, as a write that
    /// checks each unit leaves them.
    #[test]
    fn a_covered_write_past_its_buffer_with_budget_left() {
        let [covered, checked] = written_both("abcd", &[b"x", b"x"], 6, 6, 10);
        assert_eq!(
            covered,
            (
                Err(CallError::BufferTooSmall),
                2,
                b"abcd..".to_vec(),
                vec![4, 9],
                8,
                (2, 4)
            )
        );
        assert_eq!(checked, covered);
    }

    /// A buffer or slots too short: an error, and nothing written.
    #[test]
    fn room_too_small() {
        let regex = Regex::new("(a)").expect("a pattern of the forms");
        let haystacks: [&[u8]; 2] = [b"a", b"ba"];
        let mut scratch = [0; 1];
        let mut answers = [Captures::default(); 2];
        regex
            .find_batch(&haystacks, &mut scratch, &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(r"\1\1");
        assert_eq!(
            replacement.length(&haystacks, &answers, &mut { u64::MAX }),
            Ok((5, 2))
        );
        assert_eq!(
            replacement.length(&haystacks, &answers[..1], &mut { u64::MAX }),
            Err(CallError::TooFewSlots)
        );
        let mut buffer = [7; 4];
        let mut ends = [9; 2];
        let mut budget = u64::MAX;
        assert_eq!(
            replacement.write(&haystacks, &answers, 5, &mut buffer, &mut ends, &mut budget),
            Err(CallError::BufferTooSmall)
        );
        assert_eq!((buffer, ends, budget), ([7; 4], [9; 2], u64::MAX));
        let mut buffer = [7; 5];
        for (answers, slots) in [(&answers[..], 1), (&answers[..1], 2)] {
            assert_eq!(
                replacement.write(
                    &haystacks,
                    answers,
                    5,
                    &mut buffer,
                    &mut ends[..slots],
                    &mut budget
                ),
                Err(CallError::TooFewSlots)
            );
        }
        assert_eq!((buffer, ends, budget), ([7; 5], [9; 2], u64::MAX));
        assert_eq!(
            CallError::BufferTooSmall.to_string(),
            "a buffer shorter than the replaced strings"
        );
    }

    /// A write given a length other than its sizing's checks each piece
    /// against the buffer as it copies it: `x` by `^x` and `a\&`, whose
    /// string is `ax`, given the length 1 and a buffer of one byte, writes
    /// `a` and fails before `x`, the byte past the buffer untouched. Its
    /// error and the budget it leaves are those of a write that checks
    /// each unit, also where the budget covers its most steps, 4: the
    /// string's step, the two parts and `a`, then `x` past the buffer with
    /// a budget to spare, or the budget spent first at 4.
    #[test]
    fn a_length_not_its_sizings() {
        let regex = Regex::new("^x").expect("a pattern of the forms");
        let haystacks: [&[u8]; 1] = [b"x"];
        let mut answers = [Captures::default()];
        regex
            .find_batch(&haystacks, &mut [0], &mut answers, &mut { u64::MAX })
            .expect("room enough");
        let replacement = Replacement::new(r"a\&");
        assert_eq!(
            replacement.length(&haystacks, &answers, &mut { u64::MAX }),
            Ok((2, 1))
        );
        for (budget, error, left) in [
            (u64::MAX, CallError::BufferTooSmall, u64::MAX - 4),
            (5, CallError::BufferTooSmall, 1),
            (4, CallError::BudgetSpent, 0),
        ] {
            let mut memory = [b'.'; 2];
            let mut ends = [9];
            let mut budget = budget;
            assert_eq!(
                replacement.write(
                    &haystacks,
                    &answers,
                    1,
                    &mut memory[..1],
                    &mut ends,
                    &mut budget
                ),
                Err(error)
            );
            assert_eq!((memory, ends, budget), (*b"a.", [9], left));
        }
        assert_eq!(
            CallError::BudgetSpent.to_string(),
            "the call's budget of steps ran out"
        );
    }
}
