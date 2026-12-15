//! Strings as PostgreSQL's text functions read them, over their bytes:
//! equality of text and of bpchar, the `char(n)` of SQL (trailing spaces
//! not counted),
//! `starts_with`, LIKE of a pattern of literals and `%`, the lengths in
//! characters and in bytes, and the bounds of a piece (`substring`, `left`,
//! `right`, the trims of spaces), which the caller copies.
//!
//! Characters are counted as the strings' encoding counts them: a byte each
//! in a single-byte encoding, or UTF-8 by its lead bytes ([`Chars`]); other
//! multibyte encodings are not taken. A LIKE pattern is
//! matched by its pieces between `%`s: the first against the start, the
//! last against the end, the others found in order between, the first
//! few of them by a substring search of `memchr` made once a pattern; a
//! pattern with
//! `_` or an escape, or with more pieces than [`MAX_PIECES`], is not taken
//! ([`Like::parse`]), and stays with the caller.
//!
//! The batch functions run over the selected rows of a [`Strings`] source:
//! a row whose bytes the source cannot give in place (a compressed or
//! external value) goes to `rest`, for the caller to unpack and hand back
//! as a batch of its own.

use std::fmt;
use std::mem::MaybeUninit;

use crate::{RowMask, RowMaskView, check_rows, ones};
use anyhow::Result;

/// How the strings' encoding counts characters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Chars {
    /// A byte each.
    Bytes,
    /// UTF-8: a character is its lead byte and continuation bytes.
    Utf8,
}

/// An error of a string operation, with the text PostgreSQL gives it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextError {
    /// A substring of negative length.
    NegativeSubstringLength,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("negative substring length not allowed")
    }
}

impl std::error::Error for TextError {}

/// The characters of the bytes: in UTF-8 the bytes that do not continue one.
#[inline]
pub fn char_count(bytes: &[u8], chars: Chars) -> i64 {
    match chars {
        Chars::Bytes => bytes.len() as i64,
        Chars::Utf8 => bytes.iter().filter(|&&byte| byte & 0xC0 != 0x80).count() as i64,
    }
}

/// A UTF-8 character's length by its lead byte, as `pg_utf_mblen`.
#[inline(always)]
const fn utf8_length(lead: u8) -> usize {
    if lead & 0x80 == 0 {
        1
    } else if lead & 0xE0 == 0xC0 {
        2
    } else if lead & 0xF0 == 0xE0 {
        3
    } else if lead & 0xF8 == 0xF0 {
        4
    } else {
        1
    }
}

/// The byte offset past the first `n` characters of the bytes, at most
/// their length; 0 for `n` of 0 or less.
#[inline]
pub fn char_offset(bytes: &[u8], n: i64, chars: Chars) -> usize {
    match chars {
        Chars::Bytes => n.clamp(0, bytes.len() as i64) as usize,
        Chars::Utf8 => {
            let mut offset = 0;
            let mut left = n;
            while left > 0 && offset < bytes.len() {
                offset += utf8_length(bytes[offset]);
                left -= 1;
            }
            offset.min(bytes.len())
        }
    }
}

/// A bpchar's bytes without its trailing spaces, as PostgreSQL's `bcTruelen`
/// counts them.
#[inline]
pub fn bpchar_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .rposition(|&byte| byte != b' ')
        .map_or(0, |at| at + 1)
}

/// The first place of `needle` in `haystack`, inlined into the match: the
/// search of an inner piece past the first [`SEARCHERS`].
#[inline(always)]
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let Some((&first, rest)) = needle.split_first() else {
        return Some(0);
    };
    let last = haystack.len().checked_sub(needle.len())?;
    let mut from = 0;
    while from <= last {
        let at = from + memchr::memchr(first, &haystack[from..=last])?;
        if &haystack[at + 1..at + needle.len()] == rest {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// The most pieces between `%`s a LIKE pattern [`Like::parse`] takes.
pub const MAX_PIECES: usize = 32;

/// The non-empty inner pieces of a pattern found by a searcher of
/// `memchr::memmem` made once a pattern, which over a string long enough
/// for its vectors looks for a pair of the piece's rare bytes; those
/// after them by [`find`].
const SEARCHERS: usize = 4;

/// A LIKE pattern of literals and `%`: its pieces, and whether the first
/// is anchored at the start and the last at the end.
#[derive(Clone, Debug)]
pub struct Like<'p> {
    pattern: &'p [u8],
    /// No `%`: the string equals the pattern.
    exact: bool,
    start: bool,
    end: bool,
    count: usize,
    pieces: [(u32, u32); MAX_PIECES],
    /// The searchers of the first non-empty inner pieces, by their place
    /// among them, made only for a pattern that has one: out of line, so
    /// that a pattern that searches nothing costs no more than before.
    finders: Option<Box<[Option<memchr::memmem::Finder<'p>>; SEARCHERS]>>,
}

impl<'p> Like<'p> {
    /// The pieces of a pattern, or `None` for one with `_` or an escape,
    /// with more than [`MAX_PIECES`] pieces, or of more bytes than a piece's
    /// offset of 32 bits holds, far past a value of PostgreSQL.
    pub fn parse(pattern: &'p [u8]) -> Option<Self> {
        if u32::try_from(pattern.len()).is_err() {
            return None;
        }
        let mut like = Self {
            pattern,
            exact: true,
            start: pattern.first() != Some(&b'%'),
            end: pattern.last() != Some(&b'%'),
            count: 0,
            pieces: [(0, 0); MAX_PIECES],
            finders: None,
        };
        let mut begin = 0;
        for at in 0..=pattern.len() {
            match pattern.get(at) {
                Some(b'_' | b'\\') => return None,
                Some(b'%') | None => {
                    if like.count == MAX_PIECES {
                        return None;
                    }
                    like.pieces[like.count] = (begin as u32, (at - begin) as u32);
                    like.count += 1;
                    begin = at + 1;
                    if at < pattern.len() {
                        like.exact = false;
                    }
                }
                Some(_) => {}
            }
        }
        if !like.exact {
            let (first, last) = like.inner();
            let mut finders: Option<Box<[Option<memchr::memmem::Finder<'p>>; SEARCHERS]>> = None;
            let mut slot = 0;
            for index in first..=last {
                let piece = like.piece(index);
                if piece.is_empty() {
                    continue;
                }
                if slot == SEARCHERS {
                    break;
                }
                finders.get_or_insert_with(Default::default)[slot] =
                    Some(memchr::memmem::Finder::new(piece));
                slot += 1;
            }
            like.finders = finders;
        }
        Some(like)
    }

    /// The first and the last inner piece, between the anchored ones.
    #[inline(always)]
    fn inner(&self) -> (usize, usize) {
        (
            usize::from(self.start),
            self.count - 1 - usize::from(self.end),
        )
    }

    #[inline(always)]
    fn piece(&self, index: usize) -> &'p [u8] {
        let (from, len) = self.pieces[index];
        &self.pattern[from as usize..(from + len) as usize]
    }

    /// Whether a string matches the pattern. Inlined into each loop that
    /// calls it: a call a row costs what the match of a short string does.
    #[inline(always)]
    pub fn matches(&self, string: &[u8]) -> bool {
        if self.exact {
            return string == self.pattern;
        }
        let mut first = 0;
        let mut last = self.count - 1;
        let mut from = 0;
        let mut to = string.len();
        if self.start {
            let head = self.piece(0);
            if !string.starts_with(head) {
                return false;
            }
            from = head.len();
            first = 1;
        }
        if self.end {
            let tail = self.piece(last);
            if to - from < tail.len() || !string.ends_with(tail) {
                return false;
            }
            to -= tail.len();
            // Not exact: at least two pieces, so one stays before the tail.
            last -= 1;
        }
        // The place of the next non-empty piece among its searchers.
        let mut slot = 0;
        for index in first..=last {
            let piece = self.piece(index);
            if piece.is_empty() {
                continue;
            }
            let found = match self.finders.as_ref().and_then(|all| all.get(slot)) {
                Some(Some(finder)) => finder.find(&string[from..to]),
                _ => find(&string[from..to], piece),
            };
            slot += 1;
            match found {
                Some(at) => from += at + piece.len(),
                None => return false,
            }
        }
        true
    }
}

/// A row's string as the batch functions read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Text<'a> {
    /// SQL NULL.
    Null,
    /// The string's bytes.
    Bytes(&'a [u8]),
    /// A value whose bytes the source cannot give in place.
    Other,
}

/// The strings of a batch function: a column or a scalar.
pub trait Strings {
    /// The string of a row. The batch functions ask only for selected rows.
    /// A string has at most 2^31 - 1 bytes: its length and the places of its
    /// pieces are given in 32 bits, and those of a longer one come out wrong.
    fn get(&self, row: usize) -> Text<'_>;

    /// The one string of a scalar, the same for every row, so that a
    /// function can prepare it once; `None`, the default, for a column.
    /// When it is `Some(bytes)`, `get` gives `Text::Bytes(bytes)` for every
    /// row: a function that prepared the scalar reads it no more.
    #[inline(always)]
    fn constant(&self) -> Option<&[u8]> {
        None
    }
}

/// Narrow `rows` to the rows where `test` holds of the rows' strings: a row
/// with a NULL leaves, a row with a string not in place leaves too and is
/// set in `rest`, whose other bits are cleared.
#[inline(always)]
fn filter_rows(
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
    mut test: impl FnMut(usize) -> Option<Option<bool>>,
) -> Result<()> {
    let nrows = rows.as_view().nrows();
    check_rows(nrows, &[rest.as_view().nrows()])?;
    for word in 0..nrows.div_ceil(64) {
        let look = rows.as_view().word(word);
        let (mut keep, mut other) = (0, 0);
        for bit in ones(look) {
            match test(word * 64 + bit) {
                None => {}
                Some(None) => other |= 1 << bit,
                Some(Some(true)) => keep |= 1 << bit,
                Some(Some(false)) => {}
            }
        }
        rows.set_word(word, keep)?;
        rest.set_word(word, other)?;
    }
    Ok(())
}

/// Whether a bpchar's bytes equal `trimmed`, a bpchar's bytes without its
/// trailing spaces: the first bytes compared, and only when they are equal
/// the rest looked at for spaces.
#[inline(always)]
fn bpchar_equals_trimmed(value: &[u8], trimmed: &[u8]) -> bool {
    value.len() >= trimmed.len()
        && value[..trimmed.len()] == *trimmed
        && value[trimmed.len()..].iter().all(|&byte| byte == b' ')
}

/// A bpchar column's equality (`equal`) or inequality with a scalar, the
/// scalar's trailing spaces counted off once for the call.
#[inline(always)]
fn compare_bpchar_constant(
    equal: bool,
    column: &impl Strings,
    constant: &[u8],
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    let trimmed = &constant[..bpchar_len(constant)];
    filter_rows(rows, rest, |row| match column.get(row) {
        Text::Null => None,
        Text::Bytes(value) => Some(Some(bpchar_equals_trimmed(value, trimmed) == equal)),
        Text::Other => Some(None),
    })
}

/// Equality (`equal`) or inequality of two strings by their bytes, a
/// bpchar's without its trailing spaces, as PostgreSQL compares them where
/// the collation is deterministic.
///
/// # Errors
///
/// Masks of different row counts fail before any mutation.
pub fn compare(
    equal: bool,
    bpchar: bool,
    left: &impl Strings,
    right: &impl Strings,
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    if bpchar {
        if let Some(constant) = right.constant() {
            return compare_bpchar_constant(equal, left, constant, rows, rest);
        }
        if let Some(constant) = left.constant() {
            return compare_bpchar_constant(equal, right, constant, rows, rest);
        }
    }
    filter_rows(rows, rest, |row| match (left.get(row), right.get(row)) {
        (Text::Null, _) | (_, Text::Null) => None,
        (Text::Bytes(a), Text::Bytes(b)) => Some(Some(
            if bpchar {
                a[..bpchar_len(a)] == b[..bpchar_len(b)]
            } else {
                a == b
            } == equal,
        )),
        _ => Some(None),
    })
}

/// `starts_with` of a string column and a prefix.
///
/// # Errors
///
/// Masks of different row counts fail before any mutation.
pub fn starts_with(
    source: &impl Strings,
    prefix: &[u8],
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    filter_rows(rows, rest, |row| match source.get(row) {
        Text::Null => None,
        Text::Bytes(string) => Some(Some(string.starts_with(prefix))),
        Text::Other => Some(None),
    })
}

/// LIKE (or, `negate`, NOT LIKE) of a string column and a parsed pattern,
/// by their bytes.
///
/// # Errors
///
/// Masks of different row counts fail before any mutation.
pub fn like(
    source: &impl Strings,
    pattern: &Like<'_>,
    negate: bool,
    rows: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    filter_rows(rows, rest, |row| match source.get(row) {
        Text::Null => None,
        Text::Bytes(string) => Some(Some(pattern.matches(string) != negate)),
        Text::Other => Some(None),
    })
}

/// A length of [`lengths`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Length {
    /// The characters of a text.
    Chars,
    /// The characters of a bpchar without its trailing spaces, as
    /// PostgreSQL's `length` counts them.
    BpcharChars,
    /// The bytes.
    Octets,
}

/// The lengths of the selected rows' strings into `values`: `non_nulls`
/// gets the rows without NULL, `rest` those of them whose string is not in
/// place. Only the values of the rows of `non_nulls` not in `rest` are
/// written.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn lengths(
    length: Length,
    chars: Chars,
    source: &impl Strings,
    rows: RowMaskView<'_>,
    values: &mut [MaybeUninit<i32>],
    non_nulls: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    check_rows(
        rows.nrows(),
        &[
            values.len(),
            non_nulls.as_view().nrows(),
            rest.as_view().nrows(),
        ],
    )?;
    for word in 0..rows.nrows().div_ceil(64) {
        let look = rows.word(word);
        let (mut present, mut other) = (0, 0);
        for bit in ones(look) {
            let row = word * 64 + bit;
            match source.get(row) {
                Text::Null => continue,
                Text::Bytes(string) => {
                    values[row].write(match length {
                        Length::Chars => char_count(string, chars) as i32,
                        Length::BpcharChars => {
                            char_count(&string[..bpchar_len(string)], chars) as i32
                        }
                        Length::Octets => string.len() as i32,
                    });
                }
                Text::Other => other |= 1 << bit,
            }
            present |= 1 << bit;
        }
        non_nulls.set_word(word, present)?;
        rest.set_word(word, other)?;
    }
    Ok(())
}

/// A piece of a string, by constants, as PostgreSQL's functions of these
/// names take it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Piece {
    /// `substring(s from start for length)`, to the end without a length.
    Substring {
        /// The first character, from 1.
        start: i32,
        /// The characters, `None` to the end.
        length: Option<i32>,
    },
    /// `left(s, n)`: the first `n`, or all but the last `-n`.
    Left(i32),
    /// `right(s, n)`: the last `n`, or all but the first `-n`.
    Right(i32),
    /// `rtrim` of spaces.
    Rtrim,
    /// `ltrim` of spaces.
    Ltrim,
    /// `btrim` of spaces.
    Btrim,
}

impl Piece {
    /// The byte bounds of the piece of a string, as PostgreSQL's
    /// `text_substring`, `text_left`, `text_right` and trims take them:
    /// substring from `start` for `length` begins at `max(start, 1)` and
    /// ends before `start + length`, an overflow running to the end; left of
    /// `n < 0` drops the last `-n` characters and right of `n < 0` the first
    /// `-n`.
    ///
    /// # Errors
    ///
    /// A substring of negative length.
    #[inline(always)]
    pub fn bounds(self, string: &[u8], chars: Chars) -> Result<(usize, usize), TextError> {
        let (skip, take) = match self {
            Self::Rtrim => return Ok((0, bpchar_len(string))),
            Self::Ltrim | Self::Btrim => {
                let to = if self == Self::Btrim {
                    bpchar_len(string)
                } else {
                    string.len()
                };
                let from = string[..to]
                    .iter()
                    .position(|&byte| byte != b' ')
                    .unwrap_or(to);
                return Ok((from, to));
            }
            Self::Substring { start, length } => {
                let skip = i64::from(start.max(1)) - 1;
                let take = match length {
                    None => i64::MAX,
                    Some(length) if length < 0 => {
                        return Err(TextError::NegativeSubstringLength);
                    }
                    Some(length) => match start.checked_add(length) {
                        Some(end) if end < 1 => 0,
                        Some(end) => i64::from(end) - i64::from(start.max(1)),
                        None => i64::MAX,
                    },
                };
                (skip, take)
            }
            Self::Left(n) if n >= 0 => (0, i64::from(n)),
            Self::Left(n) => (0, char_count(string, chars) + i64::from(n)),
            // -n in 64 bits: right(-2147483648) skips it all, as the core clamps.
            Self::Right(n) if n < 0 => (-i64::from(n), i64::MAX),
            Self::Right(n) => (char_count(string, chars) - i64::from(n), i64::MAX),
        };
        let from = char_offset(string, skip, chars);
        let to = if take <= 0 {
            from
        } else {
            from + char_offset(&string[from..], take, chars)
        };
        Ok((from, to))
    }
}

/// Where [`pieces`] writes a batch's bounds.
pub struct Bounds<'a> {
    /// A piece's first byte in its string, by row.
    pub starts: &'a mut [MaybeUninit<i32>],
    /// A piece's bytes, by row.
    pub lengths: &'a mut [MaybeUninit<i32>],
    /// The selected rows without NULL.
    pub non_nulls: RowMask<'a>,
    /// The rows of `non_nulls` whose string is not in place.
    pub rest: RowMask<'a>,
}

/// The bounds of a piece of the selected rows' strings, as [`Piece::bounds`]
/// gives them by PostgreSQL's rules. The bounds of the
/// rows outside `non_nulls` and of those in `rest` are not written.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation. A
/// substring of negative length fails the call at the first row without
/// NULL.
pub fn pieces(
    piece: Piece,
    chars: Chars,
    source: &impl Strings,
    rows: RowMaskView<'_>,
    out: &mut Bounds<'_>,
) -> Result<()> {
    check_rows(
        rows.nrows(),
        &[
            out.starts.len(),
            out.lengths.len(),
            out.non_nulls.as_view().nrows(),
            out.rest.as_view().nrows(),
        ],
    )?;
    for word in 0..rows.nrows().div_ceil(64) {
        let look = rows.word(word);
        let (mut present, mut other) = (0, 0);
        for bit in ones(look) {
            let row = word * 64 + bit;
            match source.get(row) {
                Text::Null => continue,
                Text::Bytes(string) => {
                    let (from, to) = piece.bounds(string, chars)?;
                    out.starts[row].write(from as i32);
                    out.lengths[row].write((to - from) as i32);
                }
                Text::Other => {
                    // The error of a negative length comes at the first row.
                    if let Piece::Substring {
                        length: Some(length),
                        ..
                    } = piece
                        && length < 0
                    {
                        return Err(TextError::NegativeSubstringLength.into());
                    }
                    other |= 1 << bit;
                }
            }
            present |= 1 << bit;
        }
        out.non_nulls.set_word(word, present)?;
        out.rest.set_word(word, other)?;
    }
    Ok(())
}

/// A string's sort word: its first eight bytes as a big-endian integer,
/// padded with zero bytes, its top bit flipped, so that two words compare
/// as signed integers as the strings' first eight bytes compare as
/// unsigned bytes. Two strings of equal words order by their bytes after
/// the eighth and then by their lengths ([`order_by_word`]).
#[inline(always)]
pub fn sort_word(string: &[u8]) -> i64 {
    let mut first = [0_u8; 8];
    let len = string.len().min(8);
    first[..len].copy_from_slice(&string[..len]);
    (u64::from_be_bytes(first) ^ (1 << 63)) as i64
}

/// The order of two strings as a sort by [`sort_word`] gives it: by their
/// words, then by their bytes after the eighth compared one by one, then
/// by their lengths, the shorter first. It is the order of their unsigned
/// bytes, a string before every longer one it begins, as `memcmp` and
/// then the length give it; the proofs by Kani show it within their
/// bounds.
pub fn order_by_word(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let by_word = sort_word(a).cmp(&sort_word(b));
    if by_word != std::cmp::Ordering::Equal {
        return by_word;
    }
    let (a_rest, b_rest) = (a.get(8..).unwrap_or(&[]), b.get(8..).unwrap_or(&[]));
    // By hand, as Kani can follow: the model of the type's comparison
    // under such a collation, memcmp and then the length, which the
    // node's sort calls for equal words.
    let mut at = 0;
    while at < a_rest.len() && at < b_rest.len() {
        if a_rest[at] != b_rest[at] {
            return a_rest[at].cmp(&b_rest[at]);
        }
        at += 1;
    }
    a.len().cmp(&b.len())
}

/// The sort words ([`sort_word`]) of the selected rows' strings into
/// `words`: `non_nulls` gets the rows without NULL, `rest` those of them
/// whose string is not in place. Only the words of the rows of `non_nulls`
/// not in `rest` are written.
///
/// # Errors
///
/// Masks or arrays of different row counts fail before any mutation.
pub fn sort_words(
    source: &impl Strings,
    rows: RowMaskView<'_>,
    words: &mut [MaybeUninit<i64>],
    non_nulls: &mut RowMask<'_>,
    rest: &mut RowMask<'_>,
) -> Result<()> {
    check_rows(
        rows.nrows(),
        &[
            words.len(),
            non_nulls.as_view().nrows(),
            rest.as_view().nrows(),
        ],
    )?;
    for word in 0..rows.nrows().div_ceil(64) {
        let look = rows.word(word);
        let (mut present, mut other) = (0, 0);
        for bit in ones(look) {
            let row = word * 64 + bit;
            match source.get(row) {
                Text::Null => continue,
                Text::Bytes(string) => {
                    words[row].write(sort_word(string));
                }
                Text::Other => other |= 1 << bit,
            }
            present |= 1 << bit;
        }
        non_nulls.set_word(word, present)?;
        rest.set_word(word, other)?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_count_and_offset_by_lead_bytes() {
        let s = "aé€𝄞b".as_bytes(); // 1 + 2 + 3 + 4 + 1 bytes
        assert_eq!(char_count(s, Chars::Utf8), 5);
        assert_eq!(char_count(s, Chars::Bytes), 11);
        assert_eq!(char_offset(s, 2, Chars::Utf8), 3);
        assert_eq!(char_offset(s, 4, Chars::Utf8), 10);
        assert_eq!(char_offset(s, 99, Chars::Utf8), 11);
        assert_eq!(char_offset(s, -3, Chars::Utf8), 0);
        assert_eq!(char_offset(s, 3, Chars::Bytes), 3);
        // A string cut inside a character stops at its end.
        assert_eq!(char_offset(&s[..2], 2, Chars::Utf8), 2);
        assert_eq!(bpchar_len(b"ab  "), 2);
        assert_eq!(bpchar_len(b"   "), 0);
    }

    #[test]
    fn a_trimmed_bpchar_compares_as_its_trimmed_bytes() {
        let values: [&[u8]; 9] = [b"", b" ", b"  ", b"a", b"a ", b"a  ", b"ab", b"ab ", b"a b"];
        for value in values {
            for constant in values {
                let trimmed = &constant[..bpchar_len(constant)];
                assert_eq!(
                    bpchar_equals_trimmed(value, trimmed),
                    value[..bpchar_len(value)] == *trimmed,
                    "{value:?} = {constant:?}"
                );
            }
        }
    }

    #[test]
    fn like_matches_pieces_as_the_core() {
        let cases: [(&[u8], &[u8], bool); 18] = [
            (b"abc", b"abc", true),
            (b"abc", b"abd", false),
            (b"a%", b"abc", true),
            (b"a%", b"", false),
            (b"%c", b"abc", true),
            (b"%b%", b"abc", true),
            (b"%x%", b"abc", false),
            (b"a%c", b"ac", true),
            (b"a%c", b"abcbc", true),
            (b"ab%bc", b"abc", false),
            (b"a%b%c", b"axbyc", true),
            (b"a%b%c", b"axcyb", false),
            (b"%", b"", true),
            (b"%%", b"x", true),
            (b"", b"", true),
            (b"", b"x", false),
            (b"%aa%aa%", b"aaa", false),
            (b"%aa%aa%", b"aaaa", true),
        ];
        for (pattern, string, expected) in cases {
            let like = Like::parse(pattern).unwrap();
            assert_eq!(
                like.matches(string),
                expected,
                "{} {}",
                String::from_utf8_lossy(pattern),
                String::from_utf8_lossy(string)
            );
        }
        assert!(Like::parse(b"a_c").is_none());
        assert!(Like::parse(b"a\\%").is_none());
        // Only a pattern with an inner piece makes searchers.
        for pattern in [&b"abc"[..], b"ab%", b"%bc", b"a%c", b"%", b"%%"] {
            assert!(Like::parse(pattern).unwrap().finders.is_none());
        }
        // Its non-empty inner pieces a, b, c and d take the searchers, and
        // e and f the plain search; the empty ones take none.
        let like = Like::parse(b"%a%%b%c%d%e%f%").unwrap();
        let finders = like.finders.as_deref().unwrap();
        assert!(finders.iter().all(Option::is_some));
        assert!(like.matches(b"xaxbxcxdxexfx") && !like.matches(b"abcdeg"));
        // n %s make n + 1 pieces.
        assert!(Like::parse(&[b'%'; MAX_PIECES - 1]).is_some());
        assert!(Like::parse(&[b'%'; MAX_PIECES]).is_none());
    }

    #[test]
    fn pieces_as_the_core_takes_them() {
        let s = "héllo world".as_bytes();
        let text = |piece: Piece| {
            piece
                .bounds(s, Chars::Utf8)
                .map(|(from, to)| String::from_utf8(s[from..to].to_vec()).unwrap())
        };
        let substring = |start, length| Piece::Substring { start, length };
        assert_eq!(text(substring(2, Some(3))).unwrap(), "éll");
        assert_eq!(text(substring(-1, Some(3))).unwrap(), "h");
        assert_eq!(text(substring(-5, Some(3))).unwrap(), "");
        assert_eq!(text(substring(7, None)).unwrap(), "world");
        assert_eq!(text(substring(3, Some(i32::MAX))).unwrap(), "llo world");
        assert_eq!(text(substring(99, Some(2))).unwrap(), "");
        assert_eq!(
            text(substring(1, Some(-1))),
            Err(TextError::NegativeSubstringLength)
        );
        assert_eq!(text(Piece::Left(2)).unwrap(), "hé");
        assert_eq!(text(Piece::Left(-6)).unwrap(), "héllo");
        assert_eq!(text(Piece::Left(-99)).unwrap(), "");
        assert_eq!(text(Piece::Right(5)).unwrap(), "world");
        assert_eq!(text(Piece::Right(-6)).unwrap(), "world");
        assert_eq!(text(Piece::Right(i32::MIN)).unwrap(), "");
        let padded = b"  ab c  ";
        let trim = |piece: Piece| {
            let (from, to) = piece.bounds(padded, Chars::Bytes).unwrap();
            &padded[from..to]
        };
        assert_eq!(trim(Piece::Rtrim), b"  ab c");
        assert_eq!(trim(Piece::Ltrim), b"ab c  ");
        assert_eq!(trim(Piece::Btrim), b"ab c");
        assert_eq!(Piece::Btrim.bounds(b"   ", Chars::Bytes), Ok((0, 0)));
    }

    /// Strings about eight bytes long that share their starts, of the bytes
    /// whose order a signed comparison would get wrong.
    fn sort_strings() -> impl proptest::strategy::Strategy<Value = Vec<u8>> {
        use proptest::prelude::*;
        let byte = proptest::sample::select(vec![0x00_u8, 0x01, 0x7f, 0x80, 0xff, b'a']);
        prop_oneof![
            4 => proptest::collection::vec(byte.clone(), 6..11),
            1 => proptest::collection::vec(byte, 0..24),
        ]
    }

    /// Two strings that begin alike for up to twelve bytes, so that their
    /// words are often equal and their bytes after the eighth decide.
    fn sort_pairs() -> impl proptest::strategy::Strategy<Value = (Vec<u8>, Vec<u8>)> {
        use proptest::prelude::*;
        let byte = proptest::sample::select(vec![0x00_u8, 0x7f, 0x80, 0xff, b'a']);
        let part = |most| proptest::collection::vec(byte.clone(), 0..most);
        prop_oneof![
            1 => (sort_strings(), sort_strings()),
            2 => (part(13), part(4), part(4)).prop_map(|(start, a, b)| {
                ([start.clone(), a].concat(), [start, b].concat())
            }),
        ]
    }

    #[test]
    fn sort_words_order_as_the_bytes() {
        tessera_testing::property(sort_pairs(), |(a, b)| -> Result<(), String> {
            if order_by_word(&a, &b) != a.cmp(&b) {
                return Err(format!("{a:?} and {b:?} out of their order"));
            }
            // A word orders the strings' starts, never against them.
            let words = sort_word(&a).cmp(&sort_word(&b));
            if words != std::cmp::Ordering::Equal && words != a.cmp(&b) {
                return Err(format!("{a:?} and {b:?}: words against the bytes"));
            }
            Ok(())
        });
    }

    #[test]
    fn a_sort_word_of_the_bytes_signed_comparison_gets_wrong() {
        assert_eq!(sort_word(b""), i64::MIN);
        assert!(sort_word(b"\x7f") < sort_word(b"\x80"));
        assert!(sort_word(b"\x80") < sort_word(b"\xff"));
        assert_eq!(sort_word(b""), sort_word(b"\x00"));
        assert_eq!(order_by_word(b"", b"\x00"), std::cmp::Ordering::Less);
        assert_eq!(sort_word(b"abcdefgh"), sort_word(b"abcdefghij"));
        assert_eq!(
            sort_word(b"ab"),
            sort_word(b"ab\x00"),
            "padding is zero bytes"
        );
        assert_eq!(
            order_by_word(b"ab", b"ab\x00"),
            std::cmp::Ordering::Less,
            "a shorter string first"
        );
        assert_eq!(
            order_by_word(b"abcdefghij", b"abcdefghi\xff"),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            order_by_word(b"abcdefgh\x80", b"abcdefgh\x7f"),
            std::cmp::Ordering::Greater
        );
        // The bytes after the eighth, one string's the start of the other's.
        assert_eq!(
            order_by_word(b"abcdefghi", b"abcdefghij"),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            order_by_word(b"abcdefghij", b"abcdefghi"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            order_by_word(b"abcdefghij", b"abcdefghij"),
            std::cmp::Ordering::Equal
        );
    }
}
