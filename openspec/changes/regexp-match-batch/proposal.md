## Why

A filter by a regular expression, `~`, `!~`, `regexp_like` or
`SIMILAR TO`, and the functions `regexp_match` and `substring` by a
pattern, are computed by the core's functions a row at a time in
Tessera's batch nodes: TessFilter computes such a condition through the
core's interpreter a row, as the coverage suite shows for
`t ~ '^name 1'` (`row` in `test/expected/coverage.out`). The core's
engine builds the states of its automata again at each row and first
turns each string into 4-byte characters. For `regexp_replace` that
cost some 8 600 cycles a row of ClickBench's `Referer`, and the family
`regexp` of `bench/pg` some 10 500 cycles a row for its query 29's case
at the base, against some 400 with the crate `pg-regex` (design of
regexp-functions, "What it gained"). A filter runs the same search of
the core without the replacement. Nothing counts a filter by `~` yet:
the family's first commit of this change gives the base.

The crate, its cache of compiled patterns and the core's function
inside the batch function are in place since the capability
regexp-functions. The crate already gives the first match of a string
and the pieces of its groups. It refuses a pattern with a quantified
group that captures, as the common `(www\.)?`, which a filter needs
without its groups, as the core compiles it. The change takes up the
roadmap's entry `regexp-match-batch`, which the maintainer placed after
`regexp-replace-batch` on 2026-12-02 and whose plan he approved the
same day. It is work on speed, so it comes with a measurement plan.

## What Changes

- The operators `~` and `!~` over `text` and `char(n)`, and
  `regexp_like(text, text)`, whose pattern is not a column, become
  batch predicates: Tessera's filters compute them a batch at a time by
  the crate, reading the string in the bytes form where the input
  offers it, and keep the rows the core keeps. `SIMILAR TO` and
  `NOT SIMILAR TO`, which the core computes as `~` and `!~` of the
  pattern it translates, come with them.
- `pg-regex` gains a second way to compile, `Regex::new_without_groups`,
  for a test of a match: its groups read as groups that do not capture,
  as the core compiles a filter, so that a quantified group that
  captures and `|` over a group that captures are taken. Its corpus
  gains the core's answers of `~` for such patterns, made by
  `pg-regex-check`, whose recognizer of the forms gains that reading.
  The crate's contract's forecast is corrected: this is the second
  departure over its boundary with Tessera, which the crate's task
  diagnoses first.
- `regexp_match(text, text)`, whose pattern is not a column, becomes a
  batch value: the crate finds the match and the bounds of its pieces,
  and the C side makes the core's array of `text` from them,
  `NULL` without a match.
- Its subscript by a constant, `(regexp_match(s, p))[n]`, and
  `substring(text, text)`, written `substring(s FROM p)`, become batch
  values of `text`: the piece, or `NULL`, with no array made.
  `substring(s SIMILAR p ESCAPE e)`, which the planner makes into
  `substring(text, text)`, comes with it where its translation is of
  the crate's forms. The C API of batch functions gains a flag,
  `TESS_FUNCTION_SUBSCRIPT`, by which the compiler of expressions
  computes the subscript of a flagged function's call.
- A filter uses the crate's call over a batch as it is,
  `Regex::find_batch`, and reads only whether each string matched. A
  call that answers only "matches" waits for a count that shows its
  worth: the measurement plan bounds what it could save, and the
  maintainer set the line at 5 per cent of a filter case's cycles.
- The cache of compiled patterns keys an entry by the use of the
  pattern too: a filter; a match, for `regexp_match`, its subscript and
  `substring`; or `regexp_replace` with its replacement. Each use
  compiles and counts its first rows apart, so that the core compiles
  every pattern first with the flags of that use and raises its errors.
  The bound of the cache's memory stays. The setting
  `tessera.regexp_compile_rows` keeps its name and its values; its rows
  are counted for each use of a pattern.
- Three entry points of `tessera-capi`: `tess_regex_compile_filter`, of
  the class `constant`, and `tess_text_regexp_filter` and
  `tess_text_regexp_match`, a word of 64 rows a call, of the class
  `batch`, all on the accepted bound of one value, as the entry points
  of `regexp_replace`.
- The core's function computes a row where the crate does not apply,
  as for `regexp_replace`, through a call frame of the step's own that
  reads a `NULL` result, in a scratch memory context reset after each
  row; every row the crate computes is checked against it in builds
  with assertions.
- `tessera-crosscheck` draws the new calls; the family `regexp` of
  `bench/pg` gains their cases; `pg-regex-check count` reads strings
  from a file, compiles them as a filter does, and splits the match's
  count between the strings that match and those that do not.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `regexp-functions`: filters by a pattern in batches; `regexp_match`
  in batches; a piece of a match as text; a subscript computed by a
  batch function; the entry points of a filter and of a match; the same
  results at any value of the setting for the new functions.
- `string-bytes`: `~`, `!~`, `regexp_like`, `regexp_match`, its
  subscript and `substring` by a pattern join the string functions over
  the bytes form.
- `pg-regex`: patterns compiled for a test of a match.

## Impact

- `crates/pg-regex`: `Regex::new_without_groups`, its parser's reading,
  its documentation, its model, tests and fuzz target, the corpus, and
  the snapshot of the public API; `openspec/specs/pg-regex/contract.md`:
  the forecast corrected and a new check of the rule "PostgreSQL's
  answer or a refusal"; `tools/pg-regex-check`: the recognizer's
  reading without groups, the world of tests, the count's new modes.
- `kernels/regexp.c`: the registration of seven functions, the cache's
  key with the use, the steps of a filter, of a match, of an array and
  of a piece, the rows of the core in a scratch context, the check of
  builds with assertions.
- `include/tessera/function.h`, `runtime/expr.c` and `docs/function.md`:
  the flag of a subscript and its compiling, a change of the C API of
  batch functions.
- `include/tessera/text.h` and `crates/tessera-capi/src/c/regex.rs`:
  the three entry points, with their Rust tests in
  `crates/tessera-capi/tests/text.rs` and
  `crates/tessera-capi/tests/regexp_alloc.rs`.
- `.github/entry-points.txt`: the three entry points and their classes;
  the sentence of the accepted bound A4 in the design of the open change
  `bounded-rust-calls`, or of the capability bounded-calls once it is
  closed, names the batch functions of regular expressions rather than
  `regexp_replace` alone.
- `openspec/specs/regexp-functions/contract.md`: new checks of its
  rules, as a check in CI may gain them: the test of allocations of a
  filter and a match under "No memory in a call over a batch", and the
  kernels' test module's functions of a filter and of a match under
  "The crate computes a taken pattern"; the forecast brought up to date
  at the close.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` gain
  the cases, `test/sql/parquet.sql` the functions among those of a
  Parquet column, `test/sql/kernels_module.sql` and
  `test/tessera_kernels_module_test.c` the steps of a filter and of a
  match, `test/sql/coverage.sql` a subscript, `substring` and a slice;
  `test/expected/coverage.out` shows `t ~ '^name 1'` in batches.
- `tools/tessera-crosscheck`, `bench/pg/regexp.sql` and
  `bench/pg/README.md`; the record of the count in `docs/benchmarks/` at
  the close.
- Documents: `docs/kernels.md`, `docs/limitations.md`,
  `docs/parquet.md`, `docs/nodes.md`.
- The roadmap: the entry `pg-regex-boundary` records the crate's second
  departure; a new entry, `regexp-functions-boundary`, records the
  subscript's departure from the forecast of regexp-functions.
- No format changes, and no setting is added or renamed.
