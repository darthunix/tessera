# Tasks

"The Greengage suites" below are `make installcheck
PG_CONFIG=<greengage>/bin/pg_config` on the demo cluster
(`docs/greengage.md`, "Testing"); "the PostgreSQL suites" are `make
installcheck` on PostgreSQL master with every expected file kept.

## 1. The base

- [x] 1.1 The tools measure index plans on a running Greengage cluster:
  `cargo tpch --attach` with `--schema indexed`, heap and
  append-optimized tables, and `bench/pg/run.sh` measuring its
  families `index` and `indexjoin` on a running cluster of the family,
  whose server the caller restarts, their setup in SQL that
  PostgreSQL 12 and Greengage accept, their answers compared between
  the modes; the family `index` gains the design's cases of
  append-optimized tables; `bench/pg/README.md` and
  `bench/tpch/README.md` say how. Checks: `make rust-check`; `cargo
  tpch check --attach 7400 --schema indexed --storage heap`, without
  and with `--gporca on,off`; both families on the demo cluster and on
  a temporary PostgreSQL master cluster.
- [ ] 1.2 The base of the measurement plan on the demo cluster, before
  any code of the change: the census of index nodes in TPC-H's plans
  with indexes under both planners, the times of Tessera on and off,
  and the families `index` and `indexjoin`, kept in `docs/benchmarks/`
  as `docs/measuring.md` says. Checks: the runs' answers match the
  published ones; `.github/scripts/check-specs.sh`.
- [ ] 1.3 The probe of lookups on PostgreSQL 12, on a branch that is
  never merged: the lookup mode compiled below 18 and offered on the
  family for replicated inner tables, forced; `indexjoin`'s samples
  timed against the core's nested loop on the demo cluster, the record
  kept in `docs/benchmarks/`. Where no lookup is faster than the loop,
  group 3 stops and the maintainer decides. Checks: the family's
  answers; `.github/scripts/check-specs.sh`.

## 2. The index modes on PostgreSQL 12

- [ ] 2.1 A partial index read by the index alone on PostgreSQL master,
  where the mode exists today: `test/sql/index.sql` reads one whose
  predicate implies a clause on a column the index lacks. Where the
  node's filter asks the index for that column, the filter takes only
  the clauses the index's predicate does not imply, as the core's
  index-only scan, in this commit. Checks: the PostgreSQL suites, on
  PostgreSQL 19 and 18 in CI.
- [ ] 2.2 The index and index-only modes of `TessHeapScan` on cores
  before 18: the planner offers them on every core, a path's rows
  divided on the family as the core divides a distributed table's;
  the scans begin without instrumentation below 18;
  `ScanDirectionCombine` in `include/tessera/compat.h`. A new suite
  `test/greengage/sql/index.sql` reads heap tables by an index, by an
  index alone and by a partial index alone, at the top of a query and
  on a nested loop's inner side, read again. Checks: the PostgreSQL
  suites; the Greengage suites; `.github/scripts/check-greengage.sh`.
- [ ] 2.3 The bitmap mode on cores before 18: the node's own iterator
  over the bitmap, the page handed to the table by
  `table_scan_bitmap_next_block`, pages without a visible tuple passed,
  every row of a page counted, the exact and lossy pages counted by the
  node, the iterator ended on a rescan and at the end; a bitmap with an
  index of Greengage's bitmap access method left to the core under a
  `TessPack`. `index.sql` reads by a bitmap, by bitmaps combined by
  `AND` and `OR`, by a lossy bitmap and by Greengage's bitmap index,
  and marks the scenarios "Heap tables by an index and by a bitmap"
  and "Greengage's bitmap index". Checks: as 2.2;
  `.github/scripts/sanitizer-sites.sh` with its list of sites for the
  new code.
- [ ] 2.4 Append-optimized tables by row and by column, with deleted
  rows, read by a bitmap and by an index alone under both planners:
  the core's scans under a `TessPack`, with the scenario
  "Append-optimized tables by an index" marked in `index.sql`. Checks:
  the Greengage suites.
- [ ] 2.5 `docs/greengage.md` and `docs/limitations.md`: the index
  modes on Greengage, what stays the core's. Checks:
  `.github/scripts/check-specs.sh`.
- [ ] 2.6 The measurement after the port: TPC-H with indexes under the
  PostgreSQL planner and the family `index`, against the base, with
  the threshold of the design; the append-optimized tables timed as
  the design says, and an entry of the roadmap or of
  `docs/hypotheses.md` with the numbers and the decision. Checks: the
  answers match; `.github/scripts/check-specs.sh`.

## 3. The join's lookups on Greengage

The group runs only where the probe of 1.3 found lookups faster than
the core's nested loop.

- [ ] 3.1 The lookup mode on cores before 18: its scan begins without
  instrumentation and keeps no count of index searches; no plan
  changes, as the family offers no lookup yet. Checks: the PostgreSQL
  suites; the Greengage suites; `.github/scripts/check-greengage.sh`.
- [ ] 3.2 The lookup's model on a core before 17: a descent for every
  distinct key of a batch that is not NULL. Checks: the PostgreSQL
  suites; the Greengage suites.
- [ ] 3.3 Lookups on the family: the join placed by the core's
  constructor of a nested loop over the core's parameterized inner path,
  the join's order none, the lookup scan's path built from a private
  copy of that path, the lookup offered only where a nested loop comes
  back over the inner path as it was given, no lookup over an outer
  table partitioned by the join key, and the join's own pruning counted
  on only without a lookup. `test/greengage/sql/join.sql` sizes its
  tables so that the core keeps a parameterized path of the inner table,
  runs a lookup of a key with many rows under a small `statement_mem`,
  and marks the scenarios "A replicated inner table", "An inner table
  distributed by the join key", "An inner table distributed by another
  key", "Joins without a lookup" and "A lookup on one segment", the last
  by the segments of its slice. Checks: the PostgreSQL suites; `make
  crosscheck`; the Greengage suites;
  `.github/scripts/check-greengage.sh`.
- [ ] 3.4 `docs/greengage.md`, `docs/limitations.md` and
  `docs/costs.md`: the lookups on Greengage, their placement and their
  model before PostgreSQL 17. Checks: `.github/scripts/check-specs.sh`.
- [ ] 3.5 `lookupcost` on a running cluster of the family, its counts
  of descents taken from the samples' keys where the coordinator gets
  none, with samples of keys repeated within a batch; the defaults of
  the lookup's prices on a core before 17 fitted on the demo cluster.
  Checks: the family on the demo cluster and on a temporary PostgreSQL
  master cluster, the prices of PostgreSQL master unchanged; the
  Greengage suites.
- [ ] 3.6 The measurement of lookups: `indexjoin` on the demo cluster
  against the base, with the threshold of the design, each lookup's
  plan in the report. Checks: the family's answers;
  `.github/scripts/check-specs.sh`.

## 4. GPORCA's index plans

- [ ] 4.1 GPORCA's `Index Scan`, `Index Only Scan` and `Bitmap Heap
  Scan` of a heap table, as the input of a node of Tessera, become
  `TessHeapScan` in their modes, built from the finished plan by the
  scan's builder, the filter of an index-only scan in a `TessFilter`
  above; a bitmap of Greengage's bitmap index and a scan of an
  append-optimized table stay under a `TessPack`.
  `test/greengage/sql/orca.sql` marks the scenario "Heap tables by an
  index under GPORCA". Checks: the Greengage suites; the PostgreSQL
  suites.
- [ ] 4.2 GPORCA's index nested loop, inner or left, over a heap table's
  btree index by a column of the outer side, where nothing above reads
  it in order, becomes a `TessHashJoin` in lookup mode: the loop's
  parameters replaced by the outer columns, the conditions that decide a
  match apart from those that filter the join's rows, the equality kept
  for a hashed key, the key's rows bounded by the table's statistics.
  `orca.sql` marks the scenarios "An index nested loop" and "Index
  nested loops the core keeps". Checks: as 4.1;
  `.github/scripts/check-greengage.sh`.
- [ ] 4.3 GPORCA's dynamic index, index-only, bitmap and foreign scans
  under a `TessPack`: `test/greengage/sql/orca_partition.sql` marks
  the scenario "Dynamic scans by an index". Checks: the Greengage
  suites.
- [ ] 4.4 The `Append` GPORCA puts over a table with foreign
  partitions becomes a `TessAppend` built from the finished plan, its
  branches a `TessDynamicScan` and a `TessPack` over the dynamic
  foreign scan. `orca_partition.sql` marks the scenario "A table with
  foreign partitions". Checks: as 4.1.
- [ ] 4.5 `docs/greengage.md`: GPORCA's index plans, what stays the
  core's. Checks: `.github/scripts/check-specs.sh`.
- [ ] 4.6 The measurement under GPORCA: TPC-H with indexes, Tessera on
  against GPORCA alone, with the threshold of the change
  `greengage-gporca`. Checks: the answers match;
  `.github/scripts/check-specs.sh`.

## 5. Close

- [ ] 5.1 Close the change after the change `greengage-gporca` has
  closed, once the maintainer approves the outcome: `openspec
  archive`; `openspec/specs/greengage/design.md` takes the decisions;
  the contract's forecast "Index paths" says how the port went; the
  roadmap loses `greengage-index-paths` and gains entries for what is
  left: a dynamic scan read by an index, lookups in partitioned and
  append-optimized tables, the count of index searches on a core
  before 18, and the bitmap's walk below 18 beside the forecast.
  Checks: `.github/scripts/check-specs.sh`.
