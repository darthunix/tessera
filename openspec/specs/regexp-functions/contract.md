# regexp-functions: the architecture contract

The batch function of `regexp_replace` computes a function of the core
with a crate of Rust that builds automata, and keeps what it compiled
for the process in memory that PostgreSQL's memory contexts do not
see. These rules keep that memory bounded and out of the calls over a
batch, and keep the crate's automata in the one library that needs
them. Each rule says what must not happen and why; how the code is laid
out is left to the work.

## Rules

### No memory in a call over a batch
A call that finds or writes the results of a batch, and succeeds,
takes no memory of its own, so that the work a query does for each row
can never abort the process for want of memory, and the memory Rust
holds grows only when a pattern is compiled.
- **Checked by:**
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_and_written_without_memory`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_found_from_a_start_and_written_without_memory`;
  `crates/tessera-capi/tests/regexp_alloc.rs::a_word_is_filtered_and_matched_without_memory`;
  `.github/workflows/ci.yml::-p tessera-capi --test regexp_alloc`

### Kept memory within a bound
The memory this part keeps past a call is only the entries of one
cache, within a bound of memory that counts their keys and their
compiled values, so that what it keeps outside the memory contexts has
a bound that no query can raise.
- **Checked by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_bound()`

### The crate computes a taken pattern
Once a pattern the crate takes has passed the rows the core computes
first, the crate computes its rows, but for the kinds named below, so
that a fault cannot leave a taken pattern's rows to the core unseen.
The kinds the step leaves to the core's function:

- the patterns read without regard to case whose cases Tessera does
  not give the crate: on PostgreSQL 18 under a collation of ICU, whose
  mapping of one character it does not build there, and on every
  release where the mapping gives a case that is not a character of
  Unicode; every row of them;
- the strings the crate gives up, past their own budget of work, as
  strings that a whole budget of a call, which the setting
  `tessera.regexp_call_budget` gives, does not finish alone, or as
  strings that hold a character past ASCII, for a pattern whose bounds
  of a word read a class of words the crate does not know past ASCII;
- the words, up to 64 rows or one unpacked value, whose results pass
  one allocation;
- the words with a string longer than the core takes, which end in the
  core's error.

- **Checked by:**
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_filter()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_match()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_budget()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_forms()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_case()`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_classes(:'kernels_module')`;
  `test/sql/kernels_module.sql::tessera_test_kernels_module_regexp_constraints()`;
  agent review — read every condition of `kernels/regexp.c` that sends
  a whole word of a taken pattern, its rows from a call on, or rows of
  it one at a time, to the core's function, also for a value unpacked
  as a column of its one row, the comparison of builds with assertions
  aside, and report each with the steps that hold it: a string longer
  than the core takes, in the replacement, the match and the filter;
  results that pass one allocation, in the replacement; the marks of
  an entry without regard to case left to the core, for its
  collation's provider on PostgreSQL 18 and for a case not of Unicode
  on every release, in the filter, the match and the replacement; the
  row of a call's first string that a whole budget of a call does not
  finish alone, counted as a string given up; and the rows a call of
  the crate sets in its mask of rows given up, in the find from a
  start and in the find, the filter and the match where their entry
  points have such a mask, each given to the core's function and
  counted as a string given up; report that neither of the first two
  keeps a count, that no test reaches the rows sent for a string too
  long, and that the kernels' test reaches the rows sent for results
  past one allocation with a lowered limit, `regexp_word_budget` of
  `tessera_test_kernels_module_regexp_budget()`, by the fall of the
  rows the crate computed; a condition the rule does not name fails it

### The automata in one library
Of the crates that Tessera's libraries are built from, only
`tessera-capi` depends on `pg-regex`, not `tessera-kernels` nor the
Parquet reader, so that the reader's build and the kernels that other
crates share do not take the crate's automata and their dependencies.
- **Checked by:**
  `.github/workflows/ci.yml::printf '%s\n' pg-regex-check tessera-capi`

## Forecast

- **The other flags and functions of regular expressions**, such as
  `n` and `x`, or `regexp_count`, `regexp_instr` and the splits:
  answers the crate does not give yet, its API and corpus; the steps,
  whose one reading of the flags gains the letters, and the entry
  points, by a bit of their word of flags, each call within the budget
  of a call; the cache's key, by a field beside the use and the case
  for each flag with which the core compiles a pattern apart; the count
  of arguments the compiler of expressions, `runtime/expr.c`, takes,
  for a function of more, such as `regexp_instr` of seven; the rows of
  the core, whose call frame takes the most arguments of a call a step
  computes; not the setting of a call's budget, its reading or the
  turns of the step's loops, which every new call shares, nor the bound
  of the cache's memory.
- **More facts of a collation**, as the cases of the characters of a
  range beyond ASCII: the builders of a collation's facts in the step,
  of its cases and of its classes, with their split between PostgreSQL
  18 and later releases; `TessRegexCollation`, which gains fields after
  its size, and a bit of the word of flags that says it holds them, a
  change of the C API; the crate's `Options`; the marks of an entry
  whose facts Tessera does not give, and the rows of the core they
  send, where the crate cannot refuse such a pattern itself; not the
  cache's bound, the calls over a word or the compiler.
- **A supported release of PostgreSQL dropped**, as 18: the copies of
  its strategies of case and of class in the builders, the mark of ICU
  on it, and the part of a kind of the rule "The crate computes a taken
  pattern" that names it; not the steps, the cache or the entry
  points.
- **A core older than 18**, as Greengage 7 on PostgreSQL 12: the
  builders of a collation's facts in the step, which read its classes
  and its cases through what that core has; the generated list of the
  core's functions under `include/compat`; not the crate, the cache,
  the entry points or the compiler.
- **Strings given up by the calls of the first match for a new
  reason**, as the crate would give up a string of back references
  past its own budget. The entry points of the find, the filter and the
  match already set a mask of the rows given up, as the find from a
  start does, and the steps give those rows to the rows of the core and
  count them, as the constraints need; a new reason touches the tests
  of the entry points and of the steps that reach such rows, not their
  signatures or the steps' handling of the rows, nor the cache, the
  compiler or the setting.
- **A handle kept in a batch function's call**, in place of the lookup
  by the pattern's bytes: `tessera/function.h` and the expressions'
  steps, a change of the C API; the cache, which LIKE's searchers could
  then share.
- **A subscript or another form of a call's result**, computed by the
  step with no array made, as the subscript of `regexp_match` by a
  constant is, such as a slice or the subscript of another function's
  array: a flag of the description in `tessera/function.h`, a change of
  the C API, and the lookup of a call in `runtime/expr.c` that sees the
  form; the steps; not the cache or the entry points.
- **A quota of Rust's memory by a setting**: a counting allocator of
  the library and a setting, the cache's bound among the quota; the
  cache's making of an entry, which checks the quota first; not the
  calls over a batch.
- **A clause of a regular expression checked by the Parquet source**:
  the reader would depend on `pg-regex`, across the rule above; the
  clauses of the source and their spec.
