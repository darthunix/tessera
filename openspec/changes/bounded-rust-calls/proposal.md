# Proposal

## Why

PostgreSQL ends a query that a user cancels, or that passes
`statement_timeout`, at the next check for interrupts,
`CHECK_FOR_INTERRUPTS()`. Tessera's C code checks between its calls of
the Rust kernels and at the turns of its long loops. Some of those
calls and loops work on a whole input in one go, so a cancel waits for
all of it. A reading of the code on 2026-11-28 found these:

- `tess_sort` sorts every item held in memory in one call. A sort of 2
  million items takes 24 ms, by a comment in `tessera-kernels`, so a
  sort at a `work_mem` of a gigabyte, some 25 million rows, holds a
  cancel for several hundred milliseconds to more than a second, and
  longer at a larger `work_mem`. PostgreSQL's own sort in memory checks
  in the scans of its partitioning: here Tessera is worse than the
  core.
- `tess_sort_items`, which writes an item for every record before the
  sort, and `tess_table_clear_key`, which clears a key of every record
  when a sort gives up abbreviated keys, pass over every row of the
  sort.
- `tess_table_regrow` zeroes a new index and links every group again,
  up to `hash_mem`. The core checks after each chunk when it grows its
  buckets; Tessera does not.
- `tess_table_bloom` and `tess_table_try_build_bloom` fill a join's
  Bloom filter from every record of the built table, the shared one by
  one participant for all of them.
- Loops in C without a check between their turns: the remaking of a
  top-N heap, the groups of ties of a sort, the open and the finish of
  a spill's files, the walk of a shared join's partitions, and the
  checks over a Parquet table's files and row groups.

None of these waits has been measured: the numbers above come from the
algorithms and the bounds. The first task measures them, before any
code. The roadmap's entry `bounded-rust-calls` takes this up.

## What Changes

- **A map of the regions.** The design lists every region whose work
  between two checks grows with its input, in Rust and in C, and cuts
  each, or accepts it for one reason of a closed list, such as zeroing
  memory in one go as the core does, or one unit of a Parquet file. A
  list of every C entry point of the Rust libraries, with the class of
  its work, becomes a file that CI checks against the symbols the built
  libraries define.
- **One mechanism of pieces.** A call over a whole input works in
  pieces of a fixed size, and keeps its place in a state the caller
  holds in its own memory. After a piece it reads PostgreSQL's flag of
  a pending interrupt, `InterruptPending`, through a pointer the caller
  passes; when the flag is set it returns, and the caller checks for
  interrupts and calls again. A call with a sound state and work left
  always does a piece first, so a flag that stays set while interrupts
  are held off cannot keep the work from ending. Rust never calls
  PostgreSQL.
- **The calls in pieces.** `tess_sort` becomes a sort in pieces, an
  introsort with its own stack of ranges and a resumable heapsort as its
  fallback, which hands ranges of at most a few thousand items to the
  standard library's sort; no runs and no merge. `tess_sort_items`,
  `tess_table_clear_key`, `tess_table_regrow` and the two Bloom filters
  work a chunk, or a fixed number of bytes, a piece. Their entry points
  change: **BREAKING** for C callers of `tessera/kernels.h`,
  `tessera/table.h` and `tessera/sort.h`, which are Tessera's own.
  The kernels' ABI versions stay at 0, as `docs/bridge.md` says of a
  development ABI.
- **Turns in the C loops.** Each C loop of the map checks for
  interrupts at every turn, through the nodes' turn, which moves to a
  header of the runtime so that the spill code and the Parquet module
  take it too.
- **Proofs.** Kani proves the driver of the pieces, and, for any input
  within its bounds and any moment a pending interrupt is seen: that a
  call with a sound state and work left does at least one piece and the
  work ends; that the pieces of a pass give the result a model of the
  pass says; that the sort ends
  sorted and with its items a permutation, its stack bounded. A loom
  model shows that no participant of a shared join finds a Bloom filter
  ready before the one that builds it in pieces is done. What a proof
  cannot reach is named, with what checks it instead.
- `crates/relhash`, a crate meant for use outside Tessera, gains the
  resumable forms of its passes over a whole table.

Not in this change, with the reasons in the design:

- Pieces inside one row group of a Parquet file, which one call reads:
  a change of its own.
- The walk of one bucket's chain, one long value in a comparison or a
  LIKE, and the growth of the core's own `simplehash` tables: bounded
  for each row, or the same as in the core. The chains of buckets stay
  so by the maintainer's decision.

## Capabilities

### New Capabilities

- `bounded-calls`: every C entry point of the Rust libraries has a
  bound on the work of one call; the protocol of the calls in pieces
  and of the flag of a pending interrupt; the sort in pieces; a cancel
  during long work ends the query within a piece or a turn.

### Modified Capabilities

- `hash-table`: the entry points of `tessera/table.h` that pass over a
  whole table (regrow, clear a key, the Bloom filter, the shared
  filter's build) work in pieces.
- `relhash`: the crate's passes over a whole table gain resumable
  forms, each piece bounded.

## Impact

- Capabilities: `bounded-calls` (new), `hash-table`, `relhash`.
- Public headers: `include/tessera/kernels.h`, `table.h`, `sort.h`,
  `kernel_ops.h`, the comments of `runtime_rows.h` and
  `runtime_spill.h`, whose calls can now raise a cancel in the middle
  of their work, and a new header of the runtime,
  `include/tessera/runtime_loop.h`; the crate API of `relhash` and its
  snapshot, `openspec/specs/relhash/public-api.txt`.
- Code: `crates/tessera-core` (the driver), `crates/tessera-kernels`
  (the sort), `crates/relhash`, `crates/tessera-capi`; in C
  `runtime/rows.c`, `runtime/spill.c`, the sorts, groupings and joins
  of `nodes/`, `runtime/expr.c`, and `parquet/files.c`, `scan.c`,
  `analyze.c`, `node.c`, `fdw.c` and `options.c`; the order of values
  that `tess_parquet_test` asks, in
  `parquet/tessera_parquet_reader.h` and `crates/tessera-parquet`.
- Checks: Kani proofs in CI's job `kani` for `tessera-core`,
  `tessera-kernels` and `relhash`; the loom model of the shared filter;
  a new CI check of the list of entry points; the suite
  `interrupt_loops` and the Parquet suite `parquet_cancel`, and the
  suites `table`, `rows` and `kernels_module` of the changed C test
  modules, on PostgreSQL master, 19 and 18.
- Settings and SQL: no setting changes; results and plans stay the
  same. A cancel is answered sooner.
- Speed: the sort is a hot path, and the passes touch hot loops of
  `relhash`, so the design has a measurement plan.
