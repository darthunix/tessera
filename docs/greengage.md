# Tessera on Greengage

Greengage 7 is an MPP fork of PostgreSQL 12: a coordinator plans a
query and sends its slices to the segments, which hold the data and run
them. Tessera builds against it from the same tree, and its nodes run
in the slices, on every segment and on the coordinator.

**Status:** experimental. Greengage 7.x from commit `1da153c0601` on,
which no release carries yet: it has the custom scans with children
([#691](https://github.com/GreengageDB/greengage/pull/691)) and the
scan of append-optimized tables
([#695](https://github.com/GreengageDB/greengage/pull/695)) that
Tessera needs. Tessera's nodes go into the plans of the PostgreSQL
planner, and into GPORCA's in place of the forms it takes.

- **Faster on the same cluster.** Queries derived from TPC-H run 2.1
  to 2.7 times faster by the geometric mean, by the storage of the
  tables, and ClickBench's 43 queries 1.6 to 3.1 times, against
  Greengage's own executor under the same planner. Against GPORCA's
  plans alone, over tables append-optimized by column, TPC-H runs 2.3
  times faster and ClickBench 1.8 times.
- **Append-optimized tables in batches.** Tessera reads the blocks of
  append-optimized tables, by row and by column, compressed too, and
  heap tables by their pages.
- **Greengage's plan, in batches.** The Motions stay where the core
  puts them, and Tessera's nodes run on both sides: an aggregation in
  two stages sends Tessera's partial values through the Motion, and a
  `DISTINCT` aggregate takes Greengage's three stages.
- **The cluster's limits hold.** Tessera's temporary files are
  workfiles of Greengage's manager, counted and limited per query as
  the core's are, and its settings reach every segment.

## See it

TPC-H's Q01, a grouping of `lineitem` append-optimized by column, on
three segments. With Tessera every node but the Motions works in
batches; without it, Greengage's own plan runs, of the same shape:

```
-- tessera.enable = on: 198 ms
Gather Motion 3:1  (slice1; segments: 3)
  ->  Custom Scan (TessSort)
        ->  Custom Scan (TessAgg)
              Partial Mode: Finalize
              ->  Custom Scan (TessPack)
                    ->  Redistribute Motion 3:3  (slice2; segments: 3)
                          ->  Custom Scan (TessAgg)
                                Partial Mode: Partial
                                ->  Custom Scan (TessFilter) on lineitem
                                      ->  Custom Scan (TessPack)
                                            ->  Seq Scan on lineitem

-- tessera.enable = off: 645 ms
Gather Motion 3:1  (slice1; segments: 3)
  ->  Sort
        ->  Finalize HashAggregate
              ->  Redistribute Motion 3:3  (slice2; segments: 3)
                    ->  Partial HashAggregate
                          ->  Seq Scan on lineitem
```

Each segment filters its rows and groups them into partial groups; the
Motion sends each group to one segment, which finishes it, and the
coordinator merges the sorted results. The Motions are Greengage's and
pass rows: the `TessPack` above one makes batches of them again. The
lowest `TessPack` reads the table's blocks itself, so the `Seq Scan`
under it never runs. Keys and filters are left out of the plans here
([in full](benchmarks/2026-12-10-greengage/cited-plans.md)). The times
are medians of 11 runs on a demo cluster on one Apple M5 Pro
([the run](benchmarks/2026-12-10-greengage/README.md)).

## Know the limits first

- **GPORCA's plans in part.** With both `optimizer` and `tessera.enable`
  on, Tessera puts its nodes into the plan GPORCA finished: a grouping,
  in one stage or in two, a sort and a limit on the segments, a hash
  join, and the scans of whole tables and their filters under them. The
  rest of the plan stays GPORCA's, the parts of a common table
  expression and of a set operation among them
  ([with GPORCA](#with-gporca)).
- **Tables:** heap and append-optimized, by row and by column; the
  suites read compressed ones with `zstd` and RLE. Parquet files are
  read and written on the coordinator or on every segment
  ([below](#parquet-files)).
- **Tessera reads; the core writes.** `INSERT`, `UPDATE` and `DELETE`
  stay the core's nodes, over rows Tessera may have computed.
- **One installation on every host.** The segments load the same
  modules as the coordinator.
- **Tested on one cluster shape:** a demo cluster of three primaries
  without mirrors. Mirrors, a standby's failover and resource groups
  have no suite yet.
- **No release yet.** The core's support for Tessera's nodes is in
  7.x only: build Greengage from its source.

## Quick start

Tessera builds against a Greengage tree installed from 7.x at commit
`1da153c0601` or later: its `pg_config`, a C compiler, `make`, and
[rustup](https://rustup.rs/), which installs the Rust toolchain the
repository selects.

```sh
export PG_CONFIG=/path/to/greengage/bin/pg_config
make
make install       # on every host of the cluster
```

The build knows Greengage by `pg_config --gp_version`. Greengage writes
the headers of varlena values in network byte order, so the kernels are
built to read them so (the Cargo feature `network-varlena`), and they
check at load that the core writes them as they read them.

Preload the modules, the bridge first, on every segment, and restart
the cluster. `gpconfig` replaces the whole list: add the modules already
preloaded to it.

```sh
gpconfig -c shared_preload_libraries -v tessera,tessera_nodes,tessera_kernels,tessera_parquet
gpstop -ar
```

Then run a query with Tessera and without it. `tessera.enable` is off
by default on Greengage. Here the PostgreSQL planner plans, as in the
figures below; with `optimizer` on, Tessera's nodes go into GPORCA's
plan ([with GPORCA](#with-gporca)):

```sql
CREATE EXTENSION tessera;
SET optimizer = off;
SET tessera.enable = on;

CREATE TABLE demo (id bigint, x int)
  WITH (appendonly = true, orientation = column, compresstype = zstd)
  DISTRIBUTED BY (id);
INSERT INTO demo SELECT g, g % 1000 FROM generate_series(1, 5000000) AS g;
ANALYZE demo;

EXPLAIN ANALYZE SELECT x, count(*), sum(id) FROM demo GROUP BY x;
SET tessera.enable = off;   -- the same query, Greengage's plan
EXPLAIN ANALYZE SELECT x, count(*), sum(id) FROM demo GROUP BY x;
```

On the machine of [the run](benchmarks/2026-12-10-greengage/README.md),
the query takes about 45 ms with Tessera and 119 ms without. In
`EXPLAIN ANALYZE` on Greengage, a node that runs on the segments shows
the rows of the segment that returned the most, and the counters of
such a node of Tessera's, as `TessAgg`'s `Memory Usage`, read zero.

### With GPORCA

With `optimizer` on, the coordinator plans with GPORCA, which calls
none of the hooks by which Tessera adds its nodes. Tessera's planner
hook then walks the plan GPORCA finished and puts its nodes in place
of the core's it takes: a grouping becomes a `TessAgg`, over a scan
read in batches, or over the core's node below through a `TessPack`.
A grouping in two stages becomes a `TessAgg` on each side of the
Motion, the partial values in the node's own format between them. A
`GroupAggregate` over a `Sort` becomes a `TessSort` over a `TessAgg`,
which sorts the groups rather than the rows, and the sort is left out
under a Motion that does not merge. A `Sort` on the segments becomes a
`TessSort`, and the `Limit` over it a `TessLimit` that bounds it; the
core keeps the sorts below a merge join, over a `UNION ALL`, and by a
first key of `float8` under a limit. A `Hash Join` over its `Hash`
becomes a `TessHashJoin` over the same two sides, of every type of join
and `NOT IN` over columns declared `NOT NULL`, by keys that are a
column of each side, an integer GPORCA widens to a larger type among
them, and a key GPORCA computes otherwise beside one of these is
checked as the join's condition; it computes the columns GPORCA put
into the join. The core keeps a join with no such key, one by `IS NOT
DISTINCT FROM`, `NOT IN` over a column that may be NULL, and a join
whose inner side selects the partitions its outer side reads. The parts of a common
table expression shared between slices, its `Sequence` and `Shared
Scan`, and of a set operation stay the core's with the nodes below
them. Each node returns the columns of the core's node it replaced, in
their order, so the nodes above, the Motions among them, stay as
GPORCA made them. A query GPORCA hands back to the PostgreSQL planner,
as `optimizer_trace_fallback` reports, and the queries the core itself
keeps from GPORCA, a parallel retrieve cursor's and `COPY ... IGNORE
EXTERNAL PARTITIONS`, get Tessera's nodes from the PostgreSQL
planner's paths.

## What runs in batches on Greengage

The table of the [README](../README.md#what-runs-in-batches) holds,
with these differences. **batch**: a batch node computes it, on each
segment or on the coordinator. **core**: Greengage's own node.

| What                                 | How   | Node                    |
|--------------------------------------|-------|-------------------------|
| Heap tables                          | batch | `TessHeapScan`          |
| Heap tables by an index or a bitmap  | batch | `TessHeapScan`          |
| Append-optimized tables              | batch | `TessPack`              |
| Append-optimized tables by an index  | core  |                         |
| A bitmap of Greengage's bitmap index | core  |                         |
| A join's lookup in an index          | core  |                         |
| Aggregates in two stages             | batch | `TessAgg`               |
| A `DISTINCT` aggregate's stages      | batch | `TessAgg`               |
| Hash joins, with the core's Motions  | batch | `TessHashJoin`          |
| The semi join as an inner join       | batch | `TessHashJoin`          |
| `NOT IN` of one column               | batch | `TessHashJoin`          |
| `ORDER BY`, top-N on each segment    | batch | `TessSort`, `TessLimit` |
| `UNION`, `INTERSECT`, `EXCEPT`       | batch | `TessAgg`               |
| Motions, Partition Selector          | core  |                         |
| GPORCA's groupings, sorted ones too  | batch | `TessAgg`, `TessSort`   |
| GPORCA's sorts and limits            | batch | `TessSort`, `TessLimit` |
| GPORCA's hash joins                  | batch | `TessHashJoin`          |
| GPORCA's other nodes                 | core  |                         |

`TessHeapScan` reads a heap table on the segments by an index, by an
index alone and by a bitmap, as on PostgreSQL ([nodes.md](nodes.md),
TessHeapScan), Greengage's bitmap index among the indexes it reads row
by row. An index's rows are counted on one segment, as the core counts a
distributed table's, so `tessera.index_min_rows` stands for the rows a
segment reads. A bitmap that Greengage's bitmap index builds is a stream
of row ids, not a bitmap of pages, and a table append-optimized by row
or by column has no heap pages: the core's scans read both, under
`TessPack` where a node of Tessera takes their rows. The join's lookup
in an index is not offered on Greengage: it needs PostgreSQL 18, and it
does not check yet where the inner table's rows lie. The core's nested
loop probes the index there. Under GPORCA the scans by an index stay
GPORCA's.

Greengage does a semi join as an inner join under a `Unique` by a row's
id, which stays the core's. It does `NOT IN` as a hash join of its own
type, an anti join with rules for NULLs: the node takes it for one
column and applies the same rules on each segment. Where the column can
be NULL, the rules need the whole inner side on a segment, so the node
takes the join where the core sent that side to every segment, and
leaves it to the core where both sides were moved by a constant.
`NOT IN` of several columns at once stays the core's. Under `ORDER BY`,
in `CREATE TABLE AS` and in a materialized view, the Motion above a set
operation looks its columns up by expression, so the node's set
operation stands there under the core's `Append` of one child, which
names them and which the finished plan drops. The set operations stay
the core's with a branch's constant column, with a column whose typmod
differs between the branches, in a correlated subquery, in a recursive
union, and where the core's costs favor its own grouping.

A join of `demo` with a small heap table distributed by its own key:
Greengage sends the small side to every segment, and Tessera's nodes
run on both sides of the Motion:

```sql
SET tessera.enable = on;
CREATE TABLE dim (x int, name text) DISTRIBUTED BY (x);
INSERT INTO dim SELECT g, 'name ' || g % 50 FROM generate_series(0, 999) AS g;
ANALYZE dim;
EXPLAIN (COSTS off)
  SELECT d.name, count(*) FROM demo f JOIN dim d ON d.x = f.x GROUP BY d.name;
```

```
Gather Motion 3:1  (slice1; segments: 3)
  ->  Custom Scan (TessAgg)
        Partial Mode: Finalize
        ->  Custom Scan (TessPack)
              ->  Redistribute Motion 3:3  (slice2; segments: 3)
                    ->  Custom Scan (TessAgg)
                          Partial Mode: Partial
                          ->  Custom Scan (TessHashJoin)
                                Hash Cond: (f.x = d.x)
                                ->  Custom Scan (TessPack)
                                      ->  Seq Scan on demo f
                                ->  Custom Scan (TessPack)
                                      ->  Broadcast Motion 3:3  (slice3; segments: 3)
                                            ->  Custom Scan (TessHeapScan) on dim d
```

[What stays with the core](limitations.md) gives the details, the
Greengage ones among them.

## Parquet files

The module `tessera_parquet` reads and writes Parquet files on
Greengage as on PostgreSQL ([parquet.md](parquet.md)). Preload it on
every segment, as the quick start does.

- A foreign table of its wrapper is read where Greengage's option
  `mpp_execute` of the table, its server or the wrapper places it. The
  default, `coordinator`, reads the files there, its items patterns as
  on PostgreSQL. `any` is refused, `22023`, as `file_fdw` refuses it:
  it would let every segment read the whole table.
- With `all segments` every segment reads its own files. Each item of
  `files` names one file of each segment: it holds `<SEGID>`, which a
  segment replaces by its number, and may begin with
  `<SEG_DATA_DIR>/`, its data directory. An item holds no pattern
  (`*`, `?`, `[`, `\`) and no part `.` or `..`, so that no two
  segments read one path of it. A file missing on a segment fails the
  query there, `58P01`. Run `ANALYZE` after the files change: the
  coordinator sees no file, and plans by the rows `ANALYZE` counts on
  the segments.

  ```sql
  CREATE FOREIGN TABLE events (id bigint, at timestamptz)
    SERVER parquet
    OPTIONS (files '/data/events/part_<SEGID>.parquet',
             mpp_execute 'all segments');
  ANALYZE events;
  -- A second set of files of each segment, added as a second item.
  ALTER FOREIGN TABLE events OPTIONS (SET files
    '/data/events/part_<SEGID>.parquet, /data/events/more_<SEGID>.parquet');
  ```

  A table of every segment's files works without mirrors: a mirror
  that takes over a segment reads them only if its host sees the same
  paths. New segments of a grown cluster find no files until the
  table's items name theirs, or the server's `num_segments` keeps the
  old count: a segment past it reads none. A session in utility mode
  reads the files of its own number, `-1` on the coordinator.
- `COPY ... TO` a file with `FORMAT parquet` writes one file on the
  coordinator. A path's `<SEGID>` and `<SEG_DATA_DIR>` stay as they are
  written, as in the core's `COPY` without `ON SEGMENT`. Greengage's
  other options of `COPY` are refused with the format, `0A000`. As
  Greengage's `COPY` does, a partitioned table is copied with its
  partitions and a materialized view is refused. The coordinator
  encodes every row of the file alone, where the core's `COPY` of a
  table formats its text on the segments, so a large table is written
  faster with `on_segment`.
- With `on_segment` every segment writes its own file: the rows the
  core's `COPY ... ON SEGMENT` writes there, as in a file of the core's
  formats. The path follows the rules of an item of a table on every
  segment, and holds no comma and no space at its end, so a table with
  `mpp_execute 'all segments'` reads the files back by the same path;
  the statement counts every segment's rows. A query that changes rows
  is refused, and so is a query over a Parquet table read on the
  coordinator, which the core's plan would read on every segment. Here
  a table of the database, `events_live`, fills the files `events`
  reads:

  ```sql
  COPY events_live TO '/data/events/part_<SEGID>.parquet'
    (FORMAT parquet, on_segment);
  ```

  Each segment replaces its file whole, but not the set at once: a
  copy that fails on one segment may leave the others' files new and
  its own old. To switch a table to a new set at once, copy to a new
  directory, then point the table there:

  ```sql
  COPY events_live TO '/data/events-2/part_<SEGID>.parquet'
    (FORMAT parquet, on_segment);
  ALTER FOREIGN TABLE events OPTIONS (SET files
    '/data/events-2/part_<SEGID>.parquet');
  ```
- Neither runs in parallel: Greengage runs no PostgreSQL parallel
  query.

## How fast is it?

Each figure compares one cluster, one machine and the same data with
`tessera.enable` on and off. Both modes plan with PostgreSQL's planner,
so the base is Greengage's executor, not GPORCA's plans. The cluster
is a demo one of three primaries on an Apple M5 Pro, sharing its
cores, with the interconnect over TCP
([the run](benchmarks/2026-12-10-greengage/README.md)).

- **TPC-H-derived queries**, scale factor 1, in 11 pairs: by the
  geometric mean 2.1 times faster over heap tables, 2.3 over
  append-optimized ones by row and 2.7 by column. Each query is 1.1 to
  4.9 times faster, except Q22 over the heap, which is even. All 22
  answers are the published ones.
- **ClickBench**, 43 queries over 10 M rows, the hot times: by the
  geometric mean 1.6 times faster over a heap table, 3.1 by row and 2.9
  by column. Each query is 1.2 to 15 times faster, with the same
  answers.
- **Against GPORCA's plans**, both modes planned by GPORCA, over tables
  append-optimized by column
  ([the runs](benchmarks/2026-12-14-greengage-gporca-steps/README.md)):
  TPC-H 2.3 times faster by the geometric mean, each query with
  Tessera's nodes 1.1 to 5.0 times but Q22, whose times spread from
  0.75 to 1.47 of GPORCA's; Q15, under a common table expression, has
  none of Tessera's nodes. ClickBench 1.8 times faster, each query with
  Tessera's nodes up to 12 times, none slower by more than 5 %.
- **Not measured yet:** a cluster of several hosts and mirrors.

## Testing

```sh
make installcheck PG_CONFIG=<greengage>/bin/pg_config
```

On Greengage, `installcheck` at the root runs the suites of
`test/greengage` alone, on the running cluster that `PGHOST` and
`PGPORT` name, with Tessera installed and preloaded; for a demo
cluster, source `gpAux/gpdemo/gpdemo-env.sh` of Greengage's tree first.
A temporary instance does not serve, as a cluster is many servers. The
suites recreate the database `contrib_regression`, create the extension
`tessera` in it and set `optimizer` themselves. Each compares the rows
with Tessera on and off and names Tessera's nodes in the plan:

- `ao_reader`: append-optimized tables, by row and by column, read by
  Tessera's reader of blocks and by the core's scan;
- `orca`: the default of `tessera.enable`, GPORCA's plans with
  Tessera's nodes, its joins of every type, a subquery's nodes read
  again, and the queries GPORCA hands back;
- `settings`: Tessera's settings on the segments, in every slice's
  process, and `SET LOCAL`;
- `scan`: the scan and the filter over heap and append-optimized
  tables, rows through a Motion, partitions pruned, system columns;
- `index`: heap tables read by an index, by an index alone and by a
  bitmap, at the top of a query and on a nested loop's inner side; lossy
  bitmaps, their pages counted on a segment in utility mode; a bitmap of
  Greengage's bitmap index, left to the core, and a scan by it row by
  row, under PostgreSQL's planner; append-optimized tables by an index,
  left to the core, under both planners;
- `agg`: aggregation in one stage and in two, `DISTINCT` in
  Greengage's stages, empty segments, spills;
- `join`: every type of join with the core's Motions, partitions
  pruned by the join's keys, Greengage's semi join, `NOT IN`, spills;
- `sort_limit`: sorts on each segment under the merging Motion,
  top-N, cursors;
- `rescan`: Tessera's nodes read again in SubPlans, with and without
  a changed parameter;
- `memory`: Tessera's workfiles, freed at every end of a query, and
  the limits of workfiles per query;
- `setop`: `UNION`, `INTERSECT` and `EXCEPT` over the core's Motions;
- `regexp`: the kernels of regular expressions, under several
  collations;
- `parquet`: a table and a query copied to Parquet files on the
  coordinator and read back by foreign tables, the placements and the
  options of `COPY` refused; tables read on every segment, each
  segment's files written on the coordinator, their items refused, a
  segment without its file, and their `ANALYZE`; copies on every
  segment, each segment's file against the core's CSV file of the same
  statement, a copy that fails on one segment, the statements and
  paths refused, and a session in utility mode. Its files go to
  `results/`, and its SQL comes from `input/parquet.source`, into which
  pg_regress writes that directory.

They expect a cluster of three primaries, as a demo cluster has: plans
name the segments. Their helpers are in `test/greengage/sql/include`.
Their plans rest on the statistics they make of every row, so they
expect `autovacuum` off (`gpconfig -c autovacuum -v off`, then
`gpstop -ar`): Greengage's autovacuum analyzes user tables and
catalogs on the coordinator, from a sample, and a suite's table counts
as changed when the counts of its inserts reach the statistics
collector after the suite's own `ANALYZE`.

## In CI

The job `greengage` runs these suites at the commit of 7.x that
`.github/greengage.env` names, in the public image of Greengage's CI
for that commit, whose core has assertions. The modules are built with
warnings as errors, once with the release kernels and once with the
debug ones, and the suites run on a demo cluster of three primaries
without mirrors, in the locale `en_US.UTF-8`, with Tessera preloaded
and autovacuum off. A failed run keeps the differences and the
servers' logs as an artifact.

The job `greengage-asan` runs them under AddressSanitizer: Greengage
built with `--enable-asan` at the commit `GREENGAGE_ASAN` of
`.github/greengage.env` (the head of Greengage's pull request 773,
whose palloc poisons each chunk to its exact size), kept in CI's cache
by that commit. Tessera's C is built with UndefinedBehaviorSanitizer
too, its Rust with ASan. The sanitizers' options reach every process
of the cluster through the core's `etc/environment.d`, which
`greengage_path.sh` reads for each command the cluster's tools run
over ssh; their reports go to a directory of their own, which must
stay empty. The job prints the most memory the cluster's container
took.

A second flavour builds the core with a `malloc()` block for each
chunk of palloc (`ALLOCSET_MALLOC_EVERY_CHUNK` of the same pull
request), so that ASan's quarantine catches a chunk used after `pfree`
even once its memory is given out again. It changes when a node
counting its memory spills, so its suites pass on the sanitizers'
reports, failed assertions and crashes alone. Last, that flavour makes
a fault on purpose in the keys TessAgg keeps on the segments
(`.github/sanitizer-faults/value-kept-past-its-batch.patch`), runs the
suite `memory` and requires ASan's report of it from a segment's
process, so that a run with no report cannot mean that the reports of
the segments are lost. With the poisoning alone the fault is not
always reported: the next batch may take the stale key's memory again
first.
