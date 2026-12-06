# Proposal

## Why

`COPY ... TO ... (FORMAT parquet)` of the module `tessera_parquet`
works in the backend alone. A plan of its query may already scan in
parallel, but every row then comes back to the backend through the
core's tuple queues, and the backend alone converts the rows to Arrow,
encodes, compresses and writes them. On a table of integers the
profiles of the copy family put 44 to 57 per cent of a statement in the
conversion and the encoders and 21 to 35 per cent in the scan, all in
one process; only the file's writes, 2 to 6 per cent, need one process.
A large table is written at the speed of one core, while DuckDB, through
pg_duckdb, writes a Parquet file with several threads.

The change takes up the roadmap's entry `parquet-copy-parallel`. On
2026-12-05 the maintainer chose PostgreSQL's processes over threads in
a backend. On 2026-12-06 he chose the way below: each process writes its
own groups into the file, and only their footers travel. Every part of
the new code that two processes share is checked by a loom model and
Kani's proofs.

## What Changes

- **A write node under the core's Gather.** When the plan of a copy has
  the core's `Gather` at its top, the module puts a node of its own
  between the `Gather` and its input. `Gather` is the core's node that
  starts the parallel workers and collects what they return. In each
  process that runs the part under the `Gather`, each worker and the
  backend, the node reads that process's rows, packs them into portions
  as the backend does now, and encodes groups of rows of its own. The
  share of the table each process reads, the partitions, row security,
  Tessera's scans, and the errors and cancels of workers all stay the
  core's and Tessera's, as in any parallel query.
- **Each process writes its own groups.** A process that closes a group
  takes a range of the temporary file through a counter in the
  statement's shared memory. It writes the group's column chunks there
  through PostgreSQL's functions of files, and sends the backend only
  the group's description, its page indexes and footer, in pieces of
  32 KiB, with the place of its range. The backend moves the offsets of
  each description to the group's place in the file, checks that the
  ranges cover the file without a gap or an overlap, and at the end
  writes the one footer that names every group. Then it syncs the file
  and renames it over the target, as now. The temporary file keeps the
  mode `0600` until then, so that workers may open it for writing
  whatever bits the file it replaces gives its owner, and gets those
  bits before the rename.
- **When.** A table's query is planned so that the core may choose a
  parallel plan for it: the cost of moving a row through the `Gather`
  is taken as zero, since only a description a group moves. A query is
  planned at the session's costs. Both are planned without Tessera's
  `TessGather` in place of the core's `Gather`. A query with `ORDER BY`
  is planned as now and written by the backend alone, in the order of
  its rows; a plan whose top is not a `Gather` of this shape is planned
  again with the session's settings and written by the backend alone,
  as now. The number of workers is the core's choice under its
  settings, such as `max_parallel_workers_per_gather`; no new
  setting.
- **What does not change.** The rows, columns, types and values written,
  the faults refused with their SQLSTATE, the count `COPY` reports, the
  file replaced as a whole, and the limits of a file (32,768 groups and
  a footer of 4 GiB) are those of a copy by the backend alone. The order
  of a table's rows, which no copy promises, and the count and size of
  the groups may differ: each process closes its own last group.
- **The writer.** `crates/tessera-parquet` gains a writer of single
  groups, each with its own footer, and a merger of footers that moves
  their offsets and writes the file's footer. Each process chooses a
  column's dictionary once, from the first portion it takes. The
  writer's C entry points move out of the file of the reader's entry
  points into a module of their own, before any is added.
- **Checks of what processes share.** The counter that hands out ranges
  lives in Rust over the statement's shared memory and moves by
  compare-and-swap with checked arithmetic. A loom model runs it in
  the orders of several processes it explores within its bound, one of
  them failing: no two ranges
  overlap, a refused range changes nothing, and the ranges cover the
  file without a gap. Kani proves the arithmetic of a range and of an
  offset moved: no wrap, a refusal exactly past the format's limit, and
  each offset moved at its exact place, its whole page inside its
  group's range. Miri runs the C entry points over the shared layout.
- **The boundary of the module.** The roadmap's entry
  `parquet-writer-boundary` asks whether the module and its crate still
  hold one part or two before the next change adds to them. The design
  answers it: one crate and one module, since a shared library links
  one Rust library and the module is preloaded once. The writer's entry
  points get their own module of the crate, and the forecast of
  `parquet-fdw`'s contract is corrected.
- **Measurement.** The copy family of `bench/pg`, on tables large enough
  for workers: time with 0, 2 and 4 workers, and the cycles of all
  processes together, counted by `pg_pmu`, against the copy by the
  backend alone.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `parquet-copy`: new requirements on when a copy is written in
  parallel, on a copy written so, and on the state its processes share
  in shared memory. The requirement on the rows copied says how the
  order of a query's rows is kept. The requirement on the file's layout,
  which held two topics and seven scenarios, becomes two: the groups and
  the limits of a file, where each process closes its own groups, and
  statistics, codecs and dictionaries, where each process chooses its
  own dictionaries. The requirement on the file replaced as a whole
  gives the temporary file its bits before the rename, not before its
  first byte.

## Impact

- **Capabilities:** `parquet-copy` (spec, design and contract: a rule
  for the ranges that processes share, and its forecast); `parquet-fdw`
  (its contract's forecast). The roadmap's entries
  `parquet-copy-parallel` and `parquet-writer-boundary` leave the
  roadmap when the change closes.
- **SQL:** no new statement, option or setting. A copy may now run
  parallel workers, under the core's settings of parallel query.
- **Headers:** none in `include/tessera`. The module's own header
  `parquet/tessera_parquet_writer.h` gains the entry points of the
  writer of single groups, the merger and the shared counter.
- **Code:** `parquet/copy.c` and a new file of the write node in
  `parquet/`; `crates/tessera-parquet` (the writer of single groups,
  the merger, the shared counter, the move of the writer's entry
  points); `.github/entry-points.txt`; the loom run of the Makefile and
  of CI gains `tessera-parquet`.
- **Suites:** `test/sql/parquet_copy.sql` (a copy in parallel, its
  scenario on groups pinned to the backend),
  `test/sql/parquet_cancel.sql` (a cancel while workers write); the
  family `copy` of `bench/pg`.
- **Dependencies:** `loom` for `tessera-parquet`, under `cfg(loom)` as
  in `relhash` and `relspill`. Nothing else.
