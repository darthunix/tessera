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
  `[^...]` match.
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
- **No PostgreSQL needed.** The crate is plain Rust, with no unsafe
  code, and depends on `regex-automata` and `regex-syntax` alone.

The answers are those of a PostgreSQL server whose encoding is UTF-8,
under a deterministic collation, for strings a `text` of such a server
can hold: valid UTF-8 without the character U+0000. PostgreSQL refuses
regular expressions under a collation that is not deterministic, so a
caller leaves those to it; the forms the crate takes do not depend on
the collation.

```
use pg_regex::{Regex, RefusalKind};

// The domain of an address, as ClickBench's query 29 takes it.
let domain = Regex::new(r"^https?://(?:www\.)?([^/]+)/.*$")?;
assert_eq!(domain.groups(), 1);

// Back references are PostgreSQL's alone.
let refusal = Regex::new(r"(a)\1").unwrap_err();
assert_eq!(refusal.kind(), RefusalKind::Form);
# Ok::<(), pg_regex::Refusal>(())
```
