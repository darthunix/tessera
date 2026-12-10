# regexp-functions Specification

## Purpose
Functions of regular expressions computed by Tessera a batch of rows
at a time, with the crate `pg-regex`, giving the core's results and
raising the core's errors: `regexp_replace(text, text, text)`, and its
forms with flags of the letters `g`, `i` and `c`, with a start, and
with a start and the number of the match to replace,
`regexp_replace(text, text, text, text)`,
`regexp_replace(text, text, text, int4)`,
`regexp_replace(text, text, text, int4, int4)` and
`regexp_replace(text, text, text, int4, int4, text)`; the filters `~`
and `!~` of `text` and `char(n)`, `regexp_like(text, text)` and
`SIMILAR TO`; `regexp_match(text, text)` and its subscript by a
constant; `substring(text, text)`, a piece of a match; and the forms
with flags of `regexp_like` and `regexp_match`, and matching without
regard to case under every deterministic collation: `~*` and `!~*` of
`text` and `char(n)`, and the flag `i` of `regexp_like`,
`regexp_match` and `regexp_replace`. Each of them takes patterns with
**classes** of characters under every deterministic collation: the
class escapes `\d`, `\s` and `\w`, their negations `\D`, `\S` and
`\W`, alone and inside a bracket expression, and the named classes of
a bracket expression, as `[[:alpha:]]`, whose characters Tessera
builds by the core's own test of one character under the call's
collation and gives to the crate. Each of them takes patterns with
**constraints** under every deterministic collation, which match no
character but look at a place between two: `^` and `$` anywhere in a
pattern, `\A` and `\Z`, and the bounds of a word, `\y`, `\Y`, `\m`,
`\M`, `[[:<:]]` and `[[:>:]]`. Where the collation's class `alnum` may
hold characters past ASCII, the crate gives up a string with a
character past ASCII that its search would walk, and the core's
function computes that row. A **pattern** is the regular
expression a call's second argument holds, and the **replacement** the
third argument of `regexp_replace`. A **filter** keeps the rows whose
string holds a match of its pattern, or, for `!~` and `!~*`, holds
none. The requirements go from the functions' results and errors to a
subscript computed by a batch function, the setting of the rows
computed before a pattern is compiled, the kernels' entry points, the
forms of `regexp_replace` with flags, a start and a count, the setting
that bounds the work of a call of the crate, the forms of
`regexp_like` and `regexp_match` with flags, matching without regard
to case, the entry points' word of flags and table of cases, the
classes of characters in batches, the entry points' table of classes,
the check of the stack before a pattern is compiled, and the
constraints in batches;
[design.md](design.md) explains the whole and the reasons.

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
one dimension and that takes at most five arguments of its own, one
fewer than the calls the compiler of expressions takes, SHALL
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

#### Scenario: A subscript of a function of three arguments
- **WHEN** the coverage suite lists the level of the condition
  `(regexp_match(t, p, 'i'))[1] = c`
- **THEN** it is computed in batches
- **Verified by:**
  `test/sql/coverage.sql::-- spec: regexp-functions/A subscript of a
  function of three arguments`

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
same budget, and in another the rows whose string the crate gives up,
which it does not answer and whose results it does not count. The rows
given up SHALL all lie before the first row not finished, the rows from
it on all being rows not finished. `tess_text_regexp_write` SHALL write
the results of the rows that find answered, which the caller gives as
its rows, each from its own row's answer, whatever rows given up lie
among them, given a budget as the find's and the length found, which the
buffer must hold, one after another into the buffer, and the end of each
at the row's place in the word, each piece checked against the buffer as
it copies it. `tess_text_regexp_find_from` SHALL do as
`tess_text_regexp_find` for the matches searched from a start, a count
of the characters before it, and of them for the match a count names, or
for every match for a count of 0, and SHALL also set in that mask of
rows given up the rows whose string passed its own budget.
`tess_text_regexp_write_from` SHALL write the results of the rows that
find answered, given as its rows, as `tess_text_regexp_write` writes the
find's, given the same start, count and budget, a scratch area as the
find's, and the length found, which the buffer must hold. It SHALL check
each piece against the buffer as it copies it and never write past the
buffer: given arguments other than the find's, it SHALL fail with a
status where its results do not fit, the buffer's bytes then undefined.
Finding and writing that succeed SHALL take no memory. None of the six
SHALL raise ERROR or call PostgreSQL.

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
  strings and one of 64 `x`, then writes the rows it answered; finds
  and writes a word of Q29's addresses, also from a start, with a
  budget that ends inside its third string, then again from that row;
  and compiles `\y(ph)oto\y` and `<\1>` by classes whose `alnum` holds
  `é`, and finds and writes a word of rows `é photo`, `photo x`, `x y`,
  `é photo é`, `an photo`, `фото`, `NULL` and a compressed value, from
  the first character and from the second for counts of 0, 1 and 2,
  with no bound of the budget, with one that ends in the sizing of
  `an photo` and with one that ends in the sizing of `x y`
- **THEN** the row of 64 `x` is set in the mask of rows given up and
  gets no result, and every other row gets the crate's result; with the
  small budget, the rows from the third on are set in the mask of rows
  not finished, the first two get the crate's result from the first pair
  of calls, and the rest from the second; over the word of `photo`,
  `é photo` and `é photo é` are set in the mask of rows given up and
  get no result, `фото` is given up or gets its string unchanged, and
  every other row in place gets the crate's result from its own answer;
  with the budget that ends in the sizing of `an photo`, the rows from
  it on are not finished; with the one that ends in the sizing of `x y`,
  the rows from it on, `é photo é` among them, are set in the mask of
  rows not finished and none of them in the mask of rows given up; and
  no call but compiling allocates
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
compressed or external value, and in another the rows whose string the
crate gives up, which it does not answer. `tess_text_regexp_filter`
SHALL narrow that word of the mask to the rows whose string holds a
match, or, negated, holds none; a row with `NULL` SHALL leave it, and a
row whose value is compressed or external SHALL leave it and be set in
`rest`, a row not finished or given up leave it too.
`tess_text_regexp_match` SHALL give the rows of the word whose string
holds a match, and the number of pieces of the pattern, `p`: its groups,
or 1 for a pattern without groups. It SHALL write the bounds of the
pieces of each such row into an array the caller gives of at least `128
* p` slots of `Size`, laid out as below, leave the slots of the other
rows as they were, and leave a compressed or external value in `rest`. A
call given a scratch area or an array of bounds too short SHALL fail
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

#### Scenario: A filter and a match with rows given up
- **WHEN** a test compiles `\y(ph)oto\y`, for a filter and with an
  empty replacement, by classes whose `alnum` holds `é`, and by an
  `alnum` given over ASCII alone, and filters, also negated, and
  matches the word of `photo` of the scenario "Strings given up and not
  finished"
- **THEN** the rows `é photo` and `é photo é` are set in the mask of
  rows given up, are neither kept by the filter, negated or not, nor
  among the rows that match, and have no bounds written; `фото` is
  given up or gets no match; every other row gets the crate's answer
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_calls_within_a_budget`

#### Scenario: A filter and a match past the budget
- **WHEN** a test filters, also negated, and matches a word of Q29's
  addresses with a budget that ends inside its third string
- **THEN** the rows from the third on are set in the mask of rows not
  finished, and are neither kept by the filter nor among the rows that
  match; the first two get the crate's answer
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::regexp_calls_within_a_budget`

### Requirement: regexp_replace with flags, a start and a count
Calls of `regexp_replace(text, text, text, text)`, of
`regexp_replace(text, text, text, int4)`, of `regexp_replace(text, text,
text, int4, int4)`, and of `regexp_replace(text, text, text, int4, int4,
text)`, whose pattern, replacement, flags, start and count are not
columns, and whose flags are empty or made of the letters `g`, `i` and
`c` alone, in any order and number, as the core reads them, SHALL be
computed by Tessera's expressions a batch at a time, under a
deterministic collation, and SHALL give for every row whose string is
valid UTF-8 with no zero byte the core's result: the matches searched
from the start, a count of characters from 1, each next one from the end
of the one before or one character past an empty one, and of them the
one the count names replaced, or every one for a count of 0 and for the
flag `g` without a count. The last of `i` and `c` decides whether case
matters: a last `i` reads the pattern without regard to case
(requirement "Matching without regard to case"). Flags with any other
letter, such as `x` or `n`, flags that begin with a digit, a start below
1 and a count below 0 SHALL leave every row of the call to the core's
function, which raises the core's errors and SQLSTATE at the first row
the core would evaluate, and none where no row is. A string whose
matches or whose replaced matches pass their own budget of work in the
crate `pg-regex`, or a whole budget of a call alone (requirement "The
work of a call of the crate"), SHALL be computed by the core's function.
A flag, a start or a count that is a column SHALL leave the expression
to the core. The other rows the core's function computes, the errors
raised and where, and a collation that is not deterministic SHALL be as
the requirement "regexp_replace in batches" states.

#### Scenario: Every match replaced
- **WHEN** queries compute `regexp_replace` with the flags `g`, `gc`
  and `cg`, and with a start of 1 and a count of 0, without flags and
  with `c`, of a `text` column, read in the bytes form and as `Datum`
  values, holding URLs, short strings of digits among letters,
  multibyte UTF-8, `NULL` rows and empty strings, over several
  batches, with patterns of the crate's forms that match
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
- **WHEN** queries compute `regexp_replace` with the flags `x`, `gx`
  and `in`; with a flag, a start and a count taken from a column; and a
  prepared query whose flags, given by a parameter of a generic plan,
  are `g` at one execution, `i` at the next and `n` at the third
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

### Requirement: regexp_like and regexp_match with flags
Calls of `regexp_like(text, text, text)` and of
`regexp_match(text, text, text)`, and the subscript of the latter by a
constant, whose pattern and flags are not columns, SHALL be computed by
Tessera's expressions a batch at a time where their flags are empty or
made of the letters `c` and `i` alone, in any order and number, as the
core reads them: the last of `i` and `c` decides whether case matters,
and flags without `i`, or whose last such letter is `c`, give the
results of the call without flags (requirements "Filters by a pattern
in batches", "regexp_match in batches" and "A piece of a match as
text"); flags whose last such letter is `i` are read without regard to
case (requirement "Matching without regard to case"). Flags with any
other letter, `g` among them, SHALL leave every row of the call to the
core's function, which raises the core's errors and SQLSTATE at the
first row the core would evaluate, and none where no row is. Flags that
are a column SHALL leave the expression to the core. The other rows the
core's function computes, the errors raised and where, and a collation
that is not deterministic SHALL be as the requirement "regexp_replace in
batches" states, with no replacement.

#### Scenario: Flags that keep case
- **WHEN** queries filter by `regexp_like` with the flags `''`, `c` and
  `ic`, and compute `regexp_match` and its subscript with `''` and `c`,
  of a `text` column, read in the bytes form and as `Datum` values,
  holding URLs, multibyte UTF-8, `NULL` rows and empty strings, over
  several batches
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Flags that keep case`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Flags that keep
  case`

#### Scenario: The core's errors of flags
- **WHEN** a query filters by `regexp_like` with the flag `g`, and
  computes `regexp_match` with the flags `g` and `z`, each once over
  rows and once over a table with no row
- **THEN** each first raises the core's error and SQLSTATE, and each
  second raises none
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors of
  flags`

#### Scenario: Flags left to the core
- **WHEN** queries compute `regexp_like` and `regexp_match` with the
  flags `x`, `n` and `in`, and with flags taken from a column; and a
  prepared query whose flags, given by a parameter of a generic plan,
  are `c` at one execution, `i` at the next and `n` at the third
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Flags left to the core`

### Requirement: Matching without regard to case
`~*` and `!~*` of `text` and of `char(n)` whose pattern is not a
column, and the calls whose flags are read without regard to case, of
`regexp_like`, of `regexp_match` and its subscript (requirement
"regexp_like and regexp_match with flags") and of `regexp_replace`
(requirement "regexp_replace with flags, a start and a count"), SHALL
be computed by Tessera's expressions a batch at a time, under every
deterministic collation, and SHALL give for every row whose string is
valid UTF-8 with no zero byte the core's result for the call, its flags
and its collation. The crate `pg-regex` SHALL compute the rows by the
lower and upper case of the pattern's characters under the call's
collation, which Tessera takes from the core's mapping of one
character, but on PostgreSQL 18 under a collation of ICU, and where the
mapping gives a case that is not a character of Unicode, whose rows the
core's function SHALL compute, a row at a time. The other rows the
core's function computes, the errors raised and where, and a collation
that is not deterministic SHALL be as the requirement "regexp_replace
in batches" states. `~*` and `!~*` of `name` SHALL be left to the core.

#### Scenario: Filters without regard to case
- **WHEN** queries over a `text` column, read in the bytes form and as
  `Datum` values, holding URLs in both cases, multibyte UTF-8 with `é`,
  `É`, `ı`, `İ`, `ſ`, the Kelvin sign, `ǅ`, `σ`, `ς` and `Σ`, `NULL`
  rows and empty strings, over several batches, filter by `~*`, `!~*`
  and `regexp_like` with the flags `i` and `ci`, under the collations
  `"C"`, `"POSIX"`, `ucs_basic`, `pg_c_utf8` and `"und-x-icu"`, with
  patterns of letters of both cases and of those letters, ranges,
  single members and bracket expressions with `^`, and a quantified
  group that captures; and by `~*` and `!~*` of a `char(n)` column
- **THEN** they keep the rows the core keeps
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Filters without regard
  to case`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Filters without
  regard to case`

#### Scenario: Matches and replacements without regard to case
- **WHEN** queries compute, under the collations `"C"` and
  `pg_c_utf8`, `regexp_match` and its subscript with the flag `i`, and
  `regexp_replace` with the flags `i`, `gi`, `ig` and `ic`, and with a
  start, a count and `i`, of a column read in the bytes form and as
  `Datum` values, with patterns of letters of both cases and beyond
  ASCII, groups, and references to them in the replacement
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Matches and
  replacements without regard to case`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Matches and
  replacements without regard to case`

#### Scenario: Collations of libc and the default
- **WHEN** queries filter by `~*`, and compute `regexp_match` and
  `regexp_replace` with the flag `i`, under the database's default
  collation, a collation of libc for a language and a Turkish one, which
  the suite makes where the machine has them, with patterns holding `i`,
  `I`, `é` and a letter of title case
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Collations of libc and
  the default`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Collations of
  libc and the default`

#### Scenario: A Turkish default and a Turkish collation
- **WHEN** a database whose locale is libc's `tr_TR.UTF-8` filters by
  `~*` with the patterns `i` and `I` over `i`, `I`, `ı` and `İ`, Tessera
  on and off, under its default collation and under an explicit Turkish
  collation, and the kernels' test module checks there the cases
  Tessera gives the crate under both
- **THEN** the results are those of the core, and every case equals
  the core's under both; with glibc's data, as in CI, `i` pairs with
  `I` under the default collation and with `İ` under the explicit one
- **Verified by:**
  `test/sql/kernels_module.sql::-- spec: regexp-functions/A Turkish
  default and a Turkish collation`

#### Scenario: The rows the crate computes under a collation
- **WHEN** the kernels' test module calls the step of each function
  without regard to case over its column of 200 rows built in C, with a
  pattern of ASCII characters alone and with one holding `é` and `ſ`,
  under `"C"`, `pg_c_utf8`, `"und-x-icu"` and a collation of libc for a
  language that the suite makes
- **THEN** every row equals the core's; the crate computes the rows of
  both patterns under each collation, but on PostgreSQL 18 under
  `"und-x-icu"`, whose rows the core's function computes
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_case()`

### Requirement: Compiling without regard to case
The entry points `tess_regex_compile` and `tess_regex_compile_filter` of
`tessera/text.h` SHALL take a word of flags, `flags`, and a pointer to a
description of the collation's facts, `TessRegexCollation`, laid out as
below with its table of cases. With the bit
`TESS_REGEX_CASE_INSENSITIVE`, `0x1`, of `flags` set, they SHALL compile
the pattern as `pg-regex` compiles it without regard to case by the
table's cases, read only while it compiles, and report the pattern
refused where it needs a character the table does not hold; with the
bit clear, they SHALL compile as they compile with regard to case, and
read no table of cases; with no bit set, they SHALL read no
description. A word with a bit set that neither this requirement nor
the requirement "Compiling with the classes of a collation" defines
SHALL fail the call with a status. With the bit set, a description
missing, a `struct_size` below `TESS_REGEX_COLLATION_MIN_SIZE`, 24, a
count past
`TESS_REGEX_CASES_MAX`, 4 128, a table missing for a count above 0, and
a table whose characters do not ascend strictly or that holds a value
that is not a character of Unicode SHALL fail the call with a status;
the count SHALL be checked before any row is read, so no call reads more
than `TESS_REGEX_CASES_MAX` rows. A call that fails SHALL leave nothing
allocated. Everything else of the two entry points SHALL be as the
requirements "The entry points of regular expressions" and "The entry
points of a filter and of a match" state.

```
TessRegexCollation, 64-bit pointers; the fields after these the
requirement "Compiling with the classes of a collation" draws, and a
caller's struct_size says which it fills

offset  size  field        holds
0       8     struct_size  the bytes the caller fills, at least 24
8       8     cases        the table of cases, aligned to 4 bytes;
                           NULL only for ncases of 0
16      8     ncases       the rows of the table, 0 to 4 128

the table of cases: ncases rows of three uint32, 12 bytes a row;
k a row, 0 to ncases - 1

offset      size  holds
12 * k         4  a character, a Unicode scalar value; strictly
                  ascending in k
12 * k + 4     4  its lower case under the collation
12 * k + 8     4  its upper case under the collation
```

#### Scenario: A word without regard to case
- **WHEN** a test compiles with the flag set, by a table of the cases
  of `C` and by one that pairs `é` with `É` and `i` with `İ`, Q29's
  pattern written in capitals with `\1`, and for a filter
  `^HTTPS?://(WWW\.)?[A-Z]+`, `É` and `i`, and finds and writes,
  filters, also negated, and matches the second word of a mask of
  strings of both cases in the bytes form and as `Datum` values, some
  not selected, some `NULL` and one compressed
- **THEN** each selected string that is not `NULL` gets the crate's
  answer by the table's cases, the compressed one is in `rest`, and no
  call but compiling allocates
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_without_regard_to_case`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_and_written_without_memory`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_filtered_and_matched_without_memory`

#### Scenario: A flag or a table refused
- **WHEN** a test compiles a pattern, also for a filter, with a bit of
  `flags` that no requirement defines; with the bit and no
  description, a description too short, a count of 4 129 rows over a
  table of 4 128, a count of one with no table, a table out of order and
  one that holds a surrogate; and with the bit and a table that lacks a
  character of the pattern
- **THEN** each of the first fails with a status, the last is reported
  refused, and nothing stays allocated
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_flag_or_a_table_refused`

#### Scenario: No flag
- **WHEN** the tests of the entry points compile with no bit of
  `flags` set
- **THEN** each call gives the answers its own requirement states
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_of_regexp_replace_found_and_written`;
  `crates/tessera-capi/tests/text.rs::a_word_filtered_and_matched`

### Requirement: Classes of characters in batches
The calls this capability computes in batches, the filters,
`regexp_match` and its subscript, `substring` and `regexp_replace` with
and without flags, a start and a count, whose pattern is not a column
and holds a class escape, `\d`, `\s`, `\w`, `\D`, `\S` or `\W`, or a
named class of a bracket expression, `[:name:]`, SHALL be computed by
Tessera's expressions a batch at a time under every deterministic
collation, and SHALL give for every row whose string is valid UTF-8
with no zero byte the core's result for the call, its flags and its
collation, each class holding the characters the core's class holds
under that collation. The core's function SHALL compute, a row at a
time, every row of a pattern that names a class whose characters
depend on the collation, all but `ascii`, `blank`, `cntrl` and
`xdigit`, on PostgreSQL 18 under a collation of ICU; of a pattern that
names such a class whose characters make more than 4 096 ranges of
consecutive characters under the call's collation; and of a pattern the
crate `pg-regex` refuses, such as one past the bounds of its
automata. The other rows the core's function computes, the errors
raised and where, and a collation that is not deterministic SHALL be as
the requirement "regexp_replace in batches" states.

#### Scenario: Filters, matches and replacements with classes
- **WHEN** queries over a `text` column, read in the bytes form and as
  `Datum` values, holding URLs, words between runs of white space,
  digits, signs, `NULL` rows, empty strings and characters that the
  classes and the providers tell apart, past `U+07FF` and of four bytes
  among them, over several batches, filter by `~`, `!~` and
  `regexp_like`, and compute `regexp_match` and its subscript,
  `substring` and `regexp_replace` without flags and with `g`, a start
  and a count, by patterns of each class escape and its negation, of
  named classes, of bracket expressions of classes and characters, also
  with `^`, and with groups, under the collations `"C"`, `"POSIX"`,
  `ucs_basic`, `pg_c_utf8`, `pg_unicode_fast` and `"und-x-icu"`
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Filters, matches and
  replacements with classes`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Filters, matches
  and replacements with classes`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_classes(:'kernels_module')`

#### Scenario: Classes without regard to case
- **WHEN** queries filter by `~*`, `!~*` and `regexp_like` with `i`,
  and compute `regexp_match` and `regexp_replace` with `i` and `gi`, by
  `[[:upper:]]`, `[[:lower:]]`, `[^[:upper:]]`, `[[:upper:]x]` and
  `\w` beside letters, under `"C"`, `pg_c_utf8` and `"und-x-icu"`, over
  letters of both cases and a letter of title case
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Classes without regard
  to case`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Classes without
  regard to case`

#### Scenario: Classes under the default and libc
- **WHEN** queries filter by `~` and compute `regexp_replace` with `g`
  by `\s+`, `\w+` and `[[:punct:]]`, under the database's default
  collation and a collation of libc for a language that the suite makes
  where the machine has one
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Classes under the
  default and libc`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Classes under the
  default and libc`

#### Scenario: The rows the crate computes with classes
- **WHEN** the kernels' test module calls, over its column of 200 rows
  built in C, by `\d+`, by `\s+`, by
  `^[^[:alpha:]]*([[:upper:]][[:lower:]]+)` and by `\w+`, the step of
  each function under `"C"` and `pg_c_utf8`, and the step of each
  filter under `pg_unicode_fast`, `"und-x-icu"` and a collation of libc
  for a language that the suite makes
- **THEN** every row equals the core's; the crate computes the rows of
  the four under `"C"`, `pg_c_utf8`, `pg_unicode_fast` and
  `"und-x-icu"`, but on PostgreSQL 18 under `"und-x-icu"`, where the
  core's function computes them; under the collation of libc, whose
  classes differ between C libraries, the crate or the core computes
  each pattern's rows as the crate's bounds decide
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_classes(:'kernels_module')`

#### Scenario: Each class holds the core's characters
- **WHEN** the kernels' test module takes the characters of each of the
  nine classes that the crate reads under `"C"`, `pg_c_utf8`,
  `pg_unicode_fast`, `"und-x-icu"` and a collation of libc for a
  language, and the core's whole class under the same collation, the
  characters one call of the core's `regexp_replace` keeps of a string
  of every scalar value but U+0000 and the surrogates; and the classes
  of `"C"` built with a most of two ranges a class in place of 4 096
- **THEN** the two hold the same characters, on PostgreSQL 19 and later
  and on 18, and on 18 under `"und-x-icu"` the crate reads no class;
  with the most of two, `alnum` and `punct`, of more ranges, are not
  given and have no row, and the other classes, `alpha` among them, are
  as without it
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_classes(:'kernels_module')`

### Requirement: Compiling with the classes of a collation
The entry points `tess_regex_compile` and `tess_regex_compile_filter` of
`tessera/text.h` SHALL take a second bit of their word of flags,
`TESS_REGEX_CLASSES`, `0x2`. With it set, they SHALL read the fields of
the description `TessRegexCollation` after its table of cases, laid out
as below with their table of classes, and compile the pattern as
`pg-regex` compiles it by the characters of the classes the table gives,
read only while it compiles, and report the pattern refused where it
reads a class the word `given` does not hold, `alpha` for `upper` and
`lower` without regard to case; with it clear, they SHALL read none of
those fields, and report refused a pattern that names a class whose
characters depend on the collation. With the bit set, a description
missing, a `struct_size` below `TESS_REGEX_COLLATION_CLASSES_SIZE`, 44,
a bit of `given` past the nine classes, a count past
`TESS_REGEX_CLASS_ROWS_MAX`, 36 864, a table missing for a count above
0, a row of a class `given` does not hold, a row whose first character
is after its last or that holds a value that is not a character of
Unicode, and rows that do not ascend by their class and then by their
first character, or whose ranges of one class overlap, SHALL fail the
call with a status; the count SHALL be checked before any row is read,
so no call reads more than `TESS_REGEX_CLASS_ROWS_MAX` rows. The bit
SHALL combine with `TESS_REGEX_CASE_INSENSITIVE`. A third bit,
`TESS_REGEX_CLASSES_ASCII`, `0x4`, set beside `TESS_REGEX_CLASSES`,
SHALL say that the table gives the class `alnum` over U+0000 to U+007F
alone: the pattern SHALL then be compiled with `alnum` known over ASCII
alone, as `pg-regex` reads such a class for the bounds of a word, and
reported refused where it reads `alnum` past ASCII. The third bit
without `TESS_REGEX_CLASSES`, without `alnum` in `given`, or with a row
of `alnum` past U+007F SHALL fail the call with a status; the
description SHALL gain no field for it. A call that fails SHALL leave
nothing allocated. Everything else of the two entry points SHALL be as
the requirements "The entry points of regular expressions", "The entry
points of a filter and of a match" and "Compiling without regard to
case" state.

```
TessRegexCollation, 64-bit pointers: the fields after ncases, which
the requirement "Compiling without regard to case" draws up to there

offset  size  field     holds
24      8     classes   the table of classes, aligned to 4 bytes;
                        NULL only for nclasses of 0
32      8     nclasses  the rows of the table, 0 to 36 864
40      4     given     the classes whose characters the table gives:
                        the bit 1 << c for the class c
44      4     (padding)

the classes c, TESS_REGEX_CLASS_ALNUM to TESS_REGEX_CLASS_UPPER:
0 alnum, 1 alpha, 2 digit, 3 graph, 4 lower, 5 print, 6 punct,
7 space, 8 upper

the table of classes: nclasses rows of three uint32, 12 bytes a row;
k a row, 0 to nclasses - 1

offset      size  holds
12 * k         4  a class c, whose bit given holds
12 * k + 4     4  the first character of a range of the class, a
                  Unicode scalar value
12 * k + 8     4  the last character of that range, a Unicode scalar
                  value, not before the first

the rows ascend by the class, then by the first character; a range
begins after the last character of the range before it in its class;
a class given with no row holds no character
```

#### Scenario: A word with classes
- **WHEN** a test compiles with the bit, by a description allocated to
  44 bytes and by one of its whole size, by the classes of `C` and by
  classes that hold `é`, `٣` and `U+00A0`, `\d+`, `[\w.-]+` and
  `^(\w+)://([^/]+)/` with `\2` and with an empty replacement, and for a
  filter `\s` and, with `TESS_REGEX_CASE_INSENSITIVE` too,
  `[[:upper:]]`, and finds and writes, filters, also negated, and
  matches the second word of a mask of strings in the bytes form and as
  `Datum` values, some not selected, some `NULL` and one compressed
- **THEN** each selected string that is not `NULL` gets the crate's
  answer by the classes given, the compressed one is in `rest`, and no
  call but compiling allocates
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::a_word_with_classes`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_and_written_without_memory`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_filtered_and_matched_without_memory`

#### Scenario: Classes refused
- **WHEN** a test compiles a pattern, also for a filter, with the bit
  and no description, a description of the size before the classes, a
  bit of `given` past the nine classes, a count of 36 865 rows over a
  table of 36 864, a count of one with no table, a table not aligned to
  4 bytes, a row of the class 9, 32 or `UINT32_MAX`, a row of a class
  `given` does not hold, a row whose first character is after its last,
  one that holds a surrogate, rows out of order and two ranges of a
  class that overlap; with `TESS_REGEX_CLASSES_ASCII`, no `alnum` in
  `given` and a row of `alnum` past U+007F, and that bit without
  `TESS_REGEX_CLASSES`; and with the bit and a table that does not give
  a class the pattern names, and `\w+` with both bits
- **THEN** each of the first fails with a status, the last two are
  reported refused, and nothing stays allocated
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::classes_refused`

#### Scenario: Without the bit
- **WHEN** a test compiles `\d`, `[[:alpha:]]` and `[[:xdigit:]]`
  without the bit, with no description and with a description of the
  size before the classes and `TESS_REGEX_CASE_INSENSITIVE`
- **THEN** the first two are reported refused, the third is compiled,
  and no field after `ncases` is read
- **Verified by:**
  `crates/tessera-capi/tests/text.rs::without_the_bit`

### Requirement: The stack before compiling
Before the crate compiles a pattern, the step SHALL check the depth of
the stack as the core checks it, and, where the stack is past
`max_stack_depth`, SHALL raise the core's error, SQLSTATE `54001`, with
the pattern left uncompiled and the cache's counts unchanged, so that a
later call with room compiles it.

#### Scenario: A stack past max_stack_depth at compiling
- **WHEN** a filter's call that would compile a new entry is made while
  the stack looks deeper than `max_stack_depth`, its base put far above
  the current frame, and then again with the base restored
- **THEN** the first raises the core's error, `54001`, the entry left
  without a compiled value and the cache's counts as they were, and the
  second compiles it, its rows the crate's and equal to the core's
  function's
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_stack()`

### Requirement: Constraints in batches
The calls this capability computes in batches, the filters,
`regexp_match` and its subscript, `substring` and `regexp_replace` with
and without flags, a start and a count, whose pattern is not a column
and holds a constraint, `^` or `$` other than as its first or its last
character, `\A`, `\Z`, or a bound of a word, `\y`, `\Y`, `\m`, `\M`,
`[[:<:]]` or `[[:>:]]`, SHALL be computed by Tessera's expressions a
batch at a time under every deterministic collation, and SHALL give for
every row whose string is valid UTF-8 with no zero byte the core's
result for the call, its flags and its collation. The core's function
SHALL compute, a row at a time, the rows of a pattern with a bound of a
word that the crate gives up, as the requirement "The match and its
groups" of pg-regex states: under a collation not of the C character
type, whose class `alnum` may hold characters past ASCII, rows whose
string holds a character past ASCII and that the crate's search would
walk; every row of a pattern with a bound under a collation whose
`alnum` among the characters of ASCII is not the letters and the digits,
and on PostgreSQL 18 under a collation of ICU; and every row of a
pattern the crate `pg-regex` refuses. The other rows the core's function
computes, the errors raised and where, and a collation that is not
deterministic SHALL be as the requirement "regexp_replace in batches"
states.

#### Scenario: Filters, matches and replacements with anchors
- **WHEN** queries over a `text` column, read in the bytes form and as
  `Datum` values, holding URLs, words between spaces, strings with
  spaces and tabs at both ends, at one and inside alone, `NULL` rows,
  empty strings and characters beyond ASCII, over several batches,
  filter by `~`, `!~` and `regexp_like`, and compute `regexp_match` and
  its subscript, `substring` and `regexp_replace` without flags and with
  `g`, `i`, a start and a count, by `^\s+|\s+$`, `(^|/)[a-z]+`,
  `([0-9]+)(,|$)`, `^a|b`, `^$` and `\Ahttps?://([^/]+)\Z`, under the
  collations `"C"`, `"POSIX"`, `ucs_basic`, `pg_c_utf8` and
  `"und-x-icu"`
- **THEN** their results are those of the core, and
  `regexp_replace('  a  ', '^\s+|\s+$', '', 'g')` is `a`
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Filters, matches and
  replacements with anchors`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Filters, matches
  and replacements with anchors`

#### Scenario: Filters, matches and replacements with bounds of a word
- **WHEN** the same queries compute by `\yphoto\y`, `\m[a-z]+\M`,
  `[[:<:]]w`, `\Y`, `\y\w+\y` and `\yab` from a start of 2, under the
  same collations, over rows of ASCII and rows with characters past
  ASCII
- **THEN** their results are those of the core
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Filters, matches and
  replacements with bounds of a word`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Filters, matches
  and replacements with bounds of a word`

#### Scenario: Constraints under the default and libc
- **WHEN** queries filter by `~` and compute `regexp_replace` with `g`
  by `^\s+|\s+$` and a bound of a word, `\yphoto\y`, or `\y1[0-9]x` over
  a source's strings of digits and `x`, under the database's default
  collation and a collation of libc for a language that the suite makes
  where the machine has one
- **THEN** their results are those of the core, and under the collation
  of libc the crate computes rows of each query
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/Constraints under the
  default and libc`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/Constraints under
  the default and libc`

#### Scenario: The rows the crate computes with constraints
- **WHEN** the kernels' test module calls, over its column of 200 rows
  built in C, by `^\s+|\s+$`, `(^|/)[a-z]+`, `\y\w+\y`, `\y[a-z]+\y` and
  `\yphoto\y`, the step of each function under `"C"` and `pg_c_utf8`
- **THEN** every row equals the core's; the crate computes every row of
  the first two under both collations and of the last three under
  `"C"`; under `pg_c_utf8` it computes, of the last three, every row
  whose string is of ASCII alone, and each other row is computed by the
  crate, as no match, or given up and computed by the core's function,
  the test counting the rows given up
- **Verified by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_constraints()`

#### Scenario: The core's errors of a constraint
- **WHEN** a query computes `regexp_replace` and filters by `~` with
  `^*`, `\y+`, `a\z` and `[[:<:]a]` that a subquery gives, once over
  rows and once over a table with no row; and filters by `~` with `^*`
  as a constant over a table with no row, with Tessera on and off
- **THEN** the first raises the core's errors and SQLSTATE at the first
  row evaluated, the second raises none, and the constant pattern
  raises the core's error as the core's planner estimates the filter,
  on and off alike
- **Verified by:**
  `test/sql/types.sql::-- spec: regexp-functions/The core's errors of a
  constraint`;
  `test/sql/source_scan.sql::-- spec: regexp-functions/The core's errors
  of a constraint`
