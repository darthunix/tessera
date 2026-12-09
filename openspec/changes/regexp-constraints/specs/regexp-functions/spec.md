## ADDED Requirements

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
