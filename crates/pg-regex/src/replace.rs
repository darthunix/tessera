//! The replacement: the string `regexp_replace` without flags returns for
//! a string, its match and a replacement text.

use crate::search::{CallError, Captures};

/// A part of a replacement: bytes of its text, or the piece of a group,
/// 0 for the whole match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Text { start: usize, end: usize },
    Group(usize),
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
/// replacement, and the part after it.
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
/// [`write`](Replacement::write) writes them into it one after another.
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
/// domain.find_batch(&addresses, &mut scratch, &mut answers)?;
///
/// let first = Replacement::new(r"\1");
/// let mut buffer = vec![0; first.length(&addresses, &answers)?];
/// let mut ends = [0; 2];
/// first.write(&addresses, &answers, &mut buffer, &mut ends)?;
/// assert_eq!(&buffer[..ends[0]], b"example.com");
/// // No match: the string itself.
/// assert_eq!(&buffer[ends[0]..ends[1]], b"ftp://x/");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct Replacement {
    text: Box<[u8]>,
    parts: Box<[Part]>,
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
        Replacement {
            text: bytes.into(),
            parts: parts.into(),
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
    fn pieces(&self, hay: &[u8], answer: &Captures, mut emit: impl FnMut(&[u8])) {
        let whole = answer
            .get(0)
            .filter(|range| range.end <= hay.len() && range.start <= range.end);
        let Some(whole) = whole else {
            #[cfg(any(test, feature = "model"))]
            crate::count::add(1, 0);
            emit(hay);
            return;
        };
        #[cfg(any(test, feature = "model"))]
        crate::count::add(1 + self.parts.len(), 0);
        emit(&hay[..whole.start]);
        for part in &self.parts {
            match *part {
                Part::Text { start, end } => emit(&self.text[start..end]),
                Part::Group(group) => {
                    if let Some(piece) = answer.get(group).and_then(|range| hay.get(range)) {
                        emit(piece);
                    }
                }
            }
        }
        emit(&hay[whole.end..]);
    }

    /// The bytes of all the strings `regexp_replace` returns for
    /// `haystacks` and their answers, as [`write`](Replacement::write)
    /// writes them; at most `usize::MAX`, which no buffer reaches.
    ///
    /// `answers[i]` is the answer of `haystacks[i]`, as
    /// [`Regex::find_batch`](crate::Regex::find_batch) gives it; an answer
    /// of another string gives strings of no meaning, but the call does not
    /// panic. Its steps grow at most as the strings times a constant of the
    /// replacement.
    ///
    /// # Errors
    ///
    /// [`CallError::TooFewSlots`] when `answers` has fewer slots than
    /// `haystacks` has strings.
    pub fn length(&self, haystacks: &[&[u8]], answers: &[Captures]) -> Result<usize, CallError> {
        if answers.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        let mut length: usize = 0;
        for (hay, answer) in haystacks.iter().zip(answers) {
            self.pieces(hay, answer, |piece| {
                length = length.saturating_add(piece.len())
            });
        }
        Ok(length)
    }

    /// Writes the strings `regexp_replace` returns for `haystacks` and
    /// their answers into `buffer`, one after another from its start, and
    /// the end of each, in bytes from the buffer's start, into the slot of
    /// `ends` of the same index; the buffer's bytes past the last end are
    /// left as they were.
    ///
    /// `answers[i]` is the answer of `haystacks[i]`, as for
    /// [`length`](Replacement::length). Its steps grow at most as the bytes
    /// written and the strings times a constant of the replacement.
    ///
    /// # Errors
    ///
    /// [`CallError::TooFewSlots`] when `answers` or `ends` has fewer slots
    /// than `haystacks` has strings, and [`CallError::BufferTooSmall`]
    /// when `buffer` is shorter than the [`length`](Replacement::length) of
    /// the replaced strings; the call then writes nothing.
    pub fn write(
        &self,
        haystacks: &[&[u8]],
        answers: &[Captures],
        buffer: &mut [u8],
        ends: &mut [usize],
    ) -> Result<(), CallError> {
        if ends.len() < haystacks.len() {
            return Err(CallError::TooFewSlots);
        }
        if buffer.len() < self.length(haystacks, answers)? {
            return Err(CallError::BufferTooSmall);
        }
        let mut written = 0;
        for ((hay, answer), end) in haystacks.iter().zip(answers).zip(ends) {
            self.pieces(hay, answer, |piece| {
                #[cfg(any(test, feature = "model"))]
                crate::count::add(piece.len(), 0);
                buffer[written..written + piece.len()].copy_from_slice(piece);
                written += piece.len();
            });
            *end = written;
        }
        Ok(())
    }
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
            .find_batch(haystacks, &mut scratch, &mut answers)
            .expect("room enough");
        let replacement = Replacement::new(replacement);
        let length = replacement
            .length(haystacks, &answers)
            .expect("slots enough");
        let mut buffer = vec![0; length];
        let mut ends = vec![0; haystacks.len()];
        replacement
            .write(haystacks, &answers, &mut buffer, &mut ends)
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
            .find_batch(&haystacks, &mut scratch, &mut answers)
            .expect("room enough");
        let replacement = Replacement::new(r"<\1>");
        assert_eq!(replacement.length(&haystacks, &answers), Ok(5));
        let mut buffer = [b'.'; 8];
        let mut ends = [9; 3];
        replacement
            .write(&haystacks, &answers, &mut buffer, &mut ends)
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
            .find_batch(&[long], &mut scratch, &mut answers)
            .expect("room enough");
        let replacement = Replacement::new(r"\&\1\2");
        for short in [&b""[..], b"ab", b"xxxxa"] {
            let length = replacement
                .length(&[short], &answers)
                .expect("slots enough");
            let mut buffer = vec![0; length];
            replacement
                .write(&[short], &answers, &mut buffer, &mut [0])
                .expect("a buffer of the length");
        }
    }

    /// A buffer or slots too short: an error, and nothing written.
    #[test]
    fn room_too_small() {
        let regex = Regex::new("(a)").expect("a pattern of the forms");
        let haystacks: [&[u8]; 2] = [b"a", b"ba"];
        let mut scratch = [0; 1];
        let mut answers = [Captures::default(); 2];
        regex
            .find_batch(&haystacks, &mut scratch, &mut answers)
            .expect("room enough");
        let replacement = Replacement::new(r"\1\1");
        assert_eq!(replacement.length(&haystacks, &answers), Ok(5));
        assert_eq!(
            replacement.length(&haystacks, &answers[..1]),
            Err(CallError::TooFewSlots)
        );
        let mut buffer = [7; 4];
        let mut ends = [9; 2];
        assert_eq!(
            replacement.write(&haystacks, &answers, &mut buffer, &mut ends),
            Err(CallError::BufferTooSmall)
        );
        assert_eq!((buffer, ends), ([7; 4], [9; 2]));
        let mut buffer = [7; 5];
        assert_eq!(
            replacement.write(&haystacks, &answers, &mut buffer, &mut ends[..1]),
            Err(CallError::TooFewSlots)
        );
        assert_eq!(
            replacement.write(&haystacks, &answers[..1], &mut buffer, &mut ends),
            Err(CallError::TooFewSlots)
        );
        assert_eq!((buffer, ends), ([7; 5], [9; 2]));
        assert_eq!(
            CallError::BufferTooSmall.to_string(),
            "a buffer shorter than the replaced strings"
        );
    }
}
