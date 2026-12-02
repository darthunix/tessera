# regexp-functions: how it is built

`regexp_replace(text, text, text)` replaces the first match of a
regular expression, the **pattern**, in a string with a
**replacement**. This part computes it a batch of rows at a time with
the crate `pg-regex`, which gives the core's answers for the patterns
it takes, and leaves every other case to the core's own function. This
page explains how it is built and why. What it promises is in its
spec, [spec.md](spec.md), and the rules of its build in its contract,
[contract.md](contract.md).

## Background

A **batch function** of Tessera computes a SQL function over a batch
of rows in one call of a kernel. It is registered by the OID of the
function in `pg_proc`. At the executor's start, an expression whose
function is registered, whose first argument is a column and whose
other arguments are not, becomes a **step** of a chain; every other
expression is computed a row at a time by the core's interpreter
(`runtime/expr.c`, `runtime/project.c`). The arguments that are not
columns, **scalars**, are evaluated again for each batch. A string
column comes to the kernel as `Datum` values, or in the **bytes form**,
the strings' bytes without headers, where the input offers it, as the
Parquet source does (spec of string-bytes). A batch holds any number
of rows; the kernels take them 64 at a time, a **word** of the batch's
mask. A kernel's results by reference are made in memory of the batch,
cleared when the next batch comes.

The core's `regexp_replace(text, text, text)` is
`textregexreplace_noopt`. It compiles the pattern as an advanced
regular expression, case sensitive, under the call's collation, and
replaces the first match (`replace_text_regexp` in
`src/backend/utils/adt/varlena.c`). It first turns the string into
4-byte characters in one allocation, so a string longer than
268 435 454 bytes, some 256 MB, fails there; and it stops at a zero
byte. The core keeps the 32 patterns it compiled last in each process,
most recently used first (`RE_compile_and_cache` in
`src/backend/utils/adt/regexp.c`), and looks a pattern up by its bytes
at every row. It raises an error for a pattern it cannot compile,
invalid or too complex, at the first row it evaluates, and for a call
with no collation or with a collation that is not deterministic.

The crate `pg-regex` (spec and design of pg-regex) compiles a pattern
of the forms it takes and refuses every other. Its call over a batch
gives each string the match and the groups the core gives, for valid
UTF-8 with no zero byte, and its replacement writes the strings
`regexp_replace` returns. Only compiling takes memory: the automata
within 4 MiB and their building within some 21 MiB, through Rust's
allocator, in a tenth of a second at most. A call over a batch takes a
**scratch area** the caller gives, a bit for each byte of the longest
string, and a slot of some 530 bytes for each string's answer, and
nothing else.

## The problem

ClickBench's query 29 groups the 81 million values of `Referer` that
are not empty by
`REGEXP_REPLACE(Referer, '^https?://(?:www\.)?([^/]+)/.*$', '\1')`.
Before this part the projection of a batch node computed that key a row
at a time through the core's function, over `Referer` read as `Datum`
values. The query ran past the timeout of 60 s with Tessera on, some
800 billion cycles, against pg_duckdb's 156.5 billion. A profile
put 87 per cent of it in the core's function, some 8 600 cycles a row,
and 3.3 per cent more in making the `Datum` values it read. The rest of
the query was about 75 billion cycles, so the function had about 1 000
cycles a row to bring the query level with pg_duckdb. The crate took
2.77 cycles a byte for that pattern over those values, the match and
the replacement together, some 240 cycles a string.

## Goals and what they cost

- **The core's results and the core's errors** for every call taken.
  The cost: the core's function runs inside the step for what the
  crate does not take, computes the first rows of every pattern, and
  checks every row in builds with assertions.
- **Query 29 in no more cycles with Tessera than with pg_duckdb.** The
  cost: compiled patterns kept for the process, outside PostgreSQL's
  memory contexts.
- **No memory taken by a call over a batch** beyond what the step gives
  it in the batch's memory; compiling, once a pattern, is the only
  allocation. The cost: two calls of Rust a word, one that finds the
  matches and the length of the results, one that writes them.
- **The query keeps its batch nodes** whatever the pattern: the core's
  function runs inside the batch function, never in place of it.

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
   │     fewer rows by the core than the    │
   │       setting says ────────────────────┤
   │     the crate refused it ──────────────┼─► the core's function,
   │                                        │   a row at a time
   │     the setting's rows reached: ───────┘   (it compiles the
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

The pattern and the replacement are scalars, so a step finds its entry
in the cache at each batch, by the bytes of both and the collation, as
the core finds its compiled pattern at each row. A batch then costs the
lookup and two calls of Rust a word.

## The function registered

`regexp_replace(text, text, text)`, OID 2284, is registered as a value
of `text`, strict, read in the bytes form, under a deterministic
collation (`TESS_FUNCTION_DETERMINISTIC_COLLATION`): its column first,
its pattern and its replacement scalars. A pattern or a replacement
that is a column leaves the expression to the core, as for LIKE. A
collation that is not deterministic leaves it to the core too, which
raises its error at the first row.

The crate's answers do not depend on the collation, as long as it is
deterministic. Its forms hold no class of characters and no rule of
case, which a collation's rules of characters would change, and its
ranges are of ASCII letters of one case or of digits, which a regular
expression compares by their codes under every collation. The cache's
key holds the collation only so that the core's compiling, below, has
been done under it.

Refused: `TESS_FUNCTION_COLLATION_INSENSITIVE`, which the functions of
the pieces of strings take. It would give a batch step to a collation
that is not deterministic, where the core raises an error.

## Compiled patterns kept for the process

The kernels' C module keeps a hash table of **entries** in the
process's memory (`TopMemoryContext`), bounded by the memory of its
entries, 64 MiB, and not by their count. An entry holds the collation,
copies of the pattern's and the replacement's bytes, the count of rows
the core's function has computed of it, and the compiled value, or a
mark that the crate refused the pattern. A step looks its pattern up at
each call. A pattern or a replacement longer than 4 000 bytes gets no
entry, and the core's function computes its rows: the crate refuses a
pattern past 1 000 characters anyway. A pattern not there gets a new
entry.

Entries leave at two moments only, both at the start of a call: when
an entry is made, and when it gains its compiled value. Then the least
recently used entries other than that one leave while the entries'
memory, their keys and their compiled values together, passes the
bound. So the entry a step uses never leaves under it. An entry lives
until it leaves or the process ends: what a result depends on is all
in its key. Neither moment leaks on an error. When an entry is made,
the copies of its key come first and the entry is filled after them;
when it gains its compiled value, the value is compiled first and its
pointer is stored after, with no call that can fail between.

A compiled value holds the crate's compiled pattern, its replacement,
and room for the answers of 64 strings, some 34 kB. Its automata take
at most 4 MiB, and the crate says how much the compiled pattern and
the replacement hold (`Regex::memory_usage` and
`Replacement::memory_usage`). Query 29's value takes some tens of
kilobytes, so the cache holds a thousand such patterns, and fewer than
twenty of the largest. An entry that has no compiled value yet holds
its key alone. The bound counts an entry's own fields, its key's bytes
and its compiled value. The blocks of the hash table and of the key's
copy, which the table keeps for later entries, are not counted, so a
stream of patterns that never compile holds somewhat more than the
bound. The bound is a constant; a setting for it belongs with a quota
of all the memory Rust holds in a process, which would bound the
Parquet reader's cache of footers too.

Refused:

- **An array of 32 entries, as the core keeps.** The core's entry is
  small, ours can hold megabytes, and more than 32 patterns that take
  turns would never reach the crate.
- **A compiled value kept in the step of the expression**, a field of
  the batch function's call: a change of the C API
  (`tessera/function.h`). The lookup costs some tens of cycles a batch
  against some 15 000 for the 64 strings of a word, so the change is not
  worth it here. LIKE's parsed patterns could share such a field, and
  it would pay for both.
- **A cache inside the Rust library**, as the Parquet reader keeps its
  files' footers. Compiling would happen inside a call over a batch,
  which would then take memory, and the library of the kernels keeps
  nothing from one call to the next.

## A pattern's first rows go to the core

The crate compiles a pattern once the core's function has computed as
many rows of its entry as the setting `tessera.regexp_compile_rows`
says, 1 024 by default, some 8.8 million cycles of the core's work.
Until then the step computes the entry's rows with the core's function.
The setting is at least 1, so that the core computes a row of every
pattern first, and any session may change it. The nodes' module
defines it with Tessera's other settings, before it reserves the prefix
`tessera`, so that a value of the configuration file or of
`ALTER SYSTEM` is kept, as for the others; the kernels' module, which
loads after it, could not. The step reads it by its name, and only for
an entry that has no compiled value yet, so the hot path does not read
it; without the nodes' module, the step takes 1 024. It changes no
plan, so it is not marked for `EXPLAIN (SETTINGS)`, and the table of
settings in `docs/nodes.md` names it as the one parameter that changes
no plan.

So:

- The core compiles every pattern first, with its own flags under the
  call's collation, and raises its errors, "too complex" among them, at
  the first row it would evaluate; a query that evaluates no row raises
  none. Within the worlds of the crate's corpus of the core's answers
  the crate takes no pattern that the core refuses, but it cannot
  foresee "too complex", which follows a measure of the core's own
  automata.
- A compiling is paid only by a pattern that has already cost the core
  about as much: the rule of renting before buying, since what a
  compiling costs is known only after it. Compiling may take up to a
  tenth of a second, some 400 million cycles, at the crate's limits. The
  core's own compiling builds no whole automaton, since its engine
  builds states as it walks, and costs less.
- A pattern used on few rows, a step whose pattern changes from one call
  to the next, as a parameter of a nested loop's inner side, and
  patterns that take turns past the cache's memory push their entries
  out before they reach the setting's rows: the core computes them, and
  the crate compiles nothing. Patterns that take turns past the cache's
  memory, each over the setting's rows or more, pay a compiling at each
  turn, and a pattern the crate refuses by a limit of building pays the
  failed building again when it comes back.

The count of compiling, `pg-regex-check count --compile`, measured the
patterns of the tool's list and of the family `regexp` of `bench/pg` on
an Apple M5 Pro, the median of 21 compilings each: from 49 251 cycles
for `[./][a-z]+[0-9]` to 1 029 459 for a pattern of three groups, and
506 051 for query 29's, 594 825 the first time. Each is some 6 to 120
rows of the core's function at 8 600 cycles a row, well under the 8.8
million cycles of 1 024 rows: the default leaves a wide margin over the
patterns counted. The price is the first 1 024 rows of each pattern each
time it enters the cache, some 8.8 million cycles, a ten-thousandth of
query 29. The suites set the setting to 1, so that the crate computes a
pattern's rows from its second call.

Refused:

- **Compiling in the core**, through `RE_compile_and_cache`, an export
  of `regex/regex.h`, at the entry's first row, then the crate at once.
  It needs the core's flags, which depend on the replacement (the core
  adds `REG_NOSUB` where the replacement names no group), and it would
  compile in the crate a pattern used once.
- **Compiling at a pattern's second call.** A pattern used on two
  batches a turn would pay it at every turn, for one batch of the
  crate's work.

## The calls of a batch

Four entry points of `tessera-capi`, declared in `tessera/text.h`,
whose rules `docs/kernels.md` states:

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
reports a pattern refused when either is longer than 4 000 bytes or is
not UTF-8. Into `*memory` it gives the bytes the compiled value holds:
the crate's numbers for the pattern and the replacement, and the size of
the value itself, its room of answers among them. The cache adds them to
its entries' memory, which its bound counts.

`tess_text_regexp_find` reads the selected strings of one word in
place, as the other text kernels do, gathers them in an array of 64 on
its stack, puts each string's answer into the compiled value's room,
and returns the length of all the results. `tess_text_regexp_write`
writes those results one after another into the buffer, and the end of
each into `ends` at the row's place in the word. The C step sizes the
scratch area by the longest selected string of the word, a bit a byte,
and the buffer by the length found, both in the batch's memory. It
makes a text value of each result, copying it, as it makes the values
of the pieces of strings, then frees both. The answers stay in the
compiled value between the two calls: a process runs one call at a
time, and nothing else uses the value between them.

A compressed or external value is left in `rest`. The step unpacks it
and computes it as a column of one row, as the other text kernels do.

Refused:

- **Rust writing the values' headers too**, which would save the copy
  of each result, some 80 bytes for query 29. The header is
  PostgreSQL's format, kept on the C side, and the count below shows
  the step at some 400 cycles a row with the copy.
- **One call writing into a buffer sized by a bound of the results.**
  The bound needs the count of the replacement's references to groups,
  which the crate's API does not give.
- **The answers in memory the C step gives.** Rust would read C memory
  as the crate's type.

## The core's function where the crate does not apply

The step computes rows a row at a time with the core's function,
`textregexreplace_noopt` under the call's collation:

- all of them, when the server's encoding is not UTF-8, where the
  crate's answers are not the core's; when the call has no collation,
  where the core raises its error; while the core's function has
  computed fewer rows of the entry than the setting says; and when the
  crate refused the pattern;
- a word with a string longer than 268 435 454 bytes, which the core
  refuses with its error, as above;
- a word of 64 rows whose results pass a gigabyte together, the most
  one allocation holds.

The step stays in the batch node, so the rest of the query keeps its
batches.

## The check of builds with assertions

In a build with assertions, the step computes each selected row that
is not `NULL` again with the core's function and compares the bytes; a
difference raises an internal error that names the row. A string that
is not valid UTF-8 or holds a zero byte, which a Parquet column that
trusts its bytes can give, is not compared: the core stops at a zero
byte, and the crate promises the core's answer for neither. The check
works as the sort's and the key dictionary's do (`nodes/sort_topn.c`,
`nodes/agg_keydict.c`). CI builds PostgreSQL with assertions, so every
suite and every random query of `tessera-crosscheck` checks each row
the crate computes.

## Bounds and interrupts

Under the rules of bounded calls, `.github/entry-points.txt` gives
`tess_regex_compile` and `tess_regex_free` the class `constant`, one
pattern a call, and `tess_text_regexp_find` and
`tess_text_regexp_write` the class `batch`. The work on each value
rests on the accepted bound A4, one value of a row, which covers a
regular expression of `pg-regex` over it, the string that replaces its
match, and the compiling of its pattern within the crate's limits. The
node checks for interrupts once a batch, as for LIKE.

The reason of A4 for comparisons and LIKE does not carry over: the
core's comparison and its LIKE check nothing inside a value, while its
engine of regular expressions checks while it compiles and while it
walks. The crate's calls have no place to stop and resume, so the
bound is accepted as a cost. Its size: a value of up to 256 MB, longer
ones going to the core. Query 29's pattern walks such a value about
twice where its host is the whole of it, half a second; a pattern of 32
groups walks it up to some 190 times, some 50 s at a nanosecond a step.
Compiling takes up to a tenth of a second, some 400 million cycles,
past the 40 million that the rules call long; it happens at most once
a pattern each time the pattern enters the cache. A backend that
cannot be stopped while a pattern compiles is accepted for that tenth
of a second.

## Where the code lives

`tessera-capi` depends on `pg-regex`; `tessera-kernels` does not. The
Parquet reader depends on `tessera-kernels` for LIKE, so its build does
not take the crate's automata. The C side is a file of its own,
`kernels/regexp.c`: the registration, the cache, the core's function
where the crate does not apply, and the check of builds with assertions;
`kernels/text.c` keeps the other text functions, and the string helpers
both use are shared through `kernels/internal.h`. The crate's own
forecast named this use: entry points of Tessera's C API over its calls.
The crate gained one thing for it, the memory a compiled pattern and a
replacement hold, which a cache bounded by memory needs and only the
crate can tell.

The batch function is a capability of its own, `regexp-functions`,
named for the functions of regular expressions that can follow it:
its results, its errors, its entry points and a cache that outlives a
query are more than the bytes of a string column that `string-bytes`
describes, which gains only the function in its list of functions over
the bytes form.

## Memory

The compiled patterns are memory of Rust's allocator, kept for the
process outside PostgreSQL's memory contexts, as the Parquet reader
keeps its files' footers: bounded by the cache's 64 MiB, and each by
the crate's limit of 4 MiB of automata. `tess_regex_compile` returns a
value the caller owns until it frees it with `tess_regex_free`. That
departs from the rule of `docs/kernels.md` that an entry point owns
nothing and allocates nothing and that the library keeps nothing
between calls; the document states the exception.

Compiling allocates through Rust's allocator, which aborts the process
when memory runs out, where PostgreSQL's raises an error; PostgreSQL
then restarts every process of the cluster. The crate's limits bound
what it asks, some 21 MiB at most while it builds, and it happens once a
pattern each time the pattern enters the cache. The calls over a batch
take nothing, which a test of allocations shows, as the crate's own
does.

Refused: a global allocator of the library over PostgreSQL's `palloc`.
Rust's allocator must serve any thread and `palloc` serves one, so the
library would rest on a rule that nothing checks, that no code of Rust
allocates off the backend's thread; and an object of Rust could
outlive the memory context it came from.

## What it gained

Counted on an Apple M5 Pro with PostgreSQL 19 built for release,
cycles deciding, instructions beside them.

- The family `regexp` of `bench/pg`, 200 000 strings, against the same
  family before the batch function, the medians of two rounds:
  query 29's key took 0.038 of the cycles, some 400 a row for the whole
  case against 10 500; the host by `^https?://([^/]+)` 0.102; `[0-9]+`
  by `#` over short strings 0.445; 40 patterns that take turns, given
  by a nested loop, 0.069. A pattern the crate refuses, which the core's
  function computes in both, took 0.997 against its control's 0.992;
  the controls of the five cases moved from 0.992 to 1.003.
- Query 29 over `hits.parquet`, 100 million rows, serial: 103.8
  billion cycles and 411.6 billion instructions with Tessera, 23.1 s;
  pg_duckdb 157.0 billion cycles and 1 038.7 billion instructions,
  35.9 s. Tessera takes 0.66 of pg_duckdb's cycles, where the query ran
  past the timeout of 60 s before.
- Over the whole file, query 29 gives the core's answer with Tessera,
  and pg_duckdb the same answer under its own rule for a newline. Over
  ten of its partitioned files, a build with assertions checked every
  row the crate computed against the core's function.

## What we decided not to do

- **The other forms and functions of regular expressions**: the flags,
  the forms with a start and a count, `regexp_match`, `regexp_like`,
  `~` and the rest. Each needs answers the crate does not give yet,
  such as every match of a string for the flag `g`, and its own corpus
  of the core's answers.
- **A clause of a regular expression checked by the Parquet source.**
  The reader would depend on `pg-regex`, which the contract's rule "The
  automata in one library" forbids.
- **A handle kept in the call of a batch function**, as above.
- **A check for interrupts inside a value**: the crate's call has no
  place to stop and resume, and the bound is accepted.
- **A count on x86-64**: the counts are of the M5 Pro, as the crate's
  were.

## Files

- `kernels/regexp.c`: the batch function, its cache, the core's
  function where the crate does not apply, and the check of builds
  with assertions.
- `kernels/internal.h`, `kernels/text.c`: the string helpers the text
  functions share.
- `kernels/int.c`, `kernels/Makefile`: the function registered at the
  module's start, and the file built.
- `include/tessera/text.h`: the declarations of the entry points.
- `crates/tessera-capi/src/c/regex.rs`,
  `crates/tessera-capi/Cargo.toml`: the entry points and the dependency
  on the crate.
- `nodes/module.c`: the setting of the rows before a pattern is
  compiled.
- `.github/entry-points.txt`: the classes of the entry points and the
  bound they rest on.
- `.github/workflows/ci.yml`: the test of allocations and the check of
  the crates that depend on the crate.
- `docs/kernels.md`, `docs/function.md`, `docs/nodes.md`,
  `docs/limitations.md`, `docs/parquet.md`: the guides that name the
  function, its exception of memory and its setting.
- `tools/pg-regex-check/src/count.rs`: the count of compiling.
- `bench/pg/regexp.sql`: the family of the count.
- `openspec/specs/regexp-functions/contract.md`: the rules of the
  part's build.

## Tests

- `crates/tessera-capi/tests/text.rs`: the four entry points over a
  word in the bytes form and as `Datum` values, rows not selected,
  `NULL` and compressed values, the second word of a mask, a refused
  pattern, a pattern that is not UTF-8, a scratch area and a buffer
  too short; under Miri too, with small patterns, as CI runs every
  test of the crate under Miri.
- `crates/tessera-capi/tests/regexp_alloc.rs`: no allocation in a find
  and a write, under `--cfg count_allocations`, as the crate's own
  test.
- `test/tessera_kernels_module_test.c` and
  `test/sql/kernels_module.sql`: the step over a column of 200 rows,
  four words, until each pattern passes the setting's rows, against the
  core's function; then, with the bound lowered for the test, patterns
  whose entries are made first and gain their compiled values after,
  past the bound; and the counts of the cache: its memory within the
  bound, the patterns compiled and refused, and the rows the crate
  computed. The kernels' module keeps these counts in its production
  code and gives them, and lowers its bound, by functions of its library
  that the test module reaches with `load_external_function`, as no
  module of Tessera links another. So a fault that leaves every row to
  the core's function fails a test, which a comparison of results alone
  would not show.
- `test/sql/types.sql`, over a table's `Datum` values, and
  `test/sql/source_scan.sql`, over the test source's bytes form: the
  spec's scenarios, Tessera on against off; many patterns in turns in a
  session; a pattern given by a parameter that changes between
  executions; a long compressed value. The suites set the setting to 1
  and compute each pattern over a first batch before the rows under
  test, so that the crate computes those rows and the check of builds
  with assertions compares them; one case keeps the default and shows
  the core's function computing the first rows.
- `test/sql/parquet.sql`: `regexp_replace` among the functions of a
  Parquet column.
- `tools/tessera-crosscheck`: its runs with Tessera on set the setting
  to 1 and draw `regexp_replace` with patterns of the crate's forms,
  one it refuses, and replacements with and without references to
  groups, in the random queries of CI and of the nights.
- The check of every row in builds with assertions, over all of these.
