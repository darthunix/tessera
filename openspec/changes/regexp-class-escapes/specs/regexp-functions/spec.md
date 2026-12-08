## ADDED Requirements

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
`pg-regex` compiles it by the characters of the classes the table
gives, read only while it compiles, and report the pattern refused where
it names a class the word `given` does not hold; with it clear, they
SHALL read none of those fields, and report refused a pattern that names
a class whose characters depend on the collation. With the bit set, a
description missing, a `struct_size` below
`TESS_REGEX_COLLATION_CLASSES_SIZE`, 44, a bit of `given` past the nine
classes, a count past `TESS_REGEX_CLASS_ROWS_MAX`, 36 864, a table
missing for a count above 0, a row of a class `given` does not hold, a
row whose first character is after its last or that holds a value that
is not a character of Unicode, and rows that do not ascend by their
class and then by their first character, or whose ranges of one class
overlap, SHALL fail the call with a status; the count SHALL be checked
before any row is read, so no call reads more than
`TESS_REGEX_CLASS_ROWS_MAX` rows. The bit SHALL combine with
`TESS_REGEX_CASE_INSENSITIVE`. A call that fails SHALL leave nothing
allocated. Everything else of the two entry points SHALL be as the
requirements "The entry points of regular expressions", "The entry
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
  class that overlap; and with the bit and a table that does not give a
  class the pattern names
- **THEN** each of the first fails with a status, the last is reported
  refused, and nothing stays allocated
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

## MODIFIED Requirements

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
