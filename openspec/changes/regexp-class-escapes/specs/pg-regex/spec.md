## ADDED Requirements

### Requirement: Patterns compiled with the classes of a collation
The crate SHALL compile a pattern with the class escapes `\d`, `\s`,
`\w`, `\D`, `\S` and `\W`, alone or inside a bracket expression, and
with the named classes of a bracket expression, `[:name:]`. It SHALL
read the characters of each
[`Class`](../../../crates/pg-regex/src/lib.rs) of the collation from
[`Classes`](../../../crates/pg-regex/src/lib.rs), which its caller
gives through `Regex::with_options`. The documentation of
[`Regex::with_options`](../../../crates/pg-regex/src/lib.rs) holds the
classes, the rules of the reading, its forms and its limits. The
reading SHALL work with the pattern's groups and without them, with
regard to case and without it. A pattern that names a class whose
characters the caller does not give SHALL be refused. No code of the
caller SHALL run while the crate compiles. The classes PostgreSQL fixes
whatever the collation SHALL be taken by every reading, `Regex::new`
among them. Every call over strings of a pattern so compiled SHALL give
PostgreSQL's answers, with the flags the call's requirement names,
under a deterministic collation whose classes hold the characters the
caller gave, on the terms the call states.

#### Scenario: Classes over small worlds
- **WHEN** every pattern of a world of classes, of one piece of a class
  escape, its negation, a named class, a bracket expression of a class
  and characters, a bracket expression with `^` of a class, and the
  classes `upper` and `lower`, and of two such pieces, with a group
  that captures or none, with both anchors and without, is compiled by
  the classes the core gives under each of the collations `C`,
  `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, with its groups and
  without them, with regard to case and without it, and matched against
  the empty string, each of a list of characters that the classes and
  the providers tell apart, some past `U+07FF` and one of four bytes
  among them, and pairs of some of them, also for every match replaced
  by `[\&]`
- **THEN** the match, the bounds of every group and the strings
  replaced are those PostgreSQL gives under that collation, read from
  its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_worlds_of_classes`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Classes written by hand, and past the corpus
- **WHEN** a list written by hand is matched by the classes of those
  collations: `\s+` replaced by a space at every match, `\d+` over
  digits of several scripts, `[\w.-]+@[\w.-]+`, `[^[:alnum:]]`,
  `[[:upper:]]` and `[[:lower:]]` without regard to case, `\W` beside
  `[^\w]`, `[^\W]`, `[a\D]`, `[[:alpha:]-]`, `[[:xdigit:]]+`,
  `[[:graph:]]+`, `[[:cntrl:]]` and `[[:word:]]`; the patterns
  `[[:foo:]]`, `[[:<:]]`, `[[.a.]]`, `[[=a=]]`, `[\w-z]` and `[a-\d]`
  are compiled; and patterns with classes drawn past the corpus are
  matched by the crate and by a running PostgreSQL of each supported
  release, under `C` and, where the machine has them, ICU's and libc's
  collations for a language
- **THEN** the answers are PostgreSQL's under each collation, and each
  pattern of the second list is refused
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`;
  `.github/workflows/nightly.yml::--icu-locale en-US`;
  `.github/workflows/nightly.yml::--libc-locale tr_TR.UTF-8`

#### Scenario: Classes as the model
- **WHEN** patterns of the forms with classes, drawn at random past the
  small world, are compiled both ways, with regard to case and without
  it, by the classes of `C` and by classes drawn as ranges over the
  characters of the drawn strings, and matched, for the first match and
  for every match, against strings drawn at random, ASCII and multibyte
  UTF-8
- **THEN** the answers are what the reference apart from the engine
  says for the same patterns
- **Verified by:**
  `crates/pg-regex/src/properties.rs::classes_as_the_model_with_groups`;
  `crates/pg-regex/src/properties.rs::classes_as_the_model_without_groups`

#### Scenario: Classes not given, at the limits, no memory, no panic
- **WHEN** `Classes` is given ranges out of order and ranges that
  overlap; a pattern names a class whose characters are not given, and
  `Regex::new` and `Regex::new_without_groups` compile `\d`,
  `[[:alpha:]]`, `[[:xdigit:]]` and `[[:blank:]]`; `[[:upper:]]`,
  `[\d]x]`, `[[:upper:]-a]` and `[\d-a]` are compiled with `upper` and
  `digit` given with no character; patterns whose classes hold the most
  ranges of their limit, under `{0}` or joined, and one more are
  compiled, and one that names such a class once; patterns that name a
  class whose measure, as
  [`Regex::new`](../../../crates/pg-regex/src/lib.rs) defines it, is
  at its limit and one past it, and a pattern that names none of a
  size of 10 000; patterns with classes match and replace batches of
  strings in a build that counts allocations; and a fuzz target
  compiles arbitrary strings with classes given, both ways, and
  matches the ones taken against arbitrary bytes
- **THEN** the ranges are refused, and the pattern; `Regex::new` and
  `Regex::new_without_groups` refuse the first two and take the last
  two; `[[:upper:]]` is taken and matches no string, `[\d]x]` is refused
  at its last `]`, as PostgreSQL ends a bracket expression at the `]`
  after a class, given empty or not, and `[[:upper:]-a]` and `[\d-a]`
  are refused, PostgreSQL's error of a range; the patterns at a limit
  are taken and the ones past it refused as past a limit, the one that
  names a class of the most ranges once refused by the measure, and the
  pattern of 10 000 that names no class taken; no call allocates, none
  panics, and every bound lies within the string
- **Verified by:** pending

#### Scenario: Classes of Unicode within the crate's bounds
- **WHEN** patterns are compiled, with their groups and as a filter, by
  the classes PostgreSQL gives under `pg_c_utf8`, `pg_unicode_fast`
  and `und-x-icu`: `\s+`, `\S+`, `\d+`, `\D+`, `\w`, `\w+`, `\W+`,
  `[[:alpha:]]+`, `[^[:alpha:]]+`, `[[:alnum:]]+`, `[^[:alnum:]]+`,
  `[[:punct:]]+`, `[[:print:]]+`, `[[:graph:]]+`, `[[:upper:]]+` and
  `[[:lower:]]+` with regard to case and without it, `x\w+`,
  `[\w.-]+@[\w.-]+`, `^\w+$`, `^[[:alpha:]]+`, `^\W*(\w+)`, `\w+$`,
  `^[^[:alpha:]]*([[:upper:]][[:lower:]]+)`, `^\s*(\d+)\s+(\w+)`,
  `^(\w+)://(?:www\.)?[^/]+/(\w+)`, with its letters folded and not,
  `^(\w+)\s+(\w+)\s+(\w+)`, `(?:\w+\s+){3}` and `\D{1,12}`;
  `(\w+)@(\w+)\.(\w+)` and `^(\w+)\s+(\w+)\s+(\w+)\s+(\w+)`, taken
  as filters alone; `\w{1,4}`, taken under `pg_c_utf8` and `und-x-icu`;
  `\D{1,16}` and `\D{1,64}$`, taken under `pg_c_utf8` alone; and
  `\w{1,5}`, `[^[:alnum:]]{1,4}`, `[^[:alpha:]]{1,4}`, `\w{1,6}$`,
  `\w{1,7}`, `\w{1,8}$`, `\w{1,4}\w{0,4}$`, `\w\w\w\w\w\w\w\w$`,
  `\w{1,20}` and `\w{1,20}$`
- **THEN** each of the first is taken within the memory
  `Regex::memory_usage` documents; the two filters are refused with
  their groups, `\w{1,4}` under `pg_unicode_fast`, `\D{1,16}` and
  `\D{1,64}$` under the two others, as past a limit, `\D{1,64}$`
  before any automaton is built; and each of the last is refused as
  past a limit: the last seven before any automaton is built, their
  measure past the limit `Regex::new` defines
- **Verified by:** pending

### Requirement: A bound of the stack
Compiling a pattern, by any constructor, and each call over strings of
a compiled pattern or of a replacement SHALL take no more of the
caller's stack than
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) documents for a
build that optimizes the crate and its dependencies, so that a caller
whose process cannot catch an overflow can bound what it leaves below
its own check of the stack.

#### Scenario: The deepest patterns a search found within the bound
- **WHEN** the deepest patterns a search found, as 32 groups side by
  side before a part nested 16 deep, 15 levels not capturing around 32
  groups, 32 groups 16 deep and 32 groups `y?(y?)` before an `x`, one
  of them refused by a limit deep in its tree, and patterns of the
  classes of Unicode, are compiled in a release build with their groups
  and without them, with regard to case and without it, and called over
  strings they match, each on a thread under the bound
- **THEN** each is compiled, or refused, and each call answers, the
  replacement's among them, within that stack
- **Verified by:**
  `crates/pg-regex/tests/stack.rs::the_deepest_shapes_found_within_the_bound_of_the_stack`

## MODIFIED Requirements

### Requirement: The forms of a pattern it takes
The crate SHALL compile a pattern only when the whole of it is made of
the forms [`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists,
within the limits it names, a class of the collation among them only
where its caller gives its characters (requirement "Patterns compiled
with the classes of a collation"), and SHALL refuse every other
pattern, every pattern PostgreSQL rejects for its syntax among them.
PostgreSQL
also rejects a pattern whose automaton it finds too large by a measure
of its own; the crate does not follow that measure.

#### Scenario: Every pattern of a small world
- **WHEN** every string of up to a bound of tokens of the forms'
  grammar and beyond it (characters, `.`, brackets, parentheses, `(?:`,
  `|`, each quantifier, `^`, `$`, `\`, the class escape `\d` and the
  class name `[[:alpha:]]`, and their misuses) is compiled with no
  class given, and with the classes of `C`
- **THEN** each one PostgreSQL rejects for its syntax is refused,
  apart from those it finds too complex, each one that a recognizer of
  the forms, written apart from the crate's parser, calls a form for
  that reading is taken, unless it passes a limit and is refused as
  such, and each one taken is one it calls a form
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_characters`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_tokens`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Forms left to PostgreSQL
- **WHEN** patterns with a back reference, a quantifier followed by
  `?`, compiled with no class given a class escape such as `\d` or `\w`
  and a name of a class of the collation such as `[[:alpha:]]`, a
  constraint such as `\y` or a lookahead, embedded
  options, a director such as `***=`, `^` or `$` inside, `^a|b` and
  `a|b$`, a quantified group that captures, a `|` over a group that
  captures, and the empty pattern are compiled
- **THEN** each is refused
- **Verified by:** `crates/pg-regex/src/tests.rs::forms_refused`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Patterns at the limits
- **WHEN** a pattern at each limit of a count and at the limit of size,
  and one past each, are compiled, and, for the bound of memory, one
  well within it and one known to pass it, such as
  `(?:a|b)*a(?:a|b){20}`
- **THEN** each one at a limit or within it is taken, and each one past
  a limit is refused as past a limit
- **Verified by:** `crates/pg-regex/src/tests.rs::limits`;
  `crates/pg-regex/src/tests.rs::the_limit_of_ranges`

### Requirement: The match and its groups
For a pattern it takes and a string of valid UTF-8 without U+0000, the
crate SHALL find the match and the bounds of every group, in bytes of
the string, that PostgreSQL's engine finds for `regexp_replace`
without flags, or, for a pattern compiled without regard to case, with
the flag `i` under the collation whose cases of its characters the
caller gives (requirement "Patterns compiled without regard to case"),
and, for a pattern compiled with classes, under the collation whose
classes hold the characters the caller gives (requirement "Patterns
compiled with the classes of a collation"), by the rules
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) states:
the leftmost start, the longest match there, divided by PostgreSQL's
tree of the pattern. For other bytes it SHALL not panic and SHALL give
bounds within the string.

#### Scenario: PostgreSQL's answers over a small world
- **WHEN** every pattern of the world of answers, made by the
  generator [design.md](design.md) describes, of one to three pieces
  with up to two groups that capture and groups that do not around
  them, is matched against every string of up to three characters of
  `a`, `b`, `é` and a newline
- **THEN** the match and the bounds of every group equal the ones
  PostgreSQL gives for them, read from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_answers`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: A list written by hand
- **WHEN** a list of patterns and strings written by hand is matched:
  Q29's pattern over addresses, three groups and more side by side and
  nested, a pattern of ten groups, `{0}`, `{1}` over a group that does
  not capture, counts near 255 and `{m,}`, the edges of brackets, `\t`,
  `\r` and `\n` against those characters, a group over a plain part
  alone, `^(?:a|b)$`, `a\$` and `a\\$`
- **THEN** the match and the bounds equal PostgreSQL's, read from its
  corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: PostgreSQL's answers past the corpus
- **WHEN** patterns of up to three groups nested up to three deep, and
  strings holding characters of one to four bytes, are matched by the
  crate and by a running PostgreSQL of each supported release
- **THEN** the answers are equal
- **Verified by:**
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`

#### Scenario: Long patterns and strings
- **WHEN** patterns of the forms, drawn at random past the small
  world, are matched against strings drawn at random, ASCII and
  multibyte UTF-8, up to hundreds of bytes
- **THEN** the match and the bounds equal the ones of a reference that
  tries every division of the string by PostgreSQL's rule
- **Verified by:**
  `crates/pg-regex/src/properties.rs::the_crate_answers_as_the_model`

#### Scenario: A newline is an ordinary character
- **WHEN** `.`, `[^/]` and `a.*b` are matched against strings holding
  newlines
- **THEN** a newline is matched as any other character, as PostgreSQL
  matches it without flags
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

### Requirement: The replacement
The crate SHALL write, for a string, a compiled pattern and a
replacement, the string PostgreSQL's `regexp_replace` without flags
returns, or, for a pattern compiled without regard to case, with the
flag `i` under the collation whose cases the caller gives, and, for a
pattern compiled with classes, under the collation whose classes hold
the characters the caller gives, reading the replacement as
[`Replacement`](../../../crates/pg-regex/src/replace.rs) states. For a
batch it SHALL give first the length of all its replaced strings, then
write them one after another into one buffer of the caller, with the
end of each. For one string and a start it SHALL also give, by
`Replacement::replace_every`, whose documentation holds its rules and
its budgets, the string `regexp_replace` returns with every match from
that start replaced, with the flag `i` too for a pattern compiled
without regard to case, under the collation of its classes for a
pattern compiled with classes, a piece at a time to the caller, or the
error of a string given up.

#### Scenario: PostgreSQL's strings over a small world
- **WHEN** the patterns of a world of replacements, one or two pieces
  with a group that captures, over every string of up to two characters
  of `a`, `b` and `é`, and the list written by hand are replaced with
  `\1`, `\2\1`, `[\&]`, `\&\&`, `\\`, `\\1`, `\0`, `\9`, `\10`, `\x`,
  `\é` and a replacement that ends in `\`
- **THEN** each string written equals the one PostgreSQL returns, read
  from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_replacements`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: The length before the bytes
- **WHEN** the length of a batch's replaced strings is asked before
  they are written
- **THEN** the length is that of the strings then written, so that a
  caller can give a buffer of the right size
- **Verified by:** `crates/pg-regex/src/replace.rs::a_batch_of_strings`;
  `crates/pg-regex/src/replace.rs::room_to_spare`

#### Scenario: PostgreSQL's strings with every match replaced
- **WHEN** the patterns of the world of every match, over its strings,
  from its first two starts, and the list written by hand are replaced
  with every match, with `[\&]` and `<\1>`
- **THEN** each string given equals the one PostgreSQL's
  `regexp_replace` returns for that start and a count of 0, read from
  its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_every_match`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: A replacement of many parts over many matches
- **WHEN** every match of `(x)(y*)` is replaced over a long string of
  `x`, once with `<\2>` and once with a replacement of 2 000 `\2`
- **THEN** the first string is given and the second is given up with
  the error of its kind, the work of each within the documented bound
- **Verified by:**
  `crates/pg-regex/src/count.rs::a_replacement_of_many_parts_over_many_matches`;
  `crates/pg-regex/src/count.rs::the_budget_of_the_replacement`

### Requirement: The matches of a string one after another
For a compiled [`Regex`](../../../crates/pg-regex/src/lib.rs), a string
and a start counted in characters, the crate SHALL give the matches
PostgreSQL finds one after another, as its `regexp_replace` with the
flag `g` finds them, or, for a pattern compiled without regard to case,
with the flags `gi` under the collation whose cases the caller gives,
and, for a pattern compiled with classes, under the collation whose
classes hold the characters the caller gives, each with the bounds of
its groups, by
`Regex::matches`, whose documentation holds the rules, the budgets of
work and the bound. Past the string's own budget it SHALL give the
string up with a [`CallError`](../../../crates/pg-regex/src/search.rs)
of its own kind, apart from the one of a call's budget spent
(requirement "The budget of a call"), and SHALL never give a match
other than PostgreSQL's. The calls SHALL take no memory.

#### Scenario: Every match over a small world
- **WHEN** every pattern of a world of every match, the patterns of
  the world of replacements, is searched over every string of up to
  three characters of `a`, `b` and `é` from every start from the first
  character to two past the last
- **THEN** the matches given, in order, and the bounds of each and of
  its groups are those PostgreSQL gives, read from its corpus of
  answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_every_match`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Starts and matches written by hand, and past the corpus
- **WHEN** a list written by hand is searched for every match: starts
  on characters of two to four bytes, a start at the end and past it,
  empty matches between characters of several bytes and at the end,
  patterns tied by `^` or `$`, Q29's pattern over a string of two
  addresses, and digits among letters; and patterns and strings drawn
  past the corpus are searched from drawn starts by the crate and by a
  running PostgreSQL of each supported release
- **THEN** the matches and their bounds are PostgreSQL's
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`

#### Scenario: Every match as the model
- **WHEN** patterns of the forms, drawn at random past the small world,
  are searched for every match from drawn starts over strings drawn at
  random, ASCII and multibyte UTF-8
- **THEN** the matches and their bounds are what the reference apart
  from the engine says
- **Verified by:**
  `crates/pg-regex/src/properties.rs::every_match_as_the_model`;
  `crates/pg-regex/src/properties.rs::every_match_of_a_test_as_the_model`

#### Scenario: Within the bound, or the string given up
- **WHEN** every match is searched in strings that make backtracking
  engines slow; in long strings of empty matches, also of a pattern of
  32 groups that may each be empty; in a long string of `x` by 32
  groups `y?(y?)` before an `x`; in Q29's addresses; with bounded
  repetitions beside a shorter branch, as `.{10}|.` over `abcdefghi`
  and over a long string, `.{100}|.` over a long string, `.{16}|.` over
  characters of four bytes, `x{67}z|x` over a long string of `x`, and
  `[0-9]{1,3}` over digits; and with `x[^y]*z|x` over 64 `x` and
  `x{100}z|x` over a long string of `x`, whose long branch keeps each
  walk alive past a short match and fails late
- **THEN** the work of each string stays within the documented bound;
  the last two strings are given up with the error of its kind, and no
  other is
- **Verified by:**
  `crates/pg-regex/src/count.rs::strings_kept_and_given_up`;
  `crates/pg-regex/src/count.rs::the_count_of_every_match`

#### Scenario: No memory and no panic
- **WHEN** every match of a batch of strings is searched in a build
  that counts allocations, a string given up among them; and a fuzz
  target searches every match of the patterns it compiles over
  arbitrary bytes from arbitrary starts
- **THEN** no call allocates, none panics, and every match lies within
  the string, after the one before it
- **Verified by:**
  `crates/pg-regex/tests/alloc.rs::every_match_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`;
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs::fuzz_target!`

