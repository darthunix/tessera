# Nodes module

What the nodes leave to PostgreSQL's own nodes is listed in
[what stays with the core](limitations.md).

`tessera_nodes` (`nodes/`) is the module of Tessera's own batch nodes. It
links the runtime library statically and, when loaded, registers its node
kinds in the bridge's node registry and its scan methods with PostgreSQL.
The pack node below is created by batch parents and needs no hook; the
filter node offers its path to base relations through the module's
`set_rel_pathlist` hook, which also offers the heap scan node's path for
a relation without clauses, and on Greengage its own over the pack node
for an append-optimized one, the aggregate node to the grouping stage
through its `create_upper_paths` hook, the hash join node to joins
through its `set_join_pathlist` hook, the sort node to the ordered stage
through another `create_upper_paths` hook, the gather node to the final
stage through a third. The append node, like the pack node, is created by
batch parents. It is loaded after the bridge; loading it without
the bridge is an error. A
running installation preloads both into the server, so that the workers of
a parallel query have them from their start (see [bridge.md](bridge.md)):

```
shared_preload_libraries = 'tessera, tessera_nodes, tessera_kernels'
```

Tests and one-off sessions load them by hand instead:

```sql
CREATE EXTENSION tessera;
LOAD 'tessera_nodes';
```

Every node here keeps the obligations of [node.md](node.md) and is built
with the runtime library's helpers described in [runtime.md](runtime.md).

## Parameters

Besides `tessera.enable`, which the bridge defines, the module defines
these parameters, every one settable by any user in a session, and then
reserves the prefix `tessera`: a value given before the module loads (the
configuration file, `ALTER SYSTEM`, a `SET` before `LOAD`) is kept (see
[bridge.md](bridge.md)). Every one of them, `tessera.enable` too, can
change a plan, and `EXPLAIN (SETTINGS)` lists those not at their
defaults, but `tessera.regexp_compile_rows` and
`tessera.regexp_call_budget`, which no plan depends on. The first says
when the kernels' module compiles a pattern of a regular expression,
for each use of it: a filter, `regexp_match` with its subscript and
`substring`, or `regexp_replace`; the second bounds the work of each
call of the crate `pg-regex` over a word of 64 rows, after which the
module checks for interrupts and calls again
([kernels.md](kernels.md), "Text"). The nodes' module defines both so
that a value given before the modules load is kept. The gates and
switches:

| Parameter | Default | What it decides |
|---|---|---|
| `tessera.batch_gather` | on | TessGather and TessGatherMerge in place of the core's `Gather` and `Gather Merge` over a batch subtree |
| `tessera.bitmap_page_rows` | 2 | rows a page of a bitmap must give for the node to read its pages (Bitmap mode) |
| `tessera.index_min_correlation` | 0.8 | correlation an index's order must have with the table's for the node to take its rows (Index mode) |
| `tessera.index_min_rows` | 1000 | rows an index scan must give for the node to take it, a limit counted (Index and Index-only modes) |
| `tessera.join_bloom_ratio` | 0.5 | share of probe rows with a pair below which a hash join builds a Bloom filter |
| `tessera.regexp_compile_rows` | 1024 | rows of a pattern, for each use of it (a filter, `regexp_match` with its subscript and `substring`, `regexp_replace`), the core's function computes in a process before the crate `pg-regex` compiles it; at least 1; no plan changes |
| `tessera.regexp_call_budget` | 125506 | work of one call of the crate `pg-regex` over a word of 64 rows, in thousands of the steps it counts: a call does at most this and one unit of work, and the module checks for interrupts before the next; a row that a whole budget does not finish alone goes to the core's function; at least 1; results and plans do not change. The budget takes the budget times 1000 times the cycles a step, over the clock: 17.17 cycles a step at most on an Apple M5 Pro, so the default is half a second there at 4.31 GHz, and 0.72 s on a core of 3.0 GHz, where half a second is a budget of 87361; a call adds at most one unit of work past its budget, the larger of a walk of its longest string, a step a byte and one more, and the replacement's longest literal piece, up to 4 000 bytes; a walk costs some 2 cycles a byte, some 0.12 s on the M5 Pro for the longest string the core takes |

The parameters of the planner's cost models, `tessera.scan_page_cost`,
`tessera.join_build_cost`, `tessera.agg_kernel_share` and the rest, are
described with the models and their calibration in [costs.md](costs.md).

Constants that repeat the core's (half of `cpu_tuple_cost` a row an
`Append` saves) or that shape execution rather than planning (chunk
sizes, a dictionary's fill, the Bloom filter's sample, 64 rows a batch)
stay in the code.

## TessLimit

`TessLimit` (`nodes/limit.c`, its planner `nodes/limit_planner.c`) is
written against the public headers and the runtime library alone, as a
node of another extension would be, and `make installcheck` builds its
files into a module of their own outside the tree (`test/installed`); it
was that module, `tessera_limit`, until plan 4.32 moved it into this one:
a sort below gets its bound for a top-N heap from it alone, since the
core's `ExecSetTupleBound` reaches no custom scan, so a missing module
made `ORDER BY ... LIMIT` sort every row. It registers the kind
`tessera.limit`, installs its own `create_upper_paths` hook, the last of
the module's, and replaces the core limit path
in the final relation with a batch limit above a batch input over the
limit's child, so an ordinary scan gets a pack node below. Over any other
row-wise child (a sort, an aggregate, a join) the core limit stays: a pack
there would copy every row the limit reads. It stands on
the unary helper, removes the offset's rows and the rows past the count,
stops the input once the count is reached, and passes the tuple bound to
the child, through the pack node when there is one.
`WITH TIES` and parameterized inputs stay with the core node. On the
Greenplum family the node takes the preliminary limit on each segment,
under the Gather Motion; when the node cannot stand over that limit's
projection, as over the Result of a volatile column, it goes below it, so
the projection computes the limit's rows alone and the bound still
reaches a sort below. Without such a fallback the core's limit stayed,
and its bound did not pass the Result: on PostgreSQL that is still so. The
[node-writing guide](writing-a-node.md) walks through it.

## TessHeapScan

`TessHeapScan` reads a plain heap table in batches, in place of the pack
node over the core's sequential scan, which returned every row through
`ExecProcNode` into a slot, for a batch-aware parent, and in place of the
core's sequential scan itself for any other. The chain of the first
queries is therefore `TessHeapScan → TessFilter → parent`. With the
core's plan of an index's bitmap as its child it reads that bitmap's
pages instead (Bitmap mode below), in place of the core's bitmap heap
scan; with the core's index scan as its child, that scan's rows (Index
mode below); with the core's index-only scan, the index's (Index-only
mode below).

### Planning

The node publishes `scan_rows`: a path over a sequential scan of a plain
heap table (`RELKIND_RELATION`, the heap access method, no sampling; a
partition or an inheritance child, not the parent that has them) whose
targets are its columns or expressions over them. `tess_batch_scan_path` builds it
for a parent that evaluates the relation's clauses itself, as the filter
does, and `tess_batch_input_path` prefers it to the pack node for a
relation without clauses. For such a relation the module's
`set_rel_pathlist` hook also adds it to the relation's paths next to the
core's sequential scan, at the filter's nine tenths of its cost, and a
partial path next to the parallel one: the node is faster than the core's
scan under a row-wise parent too (an aggregate the node does not compute
over 2 M rows took 24.7 ms against 33.1, one column of sixty 5.3 against
11.9, `bench/pg/rowwise.sql`), since it pins a page once rather than per
row and deforms only the columns read. So a relation read under any
parent gets it, a subquery planned apart from a batch parent above it,
such as a branch of `UNION`, among them. A pseudoconstant clause keeps both helpers
away: the planner would gate every scan of the relation with a `Result`
between the parent and the node. The path copies the scan's costs and
parallel properties: over the core's partial sequential scan it is
parallel-aware with that scan's number of workers, since the node shares
the core's page handout and its counters, and estimates each
participant's share of the relation's rows by the core's divisor; over
the serial scan it estimates every row of the relation, since the node
evaluates no clause. It declares that the node projects:
a batch parent asked for a projection above a sequential scan takes the
scan node with the projection's target (`tess_batch_input_path`), and
PostgreSQL installs a projection it needs into the node's target list
instead of a `Result` above it. `PlanCustomPath` builds the projected
layout over the relation's row as the scan tuple, every attribute a batch
column, dropped ones included, and the targets are derived when the plan
is read, a column of the relation mapping to its column and any other
target becoming a computed column after them; `scanrelid` names the
relation, which the executor opens and closes.

### Execution

The parent's request is frozen at the first execution. A row-wise parent
gets the rows of each batch one per call: the columns of the node's
targets are taken from the batch once, for all its rows, deformed or
computed, and each call copies a row's values into the node's slot; the
batch, and its pins, go when the next is read. The scan is begun with the query's snapshot: in a
serial plan at that first execution; under a `Gather`, in the shared
memory callbacks, where the leader lays out the core's parallel scan
descriptor and the rows of the participants' counters
(`TessSharedStats`, [runtime.md](runtime.md)) in the node's chunk and
begins its scan before its first execution, and each worker attaches to
both. The descriptor hands every participant its own pages, so the page
loop below is the same in both plans. Each batch comes from one page: the node lets the core's scan bring the next
page in, prune it and decide which tuples are visible, with one
`heap_getnextslot` call per page, and takes the page's visible tuples
straight from the scan's list into a heap batch (`TessHeapBatch`,
[runtime.md](runtime.md)) in one call, up to the batch size, resuming on
the next call with the rest of the page; before moving on, it sets the scan's position
past the page so that the core fetches another. The batch pins the page
until it is released, so a column is deformed only when a consumer asks
for it, for the rows it asks for, and by-reference values, external
TOAST pointers included, are read from the page as a slot would give them.
A numeric column the batch reads as decimals too, once a batch, for a
consumer that asks (`accept_decimals`): the rows of at most 18 digits at the
scale of the batch's first such value as their int64, the others as their
numerics, the rows read kept for the next request; the kernels read them
(`tess_decimal_read` through `TessKernelOps`), and without the kernels the
column goes without decimals. The expressions of a
node ask for them only for a column two or more of them read
(`tess_expr_share_inputs`, called by the projection and the qual over their
expressions), where one decode serves all: `sum(n)`, `avg(n)`, `min(n)` and
`max(n)` over 2 M rows of `numeric(15,2)` 59 ms before and 46 after,
`min(n * 1.08)`, `max(n - 0.5)` 71 and 67, `n BETWEEN 20000 AND 60000` 29
and 27; a column one expression reads it decodes itself, as before, since
the batch's pass costs a write and a read more a row.
A scan the core does not run in page mode, which a non-MVCC snapshot
would give, is read one tuple at a time through the same batch. Computed
targets are the projection provider's ([runtime.md](runtime.md)): the
node wraps each heap batch before publishing it, and the provider
computes a column when a consumer asks, for the rows asked for, by a
batch chain or row by row over the relation's row in the scan tuple slot.
Rescan clears the output and restarts the scan; the shared handout of a
parallel scan starts over in the leader's reinitialization, which the
`Gather` runs before it launches the workers again. A bound from a limit
above stops the scan after as many rows. Backward scan and mark/restore
are refused, as for every batch node. When the executor shuts the node
down after the plan's last row, in the leader and in every worker, the
node stores its counters into its row and ends a parallel scan, whose
descriptor refers to the shared memory, while that is mapped; a serial
scan stays, since the executor shuts a plan down after a partial run of
it too, and a `Gather` a limit above stopped sets the node up anew when
it is rescanned.

With `VERBOSE`, `EXPLAIN` shows `Batch Size` once executed and, with
`ANALYZE`, the `Batches`, the `Pages` read, the `Deformed Datums`, the
`Restarted Datums` and, with computed targets, the `Computed Datums`;
without it the node shows what the core's scan in its place shows, the
heap blocks of a bitmap (below) and nothing else; the row counts
are corrected by the output helper. In a parallel plan the leader shows
the totals over every participant, summed once the workers have
finished, so the `Pages` of a whole scan equal the relation's pages.

### Tests

The filter and limit suites run through the scan; the filter suite adds a
table with dead tuples and an aborted insert, a page with more visible
tuples than a batch, values stored outside the page, a column missing
from older tuples, and a clause the planner folds away; and, for a
row-wise parent, an aggregate the node does not compute, rows to the
client with computed targets, NULL and text, a sort and a window function
of the core, a cursor fetching in parts, a rescan per outer row with a
parameter among the targets, and several pages with dead tuples and
values stored outside the page. The parallel
suite (`test/sql/parallel.sql`) runs it under a `Gather` with two workers,
compares every result with Tessera off, checks that the participants'
pages add up to the relation's, with workers planned but not launched
and with the leader not taking part, rescans the `Gather` in a join,
stops it early with a limit and rescans it then, and passes a generic
plan's parameter and a worker's error through.

### Bitmap mode

The module's `set_rel_pathlist` hook takes each of the core's
unparameterized, serial bitmap heap paths of a relation with clauses
(`BitmapHeapPath`, a copy, since `add_path` frees a path another
dominates) and adds `TessFilter` over the node's scan of the bitmap's
pages (`tess_heap_bitmap_path`): the node's path has the core's path as
its child, the core plans a `BitmapHeapScan` of it, and the node's
`PlanCustomPath` keeps only that scan's child, the bitmap's plan (a
`Bitmap Index Scan`, `BitmapAnd` or `BitmapOr`), as its own. The scan's
rows are the tuples the planner expects of the bitmap's pages
(`compute_bitmap_pages`), the filter's the core path's, at nine tenths of
its cost. The filter evaluates every clause of the relation, the index's
too: a lossy page must be rechecked, an exact one may need it too, but
a clause in batches costs little. The path is offered only where the
planner expects at least `tessera.bitmap_page_rows` rows a page (2 by
default, 0 always): the node pins each page of a batch besides the pin of
the core's scan, and at 1.4 rows a page over 14 500 pages that took 9 %
more than the core's bitmap heap scan; there the core's scan stays, read
through the pack node. A bitmap of BRIN indexes only (through BitmapAnd
and BitmapOr too) names whole ranges of pages, all of whose rows are
read, while the core estimates the tuples by the index's selectivity and
spreads them over the pages as if at random: a week of 14 000 rows looked
like fewer than two a page. For such a bitmap the rows of a page are the
relation's rows a page, `rel->tuples / rel->pages`.

The first execution runs the child (`MultiExecProcNode`) for the
`TIDBitmap` and begins the core's bitmap scan over it
(`table_beginscan_bm`, `tbm_begin_iterate`). Each call of
`table_scan_bitmap_next_tuple` brings the next page with a visible tuple
in, finds its visible tuples (those the bitmap names, HOT chains
followed, or all of a lossy page's) and leaves them in the scan's list,
as the page-at-a-time sequential scan does; the node takes them into the
batch from there, and a batch takes rows from page after page up to its
size, each page pinned by the batch: one page a batch made 1.6 rows a
batch of a sparse bitmap. A rescan ends the scan and frees the bitmap,
passes a changed parameter to the child, and the next execution builds
the bitmap again. `EXPLAIN ANALYZE` adds `Exact Heap Blocks` and `Lossy
Heap Blocks`. At 2 M rows (bench/pg/index, pg-index-0vfbEV): a bitmap of
15 % of the rows 10.0 ms against 14.0 for the core, 5 % 4.3 against 5.5,
its rows skipped by a limit 4.1 against 5.4, BitmapOr of 2 % about even;
bitmaps under 2 rows a page stay the core's (about 3 % more through the
pack than the core alone, as before). BRIN of a day in the order of the
rows (pg-index-pd1IvS, 11 runs): a week 0.30 ms against 0.92, a month
0.65 against 2.04, five months 2.8 against 9.3, the rows of 20 days
returned 0.39 against 1.47, the date clauses rechecked in batches.

Before PostgreSQL 18 (Greengage 7 is 12) the table's access method
iterates no bitmap: the node keeps its own iterator
(`tbm_begin_iterate`, `tbm_iterate`), counts each page exact or lossy as
the core's scan does, and hands the table one page at a time
(`table_scan_bitmap_next_block`), which finds the page's visible tuples
and returns none of them; for a page without one it returns false, and
the node takes the next page. The node counts every row of a page as
fetched, where on 18 the access method has counted the first it
returned. The iterator ends at the bitmap's end, the bitmap freed there
as Greengage frees its own, and at a rescan or an end before.
Greengage's core skips the pages of a bitmap whose scan needs no column
and no check when the visibility map shows them all visible, and counts
no fetch for them; the node reads them, and counts their rows. Nor does
it read a bitmap's pages ahead, as Greengage's core does. A bitmap of
Greengage's bitmap index, alone or under `BitmapAnd` or `BitmapOr`, is a
stream of row ids, not a `TIDBitmap`: the path is not offered, and the
core's scan stays, read through the pack node. A parallel bitmap is not
offered before 18.

A partial path stands in place of the core's parallel bitmap heap scan
(`add_bitmap_paths` over the partial list, a participant's rows), and
the ranking of the partial list makes one of an index whose parallel
index scan pushed the core's partial bitmap out (as for the serial list,
Ranking the full scan; its workers by the bitmap's pages, as
`create_partial_bitmap_paths` counts them). The core's plan of a partial
bitmap marks its child shared, so the `TIDBitmap` lies in the query's
shared memory. The node's chunk of shared memory holds, past the shared
counters, the state the core's `ParallelBitmapHeapState` holds (private
to `nodeBitmapHeapscan.c`, so the node's own): the first participant to
begin builds the bitmap and prepares a shared iterator
(`tbm_prepare_shared_iterate`), the others waiting on a condition
variable, and every participant iterates it (`tbm_begin_iterate` with
the iterator's pointer): `table_scan_bitmap_next_tuple` gives each the
next page none has taken. Reinitialized for a rescan, the state returns
to the start and the shared area is freed, as the core's. A partial
bitmap's time in the model shares only the reading of its pages: one
participant builds the bitmap, `tessera.bitmap_build_cost` a row and
`tessera.bitmap_build_scatter_cost` more for an index out of the table's
order, while the workers start (half the start and finish, fitted 0.9
ms of 1.85), a BRIN bitmap at no cost, built by ranges; `bench/pg/scancost`
fits the two from the bitmaps with two workers (pg-scancost-gMuktx: 11
and 15.5 ns a row, the samples within 8 %). With two workers
(pg-index-w2-gkDMPq before, pg-index-w2-1wVXKK after, 11 runs, the core's
time in the second): 10 % of the ordered id 4.4 ms before, 3.8 after
(4.9); five months of BRIN days 7.2 and 2.8 (5.6), serially 9.4 and 2.8
(9.1), since the BRIN bitmap's pages now follow the column's correlation
(tess_index_correlation takes an index not btree by its type's default
order), where a correlation of 0 counted all 14 511 pages for 2 304. A
scattered column's bitmap stays serial or gives way to the partial full
scan: its pages give a dozen rows each, and the pages a worker takes one
by one from the shared iterator cost it more than the rows. At 15 % of
the ordered id the parallel bitmap is taken, 5.4 ms against 5.7 for the
parallel index scan, since the model of a partial index scan counts a
worker's share of the leader's pace (Ranking the full scan); the toll a
page before had counted the index scan 0.4 ms short, and it was taken.

`test/sql/index.sql` compares with Tessera off: a btree bitmap with NULL
keys, `IS NULL`, an empty result, computed targets, a row-wise clause,
BitmapAnd and BitmapOr at `tessera.bitmap_page_rows` 0, a lossy bitmap
at a `work_mem` of 64 kB over 1700 pages whose rows the filter rechecks,
updated (HOT) and deleted rows, a parameter of the index condition that
changes per outer row, and a limit above; BRIN of a date with NULL days
(minmax at a range of one page, where a day of 100 rows passes the gate
only by the relation's rows a page), minmax-multi of a timestamp, bloom
of an integer, and rows added after the ranges' summary; with two
workers the node's parallel bitmap of the ordered id, made where the
core had dropped its partial bitmap, and of the scattered k, without the
leader too and rescanned under the gather in a join; a BRIN bitmap in
parallel, and serially in place of the full scan at 15 % of the rows.
Mutations fail it: the page's first row skipped, the bitmap kept over a
rescan, the BRIN estimate left out; every participant building its own
bitmap, no waiting for the bitmap, no reinitialization, no partial
bitmap made, a correlation of 0 for an index not btree.

`test/greengage/sql/index.sql` compares with Tessera off on Greengage 7:
a btree bitmap, BitmapAnd at `tessera.bitmap_page_rows` 0 and BitmapOr,
a lossy bitmap at a `work_mem` of 64 kB and the rows it fetched in the
table's statistics on the segments, an empty bitmap, a limit above, a
nested loop's inner side read again, updated and deleted rows with pages
of the bitmap left without a visible row; on one segment in utility mode
the pages counted against the core's, and a limit on a nested loop's
inner side that stops the bitmap in its middle; a bitmap of Greengage's
bitmap index, alone and under BitmapOr and BitmapAnd with a btree's,
stays the core's. Mutations fail it: the page's first row not counted,
the scan ended at a page without a visible row, the bitmap index's
stream taken.

### Index mode

The same hook takes each of the core's unparameterized, serial index
scans (`IndexPath` of an `Index Scan`, not an ordering by distance) and
adds the node over it (`tess_heap_index_path`), `TessFilter` above when
the core's scan checks clauses: the core's path is the child, and the
node's `PlanCustomPath` keeps the core's `IndexScan` plan whole but for
its clauses, which the filter evaluates, the index's too, and its
projection, which becomes the relation's columns
(`build_physical_tlist`), so that the scan returns the tuple as the page
holds it. The filter takes the clauses the core's scan checks
(`indrestrictinfo`): a partial index's predicate may imply some, which
the core's plan leaves out, and so does the filter; where it implies
them all, the node stands alone. The path keeps the index's order (its
path keys), so an `ORDER BY`, a merge join or a limit above takes it
without a sort; its rows are the tuples the index's conditions select,
the filter's the core path's, at nine tenths of its cost.

The node runs the index scan as its child, one `ExecProcNode` a row: the
core keeps the index's keys, runtime keys and parameters, arrays,
rechecks of a lossy index and its direction. Each row the scan returns
goes into the batch as the tuple where it lies
(`tess_heap_batch_append_slot`), up to the batch's size or the bound of
a limit above. The batch pins the row's page unless one of its last
eight pins holds it: the rows of a few pages may come in runs that take
turns, and each pin saved is a pin and a release less in the backend's
bookkeeping of pins. The node saves the slot's rows their copies,
deforms only the columns asked for and lets the filter above run in
batches. A rescan passes a changed parameter to the child and rescans
it: a btree scan that reached its end starts again by itself, one a
limit stopped in the middle does not.

The work that dominates, a descent into the index and a visibility check
a row, is the core's in both modes, so the gain is smaller than a
bitmap's, and it turns into a loss where the batch's pins or the node's
setup outweigh it: an index out of the table's order pins a page a row
besides the core scan's pin (a scattered index took 21 % more than the
core's scan), and a few rows pay the setup of the node's plan (one row
took 11 µs against 6, the first 10 of an order 12 against 8). The path is
therefore offered only for an index whose order follows the table's by
at least `tessera.index_min_correlation` (0.8 by default; the core's
btree estimate: the first column's correlation from the statistics,
three quarters of it for several columns) and at least
`tessera.index_min_rows` rows expected (1000, a limit counted); 0
disables either gate. At 2 M rows of an ordered `id` (bench/pg/index,
pg-index-MqHyUH, 11 runs): 10 % of the rows aggregated 6.2 ms against 7.2,
3 % 1.8 against 2.2, 5 % skipped by an offset 2.9 against 3.3, a range in
the index's order 1.7 against 2.0, a range with a clause on another
column 3.1 against 3.5.

`test/sql/index.sql` compares with Tessera off: an aggregate over a range,
a range with a clause on another column in the index's order, a backward
scan, a row-wise clause, a scan without clauses under an offset, the
gates (a short scan, a small limit, a scattered index) and the same at 0,
updated rows, a parameter of the index condition per outer row, a
nested loop's inner side under a limit rescanned in its middle, and a
partial index whose predicate implies a clause the filter leaves out.
Mutations fail it: a row of the scan skipped, the child not rescanned;
the child's clauses kept only cost time.

### Ranking the full scan

The node's paths cost a share of the core's (`tessera.scan_cost_factor`),
but the node's full scan exceeds the core's by far more than its index
scans do: over `bench_idx` (2 M rows) the full scan with its filter took
7.6 ms against the core's 27 to 38, its index scans 1.2 to 1.4 times the
core's speed. Costed as the core's, the index scans kept the ranking the
core gives them, and the planner took them far past the share of rows
where the node's full scan is the faster: an index-only scan up to half
of the rows where the full scan wins from a quarter (15.1 ms against
7.6), a bitmap of the scattered `k` up to 30 % where it wins from 12 %
(18.7 against 9.0), an index scan of the ordered `id` up to half where it
wins from 13 % (28.9 against 8.9).

So after the node's paths of a relation are added, the hook ranks the
paths of its serial list, and then of its partial list, by a model of
their times (the parameters of [costs.md](costs.md), which
`bench/pg/scancost` fits by least squares): the full scan by the table's pages and rows; an
index-only scan and an index scan by the rows the index's conditions
select (an index-only scan's rows on pages not all visible, `allvisfrac`,
as an index scan's); a bitmap by its pages and rows, a row costing more
for an index out of the table's order, whose bitmap is built from rows in
no order of their pages. Those prices hold one batch clause on a column
no varlena precedes; the filter's further work counts over the rows
entering it (all the table's for a full scan, those the index gives
otherwise): each later clause, in the planner's order, over the rows the
earlier ones left (an index's own conditions leaving every row it gave),
a batch clause at 1.4 ns a row, a clause by rows at 5.8 and 4.8 an
operator of the core's cost of it, and a clause's column past a varlena
at 4.5 to deform, the first clause's too (pg-scancost-JFWpYj: full scans
of `bench_mixed` and `bench_narrow` with such clauses, on every row and
on half, within 0.6 ms of their times). A bitmap's pages are the core's estimate for
rows at random places (`compute_bitmap_pages`), moved toward the pages
its rows fill in the table's order by the square of the index's
correlation, as the core weighs an index scan's reads: the core
estimated all 14 500 pages of `bench_idx` for a bitmap of 10 % of the
ordered `id`, which read 1 450. A scan in the partial list takes the
workers' start and finish, then its serial time shared among the
participants: the leader reads a page in the serial time c a page, a
worker in c and a toll for a page of the shared buffers it reads first,
so a worker counts c / (c + toll) of the leader; the pages are the
table's or the bitmap's. A partial index or index-only scan counts
instead a worker at `tessera.index_worker_share` of the leader's pace
(the core's parallel btree scan hands its leaf pages on one at a time),
the leader reading alone while the workers start, half the start and
finish: two workers sped 30 % of the ordered `id` 1.7 times and 20 % of
the scattered `k`'s index-only scan 1.4 times, where the toll a page
counted 2.1 and 2.2 and put the parallel index scan of 15 % 0.4 ms
short, before the parallel bitmap (`bench/pg/scancost`, pg-scancost-paePJX:
0.50 within 4 % of ten samples; with the choice at 15 % the parallel
bitmap, 5.4 ms against 5.7). A worker is a process begun for the query, and fork
gives it no mapping of the leader's pages: the core's workers pay the
toll alike, but a page of the node's full scan takes a quarter of the
core's time, and two workers sped the node's full scan of `bench_idx`
1.2 times, the core's 1.9 (target/bench-runs/pg-workers-nIhBf4).
A scan of the core's is timed as the node's of the same kind, which is
a floor of the core's own time: the node reads each faster. On this machine (pg-scancost-PdAvZF) the full scan took
0.26 µs a page and 2 ns a row (its six tables within 12 %), the
index-only scan 15 ns a row, the index scan 29 (both within 4 %), the
bitmap 0.17 µs a page and 19 ns a row, 8 more for a scattered column
(within 5 % but at 1 %). From the slowest by the model, each of the
node's unparameterized paths costs just below (0.99) the cheapest of
those the model finds slower, never lower, so that the relation's
cheapest cost, which the joins above read, hardly moves; a path above
that cost is added again at it, and an ordered index scan stays beside
an unordered path for a sort's comparison. Paths the core's add_path
dropped join the ranking, made anew: the full scan, from a sequential
scan of the node's own where the core had dropped its own for an index
scan it costs less, serial or partial alike, and the node's bitmap of an
index whose serial scan the list holds, where the core had dropped its
bitmap for the ordered index scan (a bitmap of 10 % of the ordered `id`
took 4.0 ms, the index scan 5.7). The node's partial full scan no longer
waits for the core's serial sequential scan, which the core drops while
keeping the partial one. The core's own costs do not rank: its time a
unit of cost varied four times over its bitmaps. Left alone are a table
past `effective_cache_size`, whose pages may come from the disk, and a
relation with a clause row by row, which costs more a row than the
model counts. `bench_idx`'s scattered `k`, of correlation near 0, holds
its rows in fewer pages than rows at random would fill (9 300 of 14 500
at 10 %), which the correlation does not tell, so there the full scan is
taken for a bitmap somewhat faster (8.1 ms against 7.0). Over `bench_idx` (bench/pg/index, pg-index-rwNxrI
before, pg-index-2VuaPl after, 11 runs, the core's time in the second):
a bitmap of 30 % 18.3 ms before, 9.1 after (26.8), of 15 % 9.5 and 8.5
(13.5), an index scan of half the rows 28.9 and 9.1 (35.3), an
index-only scan of half 15.2 and 7.8 (21.9); the other cases kept their
plans. The whole ranking, pages by correlation and the partial list
(pg-index-HNnncD and pg-index-w2-I2dXyl before, pg-index-9NpKug and
pg-index-w2-CpwKrS after, 11 runs): serially the ordered `id` at 10 %
5.6 ms before, 4.0 after, through the bitmap (the core's 7.0), at 3 %
1.7 and 1.2, 5 % under an offset 2.7 and 1.8; with two workers a bitmap
of 30 % 16.7 and 7.7, an index scan of 30 and 50 % 11.0 and 16.5, 7.5
and 7.7, an index-only scan of half 11.7 and 7.1, the ordered `id` at
10 % 5.7 and 4.0, where the core's parallel index scan took 5.2.

The two lists compare by the model as well. The serial ranking leaves
the fastest serial scan's time and cost, their ratio the serial list's
price of a unit of time, and each of the node's partial paths costs its
time at that price, less `parallel_setup_cost`, which the gather over it
adds back: the core's choice between the gather and a serial path then
follows the model, and a partial path the model finds not worth its
workers rises, leaving the list to be added again at its cost, since
add_partial_path would keep the cheaper original. It stays below the
slower scans and below a core's scan the model times alike, a floor of
the core's, so the core's own partial scan never costs less beside it.
Before, the partial list's costs followed the core's partial paths, and
the choice followed the core's, whose rows take four times as long: a
partial full scan at 0.99 of the core's parallel index scan beat a
serial bitmap at 15 % of the ordered `id`, 6.85 ms against 6.1, a serial
full scan stayed where the partial one was faster. `bench/pg/scancost`
fits the start and the toll from the full scans with two workers, with
the leader and without it, and a parallel count of `bench_tiny`
(pg-scancost-oxfz57: 1.85 ms and 0.83 µs a page, the core's 1.79 and
1.01; the leader's head start while the workers start, 0.2 ms, is left
out; the model's times within 0.4 ms of five tables' of six, and the
toll ≈0.6 µs where the rows go uncounted by a clause). With two workers
(bench/pg/index and win, pg-index-w2-h9uCys and pg-win-w2-6HsOzQ before,
pg-index-w2-8FhAwh and pg-win-w2-WBSDeP after, 11 runs): 15 % of the
scattered `k` 8.9 ms before, 7.1 after, through the partial full scan;
10 % of it counted 3.2 and 2.9, summed 3.3 and 2.9, through the parallel
index-only scan; the wide table 4.1 and 3.8, serially; the ordered `id`
at 10 % 4.1 and 4.3, through the parallel index scan for the serial
bitmap. The model's full scan was a count with one clause on the first
column then, and a query that read more of a row took longer than it
counted: over `bench_mixed` a clause by rows on a text after a clause on
the first took 5.1 ms serially against 2.2 by the model, which kept it
serial, 5.0 ms against 4.0 in parallel before, and two clauses on the
first and the fourth column 3.6 against 3.5. With the filter's work
counted (pg-win-w2-ZR6Igm) both go parallel again, 4.2 and 3.3 ms; the
serial runs and the index family kept every plan.

`test/sql/index.sql` ranks a table of 60 000 rows: a few rows of the
scattered index keep it and of the ordered one take its bitmap, most
rows take the full scan, an index-only scan, an index scan and a bitmap
alike, an order under a limit keeps the index, with two workers the
node's partial full scan stands in place of the core's parallel index
and index-only scans at 35 % of the rows, below it the node over the
core's parallel index-only scan at 15 % and parallel index scan at 5 %,
without the leader too and rescanned under the gather in a join, but not
over the core's parallel index-only scan of so small a table at the
workers' default start, and a table past `effective_cache_size` keeps
the core's costs. Mutations fail it: no
ranking, a ranking without the times, no full scan made where the core
had dropped its own, no check of the cache, no ranking of the partial
list, no correlation in a bitmap's pages, the full scan alone ranked, no
bitmap made where the core had dropped its own, the partial full scan
waiting for the serial sequential scan, no node over the core's
parallel index scans, such a path in the serial list, and the workers'
start not counted, and a clause by rows past an index's condition keeps
the full scan at a quarter of the rows. `test/sql/parallel.sql` shows a
scan of 200 000 rows serial at the model's default start, parallel at a
lower start without the toll and serial again at a toll of 10 a page,
parallel at the defaults with a clause by rows past the first where a
batch clause keeps it serial, and at a lower start with a first clause
past a varlena where one on the first column keeps it serial; the other parallel
cases of the suites set the start and the toll to 0, which would keep
their small tables serial. Mutations fail them: no tie of the partial
list to the serial one, no rise of a partial path's cost, no toll, no
start, the core's divisor of participants; no filter in the model, no
selectivity of the earlier clauses, an index's conditions counted again,
no deforming past a varlena, no operators of a clause by rows. In
`test/sql/index.sql` at a start of 380 the node's parallel index-only
scan is taken where a worker keeps the leader's pace, the leader's head
start deciding it, and the partial full scan at a tenth of it; mutations
fail it: no head start, the worker's share left out, the toll a page in
its place.

### Index-only mode

The hook takes the core's unparameterized, serial index-only scans the
same way (`IndexPath` of an `Index Only Scan`), with the index-mode
gates but for the correlation: an all-visible row reads no page of the
table. The plan keeps the core's `IndexOnlyScan` without its clauses,
which the filter above evaluates, those a partial index's predicate
implies left out as in the index mode: the index may lack their columns.
Under a pack the core's scan cost as much as without Tessera
(×0.89–1.01, pg-index-fiwEia): a profile of 10 % of 2 M rows counted
gave the index's own work, reading its leaf pages and checking its
condition, 35 %, the visibility map 8 %, filling the slot from the index
tuple 14 %, and the executor's round a row (`ExecScan`, `IndexOnlyNext`,
the expression context reset, the projection, the call of the node)
30 %, the pack 8 %.

The node drives the child's scan itself, as `IndexOnlyNext` does, but
not through its `ExecScan` and a call of the node a row: it computes the
runtime keys when they are not ready (as `ExecIndexOnlyScan` does),
begins the scan with the child's keys and instrumentation, and takes
`table_index_getnext_slot` into the child's slot, in the child's
direction, up to the batch's size or a limit's bound: the table AM finds
the next index entry, reads the table's page only where the visibility
map does not show it all visible, takes the page's predicate lock and
fills the slot from the index tuple; a lossy index's condition is
rechecked on the slot, as there. PostgreSQL 19 and 18 have no
`table_index_getnext_slot`: there the node runs the steps of their
`IndexOnlyNext`, in a copy of its loop. A builder copies the slot's
columns, the index's, into a batch, by-reference values too, since the
index tuples live only until the scan leaves their page; the batch given
out is the node's own, whose column n, the relation's attribute n + 1,
is the index's column that holds it (the index's targets that are the
relation's columns and that the index returns). The child's
instrumentation counts the rows a batch at a time, so `EXPLAIN ANALYZE`
shows them and the core's `Heap Fetches` under the node. A rescan passes
a changed parameter to the child and rescans it at once: the node never
calls it, which would rescan it on changed parameters. In a parallel plan
the node stands over the core's parallel index-only scan, and in the
index mode over its parallel index scan, as a partial path beside the
core's (`add_index_paths`, the index mode's gates, `tessera.scan_cost_factor`
of its cost, a participant's rows): the core's scan divides the index
among the participants through its own shared memory, which the walk of
the plan's nodes sets up since it goes into the node's children, and
the index-only scan's descriptor comes begun from there
(`index_beginscan_parallel`). The node is parallel-aware for its shared
counters alone: its callbacks begin no parallel scan of the heap in
these modes. The partial path is made only where the model's time of
the partial scan, the workers' start in it (Ranking the full scan), is
below the relation's fastest serial scan, the serial ranking's: the
core's costs, which the node's paths took a share of, weighed the start
against the core's own slower rows, and at 10 % of bench_idx the node's
parallel index-only scan took 3.3 ms against 3.0 serially, its parallel
index scan of the ordered id 4.8 against 4.0 for its serial bitmap, with
the modules loaded in every worker then. With two workers
(bench/pg/index, pg-index-w2-J73BSo, 11 runs, the core's in parallel
after): 20 % of k counted in 5.2 ms, 6.2 serially, the core's 6.2; with
the modules preloaded into the postmaster and the model of a partial
scan (pg-index-w2-8FhAwh) 10 % of k is counted in parallel too, 2.9 ms
against 3.2 serially (3.4). At 2 M rows
(bench/pg/index, pg-index-fiwEia before, pg-index-EG1H30 after, 11 runs,
the core's time in the second run): 10 % of a scattered k counted 3.9 ms
before, 3.1 after, the core's 4.3; 1 % 0.39 and 0.31 (0.42); half of it
19.6 and 15.6 (22.0); summed 3.7 and 3.2 (4.3); 5 % under an offset 1.6
and 1.5 (1.6); the first 5 % in the index's order to a limit 2.0 and 1.6
(2.2); w grouped 4.0 and 3.4 (4.4).

`test/sql/index.sql` compares with Tessera off: a range counted and
summed with `EXPLAIN ANALYZE`, NULL keys, the index's order forward and
backward to a limit, a composite index with an included column and a
clause on its second column, text keys in and out of order, rows to a
row-wise parent, the gate of a short scan, pages not all visible after
updates and deletes (the heap fetches shown), a parameter of the index
condition per outer row and an initplan's value as a key, nothing found,
and a partial index whose predicate implies a clause on a column it
lacks, with a clause left to the filter, with none, and with one of no
column under a limit. Mutations fail it: the child rescanned only
without changed parameters, the direction always forward, the runtime
keys not computed first, the rows not counted, every attribute taken
from the index's first column.

### Lookup mode

A hash join in its index lookup mode (TessHashJoin, Index lookups)
reads its inner side through TessHeapScan in a mode of its own: the
scan finds the rows of a batch of keys the join gives, through a btree
index, in one index scan with the keys as an array.

The plan of a lookup scan names its relation, the index, and the
lookup's scan key: index attribute 1, `BTEqualStrategyNumber`, the
operator's function, its input collation and its right-hand type as
the subtype, as the core's index scan builds an array key
(`ExecIndexBuildScanKeys`). At its start the node opens the index with
the relation's lock mode, unless the plan is only explained, and begins
an index scan of that key (`index_beginscan`, the snapshot
`es_snapshot`). The join gives it an array of keys of the outer side's
type, as SQL values (a date stays a date, a text a text,
`tess_heap_lookup`); the node puts the array into the key as an array
key (`SK_SEARCHARRAY`), rescans the index (`index_rescan`), and fills
its batches from the index fetch (`table_index_getnext_slot`, on
PostgreSQL 19 and 18 `index_getnext_slot`), each row
the tuple where it lies on its pinned page
(`tess_heap_batch_append_slot`), as its index mode does. A btree sorts
the array, drops its duplicates and NULLs at each rescan and walks its
leaves from key to key, so the join neither sorts nor deduplicates. The
visibility of a row, HOT chains and killed entries are the index
fetch's; a btree never asks for a recheck, and the node refuses one.

Every place where the node chooses between its modes takes the lookup
mode: its start begins no heap scan, it sets up no parallel heap scan,
a rescan rescans no heap scan, it shows no pages, and its batches come
from the lookup. A rescan forgets the keys: until the next call the key
reads as NULL and finds nothing. So the join rescans its inner child,
which TessFilter passes down to the scan, and then makes the call. The
array lives in a context of the join that is reset only before the next
batch's call: the btree reads it when the scan starts fetching and
keeps pointers into it while it runs. EXPLAIN shows `Lookup Index` and
`Lookup Key`; the join counts the btree's descents
(`tess_heap_lookup_searches`), since in a parallel plan only the join
shares its counters.

The lookup scan's path is made only inside the join's path
(`tess_scan_lookup_path`) and never enters the relation's lists of
paths: no other plan may take a scan nobody gives keys. Its eligibility
is the node's own (`relation_supported`, `plain_heap_relation`: no
inheritance parent, no lateral reference, no row marks, no sample, the
heap access method), with no pseudoconstant restriction, which would
put the core's gating `Result` above the scan; the relation's clauses
go to TessFilter above it by the scan planner's helpers, all of them,
in their security order.

Refused: a parameter of the core's plan the join sets for an index scan
of `key = ANY($p)`. The core accepts a parameter only from its own
nodes: `finalize_plan` rejects one a CustomScan sets, EXPLAIN cannot
name its owner, and a way around it (a placeholder replaced after
planning, the dependencies written by hand through the subtree) is
fragile. Refused: a callback of the C API for the keys; both nodes are
of one module.

## TessPack

`TessPack` turns the rows of an ordinary child into batches. It is the
boundary between PostgreSQL's row-wise plans and Tessera's batch nodes, so
that a batch parent can stand above any core path without a patch to
PostgreSQL. Above a plain heap table `TessHeapScan` takes its place; the
pack remains for any other child: a sort, an aggregate, a scan the heap
scan refuses.

Batch nodes are `CustomScan` nodes. Where a batch node's input is a node
of PostgreSQL's, `TessPack` gathers its rows into batches; where a
PostgreSQL node reads a batch node, the batch node serves it rows, one per
call, from its batches:

```
PostgreSQL node             reads rows
    ↑ rows
batch node → batch node     pass batches, 64 rows each
    ↑ batches
TessPack                    packs rows into batches
    ↑ rows
PostgreSQL node
```

### Planning

A parent never creates the pack path directly. It asks
`tess_batch_input_path` for a batch child over the path it has, and when
no node reads the relation natively the helper calls the `wrap_rows`
callback the pack node registers under `tessera.pack`. The pack path copies its child's planner properties: rows,
costs, path keys, parallel safety and number of workers, and clears
parallel awareness: over a parallel scan of the core each participant
packs its own rows, and the node shares nothing. The path costs its
child's cost and the copying: `tessera.pack_value_share` (0.4) of
`cpu_operator_cost` a value and one more a row, as the builder took
7.8 ns a row of nine columns and 1.6 ns of one where the core's
aggregate above took 21 ns a row it costs 0.0225; a heap batch one value
a row, its reference; forwarded batches nothing. The pack path exists only as a
child of a batch parent; the module adds it to no path list.

When the child is a sequential scan of a plain table whose targets are all
columns of it, `wrap_rows` plans the scan with the relation's physical
target list (`build_physical_tlist`): the executor then finds nothing to
project and the scan returns its buffer tuple slot. The pack's own target
list stays the one its parent gave it, so a parent that preserves the
pack's layout keeps working, and `PlanCustomPath` builds an explicit layout
with every relation column as a batch column and each target mapped to its
column. A table with dropped or missing columns, whose scan must project,
or any other child keeps its own target list, and the plan uses the dense
layout: the child was planned with its exact target list, so child
attribute N is target N. In both cases the pack has no qualifier of its
own: the relation's clauses are evaluated by the child, or taken over by a
filter above. A pack path is never parameterized, since the path helper
refuses such a template.

When the child is a subquery scan without clauses, whose targets are all
columns of the subquery and whose subquery is planned as a batch path,
`wrap_rows` marks the path for forwarding: the pack packs nothing and
hands the batches of the plan under the subquery scan to its parent.
PostgreSQL keeps the subquery scan in the plan for the subquery's range
table, unless the scan is trivial, in which case it drops it after
planning and the pack's child is the batch node itself. The explicit
layout `PlanCustomPath` builds from the subplan's layout, mapping every
target to the column of the subplan's target of the same number, holds
either way. A subquery scan with a clause of its own, or over a subquery
whose plan is not a batch path, is packed as any other child.

### Execution

`BeginCustomScan` reads the plan, initializes the child and binds the
result slot through the output helper. The batch provider is created at
the first execution, once the parent's request is frozen and the child's
first slot is known: PostgreSQL initializes the plan top-down, so the
parent sends its request only after the pack node's `BeginCustomScan` has
bound the slot. A buffer tuple slot gets a heap batch (`TessHeapBatch`,
[runtime.md](runtime.md)): the rows are kept as tuple headers pointing
into their pages, which stay pinned until the batch is released, and a
column is deformed only when a consumer asks for it, for the rows it asks
for, resuming each row from where an earlier request stopped. So a
filter's batch clause deforms its column for every row, its residual and
the columns a parent reads only for the rows that survived, and nothing
is copied. Any other slot gets the builder, which copies every column of
every row. The batch size is the request's `max_batch_rows` capped at 64
rows, or 64 when the request leaves it open. A request for rows is an
error: the pack node serves batch-aware parents only, and a row-wise
parent never plans one.

Each execution first returns the previous batch to its provider, which is
an error while the parent has not finished it, then fills up to the batch
size from the child and publishes the batch; once the child is exhausted,
it publishes the remaining rows and afterwards returns nothing. The
request's column masks are still not read: laziness comes from the
consumers' own column requests. Rescan clears the output, rescans the
child and starts a fresh batch. The node is parallel-safe whenever its
child is and keeps no shared state. When the parent bounds the rows it
needs, through the node kind's `set_tuple_bound` callback, the pack node
forwards the bound to its child and pulls no more rows than that, so a
sort below stays a top-N sort and the last batch may be short.

When forwarding, the node stands on the unary helper without a process
callback: the batch source is the subquery scan's subplan, or the child
itself when the planner dropped the scan; the parent's request reaches the
source through the layout's map, the source's slot is returned as the
node's, and a rescan goes through the subquery scan, which is how a
changed parameter reaches the subquery's plan. The subquery scan itself is
never executed, and `EXPLAIN ANALYZE` shows it so. A bound from a limit
above reaches the source's node kind.

With `VERBOSE`, `EXPLAIN` shows `Batch Size` and `Rows Kept As` (`heap tuples` or
`copies`, or `forwarded batches` with the number of `Batches` forwarded
under `ANALYZE`) once the node has executed, since both follow the parent's
request and the child's slot, and with `ANALYZE` the number of `Batches`
and, for kept tuples, the `Deformed Datums`, the `Restarted Datums`
(values read by walking a row's tuple again from its start, see
[runtime.md](runtime.md)) and any
`Copied Tuples` from slots without a page; the row counts are corrected by
the output helper, so the node reports the rows it packed.

### Tests

The `forward` suite covers the pass-through: an aggregate and a limit above
a subquery with `LIMIT` or `OFFSET`, with the subquery scan kept or dropped,
targets that are not the subquery's first column, a bound from the limit
above, a correlated subquery rescanned with a changed parameter, a sort under
the subquery's limit, a clause of the scan's own, an empty result, and the
same rows with Tessera off. The [pack test](../test/tessera_pack_test.c) is a stand-in for a
batch-aware parent built on the unary helper: its hook wraps the sequential
scan of every table named `pack_*` through `tess_batch_input_path` and puts
the sink above it, which serves the rows of the batches to the executor.
With `pack_test.trim` set, a trim node of the same kind stands between
them: it keeps the rows whose first column is at most the setting, forwards
the pack node's batches to the sink, and shows the request the helper
derived. The SQL scenario shows the plan and its rows with NULL values,
batch sizes following the request and the cap, an empty child, an early
stop by a limit above, rescan through a correlated subplan, a scrollable
cursor that PostgreSQL serves through Material, a parallel worker, the
enable switch, the trim node removing rows and skipping emptied batches,
stopping after its first batch and passing the smaller batch limit down,
and the error of a parent asking for rows. The GUCs `pack_test.batch_rows`,
`pack_test.trim`, `pack_test.stop` and `pack_test.rows_mode` drive it.

## TessFilter

`TessFilter` applies the clauses of a base relation to batches in the
planner's order: those the [expression compiler](expr.md) supports run as
batch filters over the function registry, the others row by row, each over
the rows the ones before it kept.
It is the first node of the chain that does work on batches and stands
above the native scan, which reads the table's pages itself or the rows of
the core's index scan: `TessHeapScan → TessFilter → parent`.

### Planning

The module's `set_rel_pathlist` hook, after the hook it replaced and the
enable switch, considers a plain `SELECT` over one heap table, or a
partition or inheritance child with the clauses the core translated from
its parent, without sampling, row marks or lateral references, with at least one
clause and none pseudoconstant, since the planner gates every scan of such
a relation with a `Result` node that would stand in place of the node's
children. The clause the planner evaluates first must be a batch filter,
which needs the kernels module loaded at planning time: `order_qual_clauses`
is private, so the hook repeats its key, the lowest cost within the lowest
security level, a cheap leakproof clause counting as level zero, the first
of equals. With a non-parameterized sequential scan in the path list, the
hook adds a path over a batch input over a copy of that scan, the native
scan, at first at `tessera.scan_cost_factor` (0.9) of the scan's cost;
the scan model then ranks the node's scans of the relation, full and by
index, against one another and the core's ([Ranking the full
scan](#ranking-the-full-scan)). When
the relation may be scanned in parallel, the hook adds a partial path the
same way over the core's partial sequential scan, so that a `Gather`
above runs the node in every participant over that participant's share
of the pages: the path keeps the core scan's number of workers and rows
per participant, and is parallel-aware, as the template is, since the
node shares its counters (`EXPLAIN` prefixes it with `Parallel`); the
scan below divides the work. Without a `Gather` of its own, an aggregate
above the relation gets the core's partial aggregate over the node's rows
in each worker.

A relation whose clauses all run row by row (`LIKE`, a text comparison,
the plain clauses without the kernels module) gets the node's path too,
over the native scan, at the same nine tenths of the sequential scan's
cost, and a partial path next to the parallel one
(`tess_filter_row_path`): the node's rows cost less than the core scan's
under any parent, a row-wise one included (`bench/pg/rowwise.sql`:
`bit_or` over `LIKE` 9.4 ms against 11.2), and a batch parent above reads
its batches instead of a pack's copies. An inner, semi, right or right
anti hash join above it may hand it its Bloom filter, which then reaches the rows
before the row-wise clauses
([key-filter](../openspec/specs/key-filter/design.md)). Such a node
shows no `Batch Filter`.

On Greengage an append-optimized table without clauses, whose blocks the
pack node reads itself (TessPack), gets the node's path too, without a
clause, over that pack, at the same nine tenths of the sequential
scan's cost: a row-wise parent, a Motion, the core's aggregate, join or
`Append`, then reads the table through Tessera, which the pack alone
could not serve, since it gives batches only and computes no target.
The node keeps every row, shows no `Batch Filter`, takes no hash join's
Bloom filter, which only saves a clause's work, and forwards a limit's
bound to the pack. A batch parent reads the pack itself, at the node's
cost, through the node's `batch_input` callback, which
`tess_batch_input_path` calls: the node stays only where it computes
targets the pack does not have. Over ClickBench's table of 10 M rows by
column on three segments, the queries whose aggregates stay the core's
ran 10 to 20 % faster (Q19 406 ms against 507), and those of TessAgg kept
their plans.

Over a foreign table that a source reads ([source.md](source.md)), the
node stands above the source's path, serial and partial, with the
clauses the source does not check exactly; a source that checks them
all stands alone. The source answers for each clause at planning, and
the filter's path records the clauses it keeps and those the source
answered for. Its `PlanCustomPath`, handed every clause of the
relation, keeps its own and refuses (`XX000`) a source plan with
qualifiers and one without a clause the source answered for among its
expressions. It costs the source's path and the clauses it keeps as
`cost_qual_eval` counts them, their start cost to the start and to the
total and their cost for a row times each row the source returns to
the total, with neither `tessera.scan_cost_factor` nor the
scan model of the heap; its rows are the wrapper's offered path's. Rows
the source skipped or removed count in no line of the node.

Two things make the node possible before that scan. The planner gives
every scan of the relation its clauses, so `PlanCustomPath` takes them
away from the sequential scan below the pack node, after checking they are
the ones it received, and the scan produces every row. And the columns the
clauses need but the query does not are absent from the relation's target,
so the scan below is planned with a target extended by them, while the
node keeps the relation's own target through an explicit layout that maps
each target to the child's column and hides the rest. The clauses arrive
in the planner's order and keep it: those the compiler supports go into
`custom_exprs`, the others into the plan's qualifier, and the plan data
records for each clause in turn which kind it is, so a cheap guard stays
in front of the division it protects and a security qualifier in front of
what it hides, whichever of them runs in batches. The node declares that it projects: PostgreSQL
installs a projection the query needs into the node's target list instead
of a `Result` above it, and the plan's layout is the projected one over
the child's target list as the scan tuple, derived when the plan is read.

### Execution

`BeginCustomScan` compiles the batch clauses against the child's layout,
since PostgreSQL rewrites the clauses to reference the scan tuple, which is
the child's target list, and stands on the unary helper with the clauses'
columns as its filter columns. Per batch, the expression context is reset
once and the clauses are applied through `TessQual`
([runtime.md](runtime.md)) in the recorded order, each over the rows the
previous ones left: a batch clause is bound and applied to the mask, and a
run of row-wise clauses fetches its columns with the narrowed mask, shows
each row to `ExecQual` through the scan tuple slot, and clears the bit of
a row it rejects. A hash join above may hand the node its Bloom filter,
which the capability [key-filter](../openspec/specs/key-filter/design.md)
describes: the node checks it before its first row-wise clause, or,
when all its clauses run in batches, before them all, so that they read
their columns only for the rows it passed, while over windows of 4096
rows shown to each it keeps no larger a share than the clauses keep;
else behind them. A batch-aware parent receives the child's slot with
the whole batch; an ordinary parent receives rows through the helper. With
computed targets the helper publishes the projection provider's wrapper of
each batch instead ([runtime.md](runtime.md)), which computes a column
when a consumer asks, for the rows asked for: a limit above narrows the
rows first. The node forwards no tuple bound, since it removes rows,
but without a clause.

In a parallel plan the node shares only its counters: the leader lays
their rows out in the node's chunk (`TessSharedStats`,
[runtime.md](runtime.md)), a worker attaches to its own, each stores its
counters when the executor shuts the node down after the plan's last
row, and the leader shows the totals.

`EXPLAIN` shows the batch clauses as `Batch Filter` and the others as the
core's `Filter`, each in the planner's order; with `ANALYZE`, the rows removed by each part, per loop,
and, when there are any, `Rows Removed by Bloom Filter`, the rows with a
key that a join's filter rejected, and `Rows Removed by NULL Key`, the
rows its check removed for a NULL key
([key-filter](../openspec/specs/key-filter/design.md)), and with
`VERBOSE` too the helper's batches and rows and, with computed targets,
the `Computed Datums`, all summed over the participants of a parallel
plan. The core's `Rows Removed by Filter` counts every row the node
removed, by any of these, since the helper reports them all.

### Tests

`test/sql/filter.sql` compares the rows of every query with Tessera on and
off through one function: every comparison, a value chain, the commutator,
the unary minus, a column only the clauses read, no column at all, a
projection above the node, more than one batch, batches left empty, a
parameter and a NULL parameter through a generic plan, a pseudoconstant
clause, a correlated subquery, the limit node above, a residual text
comparison, the planner's reordering of a text comparison and of an
expensive predicate behind a cheaper int4 clause, a null test that keeps
the node away, the separate removal counts, a join of two filtered
relations, the planner's order in front of a division by zero, a batch
clause after a row-wise guard, a row-wise clause between batch ones, a
policy's row-wise guard before a cheaper user division, two computed
sides of a comparison and of a sum's argument, conditions of several
parts (`OR`, null and boolean tests, `IN` and `NOT IN` with a NULL, a
division behind an `OR`), conditional values (`CASE` in a clause and under
`sum`, a simple `CASE` with a text branch, `COALESCE`, `NULLIF`, a division
behind a `CASE` condition), a parallel
worker, a scrollable cursor, an `UPDATE`, and the switch off. The
parallel suite runs the node under a `Gather` with two workers (see
TessHeapScan).

## TessAgg

`TessAgg` (`nodes/agg.c`, with its table of groups in `nodes/agg_group.c`,
its generic aggregates in `nodes/agg_generic.c`, its key dictionaries and
`DISTINCT` sets in `nodes/agg_keydict.c` and its spill in
`nodes/agg_spill.c`; its planner `nodes/agg_planner.c`) computes the
aggregates of a query without `GROUP BY` over the
batches of a batch child and returns the one result row, in place of the
core's plain `Aggregate`, which would receive the child's rows one at a
time: `TessHeapScan → TessFilter → TessAgg → parent`. It handles
`count(*)`, `count` of an expression of any type, `sum` of an int4
expression, and `min` and `max` of an expression of a type the node
holds as an integer (int2, int4, date and bool as int4, int8, timestamp,
timestamptz, time and money as int8; `bool_and` and `every` the least boolean,
`bool_or` the greatest) over the
child's columns, computed through the projection provider: a column or
a chain the [expression compiler](expr.md) accepts, with constants and
parameters, by the chain over the batch, anything else row by row (see
"Computing columns on demand" in [runtime.md](runtime.md)); expressions
above the aggregates and `HAVING` are left to the plan's own projection
and qualifier over the aggregates. The extremes of all these types share
the kernels of int4 and int8, registered with their codes: a kernel
reads a Datum's low 32 or all 64 bits and gives back the Datum of the
same value. Kernels of their own would repeat those loops line for line;
the generic path below calls the transition function a row and keeps
its state outside the group's word. On ClickBench's Q7, `min` and `max`
of a date over 100 M rows, the kernels count 43 % fewer cycles than that
path ([2026-11-26-agg-date-min-max](benchmarks/2026-11-26-agg-date-min-max/README.md)).
Any other aggregate without `GROUP BY`
(of text, numeric, float8, int8 states, of several arguments such as
`string_agg(t, ',')` or `corr(x, y)`, of polymorphic ones such as
`array_agg`) goes through the core's own functions: its transition
function is called for each selected row of the arguments' columns of a
batch, as the core's `Aggregate` calls it per row but without a row
handed up, then its final function, or, in a partial plan, its
serialization function for the final aggregation above, which combines
the states (`bench/pg/anyagg.sql`: ×0.36–0.86 against the core). With `GROUP BY` it stands in for the
core's `HashAggregate`: each row finds the record of its keys in the hash
table of [table.md](table.md), whose payload holds the group's aggregate
states, and the groups go out in batches when the input ends.

`SELECT DISTINCT` is grouping without aggregates: at the distinct stage
the node's path stands next to each of the core's hashed distinct paths,
its keys the distinct expressions (`DISTINCT ON` stays with the core).
An aggregate with `DISTINCT` of one argument keeps a table of its own,
without payload, keyed by the reference of the group's record and the
argument (the argument alone without `GROUP BY`), whatever the group's
keys, its pairs hashed by the group's hash folded with the argument's: a
batch's rows go into the aggregate only where they inserted their pair,
NULL arguments dropped by the hash. An
argument a word holds (int2, int4, int8, date, timestamp, time, money,
bool) is its
word; another of a type whose equality hashes (text, numeric, float8,
under its collation, a nondeterministic one too) goes by its number in a
dictionary of its values of the aggregate's own, as a grouping key does,
made anew with the pairs; that holds for `count`, while `sum` and `avg`
(through the core's functions) take integers only, whose value neither
the order of the values nor which of equal ones comes first changes:
`string_agg`, `array_agg`, a float's sum and a numeric one's scale (1.0
and 1.00) would, and stay with the core, which feeds a `DISTINCT`
aggregate its values sorted. An extreme the node computes as its own
(`min`, `max`, `bool_and`, `bool_or` and `every` of a type a word holds)
ignores its `DISTINCT` and keeps no pairs (`distinct_matters`): two equal
values are one word, so the least of the distinct values is the least of
all, as the core's planner reads such an aggregate from an index; of
text or numeric, whose equal values may differ in their bytes, `DISTINCT`
in an extreme stays the core's. Against the core's sorted
`DISTINCT` over the same scan (2 M rows, medians of 7, ms): `count` of
100 000 texts 646 and 62, of numerics 287 and 110, of dates 61 and 20;
grouped by int2, of dates 325 and 54, by int4 of texts 699 and 88;
`sum` and `avg` of int4 71 and 38. The core groups such a query only sorted; the node takes its
`GroupAggregate` or plain `Aggregate` as a template and reads the input
below the core's sort, unless `enable_hashagg` is off (as for any grouping
whose hashed path the core dropped). The groups of a query with such
an aggregate do not spill, and the node takes the path only when the
planner's estimate of its groups before `HAVING`, with their states,
fits `hash_mem` (below), and so does its estimate of the pairs, or, with
`GROUP BY` and a word for every argument, its groups take at most half
of `hash_mem`, leaving the rest to the sets, which then go to disk; only
there do the sets weigh the groups by the most of their bytes and that
estimate while the input is read, so that a set that freezes early
keeps room for the groups still to come, and the cost counts the rows
whose pairs pass that room written and read a level. With
`GROUP BY`, the set of an argument a word holds goes to disk past seven
eighths of `hash_mem`, as a frozen table's rows of generic aggregates
do, on the same machine of `relspill` (`Rows`): after each batch the
machine of each set weighs the node's memory, the groups, every set and
the writers and readers of their levels, and the set's pairs, and past
the fill, with 64 pairs at least, freezes the set. A frozen set takes
no new pair: a row is looked up without insert, a row whose pair it has
drops, and the others write their group's reference, their value and
their pair's hash to the partition of that hash's bits, one of 32 of a
level. Once the input is read every set is emptied, its pairs in memory
counted already, and before the groups go out the levels of each set
are read back, the last written first, each partition into the set
emptied, under the hashes written, the rows that make a pair stepping
the aggregate at their group's record; a partition past the fill
freezes into a level below. Each pair counts once: it is in memory or
in the one partition its hash names. When the groups alone pass seven
eighths of `hash_mem` once the input is read, the sets read back are
read as of the last level, and grow past `hash_mem` rather than freeze
at 64 pairs level after level. Any other set grows past `hash_mem` if
it must. `Memory Usage` shows the sets, their writers and readers;
`Batches` and `Disk Usage` count the pairs' partitions and bytes with the
others', and `EXPLAIN (ANALYZE, VERBOSE)` shows `Spilled Pairs`, the
pairs written.

`UNION` without `ALL` is grouping of the branches' rows by every column:
at the set operation stage (`UPPERREL_SETOP`) the node's path stands next
to each of the core's hashed aggregates over the `Append` of the
branches, its keys the columns, 1 to 16 of them, of any type the
grouping takes (words, or values through a dictionary), and its
child `TessAppend` over the branches' batch paths. The core calls the
hook for every set operation of the tree, and the node takes the one
whose leaves are the relation's (a `UNION` of `UNION`s the core folds
into one is one): above it the core puts a sort and a limit, or the
`Append`, `SetOp` or aggregate of another set operation, and the node
its `TessAppend` or `TessAgg`, all of which read its columns by
position. A set operation within another whose column types differ is
the core's: the core projects its paths to the other's types before it
calls the hook, and that projection looks for the set operation's own
columns, which the node's plan shows as its first branch's (see
"Building paths" in [runtime.md](runtime.md)). So is a set operation
whose column has another typmod than its first branch's, such as
`timestamp` over branches of `timestamp(0)` and `timestamp(6)`: a plan
whose top is the node would describe its rows by the first branch's
typmod, and `CREATE TABLE AS` would make its column so. So are the
operations of a recursive union, whose worktable rescans them. The
groups spill as those of `GROUP BY` do.
With workers the node also builds, once per set operation, the stack of
grouping without aggregates (below): its partial grouping over its
parallel `TessAppend` of the branches' partial paths, `TessGather`, and
its grouping of the participants' groups above. The core builds that
partial `Append` only under its own `Gather`, which gathers every row
before its `HashAggregate` and rarely survives `add_path`, and keeps it
nowhere else, so the node builds it as the core does from the first
partial path of each branch (`union_partial_append`); a branch without
one leaves the operation serial. The estimate of the groups is the
core's, the sum of the branches': the stack wins where the branches know
their values few. With two workers (pg-setop-w2-canmDp, U55gMY against
the build before, TuDL7B, CguE8e) `UNION` of 2.5 M rows with 1000
values the statistics know took 18.2 ms against 33.4 before and 128.8
for the core; the family's other `UNION` cases, whose estimates are
their rows, stay serial.

`INTERSECT` and `EXCEPT`, with `ALL` or not, are grouping of both sides'
rows by every column too: the node's path stands next to each of the
core's `SetOp` paths of a set operation it takes (as for `UNION`),
hashed or sorted, with two batch children, the sides' paths below any
sort, and keys of any type the
grouping takes (words, or values through a dictionary). The node reads
the left side, then the right, each through an input, a projection and a
layout of its own, the keys the sides' columns by position; the scan
tuple adds two aggregates the plan makes, `count(*)` and `sum` over the
side, a constant each side's projection computes, 0 for the left and 1
for the right, so that a spilled row keeps its side. After the input a
group goes out, as its first key values, `EXCEPT` once when only the left
side has rows, `EXCEPT ALL` as many times as the left side's rows exceed
the right's, `INTERSECT` once when both have rows, `INTERSECT ALL` as many
times as the fewer; copies that do not fit a batch go on into the next,
and a batch goes out before the walk moves to the next groups, whose
reading may free the values the batch points into. While no group has
spilled and the table is not frozen, the right side's rows only find
their groups (`table_probe`, the dictionary looked up without numbering
new values) and a row of no group is dropped, as the core's `SetOp` does:
right-side groups cost 15 % of an `INTERSECT` of text. The groups spill
past `hash_mem` as those of `GROUP BY` do, where the core's hashed `SetOp`
would not be chosen. Of equal values of different forms (numeric of other
scales, text under a case-insensitive collation) a group goes out in its
first row's, the left side's, as the core's hashed `SetOp` puts it out
(see the keys' forms below). A dictionary starts
with room for the planner's estimate of the groups; the dictionaries of
a node's keys share that room, a quarter of `hash_mem` together (256
values each at least), which leaves the table its own, and their values
grow past it as the groups come. The cost is the sides' batch paths and
a share of the core's `SetOp` over its own inputs, 0.5 with keys of
words and 0.9 with a key through a dictionary, as measured: 500 000
integers `EXCEPT` a third of them 23.9 ms against 57.8, `EXCEPT ALL` of
1000 values 34.9 against 95.2, `INTERSECT ALL` 60.1 against 170.5,
`INTERSECT` of texts 80.6 against 89.7 (pg-setop-6kROdR).

### Planning

The module's `create_upper_paths` hook, after the hook it replaced and the
enable switch, acts on the grouping stage of the main grouping relation
for a query with aggregates and no `GROUP BY`, grouping sets or window
functions, over an input that is not known to be empty. It collects the
aggregates of the target and `HAVING` and accepts them when every one is a
plain call, without `ORDER BY` (with `FILTER`, see below), whole or the
partial one of a parallel plan, of an aggregate the node combines and the
[function registry](function.md) implements over batches (kind
`TESS_FUNCTION_AGGREGATE`, registered by the kernels module), with an
argument of a type the node holds as an integer (any type for `count`,
which reads NULL flags alone), or, without `GROUP BY` and `DISTINCT`, of
any other ordinary
aggregate of one argument or more, through the core's functions, without
a subplan whose columns, and no placeholder, the batch child's target
has. For such an aggregate `BeginCustomScan` reads `pg_aggregate` as the
core's `ExecInitAgg` does: the transition function with the call
expression a polymorphic one asks its argument types of, the final
function with its extra arguments, or the serialization function of a
partial plan, and the initial value. The states live in a context of the
node's, which a stand-in `AggState` hands the transition functions that
ask for the aggregate's memory (`AggCheckCallContext`), with the node's
temporary context for `AggGetTempMemoryContext`. It holds no `Aggref`
for `AggGetAggref`, which the core's own functions ask for only in
ordered-set aggregates the node does not take; an aggregate with a C
function of a loadable library among its functions, as an extension's,
may ask, and stays the core's. A strict
function skips a row with a NULL argument and, without an initial value,
takes the first kept argument as the state; a new by-reference state is
copied into that context and the old one freed, and what a call
allocates besides goes with the batch's memory. A whole `sum` or `avg` of
numeric, bigint, integer or smallint, and `min` or `max` of numeric, the
node folds itself in place of the transition function, its state its own
in that context: the sum of the values that are decimals (a numeric of at
most 18 digits read from its stored form) or integers (of any size, at
scale 0) in an int128 at the largest scale met, kept below 10^36 in
magnitude, the count, within an int64's most (22003 past it), and the
numeric sum of the rest (NaN, infinities,
longer values, the sums past the bound); the value is the core's final
function's: the decimals' sum plus the rest's by `numeric_add` (NaN and
the infinities as the core's sum keeps them, the display scale the
largest of the values'), `sum(int2)` its int8, `avg` the sum divided by
the count by `numeric_div`, as `numeric_avg` and `int8_avg` divide it;
`min` and `max` keep a copy of the extreme, a tie replacing it as
`numeric_smaller` and `numeric_larger` keep their second argument, two
decimals compared at the larger scale and anything else by `numeric_cmp`.
`sum`, `avg`, `min` and `max` of float8 and float4 it folds too, row by
row in the rows' order as the core's functions do, so to the last bit:
`sum` from the first value (a `-0` stays) by `float8_pl` or, for float4,
`float4_pl`, `avg` by the sums `float8_accum` keeps, whose overflow from
finite values fails as the core's, `min` and `max` keeping the new value
unless the state beats it (`float8smaller`, `float8larger`). A float sum
may add in another order, which SQL leaves to the implementation for an
approximate type and the core's own parallel plans do; the node has no
reason to yet, its time a row going to reading the rows, not to adding.
Against the core's functions over the same scan (2 M rows of
`numeric(15,2)`): `sum` and `avg` by 100 groups 80 ms and 55, `sum`, `avg`,
`min` and `max` without groups 101 and 56. The values' decimals the Rust
kernels read, a batch a call: without groups, `sum` and `avg` add a
batch's decimals to the state in the same pass (`tess_decimal_sum`, the
rows it leaves row by row), and `min` and `max` find the batch's extreme
decimal in one pass, a later row taking an equal value, and fold it in
once (a batch with a value that is not a decimal goes row by row, in its
order); with groups `min` and `max` put each decimal straight into its
group's state, and `sum` and `avg` keep theirs in the group's record
(below).
The kernels without, the numeric aggregates are the core's. A numeric aggregate of its own,
not DISTINCT, asks the projection for its argument's decimals
(`accept_decimals`) and folds a numeric chain's int64 values without a
numeric made or read: `min(n * 1.08)`, `max(n - 0.5)` by 10 groups 97 ms
before and 69 after, `sum(n * 1.08)`, `avg(n - 0.5)` by 100 groups 99 and
70. A partial aggregate folds its
rows the same way (plan 4.23, item 4b) and goes up as its state: sum and
avg of numeric and bigint, whose state in the core is internal, in the
node's own format (the sum's words, the count of every value taken, its
scale, and the rest, NaN and the infinities among it, see
`TessTableSumInput`), which only the node's final aggregation reads; the
others as the core's own transition value, which any final aggregation
reads: a float's sum or extreme, avg's float8[] of N, Sx and Sxx, avg of
integers' int8[] of the count and the sum, sum(int2)'s int8, a numeric
extreme, and for an empty state the core's initial value. Under the
core's `Finalize Aggregate` (`tessera.batch_gather` off) numeric and
bigint sums stay with the core's functions, serialized. `sum(n)` over
20 M rows of numeric(15,2) with two workers: 88.5 ms against 136.8 with
the core's functions in the participants and 212.6 for the core (serial
237.5, pg-4b-fast-plain-z1sPW2); over 2 M rows 10.2 against 15.2. The
arguments after the first travel in the private data as `more`. With `GROUP BY` such an
aggregate's state is a word of the group's record, the value itself when
a word holds it, else the address of its copy in that context, with the
aggregate's flag bit set while it is not NULL: the groups a batch
inserts start from the initial value (the batch's new groups of every
call that looks its rows up, which a chunk that runs out or an index
that grows splits into several), and each row, in order, since rows
of one group may follow one another, reads its group's state from the
record, advances it and writes it back; a group's final value is
computed when the group goes out, in memory reset per group. A whole
`sum` or `avg` of numeric or bigint, or `avg` of integer or smallint,
keeps five words of the record instead (plan 4.23, item 4a): the state of
`tess_table_accumulate_sums` ([table.md](table.md), One writer), the
values' int128 sum at the largest scale met, their count and whether NaN,
+Infinity and -Infinity were met, as the core's `NumericAggState` counts
them apart, then the address of a numeric rest, 0 without one. The
kernels fold a batch into the states of all such aggregates of the rows
every one takes (without FILTER or DISTINCT) in one call, each group's
record found once a batch, and leave the rows they cannot add exactly (a
numeric not read in place or longer than 18 digits, a sum at its bound;
never an integer, which they add at any size) to the node, which adds
them to the rest by `numeric_add`; the value is
`numeric_sum`'s, `numeric_avg`'s or `int8_avg`'s from the words and the
rest. Against the fold into a state of the node's own it replaced (2 M
rows, eight rounds, medians): even for numeric (`sum(n)`, `avg(n)`,
`sum(n * 2)` by 10 groups 58.0 ms and 58.9), 0.87 for `sum` and `avg` of
bigint, the time going to reading the values, not to adding them. The
words hold no address while there is no rest, the ground of partial
states and of groups that spill as records. Such groups
cannot spill as records (they hold addresses), so past seven eighths of
`hash_mem`, counting the states' memory, they go the core's way: the
table freezes and takes no new group, the rows of its groups go on into
them, and the rows of the groups it lacks go, the values of every key
and argument (`TESS_SPILL_COLUMNS` blocks of 256 rows and blocks of
their by-reference values), to 32 partitions on disk by five bits of
their hash, the low ones, which the buckets of a partition's table,
taken from the high bits, leave free; a key with a dictionary of values
goes by its values' hash, mixed first, since the dictionary's buckets
take that hash's low bits. Once the groups in memory are out, each
partition is read back, 64 rows a batch, into a table of its own with
fresh states; one that does not fit either spills by the next five
bits, depth first, six levels at most (`Spilled Rows` in `EXPLAIN
(ANALYZE, VERBOSE)`). The bits of a level and of its parents stay clear
of the buckets of a table of 2^b of them for the first (32 - b) / 5
levels, four of a table of 1024 buckets and three of 65536; a deeper
level takes bits of the buckets too. A group's rows stay in their
order, as an order-sensitive aggregate such as `string_agg` needs.
With a `DISTINCT` aggregate alongside, the groups do not spill, of the
node's own aggregates or generic ones: the path is taken only when the
planner's estimate of the groups and their states fits `hash_mem`. A
state counts a type's average width, or an internal state's declared
space or 8 kB, as the core estimates them, and a float's state that the
node keeps apart its own size; the index counts two buckets of 4 bytes
a group, a power of two of them and 1024 at least, as the node makes
it. The groups are the most of the core's grouped paths, before
`HAVING`; beside a `DISTINCT` aggregate the core builds sorted ones
alone, and no partial ones.

An aggregate with `FILTER (WHERE condition)` reads the rows the condition
keeps: the condition is a computed column of the projection of its own,
over the batch as `CASE WHEN condition THEN true END` where the
expression compiler takes it, else the condition itself, which the
executor evaluates a row without a `CASE` around it; the aggregate's rows
are the batch's rows (or a group's) where that column is true, a whole
word of 64 rows at a time without a branch, which its kernel, its
transition function or its `DISTINCT` table reads. An argument that is an
expression is `CASE WHEN condition THEN argument END`: a chain computes a
branch over the rows it takes only, as the executor evaluates the
arguments of the rows it keeps alone, so `sum(1000 / a) FILTER (WHERE a
<> 0)` divides no row by zero, whether in batches, row by row or over
rows written to disk; a column or a constant, which no row makes fail,
stays as it is. A group all of whose rows the filter drops keeps the
aggregate's value of no row. The conditions travel in the private data
as `filters` (version 7), NULL for an aggregate without one; a subplan in
a condition keeps the aggregation with the core. Against the core's
aggregation over the same scan (2 M rows, medians of 9, ms): integer
conditions 57.4 and 31.5, a `bool` column 23.7 and 7.8, `bool` and
`int2` conditions 36.0 and 23.7, grouped by `int2` 104.5 and 37.5 and by
text 141.4 and 115.1, two text conditions row by row 57.4 and 55.4.

For each of the core's plain aggregate paths whose input can be read
in batches (`tess_batch_input_path`: a batch path as it is, a clause-free
sequential scan through `TessHeapScan`, anything else through `TessPack`),
the node's path takes the core path as its template with the batch child,
and `add_path` decides. A plain aggregate costs its child, a batch scan
or a pack over the core's rows, as it is, and the node's own work on top
(`plain_cost`): the kernels' quarter of the core's transition costs when
they fold every aggregate, nine tenths of them with a generic one
(`tessera.agg_generic_share`: over the same batch scan of 500 000 rows,
`max` of a text took the node 10.7 ms and the core's Aggregate 13.4,
three aggregates with it 19.1 and 21.8, `string_agg` over 10 000 rows
3.6 and 3.2). An argument the kernels do not compute is evaluated row by
row as the core does, at the core's cost, in a grouping too: over a
window function, an aggregate of seven XORs and an addition took the
node 46 ms and the pack 18 where the core's aggregate took 42 (plan
4.28). Until plan 8.10 a plain aggregate over a batch scan cost nine
tenths of the core's path, child included, the discount the join's cost
once compounded.
A grouping costs the node's own (`group_cost`): the child's cost; per
input row a quarter of `cpu_operator_cost` a key, as the kernels hash and
look up a batch's keys at once, a key through a dictionary 0.65 more
(`tessera.agg_dictionary_share`: its type's hash and the lookup, 0.9 of
the core's with the quarter, as `SELECT DISTINCT` through the dictionary
took 0.45 to 0.84 of the core's hashed time over the same scan with text,
varchar and char keys, the same with numeric), and the aggregates' transition costs as
the core counts them (`get_agg_clause_costs`), a quarter of them when
the node's kernels fold every aggregate, the sum states of `sum` and
`avg` of numeric and bigint and `avg` of integer and smallint included
(see below); per group `cpu_tuple_cost` and
the final costs; and, when the groups at the core's bytes per entry (a
sum state's five words of the record, not the core's estimate of its
transition state, 128 bytes for numeric's) pass
seven eighths of `hash_mem`, the rows of those that do not fit written
to 32 partitions and read back once per level, sequentially, with
`cpu_tuple_cost` a row, without the core's penalty for random writes.
While sum states cost as the core's own states, two workers allowed made
the planner take the core's parallel plan of `sum(n)`, `avg(n)`,
`sum(n * 2)` and `count(*)` by 10 groups over 2 M rows, 68.8 ms against
57.1 for the node's serial path; at the kernels' share it takes the
node's (60.1 ms in the run after, both modes 4 % slower).
When the core's sorted grouping has beaten its hashed one out of the
relation's paths (its spill costs more), the node takes the sorted path
as its template and reads the input below the sort. `PlanCustomPath` makes
the distinct aggregates the scan tuple, `custom_scan_tlist` without a
relation, so that the planner turns the targets and `HAVING` into
references to it, and keeps one batch column per target. The arguments
travel in the private data with their columns resolved to the child's
targets, since `custom_exprs` would be fixed against the scan tuple of
aggregates; their parameters alone go through `custom_exprs`, so that the
planner counts them among the plan's and a node above that rescans its
child only for a changed parameter of its own, a sort in a correlated
subquery, does rescan the node.

With `GROUP BY` the hook takes the grouping expressions of the query,
1 to 16 values of a type the table keeps in a word, whole and compared
bit for bit, as PostgreSQL's Datum of the type holds it: int2, int4,
date and bool, sign-extended as int4 keys, int8, timestamp,
timestamptz, time and money as int8 keys (`tess_word_key_kind` of
`nodes/key_kind.h`,
which owns the kinds of the nodes' keys), or of any other type
whose equality hashes (text, numeric, ...): such a key's values get
numbers through a dictionary of the node's, a `simplehash` table that
hashes and compares them by the type's own functions (the key's
equality and its hash function, under the key's collation, so a
nondeterministic collation groups as the core's does), in the order
the table first meets them, and the table groups by the numbers as
int8 keys; a group's key goes out as the value of its number. Where the
type's hash and equality read the value's bytes (`tess_key_bytes`):
text and varchar under a deterministic collation, `texteq` and
`hashtext`; bytea, `byteaeq` and `hashbytea`; char(n) under a
deterministic collation without its trailing blanks, `bpchareq` and
`hashbpchar`, a value neither compressed nor external is hashed with
`hash_bytes` and compared by its length and `memcmp` in the
dictionary's loop, as those functions would, without a call through
fmgr, which looked the collation up on every call; a compressed or
external value takes the functions, and hashes alike. Equal char(n)
values of other trailing blanks are one number, and a group keeps the
form of its own first row, as for numeric (see the keys' forms
below). Grouping 500 000 rows of text by 99 values took 15 % less, by
450 000 values 4 % less, `INTERSECT` of texts 10 to 13 % less
(pg-anykey-2vdcGC, pg-setop-tzlEdr against the build before). A
dictionary past the caches (its values' entries past 1 MB, counted by
the values held, not by the buckets, which a table made for the
planner's estimate may have many more of) is looked up a batch at a
time: a pass of its own asks memory for each row's bucket before the
lookups, so that the batch's misses overlap. The values' copies go one
after another into blocks of 64 kB of the dictionary's, without a
chunk's header each (a value past 16 kB is a copy of its own, and an
expanded object is flattened), and an entry is 24 bytes, its number 32
bits. Grouping
by 450 000 values of text took 13 % less, `INTERSECT` of texts 8 % less,
small dictionaries 1 to 3 % less (pg-anykey-OqakjS, pg-setop-UmZbY2
against the build before). Both parts matter: the pass alone took 2 to
3 % off, the blocks and entries alone nothing. The lookups keep the
hashes the pass computed, in the one loop the lookups by `Datum` and by
bytes share: grouping by 450 000 values of text 4.8 % less, small
dictionaries, which make no pass, 0.8 to 0.95 % more, most of it the
loop's test of a row's form (pg-anykey-NVLYO2 against
pg-anykey-wPW53a, the build before the lookup by bytes). Kept as a
second copy of the loop, the hashes had made the compiler stop inlining
the table's calls, at 3 to 4 % of small dictionaries. The table fills to
three quarters, not simplehash's nine tenths, near which its robin hood
runs grow long: a dictionary of 450 000 values made for an estimate of as
many, 86 % full, took 17 % more of the grouping, `INTERSECT` of texts 12 %
more; small dictionaries 1 % less (pg-anykey-vw7dd9, pg-setop-lHfxx5
against the build before; half the fill did no better). The
dictionary is the table's: made anew with it, and its memory counted
with the groups', so such a grouping spills its rows, with the values,
never its records, and a spilled row's partition is chosen by the hash
of its values, not of its numbers (with numbers, every row of a group
the frozen table lacks would take one partition).

A key of bytes (text and varchar under a deterministic collation, bytea)
that is a column of the input is read in the bytes form where the
batch offers it ([batch.md](batch.md)), as the Parquet source's do: the
dictionary looks each row's value up by its bytes, by the same
`hash_bytes` and the same equality by length and `memcmp`, so that rows
of either form find one number, and a value it lacks enters as a copy
made from its bytes, a header and the bytes. The node asks no `Datum`
value of such a key: the rows a frozen table writes to disk get theirs
made by the node from the bytes, which passed the column's rule, so
that the source neither checks nor copies them again; and its read of
the columns in their order leaves the column out. The argument of an
ungrouped `COUNT(DISTINCT)`, a column of bytes, is read the same way and
numbered by the same lookup, with no `Datum` made. A column that a
computed argument or an aggregate's `FILTER` reads in the bytes form, as
`length(s)` and `s LIKE 'a%'` read it ([function.md](function.md)), is
left out of the read in order too, where the batch offers the form. A
key of
a nondeterministic collation, a key computed from a column, and a set
operation's keys are read as `Datum` values.

Where such a batch also gives its source dictionary's indexes, the key
keeps, for that dictionary's identity, an array from an index to its
number and hash: a row of an index met before costs no hash and no
lookup. The array holds no more entries than the dictionary's values,
nor than an eighth of hash_mem shared by the keys of dictionaries; an
index past it is looked up by its bytes. It is dropped when another
identity comes, and with the key dictionary at every reset: a spill's
replay, a partial stage's table sent up, a rescan. An assert build
checks each number an index finds against the row's bytes.

Equal values may differ in form: numeric 1.0, 1.00 and 1.000, float8 -0
and 0, text of either case under a case-insensitive collation, bpchar
with trailing blanks. A number keeps its value's first form of the whole
input, and a group of a single key is its value's, so its first row is
the value's first; but with several keys a value's number is shared by
groups, and the core's hashed grouping puts each group out in its own
first row's form. So with several keys, a key through a dictionary whose
type's equal values need not be equal bytes (not compared by bytes, and
not so by the type's default B-tree family, `btequalimage`: text under a
nondeterministic collation, numeric, float, bpchar, arrays, ranges) has
its forms kept: after a batch's rows found their groups, each group the
batch made compares its row's value with its number's first form by
bytes (`datum_image_eq`, inline for a value at hand), and one of another
form is copied into the dictionary's blocks and kept by the group's
record, a `simplehash` table of the dictionary's, which it goes with; a
group goes out as its own form when it has one. Records never move, so a
record's reference is the group's name for the table's life. The cost is
per group, not per row: grouping 2 000 000 rows by a numeric and an
integer into 700 000 groups took 5 % more (133 against 140 ms, about 10
ns a group, core 316), into 100 000 groups the same, into 300 000 groups
half of which have another form 1 to 2 % more; a grouping of one key or
of keys whose equal values are equal bytes does nothing new. Keeping
each row's first form from the dictionary's lookup instead of reading it
by the number did no better. A key is a bare column, a chain the
expression compiler accepts such as `c % 10`, or any other expression,
computed row by row, without grouping sets, and the hook puts them
first in the scan tuple, before the aggregates, which may then number up
to 64, since each has a flag bit in the group's payload; a grouping
without aggregates is accepted too. Every expression above the grouping
must be made of the grouping expressions, the aggregates and constants,
as the planner will rewrite it: a column the primary key makes
functionally dependent is not, and the core keeps such a query. The
templates are the core's `HashAggregate` paths, whose rows are the
planner's estimate of the groups, and their cost counts the batches the
core would write; the node spills where the core's would (see Spilling
below).
PostgreSQL puts a grouping expression whole into the child's target, so
a key is resolved to the child's column that holds it, which the child
computes; the plan data (`tessera.agg`, version 1) records the arguments,
the keys and the estimate of the groups.

The hook also puts the node under a `Gather`, in place of the core's
partial aggregate, when the core built partial aggregate paths for the
query: PostgreSQL calls no hook for the partially grouped relation and
builds the `Gather` and the `Finalize Aggregate` before it calls this
one, so the hook finds that relation itself and, for each of its partial
aggregate paths, builds the whole stack: the node's partial path over the
batch child of the core path's input (a partial `TessFilter`, a
clause-free scan through `TessHeapScan`, anything else through
`TessPack`), with the partial aggregates of that relation's target as its
scan tuple, `TessGather` over it and the node's final aggregation over
that (`Partial Mode: Finalize`), which merges the participants' values
and applies `HAVING`; `add_path` decides against the core's own parallel
plan and the node's serial path. Over the node's partial aggregate the
final one is always the node's (plan 4.23, item 4b): the core's `Gather`
and `Finalize Aggregate` are built only without `TessGather`
(`tessera.batch_gather` off). The partial path is parallel-aware for the
counters the node shares, and the plan's qualifier is empty, since
`HAVING` belongs to the final aggregation. The partial values are the
whole ones' types, int8 for `count` and `sum`, the argument's for `min`
and `max`, so the node computes them as it computes the whole ones, and
a participant without rows gives a count of 0 and NULL otherwise. Without
`GROUP BY` the final aggregation takes a row a participant: counts and
sums added as int8 (22003 past the range), NULL skipped, extremes
compared, not the batch functions, which would count the participants;
a generic aggregate's partial state, the core's (serialized when
internal), goes into its state as the core's `Finalize Aggregate` merges
it, deserialized first, then by the combine function, which, strict,
skips NULL and takes the first value as the state, and the final
function makes the value; a numeric or bigint sum's, the node's own
format, goes into a state of the node's (`agg_fast_merge`): the counts added,
the sums at the larger scale, one that either sum would take past the
bound at it to the rest at its own scale, the rests added. It costs the core's `Finalize Aggregate` over
`TessGather`, not a share of it: a share would take a tenth off the
partial stack below. With `GROUP BY`
the node's partial path is the same over the core's partial hashed
aggregate paths: each participant keeps a table of its own groups, sent
up early when it fills and folds, and written to disk as a serial
node's when it does not (see [spill.md](spill.md), "Partial mode"). Its
keys are any the serial node takes. A key a word does not hold goes
through a dictionary of the participant's own, which starts anew with
the table each time the table goes up, after the rows sent are
released; the groups go up as values, and the grouping above numbers
them in a dictionary of its own. A table with such a key never goes to
disk, as one of sum states does not (below): it goes up every time it
fills, even when it folds nothing, and the grouping above merges what
it did not fold. A table goes up only with a group in it: past the
limit, an empty one is the room its index and its dictionaries take
for the groups expected, and sent up it would be made anew of the same
size, forever. TPC-H Q1 at SF 1 with two workers, which groups by two
`char(1)` keys, took 632.5 ms in the core's partial aggregate over the
node's scan, more than the core alone, and takes 307.8 in the node's
stack (tpch-sf1-qAvr06, tpch-sf1-TdXv16, see
[2026-11-01-partial-keys](benchmarks/2026-11-01-partial-keys/README.md)).
The
node merges them itself, in batches (`Partial Mode: Finalize`):
`TessGather` over the partial path, and the node's grouping of the
serial path's keys and aggregates above, marked final in the private
data, whose plan takes each aggregate's argument as its partial value, a
column of the gather (the aggregate with `mark_partial_aggref`, found in
the child's target), and applies `HAVING`; each value merges as its
kind does, counts and sums added as int8 (`TESS_TABLE_SUM_INT8`, 22003
past the range), extremes compared, a group's value NULL without a
non-NULL partial, and the table spills as a serial one's; its estimate
of the groups is taken from the core's grouped paths, since the grouped
relation's rows are set only after the hook. Only without `TessGather`
(`tessera.batch_gather` off) do the core's `Gather` and
`Finalize HashAggregate` merge the groups row by row with the combine
functions, for the node's own aggregates alone. The core's row-wise
merge over many groups cost more than the participants saved, and the
hook built it next to the node's until plan 4.23, item 4b, where the
planner always took the node's: `GROUP BY` over a `UNION ALL` of 2.5 M
rows and 2 M groups, which the planner took for 200 without statistics,
511–531 ms against 480 for the core's own parallel plan; with the node's
merge 244 (220 serial). With two workers (pg-win-w2-DwOrT7,
pg-wordkey-w2-9O1UqG against the build before, pg-win-w2-oPB3NR,
pg-wordkey-w2-r2B2Xl): `group_many` (100 000 groups) 25.1 ms against
36.9 before and 128.5 for the core, `key_ts_group` (43 824) 14.1 against
23.0 and 47.8; groupings of up to 1000 groups the same.

Sum states go under a `Gather` the same way (plan 4.23, item 4b): a
grouping whose aggregates are the node's own or sum states (`sum` and
`avg` of numeric and bigint, `avg` of integer and smallint) takes the
partial path, marked in the private data as one whose sum states go up
in the node's own format (`AGG_PATH_OWN_STATES`), which only the node's
final grouping reads, so without `TessGather` there is no such stack.
Each participant folds its rows into the states of its records as the
serial node does, and a group's partial value is its state
(`TessTableSumInput`): a bytea of the tag `TESS_TABLE_SUM_STATE_TAG`,
the four words and the numeric rest whole, NULL for an empty state; for
`avg` of integer or smallint the core's int8[] of the count and the sum,
the partial value's type. The final grouping merges a batch of them in
one call (`tess_table_accumulate_sums`, the sums at the larger scale, the
counts added, NaN and the infinities kept, see [table.md](table.md)), and
merges a state with a rest, or one whose sum would take the group's past
10^36, by the core's means: its flags and count into the words, its sum
at its scale and its rest into the group's rest; the value is the serial
one's. The partial groups spill no state and no rows: they go up
whenever the table fills, their rests' memory counted. The core's own
serialized states of these aggregates are internal and differ between
the cores (PostgreSQL writes the sum with `numericvar_serialize`, which
Greengage 7 lacks); the node's format is the same on both. `sum(n)`,
`avg(n)`, `sum(n * 2)` and `count(*)` by 10 groups of `numeric(15,2)`
(pg-4b-stack-sFA7zF and pg-4b-stack-w4-h7bQpD against pg-4b-before-xg7XXl,
medians): over 2 M rows with two workers 24.7 ms, where the core's
parallel plan took 68.8 before and takes 67.9 without Tessera (serial
61.4); over 20 M rows with two workers 224.6 against 636.9 before and
730.8 for the core (serial 650.6), with four 137.9 against 438.5.

Grouping without aggregates, `GROUP BY` without them and `SELECT
DISTINCT` (whose partial relation, `UPPERREL_PARTIAL_DISTINCT`, the hook
finds too), has nothing for the core's `Finalize` stage to combine, and
that stage would merge the participants' groups row by row: over each
of the core's partial hashed paths the stack is the node's all the way,
its partial path, marked partial in the private data, since no aggregate
says so, `TessGather` over it (`tess_gather_path`, at the node's cost of
a gathered row) and the node's grouping of the gathered groups above,
with the grouped relation's target and `HAVING` for `GROUP BY` and the
partial one's target for `DISTINCT`. Keys of any type, as for the
partial stack with aggregates. With two workers
(pg-sort-w2-OZRtZQ, pg-wordkey-w2-Pw1uLw against the build before,
pg-sort-w2-b9yqFo, pg-wordkey-w2-z8KZiK) `DISTINCT` of 1000 values over
2 M rows took 11.5 ms against 30.5 before (the core's partial
`HashAggregate`, `Sort`, `Gather Merge` and `Unique`) and 33.9 for the
core, `DISTINCT` of 43 824 timestamps 12.3 against 19.5 and 43.4;
`DISTINCT` of 2 M values stays serial by the estimate, 46 ms against
314. A path's private data carries flags besides: the query's grouping
applies `HAVING`, a `DISTINCT` or a set operation above one must not.

On Greengage a grouping with a `DISTINCT` aggregate takes only the
family's own stages (`cdbgroupingpaths.c`), each the node's in place of
the core's: groupings that drop the duplicates of the argument within
each group, on each segment and after the Motion that brings a group
together, then the aggregates over the argument without `DISTINCT`
(`AGG_PATH_DEDUPLICATED`). `HAVING` is the top stage's, as it is the
core's: the planner collects the aggregates of the targets and of
`HAVING` (`final_expressions`), and the stages below carry them. An
ordinary aggregate that `HAVING` alone names beside `DISTINCT` ones is
the exception: the core, which looks for ordinary aggregates in the
targets alone, would compute it over the rows left once the duplicates
are dropped, and the node takes no such stages
(`has_ordinary_aggregate`). With one `DISTINCT` aggregate beside others
(`make_mixed_dqa_path`), the stages that drop the duplicates, by the
keys and the argument, carry the other aggregates' partial values:
the lowest makes them from the input, one above the Motion merges them
and puts them out still partial (`Partial Mode: Intermediate`), and the
final stage, by the keys or none, merges them while it computes the
`DISTINCT` one over the argument (`AGGSPLIT_DQAWITHAGG`): the plan's
`merged` list names the states whose argument is a partial value.
Without keys that stage reads the sum states in the format of a
grouping's, NaN and the infinities marked by bits, which it adds to its
rest (`agg_fast_merge`). Only
the core's streaming stage, under another that drops the duplicates
again, puts its groups out early as a partial grouping does; the others
go up only once their input is done, spilling as a final grouping
(`AGG_PATH_COMPLETE`), since the final stage would count a pair put out
twice. Where the core kept none of its stages, only its one-stage sorted
grouping, which beat them within `add_path`'s fuzz by its order, the
node makes them in their shape over that grouping's input, which the
core gathered by the keys or holds whole (`own_dqa_template`): a hashed grouping by the
keys and the argument, then the grouping that counts the argument
without `DISTINCT`, gated by the core's settings and the other
aggregates' partial functions as the core's stages are. The stages' targets are the node's own, keys and partial
aggregates, not the core's, which carries the other aggregates'
arguments too. ClickBench's Q10 (`SUM`, `COUNT(*)` and `AVG` beside
`COUNT(DISTINCT UserID)` by `RegionID`, 10 M rows on three segments,
ao-column) took 400 ms against 790 by the core's three stages over
Tessera's scan.

DISTINCT aggregates of different arguments go through the core's
TupleSplit, which makes a row of each row for each argument, the other
arguments NULL, and tags it with the argument's number (`AggExprId`).
With groups and no other aggregate the node takes the stages above the
Motion that follows it: the grouping that drops the duplicates, by the
keys, the tag and the arguments, and the partial and final stages. The
streaming grouping below the Motion stays the core's
(`tess_dedup_stages` without `below_motion`): it reads TupleSplit's
rows, which the node would pack into batches first, and the costs put
that above the core's. In the partial stage each aggregate reads only
the rows of its tag, as the core's executor does: the plan adds to its
`FILTER` a condition that the tag equals the aggregate's number less
one, as the tag counts from zero (`split_tag`). Greengage moves a
`FILTER` of a `DISTINCT` aggregate into TupleSplit, and without groups
its stage after the Motion keeps `DISTINCT`: both stay the core's
(`split_below`).

A few groups after a selective filter cost a sliver of the scan below,
so the node's grouping and the core's sorted one come within
`add_path`'s fuzz of each other, where the path of better order stays:
the core's, whose order by the keys the query then sorts away (ORDER BY
a count). On Greengage the core's groupings drop an order that neither
`DISTINCT` nor `ORDER BY` of the query wants, at the top level only,
before the node's paths go in (`drop_useless_order`); the cost decides.
Under `LIMIT` `add_path` weighs the startup cost too, lower for a sorted
grouping than for a hashed one: where no path keeps an order, a sort or
`DISTINCT` above reads every group first, and only the total counts.
ClickBench's Q22, Q41 and Q42 (25 to 20 000 rows after the filter) are
then grouped by the node, as are the tops of TPC-H's Q05 and Q21, and
Q23 by the stages of its `DISTINCT` aggregate.

### Execution

`BeginCustomScan` creates a projection over the child's target list with
the arguments as its computed columns, finds each aggregate's batch
function, asks the child for whole batches with the arguments' columns as
projection columns, so that a lazy provider deforms them for the surviving
rows only, has its input gather sparse batches, both inputs of a set
operation (see [runtime.md](runtime.md), Gathering sparse batches), and
stands on the output helper over the result slot with a one-row
builder. The first execution reads every batch of the child: the
batch is wrapped, each argument's computed column, a chain over the
batch's rows or the executor's expression row by row, and the batch's
rows go to the batch function, the wrapper is released, and the partial
the function returns joins the running value, by
int8 addition checked for overflow (`bigint out of range`, as the core's
`int8inc`; the core's `int4_sum` does not check, which differs only past
four billion rows) for `count` and `sum`, by comparison, as int4 or int8
by the width of the word of the aggregate's transition type, for `min`
and `max`; `sum`, `min` and `max` stay NULL without a contributing row, `count`
is 0. The row is built in the scan slot, `HAVING` is evaluated over it, the
plan's projection runs when the targets are not the bare aggregates, and
the row is published as a one-row batch: a batch-aware parent such as
`TessLimit` reads the batch, an ordinary parent the row. The next call
returns nothing.

With `GROUP BY` the keys are the projection's first computed columns and
the table lives in a memory context of its own, its index created at the
first execution for the planner's estimate of the groups (256 at least,
and at most what a quarter of `hash_mem` holds) and its records in
chunks, the first of 64 kB and the others of an eighth of `hash_mem` up
to 1 MB. Per
batch the keys are hashed in key order with NULL as a key of its own
(`TESS_NULL_KEYS_GROUP`), so rows with NULL keys form one group, and
`tess_table_find_or_insert` gives each row the record of its group,
creating it with a zero payload in the last chunk; the rows left pending
go into another chunk when that one is full, or, when the groups reached
half the buckets, after `tess_table_regrow` made an index for twice the
groups over the same chunks, the records staying where they are.
Each aggregate then folds the batch into the records' states with
`tess_table_accumulate`, one call per aggregate and batch: `count(*)`
and `count(x)` add one, `sum`, `min` and `max` take the non-NULL values
and set the aggregate's flag bit, so a group without a value stays NULL.
When the input ends, `tess_table_scan` walks the groups 64 at a time,
`tess_table_gather_key` and `tess_table_gather` bring their keys and
states, and each group is built in the scan slot, `HAVING` is evaluated
over it and the plan's projection runs, the rows that pass going into a
batch of up to 64 rows: a batch-aware parent reads one batch per call, a
row-wise one the rows one by one; a batch `HAVING` leaves empty is not
published. When the result is the scan tuple itself (no `HAVING`, no
projection, no generic aggregate, whose values are made one group at a
time) the groups go out as the node's own batch instead: its columns are
the walk's arrays of keys (a dictionary number already its value, which
the dictionary keeps until the next partition's rows are read, after the
batch is done with) and of the aggregates' values, without a row built
or a value copied; the rows of the builder copied every by-reference
value twice, into the result slot and into the builder, and took 15 % of
a grouping of 450 000 texts: `any_text_col` (450 000 groups of text)
took 15 % less, `setop_many` (`UNION` of 2 M integers) 16 % less, the
other cases of anykey, setop, win and wordkey the same within 3 %
(pg-anykey-ro4VMq, pg-setop-HkmtA4 against the build before). The order of
the groups is the table's insertion order and is
not promised, as for the core's `HashAggregate`. A rescan builds the
table again from the rescanned child. Rescan passes changed parameters on to the child, since
the core does that for outer and inner plans only, and resets the values.
The node forwards no tuple bound, as the core's aggregate does not, but
it takes one from a `TessSort` above it that sorts by its `count(*)`
first and descending: a top-N by count, which may read the input twice
and make groups only for the keys past a floor. How, and when, is the
capability [aggregate](../openspec/specs/aggregate/spec.md)'s
requirement "The groups of a top-N by count". Under
a `Gather` every participant runs the node over its share of the child's
batches and sends its one row of partial values up the tuple queue; the
node shares only its counters (`TessSharedStats`,
[runtime.md](runtime.md)): the leader lays their rows out in the node's
chunk, a worker attaches to its own, each stores its counters when the
executor shuts the node down after the plan's last row, and the leader
shows the totals.

How the node folds aggregates of one expression under constants into
states they share, and how many aggregates one node takes, are the
capability [aggregate](../openspec/specs/aggregate/spec.md): its spec
holds the promises, its [design](../openspec/specs/aggregate/design.md)
how they are built.

`EXPLAIN` shows the grouping expressions as the core's `Group Key`,
`HAVING` as the core's `Filter` and `Partial Mode: Partial` under a
`Gather`; with `VERBOSE`, `Folded Aggregates`, the aggregates it derives
from the states it keeps for several aggregates of one expression, when
there are any; with `ANALYZE` and `GROUP BY`, the table's `Memory Usage`, the
most its tables took at once in one process (their chunks and indexes,
both indexes while one replaces the other, the sets of `DISTINCT`
aggregates from their first index on, the chunks a reload merges, and
what it counted of its spill; under a `Gather` the sum of each
process's most), and,
for a table that spilled, `Batches`, the most partitions of a level, and
`Disk Usage`, the bytes written, as the core's hashed aggregate shows
them; with `VERBOSE` too, the batches and rows read from the child,
`Gathered Rows`, the rows its input copied out of sparse batches (see
[runtime.md](runtime.md), Gathering sparse batches), when there are any,
the batch function calls (per aggregate and batch with `GROUP BY`), the
`Computed Datums` of the keys and the arguments, by chains and row by row
together, and with `GROUP BY` the groups, the times the table grew, and
for a table that spilled `Evictions`, the partitions sent to disk while
the input was read, `Spilled Chunks`, the chunks written, and `Split
Partitions`, those split into a level below; all summed over the
participants of a parallel plan.

### Spilling

The groups spill once the table would outgrow `hash_mem` (see
[spill.md](spill.md)). What goes to disk is not the input rows but the
groups' records, each a group's keys and states, and a group has no
by-reference value, so no value chunks are needed. Past seven eighths of
`hash_mem`, the eighth left for a batch's new chunk and index, the node
chooses a power of two of partitions by the hashes' low bits, splits
the records so far into them (`tess_table_split`) and makes one index
over them all; new groups go to their partitions' chunks
(`tess_table_find_or_insert_partitioned`), a partition without room
taking another. While the table, its files' buffers included, takes more
than seven eighths of `hash_mem`, the partition with the most bytes in
memory goes to disk whole, its chunks written and freed, and the index
is made anew over the rest. Its rows go on making new records, which fold
the rows of its hot groups in memory until the next time it goes; a
group's states may thus lie in several records, one per time its
partition went to disk.

When the input ends, the partitions are given out in turn. A partition's
records in memory are linked into a table of their own, each group once,
and its chunks read back merge into it (`tess_table_combine`: counts and
sums add, minima and maxima keep the extreme); its groups then go out as
before. A partition whose groups would not fit, by an estimate of them
(HyperLogLog over its records' hashes, see [spill.md](spill.md)) rather
than by its records on disk, of which a group evicted many times has
many, splits first by the next bits of the hash into a level of its own, all its records written again
by partition, and the level's partitions are merged in turn, their
chunks in memory merged as sources too, since a split does not find a
group's other records; a level given out hands back to the one above.
The chunks live in memory contexts of small blocks, so that a chunk
takes a block of its own size and memory is what the chunks take.

### Tests

`test/sql/agg.sql` compares the results of every query with Tessera on and
off through one function: the node above the native scan, above the
filter, above pack over a filtered scan and above the hash join; the same
aggregate twice, expressions above the aggregates, `HAVING` true and
false; the four column aggregates with `count(*)` over a filtered table,
the whole table, nothing and a column of NULLs; chains and a parameter
in the argument with a generic plan re-executed; a correlated subquery,
also with a hash aggregate under pack; a limit above reading the node's
batch; a scrollable cursor; a single-copy `Gather`; the overflow of a
chain; `count` of a text column; a bigint column with `min`, `max` and
`count`, the filter and the argument chains through the mixed operators
of bigint with an integer constant, the cast of an int4 column as an
argument, the bigint extremes under a single-copy `Gather` and the
overflow of a bigint chain; `FILTER` over the node's own, generic and
`DISTINCT` aggregates, by batch and row-wise conditions, dropping every
row, guarding an argument's division by zero, keeping NULL arguments
(`array_agg`, `json_agg`), with and without `GROUP BY`, keys of words and
through a dictionary, under `HAVING`, over rows on disk and in a parallel
plan; `DISTINCT` of text, numeric, float8, dates, booleans and int2 by
`count`, of integers by `sum` and `avg`, grouped and with `FILTER`, under
a case-insensitive collation, in a rescanned subquery; and the core
keeping `string_agg` and a numeric `sum` with `DISTINCT` and `ORDER BY`
in the aggregate, a window function, an empty relation,
`sum` over bigint, `avg`, the switch off and the kernels module absent.
With `GROUP BY`: a bare key and an expression key (computed by the scan),
NULL keys as one group, two keys, expressions over the keys and the
aggregates, `HAVING` over a filter, grouping without aggregates, a
constant target, an empty input, one group, int8 keys and extremes, a
grouping over the hash join and in a rescanned subquery, 100 000 groups
against an estimate of 200 (the index is made anew), a sort above reading the
groups row by row; spilling at a `work_mem` of 1 MB, 200 000 groups of three rows
with NULL keys and values, with the counters, every group compared by an md5 of
them all for the four aggregates, two keys and `HAVING`, ten hot groups among
the rare ones, no split where each partition's groups fit however often they
went to disk, 200 000 groups the planner expects 10 of (a level below), a sort
above reading the groups row by row and a rescan with a parameter; 20 000
groups of `avg` and `var_pop` over float8, whose initial value is not NULL
and whose transition is strict, past the first chunk (a group made before
a chunk ran out, left without its initial value, crashed the backend);
`test/sql/types.sql` groups by two keys with numeric 1.0, 1.00 and 1.000,
float8 -0 and 0 and text under a case-insensitive collation, `DISTINCT`
over three such, one key, `INTERSECT` of three columns and spilling at
64 kB, each against the core's hashed grouping; and the core keeping grouping sets, a text key, a
functionally dependent column and a disabled hash aggregation. The parallel
suite (`test/sql/parallel.sql`) runs the node under a `Gather` with two
workers: the five aggregates with and without a clause, chains and
row-wise arguments, expressions above, `HAVING` true and false,
participants without rows, the leader not taking part, a generic plan's
parameter in an argument, the `Gather` rescanned in a join, and an
aggregate the node leaves to the core's partial aggregate; and groups
under the `Gather` with a filter, an expression key with `HAVING`, the
leader not taking part, and keys through a dictionary (text with NULL,
numeric of two scales), with aggregates and without, whose tables go up
early whether they fold or not.

## TessHashJoin

`TessHashJoin` joins two batch children on equalities of keys of any
hashable type, in place of the core's `Hash Join`: it builds the rows of the inner child
into the hash table of [table.md](table.md) and probes it with the
batches of the outer child, so that neither side is handed over one row
at a time and a batch parent such as `TessAgg` reads the joined rows as
batches. The table and the key hashes are the Rust kernels', which the
node calls through the bridge's kernel registry (see
[bridge.md](bridge.md)): the node module links no Rust, and without the
`tessera_kernels` module there is no path.

### Planning

The module's `set_join_pathlist` hook offers the path for an inner, a
semi, an anti or a left join, the kinds that keep the outer side, which
the node probes with, for a right or a full join, which keep the inner
side too, and for a right anti join, which returns only the inner rows
without a pair (see "Right and full joins" below), with at least one
equality that compares words bit for bit between a column of each side:
of integers (int2, int4, int8) in any combination, of two dates, two
timestamps, two timestamps with time zone or two booleans (a date against
a timestamp converts, and stays with the core), or, for keys a word does
not hold (text, numeric, ...), the type's default equality, which has a
64-bit hash function (`hash_extended_proc` of the type cache), between
two columns compared as that type (a column under a binary coercion is
the column: varchar compared as text, a domain as its base type), or an
expression of a side's columns, without a volatile function, a subplan
or a placeholder and of columns no outer join below nulls, which that
side's batch child computes as a target of its own (a copy of its path
with the expression added to its target, where it projects): `f.fk =
d.id + 1`, `f.fk::int8 = d.id8`, `lower(f.k) = lower(d.k)` (2 M rows
against 100 000: 217 ms by the core's hash join over the same scans and
59.6 by the node, 110 and 30.9, 950 and 957), when
the join's target is plain columns and at most
64 of them, the inner keys and the inner columns of the residual clauses
are the inner side's. Each such clause, up to 16, is a key of the table;
a key a word does not hold is its value's 64-bit hash by that function
under the clause's collation (seed 0), kept in the table as an int8 (a
key whose function reads the value's bytes, text and char(n) under a
deterministic collation and bytea, `tess_key_bytes`, is hashed by the
node with `hash_bytes_extended` as the function would, without a call,
and a compressed or external value by the function, to the same hash),
and
its equality is also a residual clause, which decides whether two rows
of one hash are a pair: the kernels pick candidates by the hashes, and a
false one is no pair, for every join kind, spilling and the shared table
alike. The others are residual clauses, evaluated over the joined rows, when
they read plain columns only (no placeholder) and are not
pseudoconstant, in the order the core's hash join evaluates them. An
outer join, left, anti, right, full or right anti, splits its clauses as
the core does: a clause
pushed down to the join from above (a `WHERE` clause over a left join)
is no join clause and never a key but a filter over the rows the join
returns, after NULL extension, in the same order. Above a left join an
inner column is marked as nulled by it while the join's own clauses
read it unmarked, and the planner matches every expression of the plan
against the scan tuple's one entry of its column, marks included: the
clauses' columns take the entry's marks, which the executor never
reads. `order_qual_clauses` is private, so the hook sorts the clauses with the same
key as for `TessFilter`, and a guard runs before the division it
protects whichever of them runs in batches; keys go into it as 8-byte values and
an int8 inside the int4 range hashes as the int4, so every combination
of the two types uses one table. The children are batch
paths over the sides' cheapest paths (`tess_batch_input_path`: a native
scan, a batch path as it is, or pack over anything else); for an inner or
semi join an outer relation whose clauses all run row by row is read
through TessFilter instead (see TessFilter, Planning), where the join's
Bloom filter reaches it. The hook is
called for both orders of the sides, and as in the core the inner side is
the one built, so the cost decides which side that is. The template is
the core's hash join of the same inputs (`initial_cost_hashjoin` and
`create_hashjoin_path`, not added), for its rows and properties; its
disabled count comes along, and like the core the hook offers nothing
when hash joins are disabled. The path's cost is its children's, as
they are, and the node's own time (`join_cost`), in the units of the
scan model ([costs.md](costs.md)), from the rows the planner expects: a row built,
a row probed, a pair and a batch published, since an outer batch with a
pair goes out as a round whatever the share of its rows selected (one
match in ten costs the parent a batch for 6 rows); an inner column kept
gathered for a pair, a by-reference value copied into the table and
gathered; a key a word does not hold hashed on every row of either side;
a pair of a compact batch where the inner keys' distinct values, from
the statistics, give several records a key; the residual clauses over
the records matched at the filter's price of a batch clause; the Bloom
filter's test on every probe row in place of the probes of the rows it
rejects, where the planner expects the filter (fewer probe rows with a
pair than `tessera.join_bloom_ratio`, a table of 4096 rows at least);
and a price on every row of either side once the table, at 16 bytes a
record, 8 a key, 8 for the NULL bits of the columns kept and 8 a column,
and 8 of the index, outgrows `hash_mem`, every participant's with a
shared table (see Spilling below). The time goes into the cost divided
by `tessera.join_cost_unit`: the planner weighs this path against the
core's hash join of the same inputs, which the core costs by its nominal
constants, at 4.9 µs of its time a unit of its cost over the same joins
(1 to 7.5 µs by the join's shape: the core underprices its build the
most), where a unit of the scan model is 0.27 µs; one rate keeps the
node's joins ordered by their time among themselves, and the node's join
below the core's wherever it is at least 1.5 times as fast, which the
slowest shape measured is by 2.7. `bench/pg/joincost` measured the
times (plan 8.10): a row built 28.6 ns, a row probed 1.9, a pair 1.2, a
batch 83, an integer gathered 2.6, a text value 9.5, a hashed key 18.6
a row, a compact pair 5.5 more, a Bloom test 0.7, a row of a spilling
join 4.0; the model predicts the 52 samples within 12 % root mean
square; the core's hash join took 159 ns a row built, 4.2 a row probed
and 25 a pair. Before it the path cost nine tenths of the core's hash
join, children included: nested joins compounded the discount, and the
planner chose a join order by the count of the node's joins rather than
by their time (Q5 of TPC-H ran 1.4 times the core's time, plan 8.10).

Under a `Gather` the hook also offers a partial path: the outer side's
cheapest partial path divides the rows, and every participant builds the
whole inner side from the cheapest inner path a worker may run, as the
core's hash join without a shared table does; its cost is one
participant's time by the same model, over the partial outer path's
rows. The partial path is parallel-aware for the counters the
participants share through `TessSharedStats`.

Where the core may use a Parallel Hash (`enable_parallel_hash`), the hook
offers a second partial path with a shared table: the inner side's
partial path divides the build among the participants too, into one
table in the query's dynamic shared memory; its template is the core's
Parallel Hash join, each participant costed for its share of the build,
and the table may take every participant's `hash_mem`, as the core's
does. The cheaper of the two wins. A right, a
full or a right anti join takes the second only, as the core does: with
a table each, every participant would return the records without a
pair.

The plan's scan tuple is the join's columns, the outer side's first, and
the keys of both sides and the residual clauses' columns, which the
clauses in `custom_exprs`, the keys' first and the residual ones after
them, refer to. The path supports projection
(`CUSTOMPATH_SUPPORT_PROJECTION`): a target above the join becomes the
node's own, with no `Result` between the node and a batch parent. A
target that is a column of the scan tuple maps to it, whatever the
order, and an expression is a computed column, which `TessProjection`
computes over the pairs, by chains where it can and row by row
otherwise; the scan tuple takes its columns from the join's target,
since PostgreSQL plans a projecting node without a target list
(`TESS_LAYOUT_PROJECTED`). The
plan data records each column's side and its column in that child's
batches, each key's column and kind on each side, for each residual
clause in turn whether it runs in batches, whether the inner side is unique,
the planner's estimate of its rows and whether the table is shared
(version 6).

Greengage also plans a semi join as an inner join whose pairs a
`Unique` above dedupes by a row's id, which a projection under one side
computes (`RowIdExpr`; `JOIN_DEDUP_SEMI`, and `JOIN_DEDUP_SEMI_REVERSE`
with the id on the inner side, the one it sends to every segment). The
node takes it as an inner join: the core's constructor places the
Motions and the id's projection and returns its `Unique` over the
`Motion` that brings a row's pairs together, from which the node takes
its sides, and the core's `create_unique_rowid_path` puts the same over
the node. A row id a child computed is a column of the scan tuple, of
that child's batches, carried with each pair, as the core's `setrefs`
reads an expression a child has: computed over the pairs, every pair
would get an id of its own and the `Unique` would keep them all. The
node computes one no child has, for its own rows, as the side of such a
join may be a join. Its cost counts the inner join's pairs, not the semi
join's rows the core estimates. TPC-H's Q21 at SF 1 on three segments
took 117 ms against 186 by the core's hash join under the `Unique`. No
index join is offered for these types.

Greengage plans `NOT IN` as a hash join of its own type
(`JOIN_LASJ_NOTIN`), an anti join to which its executor adds rules for
NULLs. The node takes it where the comparison is of one column. The core
writes it plain, `a = b`, when neither side can be NULL, and wrapped,
`(a = b) IS NOT FALSE`, when one can: the planner reads the key out of
either. The core's constructor gets the type as it is and places the
Motions. The node runs it as ANTI and keeps the executor's rules, on
each segment. It reads the key of each inner batch before the batch
enters the table or a spill file: a NULL there leaves the segment no row
to return, so the build stops and the node ends, squelching both sides.
An outer row with a NULL key is taken out of the rows the batch answers,
unless the inner side had no row. Both facts belong to the table built
and stay with it when a rescan keeps it; the core's join forgets the
NULL it met when it keeps its table, and returns rows from the second
scan on, so there the node's rows are SQL's and not the core's.
`EXPLAIN` names the type as the core does, `Left Anti Semi (Not-In)`.

The rules give SQL's answer only on a segment that sees the whole inner
side: one NULL anywhere must empty the result everywhere. The plain form
needs no care, as it has no NULL. The wrapped form moves no row by
itself, so the core sends the inner side to every segment or brings both
sides to one process, and the planner takes the join only there: where
the inner side is replicated, or the same on every segment, or both
sides are in one process. Where the core found another way, moving both
sides by a constant that the keys of distribution equal, the node offers
no path, and the join stays the core's.

### Execution

At its first execution the node derives both children's requests from
its parent's: the outer columns asked for come from the outer batches,
the inner ones are kept in the table, and each side gives its keys
first. Its outer input gathers sparse batches (see
[runtime.md](runtime.md), Gathering sparse batches), unless a limit
right above the join handed it a bound for the scan: the join keeps the
bound for itself, for its outer side may need more rows than its output,
and reads that side a batch at a time. It then reads every inner batch, hashes the keys in order, each
further key folded into the first one's hash, with the NULL policy of a
join (a NULL in any key never matches) and appends the rows as records
to chunks with `tess_table_append`, the first chunk of 64 kB and the
others of 1 MB, adding one when the last is full. A record's payload is
a word of the NULL bits of the kept inner columns and a Datum per
column. A by-reference value is copied into the table's value chunks,
the first of 64 kB and the others of 1 MB (a value larger than a quarter
of one into a chunk of its own, an expanded object flattened, a TOAST
pointer as it is), and the payload word holds its reference, the chunk's
number plus one and the byte in it, 0 for NULL: no address of a process,
so the words mean the same in every process and, for spilling (plan item
5.6), on disk. A round's values are turned into addresses through the
chunks' bases when a parent first asks for the column. The node also notes which kept columns hold
a NULL at all. Once the inner side is read, the node makes the index for
exactly the rows appended and links every chunk with
`tess_table_link_grouped`, which puts a key's records next to each
other in their chain and counts the records whose key was there
already. No estimate sizes anything and nothing is copied: an inner side
larger than the planner thought takes more chunks. An empty inner side
ends the scan without reading the outer child.

Each outer batch is then hashed and probed. The rows that found a record
are a round: the node publishes its own batch with the outer batch's
physical rows and the round's rows selected. An outer column of that
batch is the outer batch's own column, passed through without a copy; an
inner column is gathered from the round's records with
`tess_table_gather` when a parent first asks for it, and the records'
NULL bits once per round, only when a column asked for holds a NULL
somewhere in the table. A key held by several inner rows has as many
records, and `tess_table_next_in_group` gives the next round in one step
per row from the node's own copy of the round's rows, since a parent may
narrow the published mask. The residual clauses are applied through
`TessQual` (see [runtime.md](runtime.md)), those the expression compiler
takes, such as `f.f1 > d.d1 * 10`, a column against a chain over the
other side, in batches and the others row by row, in their order, to each round or
compact batch before it is published: they narrow the published
selection only, the round's own rows staying whole for the next round,
and a batch they leave empty is skipped. There is no second round when the planner
knows the inner side unique or the build met no duplicate key: walking a
chain to find that a key has no other record cost as much as the probe
itself.

A batch-aware parent over a table with duplicate keys gets compact
batches instead: the node copies the pairs of the rounds one after
another into batches of 64 rows, each outer column's value copied from
the round's outer batch and each pair's record kept, and gathers the
inner columns from those records. An outer column is read over the
first round's rows only, since the later rounds are among them, so a
lazy child reads no value of a row without a pair. Published over the outer batch, a key
with four records would give four batches with a quarter of their rows
selected, each paying the whole cost of a batch in the parent. A
by-reference value points into its outer batch, which goes before the
compact batch does, so it is copied into a memory context the node
resets before it fills the next compact batch, once the parent has
released the previous one. A round with at least half its rows selected,
met while nothing is copied yet, goes out as it is: copying it would
only cost, and a by-reference value the most. Without duplicates a round
is dense enough that copying the outer columns costs more than it
saves. The outer batch stays active until its
last round is finished. A row-wise parent is served from the round's
columns row by row. The node scans forward only: a scrollable cursor
gets a `Material` above it. A rescan builds the table again only when
the inner child has changed parameters, as the core's hash join decides,
and otherwise probes the same table with the rescanned outer child.

With a shared table the node keeps, in its chunk of the query's DSM, the
build's `Barrier`, the build's counters and the table's index, chunk
directory and lists in the query's dynamic shared memory, and steps its
participant through the phases of `tess_build_step` (see
[hash-table](../openspec/specs/hash-table/design.md)): every participant
appends the inner batches its partial scan hands it to chunks of its own
in dynamic shared memory, each numbered by `tess_build_take_chunk` and
entered in a list of its own, which only it adds to until the elected
one reads them all, and reports its records; the elected one makes the
index for exactly the records appended and the directory of the chunks'
`dsa_pointer`s by number, from which every participant maps their
bases; each participant links its own chunks with `tess_table_link`.
Nothing is copied and the table never grows. By-reference inner values
go into value chunks as in a table of its own, allocated in the query's
dynamic shared memory: each participant fills chunks of its own,
numbered under a spinlock and entered in a list of its own, by which the
table frees them; the elected one makes their directory with the
records', and every participant maps their bases, so a reference means
the same in each.
The barrier's waits stay in the node, since they may raise an error. Then
every participant probes the one table; its chains are not grouped, so
the next record of a key is found by `tess_table_next_match`. The links
count the table's duplicates (`tess_table_link` with its count), unless
the planner knows the inner side unique: a table without them has no
second round, and one with them goes out in compact batches as a serial
table does. The shared Bloom filter is sized with the table, and
allocated only for a table that may want one (`join_bloom_possible`: at
the default ratio, 4096 records at least): each
participant decides on it by its own batches as before, the first that
wants it builds it for all (`tess_table_try_build_bloom`), and every
participant checks batches against it once it reads it ready, probing
without it until then. Each participant leaves at shutdown or at a rescan, and
the last one to leave frees the table; a rescan of the `Gather` builds
anew. A worker that attaches once the build is over only probes, and one
that attaches after the last one left returns nothing. Without a DSM (a
`Gather` that launched no workers) the node builds a table of its own
from the whole inner side, which its partial scan then reads alone.

### Right and full joins

A right join runs as an inner join and a full join as a left one, the
inner side kept too: its rows with a NULL key become records as well,
hashed as a key of their own, which no probe finds. Every published pair
that passed the join clauses marks its record, in a bit per record per
chunk the node keeps (a reference is a chunk's number and a place in
8-byte units, `TESS_TABLE_UNIT_BITS`). After the outer side the node
walks each chunk's records up to its used mark and returns those without
a mark, their outer columns NULL, through the outer join's filters. A
table that spills does the same for each table it holds in memory before
that one goes: the resident partitions' after the outer side, a
partition's after its outer rows, each piece of a partition joined in
passes after its pass, and a level's resident partitions after the outer
rows of the partition it split; a partition with inner rows and no outer
ones is loaded for its tail alone. Every table built or loaded starts
without marks. A shared table's marks are in the query's shared memory,
a bit per record of the largest chunk for each chunk, allocated with the
directory by the participant SIZE elects (a round's by the one that
allocates it), and set with an atomic OR after a relaxed atomic read
finds the bit clear. Its tail goes out as the core's Parallel Hash Right
Join returns its unmatched rows: a participant done with its outer rows
leaves the table (the build barrier, or the round's) without waiting,
and only the last one to leave returns the records without a mark, then
frees the table, the free it owes done at its next leave; the others'
marks are complete once they detached. A participant that leaves while
it probes, a worker that stops at the core's `Gather` under a `LIMIT`,
marks the table's stop word first (`tess_build_stop`), and the last one
then returns no record without a mark, whose pairs may lie in the rows
left unprobed, as the core's Parallel Hash Right Join skips its
unmatched rows then. The partitions on disk of a
shared table that one participant joins alone are its own tables, as a
serial join's. A rescan that keeps the table clears the marks.

A right anti join, the core's plan of `NOT EXISTS` that builds the side
it keeps, runs as a right join whose pairs only mark their records: none
is returned or copied into a compact batch, and the tail is the join's
output. It takes the shared table only under a `Gather`, hands its
Bloom filter down and prunes its outer side as a right join does. Its
cost counts the pairs as the core's `approx_tuple_count` does, a probe
and a mark each, the join clauses and the gather of their columns for
every pair, and the gather of the columns of the records returned. All
but the tail is its startup cost: nothing goes out before the probe
ends.

### Spilling

A table of the node's own spills once it would outgrow `hash_mem` (see
[spill.md](spill.md)): its chunks past the first take at most an eighth
of `hash_mem`, and before a batch that could take the table past it
with a chunk of records and one of values, the node chooses a power of
two of partitions, from 4 to 1024, that makes the inner side it expects
(twice what it read, or the planner's rows if more) about half of
`hash_mem` each, as long as a tail per partition and side still fits in
half of it. The records read so far are split into the partitions by
their hashes' low bits (`tess_table_split`), their by-reference values
copied into value chunks of their partitions, and the rest of the inner
side is appended partitioned from the batch's columns
(`tess_table_append_partitioned_columns`), which counts each partition's
rows; the node then only copies the by-reference values. Every
partition starts resident, in memory whole; while the partitions,
their values, a Bloom filter of every inner row and room for the outer
side's tails take more than `hash_mem`, the largest resident partition
goes to disk: its value chunks, then its chunks of records, each to the
partition's temporary file, its last chunk staying as its tail. A
partition on disk writes its tail when it fills, after the value chunks
opened since the last one, so that a file read in order gives values
before the records that refer to them.

Once the inner side is read, the resident partitions make the table the
outer batches probe. An outer row whose partition is on disk leaves the
probe: without an inner row in its partition, or rejected by the filter
of every inner row, it has no pair and is answered at once (a left or
anti join returns it); otherwise it is appended to a chunk of columns of
its partition (`tessera/spill.h`): a word for each outer column the node
reads and each key, a lane of NULL bits for every 64 of them, a
by-reference value copied into the values of that chunk right after its
row, and the rows the batch answers now leave out those written. A chunk
that fills, or whose values pass a chunk's bytes, is written with its
values as their pair of blocks, as the runs of an external sort are.
When the outer child is done, each partition with outer rows written is
joined in turn: its inner chunks and values are read back, with its
tail, and indexed as a table of their own, and its outer rows come back
through the runtime's one reader of chunks of columns, pair by pair, in
batches of up to 64 rows, which take the same way as the outer child's
batches, rounds, compact batches, clauses, and the rows of left and anti
joins without a pair. A compact batch holding pairs of one table keeps
the next from being loaded until it goes out, and a table with
duplicates the resident one lacked turns compact mode on.

A partition whose file is larger than what `hash_mem` leaves, and that
holds less than nine tenths of the inner rows its level split, so that
it is no single key, splits again while hash bits are left: its inner
rows are read back group by group (value chunks, then the chunks of
records that refer to them), and then its tail, each chunk split by the
bits above its level's into a level of partitions of its own, which
start resident and go to disk as the first level's do; that level then
probes with the partition's outer rows as its outer side, joins its own
partitions in turn, splitting further where needed, and hands back to
the level above. Memory counts the tails every level keeps, and the
spilled chunks are allocated in blocks of their own size.

Any other partition whose file is larger than what `hash_mem` leaves is
joined in pieces: its blocks are read back in order until the piece passes the
room, ending only where a group ends (value chunks, then the chunks of
records that refer to them; without by-reference columns, any chunk),
the tail with the last piece, and every piece is joined with all of the
partition's outer rows, read again from their first. A left, semi or
anti join keeps a bit per outer row of the partition, in the order read,
set once the row finds a pair: a semi join's row with one takes no
further part, and left and anti joins answer the rows without one in a
last pass without a table. Both sides append their rows the same way, a
by-reference value going into its partition's value chunks right after
its row, so that a chunk's values are written with it or before it. A
rescan of a table that spilled reads the inner side again.

A shared table spills past every participant's `hash_mem` (see
[spill.md](spill.md), "A shared table"): the first participant past the
budget splits it, every participant splits its own chunks when it sees
that and appends partitioned, and the largest partition goes to disk
while the chunks take more, each participant writing its own chunks of
it. The `FLUSH` phase writes the tails of the partitions on disk and
hands the chunks of the others to the table, which `SIZE` indexes for
them alone; the `OUTER` phase writes every outer row before any goes
out, those of the partitions on disk to their files and the others to
a file the shared table answers, left and anti joins' rows without a
pair among them. At `PROBE` each participant probes the shared table
with those rows and leaves it. A partition on disk that fits in one
participant's `hash_mem` is then a round every participant takes part
in (`tess_round_step`, a barrier per partition): the elected one makes
its index in shared memory, all load its blocks from the files they
take and link them, all probe with the outer files they take, and the
last to leave frees it; a larger one is joined by the participant that
takes it whole, from every participant's files, with the code above. The
partitions' records and values carry the numbers every participant
shares, so a participant reads another's files as its own.

A semi or anti join marks the rows of each outer batch that have a pair
passing the join clauses: without such clauses the rows the probe found,
with them the rows of each round that pass, which then leave the next
rounds, since one pair decides. The batch then goes out once, with the
marked rows for a semi join and the others for an anti join, a row with
a NULL key having no pair; an anti join's filters apply to it. A left
join publishes the rounds of pairs as an inner join does, marking the
rows whose pairs pass the join clauses, and then a round of the rows
without one, over the outer batch, whose inner columns are all NULL; the
filters apply to every batch it returns. In compact mode the round of
unmatched rows goes out alone, after the compact batch of pairs in
progress; a left join with join clauses stays out of compact mode, which
would copy the pairs before the clauses mark the rows that have one, and
semi and anti joins, which return outer rows, never enter it. With an
empty inner side the outer child is still read for a left or anti join,
whose rows all go out.

A probe that finds no record still reads a bucket, and on a table past
the cache that is a cache miss. The node therefore counts the valid
probe rows of each table built and those that found a record: after the
first 4096, if fewer than a share of them found one (the setting
`tessera.join_bloom_ratio`, 0.5 by default) and the table holds at least
4096 rows, it builds a Bloom filter of the table's keys once
(`tess_table_bloom`, see the capability
[hash-table](../openspec/specs/hash-table/design.md)), 16 bits per row in the
table's memory context, and from then on checks every batch against it
first (`tess_bloom_probe`), probing the table only with the rows it lets
through. A row it rejects has no pair, which a left or anti join returns
as it does a probe miss. The decision is the batches' fact, not the
planner's estimate of the join's selectivity, and holds until the table
is built again; a smaller table stays in the cache, where a miss costs
less than the check, and gets a filter under the same rule only for the
outer child, which saves its clauses' work on the rows it removes: the
join drops it when the child refuses it. Under a `Gather` each
participant decides on the filter of its own table by its own rows. The setting at 1 builds the
filter at the first batch whatever the sizes, at 0 never. The join may
then hand the filter to its outer child, as the capability
[key-filter](../openspec/specs/key-filter/design.md) describes.

`EXPLAIN` shows the join type for a semi, anti, left, right, full or
right anti join, the key
clauses as `Hash Cond`, `Shared Table` for a shared table, the residual ones that run in batches as `Batch
Join Filter` and the others as `Join Filter`, and an outer join's filters
as `Batch Filter` and `Filter`. With `ANALYZE` it adds what the core's
hash join and hash show: the bucket count of the last table built,
`Memory Usage`, the most the table (its chunks and, once made, its
index), the copies of inner values and spilling took at once,
`Overrun`, what of it exceeded `hash_mem` (shown only
then: a partition larger than it is joined whole), for a table that
spilled `Batches`, its partitions, and `Disk Usage`, the bytes written by
both sides, `Rows Removed by Join Filter`, `Rows Removed by Filter` and
`Rows Removed by Bloom Filter`, the valid probe rows the Bloom filter
rejected (not shown when the outer child took the filter and the join
removed none). With `VERBOSE` too: `Builds`, the tables built over the rescans, `Build Rows`,
the inner rows inserted into them, `Chunks`, the chunks of their
records, and for a table that spilled
`Resident Partitions`, those kept in memory, `Spilled Chunks`, the
blocks written by both sides, and `Tail Chunks
Kept`, the tails joined without being written, `Split Partitions`, the
partitions split into a level below, `Extra Passes`, the
passes over outer rows past the first of a partition joined in pieces,
and for a shared table `Partitions Joined Together`, the rounds, and
`Partitions Joined Alone`, the partitions one participant took whole;
`Probe Rows`, the outer
rows probed, and `Matches`, the joined
rows over every round, `Compact Batches`, the batches of copied
pairs, and `Gathered Rows`, the outer rows its input copied out of
sparse batches, each when there are any, and `Bloom Filters`, the
filters built, and
`Bloom Filter Below` when the outer child took the filter; with a shared table `Builds` counts the one build, and
`Memory Usage` each participant's chunks and value blocks, and the index
and filter of the elected one. Under a `Gather` the counters are the totals of
every participant, and the bucket count is the mean over the tables
built.

### Pruning the outer side's partitions

When the outer side is `TessAppend` over a partitioned table, the join
may prune its partitions by the keys of its table, as the capability
[partition-pruning](../openspec/specs/partition-pruning/design.md)
describes.

### Index lookups

A join of a few outer rows with a large indexed table reads the whole
inner side into its table, where the core's nested loop descends the
index once an outer row: TPC-H keeps such loops at scale 1 (Q5 and Q7
over `lineitem_pkey`, Q8 and Q21 over `orders_pkey`). For INNER, LEFT,
SEMI and ANTI joins the node has an index lookup mode: for each outer
batch of at most 64 rows it rescans its inner side, gives the batch's
keys as one array to TessHeapScan in its lookup mode, and builds a
table of the rows found before it probes the batch. EXPLAIN shows
`Inner Lookups: per outer batch`; with `ANALYZE`, `Lookups` (the array
scans), `Lookup Keys` (the keys given, duplicates included, NULLs not),
`Index Searches` (the btree's descents) and `Overrun`, the most any
batch's table took past the `hash_mem` in force when it was built, each
summed over the participants of a parallel plan; with `VERBOSE`,
`Builds` (the tables of batches with keys), and with the costs `Lookup
Estimate`, the planner's counts and the two times of the cost model
([costs.md](costs.md), the index join): the batches it looks up,
gathered where its input gathers, the keys, the lookup's descents, the
rows, the two times, the outer values copied, the nested loop's
descents, its rows, and the candidate pairs checked.

In this mode the join builds no table at its start and never treats an
empty table as the end. It asks its outer child for batches of at most
64 rows, or fewer when its parent asks for fewer; a larger one is an
error. One step, before an outer batch is probed, in `join_outer_next`,
which the rounds, the matches and the row output all read through,
prepares the batch (`join_lookup_batch`): the keys of its rows with a
key, as an array of the outer key's type in the batch's order; a batch
without one gets an empty table and finds no pairs, so LEFT returns its
rows with NULL inner columns; otherwise the inner child rescanned, the
call, and the batch's table built from the inner child's batches. The
table of a batch keeps its first chunk and its index for the next
batch's and frees the rest; values copied from the inner side are freed
with each batch. The table never spills: what passes `hash_mem` is
counted as the join's overrun.

What assumes one table for the whole join is off in the mode for good:
compact batches, which keep offsets of records across outer batches;
the Bloom filter, whose decision every new table makes again and whose
hand-down would drop the next batch's rows; the pruning of a
partitioned outer side by the table's keys; the shared table and the
spill. A rescan of the join forgets the batch's table whatever
parameter changed. Under a Gather each participant looks up the keys of
its own batches with a lookup scan of its own, not parallel-aware.

The planner offers the mode for INNER, LEFT, SEMI and ANTI joins, those
that keep the outer side alone, whose inner side
passes the scan's eligibility, with a btree index (`amsearcharray`),
not partial, not hypothetical, whose first column is a column of the
table and the inner side of one of the join's equalities. The operator,
turned to have the index column on its left, must be in the index's
operator family with the equality strategy, its input collation must
match the index's and be deterministic, and the clause must pass the
rule for promoting a clause into an index scan
(`restriction_is_securely_promotable`), as the core matches a clause to
an index column. Any key type the join takes: a key hashed from its
value has one type on both sides and the join's residual equality
decides its pairs; an outer side of another type is possible only for
the word equalities of integers, dates and timestamps, and the family
must hold both comparisons a btree array key of that type needs. A
batch's table must fit a quarter of `hash_mem` by the inner key's
statistics: 64 keys times the rows of its most frequent value, times
the bytes of a record and the values it copies, with the first chunks
of the table's records and values and its index; a column without
statistics gets no lookup, nor does a table past `effective_cache_size`.
The path is then offered only where its time is within 0.8 of the
core's nested loop's over the same keys ([costs.md](costs.md)).

A SEMI or ANTI join probes a batch's table as in the hash mode: an
outer row stops at its first pair, and a row whose key is NULL has
none, so an anti join returns it. The core's nested loop stops at the
first match too, where the mode reads every row of a key; its model
counts each side's rows to the match ([costs.md](costs.md), the index
join). A batch whose keys find
more rows than `hash_mem` holds is built whole; splitting its keys into
lookups that fit is left for later.

### Tests

`test/sql/join.sql` compares the rows of every join with Tessera on and
off through one function: counts and sums under `TessAgg`, which reads
the join's batches without pack; rows to the client with columns of both
sides, NULLs and text of the inner side; the keys as targets and no
target at all; int8 keys past the int4 range and an int4 key against an
int8 one both ways; two keys, with NULLs in the second, an int8 key next
to an int4 one, three keys, and composite keys with duplicates under an
aggregate and as rows; targets above the join in another order than the
join's and expressions over both sides, as rows, under a sort, with
rounds and a residual clause; a row-wise guard over both sides before a
batch division, in either written order; an `OR` with a null test over
both sides; a `CASE` over both sides under `sum`; residual clauses over
int4 columns of both sides with NULLs, text, an OR over both sides, with
rounds and compact batches, a text equality next to the key and a
parameter of an outer query; three inner rows per key, duplicates on
both sides and NULL keys on both; compact batches under an aggregate,
with NULLs in an outer column, and with text outer columns under an
aggregate and a limit; a side of fewer than 64 rows, an empty side on
either side, a join over a join; an inner side much larger than the
planner's estimate, which takes more chunks; a top-N sort and a limit
above the node, and a scrollable cursor through `Material`. With
`EXPLAIN ANALYZE`, the memory shown as within `hash_mem` or over it (its
bytes depend on the allocator and differ in an assert build), it shows
the counters of a join, of one with rounds and of an inner side of 20000
rows estimated at 10, which goes past a small `work_mem`; correlated
subqueries whose parameter is on the inner side, which builds the table
for every outer row, and on the outer side, which builds it once; and a
generic plan executed with two parameters. Under a `Gather` with two
workers, the core's shared hash table disabled, it compares an aggregate
over the node's partial path, rows through the `Gather`, rounds, and the
leader not taking part, and checks that the rows probed and the matches
are the totals of every participant. It also shows the core's plan
without the kernels module, for a full join, a text key the node takes
with its equality as a join filter, a key over an expression, hash joins
disabled and the switch off; `types.sql` compares joins by text and
numeric keys of every kind, with an integer key, NULL keys, numeric 1.0
against 1.00, a case-insensitive collation, spilling, the shared table
and no Bloom filter below. Spilling, at a `work_mem` of 512 kB: an inner
side of about 3 MB with duplicates, NULL keys and text, joined with the
counters shown for an inner and a left join, and compared as rows with
text of both sides, a left join with misses and NULL keys, semi and anti
joins, a residual clause, one key held by 60000 inner rows the planner
expects 10 of, joined in pieces as inner, left, semi and anti joins and
with a residual clause, 200000 inner rows with text it expects 10 of,
whose partitions split into a level below, under the same joins, a
rescan with a parameter of the outer side, and under the `Gather` each
participant spilling its own table. A shared table spilling at a
`work_mem` of 256 kB (every participant's `hash_mem` together about half
of the inner side): inner and left joins with text of both sides and a
residual clause, one key of 60000 rows the planner does not expect, semi
and anti joins over the larger side, the workers alone, a rescan of the
`Gather`, and no temporary file left; at 1 MB, partitions joined in
rounds, with a key of 100000 rows statistics do not show, under every
join kind, a residual clause, the workers alone and a rescan. Semi, anti
and left joins: `EXISTS` with and without a join clause, `IN` over a
subquery, `NOT EXISTS` with and without one (NULL keys going out), a
left join the planner turns into an anti join, left joins with misses
and NULL keys, with duplicates as rows and in compact mode under an
aggregate, with a join clause in `ON` and a filter in `WHERE`, under a
sort; an empty inner side for each kind; rescans with a parameter in the
join clauses; and under the `Gather` a left, a semi and an anti join.
The Bloom filter: with `EXPLAIN ANALYZE`, a build side of 5000 keys that
about 1 % of the probe rows find builds one for an inner, an anti and a
left join, one whose probe rows all find a key builds none, nor does a
build side of 300 rows, and an inner side with a parameter builds one
per table; the rows of inner, semi, anti and left joins through the
filter are compared, and under the `Gather` an inner and an anti join,
where the participants build at least one filter. With
`enable_parallel_hash` on, the shared table: inner, semi, anti and left
joins compared with the core, duplicate keys, an inner side past the
estimate, the leader not taking part, a rescan of the `Gather` from a
correlated subquery, the counters of that build (one build, every row,
an index sized for them all), one shared Bloom filter built for all, and
by-reference inner columns: text in the target and in a join clause,
numeric and text with NULLs over many value blocks under inner and left
joins, a table with text past the estimate, and a rescan that frees the
blocks and fills new ones. Right anti joins: `NOT EXISTS` over a kept
side smaller than the other, with NULL keys and duplicates, a join
clause, empty sides, a rescan, a table spilled at 64 kB, one key of
60000 records joined in pieces, a Bloom filter handed down, and under
the `Gather` the shared table, spilled too, the workers alone, a rescan
and a `LIMIT` under the core's `Gather`. The tests of pruning the outer
side's partitions are in the capability
[partition-pruning](../openspec/specs/partition-pruning/design.md).

`test/sql/index_join.sql` compares every index lookup with the core's
rows, the lookup's prices set to nothing so that the planner takes it:
batches with pairs, without and with NULL keys only; duplicates on both
sides; sparse batches; other join clauses; LEFT rejected by `ON` and by
`WHERE`; the inner side's clauses in TessFilter above the lookup and
columns computed over the pairs; text, date, numeric (1.0 against
1.00), char(n) of two lengths and a bigint key against an int index; a
cursor read in part, a limit, rescans with a parameter of either side; a
HOT update; a prepared plan whose index is dropped and made again;
partial, expression and hash indexes, an inheritance parent and a
nondeterministic collation refused, each beside an index or table the
mode takes; a policy of the inner table; a skewed key past `hash_mem`
whose `Overrun` stays when `work_mem` is raised during the query; no
Bloom filter; a Gather with and without the leader and its rescan, the
counters summed. Semi and anti joins, the nested loop's price raised
for the lookup to pass the margin: keys found, absent and NULL; an anti
join made of a LEFT join; keys repeated in a batch with inner clauses
that pass none, some and all of a key's rows, and a clause over both
sides; a numeric key checked again; a correlated rescan; a table past
`hash_mem`; a Gather with and without the leader; and the planner's
rows to the first match and pairs checked beside the rows the core's
nested loop reads, for four rows a key of which one, two and none
pass. At the default prices it checks the cost: keys of a batch next
to each other take the lookup, keys spread over the index and batches
of one key the core's nested loop, a table past `effective_cache_size`
none, and the planner's counts serially and per participant under a
Gather.

## TessSort

`TessSort` (`nodes/sort.c`, with its top-N heap in `nodes/sort_topn.c` and its external sort in `nodes/sort_external.c`; its planner `nodes/sort_planner.c`) stands in for the core's full `Sort` under
`ORDER BY`. It reads every batch of its batch child into `TessRows`
(records of the table format, [runtime.md](runtime.md), "Keeping rows"),
each with the sort keys in its slots and every output column in its
payload, sorts the records with the kernels ([table.md](table.md),
"Sorting records") and returns them in order.

The node is not a copy of the core's tuplesort: the records, the key
words, the sort, the merge of runs and the top-N filter of a batch are
Tessera's own, in C and Rust. What it takes from the core is sort
support (the comparators and the abbreviated keys of a type, through
`PrepareSortSupportFromOrderingOp`), `lib/binaryheap.h` for the merge of
runs whose keys the kernels do not compare, and `lib/sort_template.h` for
the ties of such keys; the one algorithm repeated in C is the heap of the
top-N sort over such keys.

### Planning

The module's `create_upper_paths` hook looks at the ordered relation: each
of the core's `SortPath`s there, also one under a `ProjectionPath`, is
replaced in place by the node's path over `tess_batch_input_path` of the
sort's input, with the same rows, costs and path keys, when

- every path key orders by an expression of the sort's input target of a
  type a key's word holds through the operator family whose order the
  word keeps (`tess_word_key_order`): int2, int4 and int8 through the
  integer one, date, timestamp and timestamptz through `datetime_ops`,
  time and money and bool through their own, or of any type with an
  ordering operator of the
  path key's operator family for the type that family compares it as
  (varchar as text; see Other types below), ascending or
  descending, NULLs first or last, at most 16 keys; under a limit, the
  first key of another type is not one passed by value without an
  abbreviated key (float8), unless a word key comes before it;
- the output has 1 to 1664 columns, a tuple's most;
- the query is not `FETCH ... WITH TIES`, which passes no bound, and the
  kernels module is loaded.

Rows past `work_mem` are sorted into runs on disk and merged (see
External sort below), so the planner's estimate of the rows is no gate.

A sort under a `Gather Merge`, a `SortPath` over a partial path as the
core plans it for a parallel ordered scan, becomes the node's path too:
every participant sorts its share, in memory or in runs of its own, and
`TessGatherMerge` (below) merges them in place of the `Gather Merge`. That path is parallel-aware only for the
counters the participants share (`TessSharedStats`: EXPLAIN sums rows,
runs, disk and memory, and the overrun past each one's `work_mem`). The
path keeps the core's costs; the ordered stage also gets the node's sort
of the cheapest partial path under `TessGatherMerge` at the batch
gather's cost of a row (below), which the core's `Gather Merge` of the
same sort may have lost to a serial sort already. `IncrementalSort` stays
with the core.
The plan's layout is dense, one column per target; the private data gives
each target's column in the child's batches and each key's target, kind
(-1 for another type), flags, ordering operator and collation, and `custom_exprs` holds the keys' expressions for `EXPLAIN`.
The path supports backward scan; mark/restore it does not, so a merge
join puts `Materialize` above it.

### Execution

The first execution reads the child forward to its end, whatever the
direction of the fetch, and appends every batch's selected rows; a key
takes the bit for NULL only when one of its rows held a NULL, so a single
int4 key without NULLs sorts as one word per row. A batch-aware parent
then gets batches of 64 rows in order, whose columns are gathered from
the records when it asks for them: a column at a time while the parent
reads one column of a batch, every column in one call of the kernels
(`tess_rows_gather_columns`) once it read more than one, as a row-wise
parent reads them all; a row-wise parent gets rows one by one, forward
or backward, from windows of 64 rows. A column at a time, each call
located the batch's records anew and checked every chunk of the table:
under a window function the gathering of eight columns took 46 ms of 2 M
rows, in one call 14 (plan 4.28); a parent reading one column of two
took 1–1.5 % longer with both gathered. A rescan without a changed
parameter returns the sorted rows again from the first; a changed
parameter of the child reads and sorts it anew. `EXPLAIN` shows the keys
as the core does; `ANALYZE` adds the method, the memory (records, values,
index, items and references at the sort), its overrun past `work_mem`
and the disk written, and with `VERBOSE` the runs and merge passes of an
external sort, the batches and rows read, the rows a top-N rebuilt and,
for a key of another type, `Abbreviated Keys`: the order of the type's
abbreviated keys the node took (`unsigned`, `signed`, `reversed` for
numeric's, `uint32`, `int32`), `none`, or `given up`. The node knows the
order by the core's comparator function, which has no other interface: a
core that renamed its comparators would show `none` and sort slower but
right, and the types suite checks text, numeric and uuid for it.

### Other types

A key of a type whose word the kernels do not order (numeric, text, uuid,
float8, ...) orders by its type's sort support
(`PrepareSortSupportFromOrderingOp` with the path key's ordering
operator, collation and place of NULLs). The kernels order the keys up to
the first such key, and its word in the records' slots is its abbreviated
key made a signed int8 in its order: the comparisons of unsigned 64- or
32-bit integers (text, uuid, macaddr, inet, bytea) flip the top bit or
extend, signed ones stay, and numeric's, a signed integer's reversed, is
inverted (a type check, since its comparison is its own static function,
checked on two values); a type without an abbreviated key has the word 0.
The converter runs per batch in a context reset per batch. As tuplesort,
the node gives the abbreviated keys up when the type's abort test
(`abbrev_abort`) finds them telling too few rows apart, at 10, 20, 40, ...
rows abbreviated, while every row is still in memory (a run on disk keeps
its items): the words the records hold become 0
(`tess_table_clear_key`), the next rows' are 0 without a conversion, and
the groups of equal words, the comparisons, decide; EXPLAIN (ANALYZE, VERBOSE) says
"Abbreviated Keys: given up". Text whose first nine bytes are the same
under an ICU collation, a million rows: 684 ms before, 627 after, the
core 669-698 (bench family exec, `prefix_icu`). After the
kernels sorted the items, each run of items whose words are equal but
for the reference is a group, whose rows are ordered in C by the type's
comparison of that key and every key after it: the first key's value in
a 16-byte row as the core's `SortTuple` keeps it, the others' gathered
from the records, sorted by the core's sort template
(`lib/sort_template.h`, comparisons inline). The runs' starts are marked
in a bitmap first, so that the items are freed before the group's rows
take their memory. An external sort orders each run the same way, and
merges runs in C: a binary heap of the inputs, made anew for every 64
rows, ordered by their next rows' lanes and then by the comparisons, a
row's values read from its block. A first key of such a type without an
abbreviated key makes every row one group, which the node sorts by the
comparison as the core's sort does: over the same scan of a million
rows, text under a libc collation 2712 ms by the core and 2640 by the
node, float8 90.7 and 89.1, float8 and an integer 125.0 and 92.6 (plan
4.21 а; an earlier measurement over 2 M rows of text had the node 2 to 7
% slower and left the case to the core). Under a limit, a type passed by
value compares cheaply, and the core's bounded heap of tuples stays
ahead (float8, `LIMIT 10`: 10.5 ms against 16.5; text 132.7 against
117.0 the other way): the planner leaves that case to the core.
`EXPLAIN` shows a key's collation when it is not the default, as the core
does. Under a limit the top-N heap of such keys is the node's, in C (see
Top-N). At 2 M rows in memory: numeric 125 ms against 296, text under
`"C"` 187 against 366, text of the default collation after an int4 of
1000 values 532 against 742 (bench/pg sort, pg-sort-WXjAaO).

A string that orders by its bytes, `text` and `varchar` under a
collation PostgreSQL compares by bytes (`C`, `POSIX`, the builtin
provider's) and `bytea`, each by its type's default operator class of
B-tree, is such a key of a kind of its own (`TESS_SORT_KIND_BYTES`): its
word is not the core's abbreviated key, which under C hashes up to 64
bytes a row to decide whether to give the keys up, but its first eight
bytes the kernels make (`tess_text_sort_words`, a big-endian integer,
its top bit flipped), which the node never gives up; EXPLAIN (ANALYZE,
VERBOSE) says "Abbreviated Keys: bytes". The groups of equal words go to
the type's comparison as every other's, which under such a collation
compares the bytes and then the length, the strings' order. A value
compressed or stored apart is made plain for its word. A key of another
operator class, or of another collation, keeps the generic kind; so
does a string key of an ordered gather, whose merge of the workers'
rows keeps the abbreviated keys. In an assert build the node checks each
pair of rows one after the other in its output, after a sort in memory,
a top-N heap and a merge of runs, by the string's full bytes.

### External sort

When the rows in memory, what sorting them takes and a chunk more pass
`work_mem`, the rows so far are sorted and written as a run, and memory
is freed for the next. `TessRows` then takes chunks of an eighth of
`work_mem`, not of 1 MB, so that runs fill it evenly. Every key of an
external sort's items has its bit for NULL, so that every run's items
have one width. A run is a set of its own (the capability
[spill-format](../openspec/specs/spill-format/design.md), "The files of a set")
of block pairs: a block of the by-reference values of some rows, one
after another, and a chunk of columns (`TESS_SPILL_COLUMNS`) of those
rows: a lane of the output columns' NULL bits per 64 stored words, a lane per output column,
a by-value Datum or a value's byte in its block of values, and a lane per
word of the rows' items without the reference, which the merge compares:
the last word goes when it holds no key's bits (an int4 key's 33 bits
merge as one word, not two), else the reference's bits are 0. With
by-value columns only, a column goes into its lane a run of rows at a
time. A run's block pairs are written and read back through the
runtime's one writer and one reader of chunks of columns
(`TessColumnsWriter`, `TessColumnsReader`), which check each pair once
as it is loaded. A block holds a 128th of `work_mem`, 64 rows at least.
The runs of the input are the partitions of one set of files, and each
pass's runs of another: a file per run made closing and deleting them
8 % of the sort, and 4116 runs at 64 kB twice the core's time.

After the input, the runs merge with the kernel `tess_sort_merge`
(`tessera/sort.h`): each run's current block in memory, its key lanes
from its next row on, the kernel putting out the run of each row in order
through a loser tree it keeps between calls in the node's words, and
stopping when a run's block is done with more of it to come, which the
node then reads. (A heap built anew for every 64 rows took 30 % of the
sort; a head per run cached as a u128 and compared without branches was
10 % slower than reading the lanes.) A merge takes as many runs as a block pair each fits
`work_mem` (the pairs a batch put out points into stay only until the
next batch), 6 at least as the core's does (a small `work_mem` is passed
then) and 256 at most; more runs merge in passes into longer runs first.
At 4 MB a merge takes 64 runs: 2 M rows make 41 to 55 and merge once.
The last merge streams: every batch of 64 rows takes its columns from the
runs' blocks, a by-reference value pointing into its block of values, and
the blocks a batch points into are freed with the next batch. A plan that
may scan backward (`EXEC_FLAG_BACKWARD`) merges into one run instead,
whose blocks are read by their positions, a window within one block, in
either direction. A rescan without a changed parameter starts the last
merge again over the runs on disk; a changed one reads the child anew.
When a run goes to disk, the set and partition each run takes, the
blocks and the runs a merge reads, and which runs each pass merges are
the decisions of the machine of the crate `relspill` (its module
`sort`), which the node steps after each batch, at the end of its input,
through the passes and at a rescan; the merge of the rows stays the
node's and the kernels'.
`EXPLAIN ANALYZE` shows `Sort Method: external merge` and the disk
written, `VERBOSE` the runs and the passes. At a `work_mem` of 4 MB, 2 M rows sort in 0.35
to 0.55 of the core's time (an int4 key and column 81 ms against 203,
two keys 116 against 328, with text 128 against 232; in memory the first
takes 58); at 64 kB, where the runs are small and the passes many, 249
against 390, and with text 535 against 510.

### Top-N

A limit above (`TessLimit`) passes the node its bound, the count plus the
offset, through `set_tuple_bound` before it fetches. When the bound's heap
and the records appended before a rebuild fit `work_mem`, beside what a
rebuild takes (a batch, the bound's new records and a chunk of slack for
each of the two tables it holds), the node keeps
the best rows in a max-heap of their items (`tessera/sort.h`), every key
with its bit for NULL so that the item's width never changes: a batch's
key columns are read first, and once the heap is full only the rows whose
keys beat the worst kept stay in the batch's mask, so only they have
their other columns read, are appended and go into the heap. When the
records outnumber four times the bound or 65536, whichever is more, or
fewer, as many as the memory left holds but twice the bound or a batch
at least, the rows are made anew from the heap's (`Rows Rebuilt` in
`EXPLAIN (ANALYZE, VERBOSE)`), so that keys in the reverse of the order,
each row beating the ones kept, take bounded memory; under little
memory a bound stays a top-N, rebuilt more often. The records leave out
the copies of values by reference: a rebuild also comes once the rows'
bytes, those copies too, with the kept rows' share of them that a
rebuild copies, would pass the memory left beside the heap and a chunk
of slack. It still waits for twice the bound or a batch of rows, and
for twice the bytes the last rebuild left, so that each drops half of
both and rebuilds stay linear in what is appended, kept rows of large
values too; the bound's own rows may pass the memory, as in the core's
bounded sort. At the end the heap's
items sorted give the rows in order. A rescan with a bound larger
than the rows kept reads the child
again; a smaller one returns the first of them. `Sort Method: top-N in
memory`. A first key that is the `count(*)` of a child `TessAgg`,
descending, hands the child the bound before each read of it, the first
and every one after a rescan or a bound grown (`tess_agg_set_floor_bound`
in `nodes/internal.h`): the child may then make only the groups a top-N
of that bound can return, so the rows read serve that bound alone, and a
larger one reads the child again, also after a sort without a heap.

With a key of another type the heap is the node's, in C, as the core's
bounded heap: slots of the items' words (the kernels' layout, from
`tess_sort_key_lanes` over a batch's keys) and the values of the keys
from the first generic one on, pointers into the records, with a spare
slot for the row coming in. Once the heap is full a batch keeps the rows
whose lanes order before the worst's, or, when they are equal, whose
values do by the comparisons; those are appended and pushed one by one.
A rebuild keeps the slots in place with their new references and values.
At the end the kernels sort the heap's items and the groups of equal
words are ordered as in a full sort. The first 10 of 2 M rows: numeric
90 ms against 159, text under `"C"` 49 against 94 (pg-sort-kLXeKY).

A string by its bytes whose batch offers it in the bytes form takes its
words from the bytes. A row whose lanes equal the worst's, the keys
before the string and its first eight bytes, is decided by its full
bytes against the worst's value, the order of the type's comparison
under such a collation, and only a string equal to the worst's goes on
to the keys after it. The string's values, and those of the keys after
it, are asked only for the rows left: the source makes values for those
rows alone (`Values Decoded` of the Parquet scan), strings of one long
prefix too. In an assert build each row the lanes drop, when the string
is the first key, is checked by its full bytes against the worst kept,
and each decision by the full bytes against the type's comparison.

### Tests

`test/sql/sort.sql` compares the rows of every query in order with
Tessera on and off: int4 and int8 keys ascending and descending with
NULLs first and last, three keys, a key the query does not return, a key
the child computes; over a filter keeping no row, one, 64, 65 and more;
text carried along; a join below, packed; a limit with an offset above,
which reads the node's batches; 100000 rows with text of up to 300 bytes;
a merge join above through `Materialize`. At a `work_mem` of 64 kB,
runs and passes: 100000 rows with text, every class of key both ways
with NULLs first and last, several keys, equal keys, an empty and a
one-row input, rescans with and without a changed parameter, and a
scrollable cursor over one run. It shows the core's plan
without the kernels module, for a first float8 key and under `LIMIT`; a scrollable cursor forward and backward across windows and
past both ends, and one whose first fetch is backward; a correlated
subquery whose parameter reaches the child, sorted for every outer row,
and one whose parameter stays above the node, read once; and a generic
plan with a parameter. `test/sql/types.sql` compares sorts by numeric (NaN
and infinities, 1.0 and 1.00 equal), text under `"C"` both ways with long
common prefixes, uuid, two keys of other types, text and float8 after an
integer key, an expression; the core's sort for a first float8 key and
under `LIMIT`; at 64 kB external merges of such keys and a scrollable
cursor over one run; a rescan with a new parameter; workers under the
core's `Gather Merge`; top-N with equal words (1.0 and 1.00, a long
common prefix), an offset, a bound past the rows, a bound of 0, rebuilds
with the best rows arriving first. Mutations each fail it: groups left
unsorted, the kernels' merge by words, numeric's words not inverted, the
comparison of the first generic key only, a merge by words only, and for
top-N the batch filter or the heap by words only, the heap's groups
left unsorted, a rebuild that keeps the old references. A rebuild that
keeps the old values reads freed memory that still holds them in a
build without assertions, and passes.

## TessAppend

`TessAppend` (`nodes/append.c`) stands in for the core's `Append` under a
batch parent: it reads its batch children in turn and gives the parent
each child's batches as they are. Under the core's `Append` every child's
batches became rows, and a pack node above made batches of them again:
13 ms of an aggregate's 31 over two filtered scans of a million rows each
(the scans alone took 18).

### Planning

The node has no hook. It publishes `wrap_append`, which
`tess_batch_input_path` calls for an `Append` path under a batch parent,
so the node never stands under a row-wise one, where the core's `Append`
passes rows at no cost of its own, and it survives the core rebuilding a
partitioned table's paths after the scan/join target is applied. It
takes the `Append` of a base relation's children (a partitioned table,
an inheritance tree, a `UNION ALL` the planner made a relation of) or of
a set operation's branches, in a plain `SELECT` without row marks, when
the path is not parameterized, has two children at least, each of which
has a batch path (`tess_batch_input_path` again) and one of which at
least does more than pack rows. The path copies the `Append`'s
properties, parallel ones included, and costs it less the core's half of
`cpu_tuple_cost` a row. The plan data keep the core's description of
pruning the partitions while executing where the relation's clauses make
one
([partition-pruning](../openspec/specs/partition-pruning/design.md)).

The plan's layout is dense, a column per target; each child's plan has
as many targets, in the same order. The relation's clauses, which the
core passes to a custom scan of it, are the children's to evaluate: the
core translated them to every child. A set operation's columns become the
first child's targets, as `EXPLAIN` of the core's `Append` shows them.

### Execution

Each child is read through a batch input, which gets the parent's request
in the child's own columns (every column for a row-wise parent). The
batch given out is the node's own: the child's row mask and table, and
`get_datum_column` that renumbers the column by the child's layout and
asks the child's batch, so nothing is copied. A bound from a limit above
goes to every child, as `ExecSetTupleBound` passes it to the children of
an `Append`. A rescan passes the changed parameters to the children,
rescans them and starts from the first.

In a parallel plan the path is parallel-aware as the core's Parallel
Append is, and the node shares its children out the same way: in its
chunk of the query's shared memory, after the rows of its counter
(`TessSharedStats`, the batches), a lock, the child a worker looks at
first and a flag per child that needs no more participants. A worker
takes the first unfinished child from there on, going round to the first
partial child; the leader takes them from the last down; a child that is
not partial is finished as soon as someone takes it, a partial one when
someone reaches its end, while the others still reading it go on. Without
shared memory the node reads every child in turn. `EXPLAIN (ANALYZE,
VERBOSE)` shows the `Batches` given out, every participant's.

### Pruning

The node prunes the partitions among its children while executing, by
the query's parameters and by the keys of a hash join above, as the
capability
[partition-pruning](../openspec/specs/partition-pruning/design.md)
describes.

### A join's Bloom filter

A hash join above may hand the node its Bloom filter, which it forwards
to every child, as the capability
[key-filter](../openspec/specs/key-filter/design.md) describes.

### Tests

`test/sql/union.sql` shows the plans and compares every result with
Tessera off: `UNION ALL` of two and of five branches (an empty table, a
branch without rows, a constant target, a plain scan), columns in
another order in each branch, nested `UNION ALL`, branches of int4 and
int8, branches of core scans only (the core's `Append`, packed), rows to
a row-wise parent (the core's `Append`), a hash join and a sort above, a
limit whose bound reaches a top-N sort in each branch, a correlated
subquery and an initplan; an inheritance tree; partitions, one of them
partitioned again, pruned while planning to two and to one, by a
parameter over another column (the node); pruned while executing (the
capability
[partition-pruning](../openspec/specs/partition-pruning/design.md)); the
parallel plans: the children shared out, a child without a partial path,
three of them with a partial one, the workers alone, a rescan under
`TessGather`, and a partial `Append` that is not parallel-aware. `UNION`
without `ALL` over the node, with NULL, duplicates, two columns and
three branches, `EXPLAIN VERBOSE`, a sort and a limit above, in a
subquery, spilling at a `work_mem` of 64 kB; a `UNION` within another
set operation stays the core's. `INTERSECT` and `EXCEPT` with and
without `ALL`: NULL keys, duplicates on both sides, an empty side, keys
of int2, date, text and numeric, sides of other types, a group of 2000
copies, numeric 1.0 against 1.000 alone and with another column (the
group's first row's form, as the core's), a sort and a limit above, one
within another set operation (the core's inside), both kinds of spill at
64 kB, a correlated subquery. Mutations fail it: the right side's
constant 0, a group's copies cut at a batch, `EXCEPT ALL` the left rows
alone, the right side only probing a table that spilled. A mutation that
skips resetting the shared memory on a rescan gives a wrong result
there; one that leaves a child that is not partial unfinished once a
worker takes it does not show: another participant reads it again only
while the worker is still reading it.

## TessGather, TessGatherMerge and TessSend

`TessGather` (`nodes/gather.c`, its planner `nodes/gather_planner.c`) stands in for the core's `Gather` over a
batch subtree, `TessGatherMerge` for its `Gather Merge`, and `TessSend` is
the subtree's top in every worker. The
core's `Gather` passes rows one by one: a worker forms a minimal tuple of
each and puts it into a queue, the leader reads and deforms it. Through
it 1.33 M rows of a filtered scan took 27 to 30 ms with two workers,
against 12.4 ms in one process: the parallel plan was slower than the
serial one.

### Planning

The module's `create_upper_paths` hook, at the final relation, walks the
tree of each of its paths (projections, sorts, aggregates, grouping
sets, window functions, unique, limit, row locks, material, memoize,
joins, appends, set operations, recursive unions, modifications, the
subqueries of min/max aggregates, which the core plans without the final
stage, and custom paths) and replaces a `GatherPath` whose child is a
Tessera path by `TessGather` over `TessSend` over that child, with the
same rows and costs, when

- the gather plans workers (a single copy runs in one worker without the
  leader; the core makes one only as the plan-level `Gather` of
  `debug_parallel_query`, outside the paths, and it stays);
- the child is parallel-safe, unparameterized, of a column at least;
- `tessera.batch_gather` is on (the default).

A projection the core put under the gather, over a Tessera node that
projects (`dummypp`), goes to a copy of that node, which computes the
target in the workers, as the core's plan would. A gather that projects
itself, of a target the workers may not compute (a parallel-restricted
function), becomes a projection over `TessGather`, computed in the leader
as the core's `Gather` computes it.

Once a query has executor parameters (an initplan, a subplan, a
recursive CTE, a set operation), `finalize_plan` requires one of the
core's Gathers or Gather Merges over every parallel-aware plan node, for
the rescan parameter it adds, and knows no custom scan that gathers. So
`TessGather`'s plan holds back the flag of the parallel-aware nodes under
it, and the module's `planner_hook` gives it back once `standard_planner`
is done: the flag gets a node its shared-memory callbacks. The rescan
parameter comes from the node instead: its plan takes one
(`assign_special_exec_param`), and the hook, after `standard_planner`,
adds it to the external and all parameters of every node between the
gather and the parallel-aware nodes below it, as `finalize_plan` does
under a core's Gather. A rescan of the gather passes its changed
parameters (an initplan's) and that one to the leader's own part, which
rescans at its first fetch, after the launch set the workers' shared state
up again: without it the leader's part kept its rows of the last scan (a
sort its share, a shared table its build), while the workers scanned
anew, and a subquery run again for each outer row gave wrong results
(plan 4.32).

A `GatherMergePath` over a Tessera path becomes `TessGatherMerge` over
`TessSend` the same way when every path key is one `TessSort` takes: a
target of a type a key's word holds through the family whose order the
word keeps, or of another type by its ordering operator (as for
`TessSort`, "Other types", at most 16 keys), and the kernels module is
loaded; TessSend's data then lists each key's target, kind, flags,
ordering operator and collation.

That replacement keeps the core's costs, and a `Gather` the core costs at
`parallel_tuple_cost` a row has often lost to a serial path by then.
So the module also offers the node's own paths where the core gathers,
at a quarter of `parallel_tuple_cost` a row (13.3 M rows took the leader
at most 3.5 ns each through `TessGather` against 14 through the core's
`Gather` over the same nodes): the `set_rel_pathlist` and
`set_join_pathlist` hooks add `TessGather` over a base or join
relation's cheapest partial path when that is a Tessera path, before the
core gathers the same partial path at its own cost, and the ordered
stage's hook adds `TessGatherMerge` over the node's sort of the cheapest
partial path; `add_path` keeps the cheaper. At the default costs, 2 M
rows of `bench_sort` ordered by an int4 key then run in parallel, 61 ms
against 82 for the serial `TessSort` chosen before, `ORDER BY ... LIMIT
10` 10 ms against 32 for the core's `Gather Merge` over `TessSort`s that
get no bound, and a scan returning 200000 of the rows 7 ms against 8.

A `TessPack` above the gather goes, since `TessGather` gives batches. The
plan sets `parallelModeNeeded`; `TessGather`'s layout is dense, one column
per target, and `TessSend` keeps its child's.

### Execution

`TessSend` is parallel-aware: in the leader it puts into its chunk of
the query's shared memory a queue of 256 kB per worker, the leader its
receiver. In a worker it reads its child's batches and copies their
selected rows into a message: a small header (the columns, the words of
the rows' sort items, the bytes of values), a chunk of columns as the
blocks of an external `TessSort` (`TESS_SPILL_COLUMNS`, above): a lane
of the rows' NULL bits per 64 stored words (word w takes bit w % 64 of
lane w / 64), a lane of words per column, a by-value Datum or a value's
byte offset in the values, and after the chunk the by-reference values'
bytes. The runtime's one writer of chunks of columns appends the rows
(`TessColumnsWriter`, as it writes an external sort's runs), and the
leader shows a message through the one reader (`TessColumnsReader`)
without the check of a block read from disk: a worker of the query wrote
it. The rows of a message are as many as a quarter of the queue holds in
lanes, 64 to 1024; a message is sent when its rows are full or the next
row's values would pass the room for values, half the queue to start. A
first row of a message whose values alone pass that room grows it, and
the rows after it, in that message and the next ones, take the room so
grown. Rows go to no parent; when the leader has detached from the queue
(a limit above was met), the worker stops.

`TessGather` launches the workers as `ExecGather` does
(`ExecInitParallelPlan` with the child's external parameters,
`LaunchParallelWorkers`, the queues attached with the workers' handles).
It reads the queues in turn without waiting and gives its parent each
message as batches of up to 64 rows whose columns point into the message.
While every queue is empty and the leader takes part
(`parallel_leader_participation`), it reads `TessSend`'s child itself as
a batch input; when it does not, it waits on its latch. It ends when every
queue is detached and its own share is read. Without launched workers the
leader reads the whole child. The shutdown detaches the queues first, so
that a worker blocked on a full one stops (a limit above met), then
finishes the workers and
moves their counters into the plan's nodes for `EXPLAIN ANALYZE`; a
rescan shuts them down and marks the child to rescan (above), and the next fetch launches
anew. A bound set by a limit above (`set_tuple_bound`) goes to the
leader's child and, through TessSend's shared memory, to every worker's,
so that a sort below keeps a top-N heap in each participant; the core's
`Gather Merge` passes no bound to a custom scan. `EXPLAIN` shows
`Workers Planned`, `ANALYZE` `Workers Launched`, and `VERBOSE` the
messages and the rows from the workers and of the leader.

### Merging

Under `TessGatherMerge` a message carries, after the columns' lanes, a
lane per word of the rows' sort items as the runs of an external
`TessSort` keep them (every key with its bit for NULL, the reference left
out, and the last word when it holds only the reference's bits): the
kernel `tess_sort_key_lanes` (`tessera/sort.h`) writes them for a batch's
selected rows from its key columns. The leader copies its own rows into
messages of the same form, first, so that it sorts its share while the
workers sort theirs; then it waits for a message of every worker and
merges the streams with `tess_sort_merge` through a loser tree kept
between calls. A batch takes up to 64 rows in order, its columns copied
into the node's arrays, a by-reference value pointing into its message; a
stream whose message ran out loads the next only when the next batch is
asked for, once the rows pointing into it are consumed, so the merge
stops at a stream's last row in hand and the batch goes out shorter.

With a key of another type the lanes hold the keys up to it, its word
its abbreviated key (each process makes them alike from the values:
`TessSend` never gives them up, whatever its `TessSort` did), and the
leader merges in C: a binary heap of the
streams with rows in hand, made anew for every batch, ordered by their
next rows' lanes and then by the comparisons of that key and the ones
after it, their values read from the messages; the batch stops at a
stream's last row in hand as above. A limit's bound reaches the workers'
`TessSort`s, which keep top-N heaps. With two workers, 2 M rows: numeric
118 ms against 291 for the core (serial 125), text under `"C"` 152
against 385, the first 10 rows by numeric 38 against 66, where the core's
`Limit` over its `Gather Merge` over the node's sorts took 57
(pg-sort-w2-lg8fvZ).

With two workers, 2 M rows ordered by an int4 key take 61 ms against 100
for the core's `Gather Merge` over the same `TessSort`s and 81 for a
serial `TessSort` (with text 76 against 120 and 113; two keys 77 against
130 and 118); with four, 54 against 105. The leader then merges at about
16 ns a row while the workers wait on full queues, and sorts its own
share before: with `parallel_leader_participation` off, four workers take
44 ms. Under `LIMIT 10` 17 ms against 29, the workers keeping a top-N
heap.

On 20 M rows of which 13.3 M pass the gather, one process takes 124 ms;
with two workers `TessGather` takes 67 ms against 250 to 274 for the
core's `Gather` over the same nodes and 317 for the core's plan, with four
47 against 188 and 218.

### Tests

`test/sql/sort.sql` compares the rows of `TessGatherMerge` in order with
Tessera off (`test/sql/types.sql` for keys of other types: numeric,
text under `"C"`, two such keys, text after an integer, limits, the
workers alone over 200000 rows whose words are equal, past `work_mem`;
a merge by the words only fails it): keys of both kinds, both directions and places of NULL, text
and values of 2000 bytes carried along, sorts past `work_mem`, the
workers alone, a limit and an offset, a rescan, and the core's
`Gather Merge` with `tessera.batch_gather` off.
`test/sql/parallel.sql` shows the plans and compares the rows with the
serial plan's, and at the default costs the plans that go parallel only
through the node's own paths: scans, filters, joins and aggregates under `TessGather`;
200000 rows with NULLs, text and values of 2000 bytes that fill a
message's half of its queue before its rows do; twenty columns, which
narrow a message's rows; the workers alone; a limit that stops them while
they send; an error in a worker; and the core's `Gather` with
`tessera.batch_gather` off.
