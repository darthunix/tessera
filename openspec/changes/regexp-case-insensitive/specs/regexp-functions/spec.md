## ADDED Requirements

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
refused where it needs a character the table does not hold; with no bit
set, they SHALL compile as they compile with regard to case, and read no
description. A word with any other bit set SHALL fail the call with a
status. With the bit set, a description missing, a `struct_size` below
`TESS_REGEX_COLLATION_MIN_SIZE`, 24, a count past
`TESS_REGEX_CASES_MAX`, 4 128, a table missing for a count above 0, and
a table whose characters do not ascend strictly or that holds a value
that is not a character of Unicode SHALL fail the call with a status;
the count SHALL be checked before any row is read, so no call reads more
than `TESS_REGEX_CASES_MAX` rows. A call that fails SHALL leave nothing
allocated. Everything else of the two entry points SHALL be as the
requirements "The entry points of regular expressions" and "The entry
points of a filter and of a match" state.

```
TessRegexCollation, 64-bit pointers; fields after these may come in
later versions, and a caller's struct_size says which it fills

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
  `flags` other than `TESS_REGEX_CASE_INSENSITIVE`; with the bit and no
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

## MODIFIED Requirements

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
