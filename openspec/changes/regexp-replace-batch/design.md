## Context

A **batch function** of Tessera computes a SQL function over a batch
of rows in one call of a kernel. It is registered by the OID of the
function in `pg_proc`; at the executor's start, an expression whose
function is registered, whose first argument is a column and whose
other arguments are not, becomes a step of a chain, and every other
expression is computed a row at a time by the core's interpreter
(`runtime/expr.c`, `runtime/project.c`). The arguments that are not
columns, **scalars**, are evaluated again for each batch. A string
column comes to the kernel as `Datum` values, or in the **bytes form**,
the strings' bytes without headers, where the input offers it, as the
Parquet source does (spec of string-bytes). A batch holds any number of
rows; the kernels take them 64 at a time, a word of the batch's mask.
The kernel's results by reference are made in memory of the batch,
cleared when the next batch comes; a kernel keeps nothing from one call
to the next.

`regexp_replace(text, text, text)` is the core's
`textregexreplace_noopt`: it compiles the pattern as an advanced
regular expression, case sensitive, under the call's collation, and
replaces the first match (`replace_text_regexp`,
`src/backend/utils/adt/varlena.c`). It first turns the string into
4-byte characters in one allocation, so a string longer than
268 435 454 bytes, some 256 MB, fails there, and it stops at a zero
byte. The core keeps the 32 patterns it compiled last in each
process, most recently used first (`RE_compile_and_cache`,
`src/backend/utils/adt/regexp.c`), and looks a pattern up by its bytes
at every row. It raises an error for a pattern it cannot compile,
invalid or too complex, at the first row it evaluates, and for a call
with no collation or a collation that is not deterministic.

The crate `pg-regex` (spec and design of pg-regex) compiles a pattern of
the forms it takes, `Regex::new`, and refuses every other. Its call over
a batch, `Regex::find_batch`, gives each string the match and the groups
the core gives, for valid UTF-8 with no zero byte, and
`Replacement::length` and `Replacement::write` give the strings
`regexp_replace` returns. Only compiling takes memory: the automata
within 4 MiB and their building within some 21 MiB, through Rust's
allocator, in a tenth of a second at most. A call over a batch takes a
scratch area of a bit for each byte of the longest string and a slot of
some 530 bytes for each string's answer, and nothing else.

ClickBench's query 29 groups 81 million values of `Referer` by
`REGEXP_REPLACE(Referer, '^https?://(?:www\.)?([^/]+)/.*$', '\1')`.
Today the projection of a batch node computes that key a row at a time
through the core's function, over `Referer` read as `Datum` values,
while `AVG(length(Referer))` reads it in the bytes form. The numbers of
the proposal's "Why" are those of the roadmap's entry, from a profile
of 2026-11-30.

## Goals / Non-Goals

**Goals:**

- The core's results and the core's errors for every call taken.
- Query 29 in no more cycles with Tessera than with pg_duckdb.
- No memory taken by a call over a batch beyond what the step gives it
  in the batch's memory; compiling, once a pattern, is the only
  allocation.
- The core's function for what the crate does not take, inside the
  batch function, so that a query keeps its batch nodes.

**Non-Goals:**

- The other forms of `regexp_replace`, with flags, a start or a count;
  `regexp_match`, `regexp_like`, `~` and the other functions of regular
  expressions. Each needs answers the crate does not give yet, such as
  every match of a string for the flag `g`.
- A clause of a regular expression checked by the Parquet source.
- A handle of a compiled argument kept in a batch function's call; the
  cache here is looked up by the pattern's bytes.

## The whole

```
 a batch of the input
   │  the column: bytes form or Datum values; pattern and
   │  replacement: scalars, evaluated for each batch
   ▼
 regexp_replace's step (kernels/regexp.c)
   │
   ├─ server not in UTF-8, or no collation ─┐
   ├─ the cache: (collation, pattern, replacement)
   │     missing: a new entry ──────────────┤
   │     fewer than 1 024 rows by the core ─┤
   │     the crate refused it ──────────────┼─► the core's function,
   │                                        │   a row at a time
   │     1 024 rows reached: ───────────────┘   (it compiles the
   │       tess_regex_compile                   pattern, and raises
   │       ──► a compiled value, or "refused"   its errors)
   ├─ for each word of 64 rows of the mask:
   │     scratch area ──► tess_text_regexp_find
   │                        answers into the compiled value,
   │                        the length of the results
   │     buffer of that length ──► tess_text_regexp_write
   │                                 the results, one after another
   │     C makes a text value of each result
   ├─ compressed or external values: unpacked, then a column of one
   └─ builds with assertions: each row against the core's function
```

Pattern and replacement are scalars, so a step finds its entry in the
cache at each batch, by the bytes of both and the collation, as the
core finds its compiled pattern at each row. A batch then costs the
lookup and two calls of Rust a word.

## Decisions

### The function registered

`regexp_replace(text, text, text)`, OID 2284, is registered as a value
of `text`, strict, read in the bytes form, under a deterministic
collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`), its column first
and its pattern and replacement scalars. A pattern or a replacement
that is a column leaves the expression to the core, as for LIKE. A
collation that is not deterministic leaves it to the core too, which
raises its error at the first row.

The crate's answers do not depend on the collation, as long as it is
deterministic: its forms hold no class of characters and no rule of
case, which the collation's rules of characters would change, and its
ranges are of ASCII letters of one case or of digits, which a regular
expression compares by their codes under every collation. So the
cache's key holds the collation only so that the core's compiling,
below, has been done under it.

Refused: `TESS_FUNCTION_COLLATION_INSENSITIVE`, as the functions of
pieces take. It would give a batch step to a collation that is not
deterministic, where the core raises an error.

### Compiled patterns kept for the process

The kernels' C module keeps a hash table of entries, in the process's
memory (`TopMemoryContext`), bounded by the memory of its entries,
64 MiB, and not by their count. An entry holds the collation, copies of
the pattern's and the replacement's bytes, the count of rows the core's
function has computed of it, and the compiled value, or a mark that the
crate refused the pattern. A step looks its pattern up at each call. A
pattern or a replacement longer than 4 000 bytes gets no entry, and the
core's function computes its rows: the crate refuses a pattern past
1 000 characters anyway. A pattern not there gets a new entry. When an
entry is made, and again when it gains its compiled value, both at the
start of a call, the least recently used entries other than that one
leave while the entries' memory, their keys and their compiled values
together, passes the bound. Entries leave at no other time, so the
entry a step uses never leaves under it. An entry lives until it leaves
or the process ends: what a result depends on is all in its key.
Neither moment leaks on an error: when an entry is made, the copies of
its key come first and the entry is filled after them; when it gains
its compiled value, the value is compiled first and its pointer is
stored after, with no call that can fail between.

A compiled value holds the crate's compiled pattern, its replacement,
and room for the answers of 64 strings, some 34 kB; its automata take at
most 4 MiB, and the crate says how much the compiled pattern and the
replacement hold (`Regex::memory_usage` and `Replacement::memory_usage`,
new items of its API). Query 29's takes some tens of kilobytes, so the
cache holds a thousand such patterns, and fewer than twenty of the
largest. An entry that has no compiled value yet holds its key alone.
The bound counts an entry's own fields, its key's bytes and its compiled
value; the blocks of the hash table and of the key's copy, which the
table keeps for later entries, are not counted, so a stream of patterns
that never compile holds somewhat more than the bound. The bound is a
constant for now; a setting, by the maintainer's decision of 2026-12-02,
comes with the roadmap's `rust-memory-quota`. Where the compiled values'
memory comes from is the section "Memory" below.

Refused: an array of 32 entries, as the core keeps: the core's entry is
small, ours can hold megabytes, and more than 32 patterns that take
turns would never reach the crate.

Refused:

- A compiled value kept in the step of the expression: a field of the
  batch function's call, a change of the C API (`tessera/function.h`).
  The lookup costs some tens of cycles a batch against some 15 000 for
  64 strings, so the change is not worth it here. It stays the way of
  the roadmap's item on LIKE's searchers, which could then share it.
- A cache inside the Rust library, as the Parquet reader keeps its
  files' footers. Compiling would happen inside a call over a batch,
  which would then take memory, and the library of the kernels keeps
  nothing from one call to the next.

### A pattern's first rows go to the core

The crate compiles a pattern once the core's function has computed as
many rows of its entry as the setting `tessera.regexp_compile_rows`
says, 1 024 by default, some 8.8 million cycles of the core's work;
until then the step computes the entry's rows with the core's
function. The setting is at least 1, so that the core computes a row of
every pattern first, and any session may change it. The nodes' module
defines it with Tessera's other settings, before it reserves the prefix
`tessera`, so that a value of the configuration file or of `ALTER
SYSTEM` is kept, as for the others: the kernels' module, which loads
after it, could not. The step reads it by its name, and only for an
entry that has no compiled value yet, so the hot path does not read it;
without the nodes' module, 1 024. It changes no plan, so it is not
marked for `EXPLAIN (SETTINGS)`, and `docs/nodes.md`, which says each of
its parameters can change a plan, names it as the one that cannot. So:

- The core compiles every pattern first, with its own flags under the
  call's collation, and raises its errors, "too complex" among them,
  at the first row it would evaluate; a query that evaluates no row
  raises none. Within the worlds of the crate's corpus of the core's
  answers the crate takes no pattern that the core refuses, but it
  cannot foresee "too complex".
- A compiling is paid only by a pattern that has already cost the core
  about as much: the rule of renting before buying, since what a
  compiling costs is known only after it. Compiling takes up to a tenth
  of a second, some 400 million cycles, at the crate's limits; the
  measurement plan counts it for the family's patterns. The core's own
  compiling builds no whole automaton, since its engine builds states as
  it walks, and costs less. A pattern used on few rows, a step whose
  pattern changes from one call to the next, as a parameter of a nested
  loop's inner side, and patterns that take turns past the cache's
  memory push their entries out before 1 024 rows: the core computes
  them, as today, and the crate compiles nothing.

The price is the first 1 024 rows of each pattern in a process, some
8.8 million cycles of the core's function, a ten-thousandth of query 29.
The maintainer made the number a setting on 2026-12-02, so that the
count of compiling, or a workload's own, can move it; the suites set it
to 1, so that the crate computes a pattern's rows from its second
call.

Refused: compiling in the core through `RE_compile_and_cache`, an export
of `regex/regex.h`, at the entry's first row, then the crate at once. It
needs the core's flags, which depend on the replacement (the core adds
`REG_NOSUB` where the replacement names no group), and compiles a
pattern used once. Refused too: compiling at a pattern's second call,
which a pattern used on two batches a turn would pay at every turn, for
one batch of the crate's work.

### The calls of a batch

Four entry points of `tessera-capi`, declared in `tessera/text.h`:

```c
typedef struct TessRegex TessRegex;

/* *regex is NULL, and *memory 0, when the crate refuses the pattern. */
extern TessStatusCode tess_regex_compile(const char *pattern,
                                         Size pattern_len,
                                         const char *replacement,
                                         Size replacement_len,
                                         TessRegex **regex,
                                         Size *memory,
                                         TessStatus *status);
extern void tess_regex_free(TessRegex *regex);
/* The rows of word `word` of the mask, at most 64. */
extern TessStatusCode tess_text_regexp_find(TessRegex *regex,
                                            const TessTextArg *column,
                                            const TessRowMask *rows,
                                            uint32 word,
                                            uint64 *scratch,
                                            Size scratch_words,
                                            Size *length,
                                            TessRowMask *non_nulls,
                                            TessRowMask *rest,
                                            TessStatus *status);
extern TessStatusCode tess_text_regexp_write(const TessRegex *regex,
                                             const TessTextArg *column,
                                             const TessRowMask *rows,
                                             uint32 word,
                                             char *buffer,
                                             Size buffer_len,
                                             Size *ends,
                                             TessStatus *status);
```

`tess_regex_compile` reads the pattern and the replacement as UTF-8, and
reports a pattern refused when either is not. Into `*memory` it gives
the bytes the compiled value holds: the crate's `Regex::memory_usage`
and `Replacement::memory_usage` and the size of the value itself, its
room of answers among them. The cache adds them to its entries' memory,
which its bound counts. `tess_text_regexp_find`
reads the selected strings of one word of the mask in place, as the
other text kernels do, gathers them in an array of 64 on its stack, puts
each string's answer into the compiled value's room, and returns the
length of all the results. `tess_text_regexp_write` writes those results
one after another into the buffer, and the end of each into `ends` at
the row's place in the word. The C step sizes the scratch area by the
longest selected string of the word, a bit a byte, and the buffer by the
length found, both in the batch's memory; it makes a text value of each
result, copying it, as it makes the values of the pieces of strings,
then frees both. The answers stay in the compiled value between the two
calls: a process runs one call at a time, and nothing else uses the
value between them.

Refused:

- Rust writing the values' headers too, which would save the copy of
  each result, some 80 bytes for query 29: the header is PostgreSQL's
  format, kept on the C side; the measurement shows whether the copy
  matters.
- One call writing into a buffer sized by a bound of the results: the
  bound needs the count of the replacement's references to groups,
  which the crate's API does not give.
- The answers in memory the C step gives: Rust would read C memory as
  the crate's type.

A compressed or external value is left in `rest`, unpacked by the step
and computed as a column of one row, as the other text kernels do.

### The core's function where the crate does not apply

The step computes rows a row at a time with the core's function,
`textregexreplace_noopt` under the call's collation:

- all of them, when the server's encoding is not UTF-8, where the
  crate's answers are not the core's; when the call has no collation,
  where the core raises its error; and while the core's function has
  computed fewer than 1 024 rows of the entry, or when the crate
  refused its pattern;
- a string longer than 268 435 454 bytes, which the core refuses with
  its error, as above;
- a word of 64 rows whose results pass a gigabyte together, the most
  one allocation holds.

The step stays in the batch node, so the rest of the query keeps its
batches.

### The check of builds with assertions

In a build with assertions, the step computes each selected row that is
not `NULL` again with the core's function and compares the bytes; a
difference raises an internal error that names the row. A string that is
not valid UTF-8 or holds a zero byte, which a Parquet column that trusts
its bytes can give, is not compared: the core stops at a zero byte, and
the crate promises the core's answer for neither. The check works as the
sort's and the key dictionary's do (`nodes/sort_topn.c`,
`nodes/agg_keydict.c`). CI builds PostgreSQL with assertions, so every
suite and every random query of `tessera-crosscheck` checks each row.

### Bounds and interrupts

Under the rules of bounded calls, `tess_regex_compile` and
`tess_regex_free` are of the class `constant`, one pattern a call, and
`tess_text_regexp_find` and `tess_text_regexp_write` of the class
`batch`. The work on a value rests on the accepted bound A4, one value
of a row, which gains "a regular expression of `pg-regex` over it, its
compiling from the pattern's value within the crate's limits, and the
string that replaces it". The node checks for interrupts once a batch,
as for LIKE.

A4's reason does not carry over: the core's comparison and its LIKE
check nothing inside a value, while its engine of regular expressions
checks while it compiles and while it walks. The crate's calls have no
place to stop and resume, and the maintainer accepted the bound on
2026-11-30. Its size: a value of up to 256 MB, longer ones going to the
core; query 29's pattern walks it about twice where its host is the
whole of it, half a second, and a pattern of 32 groups up to some 190
times, some 50 s at a nanosecond a step. Compiling takes up to a tenth
of a second, some 400 million cycles, past the 40 million of the
threshold that the rules call long; it happens at most once a pattern
for each time it enters the cache. The maintainer took compiling into
A4 on 2026-12-02: a backend that cannot be stopped while a pattern
compiles is accepted.

### Where the code lives

`tessera-capi` depends on `pg-regex`; `tessera-kernels` does not. The
Parquet reader depends on `tessera-kernels` for LIKE, so its build does
not take the crate's automata. The C side is a file of its own,
`kernels/regexp.c`: the registration, the cache, the fallback and the
check; `kernels/text.c` keeps the other text functions. The crate's
forecast named this use: entry points of Tessera's C API over its
calls, not in the crate.

The batch function is a capability of its own, `regexp-functions`,
named for the functions of regular expressions the roadmap queues after
this one: its results, its errors and its entry points, and a cache
that outlives a query, are more than the bytes of a string column that
`string-bytes` describes, which gains only the function in its list of
functions over the bytes form.

### Memory

The compiled patterns are memory of Rust's allocator, kept for the
process outside PostgreSQL's memory contexts, as the Parquet reader
keeps its files' footers: bounded by the cache's 64 MiB, and each by
the crate's limit of 4 MiB of automata. `tess_regex_compile`
returns a value the caller owns until it frees it with
`tess_regex_free`. That departs from `docs/kernels.md`, where an entry
point owns nothing and allocates nothing and the library keeps nothing
between calls; the document says the exception.

Compiling allocates through Rust's allocator, which aborts the process
when memory runs out, where PostgreSQL's raises an error; PostgreSQL
then restarts every process of the cluster. The crate's limits bound
what it asks, some 21 MiB at most while it builds. The calls over a
batch take nothing, which a test of allocations shows, as the crate's
own does.

The maintainer decided on 2026-12-02 to keep the patterns in Rust's
memory for now; a quota of the memory Rust holds in a process, by a
setting, is the roadmap's entry `rust-memory-quota`. Refused: a global
allocator of the library over PostgreSQL's `palloc`. Rust's allocator
must serve any thread and `palloc` serves one, so the library would
rest on a rule that nothing checks, that no code of Rust allocates off
the backend's thread; and an object of Rust could outlive the memory
context it came from.

## Was and will be

- Was: `regexp_replace` computed a row at a time by the core's
  function, in the projection of a batch node, over the column read as
  `Datum` values. Will be: a batch function over the column in the
  bytes form where the input offers it, with the core's function inside
  it for what the crate does not take.
- Was: the kernels keep nothing between calls. Will be: the kernels' C
  module keeps up to 64 MiB of compiled patterns for the process, memory
  of Rust's allocator.
- Was: the accepted bound of one value covers comparisons, LIKE and
  the pieces of strings. Will be: a regular expression of `pg-regex`
  too, and its compiling.
- Was: the roadmap lists regular expressions as decided against
  ("Decided against", and the entry `remaining-expression-forms`).
  Will be: `regexp_replace(text, text, text)` is taken, and the roadmap
  queues `~`, `regexp_like` and `regexp_match`, the flag `g` and the
  forms with a start and a count, and the flag `i` under `C` and
  `POSIX` after it.

## What we do not do

- The other functions and forms of regular expressions, as above.
- A handle kept in the call of a batch function, as above.
- A check for interrupts inside a value: the crate's call has no place
  to stop and resume, and the maintainer accepted the bound.
- A count on x86-64: the counts of this change are of the M5 Pro, as
  the crate's were.

## Risks / Trade-offs

- [The crate's answer differs from the core's for a string the tests
  did not reach] → the crate's corpus of the core's answers and its
  live comparison; the check of every row in builds with assertions,
  over the suites, the random queries and query 29 over all of
  `hits.parquet`.
- [A process aborts when memory runs out while it compiles] →
  compiling is bounded to some 21 MiB and happens once a pattern in a
  process.
- [Compiled patterns hold up to 64 MiB a process, unseen by
  PostgreSQL's memory contexts] → the bound, a setting with the
  roadmap's `rust-memory-quota`; a common pattern holds tens of
  kilobytes.
- [A long value holds the query up to some 50 s without a check for
  interrupts] → accepted by the maintainer, as for LIKE.
- [A compiling costs more than the 1 024 rows of the core's work that
  pay for it, up to a tenth of a second at the crate's limits; patterns
  that take turns past the cache's memory, over 1 024 rows and more,
  each pay it at each turn, and a pattern the crate refused by a limit
  of building pays the failed building again] → the rule bounds the loss
  to about the work already done; the count of compiling shows what a
  compiling of the family's patterns and of query 29's costs, and one
  past the 8.8 million cycles of 1 024 rows stops the work for the
  maintainer.
- [The entry a step uses is freed by another step] → a step finds its
  entry at each call and uses it only within the call; making an entry,
  which frees another, happens only at the start of a call.
- [The crate refuses a common pattern] → the core's function computes
  it as today, in the same node.

## Measurement plan

- What:
  - A family `regexp` of `bench/pg`, over a table of its own of 200 000
    strings, so that a run at the base, where the core's function takes
    some 8 600 cycles a row, fits in five minutes: URLs of some 80 bytes
    like `Referer`'s, with and without `www.` and paths, and other
    strings. Its cases: query 29's pattern by `\1` as a grouping's key;
    `^https?://([^/]+)` by `\1` in an output; `[0-9]+` by `#` over short
    strings; and 40 patterns that take turns, given by the outer side
    of a nested loop, each over two batches of the inner side, 128 rows
    a turn, twenty turns each. Its guard: a pattern the crate refuses,
    which the core's function computes in both.
    The family comes first, in a commit of its own that changes no code,
    the base of the count. `cargo ab measure --base <that commit>
    --family regexp --counters --cycles --rounds 2 --deadline 300`, then
    `--counters` alone for the instructions.
  - Query 29 of ClickBench over `hits.parquet`: `cargo clickbench run
    --mode on --counters --tries 5 --workers 0 --work-mem 2GB --queries
    29`, and the same with `--mode duckdb`, in turns, as the full count
    of 2026-11-29 ran.
  - Query 29's values: `cargo clickbench check --queries 29` against
    PostgreSQL built with assertions, where the step checks each row
    against the core's function, and the tool compares the answers of
    Tessera on, off and pg_duckdb; a run past five minutes is split over
    the partitioned files.
  - The cycles of compiling each pattern of the family and query 29's,
    by a mode of `pg-regex-check count` that the tool gains, so that
    the threshold of 1 024 rows rests on a count.
- How: release builds for the counts, on an idle machine, after the
  maintainer's word (docs/measuring.md); cycles decide, instructions
  beside them; each case's plan read in `plans.txt`.
- Hypotheses: query 29's key, the host and the digits computed by the
  crate after their first 1 024 rows, so far fewer cycles than at the
  base, where the core's function takes some 8 600 a row against the
  crate's some 300 with the copy of each result and the lookup; the
  refused pattern the same, as the core's function computes it in both;
  the 40 patterns that take turns fewer, as the cache holds all of them
  and each passes its 1 024 rows after eight turns; compiling, under the
  core's 8.8 million cycles of 1 024 rows for the family's patterns.
- Threshold: query 29 in no more cycles with Tessera than with
  pg_duckdb, the medians of five tries; the family's four cases in
  fewer cycles than at the base, and its guard within its readings'
  spread; a compiling of each pattern of the family and of query 29's
  in no more than 8.8 million cycles; the check passed. Above, a stop
  for the maintainer's decision. Expected: some 300 cycles a row
  against the core's 8 600, so the query near 100 billion cycles
  against pg_duckdb's 156.5.

## Decisions of the maintainer

- 2026-11-30: `pg-regex` out of turn, and `regexp-replace-batch` after
  it.
- 2026-11-30: the work of a regular expression over one value is an
  accepted bound, as LIKE's, with a check for interrupts once a batch.
- 2026-12-02: the crate stays in Tessera's repository for now; this
  change next.
- 2026-12-02: the compiled patterns in Rust's memory for now; a quota
  of Rust's memory by a setting, an entry of the roadmap.
- 2026-12-02: the cache bounded by its memory, not by a count of
  patterns; a constant first, a setting later.
- 2026-12-02: after this change, in this order, `regexp-match-batch`,
  `regexp-replace-forms` and `regexp-case-insensitive`.
- 2026-12-02: the regular expression joins the accepted bound A4 in a
  pull request of its own, which changes only the spec delta and the
  design of `bounded-rust-calls`, merged before the code.
- 2026-12-02: compiling a pattern is part of A4: a backend that cannot
  be stopped while a pattern compiles, a tenth of a second at most, is
  accepted.
- 2026-12-02: the rows of the core's work before the crate compiles a
  pattern are the setting `tessera.regexp_compile_rows`.

## Open Questions

None. The maintainer settled on 2026-12-02 the three this plan asked:
the regular expression joins A4 in a pull request of its own before
the code, compiling is part of A4, and the rows before compiling are a
setting.

## Files

Planned; the close names the files as they are.

- `crates/tessera-capi/Cargo.toml`, `crates/tessera-capi/src/c/`: the
  dependency and the entry points, with their tests.
- `tools/pg-regex-check/`: the count of compiling.
- `include/tessera/text.h`: their declarations.
- `kernels/regexp.c`, `kernels/Makefile`, `kernels/int.c`: the batch
  function, registered at the module's start.
- `nodes/module.c`: the setting `tessera.regexp_compile_rows`;
  `docs/nodes.md`, its line in the table of settings.
- `.github/entry-points.txt`; `.github/workflows/ci.yml`, the test of
  allocations and the check of the crates that depend on `pg-regex`.
- `test/sql/types.sql`, `test/sql/source_scan.sql`,
  `test/sql/parquet.sql`, `test/sql/kernels_module.sql` and their
  expected files; `test/tessera_kernels_module_test.c`.
- `tools/tessera-crosscheck/src/generate.rs` and its README.
- `bench/pg/regexp.sql`, `bench/pg/README.md`.
- `docs/kernels.md`, `docs/function.md`, `docs/limitations.md`,
  `docs/parquet.md`; `openspec/roadmap.md`.

## Tests

- Rust tests of the four entry points in `tessera-capi`: a word in the
  bytes form and as `Datum` values, rows not selected, `NULL` and
  compressed values, the second word of a mask, a refused pattern, a
  pattern that is not UTF-8, a scratch area and a buffer too short;
  under Miri too, with small patterns, as CI runs every test of the
  crate under Miri. A test of allocations of the find and the write,
  under `--cfg count_allocations`, as the crate's.
- The kernels' test module (`test/tessera_kernels_module_test.c`,
  `test/sql/kernels_module.sql`) calls the step over a column it builds
  of 200 rows, four words, until each pattern passes the rows of the
  setting, against the core's function; then, with the bound lowered for
  the test, with patterns whose entries are made first and gain their
  compiled values after, past the bound; and reads the counts of the
  cache: its memory, within the bound, the patterns the crate compiled
  and refused, and the rows the crate computed. The kernels' module
  keeps these counts for the tests, in production code, and gives them,
  and lowers its bound, by functions of its library that the test module
  reaches with `load_external_function`, as no module of Tessera links
  to another: no field of an API table and no function of SQL. The
  lowered bound keeps the patterns small and the test short. So a fault
  that leaves every row to the core's function fails a test, which a
  comparison of results alone would not show.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off; many patterns in turns in
  a session; a pattern given by a parameter that changes between
  executions; a long compressed value. The suites set
  `tessera.regexp_compile_rows` to 1 and compute each pattern over a
  first batch before the rows under test, the `NULL` rows and the long
  value among them, so that the crate computes those rows and the check
  of builds with assertions compares them; one case keeps the default
  and shows the core's function computing the first rows. The same
  holds for `test/sql/parquet.sql`.
- `test/sql/parquet.sql`: `regexp_replace` among the functions of a
  Parquet column.
- `tools/tessera-crosscheck`, its runs with Tessera on with
  `tessera.regexp_compile_rows` at 1, so that the crate computes the
  rows of a drawn pattern from its second call: `regexp_replace` with
  patterns of the crate's forms and one it refuses, in the random
  queries of CI and of the nights.
- The check of every row in builds with assertions, over all of these.
