# Tasks

## 1. The proposal and the boundary

- [x] 1.1 The proposal: proposal, the spec's delta, design and tasks.
  Check: `openspec validate parquet-copy-parallel --strict`,
  `.github/scripts/check-specs.sh`.
- [x] 1.2 Move the writer's C entry points out of
  `crates/tessera-parquet/src/c.rs` into `src/c/write.rs`, a move
  alone. Check: `make rust-check`, `make`,
  `.github/scripts/check-entry-points.sh`.
- [x] 1.3 The forecasts: `parquet-copy`'s forecast of parallel workers
  names the plan's rewrite and Tessera's setting; `parquet-fdw`'s says
  that the reader and the writer share the crate and the module, each
  in modules of its own. Check: `.github/scripts/check-specs.sh`.

## 2. The writer in Rust

- [x] 2.1 The writer of fragments: each group closed as a fragment of
  exactly one group, a portion split where it would pass the count of
  rows, the dictionary chosen once for all of a writer's fragments;
  tests of a fragment read back as a file of one group, of a portion
  across the count of rows, and of the scenario "One choice of
  dictionaries for a process's groups". Check: `make rust-check`.
- [x] 2.2 The counter of ranges over shared memory: its `#[repr(C)]`
  layout with constant assertions, the reservation by compare-and-swap
  with checked arithmetic, its tests; the loom model, with
  `tessera-parquet` in `make rust-loom` and in CI's loom job; Kani's
  proof of a reservation; the scenarios "Ranges
  reserved by several processes" and "A range at the edge of the
  format". Check: `make rust-check`, `make rust-loom`,
  `cargo kani -p tessera-parquet`.
- [x] 2.3 The merger: a tail read with the fragment's length and both
  page indexes, its schema checked, its offsets moved and checked inside
  the body, the groups sorted by place and their ranges checked, the
  footer written through a `TrackedWrite` that first drops the bytes
  before it, the limits of groups and of the footer; Kani's proof of a
  moved offset; tests that merge fragments of several writers and read
  the file back by the crate's reader and by the `parquet` crate's
  reader, page indexes compared, a base past 4 GiB, a schema refused,
  pieces of a tail that do not join, and the scenario "The limits of the
  whole file"; the contract's rule "One range for each group", checked
  by the loom model, both proofs and the merger's test of the ranges.
  Check: `make rust-check`, `cargo kani -p tessera-parquet`,
  `.github/scripts/check-specs.sh`.
- [x] 2.4 The C entry points of the writer of fragments, the merger and
  the counter, in `src/c/write.rs` and
  `parquet/tessera_parquet_writer.h`, with their classes in
  `.github/entry-points.txt`, and their tests under Miri, the counter's
  over a buffer of bytes. Check: `make rust-check`, `cargo miri test -p
  tessera-parquet --lib c::tests`, `make`,
  `.github/scripts/check-entry-points.sh`.

## 3. The module

- [x] 3.1 The temporary file keeps `0600` until it is whole and gets its
  bits before it is made durable, for the copy by the backend alone too;
  `docs/parquet.md` and the section on the bits of
  `openspec/specs/parquet-copy/design.md` say so. Check: `make
  installcheck` on PostgreSQL master (scenario "A file replaced").
- [ ] 3.2 The packing of rows into portions made one piece that the
  receiver and a node both use, no change of behavior. Check: `make
  installcheck` on master.
- [ ] 3.3 The choice of a plan: a query with `ORDER BY` planned as
  now; the others in a nested level of settings, Tessera's setting off
  where it is defined and, for a table, the cost of a row through a
  `Gather` at 0; a plan that does not qualify planned again with the
  session's settings; the suite's test function telling whether a copy
  qualified; the scenario "Plans written by the backend alone". Rows
  still written by the backend alone. Check: `make installcheck` on
  master, `.github/scripts/check-specs.sh`.
- [ ] 3.4 The write node and the plan's rewrite: the node's id, its
  shared piece, the participants' fragments and bodies, a worker's open
  of the file (no link followed, no pipe waited on, the device and inode
  checked through the descriptor, `55000`), the tails in pieces and the
  backend's `NULL` tuples, the receiver of tails and the merger in the
  backend, the count of rows, the detail without a row;
  the test function's counts of workers and groups; the scenarios "A
  table written by workers, its query by the backend", "No worker
  started", "A table, a partitioned table and row security", "An empty
  result in parallel", "The bits given before the rename", and the error
  and the cancel at an injection point of a worker's write of "An error
  or a cancel in a worker"; the expected files of each core;
  `docs/parquet.md`. Its message says why it is not split: the node, the
  rewrite and the receiver work only together. Check: `make
  installcheck` on master, CI's suites on PostgreSQL 19 and 18,
  `.github/scripts/check-specs.sh`.
- [ ] 3.5 The injection point before a worker's open of the file and
  the third case of "An error or a cancel in a worker": the file
  replaced by a rename there, `55000`. Check: `make installcheck` on
  master.

## 4. Measurement and reviews

- [ ] 4.1 The family `copy` of `bench/pg`: the large cases, the case
  just above the core's floor and the settings of workers; the counts
  of cycles of all processes, then the times, against the copy by the
  backend alone, recorded in `docs/benchmarks/` as `docs/measuring.md`
  says. Check: the thresholds of the measurement plan.
- [ ] 4.2 The findings of the reviews by Codex and Fable, fixed or
  placed. Check: what each fix names.

## 5. Close

- [ ] 5.1 Close the change: the specs, the design into
  `openspec/specs/parquet-copy/design.md`, the roadmap's entries
  `parquet-copy-parallel` and `parquet-writer-boundary` removed, what is
  left as entries. Check: `.github/scripts/check-specs.sh`.
