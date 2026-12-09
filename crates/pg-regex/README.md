# pg-regex

Regular expressions with PostgreSQL's answers. A **regular expression**,
or **pattern**, describes a set of strings; it **matches** a string when
some piece of the string, the **match**, is in that set. Where a pattern
could match a string in several ways, PostgreSQL's engine chooses one by
rules of its own, which are not the rules of Perl that most engines,
Rust's `regex` among them, follow. This crate gives PostgreSQL's choice.

- **PostgreSQL's syntax.** The crate reads PostgreSQL's advanced regular
  expressions as `regexp_replace` without flags reads them: case
  matters, and a newline is an ordinary character, which `.` and
  `[^...]` match; or without regard to case, as with the flag `i`.
- **Only what it can answer as PostgreSQL does.** It takes a set of
  forms of a pattern, listed at [`Regex::new`], and refuses every other
  pattern with a [`Refusal`], so that its caller can leave that pattern
  to PostgreSQL. A refusal is always safe; a pattern taken is one whose
  answers are PostgreSQL's.
- **PostgreSQL's choice of a match.** The match starts at the leftmost
  position where any match starts and is the longest from there. It is
  then divided among the pattern's parts by the tree PostgreSQL builds
  of the pattern: at each concatenation the left part takes the longest
  piece that lets the right part match the rest. A **group**, a part in
  parentheses that captures, covers the piece its part was given.
- **Anchors anywhere.** `^` and `\A` match at the start of the string,
  `$` and `\Z` at its end, anywhere in a pattern: beside a `|`, as the
  trim `^\s+|\s+$`, or inside a group, as `(^|/)x`. They read the whole
  string, whatever the place a search begins: from a place past the
  first character, `^` matches nowhere. A quantifier right after one is
  PostgreSQL's error, and refused.
- **A test of a match.** [`Regex::new_without_groups`] compiles a
  pattern as PostgreSQL compiles it for `~`, `regexp_like` and the
  other calls that ask for no group: every group is read as a group
  that does not capture. So a quantified group, as `(www\.)?`, which
  [`Regex::new`] refuses, is taken. Its answer is whether a string
  matches and the bounds of the match.
- **Without regard to case.** [`Regex::with_options`] compiles a
  pattern as PostgreSQL compiles it with the flag `i`, for `~*` and the
  functions that take flags, with its groups or without them. PostgreSQL
  folds the pattern, not the string: each character stands for its
  lower and its upper case by the mapping of one character of the
  call's collation, which differs between collations, as a Turkish one
  makes `İ` the upper case of `i`. The crate links no library of
  collations: its caller gives the lower and upper case of the
  characters as [`Cases`], rows the crate reads while it compiles, and
  a pattern with a character the rows lack is refused.
- **Classes of a collation.** PostgreSQL takes the characters of `\d`,
  `\s`, `\w` and of the classes named in a bracket expression, as
  `[[:alpha:]]`, from the call's collation, by its test of one
  character: `\w` matches `é` under `pg_c_utf8`, not under `C`.
  [`Regex::with_options`] reads them by the ranges of characters its
  caller gives for each [`Class`] as [`Classes`], also without regard
  to case, and refuses a pattern that reads a class not given. The four
  classes PostgreSQL fixes whatever the collation, `ascii`, `blank`,
  `cntrl` and `xdigit`, every reading takes.
- **PostgreSQL's replacement.** A [`Replacement`] writes, for a batch
  of strings and their matches, the strings `regexp_replace` returns,
  into one buffer of the caller whose length it gives first.
- **Every match.** [`Regex::matches`] gives the matches of a string one
  after another from a start counted in characters, as
  `regexp_replace` with the flag `g` finds them: each search from the
  end of the match before it, a character further after an empty
  match. [`Replacement::replace_every`] gives the string with them
  replaced, a piece at a time. Their work stays within the string's
  length times a constant of the pattern and of the replacement: a
  string whose walks or whose replacement would pass a budget of its
  own is given up, and left to PostgreSQL.
- **The first match from a start.** [`Regex::find_batch_from`] gives
  the first of those matches for each string of a batch, as
  `regexp_replace` with a start and without `g` finds it, within the
  work of the first match and a count of the characters before the
  start.
- **No memory taken by a call.** Once a pattern is compiled and a
  replacement parsed, a call over a batch uses only the room its caller
  gives. A match's steps grow with the bytes and the strings, times a
  constant of the pattern; a replacement's with the bytes it writes and
  the strings, times a constant of the replacement.
- **A bounded stack.** Compiling and each call take no more of the
  caller's stack than [`Regex::new`] documents, so that a caller whose
  process cannot catch an overflow, as a database's backend, can bound
  what it leaves below its own check of the stack.
- **Calls within a budget.** Every call over strings takes a budget of
  steps, which it lessens, and stops before a unit of work once it is
  spent: it does at most its budget and one unit, and says which strings
  it finished. Where what is left covers the most the work can take,
  known before it starts, it checks once. A caller that must stay able
  to cancel a long call, as a database must, gives a budget, checks for
  its own interrupts between calls, and takes the rest again with a new
  budget.
- **No PostgreSQL needed.** The crate is plain Rust, with no unsafe
  code, and depends directly on `regex-automata` and `regex-syntax`
  alone, with `memchr` and `aho-corasick`, which they bring, for the
  searches of literals.

The answers are those of a PostgreSQL server whose encoding is UTF-8,
under a deterministic collation, for strings a `text` of such a server
can hold: valid UTF-8 without the character U+0000; for a pattern
compiled without regard to case, under a deterministic collation whose
lower and upper case of the characters it folds are those its caller
gave; for a pattern compiled with classes, under one whose classes hold
the characters its caller gave. PostgreSQL refuses regular expressions
under a collation that is not deterministic, so a caller leaves those
to it; the forms the crate takes do not depend on the collation, but
on the classes given.

```
use pg_regex::{Cases, Class, Classes, Options, Regex, RefusalKind, Replacement};

// The domain of an address, as ClickBench's query 29 takes it.
let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
assert_eq!(domain.groups(), 1);

// A test of a match: no group captures, so a quantified one is taken.
let site = Regex::new_without_groups(r"^https?://(www\.)?([^/]+)/")?;
assert_eq!(site.groups(), 0);

// Back references are PostgreSQL's alone.
let refusal = Regex::new(r"(a)\1").unwrap_err();
assert_eq!(refusal.kind(), RefusalKind::Form);
assert!(Regex::new_without_groups(r"(a)\1").is_err());

// Every match, as `regexp_replace('a1b22c333', '[0-9]+', '#', 'g')`
// replaces them: `a#b#c#`.
let digits = Regex::new("[0-9]+")?;
let mut scratch = [0; Regex::scratch_words(9)];
let mut budget = u64::MAX;
let mut replaced = Vec::new();
Replacement::new("#").replace_every(&digits, b"a1b22c333", 0, &mut scratch, &mut budget, |piece| {
    replaced.extend_from_slice(piece);
})?;
assert_eq!(replaced, b"a#b#c#");

// Without regard to case, as `~*` reads it under the collation `C`,
// whose cases are ASCII's: the rows of ASCII hold every character of
// the pattern.
let rows: Vec<_> = ('\0'..='\u{7f}')
    .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
    .collect();
let cases = Cases::new(&rows).ok_or("rows out of order")?;
let options = Options::new().without_groups(true).case_insensitive(cases);
let site = Regex::with_options(r"^HTTPS?://(WWW\.)?([^/]+)/", options)?;
let found = site.find(b"http://Example.com/", &mut scratch, &mut budget)?;
assert_eq!(found.get(0), Some(0..19));

// `\s+` and `\d+` by the spaces and digits of `C`, which a caller reads
// from its collation; a class not given, as `\w`'s `alnum`, is refused.
let (spaces, digits) = ([('\t', '\r'), (' ', ' ')], [('0', '9')]);
let classes = Classes::new()
    .with(Class::Space, &spaces)
    .and_then(|classes| classes.with(Class::Digit, &digits))
    .ok_or("ranges out of order")?;
let options = Options::new().classes(classes);
let fields = Regex::with_options(r"^\s*(\d+)\s+(\d+)", options)?;
let found = fields.find(b" 12\t345", &mut scratch, &mut budget)?;
assert_eq!((found.get(1), found.get(2)), (Some(1..3), Some(4..7)));
assert!(Regex::with_options(r"\w+", options).is_err());

// The trim, `regexp_replace('  a b\t', '^\s+|\s+$', '', 'g')`: the
// first search takes the spaces at the start, the second those at the
// end, and the space inside is no match.
let trim = Regex::with_options(r"^\s+|\s+$", options)?;
let mut trimmed = Vec::new();
Replacement::new("").replace_every(&trim, b"  a b\t", 0, &mut scratch, &mut budget, |piece| {
    trimmed.extend_from_slice(piece);
})?;
assert_eq!(trimmed, b"a b");
# Ok::<(), Box<dyn std::error::Error>>(())
```
