//! The model: PostgreSQL's rule written as plainly as it can be, the
//! reference the crate's property tests and its fuzz target compare the
//! crate with. It shares the parsed pattern with the crate and nothing
//! else: it builds PostgreSQL's tree by code of its own, decides whether a
//! part matches a piece of the string from a table of every part and every
//! piece, and divides a match by trying every place of every
//! concatenation. It is slow, and needs memory for its tables; it is not
//! part of the crate's API.

use crate::parse::{Constraint, Node, Parsed, parse, parse_with, parse_without_groups};
use crate::{Options, Refusal};

/// For each boundary of a character in the string, the boundaries a part
/// can reach from it: a part matches the piece from `i` to `j` when bit
/// `j` of row `i` is set.
#[derive(Clone, PartialEq, Eq)]
struct Relation {
    /// The boundaries of the string's characters.
    points: usize,
    /// The words of a row.
    width: usize,
    /// The rows one after the other, `width` words each.
    words: Vec<u64>,
}

impl Relation {
    fn empty(points: usize) -> Relation {
        let width = points.div_ceil(64);
        Relation {
            points,
            width,
            words: vec![0; points * width],
        }
    }

    fn identity(points: usize) -> Relation {
        let mut relation = Relation::empty(points);
        for i in 0..points {
            relation.set(i, i);
        }
        relation
    }

    fn set(&mut self, i: usize, j: usize) {
        self.words[i * self.width + j / 64] |= 1 << (j % 64);
    }

    fn has(&self, i: usize, j: usize) -> bool {
        self.words[i * self.width + j / 64] >> (j % 64) & 1 == 1
    }

    fn row(&self, i: usize) -> &[u64] {
        &self.words[i * self.width..(i + 1) * self.width]
    }

    fn points(&self) -> usize {
        self.points
    }

    /// The pieces this part then `next` match one after the other.
    fn then(&self, next: &Relation) -> Relation {
        let mut out = Relation::empty(self.points);
        for i in 0..self.points {
            for j in 0..self.points {
                if self.has(i, j) {
                    let start = i * self.width;
                    for (word, other) in out.words[start..start + self.width]
                        .iter_mut()
                        .zip(next.row(j))
                    {
                        *word |= other;
                    }
                }
            }
        }
        out
    }

    fn or(&self, other: &Relation) -> Relation {
        let mut out = self.clone();
        for (word, other) in out.words.iter_mut().zip(&other.words) {
            *word |= other;
        }
        out
    }

    /// This part `count` times, by squaring.
    fn power(&self, mut count: u32) -> Relation {
        let mut out = Relation::identity(self.points());
        let mut square = self.clone();
        while count > 0 {
            if count & 1 == 1 {
                out = out.then(&square);
            }
            count >>= 1;
            if count > 0 {
                square = square.then(&square);
            }
        }
        out
    }

    /// This part any number of times, none among them.
    fn star(&self) -> Relation {
        // Up to one time, then squared: twice, four times and on, until
        // nothing more is reached; as many rounds as the bits of the
        // string's length.
        let mut out = self.or(&Relation::identity(self.points()));
        loop {
            let more = out.then(&out);
            if more == out {
                return out;
            }
            out = more;
        }
    }
}

/// A string as its characters' boundaries.
struct Text {
    chars: Vec<char>,
    /// The byte of each boundary, the string's length last.
    bytes: Vec<usize>,
}

impl Text {
    fn of(text: &str) -> Text {
        Text {
            chars: text.chars().collect(),
            bytes: text
                .char_indices()
                .map(|(at, _)| at)
                .chain(std::iter::once(text.len()))
                .collect(),
        }
    }

    fn points(&self) -> usize {
        self.chars.len() + 1
    }

    /// Pieces between boundaries as pieces in bytes.
    fn in_bytes(&self, pieces: Vec<Option<(usize, usize)>>) -> Vec<Option<(usize, usize)>> {
        pieces
            .into_iter()
            .map(|piece| piece.map(|(begin, end)| (self.bytes[begin], self.bytes[end])))
            .collect()
    }
}

/// The relation of a parsed part over a string.
fn relation(node: &Node, text: &Text) -> Relation {
    let points = text.points();
    let one = |taken: &dyn Fn(char) -> bool| {
        let mut out = Relation::empty(points);
        for (i, &c) in text.chars.iter().enumerate() {
            if taken(c) {
                out.set(i, i + 1);
            }
        }
        out
    };
    match node {
        Node::Char(want) => one(&|c| c == *want),
        Node::Any => one(&|_| true),
        Node::Class { ranges, negated } => {
            one(&|c| ranges.iter().any(|&(low, high)| low <= c && c <= high) != *negated)
        }
        Node::Concat(parts) => parts.iter().fold(Relation::identity(points), |out, part| {
            out.then(&relation(part, text))
        }),
        Node::Alt(branches) => branches
            .iter()
            .fold(Relation::empty(points), |out, branch| {
                out.or(&relation(branch, text))
            }),
        Node::Group { node, .. } => relation(node, text),
        Node::Repeat { node, min, max } => {
            let once = relation(node, text);
            let least = once.power(*min);
            match max {
                None => least.then(&once.star()),
                // Up to `max - min` more times: the part or nothing, that
                // many times.
                Some(max) => least.then(&once.or(&Relation::identity(points)).power(max - min)),
            }
        }
        // The empty piece at each boundary of the whole string where the
        // constraint holds, whatever the place a search begins: a bound
        // read on the characters before and after it, a character of a
        // word an ASCII letter, a digit or `_`, as the parser takes no
        // other, and an end of the string none.
        Node::Constraint(constraint) => {
            let mut out = Relation::empty(points);
            let word = |at: Option<usize>| {
                at.and_then(|at| text.chars.get(at))
                    .is_some_and(|&c| c.is_ascii_alphanumeric() || c == '_')
            };
            for at in 0..points {
                let (before, after) = (word(at.checked_sub(1)), word(Some(at)));
                let holds = match constraint {
                    Constraint::Start => at == 0,
                    Constraint::End => at == points - 1,
                    Constraint::Bound => before != after,
                    Constraint::NotBound => before == after,
                    Constraint::WordStart => !before && after,
                    Constraint::WordEnd => before && !after,
                };
                if holds {
                    out.set(at, at);
                }
            }
            out
        }
    }
}

/// Whether a group that captures lies in a part: the model's own reading,
/// apart from the crate's.
fn holds_group(node: &Node) -> bool {
    match node {
        Node::Group {
            capture: Some(_), ..
        } => true,
        Node::Group { node, .. } | Node::Repeat { node, .. } => holds_group(node),
        Node::Concat(parts) | Node::Alt(parts) => parts.iter().any(holds_group),
        Node::Char(_) | Node::Any | Node::Class { .. } | Node::Constraint(_) => false,
    }
}

/// A node of the model's tree of a pattern.
enum Tree {
    /// Parts with no group that captures.
    Plain(Node),
    /// A group that captures.
    Capture(u32, Box<Tree>),
    /// The left side gets the longest piece that lets the right side
    /// match the rest.
    Concat(Box<Tree>, Box<Tree>),
}

/// PostgreSQL's tree of a part: a branch is cut into segments, each run of
/// parts with no group that captures one plain segment and each part with
/// one a segment of its own, and the segments are joined from the right,
/// the last innermost.
fn tree(node: &Node) -> Tree {
    match node {
        _ if !holds_group(node) => Tree::Plain(node.clone()),
        Node::Group {
            capture: Some(group),
            node,
        } => Tree::Capture(*group, Box::new(tree(node))),
        Node::Group { node, .. } => tree(node),
        Node::Concat(parts) => {
            let mut segments: Vec<Tree> = Vec::new();
            let mut plain: Vec<Node> = Vec::new();
            for part in parts {
                if holds_group(part) {
                    if !plain.is_empty() {
                        segments.push(plain_of(std::mem::take(&mut plain)));
                    }
                    segments.push(tree(part));
                } else {
                    plain.push(part.clone());
                }
            }
            if !plain.is_empty() {
                segments.push(plain_of(plain));
            }
            let mut joined = segments
                .pop()
                .unwrap_or(Tree::Plain(Node::Concat(Vec::new())));
            while let Some(left) = segments.pop() {
                joined = Tree::Concat(Box::new(left), Box::new(joined));
            }
            joined
        }
        // The parser takes no `|` and no quantifier over a group that
        // captures.
        _ => Tree::Plain(node.clone()),
    }
}

fn plain_of(mut parts: Vec<Node>) -> Tree {
    match parts.pop() {
        Some(only) if parts.is_empty() => Tree::Plain(only),
        Some(last) => {
            parts.push(last);
            Tree::Plain(Node::Concat(parts))
        }
        None => Tree::Plain(Node::Concat(parts)),
    }
}

/// A tree with the relation of each node over one string, each made
/// once.
enum Relations {
    Plain(Relation),
    Capture(u32, Box<Relations>, Relation),
    Concat(Box<Relations>, Box<Relations>, Relation),
}

impl Relations {
    fn of(tree: &Tree, text: &Text) -> Relations {
        match tree {
            Tree::Plain(node) => Relations::Plain(relation(node, text)),
            Tree::Capture(group, inner) => {
                let inner = Relations::of(inner, text);
                let whole = inner.whole().clone();
                Relations::Capture(*group, Box::new(inner), whole)
            }
            Tree::Concat(left, right) => {
                let (left, right) = (Relations::of(left, text), Relations::of(right, text));
                let whole = left.whole().then(right.whole());
                Relations::Concat(Box::new(left), Box::new(right), whole)
            }
        }
    }

    fn whole(&self) -> &Relation {
        match self {
            Relations::Plain(whole)
            | Relations::Capture(_, _, whole)
            | Relations::Concat(_, _, whole) => whole,
        }
    }
}

/// Divides the piece from `begin` to `end`, which the tree matches, and
/// records each group's piece.
fn divide(tree: &Relations, begin: usize, end: usize, groups: &mut [Option<(usize, usize)>]) {
    match tree {
        Relations::Plain(_) => {}
        Relations::Capture(group, inner, _) => {
            if let Some(slot) = groups.get_mut(*group as usize) {
                *slot = Some((begin, end));
            }
            divide(inner, begin, end, groups);
        }
        Relations::Concat(left, right, _) => {
            let middle = (begin..=end)
                .rev()
                .find(|&m| left.whole().has(begin, m) && right.whole().has(m, end));
            if let Some(middle) = middle {
                divide(left, begin, middle, groups);
                divide(right, middle, end, groups);
            }
        }
    }
}

/// A compiled pattern of the model.
#[doc(hidden)]
pub struct Model {
    parsed: Parsed,
    tree: Tree,
}

impl Model {
    /// The model of a pattern the crate takes, or the crate's refusal.
    pub fn new(pattern: &str) -> Result<Model, Refusal> {
        Ok(Model::of(parse(pattern)?))
    }

    /// The model of a pattern the crate takes for a test of a match, its
    /// groups read as groups that do not capture, or the crate's refusal.
    pub fn new_without_groups(pattern: &str) -> Result<Model, Refusal> {
        Ok(Model::of(parse_without_groups(pattern)?))
    }

    /// The model of a pattern the crate takes read as `options` say, or
    /// the crate's refusal.
    pub fn with_options(pattern: &str, options: Options<'_>) -> Result<Model, Refusal> {
        Ok(Model::of(parse_with(pattern, options)?))
    }

    fn of(parsed: Parsed) -> Model {
        let tree = tree(&parsed.node);
        Model { parsed, tree }
    }

    /// The groups that capture.
    #[must_use]
    pub fn groups(&self) -> usize {
        self.parsed.groups as usize
    }

    /// Whether the crate may give `text` up: a pattern whose bounds of a
    /// word read an `alnum` that holds characters past ASCII, or that is
    /// given over ASCII alone, and a string with a byte past ASCII. The model reads a character of a word as an
    /// ASCII letter, a digit or `_` alone, so its answers of such a string
    /// are not PostgreSQL's; the crate's are given up or no match.
    #[must_use]
    pub fn gives_up(&self, text: &str) -> bool {
        self.parsed.past_ascii && !text.is_ascii()
    }

    /// PostgreSQL's match of the string and the piece of each group, in
    /// bytes: the match first, then group 1 and on, a group none where it
    /// took no part; none without a match.
    #[must_use]
    pub fn find(&self, text: &str) -> Option<Vec<Option<(usize, usize)>>> {
        let text = Text::of(text);
        let relations = Relations::of(&self.tree, &text);
        self.search(&relations, &text, 0)
            .map(|groups| text.in_bytes(groups))
    }

    /// PostgreSQL's matches of the string one after another, from its
    /// character `start` on, each as [`find`](Model::find) gives the
    /// first: the loop of `regexp_replace` with the flag `g`, each search
    /// from the end of the match before it, or a character further after
    /// an empty match, while it is not past the string's end.
    #[must_use]
    pub fn matches(&self, text: &str, start: usize) -> Vec<Vec<Option<(usize, usize)>>> {
        let text = Text::of(text);
        let relations = Relations::of(&self.tree, &text);
        let mut found = Vec::new();
        let mut from = start;
        while from < text.points() {
            let Some(groups) = self.search(&relations, &text, from) else {
                break;
            };
            let Some((begin, end)) = groups[0] else {
                break;
            };
            from = if begin == end { end + 1 } else { end };
            found.push(text.in_bytes(groups));
        }
        found
    }

    /// The match that starts leftmost at or after the boundary `from` and
    /// the longest there, with its groups, in boundaries of characters.
    fn search(
        &self,
        relations: &Relations,
        text: &Text,
        from: usize,
    ) -> Option<Vec<Option<(usize, usize)>>> {
        let whole = relations.whole();
        let last = text.points() - 1;
        // `^` holds at the string's start alone, whatever the place.
        let start = (from..=last).find(|&i| {
            (!self.parsed.start || i == 0)
                && (0..=last).any(|j| whole.has(i, j) && (!self.parsed.end || j == last))
        })?;
        let end = (start..=last)
            .rev()
            .find(|&j| whole.has(start, j) && (!self.parsed.end || j == last))?;
        let mut groups = vec![None; self.groups() + 1];
        divide(relations, start, end, &mut groups);
        groups[0] = Some((start, end));
        Some(groups)
    }

    /// The string PostgreSQL's `regexp_replace` without flags returns for
    /// the string and the replacement.
    #[must_use]
    pub fn replace(&self, text: &str, replacement: &str) -> String {
        Model::replaced(text, self.find(text).as_deref(), replacement)
    }

    /// The string `regexp_replace` returns for a string, the answer
    /// [`find`](Model::find) gave for it, and the replacement.
    #[must_use]
    pub fn replaced(
        text: &str,
        pieces: Option<&[Option<(usize, usize)>]>,
        replacement: &str,
    ) -> String {
        let Some(pieces) = pieces else {
            return text.to_string();
        };
        let Some(&Some((start, end))) = pieces.first() else {
            return text.to_string();
        };
        let mut out = text[..start].to_string();
        substitute(&mut out, text, pieces, replacement);
        out.push_str(&text[end..]);
        out
    }

    /// The string PostgreSQL's `regexp_replace` returns for the string with
    /// every match from its character `start` on replaced, the matches
    /// [`matches`](Model::matches) gives: the text before each match, the
    /// match replaced, and the text after the last.
    #[must_use]
    pub fn replace_every(&self, text: &str, start: usize, replacement: &str) -> String {
        let mut out = String::new();
        let mut copied = 0;
        for pieces in self.matches(text, start) {
            let Some((begin, end)) = pieces[0] else {
                continue;
            };
            out.push_str(&text[copied..begin]);
            substitute(&mut out, text, &pieces, replacement);
            copied = end;
        }
        out.push_str(&text[copied..]);
        out
    }
}

/// Adds to `out` the replacement of one match of `text`, `pieces` the
/// match and its groups, as PostgreSQL reads the replacement.
fn substitute(out: &mut String, text: &str, pieces: &[Option<(usize, usize)>], replacement: &str) {
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some(digit @ '1'..='9') => {
                chars.next();
                let group = digit as usize - '0' as usize;
                if let Some(&Some((begin, end))) = pieces.get(group) {
                    out.push_str(&text[begin..end]);
                }
            }
            Some('&') => {
                chars.next();
                if let Some(&Some((begin, end))) = pieces.first() {
                    out.push_str(&text[begin..end]);
                }
            }
            Some('\\') => {
                chars.next();
                out.push('\\');
            }
            // Before any other character, or at the end, the `\` is
            // itself, and the character is read in its turn.
            _ => out.push('\\'),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::Model;
    use crate::Options;
    use crate::corpus_reader::{answer, corpus, every_answer, start, strings, unescape, world};
    use crate::properties::{c_classes, given};

    /// The model against PostgreSQL's answers over the world of answers.
    #[test]
    fn the_world_of_answers() {
        let lines = corpus("answers.txt");
        let (tokens, length, body) = world(&lines);
        let texts = strings(&tokens, length);
        assert!(!body.is_empty());
        for line in body {
            let mut fields = line.split('\t');
            let pattern = unescape(fields.next().expect("a pattern"));
            let model = Model::new(&pattern).expect("a pattern of the forms");
            let fields: Vec<&str> = fields.collect();
            assert_eq!(fields.len(), texts.len(), "{pattern:?}");
            for (text, expected) in texts.iter().zip(fields) {
                let found = answer(model.find(text).as_deref());
                assert_eq!(found, expected, "{pattern:?} on {text:?}");
            }
        }
    }

    /// The model of a test of a match against PostgreSQL's matches over
    /// the world of answers and the list written by hand: each pattern
    /// taken with its groups is taken without them, has no group, and
    /// gives the match PostgreSQL gives with them.
    #[test]
    fn a_test_of_a_match() {
        let tested = |pattern: &str| {
            let model = Model::new_without_groups(pattern).expect("a pattern of the forms");
            assert_eq!(model.groups(), 0, "{pattern:?}");
            model
        };
        let check = |model: &Model, pattern: &str, text: &str, expected: &str| {
            // The corpus's match, its groups left out.
            let matched = expected.split(';').next().unwrap_or_default();
            let found = answer(model.find(text).as_deref());
            assert_eq!(found, matched, "{pattern:?} on {text:?}");
        };
        let lines = corpus("answers.txt");
        let (tokens, length, body) = world(&lines);
        let texts = strings(&tokens, length);
        assert!(!body.is_empty());
        for line in body {
            let mut fields = line.split('\t');
            let pattern = unescape(fields.next().expect("a pattern"));
            let model = tested(&pattern);
            for (text, expected) in texts.iter().zip(fields) {
                check(&model, &pattern, text, expected);
            }
        }
        let mut matches = 0;
        for line in corpus("hand.txt") {
            if let ["match", pattern, text, expected] = line.split('\t').collect::<Vec<_>>()[..] {
                let (pattern, text) = (unescape(pattern), unescape(text));
                check(&tested(&pattern), &pattern, &text, expected);
                matches += 1;
            }
        }
        assert!(matches > 100, "{matches}");
    }

    /// The model against PostgreSQL's replaced strings over the world of
    /// replacements.
    #[test]
    fn the_world_of_replacements() {
        let lines = corpus("replacements.txt");
        let (tokens, length, body) = world(&lines);
        let texts = strings(&tokens, length);
        assert!(!body.is_empty());
        for line in body {
            let mut fields = line.split('\t');
            let pattern = unescape(fields.next().expect("a pattern"));
            let replacement = unescape(fields.next().expect("a replacement"));
            let model = Model::new(&pattern).expect("a pattern of the forms");
            let fields: Vec<&str> = fields.collect();
            assert_eq!(fields.len(), texts.len(), "{pattern:?} {replacement:?}");
            for (text, expected) in texts.iter().zip(fields) {
                let replaced = model.replace(text, &replacement);
                assert_eq!(
                    replaced,
                    unescape(expected),
                    "{pattern:?} {replacement:?} on {text:?}"
                );
            }
        }
    }

    /// The model against PostgreSQL's answers over the list written by
    /// hand, each string matched once for its answer and its replacements,
    /// the patterns taken only for a test, without their groups, and the
    /// ones searched for every match from a start, by the classes of `C`.
    #[test]
    fn the_list_written_by_hand() {
        let c = c_classes();
        let of_c = Options::new().classes(given(&c));
        type Found = Option<Vec<Option<(usize, usize)>>>;
        let mut found: HashMap<(String, String), Found> = HashMap::new();
        let mut find = |pattern: &str, text: &str| -> Found {
            found
                .entry((pattern.to_string(), text.to_string()))
                .or_insert_with(|| {
                    Model::new(pattern)
                        .expect("a pattern of the forms")
                        .find(text)
                })
                .clone()
        };
        for line in corpus("hand.txt") {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                // Without regard to case, and with classes: the crate's
                // tests read these against PostgreSQL, and the property
                // tests the model against the crate, folded patterns and
                // patterns with classes among them.
                [
                    "cases" | "match-i" | "replace-i" | "refuse-i" | "cases-c" | "classes"
                    | "match-c" | "match-ci" | "replace-c" | "replace-ci" | "refuse-c",
                    ..,
                ] => {}
                ["refuse", pattern] => assert!(Model::new(&unescape(pattern)).is_err()),
                ["match", pattern, text, expected] => {
                    let (pattern, text) = (unescape(pattern), unescape(text));
                    let pieces = find(&pattern, &text);
                    assert_eq!(
                        answer(pieces.as_deref()),
                        *expected,
                        "{pattern:?} on {text:?}"
                    );
                }
                ["replace", pattern, text, replacement, expected] => {
                    let (pattern, text) = (unescape(pattern), unescape(text));
                    let pieces = find(&pattern, &text);
                    let replaced =
                        Model::replaced(&text, pieces.as_deref(), &unescape(replacement));
                    assert_eq!(
                        replaced,
                        unescape(expected),
                        "{pattern:?} {replacement:?} on {text:?}"
                    );
                }
                ["test", pattern, text, expected] => {
                    let (pattern, text) = (unescape(pattern), unescape(text));
                    let model = Model::new_without_groups(&pattern).expect("a form of a test");
                    let found = answer(model.find(&text).as_deref());
                    assert_eq!(found, *expected, "{pattern:?} on {text:?}");
                }
                ["every", pattern, text, from, expected] => {
                    let (pattern, text) = (unescape(pattern), unescape(text));
                    let model =
                        Model::with_options(&pattern, of_c).expect("a pattern of the forms");
                    let found = every_answer(&model.matches(&text, start(from)));
                    assert_eq!(found, *expected, "{pattern:?} on {text:?} from {from}");
                }
                ["replace-every", pattern, text, from, replacement, expected] => {
                    let (pattern, text) = (unescape(pattern), unescape(text));
                    let model =
                        Model::with_options(&pattern, of_c).expect("a pattern of the forms");
                    let replaced = model.replace_every(&text, start(from), &unescape(replacement));
                    assert_eq!(
                        replaced,
                        unescape(expected),
                        "{pattern:?} {replacement:?} on {text:?} from {from}"
                    );
                }
                other => panic!("a bad line {other:?}"),
            }
        }
    }
}
