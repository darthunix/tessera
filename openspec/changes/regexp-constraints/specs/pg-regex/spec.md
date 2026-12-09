## MODIFIED Requirements

### Requirement: The forms of a pattern it takes
The crate SHALL compile a pattern only when the whole of it is made of
the forms [`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists,
within the limits it names, a class of the collation among them only
where its caller gives its characters (requirement "Patterns compiled
with the classes of a collation"), and a bound of a word only where its
caller gives the characters of a word it reads (requirement "Constraints
in a pattern"), and SHALL refuse every other pattern, every pattern
PostgreSQL rejects for its syntax among them. PostgreSQL also rejects a
pattern whose automaton it finds too large by a measure of its own; the
crate does not follow that measure.

#### Scenario: Every pattern of a small world
- **WHEN** every string of up to a bound of tokens of the forms'
  grammar and beyond it (characters, `.`, brackets, parentheses, `(?:`,
  `|`, each quantifier, `^`, `$`, `\`, the class escape `\d`, the bound
  of a word `\y` and the class name `[[:alpha:]]`, and their misuses)
  is compiled with no class given, and with the classes of `C`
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
  `?`, compiled with no class given a class escape such as `\d` or
  `\w`, a name of a class of the collation such as `[[:alpha:]]` and a
  bound of a word such as `\y`, a lookahead, embedded options, a
  director such as `***=`, a quantifier right after a constraint, as
  `^*` and `\y+`, `\z`, `[[:<:]a]`, a constraint's escape inside a
  bracket expression, as `[\A]` and `[\y]`, a quantified group that
  captures, `(^)+` among them, a `|` over a group that captures, and
  the empty pattern are compiled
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

### Requirement: Patterns compiled with the classes of a collation
The crate SHALL compile a pattern with the class escapes `\d`, `\s`,
`\w`, `\D`, `\S` and `\W`, alone or inside a bracket expression, and
with the named classes of a bracket expression, `[:name:]`. It SHALL
read the characters of each
[`Class`](../../../crates/pg-regex/src/lib.rs) of the collation from
[`Classes`](../../../crates/pg-regex/src/lib.rs), which its caller gives
through `Regex::with_options`, whole or, for the bounds of a word alone,
over ASCII alone (`Classes::with_ascii`); a pattern that reads past
ASCII a class given over ASCII alone SHALL be refused. The documentation
of [`Regex::with_options`](../../../crates/pg-regex/src/lib.rs) holds
the classes, the rules of the reading, its forms and its limits. The
reading SHALL work with the pattern's groups and without them, with
regard to case and without it. A pattern that reads a class whose
characters the caller does not give SHALL be refused; without regard to
case, `upper` and `lower` read `alpha`. No code of the caller SHALL run
while the crate compiles. The classes PostgreSQL fixes whatever the
collation SHALL be taken by every reading, `Regex::new` among them.
Every call over strings of a pattern so compiled SHALL give PostgreSQL's
answers, with the flags the call's requirement names, under a
deterministic collation whose classes hold the characters the caller
gave, on the terms the call states.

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
  `[[:foo:]]`, `[[:<:]a]`, `[[.a.]]`, `[[=a=]]`, `[\w-z]` and `[a-\d]`
  are compiled, and `[[:<:]]` and `[[:>:]]`; and patterns with classes
  drawn past the corpus are matched by the crate and by a running
  PostgreSQL of each supported release, under `C` and, where the
  machine has them, ICU's and libc's collations for a language
- **THEN** the answers are PostgreSQL's under each collation, each
  pattern of the second list is refused, and `[[:<:]]` and `[[:>:]]`,
  bounds of a word, are taken by the classes of each collation, whose
  `alnum` among the characters of ASCII is the letters and digits
  (requirement "Constraints in a pattern")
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
  overlap, and, over ASCII alone, a range past U+007F; `\w`, `\W` and
  `[[:alnum:]]` are compiled by an `alnum` given over ASCII alone; a
  pattern names a class whose characters are not given, and `Regex::new`
  and `Regex::new_without_groups` compile `\d`, `[[:alpha:]]`,
  `[[:xdigit:]]` and `[[:blank:]]`; `[[:upper:]]`, `[\d]x]`,
  `[[:upper:]-a]` and `[\d-a]` are compiled with `upper` and `digit`
  given with no character; patterns whose classes hold the most ranges
  of their limit, under `{0}` or joined, and one more are compiled, and
  one that names such a class once; patterns that name a class whose
  measure, as [`Regex::new`](../../../crates/pg-regex/src/lib.rs)
  defines it, is at its limit and one past it, and a pattern that names
  none of a size of 10 000; patterns with classes match and replace
  batches of strings in a build that counts allocations; and a fuzz
  target compiles arbitrary strings with classes given, both ways, and
  matches the ones taken against arbitrary bytes
- **THEN** the ranges are refused, and the pattern; the forms that
  read `alnum` past ASCII are refused; `Regex::new` and
  `Regex::new_without_groups` refuse the first two and take the last
  two; `[[:upper:]]` is taken and matches no string, `[\d]x]` is refused
  at its last `]`, as PostgreSQL ends a bracket expression at the `]`
  after a class, given empty or not, and `[[:upper:]-a]` and `[\d-a]`
  are refused, PostgreSQL's error of a range; the patterns at a limit
  are taken and the ones past it refused as past a limit, the one that
  names a class of the most ranges once refused by the measure, and the
  pattern of 10 000 that names no class taken; no call allocates, none
  panics, and every bound lies within the string
- **Verified by:**
  `crates/pg-regex/src/tests.rs::classes_ascending_and_apart`;
  `crates/pg-regex/src/tests.rs::refusals_with_classes`;
  `crates/pg-regex/src/tests.rs::the_fixed_classes`;
  `crates/pg-regex/src/tests.rs::classes_given_empty`;
  `crates/pg-regex/src/tests.rs::the_limit_of_ranges`;
  `crates/pg-regex/src/tests.rs::the_measure_of_classes`;
  `crates/pg-regex/src/tests.rs::the_measure_of_a_pattern_naming_no_class`;
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `crates/pg-regex/tests/alloc.rs::every_match_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`;
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs::fuzz_target!`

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
  `\w{1,20}` and `\w{1,20}$`; and patterns of constraints beside
  those classes: `(?:^|\s)(\w+)`, `(\w+)(?:\s|$)`, `^\s+|\s+$`,
  `(^|/)(\w+)/`, `\y\w+\y`, `\y\w{1,20}\y`, and near the limits
  `(?:^|x)\w{1,4}`, `(?:^|x)\w{1,5}`, `\y\w{1,4}` and `\y\w{1,5}`
- **THEN** each of the first is taken within the memory
  `Regex::memory_usage` documents; each pattern of constraints is taken
  so, or refused as past a limit, as its pin says; the two filters are
  refused with their groups, `\w{1,4}` under `pg_unicode_fast`,
  `\D{1,16}` and `\D{1,64}$` under the two others, as past a limit,
  `\D{1,64}$` before any automaton is built; and each of the last is
  refused as past a limit: the last seven before any automaton is built,
  their measure past the limit `Regex::new` defines
- **Verified by:**
  `crates/pg-regex/src/tests.rs::the_classes_of_unicode`

### Requirement: The match and its groups
For a pattern it takes and a string of valid UTF-8 without U+0000, the
crate SHALL find the match and the bounds of every group, in bytes of
the string, that PostgreSQL's engine finds for `regexp_replace` without
flags, or, for a pattern compiled without regard to case, with the flag
`i` under the collation whose cases of its characters the caller gives
(requirement "Patterns compiled without regard to case"), and, for a
pattern compiled with classes, under the collation whose classes hold
the characters the caller gives (requirement "Patterns compiled with the
classes of a collation"), by the rules
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) states: the
leftmost start, the longest match there, divided by PostgreSQL's tree of
the pattern. For a pattern whose bounds of a word read an `alnum` that
holds characters past ASCII or is given over ASCII alone, it SHALL give
a string up where the string holds a byte past ASCII and its search
would walk it, which every call over strings SHALL do in place of the
answer its requirement names, as
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) documents: an
answer given up of the first match, and the error of a string given up
of `Regex::find`, the matches one after another, the replacement of
every match, and the sizing and the writing of an answer given up. A
string with such a byte that the search answers before any walk SHALL
get PostgreSQL's answer, no match; which of those strings it answers so,
the crate does not promise. It SHALL give up no string of ASCII alone
so. For other bytes it SHALL not panic and SHALL give bounds within the
string.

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
write them one after another into one buffer of the caller, with the end
of each. For one string and a start it SHALL also give, by
`Replacement::replace_every`, whose documentation holds its rules and
its budgets, the string `regexp_replace` returns with every match from
that start replaced, with the flag `i` too for a pattern compiled
without regard to case, under the collation of its classes for a pattern
compiled with classes, a piece at a time to the caller, or the error of
a string given up. A string the crate gives up, as the requirement "The
match and its groups" states, it SHALL neither size nor write from its
answer given up, and SHALL give the error of a string given up for it.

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

#### Scenario: Strings given up beyond ASCII, found, sized and written
- **WHEN** `\yphoto\y`, `\m[a-z]+\M` and `(^|/)\y[a-z]+` are compiled,
  with their groups and without them, by the classes PostgreSQL gives
  under `pg_c_utf8` and by an `alnum` of the ASCII letters and digits
  given over ASCII alone, and strings of ASCII, strings with `é`, `中`
  and `𝟘`, and strings with `é` that lack `photo` are searched by
  `find_batch`, `find`, `find_batch_from`, the matches one after
  another and the replacement of every match, and sized and written
  from the answers of `find_batch`, within budgets from none up to the
  whole work; patterns drawn at random with bounds, by drawn classes
  whose `alnum` holds characters past ASCII, are matched against
  strings drawn at random; and the same patterns are compiled by the
  classes of `C`, and `(^|/)[a-z]+` by those of `pg_c_utf8`
- **THEN** each string of ASCII gets PostgreSQL's answer; each other
  string is given up, by an answer given up or the error of its kind,
  or gets no match, PostgreSQL's answer; a sizing or a write given an
  answer given up fails with that error; a drawn string is given up
  only where it holds a byte past ASCII, every string of ASCII gets
  what the reference apart from the engine says, and every other
  string answered no match; the check of the bytes is a unit of the
  budget; the patterns of the last group give no string up
- **Verified by:**
  `crates/pg-regex/src/tests.rs::strings_given_up_past_ascii`;
  `crates/pg-regex/src/tests.rs::bounds_by_an_alnum_over_ascii`;
  `crates/pg-regex/src/properties.rs::bounds_past_ascii_as_the_model`;
  `crates/pg-regex/src/properties.rs::bounds_over_ascii_as_the_model`;
  `crates/pg-regex/src/count.rs::a_budget_of_the_check_past_ascii`

### Requirement: The first match of a batch from a start
For a compiled [`Regex`](../../../crates/pg-regex/src/lib.rs), a batch
of strings and a start counted in characters, the crate SHALL give each
string, by
[`Regex::find_batch_from`](../../../crates/pg-regex/src/lib.rs), whose
documentation holds the rules and the budget, the first of the matches
`Regex::matches` gives from that start, with the bounds of its groups,
or no match, or the string given up, as the requirement "The match and
its groups" states: the match `regexp_replace` with a start and without
the flag `g` replaces. Its work SHALL stay within the bound of
`Regex::find_batch` and a step a byte for the count of the characters
before the start, and the call SHALL take no memory.

#### Scenario: The first match over a small world
- **WHEN** every pattern of the world of every match is searched for
  its first match over every string of up to three characters of `a`,
  `b` and `é`, in a batch for each start from the first character to
  two past the last
- **THEN** each match given and the bounds of its groups are the first
  PostgreSQL gives from that start, read from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_every_match`

#### Scenario: The first match as the model and as every match
- **WHEN** patterns of the forms, with their groups and without, drawn
  at random, are searched for their first match over batches of
  strings drawn at random from a drawn start; and starts of 0, of 1,
  on characters of two to four bytes, at a string's count of
  characters and past it, with `^` and `$`, are searched by hand
- **THEN** each answer is the first match that the reference apart
  from the engine gives from that start, and the first that
  `Regex::matches` gives, its groups too; `^` matches from 0 alone
- **Verified by:**
  `crates/pg-regex/src/properties.rs::the_first_match_from_a_start_as_the_model`;
  `crates/pg-regex/src/properties.rs::the_first_match_of_a_test_from_a_start_as_the_model`;
  `crates/pg-regex/src/search.rs::the_first_match_from_a_start`

#### Scenario: The count of the characters within the budget
- **WHEN** a batch is searched from a start within budgets from none up
  to its whole work; with a budget of the bound of `find_batch` and a
  step a byte of the strings, and a step less; with nothing left, and
  then one step, before the count of the characters; and with a budget
  that ends inside the second string
- **THEN** the call does at most its budget and one unit and answers
  its strings from the first; the budget of the bound so grown is
  checked once, and a step less before each unit, in the same steps;
  with nothing left the count does not start and with a step it runs
  whole; and the first string is answered alone
- **Verified by:**
  `crates/pg-regex/src/properties.rs::the_first_match_from_a_start_as_the_model`;
  `crates/pg-regex/src/count.rs::a_covered_batch_from_a_start_unchecked`;
  `crates/pg-regex/src/count.rs::a_budget_before_the_count`

#### Scenario: No memory, and no answer written without room
- **WHEN** batches are searched from starts in a build that counts
  allocations; and a batch is searched from a start with a scratch area
  too short for its longest string, and with fewer slots than strings
- **THEN** no call allocates; the calls without room return their
  errors and write nothing
- **Verified by:**
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `crates/pg-regex/src/search.rs::the_room_of_a_call_from_a_start`

## ADDED Requirements

### Requirement: Constraints in a pattern
The crate SHALL take the anchors `^`, `$`, `\A` and `\Z` anywhere in a
pattern, by every way to compile it, and, by
[`Regex::with_options`](../../../crates/pg-regex/src/lib.rs), the bounds
of a word `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` and `[[:>:]]` where the
class `alnum` its [`Classes`](../../../crates/pg-regex/src/lib.rs) give,
whole or over ASCII alone, holds among the characters of ASCII the
letters and the digits and no other, as
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) and
`Regex::with_options` list them. Every call over strings of such a
pattern SHALL give PostgreSQL's answers on the terms
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) and
[`Regex::matches`](../../../crates/pg-regex/src/lib.rs) state, a
constraint reading the start, the end and the characters beside its
place in the whole string, whatever the place a search begins; but for
the strings it gives up, as the requirement "The match and its groups"
states.

#### Scenario: Constraints over a small world
- **WHEN** every pattern of a world of constraints, of one to three
  pieces of `a`, a space, `.` and `a*` and of the constraints `^`, `$`,
  `\A`, `\Z`, `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` and `[[:>:]]`, with a
  group that captures or none around a piece, beside a `|` outside
  every group and inside one, and under a quantifier where a group
  that does not capture holds one, is compiled by the classes of `C`,
  with its groups and without them, and matched against every string
  of up to three characters of `a`, a space and `é`, for the match, for
  every match from the first and the second character, and for every
  match replaced by `[\&]`
- **THEN** the match, the bounds of every group, the matches one after
  another and the strings replaced are those PostgreSQL gives, read
  from its corpus of answers, and no match begins or ends between the
  bytes of `é`
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_constraints`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Anchors by hand, from a place, and past the corpus
- **WHEN** a list written by hand is matched: `^\s+|\s+$` with every
  match replaced by nothing over strings with white space at both ends,
  at one, inside alone, everywhere and nowhere, `'  a  '` among them;
  `(^|/)x` and `x(,|$)` with their groups; `^a|b` over `/b`; `a|b$`;
  `^$`, `^` and `$` alone, with every match replaced; `^^a`, `a$$`,
  `a^b` and `(^|/)x$`; `\A` and `\Z` beside `^` and `$`, as
  `\Ahttps?://(?:www\.)?([^/]+)/.*\Z` over addresses; `^a|b` from a
  start past the first character; `x*^\w+` from the third character
  over `abab`, and `(ab$c?|a)(b*)` over `abx`, whose anchor a part that
  may be empty precedes or follows; every match of `(,|$)` over `a,b,`
  replaced by `;`; quantified groups that hold an anchor, `(?:^a)*b`
  over `ab` and `aab`, and `(^)+x` read without its groups, over `x`
  and `ax`; and patterns with anchors drawn past the corpus are
  matched by the crate and by a running PostgreSQL of each supported
  release
- **THEN** the answers are PostgreSQL's: `'  a  '` trimmed to `a`; `^`
  matching in no search from a place past the string's start, so
  `abab` unchanged by `x*^\w+` from the third character; `{a,b}` for
  `(ab$c?|a)(b*)` over `abx`; `a;b;;`, an empty match of `$` right
  after a match that is not empty; `ab` and `b` by `(?:^a)*b`; and
  `(^)+x` matching `x` alone
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`

#### Scenario: Bounds by hand, from a place, and past the corpus
- **WHEN** a list written by hand is matched by the classes of `C`:
  `\yword\y` over a word alone, at the start and the end of a sentence,
  inside a longer word and beside `_`, a digit and `é`; `\m\w+\M`;
  `[[:<:]]a` and `a[[:>:]]`; `\Y` between letters, between spaces and
  beside `é`; every match of `\y` replaced; every match of `\yab`
  replaced by `X` over `abab` and over `ab ab`, from the first character
  and from the second; `x*\y\w+` from the third character over `abab`,
  and `(ab\yc?|a)(b*)` over `abx`, whose bound a part that may be empty
  precedes or follows; `(?:\y)?a` with every match replaced; the same
  without regard to case; and patterns with bounds drawn past the
  corpus are matched by the crate and by a running PostgreSQL, of each
  supported release under `C`, and of the core's development branch,
  over strings of ASCII, under a collation of ICU and two of libc
- **THEN** the answers are PostgreSQL's: for `abab`, `Xab` from the
  first character, and `abab` from the second, where the search begins
  at `b`, which `a` precedes, and its later candidate `ab`, at the third
  character, has `b` before it, so no bound; for `ab ab`, `X X` and
  `ab X`; `abab` unchanged by `x*\y\w+` from the third character; and
  `{a,b}` for `(ab\yc?|a)(b*)` over `abx`
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`;
  `.github/workflows/nightly.yml::--icu-locale en-US`;
  `.github/workflows/nightly.yml::--libc-locale tr_TR.UTF-8`

#### Scenario: Bounds refused, and taken
- **WHEN** `\y`, `\m` and `[[:<:]]` are compiled by `Regex::new`, by
  `Regex::new_without_groups`, by `Regex::with_options` with no
  `alnum` given, with `alnum` given empty, and with `alnum` of the
  ASCII letters and digits less one or plus one character of ASCII;
  and by an `alnum` of the ASCII letters and digits given as ranges
  that touch, as `0-4` and `5-9`, by the classes PostgreSQL gives under
  `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, and by an `alnum` of
  those characters given over ASCII alone
- **THEN** each of the first is refused as a form, at the `\` or the `[`
  of its first bound, and each of the last is taken
- **Verified by:**
  `crates/pg-regex/src/tests.rs::bounds_refused_and_taken`

#### Scenario: Constraints as the model, no memory, no panic
- **WHEN** patterns of the forms with anchors and bounds, drawn at
  random past the small world, are compiled both ways, with regard to
  case and without it, the bounds by the classes of `C`, and matched,
  for the first match, the first match from a start and every match,
  against strings drawn at random of ASCII letters, digits, `_`, spaces
  and characters of two to four bytes; patterns with constraints match
  and replace batches of strings in a build that counts allocations;
  and a fuzz target compiles arbitrary strings by the classes of `C` and
  by drawn classes, and matches the ones taken against arbitrary bytes
- **THEN** the answers are what the reference apart from the engine
  says; no call allocates, none panics, and every bound lies within the
  string; a pattern with a bound taken by the classes of `C` and
  refused by drawn classes whose `alnum` among the characters of ASCII
  is not the letters and the digits is no fault
- **Verified by:**
  `crates/pg-regex/src/properties.rs::the_crate_answers_as_the_model`;
  `crates/pg-regex/src/properties.rs::every_match_as_the_model`;
  `crates/pg-regex/src/properties.rs::the_first_match_from_a_start_as_the_model`;
  `crates/pg-regex/src/properties.rs::case_as_the_model_with_groups`;
  `crates/pg-regex/src/properties.rs::classes_as_the_model_without_groups`;
  `crates/pg-regex/src/properties.rs::bounds_as_the_model_with_groups`;
  `crates/pg-regex/src/properties.rs::bounds_as_the_model_without_groups`;
  `crates/pg-regex/src/tests.rs::a_bound_by_other_classes`;
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `crates/pg-regex/tests/alloc.rs::every_match_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`;
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs::fuzz_target!`
