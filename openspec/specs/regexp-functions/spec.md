# regexp-functions Specification

## Purpose
Functions of regular expressions computed by Tessera a batch of rows
at a time, with the crate `pg-regex`, giving the core's results and
raising the core's errors: `regexp_replace(text, text, text)`; the
filters `~` and `!~` of `text` and `char(n)`, `regexp_like(text, text)`
and `SIMILAR TO`; `regexp_match(text, text)` and its subscript by a
constant; and `substring(text, text)`, a piece of a match. A
**pattern** is the regular expression a call's second argument holds,
and the **replacement** the third argument of `regexp_replace`. A
**filter** keeps the rows whose string holds a match of its pattern,
or, for `!~`, holds none. The requirements go from the functions'
results and errors to a subscript computed by a batch function, the
setting of the rows computed before a pattern is compiled, and the
kernels' entry points; [design.md](design.md) explains the whole and
the reasons.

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

### Requirement: Filters by a pattern in batches
A filter by `~` or `!~` of a `text` or `char(n)` column, or by
`regexp_like(text, text)`, whose pattern is not a column, SHALL be
computed by Tessera's expressions a batch at a time, under a
deterministic collation, and SHALL keep, of the rows whose string is
valid UTF-8 with no zero byte, the rows the core keeps: for `~` and
`regexp_like` those whose string holds a match of the pattern, for `!~`
those whose string holds none, and no row whose string is `NULL`. The
crate SHALL take a filter's pattern with its groups read as groups that
do not capture, as the core compiles a filter, so that a quantified
group that captures and `|` over a group that captures are taken.
`SIMILAR TO` and `NOT SIMILAR TO`, which the core computes as `~` and
`!~` of the pattern it translates, SHALL be computed so too. The rows
the core's function computes, the errors raised and where, and a
collation that is not deterministic SHALL be as the requirement
"regexp_replace in batches" states, with no replacement.

#### Scenario: A filter of URLs
- **WHEN** queries over a `text` column, read in the bytes form and as
  `Datum` values, holding URLs, other strings, multibyte UTF-8, `NULL`
  rows and empty strings, over several batches, filter by `~`, `!~`
  and `regexp_like` with patterns of the crate's forms that match at
  the start, inside and at the end, match empty, or match no string,
  and with patterns of a quantified group that captures, as
  `^https?://(www\.)?`, and of `|` over a group that captures; and by
  `~` and `!~` of a `char(n)` column
- **THEN** they keep the rows the core keeps
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/A filter of URLs`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/A filter of URLs`

#### Scenario: SIMILAR TO and conditions around a filter
- **WHEN** queries filter by `SIMILAR TO` and `NOT SIMILAR TO` with
  `%`, `_`, `|` and parentheses, by `~ ANY` of a constant array of
  patterns, and by `~` under `NOT`, `OR` and `CASE`
- **THEN** they keep the rows the core keeps
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/SIMILAR TO and
  conditions around a filter`

#### Scenario: Filters with patterns refused or that change
- **WHEN** a query filters by `~` with a pattern of a form the crate
  does not take, such as a back reference, and a prepared query by 40
  patterns given by a parameter in turns
- **THEN** they keep the rows the core keeps
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Filters with patterns
  refused or that change`

#### Scenario: The core's errors of a filter
- **WHEN** a query filters by `~` with an invalid pattern that a
  subquery gives, once over rows and once over a table with no row; by
  `~` with an invalid constant pattern over a table with no row; under a
  collation that is not deterministic; and with no collation, a column
  of collation `"C"` against a pattern that a subquery takes from a
  column of collation `"POSIX"`
- **THEN** the first raises the core's error and SQLSTATE, the second
  raises none, the constant pattern raises the core's error as the
  core's planner estimates the filter, with Tessera on and off alike,
  and the others the core's errors
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors of a filter`

#### Scenario: A filter in a server not in UTF-8
- **WHEN** a database whose encoding is not UTF-8 filters a column by
  `~`
- **THEN** it keeps the rows the core's function keeps
- **Verified by:** review only — the suites run in a database in
  UTF-8; the step's test of the encoding is read in its code

### Requirement: regexp_match in batches
A call of `regexp_match(text, text)` whose pattern is not a column
SHALL be computed by Tessera's expressions a batch at a time, under a
deterministic collation, and SHALL give for every row whose string is
valid UTF-8 with no zero byte the core's result: `NULL` where the
string holds no match; else a one-dimensional array of `text` whose
lower bound is 1, holding the piece of each group of the match in the
order of the groups, or the match alone for a pattern without groups,
an empty string for an empty piece, and `NULL` for a group that takes
no part in the match. The rows the core's function computes, the
errors raised and where, and a collation that is not deterministic
SHALL be as the requirement "regexp_replace in batches" states, with
no replacement.

#### Scenario: Arrays of groups
- **WHEN** queries compute `regexp_match` of a `text` column, read in
  the bytes form and as `Datum` values, holding URLs, multibyte UTF-8,
  `NULL` rows and empty strings, over several batches, with patterns of
  one, two and ten groups, without groups, that match empty, and that
  match no string, in an output column, in a grouping's key and in a
  filter by `IS NULL`
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Arrays of groups`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Arrays of groups`

#### Scenario: Matches with patterns refused or that change
- **WHEN** a query computes `regexp_match` with a pattern the crate
  does not take whose group may take no part, `(a)|b`, over `a` and
  `b`, and a prepared query with 40 patterns given by a parameter in
  turns
- **THEN** their results are those of the core, `{NULL}` for `b`
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Matches with patterns
  refused or that change`

#### Scenario: The core's errors of a match
- **WHEN** a query computes `regexp_match` with an invalid pattern,
  once over rows and once over a table with no row; under a collation
  that is not deterministic; and with no collation
- **THEN** the first raises the core's error and SQLSTATE, the second
  raises none, and the others the core's errors
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors of a match`

#### Scenario: A match in a server not in UTF-8
- **WHEN** a database whose encoding is not UTF-8 computes
  `regexp_match` of a column
- **THEN** its results are those of the core's function
- **Verified by:** review only — the suites run in a database in
  UTF-8; the step's test of the encoding is read in its code

### Requirement: A piece of a match as text
The subscript of `regexp_match(text, text)` by a constant `int4` that
is not `NULL`, `(regexp_match(s, p))[n]`, and `substring(text, text)`,
written `substring(s FROM p)`, whose pattern is not a column, SHALL be
computed by Tessera's expressions a batch at a time as values of
`text`, under a deterministic collation, with no array made, and SHALL
give for every row whose string is valid UTF-8 with no zero byte the
core's result. The subscript SHALL give the piece `n` of
`regexp_match`'s array: `NULL` without a match, for an `n` outside the
array's bounds, 1 to its pieces, and for a group that takes no part in
the match. `substring` SHALL give the piece of group 1, or the match
for a pattern without groups, and `NULL` without a match or where
group 1 takes no part. A slice, a subscript that is not a constant or
is `NULL`, and a subscript of an array stored or made otherwise SHALL
be left to the core. `substring(text SIMILAR text ESCAPE text)`, which
the planner makes into `substring(text, text)` of the translated
pattern, SHALL be computed so where it does. The rows the core's
function computes, the errors raised and where, and a collation that is
not deterministic SHALL be as the requirement "regexp_replace in
batches" states, with no replacement.

#### Scenario: Pieces by a subscript and by substring
- **WHEN** queries compute `(regexp_match(col, p))[n]` for `n` from 0
  to one past the pattern's pieces and -1, and `substring(col FROM p)`,
  of a `text` column read in the bytes form and as `Datum` values,
  holding URLs, multibyte UTF-8, `NULL` rows and empty strings, over
  several batches, with patterns of one and three groups, without
  groups, that match empty and that match no string, in an output
  column, in a grouping's key and in a filter by `=`
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Pieces by a subscript
  and by substring`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Pieces by a
  subscript and by substring`

#### Scenario: Subscripts left to the core
- **WHEN** queries compute `regexp_match`'s array with a slice `[1:2]`,
  two subscripts `[1][1]`, a subscript taken from a column, a subscript
  given by a parameter of a generic plan and a `NULL` subscript; a
  subscript of `string_to_array`'s array, which no batch function
  makes; and `substring` with a pattern the crate does not take whose
  group 1 may take no part, `(a)?b`
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Subscripts left to the
  core`

#### Scenario: substring by SIMILAR
- **WHEN** queries compute `substring(col SIMILAR p ESCAPE '#')` with a
  pattern without the escape before a double quote, and with two
  escapes before double quotes
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/substring by SIMILAR`

### Requirement: A subscript computed by a batch function
A batch function described with the flag `TESS_FUNCTION_SUBSCRIPT`,
`0x40`, of `tessera/function.h`, a value whose result is an array of
one dimension and that takes at most two arguments of its own, SHALL
also compute `(f(args))[n]` when its call holds the subscript `n` as one
more scalar argument, of `int4`; it tells the two forms by the call's
count of arguments. With the subscript it SHALL write, as a value of the
array's element type, the element the core's subscript gives, `NULL`
outside the array's bounds. Tessera's expressions SHALL compute so a
subscript of a call of such a function whose one subscript is a
constant `int4` that is not `NULL`, and SHALL leave to the core a
slice, more than one subscript, a subscript that is not a constant or
is `NULL`, and an assignment to an element.

#### Scenario: A subscript and substring in batches
- **WHEN** the coverage suite lists the level of the conditions
  `(regexp_match(t, p))[1] = c` and `substring(t FROM p) = c`, of
  `(regexp_match(t, p))[1:1] = a` and of
  `(string_to_array(t, d))[2] = c`
- **THEN** the first two are computed in batches, and the slice and the
  subscript of `string_to_array`'s array by the core's interpreter a
  row
- **Verified by:**
  `test/sql/coverage.sql::-- spec: regexp-functions/A subscript and
  substring in batches`

#### Scenario: The step of a subscript
- **WHEN** the kernels' test module calls `regexp_match`'s step with a
  subscript of 1, of the pattern's pieces, of 0 and of one past them,
  over its column of 200 rows built in C
- **THEN** each row gets the core's element, and the crate computes
  the rows after the setting's
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_match()`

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
- **WHEN** a query computes `regexp_replace`, `regexp_match`, a
  subscript of it and `substring` by a pattern, and filters by `~`,
  over several batches with the setting at 1 and at its default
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
place: the first over a value of `tess_regex_compile_filter`, the
second over a value of `tess_regex_compile` whose replacement is empty.
`tess_text_regexp_filter` SHALL narrow that word of the mask to the
rows whose string holds a match, or, negated, holds none; a row with
`NULL` SHALL leave it, and a row whose value is compressed or external
SHALL leave it and be set in `rest`.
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
