//! The parser of the forms a pattern may take. It reads PostgreSQL's
//! advanced syntax strictly: anything it is not sure of is refused, so
//! that its caller leaves the pattern to PostgreSQL, which answers it or
//! raises its own error. Reasons are met in reading order; the limit of
//! size is checked once the whole pattern is read.

use crate::Options;
use crate::error::{Refusal, RefusalKind};

/// The most characters a pattern may have.
pub(crate) const MAX_CHARS: usize = 1_000;
/// The most parentheses, of either kind, nested in one another.
pub(crate) const MAX_DEPTH: usize = 16;
/// The most groups that capture.
pub(crate) const MAX_GROUPS: u32 = 32;
/// The largest size of a pattern, its counts written out.
pub(crate) const MAX_SIZE: u64 = 10_000;
/// The largest number of a quantifier, PostgreSQL's `DUPMAX`.
pub(crate) const MAX_COUNT: u32 = 255;

/// A part of a parsed pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    /// One character, standing for itself.
    Char(char),
    /// `.`, any character.
    Any,
    /// A bracket expression: its members as ranges of characters, a
    /// single member a range of one.
    Class {
        ranges: Vec<(char, char)>,
        negated: bool,
    },
    /// Parts one after another, two or more.
    Concat(Vec<Node>),
    /// Branches of `|`, two or more, with no group that captures.
    Alt(Vec<Node>),
    /// A group; `capture` is its number from 1, or none for `(?:...)`.
    Group {
        capture: Option<u32>,
        node: Box<Node>,
    },
    /// A greedy quantifier: from `min` to `max` times, or more with no
    /// `max`. Its part has no group that captures.
    Repeat {
        node: Box<Node>,
        min: u32,
        max: Option<u32>,
    },
}

impl Node {
    /// The bytes of memory the part holds beside itself.
    pub(crate) fn memory_usage(&self) -> usize {
        match self {
            Node::Char(_) | Node::Any => 0,
            Node::Class { ranges, .. } => size_of_val(ranges.as_slice()),
            Node::Concat(nodes) | Node::Alt(nodes) => {
                size_of_val(nodes.as_slice()) + nodes.iter().map(Node::memory_usage).sum::<usize>()
            }
            Node::Group { node, .. } | Node::Repeat { node, .. } => {
                size_of::<Node>() + node.memory_usage()
            }
        }
    }

    /// Whether a group that captures lies in this part.
    pub(crate) fn captures(&self) -> bool {
        match self {
            Node::Char(_) | Node::Any | Node::Class { .. } => false,
            Node::Concat(nodes) | Node::Alt(nodes) => nodes.iter().any(Node::captures),
            Node::Group { capture, node } => capture.is_some() || node.captures(),
            Node::Repeat { node, .. } => node.captures(),
        }
    }

    /// The size of the part, its counts written out, saturating.
    pub(crate) fn size(&self) -> u64 {
        match self {
            Node::Char(_) | Node::Any | Node::Class { .. } => 1,
            Node::Concat(nodes) | Node::Alt(nodes) => nodes
                .iter()
                .fold(0, |sum, node| sum.saturating_add(node.size())),
            Node::Group { node, .. } => node.size(),
            Node::Repeat { node, min, max } => {
                let times = match max {
                    Some(max) => u64::from(*max),
                    None => u64::from(*min) + 1,
                };
                node.size().saturating_mul(times)
            }
        }
    }
}

/// A parsed pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Parsed {
    /// The pattern without its anchors.
    pub(crate) node: Node,
    /// Whether `^` ties the match to the string's start.
    pub(crate) start: bool,
    /// Whether `$` ties the match to the string's end.
    pub(crate) end: bool,
    /// The groups that capture.
    pub(crate) groups: u32,
}

/// The alternation being read at one level of parentheses.
#[derive(Clone, Copy, Default)]
struct Level {
    /// The byte of the level's `(`; 0 for the whole pattern.
    open: usize,
    /// A `|` was met in it.
    bar: bool,
    /// A group that captures was met in it, at any depth.
    capture: bool,
}

struct Parser<'a> {
    /// The pattern's characters with the byte where each starts.
    chars: Vec<(usize, char)>,
    /// The bytes of the pattern.
    len: usize,
    /// The next character to read.
    at: usize,
    /// The groups that capture met so far.
    groups: u32,
    /// The levels of parentheses open, the whole pattern's first; it is
    /// never popped.
    levels: Vec<Level>,
    /// Whether the pattern began with `^`.
    start: bool,
    /// Whether a `(` not followed by `?:` is a group that captures; else
    /// it is read as `(?:`.
    capturing: bool,
    /// The cases a pattern read without regard to case is folded by.
    cases: Option<crate::Cases<'a>>,
}

fn form(place: usize, reason: &'static str) -> Refusal {
    Refusal::new(RefusalKind::Form, place, reason)
}

fn limit(place: usize, reason: &'static str) -> Refusal {
    Refusal::new(RefusalKind::Limit, place, reason)
}

/// Parses `pattern`, or refuses it with the first reason met.
pub(crate) fn parse(pattern: &str) -> Result<Parsed, Refusal> {
    parse_with(pattern, Options::new())
}

/// Parses `pattern` with every `(` read as `(?:`, as PostgreSQL compiles
/// a pattern whose caller asks for no group, or refuses it with the first
/// reason met.
pub(crate) fn parse_without_groups(pattern: &str) -> Result<Parsed, Refusal> {
    parse_with(pattern, Options::new().without_groups(true))
}

/// Parses `pattern` read as `options` say: without its groups as
/// [`parse_without_groups`] reads it, and without regard to case folded
/// by the cases they give, as PostgreSQL's `allcases` and `range` fold a
/// pattern compiled with `REG_ICASE`. Refuses it with the first reason
/// met.
pub(crate) fn parse_with(pattern: &str, options: Options<'_>) -> Result<Parsed, Refusal> {
    if pattern.is_empty() {
        return Err(form(0, "the empty pattern"));
    }
    let mut parser = Parser {
        // One past the limit is enough to refuse there, and keeps the
        // parser's memory within the limit whatever the pattern's length.
        chars: pattern.char_indices().take(MAX_CHARS + 1).collect(),
        len: pattern.len(),
        at: 0,
        groups: 0,
        levels: vec![Level::default()],
        start: false,
        capturing: !options.without_groups,
        cases: options.cases,
    };
    if parser.peek()? == Some('^') {
        parser.at += 1;
        parser.start = true;
        if matches!(parser.peek()?, None | Some('|')) {
            return Err(form(parser.place(), "an anchor around nothing"));
        }
    }
    let (node, end) = parser.alternation()?;
    if parser.peek()?.is_some() {
        // Only a `)` stops the whole pattern's alternation early.
        return Err(form(parser.place(), "a ) without its ("));
    }
    if node.size() > MAX_SIZE {
        return Err(limit(0, "a size past 10 000"));
    }
    Ok(Parsed {
        node,
        start: parser.start,
        end,
        groups: parser.groups,
    })
}

impl Parser<'_> {
    /// The byte where the next character starts, or the pattern's end.
    fn place(&self) -> usize {
        self.chars
            .get(self.at)
            .map_or(self.len, |&(place, _)| place)
    }

    /// The next character, if any; reading past the limit of characters
    /// is refused there.
    fn peek(&self) -> Result<Option<char>, Refusal> {
        if self.at >= MAX_CHARS && self.at < self.chars.len() {
            return Err(limit(self.place(), "more than 1 000 characters"));
        }
        Ok(self.chars.get(self.at).map(|&(_, c)| c))
    }

    /// The character after the next one, looked at to decide what the
    /// next one is; it is read, and its limit checked, in its turn.
    fn peek2(&self) -> Option<char> {
        self.chars.get(self.at + 1).map(|&(_, c)| c)
    }

    /// The next character, read.
    fn bump(&mut self) -> Result<Option<char>, Refusal> {
        let c = self.peek()?;
        if c.is_some() {
            self.at += 1;
        }
        Ok(c)
    }

    /// Whether the innermost level met a group that captures.
    fn level_captures(&self) -> bool {
        self.levels.last().is_some_and(|level| level.capture)
    }

    /// Branches of `|` up to a `)` or the end, and whether a `$` ended
    /// the whole pattern.
    fn alternation(&mut self) -> Result<(Node, bool), Refusal> {
        let mut branches = Vec::new();
        loop {
            let (branch, end) = self.branch()?;
            branches.push(branch);
            if end || self.peek()? != Some('|') {
                let node = match branches.pop() {
                    Some(only) if branches.is_empty() => only,
                    Some(last) => {
                        branches.push(last);
                        // Kept for the pattern's life: no room past its
                        // branches, which its memory counts.
                        branches.shrink_to_fit();
                        Node::Alt(branches)
                    }
                    None => return Err(form(self.place(), "an empty branch")),
                };
                return Ok((node, end));
            }
            let place = self.place();
            if self.levels.len() == 1 && self.start {
                return Err(form(place, "^ with a | outside a group"));
            }
            if self.level_captures() {
                return Err(form(place, "a | over a group that captures"));
            }
            if let Some(level) = self.levels.last_mut() {
                level.bar = true;
            }
            self.at += 1;
        }
    }

    /// Parts up to a `|`, a `)` or the end, and whether a `$` ended the
    /// whole pattern. A `$` is the end anchor when it is the pattern's
    /// last character and outside every group; one after a `\` was read
    /// by the escape.
    fn branch(&mut self) -> Result<(Node, bool), Refusal> {
        let mut parts = Vec::new();
        let mut end = false;
        loop {
            match self.peek()? {
                None | Some('|' | ')') => break,
                Some('$') if self.at + 1 == self.chars.len() && self.levels.len() == 1 => {
                    let place = self.place();
                    if parts.is_empty() {
                        return Err(form(place, "an anchor around nothing"));
                    }
                    if self.levels.first().is_some_and(|level| level.bar) {
                        return Err(form(place, "$ with a | outside a group"));
                    }
                    self.at += 1;
                    end = true;
                    break;
                }
                Some(_) => parts.push(self.piece()?),
            }
        }
        let node = match parts.pop() {
            Some(only) if parts.is_empty() => only,
            Some(last) => {
                parts.push(last);
                parts.shrink_to_fit();
                Node::Concat(parts)
            }
            None => return Err(self.empty_branch()?),
        };
        Ok((node, end))
    }

    /// The refusal of an empty branch, by what ends it.
    fn empty_branch(&self) -> Result<Refusal, Refusal> {
        let place = self.place();
        let top = self.levels.len() == 1;
        Ok(match self.peek()? {
            Some(')') if top => form(place, "a ) without its ("),
            None if !top => {
                let open = self.levels.last().map_or(0, |level| level.open);
                form(open, "a group not closed")
            }
            _ => form(place, "an empty branch"),
        })
    }

    /// An atom and its quantifier, if any.
    fn piece(&mut self) -> Result<Node, Refusal> {
        let atom = self.atom()?;
        let place = self.place();
        // Refused at the quantifier's first character, before its bound
        // is read.
        if atom.captures() && matches!(self.peek()?, Some('?' | '*' | '+' | '{')) {
            return Err(form(place, "a quantified group that captures"));
        }
        let Some((min, max)) = self.quantifier()? else {
            return Ok(atom);
        };
        if let Some('?' | '*' | '+' | '{') = self.peek()? {
            return Err(form(self.place(), "a quantifier after a quantifier"));
        }
        Ok(Node::Repeat {
            node: Box::new(atom),
            min,
            max,
        })
    }

    /// A quantifier, if one comes next: its least and its largest count.
    fn quantifier(&mut self) -> Result<Option<(u32, Option<u32>)>, Refusal> {
        let place = self.place();
        let counts = match self.peek()? {
            Some('?') => (0, Some(1)),
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('{') => {
                self.at += 1;
                return self.bound(place).map(Some);
            }
            _ => return Ok(None),
        };
        self.at += 1;
        Ok(Some(counts))
    }

    /// A bound after its `{`: `{m}`, `{m,}` or `{m,n}`.
    fn bound(&mut self, place: usize) -> Result<(u32, Option<u32>), Refusal> {
        let refused = || form(place, "a bound the forms leave out");
        let min = self.number().ok_or_else(refused)??;
        match self.bump()? {
            Some('}') => Ok((min, Some(min))),
            Some(',') if self.peek()? == Some('}') => {
                self.at += 1;
                Ok((min, None))
            }
            Some(',') => {
                let max = self.number().ok_or_else(refused)??;
                if self.bump()? != Some('}') || max < min {
                    return Err(refused());
                }
                Ok((min, Some(max)))
            }
            _ => Err(refused()),
        }
    }

    /// A count of a bound: decimal digits without a leading zero but for
    /// 0 itself, at most 255; none when the digits are not such a count.
    fn number(&mut self) -> Option<Result<u32, Refusal>> {
        let mut value: u32 = 0;
        let mut digits = 0;
        loop {
            let c = match self.peek() {
                Ok(Some(c @ '0'..='9')) => c,
                Ok(_) => break,
                Err(refusal) => return Some(Err(refusal)),
            };
            if digits == 1 && value == 0 {
                return None;
            }
            value = value * 10 + (u32::from(c) - u32::from('0'));
            digits += 1;
            if value > MAX_COUNT {
                return None;
            }
            self.at += 1;
        }
        (digits > 0).then_some(Ok(value))
    }

    /// One atom: a character, an escape, `.`, a bracket expression or a
    /// group.
    fn atom(&mut self) -> Result<Node, Refusal> {
        let place = self.place();
        let Some(c) = self.bump()? else {
            return Err(form(place, "an empty branch"));
        };
        match c {
            '\\' => {
                let c = self.escape(place)?;
                self.plain(place, c)
            }
            '.' => Ok(Node::Any),
            '[' => self.bracket(place),
            '(' => self.group(place),
            '^' | '$' => Err(form(place, "an anchor inside the pattern")),
            '*' | '+' | '?' | '{' => Err(form(place, "a quantifier with nothing before it")),
            ']' | '}' => Err(form(place, "a character the forms leave out")),
            c => self.plain(place, c),
        }
    }

    /// The lower and the upper case of `c`, met at `place`, by which a
    /// pattern read without regard to case folds it; none with regard to
    /// case, and a refusal where the cases lack `c`.
    fn cases_of(&self, place: usize, c: char) -> Result<Option<(char, char)>, Refusal> {
        self.cases
            .map(|cases| {
                cases
                    .of(c)
                    .ok_or_else(|| form(place, "a character whose cases the rows lack"))
            })
            .transpose()
    }

    /// A character that stands for itself, met at `place`; without regard
    /// to case, as PostgreSQL's `allcases` folds it, the class of its lower
    /// and its upper case, which leaves the character out where it is
    /// neither, and the character alone where it is both.
    fn plain(&self, place: usize, c: char) -> Result<Node, Refusal> {
        Ok(match self.cases_of(place, c)? {
            None => Node::Char(c),
            Some((lower, upper)) if lower == upper => Node::Char(lower),
            Some((lower, upper)) => Node::Class {
                ranges: vec![(lower, lower), (upper, upper)],
                negated: false,
            },
        })
    }

    /// The character after a `\`.
    fn escape(&mut self, place: usize) -> Result<char, Refusal> {
        match self.bump()? {
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some(c) if c.is_ascii() && !c.is_ascii_alphanumeric() => Ok(c),
            Some(_) => Err(form(place, "an escape the forms leave out")),
            None => Err(form(place, "a \\ at the end")),
        }
    }

    /// A bracket expression, after its `[`, read in one pass as
    /// PostgreSQL's lexer reads it: a `-` is a member when it is first,
    /// first after `^`, or before the closing `]`, and between two members
    /// it makes a range. Without regard to case, as PostgreSQL's
    /// `brackpart` reads it, a single member is the lower and the upper
    /// case of its character, as `allcases` folds it, and a range keeps
    /// its characters and gains the cases of each, as `range` folds it;
    /// `negated` complements the members so folded.
    fn bracket(&mut self, place: usize) -> Result<Node, Refusal> {
        let negated = self.peek()? == Some('^');
        if negated {
            self.at += 1;
        }
        let mut ranges = Vec::new();
        loop {
            let at = self.place();
            let first = ranges.is_empty();
            let lo = match self.bump()? {
                None => return Err(form(place, "a bracket expression not closed")),
                Some(']') if !first => break,
                Some('-') if !first && self.peek()? != Some(']') => {
                    return Err(form(at, "a - the forms leave out"));
                }
                Some('\\' | '[') => return Err(form(at, "a member the forms leave out")),
                Some(c) => c,
            };
            if self.peek()? == Some('-') && self.peek2() != Some(']') {
                self.at += 1;
                let hi = match self.bump()? {
                    None => return Err(form(place, "a bracket expression not closed")),
                    Some(hi) => hi,
                };
                if !range_taken(lo, hi) {
                    return Err(form(at, "a range the forms leave out"));
                }
                ranges.push((lo, hi));
                for c in lo..=hi {
                    if let Some((lower, upper)) = self.cases_of(at, c)? {
                        ranges.extend([(lower, lower), (upper, upper)]);
                    }
                }
            } else {
                match self.cases_of(at, lo)? {
                    None => ranges.push((lo, lo)),
                    Some((lower, upper)) => ranges.extend([(lower, lower), (upper, upper)]),
                }
            }
        }
        // Sorted, and those that overlap or touch joined, as the automata
        // read them: a folded range repeats the cases inside it.
        ranges.sort_unstable();
        ranges.dedup_by(|next, last| {
            let joined = u32::from(next.0) <= u32::from(last.1) + 1;
            if joined {
                last.1 = last.1.max(next.1);
            }
            joined
        });
        ranges.shrink_to_fit();
        Ok(Node::Class { ranges, negated })
    }

    /// A group, after its `(`.
    fn group(&mut self, place: usize) -> Result<Node, Refusal> {
        // The whole pattern's level is not a parenthesis.
        if self.levels.len() > MAX_DEPTH {
            return Err(limit(place, "parentheses more than 16 deep"));
        }
        let capture = if self.peek()? == Some('?') {
            self.at += 1;
            if self.bump()? != Some(':') {
                return Err(form(place, "a group the forms leave out"));
            }
            None
        } else if !self.capturing {
            None
        } else {
            if self.groups == MAX_GROUPS {
                return Err(limit(place, "more than 32 groups that capture"));
            }
            if self.levels.iter().any(|level| level.bar) {
                return Err(form(place, "a group that captures under a |"));
            }
            self.groups += 1;
            for level in &mut self.levels {
                level.capture = true;
            }
            Some(self.groups)
        };
        self.levels.push(Level {
            open: place,
            ..Level::default()
        });
        let (node, _) = self.alternation()?;
        self.levels.pop();
        if self.bump()? != Some(')') {
            return Err(form(place, "a group not closed"));
        }
        Ok(Node::Group {
            capture,
            node: Box::new(node),
        })
    }
}

/// Whether `lo-hi` is a range the forms take: two ASCII letters of one
/// case or two digits, `lo` not after `hi`.
fn range_taken(lo: char, hi: char) -> bool {
    let same = (lo.is_ascii_lowercase() && hi.is_ascii_lowercase())
        || (lo.is_ascii_uppercase() && hi.is_ascii_uppercase())
        || (lo.is_ascii_digit() && hi.is_ascii_digit());
    same && lo <= hi
}
