# regexp-functions Specification

## Purpose
`regexp_replace(text, text, text)` computed by Tessera a batch of rows
at a time, with the crate `pg-regex`, giving the core's results and
raising the core's errors. A **pattern** is the regular expression the
call's second argument holds, and the **replacement** its third. The
requirements go from the function's results and errors to the setting
of the rows computed before a pattern is compiled and the kernels'
entry points; [design.md](design.md) explains the whole and the
reasons.

## Requirements

### Requirement: regexp_replace in batches
A call of `regexp_replace(text, text, text)` whose pattern and
replacement are not columns SHALL be computed by Tessera's expressions a
batch at a time, under a deterministic collation, and SHALL give for
every row whose string is valid UTF-8 with no zero byte the core's
result: the string with the first match the core finds replaced as the
core replaces it. It SHALL raise the core's errors, and only where the
core would evaluate a row: a pattern the core refuses, as invalid or as
too complex, SHALL raise the core's error and SQLSTATE at the first row
evaluated, and a query that evaluates no row SHALL raise none. The
core's function SHALL compute the rows, a row at a time, where the crate
does not apply: a pattern of a form the crate does not take (the forms
are those [`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists), a
pattern or a replacement longer than 4 000 bytes, a server whose
encoding is not UTF-8, a call that has no collation, and a string
longer than 268 435 454 bytes, which the core refuses. A collation that
is not deterministic SHALL leave the whole expression to the core.

#### Scenario: Query 29's key
- **WHEN** a query groups the rows of a `text` column, read in the
  bytes form and as `Datum` values, holding URLs, other strings,
  multibyte UTF-8, `NULL` rows and empty strings, over several
  batches, by
  `regexp_replace(col, '^https?://(?:www\.)?([^/]+)/.*$', '\1')`
- **THEN** its groups are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Query 29's key`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Query 29's key`

#### Scenario: Matches and replacements
- **WHEN** queries compute `regexp_replace` of a column with patterns
  of the crate's forms that match at the start, inside and at the end,
  match empty, or do not match, and replacements with `\1` to `\9`,
  `\&`, `\\`, a `\` before another character and none
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Matches and replacements`

#### Scenario: Patterns the crate does not take, or that change
- **WHEN** a query computes `regexp_replace` with a pattern of a form
  the crate does not take, such as a back reference, and a prepared
  query with 40 patterns given by a parameter in turns
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Patterns the crate does
  not take, or that change`

#### Scenario: The core's errors
- **WHEN** a query computes `regexp_replace` with an invalid pattern,
  once over rows and once over a table with no row; under a collation
  that is not deterministic; and with no collation, a column of
  collation `"C"` against a pattern that a subquery takes from a
  column of collation `"POSIX"`, in an expression whose result needs
  no collation, as its length
- **THEN** the first raises the core's error and SQLSTATE, the second
  raises none, and the others the core's errors
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors`

#### Scenario: A server not in UTF-8
- **WHEN** a database whose encoding is not UTF-8 computes
  `regexp_replace` of a column
- **THEN** its results are those of the core's function
- **Verified by:** review only — the suites run in a database in
  UTF-8; the step's test of the encoding is read in its code

### Requirement: The rows before a pattern is compiled
The setting `tessera.regexp_compile_rows`, an integer of at least 1,
1 024 by default, which any session may change, SHALL say how many
rows of a pattern the core's function computes in a process before the
crate compiles the pattern and computes the rest. A query's results
SHALL be the same whatever its value.

#### Scenario: The setting's values
- **WHEN** a session shows the setting, then sets it to 1 and to 0; and
  a role's setting gives it 5 before a new session loads Tessera's
  modules
- **THEN** it shows 1024, takes 1, refuses 0 with the core's error of
  a value out of range, and the new session shows 5
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The setting's values`

#### Scenario: The same results at any value
- **WHEN** a query computes `regexp_replace` over several batches with
  the setting at 1 and at its default
- **THEN** its results are those of the core in both
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The same results at any value`

### Requirement: The entry points of regular expressions
The entry points `tess_regex_compile`, `tess_regex_free`,
`tess_text_regexp_find` and `tess_text_regexp_write` of
`tessera/text.h` SHALL compute `regexp_replace` with the crate
`pg-regex`. `tess_regex_compile` SHALL compile a pattern and a
replacement into a value the caller owns until it gives it to
`tess_regex_free`, or say that the crate refuses the pattern, or that
the pattern or the replacement is longer than 4 000 bytes or is not
UTF-8; it SHALL take memory of Rust's allocator only, within that
bound and the crate's limits.
`tess_text_regexp_find` SHALL find the matches of the selected rows of
one word of 64 rows of a mask into that value, with a scratch area the
caller gives of at least a bit for each byte of the longest string,
return the length of their results, and leave a compressed or external
value in `rest`. `tess_text_regexp_write` SHALL write the results of
those rows one after another into a buffer the caller gives of that
length, and the end of each at the row's place in the word. Finding and
writing that succeed SHALL take no memory. None of the four SHALL raise
ERROR or call PostgreSQL.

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
- **WHEN** a test finds a word with a scratch area too short for its
  longest string, or writes it into a buffer shorter than the length
  found
- **THEN** the call fails with a status and writes nothing
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_with_too_little_room`
