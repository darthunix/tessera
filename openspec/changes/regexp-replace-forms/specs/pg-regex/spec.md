## ADDED Requirements

### Requirement: The matches of a string one after another
For a compiled [`Regex`](../../../crates/pg-regex/src/lib.rs), a string
and a start counted in characters, the crate SHALL give the matches
PostgreSQL finds one after another, as its `regexp_replace` with the
flag `g` finds them, each with the bounds of its groups, by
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
of strings and a start counted in characters, the crate SHALL give
each string, by
[`Regex::find_batch_from`](../../../crates/pg-regex/src/lib.rs), whose
documentation holds the rules and the budget, the first of the matches
`Regex::matches` gives from that start, with the bounds of its groups,
or no match: the match `regexp_replace` with a start and without the
flag `g` replaces. Its work SHALL stay within the bound of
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

## MODIFIED Requirements

### Requirement: The replacement
The crate SHALL write, for a string, a compiled pattern and a
replacement, the string PostgreSQL's `regexp_replace` without flags
returns, reading the replacement as
[`Replacement`](../../../crates/pg-regex/src/replace.rs) states. For a
batch it SHALL give first the length of all its replaced strings, then
write them one after another into one buffer of the caller, with the
end of each. For one string and a start it SHALL also give, by
`Replacement::replace_every`, whose documentation holds its rules and
its budgets, the string `regexp_replace` returns with every match from
that start replaced, a piece at a time to the caller, or the error of a
string given up.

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
