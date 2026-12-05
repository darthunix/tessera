## ADDED Requirements

### Requirement: Patterns compiled without regard to case
The crate SHALL compile a pattern without regard to case, with its
groups, and without them for a test of a match as for `~*`, by
`Regex::with_options` and a table of the lower and upper case of
characters that its caller gives, `Cases`, whose documentation, at
[`Regex::with_options`](../../../crates/pg-regex/src/lib.rs), holds the
rules of the reading, its forms and its limits; it SHALL refuse a
pattern that needs the cases of a character the table lacks, and run
no code of its caller while it compiles. Every call over strings of a
pattern so compiled SHALL give the answers PostgreSQL gives for the
pattern with the flag `i` added to those the call's requirement names,
under a deterministic collation whose lower and upper case of each
character the pattern folds are those the caller gave, on the terms
the call states; a pattern compiled so without its groups SHALL answer
as the requirement "Patterns compiled for a test of a match" states,
with `i`.

#### Scenario: Case over small worlds
- **WHEN** every pattern of a world of case, of one piece of `a`, `A`,
  `é`, `ſ`, the Kelvin sign, `ǅ`, `σ`, `ς`, `.`, a range of letters, a
  single member `[ǅ]` and a bracket expression with `^`, and of two
  pieces of `a`, `ſ` and `ǅ`, with a group that captures or none, with
  both anchors and without, is compiled without regard to case, with
  its groups and without them, by the cases the core gives under each
  of the collations `C`, `pg_c_utf8` and `und-x-icu`, and matched
  against the empty string, each of fifteen letters and their cases,
  and the pairs of six of them, also for every match replaced by
  `[\&]`
- **THEN** the match, the bounds of every group and the strings
  replaced are those PostgreSQL gives with the flag `i` under that
  collation, read from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_worlds_of_case`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Case written by hand, and past the corpus
- **WHEN** a list written by hand is matched without regard to case
  under those collations: Q29's pattern in capitals over addresses of
  both cases, `google` against words of mixed case, the ranges `[a-f]`
  and `[A-F]`, `[^a]` against `A`, `k` and the Kelvin sign, `s` and
  `ſ`, `i`, `I`, `ı` and `İ`, `é` and `É`, `ǅ`, `σ`, `ς` and `Σ`, and
  the written range `[ǅ-ǅ]`, beyond the crate's ranges; and
  patterns drawn past the corpus are matched against strings with
  capitals and those letters by the crate and by a running PostgreSQL
  of each supported release, under `C` and, where the machine has them,
  ICU's and libc's collations for a language, a Turkish one among them
- **THEN** the answers are PostgreSQL's under each collation, and
  `[ǅ-ǅ]` is refused
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`;
  `.github/workflows/nightly.yml::--icu-locale en-US`;
  `.github/workflows/nightly.yml::--libc-locale tr_TR.UTF-8`

#### Scenario: Case as the model
- **WHEN** patterns of the forms, drawn at random past the small world,
  are compiled without regard to case, both ways, by tables drawn from
  those of `C`, of Unicode's simple mappings and of a Turkish `i`, and
  matched, for the first match and for every match, against strings
  drawn with capitals, ASCII and multibyte UTF-8
- **THEN** the answers are what the reference apart from the engine
  says for the same patterns
- **Verified by:**
  `crates/pg-regex/src/properties.rs::case_as_the_model_with_groups`;
  `crates/pg-regex/src/properties.rs::case_as_the_model_without_groups`

#### Scenario: Cases not given, no memory, no panic
- **WHEN** a table of cases is made of rows out of order; a pattern is
  compiled without regard to case by a table that lacks one of its
  characters; patterns compiled without
  regard to case match and replace batches of strings in a build that
  counts allocations; and a fuzz target compiles arbitrary strings
  without regard to case, both ways, and matches the ones taken against
  arbitrary bytes
- **THEN** the table is refused, and the pattern; no call allocates,
  none panics, and every bound lies within the string
- **Verified by:** `crates/pg-regex/src/tests.rs::cases_ascending`;
  `crates/pg-regex/src/tests.rs::a_character_the_rows_lack`;
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `crates/pg-regex/tests/alloc.rs::every_match_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`;
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs::fuzz_target!`

## MODIFIED Requirements

### Requirement: The match and its groups
For a pattern it takes and a string of valid UTF-8 without U+0000, the
crate SHALL find the match and the bounds of every group, in bytes of
the string, that PostgreSQL's engine finds for `regexp_replace`
without flags, or, for a pattern compiled without regard to case, with
the flag `i` under the collation whose cases of its characters the
caller gives (requirement "Patterns compiled without regard to case"),
by the rules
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
flag `i` under the collation whose cases the caller gives, reading the
replacement as
[`Replacement`](../../../crates/pg-regex/src/replace.rs) states. For a
batch it SHALL give first the length of all its replaced strings, then
write them one after another into one buffer of the caller, with the
end of each. For one string and a start it SHALL also give, by
`Replacement::replace_every`, whose documentation holds its rules and
its budgets, the string `regexp_replace` returns with every match from
that start replaced, with the flag `i` too for a pattern compiled
without regard to case, a piece at a time to the caller, or the error of
a string given up.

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
each with the bounds of its groups, by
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
