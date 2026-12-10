# pg-regex Specification

## Purpose
`pg-regex` finds matches of regular expressions with PostgreSQL's
answers, fast and over many strings at once. A **regular expression**,
or **pattern**, describes a set of strings; it **matches** a string when
some piece of the string, the **match**, is in that set. PostgreSQL's
own syntax, its **advanced regular expressions**, is the one the crate
reads, as PostgreSQL's `regexp_replace` without flags reads it: case
matters, and a newline is an ordinary character. It also reads a
pattern **without regard to case**, as PostgreSQL reads it with the
flag `i`: each character the pattern folds stands for its lower and its
upper case, which PostgreSQL takes from its collation's mapping of one
character and the crate from a table its caller gives. It reads the
**classes** of characters a pattern names, as `\d`, `\w` and
`[[:alpha:]]`: four PostgreSQL fixes whatever the collation, and nine
hold the characters that its collation's test of one character
accepts, which the crate takes from ranges its caller gives for each
class. It reads the **constraints** of a pattern, which match no
character but look at a place between two: the **anchors** `^`, `$`,
`\A` and `\Z`, the start and the end of the string, anywhere in a
pattern; and the **bounds of a word**, as `\y`, which read whether the
characters beside a place are characters of a word, the class `alnum`
of the collation and `_`. It reads a bound on bytes, by the characters
of ASCII of the `alnum` its caller gives, so where that class holds or
may hold characters past ASCII, it gives up a string with a byte past
ASCII where its search would walk it, and its caller leaves that
string to PostgreSQL. A **group** is a
part of a pattern in parentheses that **captures**: the piece of the
match it covers is reported, and a replacement can copy it. Where a
pattern could match a string in several ways, PostgreSQL's rules choose
one, and the crate gives that one, as a server whose encoding is UTF-8
gives it under a deterministic collation, for every string a `text` of
such a server can hold: valid UTF-8 without the character U+0000.
PostgreSQL refuses regular expressions under a collation that is not
deterministic, so a caller leaves those to it; a pattern depends on the
collation only through the facts its caller gives, the cases of the
characters it folds and the characters of the classes it reads, and
the crate refuses a pattern whose facts its caller does not give.
It takes only the patterns whose answers it gives as PostgreSQL does, a
set of **forms** its documentation lists, and refuses every other
pattern, so that its caller can leave that pattern to PostgreSQL. Once
compiled, a pattern runs over a **batch**, many strings in one call,
and the call takes no memory. The crate needs no PostgreSQL to run. The
requirements go from the crate as a whole to the forms it takes, the
match and its groups, the replacement, the calls over a batch, the
errors, the memory a compiled pattern holds, a pattern compiled for a
test of a match, the matches of a string one after another from a
start, the first match of a batch from a start, the budget of a call,
a pattern compiled without regard to case by its caller's cases, a
pattern compiled with the classes its caller gives, the bound of the
stack, and the constraints in a pattern; the crate's documentation
holds their rules and limits, and
[design.md](design.md) explains the whole and the reasons.

## Requirements

### Requirement: A crate of its own
The engine SHALL be the Rust crate
[`pg-regex`](../../../crates/pg-regex/src/lib.rs), which needs no crate
of Tessera and no code of PostgreSQL, and which SHALL build, pass its
tests and pack by itself; its contract holds the rules of its
dependencies and of unsafe code.

#### Scenario: The crate packs alone
- **WHEN** the crate is packed, as for publishing
- **THEN** its library builds and its tests pass from the packed files
  and the crates its manifest names
- **Verified by:**
  `.github/workflows/ci.yml::--no-verify -p pg-regex`;
  `.github/workflows/ci.yml::cargo publish --dry-run --locked -p pg-regex`

### Requirement: Documentation complete by itself
The crate's documentation SHALL be complete by itself, from its page,
[`lib`](../../../crates/pg-regex/src/lib.rs), to every public item, so
that a caller who reads only it can use the crate.

#### Scenario: Every public item documented
- **WHEN** the crate is built with documentation required of every
  public item
- **THEN** it builds without a warning
- **Verified by:** `crates/pg-regex/src/lib.rs::#![deny(missing_docs)]`;
  `.github/workflows/ci.yml::cargo doc --locked -p pg-regex --no-deps`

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

### Requirement: Calls over a batch without memory
Once a pattern is compiled, a call over a batch of strings SHALL take
no memory from the allocator and SHALL give each string the answer it
gives the string alone, its steps bounded as
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) and
[`Replacement::write`](../../../crates/pg-regex/src/replace.rs) state,
over the scratch area of
[`Regex::scratch_words`](../../../crates/pg-regex/src/lib.rs) its
caller gives, within the budget of a call (requirement "The budget of
a call"). A compiled pattern and a replacement SHALL be usable from
several threads at once.

#### Scenario: No allocation in a call
- **WHEN** a compiled pattern matches and replaces a batch of strings
  in a build that counts allocations
- **THEN** the calls make no allocation
- **Verified by:**
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`

#### Scenario: A batch gives each string its own answer
- **WHEN** a batch of strings is matched in one call
- **THEN** each answer equals the one of a call over that string alone
- **Verified by:**
  `crates/pg-regex/src/properties.rs::a_batch_answers_each_string_alone`

#### Scenario: A compiled pattern shared by threads
- **WHEN** the crate's tests are compiled
- **THEN** a compiled pattern and a compiled replacement are `Send` and
  `Sync`, checked by the compiler
- **Verified by:** `crates/pg-regex/src/properties.rs::shared_and_small`

#### Scenario: Steps bounded by the bytes
- **WHEN** patterns and strings that make backtracking engines take
  time exponential or quadratic in the length are matched
- **THEN** the steps of the automata and the words of the scratch
  area touched stay within the bytes and the strings times the
  pattern's constant, for batches of empty strings, of a long string
  among short ones and over a scratch area left dirty too, and the
  steps of a replacement within its bound, for replacements that write
  nothing too
- **Verified by:**
  `crates/pg-regex/src/count.rs::patterns_slow_for_backtracking`;
  `crates/pg-regex/src/count.rs::a_batch_of_empty_strings`;
  `crates/pg-regex/src/count.rs::a_long_string_among_short_ones`;
  `crates/pg-regex/src/properties.rs::a_batch_answers_each_string_alone`;
  `crates/pg-regex/src/count.rs::replacements_that_write`;
  `crates/pg-regex/src/count.rs::replacements_that_write_nothing`

### Requirement: Errors, never panics
No call SHALL panic, whatever its input. A refusal SHALL be a
[`Refusal`](../../../crates/pg-regex/src/error.rs), a value that owns no
memory, with a static text, whose kind and place are those
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) names. A call given
a buffer or a scratch area too small for its answer SHALL return a
[`CallError`](../../../crates/pg-regex/src/search.rs) and write nothing
into the buffer or the slots of answers. A write given the length that
its sizing found SHALL so write nothing into a buffer shorter than that
length; given another length, as
[`Replacement::write`](../../../crates/pg-regex/src/replace.rs)
documents, it MAY write a part of its answer before its error, and
SHALL never write past the buffer.

#### Scenario: Any bytes as a pattern
- **WHEN** a fuzz target compiles arbitrary strings as patterns and
  matches the ones taken against arbitrary bytes
- **THEN** no call panics, and every bound lies within the string, a
  group's within its match, each start not after its end
- **Verified by:**
  `crates/pg-regex/fuzz/fuzz_targets/pattern.rs::fuzz_target!`

#### Scenario: A buffer or a scratch area too small
- **WHEN** a replacement is written into a buffer shorter than the
  length its sizing found, or a batch is matched with a scratch area
  too small for its longest string
- **THEN** the call returns an error, and the buffer and the slots of
  answers are unchanged
- **Verified by:** `crates/pg-regex/src/replace.rs::room_too_small`;
  `crates/pg-regex/src/properties.rs::room_too_small`

#### Scenario: The place of a refusal
- **WHEN** patterns with a form not taken at their start, middle and
  end, and patterns past each limit, are compiled
- **THEN** each refusal's kind is right, its place is the one
  [`Regex::new`](../../../crates/pg-regex/src/lib.rs) names, and the
  error is `Copy`, checked by the compiler
- **Verified by:** `crates/pg-regex/src/tests.rs::forms_refused`;
  `crates/pg-regex/src/tests.rs::limits`;
  `crates/pg-regex/src/properties.rs::shared_and_small`

#### Scenario: A write given a length not its sizing's
- **WHEN** `x` is replaced by `^x` with `a\&`, given the length 1 and a
  buffer of one byte
- **THEN** the write returns an error, writes no byte past the buffer,
  and may have written a part of its answer into it
- **Verified by:**
  `crates/pg-regex/src/replace.rs::a_length_not_its_sizings`

### Requirement: The memory of a compiled pattern
A compiled pattern, [`Regex`](../../../crates/pg-regex/src/lib.rs),
and a replacement,
[`Replacement`](../../../crates/pg-regex/src/replace.rs), SHALL each
say how many bytes of memory they hold beside the value itself, so
that a caller that keeps them can bound the memory they hold together.
A compiled pattern's number SHALL stay under a ceiling that its
documentation names, the bound of its automata and what compiling keeps
beside them; a replacement's SHALL grow with the length of its text.

#### Scenario: Small and large
- **WHEN** a test compiles a pattern of one literal and a pattern near
  the bound of memory of its automata, and reads two replacements, one
  short and one long
- **THEN** each number is above zero, the large pattern's is above the
  small one's and under the documented ceiling, and the long
  replacement's is above the short one's
- **Verified by:**
  `crates/pg-regex/src/tests.rs::the_memory_of_a_compiled_pattern`;
  `crates/pg-regex/src/tests.rs::the_memory_of_a_parsed_pattern`;
  `crates/pg-regex/src/search.rs::the_memory_an_engine_holds`;
  `crates/pg-regex/src/replace.rs::the_memory_of_a_replacement`

### Requirement: Patterns compiled for a test of a match
The crate SHALL compile a pattern for a test of a match, a
[`Regex`](../../../crates/pg-regex/src/lib.rs) made by its constructor
`new_without_groups`, whose documentation holds its rules, its groups
read as groups that do not capture, as PostgreSQL compiles a pattern
whose caller asks for no piece of the match. Within its limits it
SHALL take every pattern of a form `Regex::new` takes, and the patterns
`Regex::new` refuses only for the division of a match among groups, a
quantified group that captures and `|` over a group that captures; it
SHALL refuse every other. Its limits are those of `Regex::new` but that
of the groups; as they bound other automata, a pattern near a limit may
be taken one way and refused the other. The value SHALL be an ordinary
`Regex` with no group: its `groups` SHALL be 0, and its answer for a
string of valid UTF-8 without U+0000 SHALL be whether the string holds
a match and, in `get(0)`, the bounds of the match, as PostgreSQL gives
them for the pattern compiled without its groups in a server in UTF-8
under a deterministic collation, with no bounds for a group.

#### Scenario: PostgreSQL's tests over a small world
- **WHEN** every pattern of a world of tests, made by the generator of
  the world of answers with its groups that capture quantified or
  under `|`, is compiled for a test and matched against every string of
  up to three characters of `a`, `b`, `é` and a newline
- **THEN** whether each string holds a match, and the bounds of the
  match, are what PostgreSQL gives, read from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_tests`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Every pattern of Regex::new
- **WHEN** every pattern of the world of answers and of the list
  written by hand that `Regex::new` takes is compiled for a test too
  and matched against the same strings
- **THEN** it is taken, unless it passes a limit of the second way
  alone, its answers have no group, and whether each string holds a
  match and the bounds of the match are those of the corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_answers`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: The forms of a test over the worlds of refusals
- **WHEN** every pattern of the two worlds of refusals is compiled for
  a test
- **THEN** each one PostgreSQL rejects for its syntax is refused, each
  one that the recognizer of the forms, reading its groups as groups
  that do not capture, calls a form is taken unless it passes a limit,
  and each one taken is one it calls a form
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_characters`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_tokens`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Patterns taken for a test alone
- **WHEN** the patterns `^https?://(www\.)?([^/]+)/`, `(a|b)+c`,
  `(a)|b` and 40 groups that capture side by side, and a back
  reference, `(a)\1`, are compiled by `Regex::new` and for a test, and
  the ones taken are matched against strings chosen for each
- **THEN** `Regex::new` refuses all of them, the test takes all but the
  back reference, and whether each string holds a match and the bounds
  of the match are what PostgreSQL gives, read from its corpus of
  answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: A test as the model
- **WHEN** patterns of the forms of a test, drawn at random past the
  small world, are compiled for a test and matched against strings
  drawn at random, ASCII and multibyte UTF-8
- **THEN** whether each string holds a match, and the bounds of the
  match, are what the reference apart from the engine says
- **Verified by:**
  `crates/pg-regex/src/properties.rs::a_test_answers_as_the_model`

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

### Requirement: The budget of a call
A call of the crate over strings, as
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs), `find`,
`Regex::find_batch_from`, `Regex::matches`,
`Replacement::replace_every`,
[`Replacement::length`](../../../crates/pg-regex/src/replace.rs) and
`write`, SHALL take a budget of the steps it may do, which it lessens,
and whose documentation holds the steps counted and the units of work.
It SHALL check the budget before each unit, or once before units whose
most steps, known before they start, what is left covers, and charge
the units' steps after them, so that it does at most its budget and one
unit, a unit at most the larger of one more step than the string it
works on has bytes and the replacement's longest literal piece. A
sizing of replaced strings SHALL charge each byte it counts as the
write charges each byte it copies, so that a write given what its
sizing found needs no more budget than that sizing took. Where the
budget is spent, it SHALL stop with the strings it has finished
answered as alone, say which it did not finish, by the count it returns
or by a [`CallError`](../../../crates/pg-regex/src/search.rs) of its own
kind, and take no memory. A budget of at least a call's work SHALL
answer all its strings.

#### Scenario: A call's budget
- **WHEN** batches of strings are matched by `find_batch` and `find`
  and replaced, and the matches of strings searched and replaced one
  after another, with budgets from none up to the work they take, the
  steps counted as the tests count them; and with budgets that leave
  nothing, and then one step, right before each kind of unit: the count
  of the characters before a start past the end of every string, a scan
  of literals, a check of a held literal, a walk, the clearing of a
  division's words and a part of a replacement, as for `x` by `^x` and
  a replacement of ten `\&`, and for `x` by `^x` and a literal of
  4 000 bytes; and a write given the length its sizing found, at the
  budget the sizing took, for `x` by `^x` and 600 `\&`, which a budget
  of 1 000 does not let the sizing finish
- **THEN** each call does at most its budget and one unit, answers each
  string it finishes as alone, and says which it did not finish; with
  nothing left the unit does not start and its string is not finished,
  with one step left it runs whole; a budget of a call's whole work
  answers all its strings; and the write takes no more steps than its
  sizing
- **Verified by:**
  `crates/pg-regex/src/properties.rs::a_batch_within_a_budget`;
  `crates/pg-regex/src/properties.rs::every_match_within_a_budget`;
  `crates/pg-regex/src/count.rs::a_budget_before_each_unit`;
  `crates/pg-regex/src/count.rs::a_budget_of_the_whole_work`;
  `crates/pg-regex/src/count.rs::a_budget_before_each_unit_of_a_replacement`;
  `crates/pg-regex/src/count.rs::a_write_at_its_sizings_budget`;
  `crates/pg-regex/src/count.rs::a_budget_before_each_unit_of_every_match`;
  `crates/pg-regex/src/count.rs::a_budget_of_the_whole_work_of_every_match`;
  `crates/pg-regex/src/count.rs::a_budget_before_each_unit_of_every_replacement`;
  `crates/pg-regex/src/count.rs::a_budget_of_the_whole_work_of_every_replacement`

#### Scenario: Work the budget covers
- **WHEN** a batch of strings of at most 4 KiB, two of 63 bytes among
  them, is matched by `find_batch` with a budget of the most work its
  documentation bounds, and with a step less, and with no bound over a
  string of 4 KiB and over one of a byte more; `x` by `^x` and ten `\&`
  is sized with a budget of 42, the most its documentation bounds before
  a part is visited, and with 41, and written with its 21 steps and with
  20; and a replacement of a million `\9` is sized with no budget
- **THEN** the batch whose most work the budget covers, and the string
  of 4 KiB, are searched with no check of the budget, and the others
  with a check before each unit, every string answered either way; the
  sizing at 42 and the write at 21 make no check; the sizing at 41
  checks each unit and measures the string, and the write at 20 gives
  `CallError::BudgetSpent`; the sizing of a million `\9` makes one
  check and visits no part
- **Verified by:**
  `crates/pg-regex/src/count.rs::a_covered_batch_unchecked`;
  `crates/pg-regex/src/count.rs::a_covered_replacement_unchecked`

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
