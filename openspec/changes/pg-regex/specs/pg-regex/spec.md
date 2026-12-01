# Spec Delta

## Purpose

`pg-regex` finds matches of regular expressions with PostgreSQL's
answers, fast and over many strings at once. A **regular expression**,
or **pattern**, describes a set of strings; it **matches** a string
when some piece of the string, the **match**, is in that set.
PostgreSQL's own syntax, its **advanced regular expressions**, is the
one the crate reads, as PostgreSQL's `regexp_replace` without flags
reads it: case matters, and a newline is an ordinary character. A
**group** is a part of a pattern in parentheses that **captures**: the
piece of the match it covers is reported, and a replacement can copy it.
Where a pattern could match a string in several ways, PostgreSQL's
rules choose one, and the crate gives that one, as a server whose
encoding is UTF-8 gives it under a deterministic collation, for every
string a `text` of such a server can hold: valid UTF-8 without the
character U+0000. PostgreSQL refuses regular expressions under a
collation that is not deterministic, so a caller leaves those to it;
the forms the crate takes do not depend on the collation. It takes
only the patterns whose answers it gives as PostgreSQL does, a set of
**forms** this spec lists, and refuses every other pattern, so that
its caller can leave that pattern to PostgreSQL. Once compiled, a
pattern runs over a **batch**, many strings in one call, and the call
takes no memory. The crate needs no PostgreSQL to run. The
requirements go from the crate as a whole to the forms it takes, the
match and its groups, the replacement, the calls over a batch and the
errors; [design.md](design.md) explains the whole and the reasons.

## ADDED Requirements

### Requirement: A crate of its own
The engine SHALL be the Rust crate `pg-regex`, whose library depends
on no crate of Tessera and on no code of PostgreSQL, and directly on
`regex-automata` and `regex-syntax` alone, which has no unsafe code,
and which SHALL build, pass its tests and pack alone; its tests may
count allocations through the workspace's `alloc-count`, under
`cfg(count_allocations)` only. Its documentation SHALL be complete by
itself: every public item SHALL say what it is for, what it takes and
gives, the errors it returns, and the rules and limits of the API.

#### Scenario: The crate packs alone
- **WHEN** the crate is packed, as for publishing
- **THEN** its library builds from the packed files and the crates it
  names, `regex-automata` and `regex-syntax` alone, with the crates
  they bring
- **Verified by:** pending

#### Scenario: Every public item documented
- **WHEN** the crate is built with documentation required of every
  public item
- **THEN** it builds without a warning
- **Verified by:** pending

### Requirement: The forms of a pattern it takes
The crate SHALL compile a pattern only when the whole of it, which is
not empty, is made of these forms, and SHALL refuse every other
pattern:

- a character other than `\ ^ $ . [ ] ( ) | * + ? { }`, standing for
  itself;
- `\` followed by an ASCII character that is neither a letter nor a
  digit, standing for that character, and `\n`, `\r`, `\t`, standing
  for a newline, a carriage return and a tab;
- `.`, any character;
- a bracket expression `[...]`, any one of its members, or with `^`
  first, `[^...]`, any character that is none of them; a member is a
  character other than `\` and `[`, or a range `x-y` of two ASCII
  letters of one case or two digits, `x` not after `y`; a `]` first, or
  first after `^`, is a member, and a `-` is a member when it is first,
  first after `^`, or last;
- a quantifier after a character, a `.`, a bracket expression or a
  group with no group that captures inside it: `?`, `*`, `+`, `{m}`,
  `{m,}` or `{m,n}`, its numbers written in decimal digits without a
  leading zero but for 0 itself, `m` not above `n` and neither above
  255, never followed by `?` or another quantifier;
- a group that captures, `(...)`, or does not, `(?:...)`, around a
  pattern of these forms that is not empty; a group that captures is
  never quantified;
- `|` between patterns of these forms that are not empty, where no
  group that captures lies in any of its branches;
- `^` as the first character of the whole pattern, a `$` that is not
  part of an escape as its last, or both, which tie the match to the
  start and the end of the string, around a pattern of these forms
  that is not empty and has no `|` outside a group.

The crate SHALL also refuse a pattern past its limits: more than 1 000
characters; parentheses of either kind nested more than 16 deep; more
than 32 groups that capture; a size above 10 000, where a character, a
`.` and a bracket expression are of size one, a group, a concatenation
and a `|` of the sum of their parts, and a quantified part of its size
times its upper count, or times one more than its lower count when it
has no upper count; or automata whose memory, or the memory of their
building, would pass the bounds its documentation names. Every pattern
PostgreSQL rejects for its syntax SHALL be refused. PostgreSQL also
rejects a pattern whose automaton it finds too large by a measure of its
own, "regular expression is too complex"; the crate does not follow that
measure, and a caller that must give PostgreSQL's errors compiles each
pattern in PostgreSQL as well.

#### Scenario: Every pattern of a small world
- **WHEN** every string of up to a bound of tokens of this grammar and
  beyond it (characters, `.`, brackets, parentheses, `(?:`, `|`, each
  quantifier, `^`, `$`, `\`, and their misuses) is compiled
- **THEN** each one PostgreSQL rejects for its syntax is refused,
  apart from those it finds too complex, each one that a recognizer of
  the forms, written apart from the crate's parser, calls a form is
  taken, unless it passes a limit and is refused as such, and each one
  taken is one it calls a form
- **Verified by:** pending

#### Scenario: Forms left to PostgreSQL
- **WHEN** patterns with a back reference, a quantifier followed by
  `?`, a class escape such as `\d` or `\w`, a class name such as
  `[[:alpha:]]`, a constraint such as `\y` or a lookahead, embedded
  options, a director such as `***=`, `^` or `$` inside, `^a|b` and
  `a|b$`, a quantified group that captures, a `|` over a group that
  captures, and the empty pattern are compiled
- **THEN** each is refused
- **Verified by:** pending

#### Scenario: Patterns at the limits
- **WHEN** a pattern at each limit of a count and at the limit of size,
  and one past each, are compiled, and, for the bound of memory, one
  well within it and one known to pass it, such as
  `(?:a|b)*a(?:a|b){20}`
- **THEN** each one at a limit or within it is taken, and each one past
  a limit is refused as past a limit
- **Verified by:** pending

### Requirement: The match and its groups
For a pattern it takes and a string of valid UTF-8 without U+0000, the
crate SHALL find the match PostgreSQL's engine finds for
`regexp_replace` without flags, and the bounds of every group of the
match, in bytes of the string, at the boundaries of its characters:

- the match starts at the leftmost position where any match starts,
  and of the matches that start there it is the longest;
- the match is divided among the pattern's parts by PostgreSQL's tree
  of the pattern: a concatenation of two parts gives the left part the
  longest piece that lets the right part match the rest, before the
  parts inside either side are divided, and a group covers the piece
  its part was given;
- an empty match is a match, at the leftmost position it can start;
- with no match, there are no bounds.

For other bytes the crate SHALL not panic and SHALL give bounds within
the string, at boundaries of characters where the bytes are UTF-8.

#### Scenario: PostgreSQL's answers over a small world
- **WHEN** every pattern of the world of answers, made by the
  generator [design.md](design.md) describes, of one to three pieces with
  up to two groups that capture and groups that do not around them, is
  matched against every string of up to three characters of `a`, `b`,
  `é` and a newline
- **THEN** the match and the bounds of every group equal the ones
  PostgreSQL gives for them, read from its corpus of answers
- **Verified by:** pending

#### Scenario: A list written by hand
- **WHEN** a list of patterns and strings written by hand is matched:
  Q29's pattern over addresses, three groups and more side by side and
  nested, a pattern of ten groups, `{0}`, `{1}` over a group that does
  not capture, counts near 255 and `{m,}`, the edges of brackets, `\t`,
  `\r` and `\n` against those characters, a group over a plain part
  alone, `^(?:a|b)$`, `a\$` and `a\\$`
- **THEN** the match and the bounds equal PostgreSQL's, read from its
  corpus of answers
- **Verified by:** pending

#### Scenario: PostgreSQL's answers past the corpus
- **WHEN** patterns of up to three groups nested up to three deep, and
  strings holding characters of one to four bytes, are matched by the
  crate and by a running PostgreSQL of each supported release
- **THEN** the answers are equal
- **Verified by:** pending

#### Scenario: Long patterns and strings
- **WHEN** patterns of the forms above, drawn at random past the small
  world, are matched against strings drawn at random, ASCII and
  multibyte UTF-8, up to hundreds of bytes
- **THEN** the match and the bounds equal the ones of a reference that
  tries every division of the string by PostgreSQL's rule
- **Verified by:** pending

#### Scenario: A newline is an ordinary character
- **WHEN** `.`, `[^/]` and `a.*b` are matched against strings holding
  newlines
- **THEN** a newline is matched as any other character, as PostgreSQL
  matches it without flags
- **Verified by:** pending

### Requirement: The replacement
The crate SHALL write, for a string, a compiled pattern and a
replacement, the string PostgreSQL's `regexp_replace` without flags
returns: the string itself when the pattern does not match it;
otherwise the part before the match, the replacement, and the part
after it. In the replacement `\1` to `\9` SHALL stand for the piece of
that group, nothing for a group the pattern does not have; `\&` for the
whole match; `\\` for one `\`; and `\` before any other character, or
at the end, for itself. For a batch, the crate SHALL give first the
length of all its replaced strings, then write them one after another
into one buffer of the caller, with the end of each.

#### Scenario: PostgreSQL's strings over a small world
- **WHEN** the patterns of a world of replacements, one or two pieces
  with a group that captures, over every string of up to two characters
  of `a`, `b` and `é`, and the list written by hand are replaced with
  `\1`, `\2\1`, `[\&]`, `\&\&`, `\\`, `\\1`, `\0`, `\9`, `\10`, `\x`,
  `\é` and a replacement that ends in `\`
- **THEN** each string written equals the one PostgreSQL returns, read
  from its corpus of answers
- **Verified by:** pending

#### Scenario: The length before the bytes
- **WHEN** the length of a batch's replaced strings is asked before
  they are written
- **THEN** the length is that of the strings then written, so that a
  caller can give a buffer of the right size
- **Verified by:** pending

### Requirement: Calls over a batch without memory
Once a pattern is compiled, a call over a batch of strings SHALL take
no memory from the allocator and SHALL give each string the answer it
gives the string alone; its steps SHALL grow at most as the bytes and
the number of the strings times a constant of the pattern, and the
steps of a replacement as the bytes it writes and the number of the
strings times a constant of the replacement. The caller SHALL give a
call its scratch area: one bit a byte of the batch's longest string,
and one more, in 64-bit words. A compiled pattern SHALL be usable from
several threads at once.

#### Scenario: No allocation in a call
- **WHEN** a compiled pattern matches and replaces a batch of strings
  in a build that counts allocations
- **THEN** the calls make no allocation
- **Verified by:** pending

#### Scenario: A batch gives each string its own answer
- **WHEN** a batch of strings is matched in one call
- **THEN** each answer equals the one of a call over that string alone
- **Verified by:** pending

#### Scenario: A compiled pattern shared by threads
- **WHEN** the crate's tests are compiled
- **THEN** a compiled pattern and a compiled replacement are `Send` and
  `Sync`, checked by the compiler
- **Verified by:** pending

#### Scenario: Steps bounded by the bytes
- **WHEN** patterns and strings that make backtracking engines take
  time exponential or quadratic in the length are matched
- **THEN** the steps of the automata and the words of the scratch
  area touched stay within the bytes and the strings times the
  pattern's constant, for batches of empty strings, of a long string
  among short ones and over a scratch area left dirty too, and the
  steps of a replacement within its bound, for replacements that write
  nothing too
- **Verified by:** pending

### Requirement: Errors, never panics
No call SHALL panic, whatever its input. A refusal SHALL be an error
whose kind says whether the pattern has a form the crate does not take
or passes one of its limits, with a static text and a place in the
pattern, a value that owns no memory. The place is where the form not
taken lies, or where a limit of a count is passed: the first character
past 1 000, the parenthesis past 16 deep, the group past 32; for the
limits of size and of memory, which measure the whole pattern, it is
the pattern's start. Of several reasons to refuse, the error gives the
first met reading the pattern from its start, and the limits of size
and of memory last. A call given a buffer or a scratch
area too small for its answer SHALL return an error and write nothing
into the buffer or the slots of answers.

#### Scenario: Any bytes as a pattern
- **WHEN** a fuzz target compiles arbitrary strings as patterns and
  matches the ones taken against arbitrary bytes
- **THEN** no call panics, and every bound lies within the string, a
  group's within its match, each start not after its end
- **Verified by:** pending

#### Scenario: A buffer or a scratch area too small
- **WHEN** a replacement is written into a buffer shorter than its
  length, or a batch is matched with a scratch area too small for its
  longest string
- **THEN** the call returns an error, and the buffer and the slots of
  answers are unchanged
- **Verified by:** pending

#### Scenario: The place of a refusal
- **WHEN** patterns with a form not taken at their start, middle and
  end, and patterns past each limit, are compiled
- **THEN** each refusal's kind is right, its place is the one the
  requirement names, and the error is `Copy`, checked by the compiler
- **Verified by:** pending
