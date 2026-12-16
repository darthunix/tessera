# Proposal

## Why

On Greengage 7 Tessera reads a table by an index only through the
core. The heap scan's modes by an index, by an index alone and by a
bitmap are built on PostgreSQL 18's interfaces of index scans, and
Greengage's core is PostgreSQL 12, so the modes are compiled out
there. The join's lookup by an index is off on the whole Greenplum
family, Greengage's family of forks: on such a cluster each segment's
index covers only that segment's rows, and the lookup does not check
that the outer rows reach the segment where their matches lie.

The demo cluster shows what that costs (three segments; a table `f`
of 300 000 rows distributed by `id`, with an index on `k`; a table `d`
of 100 000 rows distributed by `k`, with an index on `k`):

- `SELECT sum(v) FROM f WHERE k BETWEEN 10 AND 30` with the PostgreSQL
  planner keeps the whole query with the core: a `Bitmap Heap Scan`
  under the core's two stages of aggregation. Under GPORCA the
  `Index Scan` stays the core's, read row by row under a `TessPack`.
- `SELECT count(*), sum(f.v) FROM f JOIN d ON f.k = d.k WHERE f.id <
  200` builds a hash table of all of `d`'s rows on every segment to
  join 199 outer rows, where a lookup would read about 200 keys of
  `d`'s index.

The maintainer set the scope on 2026-12-15: port the scan's modes to
the older core, bring the lookup back on the family only with a check
of where the inner table's rows are, and take the index scans of
append-optimized tables and of GPORCA's plans with it. On 2026-12-16,
after the probe of lookups on PostgreSQL 12, the maintainer left
GPORCA's index nested loop to the roadmap. The change takes up the
roadmap's entry `greengage-index-paths`, and task 4.5 of the change
`greengage-gporca`, which moves here.

## What Changes

- **The scan's index modes on PostgreSQL 12.** `TessHeapScan` reads a
  heap table by an index, by an index alone, and by a bitmap, as on
  PostgreSQL 18, on Greengage's PostgreSQL 12 too. The bitmap's pages
  are walked by the node itself where the core's table interface does
  not walk them. A bitmap built from Greengage's own bitmap index, and
  a parallel bitmap, stay the core's.
- **The join's lookup on Greengage, with a check of distribution.**
  `TessHashJoin` looks its outer keys up in the inner table's index on
  the segments only where the inner table stays where it lies: the
  core's constructor of a nested loop places the join as the core's
  own index nested loop, which never moves the inner side and brings
  the outer rows to it, moved by the join key or sent to every
  segment. Where the core cannot place the join so, the join builds
  its hash table from the inner side as today. The lookup's scan takes
  the inner table's distribution from the core's path, so that the
  core still sends a query to the segments its scans' conditions
  name. PostgreSQL 12's btree descends once for each key of a lookup,
  so a probe on a branch that is never merged first times lookups
  against the core's nested loop there; the lookups go on only where
  they win, with prices fitted for that core.
- **Append-optimized tables.** Greengage reads such a table by a btree
  index only through a bitmap or by the index alone. Both stay the
  core's under a `TessPack`, now tested; no code changes for them. A
  reader of the table's own blocks fed by the bitmap is decided by a
  measurement, not built here.
- **GPORCA's index plans.** GPORCA's scans of a heap table by an index,
  by an index alone and by a bitmap become `TessHeapScan` in its modes.
- **Task 4.5 of `greengage-gporca`.** GPORCA's dynamic scans by an
  index, by an index alone and by a bitmap, and its dynamic foreign
  scans, stay the core's under a `TessPack`, tested; the `Append` GPORCA
  puts over a table with foreign partitions becomes a `TessAppend`.
- **Left out:** a dynamic scan read by an index in batches, which needs
  `TessDynamicScan` to open an index of each partition; lookups in a
  partitioned or an append-optimized inner table; a reader of
  append-optimized blocks fed by a bitmap; the count of a lookup's
  index searches in `EXPLAIN` on PostgreSQL 12, which has no counter
  of them; GPORCA's index nested loop as a lookup, which the probe
  found slower than the core's loop on PostgreSQL 12 where a batch's
  keys do not repeat, as in TPC-H's loops under GPORCA, and which
  goes to the roadmap's entry `gporca-index-loop-lookup`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `greengage`: scans by an index and by a bitmap on the segments; the
  join's lookup by an index with its check of distribution; GPORCA's
  index scans; the dynamic index and foreign scans and the `Append`
  over foreign partitions, which move here from the change
  `greengage-gporca`.

## Impact

- **Capabilities:** `greengage` (its spec, design and contract: the
  bitmap's walk on PostgreSQL 12 is a code path of its own, not a shim
  of `compat.h`, beside the forecast "Index paths").
- **Code:** `nodes/heapscan.c` (the modes on PostgreSQL 12),
  `nodes/join_planner.c` (the lookup's placement on the family),
  `nodes/scan_planner.c` (the lookup scan's path), `nodes/gporca.c`
  (GPORCA's index scans and its `Append` over foreign partitions),
  `include/tessera/compat.h`; the change `greengage-gporca` loses task
  4.5 from its tasks and its spec delta.
- **Public headers and settings:** `include/tessera/compat.h` gains
  a shim of a core's function; the C API and the settings do not
  change, the defaults of the lookup's prices on a core before 17
  aside.
- **SQL suites:** `test/greengage/sql/join.sql`, `orca.sql`,
  `orca_partition.sql`, and a new suite `index.sql` there;
  `test/sql/index.sql` gains a partial index read by the index alone.
  The other suites of PostgreSQL 18, 19 and master keep their expected
  files.
- **Tools:** `cargo tpch --schema indexed` on an attached Greengage
  cluster; `bench/pg`'s families `index` and `indexjoin` on a running
  Greengage cluster.
- **Documents:** `docs/greengage.md`, `docs/limitations.md`,
  `openspec/roadmap.md`.
