# Tessera on Greengage

Greengage 7 is an MPP fork of PostgreSQL 12: a coordinator plans a
query and sends its slices to the segments, which hold the data and run
them. Tessera's modules build against it from the same tree, and its
nodes run on every segment. The port is experimental: Tessera adds its
nodes to the plans of the PostgreSQL planner alone, not to GPORCA's,
and fewer suites check it than on PostgreSQL.

## The core

Greengage 7.x from commit `1da153c0601` on. It has the custom scans
with children that Tessera's nodes need
([#691](https://github.com/GreengageDB/greengage/pull/691)) and the
scan of append-optimized tables that its reader of AO blocks takes
apart ([#695](https://github.com/GreengageDB/greengage/pull/695)).

## Building

```sh
make PG_CONFIG=<greengage>/bin/pg_config
make install PG_CONFIG=<greengage>/bin/pg_config
```

The build knows Greengage by `pg_config --gp_version` and leaves out
the Parquet wrapper and PostgreSQL's suites, which are not ported.
Greengage writes varlena headers in network byte order, so the kernels
are built with the Cargo feature `network-varlena`, and they check at
load that the core writes the headers as they read them. Every host of
a cluster needs the same installation.

## Loading

```sh
gpconfig -c shared_preload_libraries -v tessera,tessera_nodes,tessera_kernels
gpstop -ar
```

`gpconfig` writes the line on the coordinator and on every segment, and
the restart loads the modules. It replaces the value: modules already
preloaded go into the list too. Then, in a session or in the
configuration:

```sql
SET optimizer = off;
SET tessera.enable = on;
```

`tessera.enable` is off by default on Greengage. While `optimizer` is
on, the coordinator plans with GPORCA, which calls none of the hooks by
which Tessera adds its nodes, so the two settings together are refused
with an error rather than planned without Tessera
([node.md](node.md#the-enable-switch)). A query the core itself keeps
from GPORCA is planned as before: a parallel retrieve cursor's, and
`COPY ... IGNORE EXTERNAL PARTITIONS`. With `pg_hint_plan`, list it
after `tessera_nodes`: its planner hook then applies a hint's
`Set(optimizer ...)` before Tessera's checks the setting.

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
`tessera` in it and set `optimizer` themselves:

- `ao_reader`: append-optimized tables, by row and by column, read by
  Tessera's reader of AO blocks and by the core's scan, with the same
  rows;
- `orca`: the default of `tessera.enable` and the refusal of GPORCA;
- `settings`: every one of Tessera's settings at the coordinator's
  value on the segments, in the processes of a query's further slices
  too, which start with the synchronized settings alone, and in those
  the session started before, which take a setting with each query;
  `SET LOCAL` and its end; `tessera.enable` deciding the plan.
- `scan`: Tessera's scan of heap tables and its filter over heap and
  compressed append-optimized ones, which TessPack reads itself where
  the core's scan under it would only read their columns (that scan
  never runs then; for system columns it does), by key, at random and
  replicated; such a table without clauses through TessFilter without
  a clause under the core's nodes and the pack alone under Tessera's,
  a limit's bound through the filter, an empty table;
  text in every form of varlena; rows deleted and updated; rows
  through a Motion; an error on a segment; system columns; partitions
  pruned when planned, at the start of a generic plan and by an
  InitPlan's value, and partitions whose columns lie in other orders;
  `EXTRACT`, PostgreSQL 12's `date_part` of a float8, in the filter by
  the kernels, every field to the last bit of the core's.
- `agg`: aggregation in two stages, the partial values crossing the
  Motion, and in one on the segment of each group; the core's aggregates
  in two stages, whose states the final stage combines by the core's
  functions, spilled too; DISTINCT, alone and beside other aggregates
  in Greengage's three stages, spilled with no pair put out twice, NaN
  in a numeric sum beside it; a few groups after a selective filter,
  whose cost ties the core's sorted grouping, with and without a
  DISTINCT aggregate; grouping sets, HAVING; no
  rows,
  on every segment or on all but one, whose partial values merge with
  the empty ones of the others; spills in one stage and in two; rows
  written to tables by key, by another column and replicated, each on
  the segment the core puts it.
- `join`: every type of join with the Motions the core places for it,
  by key, broadcast, replicated, together on the distribution key and
  at random; keys with NULLs, of two columns and of text; residual
  clauses; an empty side, the outer one behind a Motion left unread; a
  LIMIT above the join; three tables; partitions the join's keys prune
  and those the core's Partition Selector prunes; a spill; rows written
  by another column; rows deleted and updated through the join, the
  key of distribution too, each sent back to its segment; a catalog's
  rows joined; Greengage's semi join as an inner join under the core's
  Unique by a row's id, the id carried from TessHeapScan, TessFilter and
  TessHashJoin, a replicated side, a Unique by sort, spilled.
- `sort_limit`: rows in the same order with Tessera on and off: TessSort
  on each segment under the Gather Motion that merges them, keys of
  every kind, both directions and places of NULL; the preliminary limit
  on each segment as TessLimit, its bound making the sort a top-N one,
  from constants and a generic plan's parameters, also below the Result
  that computes a volatile column; a query sent to one
  segment, a replicated table, a sort on the coordinator, sorts above an
  aggregation, a join and partitions; a sort spilled to disk, and its
  top-N kept in memory; cursors, read in parts and kept past a commit,
  and their plans; the rows of a prepared statement and of a cursor in
  their order. Each comparison names Tessera's nodes in its plan.
- `rescan`: Tessera's nodes read again. In a correlated SubPlan, on the
  coordinator and on the segments, TessAgg, TessSort, TessLimit and
  TessPack over the Materialize that Greengage puts under the outer
  row's clauses, with a parameter that changes, NULL and empty ranges,
  and a limit from the outer row; TessSort and TessLimit read again
  under the parameter's clause; a nested loop in a SubPlan that stops a
  grouped TessAgg and starts it again; an inner side read again with no
  parameter changed, TessPack over an append-optimized table too, and
  TessFilter without a clause over it;
  TessHashJoin in a SubPlan; a common table expression shared and not; a
  recursive query; generic plans run again for other parameters.
- `memory`: Tessera's temporary files, workfiles of Greengage's manager,
  counted on every segment and the coordinator: held by an open cursor
  and gone when it closes, at the end of its transaction, at a rollback
  to a savepoint, at a cancel and in an exception block; the limits of
  workfiles per query, by size and by number, fail Tessera's queries as
  the core's, also in a cursor's reader processes; nothing left after
  an error or a query that completes.
- `setop`: UNION without ALL as TessAgg over the Redistribute Motion
  that brings the copies of a row together, or over the Append of
  branches on one segment or on the coordinator: NULLs and duplicates,
  three branches, an append-optimized, a replicated and a catalog's
  one, a cast column, a query on one segment; an aggregate and a limit
  above, a common table expression read twice, IN, INSERT, a UNION
  within UNION ALL; in place of the core's Sort and Unique, with text
  keys too, and spilled. The core keeps the set operations whose
  columns it would look up below by expression, under ORDER BY, in
  CREATE TABLE AS and a materialized view, and by its costs those of
  one column or of text over its hashed grouping; also a branch's
  constant column, a recursive union and a correlated subquery.
  INTERSECT and EXCEPT, with ALL or not, as TessAgg over the core's two
  sides with their flag column, in place of its hashed and sorted
  SetOp: sides redistributed, append-optimized, replicated, a catalog's
  and a function's, the smaller first; an empty left side, whose right
  side is read, as the core's; an aggregate, IN, INSERT and a limit
  past the rows above, the segments' limit the core's; within UNION, and
  around a set operation the core keeps; text keys and spilled. The
  core keeps them under ORDER BY, CREATE TABLE AS and a smaller limit
  (by its costs), with text over its hashed SetOp and a side's constant
  column, and in a correlated subquery.
- `regexp`: the kernels of regular expressions on the segments, as the
  core's: filters by `~`, `!~` and `~*`, `regexp_replace` and
  `regexp_match`, with classes of characters and their escapes, under
  the database's default collation, "C" and another of libc, over
  Latin, Greek and Cyrillic letters.

They expect a cluster of three primaries, as a demo cluster has: plans
name the segments. Their helpers are in `test/greengage/sql/include`.
Their plans rest on the statistics they make of every row, so they
expect `autovacuum` off (`gpconfig -c autovacuum -v off`, then
`gpstop -ar`): Greengage's autovacuum analyzes user tables and
catalogs on the coordinator, from a sample, and a suite's table counts
as changed when the counts of its inserts reach the statistics
collector after the suite's own ANALYZE.

## In CI

The job `greengage` runs these suites at the commit of 7.x that
`.github/greengage.env` names, in the public image of Greengage's CI
for that commit, whose core has assertions. In a container of it the
modules are built with warnings as errors, once with the release
kernels and once with the debug ones, and the suites run on a demo
cluster of three primaries without mirrors, in the locale
`en_US.UTF-8`, with Tessera preloaded and autovacuum off. A failed run
keeps the differences and the servers' logs as an artifact.

The job `greengage-asan` runs them under AddressSanitizer: Greengage
built with `--enable-asan` at the commit `GREENGAGE_ASAN` of
`.github/greengage.env` (the head of Greengage's pull request 773,
whose palloc poisons each chunk to its exact size), in the same image,
and kept in CI's cache by that commit. Tessera's C is built with
UndefinedBehaviorSanitizer too, its Rust with ASan. The sanitizers'
options reach every process of the cluster through the core's
`etc/environment.d`, which `greengage_path.sh` reads for each command
the cluster's tools run over ssh; their reports go to a directory of
their own, which must stay empty. The job prints the most memory the
cluster's container took. A second flavour builds the core with a
`malloc()` block for each chunk of palloc (`ALLOCSET_MALLOC_EVERY_CHUNK`
of the same pull request), so that ASan's quarantine catches a chunk
used after `pfree` even once its memory is given out again; it changes
when a node counting its memory spills, so its suites pass on the
sanitizers' reports, failed assertions and crashes alone. Last, that
flavour makes a fault on purpose in the keys TessAgg keeps on the
segments (`.github/sanitizer-faults/value-kept-past-its-batch.patch`),
runs the suite `memory` and requires ASan's report of it from a
segment's process, so that a run with no report cannot mean that the
reports of the segments are lost. With the poisoning alone the fault
is not always reported: the next batch may take the stale key's memory
again first.
