## Why

`regexp_replace` with the flag `g`, which replaces every match, and its
forms with a start and the number of the match to replace, are
computed by the core's interpreter a row at a time, also inside
Tessera's batch nodes. Tessera's compiler of expressions takes a call
of at most three arguments (`MAX_ARGS` in `runtime/expr.c`), and these
forms take four to six, so the whole expression goes to the core. The
core builds the states of its automata again at each row, first turns
each string into 4-byte characters, and with `g` searches again from
the end of each match. For the form without flags that cost some 8 600
cycles a row of ClickBench's `Referer`, and the family `regexp` of
`bench/pg` some 10 500 cycles a row for its case of query 29, against
some 400 with the crate `pg-regex` (design of regexp-functions, "What it
gained"). Nothing counts the forms with flags yet: the family's first
commit of this change gives the base.

The flag `g` is the common one. Five of the eight entries of the
roadmap that the maintainer asked for on 2026-12-03, to finish regular
expressions for everyday queries, give `regexp_replace(s, p, r, 'g')`
as their query: a run of spaces collapsed, a trim, a tag removed, a run
of a character collapsed, the characters beyond ASCII removed; and
`regexp-more-functions` reads the matches after the first the same
way. The crate gives today the first match of a string alone, from its
start. The change takes up the roadmap's entry `regexp-replace-forms`,
which the maintainer placed after `regexp-match-batch` on 2026-12-02
and first of the eight on 2026-12-03. It is work on speed, so it comes
with a measurement plan.

## What Changes

- `regexp_replace(text, text, text, text)`, OID 2285, whose flags are
  empty or `g`; `regexp_replace(text, text, text, int4)`, OID 6253,
  with a start; `regexp_replace(text, text, text, int4, int4)`, OID
  6252, with a start and the number of the match, `N`; and
  `regexp_replace(text, text, text, int4, int4, text)`, OID 6251, with
  both and flags that are empty or `g`, become batch values on
  `pg-regex`, a column first and the other arguments scalars. The start
  counts characters; `N` of 0, or `g` without `N`, replaces every match.
  Flags other than empty and `g`, as `i`, a start below 1, an `N` below
  0 and flags the core refuses leave the call's rows to the core's
  function, which raises the core's errors at the first row it
  evaluates. A flag, a start or an `N` that is a column leaves the
  expression to the core, as a pattern that is a column does.
- `pg-regex` gains the matches of a string one after another,
  `Regex::matches` and `Matches::next_match`: a search from a start
  counted in characters, where `^` still ties a match to the string's
  start, and each next search from the end of the match before, or one
  character past an empty match, as PostgreSQL searches. And
  `Replacement::replace_every`, the string `regexp_replace` returns with
  every match from a start replaced, given to the caller piece by piece.
  The work over a string stays within its length and one times a
  constant of the pattern and of the replacement: the walks that can
  overlap share a budget that depends on the pattern's size, and the
  replacement's parts a budget of their own; past either, the call
  gives the string up with a new `CallError::GaveUp`, and the caller
  leaves the string to PostgreSQL.
  The corpus gains a world of every match, made by `pg-regex-check`
  from `regexp_instr` and `regexp_replace`; the model, the property
  tests, the count of steps, the test of allocations, the fuzz target
  and the snapshot of the public API follow. This is the third change
  of the crate's API that Tessera's needs bring, and the giving up of a
  string is not in its contract's forecast: the crate's task first
  makes the diagnosis of the roadmap's entry `pg-regex-boundary`.
- `tessera-capi` gains `tess_text_regexp_find_from` and
  `tess_text_regexp_write_from`, of the class `batch` on the accepted
  bound A4: a word of 64 rows, a start and an `N`. For an `N` of 1 or
  more the find keeps the answers in the compiled value as
  `tess_text_regexp_find` does; for every match it counts the length of
  the results, and the write finds the matches again as it writes. The
  write takes as its rows the rows the find answered, and the start,
  `N`, the budget, the length and a scratch area as arguments, which
  the step keeps from the find to the write; `TessRegex` gains nothing.
  The rows the find did not finish and the rows whose string passed its
  own budget go to masks of their own: the step calls again for the
  first, and the core's function computes the second.
- The contract of regexp-functions: its rule "The crate computes a
  taken pattern" is narrowed, in a pull request of contracts and
  designs alone that the maintainer decides, to every row of a taken
  pattern but the strings the crate gives up, past their own budget or
  as strings a whole budget of a call does not finish alone, named and
  counted, and the two whole-word fallbacks of today, named and checked
  by review alone, as no count or suite reaches them; the code that
  gives strings up waits for it.
- A setting of the work of a call, `tessera.regexp_call_budget`, in
  thousands of the crate's counted steps, which the maintainer asked
  for on 2026-12-03 after the plan computed minutes of uninterrupted
  work on a value of 256 MB: every call of the crate over a word, of a
  filter, a match and a replacement, with or without flags, does at
  most that work and one unit. The budget is checked before each unit
  and charged after it; a unit is at most the larger of one more step
  than the string it works on has bytes, 268 435 455 for the longest
  string the core takes, and the replacement's longest literal piece,
  4 000 bytes at most. The copies of results are charged a step a
  byte, in the sizing as in the write. A word goes on in new calls
  from its first string not finished; only a string that a whole
  budget does not finish alone, in a call over it alone, goes to the
  core's function. Tessera checks for interrupts before each call of
  the crate, before each row it gives to the core's function, before
  it unpacks each compressed or external value and before each row's
  result, so that between two checks it does at most
  (a) one call within its budget and one unit, with the zeroing of the
  write's buffer before it; (b) one row's work in the core's own
  function, or the unpacking of one compressed or external value, as
  PostgreSQL does both without a check without Tessera; or
  (c) the making of one row's result, a gigabyte at most. The default,
  conservative, is fixed by a count of cycles a step; the count
  measures the longest of each part at full size, and the gate of
  about a second applies to (a) and (c), while (b) is recorded as the
  core's own. `find_batch` takes the budget and says how many strings
  it answered, `find` gives the new `CallError::BudgetSpent`, and
  `Replacement::length` and `write` take it, `write` the length found;
  `tess_text_regexp_find`, `tess_text_regexp_filter` and
  `tess_text_regexp_match` take it and give a mask of the rows they did
  not finish, and `tess_text_regexp_write` takes it and the length
  found and writes the rows its find answered. The accepted bound A4
  names it in place of its 50 s.
- The size of `regexp_match`'s array is checked before its pieces are
  copied, and the core's error raised past a gigabyte, for the array
  and for its subscript at every `n`: today the subscript gives a piece
  or `NULL` where the core, which builds the whole array first, raises
  that error, a difference this change found and fixes.
- Tessera's compiler of expressions takes calls of up to six
  arguments. That touches the compiler beside the forecast of the
  contract of regexp-functions, a second departure over the boundary
  of the roadmap's entry `regexp-functions-boundary`, whose diagnosis
  comes first.
- The cache of compiled patterns: the forms share the use "a
  replacement", and so their entries, with `regexp_replace(text, text,
  text)`, as `g`, a start and `N` change no flag with which the core
  compiles the pattern. The bound of the cache and the setting
  `tessera.regexp_compile_rows` stay as they are.
- The rows of the core take up to six arguments; every row the crate
  computes is checked against the core's function in builds with
  assertions, as before.
- `tessera-crosscheck` draws the forms; the family `regexp` of
  `bench/pg` gains their cases; `pg-regex-check count` counts the
  matches of every string from a start and the replacement of every
  match.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `regexp-functions`: `regexp_replace` with flags, a start and a count
  in batches; the work of a call of the crate, by a setting; the entry
  points of regular expressions gain the find from a start and its
  write, and the find, the filter and the match a budget and the rows
  given up.
- `pg-regex`: the matches of a string one after another; the
  replacement of every match; the budget of a call over a batch.
- `string-bytes`: the forms of `regexp_replace` with flags, a start and
  a count join the string functions over the bytes form.

## Impact

- `crates/pg-regex`: `Regex::matches`, `Matches`,
  `CallError::BudgetSpent`, `CallError::GaveUp`,
  `Replacement::replace_every`, the budget of `find_batch` and `find`,
  the count of steps in every build, the search from a place and its
  budgets,
  their documentation and the crate's page, the model, the tests, the
  fuzz target, the corpus, and the snapshot
  `openspec/specs/pg-regex/public-api.txt`;
  `openspec/specs/pg-regex/contract.md`: the forecast corrected after
  the diagnosis; `tools/pg-regex-check`: the world of every match, the
  list written by hand, the live comparison and the count.
- `crates/tessera-capi/src/c/regex.rs` and `include/tessera/text.h`:
  `tess_text_regexp_find_from` and `tess_text_regexp_write_from`; the
  signatures of `tess_text_regexp_find`, `tess_text_regexp_filter` and
  `tess_text_regexp_match` changed by the budget and the mask
  `unfinished`, and of `tess_text_regexp_write` by a budget and the
  length found, its rows the rows its find answered; with their Rust
  tests in
  `crates/tessera-capi/tests/text.rs` and
  `crates/tessera-capi/tests/regexp_alloc.rs`.
- `runtime/expr.c` and `docs/expr.md`: calls of up to six arguments;
  the sentence of three arguments in
  `openspec/specs/regexp-functions/design.md`.
- `kernels/regexp.c`: the four forms registered, the step that reads
  the flags, the start and `N` for each batch, the rows given up, the
  rows of the core of six arguments; the steps of a replacement, a
  filter and a match: the setting read, the turn of the loop "regexp
  word" before each call of the crate, a word in several calls, the
  loop "regexp results" before each row's result, the loop "regexp
  core row" before each row of the core and the loop "regexp unpack"
  before each value unpacked; and the size of
  `regexp_match`'s array checked before its pieces are copied, for the
  array and for its subscript.
- `.github/entry-points.txt`: the two new entry points, `batch` on A4;
  the sentence of A4 in the design of the open change
  `bounded-rust-calls`, or of the capability bounded-calls once it is
  closed, names every match of a string, the crate's budgets and the
  counted size.
- `openspec/specs/regexp-functions/contract.md`: the rule "The crate
  computes a taken pattern" narrowed by a pull request of its own; new
  checks of its rules "No memory in a call over a batch" and "The crate
  computes a taken pattern"; the forecast corrected after the
  diagnosis.
- Public headers: `include/tessera/text.h`. Settings: the new
  `tessera.regexp_call_budget`, in `nodes/module.c` and
  `docs/nodes.md`. No format changes.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` gain
  the cases, `test/sql/parquet.sql` the forms among the functions of a
  Parquet column, `test/sql/coverage.sql` and
  `test/expected/coverage.out` the forms in batches,
  `test/sql/kernels_module.sql` and `test/tessera_kernels_module_test.c`
  the step of the forms and the budget of a call,
  `test/sql/interrupt_loops.sql` and its expected file the loop
  "regexp word".
- `tools/tessera-crosscheck/src/generate.rs` the forms drawn and
  `tools/tessera-crosscheck/src/ast.rs` the budget in the settings of a
  session; `bench/pg/regexp.sql`,
  `bench/pg/README.md`; the record of the count in `docs/benchmarks/` at
  the close.
- Documents: `docs/kernels.md`, `docs/function.md`, `docs/expr.md`,
  `docs/limitations.md`, `docs/parquet.md`.
- The roadmap: the entry `regexp-replace-forms` names the change and
  leaves at the close; `pg-regex-boundary` and
  `regexp-functions-boundary` record the departures and their
  diagnoses; `regexp-back-references` and `regexp-more-functions` say
  what this change leaves them.
