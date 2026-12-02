## Why

ClickBench's query 29 groups by `REGEXP_REPLACE(Referer,
'^https?://(?:www\.)?([^/]+)/.*$', '\1')`, over the 81 million rows of
`hits.parquet` whose `Referer` is not empty. Tessera has no batch
function of `regexp_replace`, so its projection calls the core's
function a row, over `Referer` read as `Datum` values. On 2026-11-30
the query took 178.5 s with Tessera on, some 800 billion cycles,
against pg_duckdb's 156.5 billion; a profile put 87 per cent of it in
the core's function, some 8 600 cycles a row, and 3.3 per cent more in
making the `Datum` values it reads. The rest of the query is about 75
billion cycles, so the function has about 1 000 cycles a row to bring
the query level with pg_duckdb.

The crate `pg-regex`, now in the workspace, gives the match and the
groups PostgreSQL gives for the patterns of its forms, and writes the
string `regexp_replace` returns, over a batch of strings, with no
memory taken by a call. Counted over the first million of those values,
it takes 2.77 cycles a byte for Q29's pattern, the match and the
replacement together, some 240 cycles a string. Nothing in Tessera
calls it yet. The change takes up the roadmap's entry
`regexp-replace-batch`; it is work on speed, so it comes with a
measurement plan.

## What Changes

- A batch function of `regexp_replace(text, text, text)` whose pattern
  and replacement are not columns: Tessera's expressions compute it
  over a batch of rows by the crate, reading the string in the bytes
  form where the input offers it, and give the core's results.
- The compiled patterns are kept for the process, in a cache bounded by
  its memory, 64 MiB, and not by a count of patterns, so that a pattern
  is compiled once and not for each batch; a setting of the bound comes
  with the roadmap's `rust-memory-quota`. The crate's API gains
  `Regex::memory_usage`, the memory a compiled pattern holds. Compiling
  a pattern allocates through Rust's allocator, within the crate's
  limits, as the maintainer decided on 2026-12-02; the calls over a
  batch take no memory of their own.
- The first 1 024 rows of each pattern are computed by the core's
  function, which compiles the pattern and raises its errors, "too
  complex" among them, at the first row it evaluates; the crate compiles
  the pattern after them, so that a compiling is paid only by a pattern
  that has cost the core about as much; the number is a setting,
  `tessera.regexp_compile_rows`, by the maintainer's decision of
  2026-12-02. A query of no row raises nothing, and a pattern that
  changes at each call costs no compiling.
- The core's function computes the rows, a row at a time inside the
  batch function, when the crate refuses the pattern, the server's
  encoding is not UTF-8, the call has no collation, where the core
  raises its error, or a string is longer than 256 MB, which the core
  refuses; a collation that is not deterministic leaves the whole
  expression to the core, as for the other text functions.
- In builds with assertions every row is checked against the core's
  function.
- The rules of bounded calls accept, beside LIKE over one value, a
  regular expression of `pg-regex` over one value and the string it
  writes: the node checks for interrupts once a batch, as for LIKE. The
  maintainer accepted this bound on 2026-11-30. Its text goes into the
  delta and the design of the open change `bounded-rust-calls`, which
  hold the rules until it closes, in a pull request of its own before
  the code (design, open question).
- Random queries of `tessera-crosscheck` compute `regexp_replace` with
  patterns of the crate's forms and one it refuses; a family `regexp`
  of `bench/pg` counts it, and `pg-regex-check` counts the cycles of
  compiling a pattern.
- The roadmap no longer lists regular expressions as decided against;
  it queues three changes after this one, by the maintainer's decision
  of 2026-12-02: `~`, `regexp_like` and `regexp_match`; the flag `g`
  and the forms with a start and a count; the flag `i` under `C` and
  `POSIX`. It gains an entry for a clause of a pattern checked by the
  Parquet source, LIKE's and a regular expression's by one mechanism.

## Capabilities

### New Capabilities

- `regexp-functions`: functions of regular expressions computed in
  batches, `regexp_replace(text, text, text)` the first: its results,
  its errors and the cases left to the core's function; the kernels'
  entry points that compile a pattern and compute a batch.

### Modified Capabilities

- `string-bytes`: `regexp_replace` joins the string functions over the
  bytes form.
- `pg-regex`: a compiled pattern and a replacement say how much
  memory they hold.

## Impact

- `crates/pg-regex`: `Regex::memory_usage` and
  `Replacement::memory_usage`, their tests, and the snapshot of the
  public API.
- `crates/tessera-capi`: depends on `pg-regex`; new entry points that
  compile a pattern, free it, find the matches of a batch and write its
  results, with their Rust tests. `tessera-kernels` and the Parquet
  reader do not depend on it.
- `include/tessera/text.h`: the declarations of the entry points.
- `kernels/regexp.c`, a new file: the registration of
  `regexp_replace`, the cache of compiled patterns, the cases left to
  the core's function and the check of builds with assertions.
- `.github/entry-points.txt`: the new entry points and their classes;
  the accepted bound of one value in the spec and the design of the
  open change `bounded-rust-calls`.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` gain
  the cases, `test/sql/parquet.sql` the function among those of a
  Parquet column, and `test/sql/kernels_module.sql` the test module's
  calls; no other expected result changes.
- `.github/workflows/ci.yml`: a test of the allocations of the calls
  over a batch, and a check that only `tessera-capi` depends on
  `pg-regex`.
- `openspec/changes/regexp-replace-batch/contract.md`: the contract of
  the new part, moved beside its spec at the close.
- `tools/tessera-crosscheck`, `bench/pg/regexp.sql` and
  `bench/pg/README.md`.
- Documents: `docs/kernels.md`, `docs/function.md`,
  `docs/limitations.md`, `docs/parquet.md`; the roadmap's lists, and its
  new entry `rust-memory-quota`, a quota of the memory Rust holds in a
  process.
- A setting, `tessera.regexp_compile_rows`, defined by the nodes'
  module with Tessera's other settings (`nodes/module.c`), in the table
  of settings of `docs/nodes.md`; no format changes.
