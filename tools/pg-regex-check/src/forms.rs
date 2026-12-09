//! The forms of a pattern pg-regex takes, written apart from the crate's
//! parser: a recognizer, which says whether a pattern is made of them,
//! and a generator of the world of answers. The two are the reference the
//! crate's parser is judged by, beside PostgreSQL's own verdicts, so they
//! share no code with it.

/// The characters that are not plain characters in a pattern.
const SPECIAL: &[char] = &[
    '\\', '^', '$', '.', '[', ']', '(', ')', '|', '*', '+', '?', '{', '}',
];

/// The letters of the class escapes, `\d` and its siblings, taken where
/// the classes of the collation are given.
const CLASS_ESCAPES: &[char] = &['d', 's', 'w', 'D', 'S', 'W'];
/// The names of the classes PostgreSQL fixes whatever the collation,
/// taken in every reading.
const FIXED_NAMES: &[&str] = &["ascii", "blank", "cntrl", "xdigit"];
/// The names of the classes of the collation, `word` reading `alnum`,
/// taken where its classes are given.
const COLLATION_NAMES: &[&str] = &[
    "alnum", "alpha", "digit", "graph", "lower", "print", "punct", "space", "upper", "word",
];

/// Whether `pattern` is made of the forms the crate takes (its limits
/// aside, which short patterns never reach), and how many groups capture
/// in it: with the classes of the collation given where `classes` says
/// so, as `Regex::with_options` takes them, else with none, as
/// `Regex::new` reads a pattern.
pub fn recognize(pattern: &str, classes: bool) -> Option<usize> {
    read(pattern, true, classes).map(|reading| reading.groups)
}

/// Whether `pattern` is made of the forms the crate takes for a test of
/// a match, its limits aside: every group read as a group that does not
/// capture, as PostgreSQL reads it when its caller asks for no group;
/// with the classes of the collation given where `classes` says so.
pub fn recognize_without_groups(pattern: &str, classes: bool) -> bool {
    read(pattern, false, classes).is_some()
}

/// What a pattern of the forms reads of a collation, beside its groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// How many groups capture in it.
    pub groups: usize,
    /// Whether it names a class of the collation, by an escape or a name
    /// other than those PostgreSQL fixes.
    pub named: bool,
    /// Whether it reads a bound of a word, which reads the collation's
    /// `alnum`.
    pub bound: bool,
}

/// What `pattern` reads of a collation, where it is of the forms with
/// the classes of the collation given; none where it is not.
pub fn reads(pattern: &str) -> Option<Reading> {
    read(pattern, true, true)
}

/// The recognizer: with `capture` false, a `(` not followed by `?:` is
/// read as `(?:`; with `classes`, the class escapes and the names of the
/// classes of the collation are forms, and so are the bounds of a word,
/// read with the classes of each collation of the worlds of classes,
/// whose `alnum` holds among the characters of ASCII the letters and
/// digits, past them none under `C` and more under the others, whose
/// strings with a character past ASCII the crate may give up. A
/// constraint, an anchor, `^`, `$`, `\A` or `\Z`, or a bound
/// of a word, `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` or `[[:>:]]`, is an atom
/// anywhere, never followed by a quantifier.
fn read(pattern: &str, capture: bool, classes: bool) -> Option<Reading> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut reader = Reader {
        chars: &chars,
        at: 0,
        reading: Reading::default(),
        capture,
        classes,
    };
    reader.alternation()?;
    (reader.at == chars.len()).then_some(reader.reading)
}

struct Reader<'c> {
    chars: &'c [char],
    at: usize,
    reading: Reading,
    /// Whether a `(` not followed by `?:` captures.
    capture: bool,
    /// Whether the classes of the collation are given.
    classes: bool,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Branches up to a `)` or the end: whether a group that captures
    /// lies in them.
    fn alternation(&mut self) -> Option<bool> {
        let mut branches = vec![self.branch()?];
        while self.peek() == Some('|') {
            self.at += 1;
            branches.push(self.branch()?);
        }
        let captures = branches.contains(&true);
        if branches.len() > 1 && captures {
            return None;
        }
        Some(captures)
    }

    /// One or more pieces: whether a group that captures lies in them.
    fn branch(&mut self) -> Option<bool> {
        let mut captures = false;
        let mut pieces = 0;
        while !matches!(self.peek(), None | Some('|' | ')')) {
            captures |= self.piece()?;
            pieces += 1;
        }
        (pieces > 0).then_some(captures)
    }

    /// An atom and an optional quantifier, none after a constraint:
    /// whether a group that captures lies in it.
    fn piece(&mut self) -> Option<bool> {
        let rest = &self.chars[self.at..];
        let constraint = matches!(
            rest,
            ['^' | '$', ..] | ['\\', 'A' | 'Z' | 'y' | 'Y' | 'm' | 'M', ..]
        ) || (rest.first() == Some(&'[') && self.word_bracket(1));
        let captures = self.atom()?;
        if self.quantifier()? {
            if captures || constraint {
                return None;
            }
            if matches!(self.peek(), Some('?' | '*' | '+' | '{')) {
                return None;
            }
        }
        Some(captures)
    }

    /// Whether a quantifier was read; none when one is broken.
    fn quantifier(&mut self) -> Option<bool> {
        match self.peek() {
            Some('?' | '*' | '+') => {
                self.at += 1;
                Some(true)
            }
            Some('{') => {
                self.at += 1;
                let low = self.count()?;
                let high = if self.peek() == Some(',') {
                    self.at += 1;
                    if self.peek() == Some('}') {
                        None
                    } else {
                        Some(self.count()?)
                    }
                } else {
                    Some(low)
                };
                if self.peek() != Some('}') || high.is_some_and(|high| high < low) {
                    return None;
                }
                self.at += 1;
                Some(true)
            }
            _ => Some(false),
        }
    }

    /// A count: decimal digits, no leading zero but for 0, at most 255.
    fn count(&mut self) -> Option<u32> {
        let digits: String = self.chars[self.at..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if digits.is_empty() || (digits.len() > 1 && digits.starts_with('0')) || digits.len() > 3 {
            return None;
        }
        let value: u32 = digits.parse().ok()?;
        self.at += digits.len();
        (value <= 255).then_some(value)
    }

    /// Whether `[:<:]]` or `[:>:]]` follows `offset` characters on, the
    /// rest of a bound of a word written as a whole bracket expression.
    fn word_bracket(&self, offset: usize) -> bool {
        let rest = self.chars.get(self.at + offset..).unwrap_or_default();
        rest.starts_with(&['[', ':', '<', ':', ']', ']'])
            || rest.starts_with(&['[', ':', '>', ':', ']', ']'])
    }

    /// One atom: whether a group that captures lies in it.
    fn atom(&mut self) -> Option<bool> {
        let c = self.peek()?;
        self.at += 1;
        match c {
            '(' => {
                let capture = if self.peek() == Some('?') {
                    if self.chars.get(self.at + 1) != Some(&':') {
                        return None;
                    }
                    self.at += 2;
                    false
                } else {
                    self.reading.groups += usize::from(self.capture);
                    self.capture
                };
                let inside = self.alternation()?;
                if self.peek() != Some(')') {
                    return None;
                }
                self.at += 1;
                Some(capture || inside)
            }
            '[' if self.word_bracket(0) => {
                self.at += 6;
                self.reading.bound = true;
                self.classes.then_some(false)
            }
            '[' => self.bracket().then_some(false),
            '\\' => {
                let next = self.peek()?;
                self.at += 1;
                let class = CLASS_ESCAPES.contains(&next);
                let bound = matches!(next, 'y' | 'Y' | 'm' | 'M');
                self.reading.named |= class;
                self.reading.bound |= bound;
                let taken = matches!(next, 'n' | 'r' | 't' | 'A' | 'Z')
                    || (next.is_ascii() && !next.is_ascii_alphanumeric())
                    || (self.classes && (class || bound));
                taken.then_some(false)
            }
            '.' | '^' | '$' => Some(false),
            c if SPECIAL.contains(&c) => None,
            _ => Some(false),
        }
    }

    /// A bracket expression after its `[`, split into members and the `-`
    /// of ranges as PostgreSQL's lexer splits it: a `]` is a member when
    /// it is first, first after `^`, and closes it elsewhere; a `-` is a
    /// member when it is first, first after `^`, or before the closing
    /// `]`, and makes a range elsewhere, whatever the members before it
    /// hold. Then read as members and ranges, a class never an end of one.
    fn bracket(&mut self) -> bool {
        if self.peek() == Some('^') {
            self.at += 1;
        }
        let opened = self.at;
        let mut members = Vec::new();
        loop {
            let first = self.at == opened;
            let Some(c) = self.peek() else {
                return false;
            };
            self.at += 1;
            members.push(match c {
                ']' if !first => break,
                '-' if !first && self.peek() != Some(']') => Member::Dash,
                '\\' => {
                    let escape = self.peek();
                    self.at += 1;
                    if !(self.classes && escape.is_some_and(|e| CLASS_ESCAPES.contains(&e))) {
                        return false;
                    }
                    self.reading.named = true;
                    Member::Class
                }
                '[' if self.class_name() => Member::Class,
                // Any other `[`: a plain member, a collating element or an
                // equivalence class, none of them forms.
                '[' => return false,
                c => Member::Char(c),
            });
        }
        let mut i = 0;
        while i < members.len() {
            match (&members[i], members.get(i + 1), members.get(i + 2)) {
                (Member::Char(low), Some(Member::Dash), Some(Member::Char(high))) => {
                    if !range(*low, *high) {
                        return false;
                    }
                    i += 3;
                }
                (Member::Dash, ..) | (_, Some(Member::Dash), _) => return false,
                _ => i += 1,
            }
        }
        true
    }

    /// Whether a name of a class taken in this reading follows the `[`
    /// just read inside a bracket expression, `:name:]`, read past it
    /// where it does. A name ends at the first `:]`, as PostgreSQL's lexer
    /// reads it.
    fn class_name(&mut self) -> bool {
        if self.peek() != Some(':') {
            return false;
        }
        let rest = &self.chars[self.at + 1..];
        let Some(end) = rest.windows(2).position(|pair| pair == [':', ']']) else {
            return false;
        };
        let name: String = rest[..end].iter().collect();
        let named = COLLATION_NAMES.contains(&name.as_str());
        let taken = FIXED_NAMES.contains(&name.as_str()) || (self.classes && named);
        if taken {
            self.at += end + 3;
            self.reading.named |= named;
        }
        taken
    }
}

/// A member of a bracket expression as the recognizer splits it.
enum Member {
    /// A character standing for itself, or an end of a range.
    Char(char),
    /// A class, by an escape or a name.
    Class,
    /// A `-` that makes a range.
    Dash,
}

/// Whether `low-high` is a range of the forms: two letters of one case or
/// two digits of ASCII, in order.
fn range(low: char, high: char) -> bool {
    let kind = |c: char| {
        if c.is_ascii_lowercase() {
            1
        } else if c.is_ascii_uppercase() {
            2
        } else if c.is_ascii_digit() {
            3
        } else {
            0
        }
    };
    kind(low) != 0 && kind(low) == kind(high) && low <= high
}

/// The patterns of the world of answers: one to three pieces, every way
/// to put up to two groups that capture around runs of them, sibling or
/// nested, with and without both anchors; one or two pieces with one
/// anchor alone; two pieces joined by a `|` outside every group; a group
/// that captures inside one that does not, with a piece or a second group
/// that captures beside it; two groups that capture inside one that does
/// not, with a piece beside or between them; and plain parts before,
/// between and after two groups. Fewer atoms and quantifiers make the
/// longer patterns, so that the world stays small.
pub fn answers_world() -> Vec<String> {
    let mut patterns = Vec::new();
    let short = pieces(
        &["a", "b", ".", "[^a]", "(?:ab)", "(?:a|b)"],
        &["", "?", "*", "+"],
    );
    let middle = pieces(&["a", "b", ".", "(?:ab)"], &["", "?", "*"]);
    let long = pieces(&["a", "b"], &["", "*"]);
    for (count, pieces) in [(1, &short), (2, &middle), (3, &long)] {
        for sequence in sequences(pieces, count) {
            for groups in group_sets(count) {
                let body = render(&sequence, &groups, None);
                patterns.push(body.clone());
                patterns.push(format!("^{body}$"));
            }
        }
    }
    // One anchor alone: the leftmost start that reaches the end, and the
    // longest match from the start.
    for (count, pieces) in [(1, &short), (2, &middle)] {
        for sequence in sequences(pieces, count) {
            for groups in group_sets(count)
                .into_iter()
                .filter(|groups| groups.len() < 2)
            {
                let body = render(&sequence, &groups, None);
                patterns.push(format!("^{body}"));
                patterns.push(format!("{body}$"));
            }
        }
    }
    // A `|` outside every group: the longest of the branches.
    for left in &middle {
        for right in &middle {
            patterns.push(format!("{left}|{right}"));
        }
    }
    // A group that captures inside one that does not, whose tree takes the
    // group's place in the branch and so moves the concatenations.
    let small = pieces(&["a", "b", "(?:ab)"], &["", "?", "*"]);
    for x in &small {
        for y in &small {
            for z in ["", "a", "b*"] {
                let mut bodies = vec![format!("(?:{x}({y})){z}"), format!("{z}(?:({x}){y})")];
                // With no third piece, this one is the first.
                if !z.is_empty() {
                    bodies.push(format!("(?:{x}({y}){z})"));
                }
                for body in bodies {
                    patterns.push(body.clone());
                    patterns.push(format!("^{body}$"));
                }
            }
        }
    }
    // A group that does not capture, with one inside, beside a piece or a
    // second group that captures.
    for x in &small {
        for y in &small {
            for z in ["a", "b*"] {
                for body in [
                    format!("(?:({x}){y}){z}"),
                    format!("(?:({x}){y})({z})"),
                    format!("(?:{x}({y}))({z})"),
                    format!("({z})(?:{x}({y}))"),
                ] {
                    patterns.push(body.clone());
                    patterns.push(format!("^{body}$"));
                }
            }
        }
    }
    // Two groups that capture inside one that does not, with a piece
    // beside or between them.
    let pair = ["a*", "a?", "(?:ab)*", "b"];
    for x in pair {
        for y in pair {
            for z in ["b*", "a"] {
                for body in [
                    format!("(?:({x})({y})){z}"),
                    format!("{z}(?:({x})({y}))"),
                    format!("(?:({x}){z}({y}))"),
                    format!("(?:{z}({x})({y}))"),
                    format!("(?:({x})({y}){z})"),
                ] {
                    patterns.push(body.clone());
                    patterns.push(format!("^{body}$"));
                }
            }
        }
    }
    // Plain parts before, between and after two groups.
    for p0 in ["a*", "b?"] {
        for c1 in ["a*", "b*"] {
            for p2 in ["a*", "b?"] {
                for c3 in ["a*", "b*"] {
                    for p4 in ["a*", "b?"] {
                        let body = format!("{p0}({c1}){p2}({c3}){p4}");
                        patterns.push(body.clone());
                        patterns.push(format!("^{body}$"));
                    }
                }
            }
        }
    }
    patterns
}

/// The patterns of the world of tests, which the crate takes only with
/// their groups read as groups that do not capture: the shapes of the
/// world of answers with a group that captures quantified or under a
/// `|`. One piece, or two of fewer atoms, with up to two groups, one of
/// them quantified, with and without both anchors; a `|` over one or two
/// groups; a quantified group that holds a `|`, with and without both
/// anchors; and a group under a `|` inside a group, before a piece, with
/// and without both anchors.
pub fn tests_world() -> Vec<String> {
    let mut patterns = Vec::new();
    let short = pieces(
        &["a", "b", ".", "[^a]", "(?:ab)", "(?:a|b)"],
        &["", "?", "*", "+"],
    );
    let long = pieces(&["a", "b"], &["", "*"]);
    let small = pieces(&["a", "b", "(?:ab)"], &["", "?", "*"]);
    for (count, pieces) in [(1, &short), (2, &long)] {
        for sequence in sequences(pieces, count) {
            for groups in group_sets(count) {
                for quantified in 0..groups.len() {
                    for quantifier in ["?", "*", "+"] {
                        let body = render(&sequence, &groups, Some((quantified, quantifier)));
                        patterns.push(body.clone());
                        patterns.push(format!("^{body}$"));
                    }
                }
            }
        }
    }
    for x in &small {
        for y in &small {
            // Anchors with a `|` outside every group are not of the forms.
            patterns.push(format!("({x})|{y}"));
            patterns.push(format!("{x}|({y})"));
            patterns.push(format!("({x})|({y})"));
            let mut bodies: Vec<String> = ["?", "*", "+"]
                .iter()
                .map(|q| format!("({x}|{y}){q}"))
                .collect();
            for z in ["a", "b*"] {
                bodies.push(format!("(?:({x})|{y}){z}"));
                bodies.push(format!("({x}|({y})){z}"));
            }
            for body in bodies {
                patterns.push(body.clone());
                patterns.push(format!("^{body}$"));
            }
        }
    }
    patterns
}

/// Every piece of one of `atoms` and one of `quantifiers`.
fn pieces(atoms: &[&str], quantifiers: &[&str]) -> Vec<String> {
    atoms
        .iter()
        .flat_map(|atom| quantifiers.iter().map(move |q| format!("{atom}{q}")))
        .collect()
}

/// The patterns of the world of replacements: one or two pieces of `a`
/// and `b`, with at least one group that captures, with and without both
/// anchors.
pub fn replacement_world() -> Vec<String> {
    let pieces: Vec<String> = ["a", "b"]
        .iter()
        .flat_map(|atom| ["", "?", "*"].iter().map(move |q| format!("{atom}{q}")))
        .collect();
    let mut patterns = Vec::new();
    for count in 1..=2 {
        for sequence in sequences(&pieces, count) {
            for groups in group_sets(count)
                .into_iter()
                .filter(|groups| !groups.is_empty())
            {
                let body = render(&sequence, &groups, None);
                patterns.push(body.clone());
                patterns.push(format!("^{body}$"));
            }
        }
    }
    patterns
}

/// The atoms of a world of case of one piece: letters whose cases differ
/// by collation or leave the letter out, as the Kelvin sign, `ſ` and `ǅ`,
/// a `.`, a range, a single member and a bracket expression with `^`.
pub const CASE_ATOMS: &[&str] = &[
    "a", "A", "é", "ſ", "\u{212A}", "ǅ", "σ", "ς", ".", "[a-c]", "[ǅ]", "[^A]",
];
/// The atoms of a world of case of two pieces.
pub const CASE_PAIRS: &[&str] = &["a", "ſ", "ǅ"];

/// The patterns of a world of case: each atom of [`CASE_ATOMS`] with `?`,
/// `*` or none, inside a group that captures or not, 144; and two of
/// [`CASE_PAIRS`], each with `*` or none, with a group that captures
/// around one or none, 216; each with both anchors and without.
pub fn case_world() -> Vec<String> {
    let mut bodies = Vec::new();
    for piece in pieces(CASE_ATOMS, &["", "?", "*"]) {
        bodies.push(format!("({piece})"));
        bodies.push(piece);
    }
    for sequence in sequences(&pieces(CASE_PAIRS, &["", "*"]), 2) {
        for groups in [vec![], vec![(0, 0)], vec![(1, 1)]] {
            bodies.push(render(&sequence, &groups, None));
        }
    }
    bodies
        .into_iter()
        .flat_map(|body| [format!("^{body}$"), body])
        .collect()
}

/// The atoms of a world of classes of one piece: each escape alone, the
/// classes of letters, of punctuation and of printing, a bracket
/// expression with `^` of a class, a class among characters, two classes
/// together, a complemented class inside a bracket expression, and one of
/// the classes PostgreSQL fixes.
pub const CLASS_ATOMS: &[&str] = &[
    r"\d",
    r"\D",
    r"\s",
    r"\S",
    r"\w",
    r"\W",
    "[[:alpha:]]",
    "[[:upper:]]",
    "[[:lower:]]",
    "[[:punct:]]",
    "[[:print:]]",
    "[^[:alnum:]]",
    r"[\w.-]",
    "[[:space:][:digit:]]",
    r"[^\D]",
    "[[:xdigit:]]",
];
/// The atoms of a world of classes of two pieces.
pub const CLASS_PAIRS: &[&str] = &[r"\d", r"\w", "[[:upper:]]"];

/// The patterns of a world of classes, of the forms with the classes of
/// the collation given: each atom of [`CLASS_ATOMS`] with `+`, `*` or
/// none, inside a group that captures or not, 96; and two of
/// [`CLASS_PAIRS`], each with `+` or none, with a group that captures
/// around one or none, 108; each with both anchors and without.
pub fn class_world() -> Vec<String> {
    let mut bodies = Vec::new();
    for piece in pieces(CLASS_ATOMS, &["", "+", "*"]) {
        bodies.push(format!("({piece})"));
        bodies.push(piece);
    }
    for sequence in sequences(&pieces(CLASS_PAIRS, &["", "+"]), 2) {
        for groups in [vec![], vec![(0, 0)], vec![(1, 1)]] {
            bodies.push(render(&sequence, &groups, None));
        }
    }
    bodies
        .into_iter()
        .flat_map(|body| [format!("^{body}$"), body])
        .collect()
}

/// The anchors of the world of constraints.
pub const ANCHORS: &[&str] = &["^", "$", r"\A", r"\Z"];
/// The bounds of a word of the world of constraints, read with the
/// classes of `C`.
pub const BOUNDS: &[&str] = &[r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]"];
/// The atoms beside them: a letter, a space, any character, and a part
/// that may be empty.
const CONSTRAINT_ATOMS: &[&str] = &["a", " ", ".", "a*"];

/// The patterns of the world of constraints, of the atoms of
/// [`CONSTRAINT_ATOMS`] and the constraints of [`ANCHORS`]: one or two
/// parts, a group that captures around one or none; three parts of `a`,
/// a space, `a*`, `^` and `$` with a constraint among them, `\A` and `\Z`
/// reading as `^` and `$`, a group around one or none; a `|` outside every
/// group between a constraint and a part, or two; a `|` inside a group
/// that captures or not, of a constraint and a part, beside a part; and a
/// group that does not capture holding a constraint, quantified, alone,
/// before a part and after it. Then the bounds' part, each pattern with a
/// bound of [`BOUNDS`], read with the classes of `C`: one or two parts of
/// the atoms and every constraint, a group around one or none; three
/// parts of `a`, a space, `a*`, `\y` and `\Y`, a group around one or
/// none; a `|` outside every group between a bound and a part, or two; a
/// `|` inside a group of a bound and a part, beside a part; and a group
/// that does not capture holding a bound, quantified, alone, before a
/// part and after it.
pub fn constraints_world() -> Vec<String> {
    let mut patterns = Vec::new();
    let around = |count: usize| {
        std::iter::once(Vec::new()).chain((0..count).map(|piece| vec![(piece, piece)]))
    };
    let parts: Vec<String> = CONSTRAINT_ATOMS
        .iter()
        .chain(ANCHORS)
        .map(|part| (*part).to_string())
        .collect();
    for count in 1..=2 {
        for sequence in sequences(&parts, count) {
            for groups in around(count) {
                patterns.push(render(&sequence, &groups, None));
            }
        }
    }
    let three: Vec<String> = ["a", " ", "a*", "^", "$"].map(String::from).into();
    for sequence in sequences(&three, 3) {
        if sequence.iter().any(|part| part == "^" || part == "$") {
            for groups in around(3) {
                patterns.push(render(&sequence, &groups, None));
            }
        }
    }
    let sides = ["^", "$", r"\A", r"\Z", "a", " ", "^a", "a$"];
    for x in sides {
        for y in sides {
            patterns.push(format!("{x}|{y}"));
        }
    }
    for x in ANCHORS {
        for y in ["a", " ", "^", "$"] {
            for z in ["a", "a*", " "] {
                patterns.push(format!("({x}|{y}){z}"));
                patterns.push(format!("{z}(?:{y}|{x})"));
            }
        }
    }
    let quantified = |patterns: &mut Vec<String>, bodies: &[&str]| {
        for body in bodies {
            for quantifier in ["?", "*", "+", "{2}"] {
                let part = format!("(?:{body}){quantifier}");
                patterns.push(part.clone());
                patterns.push(format!("{part}a"));
                patterns.push(format!("a{part}"));
            }
        }
    };
    quantified(
        &mut patterns,
        &["^", "$", "^a", "a$", "^|a", "$|a", r"\Aa", r"a\Z"],
    );
    let bound = |part: &str| BOUNDS.iter().any(|bound| part.contains(bound));
    let parts: Vec<String> = parts
        .into_iter()
        .chain(BOUNDS.iter().map(|part| (*part).to_string()))
        .collect();
    for count in 1..=2 {
        for sequence in sequences(&parts, count) {
            if sequence.iter().any(|part| bound(part)) {
                for groups in around(count) {
                    patterns.push(render(&sequence, &groups, None));
                }
            }
        }
    }
    let three: Vec<String> = ["a", " ", "a*", r"\y", r"\Y"].map(String::from).into();
    for sequence in sequences(&three, 3) {
        if sequence.iter().any(|part| bound(part)) {
            for groups in around(3) {
                patterns.push(render(&sequence, &groups, None));
            }
        }
    }
    let sides = [r"\y", r"\Y", r"\m", r"\M", "a", " ", r"\ya", r"a\y"];
    for x in sides {
        for y in sides {
            if bound(x) || bound(y) {
                patterns.push(format!("{x}|{y}"));
            }
        }
    }
    for x in BOUNDS {
        for y in ["a", " ", "^", r"\y"] {
            for z in ["a", "a*", " "] {
                patterns.push(format!("({x}|{y}){z}"));
                patterns.push(format!("{z}(?:{y}|{x})"));
            }
        }
    }
    quantified(
        &mut patterns,
        &[
            r"\y", r"\Y", r"\m", r"\M", r"\ya", r"a\y", r"\y|a", "[[:<:]]a",
        ],
    );
    patterns
}

/// Every sequence of `count` pieces.
fn sequences(pieces: &[String], count: usize) -> Vec<Vec<String>> {
    let mut sequences = vec![Vec::new()];
    for _ in 0..count {
        sequences = sequences
            .into_iter()
            .flat_map(|sequence| {
                pieces.iter().map(move |piece| {
                    let mut longer = sequence.clone();
                    longer.push(piece.clone());
                    longer
                })
            })
            .collect();
    }
    sequences
}

/// Every set of up to two runs of `count` pieces, each run from a first to
/// a last piece, that do not cross: apart, nested, or the same run twice.
fn group_sets(count: usize) -> Vec<Vec<(usize, usize)>> {
    let runs: Vec<(usize, usize)> = (0..count)
        .flat_map(|first| (first..count).map(move |last| (first, last)))
        .collect();
    let mut sets = vec![Vec::new()];
    for (i, &one) in runs.iter().enumerate() {
        sets.push(vec![one]);
        for &other in &runs[i..] {
            let apart = one.1 < other.0 || other.1 < one.0;
            let nested =
                (one.0 <= other.0 && other.1 <= one.1) || (other.0 <= one.0 && one.1 <= other.1);
            if apart || nested {
                sets.push(vec![one, other]);
            }
        }
    }
    sets
}

/// The pattern of `sequence` with a `(` before and a `)` after each run,
/// the longer of two runs that start or end together outside, and with
/// `quantified`, a quantifier after the `)` of one of the runs, by its
/// index in `groups`; of two over one run, the first is inside.
fn render(
    sequence: &[String],
    groups: &[(usize, usize)],
    quantified: Option<(usize, &str)>,
) -> String {
    let mut text = String::new();
    for (i, piece) in sequence.iter().enumerate() {
        let opens = groups.iter().filter(|&&(first, _)| first == i).count();
        text.push_str(&"(".repeat(opens));
        text.push_str(piece);
        // The inner run closes first: the one that starts later.
        let mut closes: Vec<usize> = (0..groups.len())
            .filter(|&run| groups[run].1 == i)
            .collect();
        closes.sort_by_key(|&run| (std::cmp::Reverse(groups[run].0), run));
        for run in closes {
            text.push(')');
            if let Some((quantified, quantifier)) = quantified
                && quantified == run
            {
                text.push_str(quantifier);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_forms() {
        for pattern in [
            r"^https?://(?:www\.)?([^/]+)/.*$",
            "a",
            "[]a]",
            "[a-]",
            "[--]",
            "[]-]",
            "a{0}",
            "a{1,}",
            "((a))",
            "(a|b)",
            r"a\\$",
            r"a\$",
            r"\n",
        ] {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
        }
        assert_eq!(recognize("(a)(?:b(c))", false), Some(2));
        for pattern in [
            "",
            "(a)|b",
            "a|(b)",
            "(a)*",
            "a**",
            "a*?",
            "a{01}",
            "a{256}",
            r"\d",
            "[a-c-e]",
            "[A-z]",
            "[--a]",
            "[]",
            "()",
            "a|",
            "(?=a)",
            "]",
            "{",
            "^*",
            r"\A+",
            "a$?",
            "(?:a|^{2})",
            "^{",
            r"[\A]",
            r"[a\Z]",
            r"\z",
            r"\b",
        ] {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            assert!(
                !recognize_without_groups(pattern, false) || pattern.contains('('),
                "{pattern:?}"
            );
        }
        // The anchors anywhere, and a group that holds one quantified
        // where it does not capture.
        for pattern in [
            "^",
            "$",
            "^$",
            "^a|b",
            "a|b$",
            "a^",
            "a^b",
            "^^a",
            "a$$",
            "(^|/)x$",
            r"\Aa|b\Z",
            "(?:^a)*b",
            "(?:$|a)+",
            r"x(?:\A){2}",
        ] {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
        }
        assert_eq!(recognize("(^)(a|$)", false), Some(2));
        assert!(recognize("(^)+x", false).is_none());
        assert!(recognize_without_groups("(^)+x", false));
        // Without groups: the forms refused only for a group that
        // captures are taken, a back reference and the rest are not.
        for pattern in [
            r"^https?://(www\.)?([^/]+)/",
            "(a)*",
            "(a)|b",
            "a|(b)",
            "((a)|b)*",
            "(a|b)+c",
            "^(a|b)?$",
            "^(a)|b",
            "(a)|b$",
            "(^)+",
        ] {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            assert!(recognize_without_groups(pattern, false), "{pattern:?}");
        }
        for pattern in [r"(a)\1", "(a)**", "(?=a)", "()", "(a", "(^*)", "(^)+*"] {
            assert!(!recognize_without_groups(pattern, false), "{pattern:?}");
        }
    }

    /// The classes PostgreSQL fixes are forms in every reading; those of
    /// the collation, by an escape or a name, only where its classes are
    /// given, each a member of a bracket expression and never an end of a
    /// range; a `]` or a `-` is a member by its place after `[` or `[^`.
    #[test]
    fn recognizes_the_classes() {
        for pattern in [
            "[[:ascii:]]",
            "[^[:blank:]]",
            "[[:cntrl:]a]",
            "[[:xdigit:]]+",
            "[]-]",
            "[-[:blank:]]",
        ] {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
        }
        for pattern in [
            r"\d",
            r"\D+",
            r"^(\s)\S$",
            r"\w*\W",
            r"[\w.-]",
            r"[^\D]",
            r"[a\D]",
            r"[\d-]",
            r"[-\d]",
            r"[]\d]",
            "[[:alpha:]]",
            "[^[:alnum:]]",
            "[[:space:][:digit:]_]",
            "[[:word:]]",
            "[[:alpha:]-]",
            "[a-c[:upper:]]",
        ] {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            assert!(!recognize_without_groups(pattern, false), "{pattern:?}");
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
            assert!(recognize_without_groups(pattern, true), "{pattern:?}");
        }
        assert_eq!(recognize(r"(\d)(?:[[:alpha:]](\w))", true), Some(2));
        assert!(recognize(r"(\d)*", true).is_none());
        assert!(recognize_without_groups(r"(\d)*", true));
        // The bounds of a word, read with the classes of `C`, constraints
        // never quantified, a group around one quantified where it does
        // not capture.
        for pattern in [
            r"\y",
            r"\Y",
            r"\m",
            r"\M",
            "[[:<:]]",
            "[[:>:]]",
            r"\yword\y",
            r"\m\w+\M",
            "a[[:>:]]|[[:<:]]b",
            r"(?:\y)?a",
            r"(\y|^)x",
        ] {
            assert!(recognize(pattern, false).is_none(), "{pattern:?}");
            assert!(!recognize_without_groups(pattern, false), "{pattern:?}");
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
            assert!(recognize_without_groups(pattern, true), "{pattern:?}");
        }
        assert!(recognize(r"(\y)+", true).is_none());
        assert!(recognize_without_groups(r"(\y)+", true));
        for pattern in [
            r"\x",
            r"\y+",
            r"a\M?",
            "[[:<:]]*",
            r"\Y{2}",
            "[[:<:]a]",
            "[^[:<:]]",
            "[[:<:]",
            r"[\y]",
            r"[\m]",
            r"[\n]",
            r"[\x]",
            r"[\]",
            "[[:foo:]]",
            "[[.a.]]",
            "[[=a=]]",
            "[[a]",
            "[[:alpha:]",
            "[[:alpha]]",
            r"[\w-z]",
            r"[a-\d]",
            r"[\d-\d]",
            "[[:alpha:]-z]",
            "[a-[:alpha:]]",
            r"[\d]x]",
            "[a-c-e]",
        ] {
            assert!(recognize(pattern, true).is_none(), "{pattern:?}");
            assert!(!recognize_without_groups(pattern, true), "{pattern:?}");
        }
    }

    /// What a pattern reads of a collation: a class it names by an escape
    /// or a name of the collation's, not by one PostgreSQL fixes, and a
    /// bound of a word by each of its spellings, not an escaped `\`.
    #[test]
    fn what_a_pattern_reads() {
        let read = |pattern: &str| reads(pattern).map(|r| (r.groups, r.named, r.bound));
        assert_eq!(read("(a)^b$"), Some((1, false, false)));
        assert_eq!(read(r"\d"), Some((0, true, false)));
        assert_eq!(read(r"[a\w]"), Some((0, true, false)));
        assert_eq!(read("[[:alpha:]]"), Some((0, true, false)));
        assert_eq!(read("[[:xdigit:]]"), Some((0, false, false)));
        for bound in [r"\y", r"\Y", r"\m", r"\M", "[[:<:]]", "[[:>:]]"] {
            assert_eq!(
                read(&format!("(a){bound}")),
                Some((1, false, true)),
                "{bound}"
            );
        }
        assert_eq!(read(r"\y\w+"), Some((0, true, true)));
        assert_eq!(read(r"\\y"), Some((0, false, false)));
        assert_eq!(read(r"\y*"), None);
        assert_eq!(read(r"[\y]"), None);
    }

    #[test]
    fn group_sets_of_runs() {
        assert_eq!(group_sets(1).len(), 3);
        assert_eq!(group_sets(2).len(), 10);
        assert_eq!(group_sets(3).len(), 27);
        assert_eq!(
            render(&["a".into(), "b".into()], &[(0, 1), (0, 0)], None),
            "((a)b)"
        );
        let ab = ["a".into(), "b".into()];
        assert_eq!(render(&ab, &[(0, 1), (0, 0)], Some((1, "*"))), "((a)*b)");
        assert_eq!(render(&ab, &[(0, 1), (0, 0)], Some((0, "?"))), "((a)b)?");
        assert_eq!(render(&ab, &[(0, 0), (0, 0)], Some((0, "+"))), "((a)+)b");
        assert_eq!(render(&ab, &[(0, 0), (0, 0)], Some((1, "+"))), "((a))+b");
        assert_eq!(render(&ab, &[(0, 0), (1, 1)], Some((1, "?"))), "(a)(b)?");
    }

    #[test]
    fn the_world_of_answers_holds_the_shapes() {
        let world = answers_world();
        for pattern in [
            "^(?:ab)?(b*)$",
            "(?:a?((?:ab)?))b*",
            "(?:(a?)(?:ab)?)b*",
            "(?:(a?)(?:ab)?)(b*)",
            "(?:(a*)((?:ab)*))b*",
            "a*(a*)b?(b*)a*",
            "a|(?:ab)",
            "^a*(b)",
            "(a*)b?$",
        ] {
            assert!(world.iter().any(|made| made == pattern), "{pattern:?}");
        }
    }

    #[test]
    fn the_worlds_are_of_the_forms_once() {
        for world in [answers_world(), replacement_world()] {
            let mut seen = std::collections::HashSet::new();
            for pattern in world {
                assert!(recognize(&pattern, false).is_some(), "{pattern:?}");
                assert!(recognize_without_groups(&pattern, false), "{pattern:?}");
                assert!(seen.insert(pattern.clone()), "{pattern:?} twice");
            }
        }
        // The world of tests holds only the forms of a test alone.
        let mut seen = std::collections::HashSet::new();
        for pattern in tests_world() {
            assert!(recognize(&pattern, false).is_none(), "{pattern:?}");
            assert!(recognize_without_groups(&pattern, false), "{pattern:?}");
            assert!(seen.insert(pattern.clone()), "{pattern:?} twice");
        }
        for pattern in ["(a*)?", "^((a)b*)+$", "(?:(b)|a?)b*", "(a|(?:ab)*)+"] {
            assert!(seen.contains(pattern), "{pattern:?}");
        }
    }

    /// The world of constraints holds every shape it names once, each of
    /// the forms with its groups.
    #[test]
    fn the_world_of_constraints_is_of_the_forms_once() {
        let world = constraints_world();
        let seen: std::collections::HashSet<&str> = world.iter().map(String::as_str).collect();
        assert_eq!(seen.len(), world.len());
        for pattern in &world {
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
        }
        for pattern in [
            "^",
            r"\Z",
            r"\y",
            "[[:>:]]",
            r"a*\Y",
            r"(\m)a",
            r"^[[:<:]]",
            r"a \y",
            r"\ya|a\y",
            r"(\M| )a*",
            r"a(?:\y|[[:<:]])",
            r"(?:\y)?a",
            r"a(?:[[:<:]]a){2}",
            "(^)a*",
            "a( )$",
            "^a*$",
            "(^) a",
            "^a|a$",
            r"(\A| )a*",
            r" (?:$|\Z)",
            "(?:^a)*",
            "a(?:$|a)+",
            r"(?:\Aa){2}a",
        ] {
            assert!(seen.contains(pattern), "{pattern:?}");
        }
    }

    #[test]
    fn the_world_of_classes_is_of_the_forms_with_classes_once() {
        let world = class_world();
        assert_eq!(world.len(), 2 * (96 + 108));
        let seen: std::collections::HashSet<&str> = world.iter().map(String::as_str).collect();
        assert_eq!(seen.len(), world.len());
        for pattern in &world {
            assert!(recognize(pattern, true).is_some(), "{pattern:?}");
        }
        for pattern in [
            r"^([\w.-]+)$",
            "[[:xdigit:]]*",
            r"^\d+(\w)$",
            r"(\d)[[:upper:]]",
        ] {
            assert!(seen.contains(pattern), "{pattern:?}");
        }
    }

    #[test]
    fn the_world_of_case_is_of_the_forms_once() {
        let world = case_world();
        assert_eq!(world.len(), 144 + 216);
        let seen: std::collections::HashSet<&str> = world.iter().map(String::as_str).collect();
        assert_eq!(seen.len(), world.len());
        for pattern in &world {
            assert!(recognize(pattern, false).is_some(), "{pattern:?}");
        }
        for pattern in ["^([ǅ]*)$", "[^A]?", "\u{212A}", "^ſ*(ǅ)$", "(a*)ſ"] {
            assert!(seen.contains(pattern), "{pattern:?}");
        }
    }
}
