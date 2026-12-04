## ADDED Requirements

### Requirement: regexp_replace with flags, a start and a count
Calls of `regexp_replace(text, text, text, text)` whose flags are empty
or `g`, of `regexp_replace(text, text, text, int4)`, of
`regexp_replace(text, text, text, int4, int4)`, and of
`regexp_replace(text, text, text, int4, int4, text)` whose flags are
empty or `g`, whose pattern, replacement, flags, start and count are not
columns, SHALL be computed by Tessera's expressions a batch at a time,
under a deterministic collation, and SHALL give for every row whose
string is valid UTF-8 with no zero byte the core's result: the matches
searched from the start, a count of characters from 1, each next one
from the end of the one before or one character past an empty one, and
of them the one the count names replaced, or every one for a count of 0
and for the flag `g` without a count. Flags other than empty and `g`,
such as `i`, a start below 1, a count below 0, and flags the core
refuses SHALL leave every row of the call to the core's function, which
raises the core's errors and SQLSTATE at the first row the core would
evaluate, and none where no row is. A string whose matches or whose
replaced matches pass their own budget of work in the crate `pg-regex`,
or a whole budget of a call alone (requirement "The work of a call of
the crate"), SHALL be computed by the core's function. A flag, a start
or a count that is a column SHALL leave the expression to the core. The
other rows the core's function computes, the errors raised and where,
and a collation that is not deterministic SHALL be as the requirement
"regexp_replace in batches" states.

#### Scenario: Every match replaced
- **WHEN** queries compute `regexp_replace` with the flag `g`, and
  with a start of 1 and a count of 0, of a `text` column, read in the
  bytes form and as `Datum` values, holding URLs, short strings of
  digits among letters, multibyte UTF-8, `NULL` rows and empty strings,
  over several batches, with patterns of the crate's forms that match
  many times in a string, match empty, are tied by `^` or `$`, or match
  no string, and replacements with `\1`, `\&` and none
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Every match replaced`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Every match
  replaced`

#### Scenario: A start and the number of a match
- **WHEN** queries compute `regexp_replace` of a column with starts of
  1, inside a string, on a character of several bytes, at one past a
  string's last character and far past it, with counts of 0, 1, 2 and
  past a string's matches, with empty flags and with `g`, which a count
  overrides, and with a start and a count that are `NULL`
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/A start and the number
  of a match`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/A start and the
  number of a match`

#### Scenario: Flags and arguments left to the core
- **WHEN** queries compute `regexp_replace` with the flags `i`, `gi`,
  `c` and `x`; with a flag, a start and a count taken from a column;
  and a prepared query whose flags, given by a parameter of a generic
  plan, are `g` at one execution and `i` at the next
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Flags and arguments
  left to the core`

#### Scenario: The core's errors of the forms
- **WHEN** a query computes `regexp_replace` with a start of 0, with a
  count of -1, with the flag `z`, and, in the form with four arguments
  of `text`, with flags that begin with a digit, each once over rows
  and once over a table with no row
- **THEN** each first raises the core's error and SQLSTATE, and each
  second raises none
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors of
  the forms`

#### Scenario: Strings past the crate's budget of work
- **WHEN** a query computes `regexp_replace(s, 'x[^y]*z|x', '-', 'g')`
  over a column of short strings, one string of 64 `x` and one of
  thousands of `x`, the walks of both passing the crate's budget of
  work: as `Datum` values of a table, which keeps the first in place
  and the second compressed, and in the bytes form, where both are in
  place
- **THEN** its results are those of the core, and the core's function
  computes both strings
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Strings past the
  crate's budget of work`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Strings past the
  crate's budget of work`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_forms()`

### Requirement: The work of a call of the crate
The setting `tessera.regexp_call_budget`, an integer of at least 1 and
125 506 by default, in thousands of the steps the crate `pg-regex`
counts, which any session may change, SHALL bound the work of each call
of the crate over a word of 64 rows that the functions of this
capability make: of a filter, of a match and of a replacement, with or
without flags. Tessera SHALL check for interrupts before each such call,
before each row it gives to the core's function, before it unpacks each
compressed or external value, and before it makes each row's result.
Where a call's budget runs out, Tessera SHALL call the crate again from
the first string the call did not finish, with a new budget; a string
that a whole budget does not finish alone SHALL be computed by the
core's function, a row at a time. A query's results SHALL be the same
whatever its value.

#### Scenario: The budget's values
- **WHEN** a session shows the setting, then sets it to 1 and to 0; and
  a role's setting gives it 5 before a new session loads Tessera's
  modules
- **THEN** it shows its default, takes 1, refuses 0 with the core's
  error of a value out of range, and the new session shows 5
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The budget's values`

#### Scenario: The same results at any budget
- **WHEN** queries compute `regexp_replace` without flags, with `g` and
  with a start and a count, filter by `~`, and compute `regexp_match`,
  a subscript of it and `substring` by a pattern, over several batches
  of URLs and longer strings, read in the bytes form and as `Datum`
  values, with the setting at 1, at a value that takes several calls a
  word, and at its default
- **THEN** their results are those of the core at each value
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The same results at
  any budget`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/The same results
  at any budget`

#### Scenario: A word in several calls
- **WHEN** the kernels' test module calls the step of each function
  over its column of 200 rows with the setting at 1, at a value that
  takes several calls a word, and at its default
- **THEN** at 1 the core's function computes the strings a whole budget
  does not finish; at the middle value the words take several calls
  and no string goes to the core; at the default each word takes one
  call and none goes to the core; and every row equals the core's
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_budget()`

#### Scenario: A cancel between the calls of a word
- **WHEN** the suite of the loops' turns marks a cancel pending at the
  turn before a word's find, at the turn before a row's result, and at
  the turn before a compressed value is unpacked; and counts the turns
  of the four loops for a replacement, a filter and a match, and for a
  value unpacked as a column of one row, the rows of the core's
  function among them
- **THEN** each query ends with the core's error of a cancel at the next
  turn: before that find's write, which does not run; before the next
  row's result; and at the turn before that value's call of the crate,
  which does not run; and the turns are counted for each loop apart
- **Verified by:**
  `test/sql/interrupt_loops.sql::-- spec: regexp-functions/A cancel
  between the calls of a word`

#### Scenario: A cancel before a row of the core
- **WHEN** the suite of the loops' turns marks a cancel pending at the
  turn before a row given to the core's function of `regexp_replace`
  with a start past every string, whose function checks for no cancel
- **THEN** the query ends with the core's error of a cancel at the turn
  before the next row of the core
- **Verified by:**
  `test/sql/interrupt_loops.sql::-- spec: regexp-functions/A cancel
  before a row of the core`

## MODIFIED Requirements

### Requirement: The entry points of regular expressions
The entry points `tess_regex_compile`, `tess_regex_free`,
`tess_text_regexp_find`, `tess_text_regexp_write`,
`tess_text_regexp_find_from` and `tess_text_regexp_write_from` of
`tessera/text.h` SHALL compute `regexp_replace` with the crate
`pg-regex`. `tess_regex_compile` SHALL compile a pattern and a
replacement into a value the caller owns until it gives it to
`tess_regex_free`, or say that the crate refuses the pattern, or that
the pattern or the replacement is longer than 4 000 bytes or is not
UTF-8; it SHALL take memory of Rust's allocator only, within that bound
and the crate's limits. `tess_text_regexp_find` SHALL find the matches
of the selected rows of one word of 64 rows of a mask into that value,
with a scratch area the caller gives of at least a bit for each byte of
the longest string and a budget of the crate's steps, return the length
of their results, leave a compressed or external value in `rest`, and
set in a mask of its own the rows it did not finish within the budget,
whose results it does not count, the work of their length within the
same budget. `tess_text_regexp_write` SHALL write the results of the
rows that find answered, which the caller gives as its rows, given a
budget as the find's and the length found, which the buffer must hold,
one after another into the buffer, and the end of each at the row's
place in the word, each piece checked against the buffer as it copies
it.
`tess_text_regexp_find_from` SHALL do as `tess_text_regexp_find` for the
matches searched from a start, a count of the characters before it, and
of them for the match a count names, or for every match for a count of
0, and SHALL also set in a mask of its own the rows whose string passed
its own budget. `tess_text_regexp_write_from` SHALL write the results of
the rows that find answered, given as its rows, as
`tess_text_regexp_write` writes the find's, given the same start, count
and budget, a scratch area as the find's, and the length found, which
the buffer must hold. It SHALL check each piece against the buffer as it
copies it and never write past the buffer: given arguments other than
the find's, it SHALL fail with a status where its results do not fit,
the buffer's bytes then undefined. Finding and writing that succeed
SHALL take no memory. None of the six SHALL raise ERROR or call
PostgreSQL.

#### Scenario: A word found and written
- **WHEN** a test compiles Q29's pattern and `\1`, and finds and writes
  the second word of a mask of strings in the bytes form and as
  `Datum` values, some not selected, some `NULL` and one compressed
- **THEN** each selected string that is not `NULL` gets the crate's
  result, the compressed one is in `rest`, and no call but compiling
  allocates
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_of_regexp_replace_found_and_written`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_and_written_without_memory`

#### Scenario: Patterns refused
- **WHEN** a test compiles a pattern the crate does not take, and a
  pattern that is not UTF-8
- **THEN** each is reported refused, and nothing stays allocated
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_patterns_refused`

#### Scenario: Too little room
- **WHEN** a test finds a word, also from a start, with a scratch area
  too short for its longest string, or writes it, also from a start,
  with a scratch area too short or into a buffer shorter than the length
  found; and writes a word from a start into a buffer of the length
  found, with a count other than the find's that gives longer results
- **THEN** each call fails with a status; the first ones write nothing,
  and the last writes nothing past the buffer
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_with_too_little_room`;
  `crates/tessera-capi/tests/text.rs::regexp_from_a_start_with_too_little_room`

#### Scenario: A word found from a start and written
- **WHEN** a test compiles `[0-9]+` and `<\&>`, and finds from starts
  of 0, 1 and past the strings, for counts of 0, 1 and 2, and writes
  the second word of a mask of strings in the bytes form and as `Datum`
  values, multibyte UTF-8 among them, some not selected, some `NULL`
  and one compressed
- **THEN** each selected string that is not `NULL` gets the crate's
  result, the compressed one is in `rest`, no row is given up, and no
  call but compiling allocates
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_found_from_a_start_and_written`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_from_a_start_and_written_without_memory`

#### Scenario: Strings given up and not finished
- **WHEN** a test finds every match of `x[^y]*z|x` in a word of short
  strings and one of 64 `x`, then writes the rows it answered; and
  finds and writes a word of Q29's addresses, also from a start, with a
  budget that ends inside its third string, then again from that row
- **THEN** the row of 64 `x` is set in the mask of rows given up and
  gets no result, and every other row gets the crate's result; with
  the small budget, the rows from the third on are set in the mask of
  rows not finished, the first two get the crate's result from the
  first pair of calls, and the rest from the second
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_from_a_start_given_up_and_not_finished`;
  `crates/tessera-capi/tests/text.rs::regexp_calls_within_a_budget`

### Requirement: The entry points of a filter and of a match
The entry points `tess_regex_compile_filter`, `tess_text_regexp_filter`
and `tess_text_regexp_match` of `tessera/text.h` SHALL compute the
filters and the matches with the crate `pg-regex`.
`tess_regex_compile_filter` SHALL compile a pattern for a filter, its
groups read as groups that do not capture, into a value of
`tess_regex_compile`'s kind, as `tess_regex_compile` compiles one, or
say that the crate refuses it or that it is longer than 4 000 bytes or
not UTF-8. `tess_text_regexp_filter` and `tess_text_regexp_match` SHALL
take one word of 64 rows of a mask a call, with a scratch area the
caller gives of at least a bit for each byte of the longest string in
place and a budget of the crate's steps: the first over a value of
`tess_regex_compile_filter`, the second over a value of
`tess_regex_compile` whose replacement is empty. Each SHALL set in a
mask of its own the rows it did not finish within the budget, as for a
compressed or external value.
`tess_text_regexp_filter` SHALL narrow that word of the mask to the
rows whose string holds a match, or, negated, holds none; a row with
`NULL` SHALL leave it, and a row whose value is compressed or external
SHALL leave it and be set in `rest`, a row not finished leave it too.
`tess_text_regexp_match` SHALL give the rows of the word whose string
holds a match, and the number of pieces of the pattern, `p`: its
groups, or 1 for a pattern without groups. It SHALL write the bounds
of the pieces of each such row into an array the caller gives of at
least `128 * p` slots of `Size`, laid out as below, leave the slots of
the other rows as they were, and leave a compressed or external value
in `rest`.
A call given a scratch area or an array of bounds too short SHALL fail
with a status and write nothing. A call over a word that succeeds SHALL
take no memory, and none of the three SHALL raise ERROR or call
PostgreSQL.

```
bounds, slots of Size; p pieces, 1 to 32; i the row's place in the
word, 0 to 63; k a piece, 0 to p - 1

slot                  holds
2 * (p * i + k)       the start of piece k of row i, in bytes of the
                      row's string
2 * (p * i + k) + 1   the end of piece k of row i
                      both SIZE_MAX for a group that takes no part
                      in the match
```

#### Scenario: A word filtered and matched
- **WHEN** a test compiles for a filter Q29's pattern and
  `^https?://(www\.)?[a-z]+`, and with an empty replacement Q29's
  pattern, a pattern of three groups and a pattern without groups, and
  filters, also negated, and matches the second word of a mask of
  strings in the bytes form and as `Datum` values, some not selected,
  some `NULL` and one compressed
- **THEN** each selected string that is not `NULL` gets the crate's
  answer, its bounds at the slots drawn above, the compressed one is in
  `rest`, and no call but compiling allocates
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_filtered_and_matched`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_filtered_and_matched_without_memory`

#### Scenario: Too little room for a filter or a match
- **WHEN** a test filters or matches a word with a scratch area too
  short for its longest string, or matches it into an array of bounds
  too short for its pieces
- **THEN** the call fails with a status and writes nothing
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_filter_and_match_with_too_little_room`

#### Scenario: Patterns refused for a filter
- **WHEN** a test compiles for a filter a pattern with a back
  reference, a pattern that is not UTF-8, and one longer than 4 000
  bytes
- **THEN** each is reported refused, and nothing stays allocated
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_filter_patterns_refused`

#### Scenario: A filter and a match past the budget
- **WHEN** a test filters, also negated, and matches a word of Q29's
  addresses with a budget that ends inside its third string
- **THEN** the rows from the third on are set in the mask of rows not
  finished, and are neither kept by the filter nor among the rows that
  match; the first two get the crate's answer
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_calls_within_a_budget`
