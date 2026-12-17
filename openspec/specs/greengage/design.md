# greengage: how it is built

Greengage 7 is a fork of PostgreSQL 12 that spreads a table over many
servers and runs one query on all of them at once. Tessera builds there
from the same tree as on PostgreSQL, and its nodes run inside
Greengage's plans, on every server that holds the table's rows. This
page explains how the port is built and why. The rules, the plans each
case gets and what stays the core's are in the capability's spec,
[spec.md](spec.md), next to this page. The guide for a user, with a
plan, the build, the limits and the numbers, is
[docs/greengage.md](../../../docs/greengage.md). How each node works,
on either core, is in [docs/nodes.md](../../../docs/nodes.md).

## Background

Tessera's nodes work on **batches**, groups of up to 64 rows kept by
column. A **batch parent**, such as `TessAgg` or `TessHashJoin`, reads
batches from its child; over a child that returns rows it reads
through `TessPack`, which packs the rows into batches. The **kernels**
are Tessera's functions over a batch, written in Rust.

A Greengage **cluster** is one **coordinator** and several
**segments**. Each segment is a PostgreSQL server that holds a share
of each table's rows. A table's **distribution** says how its rows are
shared out: by a hash of some columns, at random, or **replicated**, a
full copy on every segment.

The coordinator plans a query. Greengage has two planners: PostgreSQL's,
which it extends, and **GPORCA**, a planner of its own. The setting
`optimizer` chooses; GPORCA is the default. Only PostgreSQL's planner
builds **paths**, the ways to compute a relation that the planner
weighs by cost, and only it calls the hooks through which an extension
adds paths of its own.

A **Motion** is a plan node that moves rows between servers. A
**Gather Motion** brings rows to the coordinator, a **Redistribute
Motion** sends each row to the segment that a hash of its keys names,
and a **Broadcast Motion** sends every row to every segment. The
coordinator cuts the plan at its Motions into **slices**. A slice runs
in a process of its own on each server it is placed on, and that
process runs its nodes as PostgreSQL's executor runs a plan. A path
says where its rows are, its **locus**: on the coordinator, spread over
the segments, or the same on each.

A Motion's sender waits until its reader takes its rows. A node that
stops reading a child before the end must tell the nodes below to stop,
or the senders of a Motion below wait for ever. Greengage calls that a
**squelch**. A node of Greengage is also told, through its executor
flags, whether a rescan may follow; when none can, it frees its memory
at its end.

**Append-optimized** tables are Greengage's own storage. Their rows are
written in blocks, by row (`ao_row`) or by column (`ao_column`), and
often compressed. A deleted row stays in its block; a **visibility
map** of the table says which rows are gone. There are no heap pages.

A query's memory is set by `statement_mem`, which Greengage shares out
among the plan's nodes that ask for memory: each gets an **operator
share**. A node's temporary files belong to a **workfile set**, which
Greengage's workfile manager counts against limits per query and per
segment.

A **custom scan** is the plan node through which an extension adds a
node of its own; every Tessera node is one. Its children are its
**custom plans**. Greengage's 7.x walks those children like any other
node's, squelches a custom scan through a callback, gives it an operator
share on request, and sends a query to some segments only, as when the
node says it reads rows only from its children. That is **targeted
dispatch**: a query that names one value of a table's distribution key
goes only to the segment that holds it. These are features of the core,
from the commit of 7.x that `.github/greengage.env` names on. Without
them a plan under a custom scan loses its Motions.

## The problem

1. How does one tree build for PostgreSQL 18 and later and for a fork of
   PostgreSQL 12, without making PostgreSQL's code harder to read?
2. Greengage writes the header of a value of variable length in another
   byte order than PostgreSQL. The kernels read those headers. How do
   they read the right one, and how is a wrong build caught?
3. GPORCA calls none of the hooks that add Tessera's paths. What does
   `tessera.enable` mean while GPORCA plans?
4. A segment's process starts with the session's settings only where
   they are marked to be sent. How do Tessera's settings reach it?
5. An append-optimized table has no heap pages, which Tessera's heap
   scan reads. How is it read in batches?
6. Greengage's plans compute a grouping, a `DISTINCT` aggregate, a join
   and a limit in stages around Motions. How do Tessera's nodes take
   those stages without moving rows between segments themselves?
7. How do Tessera's nodes squelch, free their memory at their end, ask
   for an operator share, and count their files as workfiles?

## Goals and what they cost

- **One tree, one set of modules** (questions 1 and 2). A core is told
  by what it has, not by its name, and PostgreSQL's code is left as it
  was. The cost: a flag and a header of shims to keep, and a build of
  the kernels for each byte order.
- **A refusal, not a silent no-op** (question 3). The switch on with
  GPORCA is an error. The cost: a user who wants Tessera turns GPORCA
  off.
- **The core's plan shape** (question 6). Tessera takes the paths the
  core builds, Motions included, and replaces nodes inside slices. It
  moves no rows between segments itself. The cost: where the core's
  shape is poor, Tessera's is too; and the Motions pass rows, so a node
  above one packs them into batches again.
- **The core's storage code** (question 5). Tessera reads
  append-optimized blocks through the primitives the core uses for its
  own scan, under the core's scan node. The core keeps the planning of
  the table, its visibility and its partitions. The cost: the reader
  follows the core's code and changes with it.
- **Greengage's own rules of execution** (question 7). Tessera's nodes
  behave as Greengage's own nodes do at their end, on a squelch and
  for memory. The cost: a node frees its table at its end and builds it
  again on a rescan, where PostgreSQL keeps it.
- **The same rows as the core's.** The suites of the nodes compare each
  query's rows with Tessera on and off on a cluster.

## The whole in one picture

```
 coordinator   PostgreSQL's planner (optimizer off)
               the core's paths and Tessera's, chosen by cost
                       │  the plan, cut into slices at its Motions
                       ▼
 coordinator   Gather Motion ◄────────────────────────┐
                                                      │
 each segment  TessAgg (final stage)                  │ rows
                 └─ TessPack                          │
                      └─ Redistribute Motion ◄──┐     │
                                                │     │
 each segment  TessAgg (partial stage) ─────────┘     │
                 └─ TessPack ── reads the table's     │
                      │         blocks itself         │
                      └─ the core's scan of an        │
                         append-optimized table       │
```

The coordinator plans with PostgreSQL's planner. Tessera's hooks add
paths beside the core's, and the cost decides, as on PostgreSQL. The
plan goes to the segments in slices. Each segment runs Tessera's nodes
from the same modules, preloaded on every server. Rows cross a Motion
as rows; on each side of it Tessera's nodes work in batches.

## The build

`host.mk` asks `pg_config` two things: the release of PostgreSQL the
core is or forks, and whether it answers `--gp_version`, which a fork of
the Greenplum family does. By the answers it picks the headers to add
and the build of the kernels. Every module includes
`include/tessera/compat.h` first. It reads the core's own version
macros, `PG_VERSION_NUM` and `GP_VERSION_NUM`, which only the family
defines, into two numbers, `TESS_PG_MAJOR` and `TESS_MPP`. It then gives
an older core **shims**: the functions, macros and types each later
release of PostgreSQL added, up to 18, written over what the older core
has, a section a release. Headers a release added come from
`include/compat/pgN`. A core whose shims are not written stops the build
with an error. So does a fork of the family without the core's support
of custom scans with children.

PostgreSQL names its built-in functions in C by `F_*` macros, each the
number of a function in the catalog. PostgreSQL 14 forms a name from the
function's SQL name and argument types; PostgreSQL 12 from its C
function, and a few names mean another function there. So the shim of
`utils/fmgroids.h` is generated once from PostgreSQL's names and
Greengage's catalog (`include/compat/pg14/gen_fmgroids.py`) and kept in
the tree. A name is defined only where Greengage's function of that
number has the same name, arguments and result. Code that needs another
is compiled out on the family.

Code that follows an interface of PostgreSQL tests `TESS_PG_MAJOR`; code
that follows the family tests `TESS_MPP`. No macro, function or type
names Greengage; comments do, where they explain what the family does. A
later fork of the family, or Greengage on a newer PostgreSQL, needs its
properties written in `compat.h` and little else.

On the family the top `Makefile` builds the three modules, the Parquet
module and the runtime library. It runs the family's suites alone:
PostgreSQL's need a temporary instance, which a cluster is not. The
gather nodes of PostgreSQL's parallel query are not built: Greengage
runs no parallel workers. `nodes/mpp_stubs.c` gives the planner their
entry points, which add nothing.

Most shims give a later name to what PostgreSQL 12 already has. A few
need more:

- **Resource owners.** From PostgreSQL 17 the Parquet module has the
  resource owner remember each temporary file of a copy, and an error
  releases the owner, which removes the file. Before 17 the runtime
  gives the same calls (`runtime/resowner.c`): a list of the module's
  resources and one callback of resource release, which the core calls
  with each owner it releases as the current one. The module's code
  stays that of 17.
- **The hook of utility statements.** Before 14 it takes no
  `read_only_tree`, and before 13 a buffer for the command's tag in
  place of its completion: the Parquet module copies the statement
  always there, and writes the tag.
- **Widths of integers.** On macOS PostgreSQL 12 declares `uint64`
  `unsigned long`, where the Rust headers declare `uint64_t`, `unsigned
  long long`. The Parquet module declares its 64-bit integers as the
  Rust headers do; the values of Tessera's own C API keep its `uint64`.

Refused:

- **A branch of the code for Greengage.** Every change of `main` would
  need porting, and the branch would drift.
- **A flag named after Greengage.** It says nothing about what a core
  has, and a second fork would need a second flag.
- **Patches kept in a branch of Greengage's tree.** A released core
  would never run Tessera. The core's maintainers took the support of
  custom scans with children and the scan primitives of
  append-optimized tables instead.

## The headers of values of variable length

PostgreSQL writes the header of a `text` or a `numeric` value in the
machine's byte order. Greengage writes it in network order on every
machine, its flags in the high bits. The Rust kernels read these
headers to walk values. They are built with the Cargo feature
`network-varlena` for the family (`rust.mk`), into a target directory
of their own, so that both builds can live in one tree.

A build of the wrong order would read every length wrong. At load,
`tessera_kernels` makes a header with the core's own macro and checks
which order it has. On a mismatch the load fails with an error that
names the setting to change; the spec gives its SQLSTATE.

The reader of Parquet files, `tessera-parquet`, writes the header of
each text value it gives the module. It has a feature of the same name
and writes the headers itself in the core's order. The feature turns on
no other crate's: the one crate of kernels it links, `relkernels` for
the pattern of `LIKE`, knows no header. `rust.mk` builds the reader
beside the kernels, with their features.

Refused: converting headers at the boundary, which copies every value;
and choosing the order at run time, a branch in the walk of each value.

## The switch and GPORCA

The spec keeps `tessera.enable` off by default on the family and refuses
it beside GPORCA. With `optimizer` on, the coordinator gives a query to
GPORCA, which calls none of the path hooks, so the switch would do
nothing and say nothing. A planner hook of `tessera_nodes` refuses the
two together on the coordinator. It makes the test the core makes before
it calls GPORCA, so a query the core keeps from GPORCA, such as a
parallel retrieve cursor's, whose rows the segments return to the client
directly, is planned as usual.

Not built: rewriting a plan GPORCA has finished into one with
Tessera's nodes. It would need an assembler of Tessera's plans
without paths.

## The settings on the segments

A segment's process for a later slice starts with only the settings
marked to be synchronized; an extension's are not, by default. Every
setting of Tessera carries `TESS_GUC_SYNC`, which `compat.h` makes the
family's flag for that and 0 elsewhere. So every slice runs with the
values the coordinator planned with, as the spec promises.

## The children of a custom scan

Tessera's nodes keep their children in their custom plans, as on
PostgreSQL. On the family each node also sets the flags the core reads:

- **Rows only from its children.** Every node of `tessera_nodes` but
  the two that name a table, `TessHeapScan` and `TessFilter`, sets the
  flag that lets the core's targeted dispatch look through it.
  `TessPack` may read its child's table in the child's place, but it
  returns the same rows on the same segments.
- **The order of start.** Greengage walks a node's children in the
  order of its custom plans, and a shared scan of a common table
  expression is produced by the first one the walk meets. A node must
  list its children in the order it starts them. `TessHashJoin` starts
  its inner side first, so on the family its inner child comes first
  (`nodes/registry.h`); `EXPLAIN` still prints the outer side first.
- **Memory.** A node that builds a table asks for an operator share
  (see "Memory and temporary files").

## Reading the tables

**Heap.** `TessHeapScan` reads Greengage's heap as PostgreSQL's: the
pages and tuples have the same layout. Greengage's paths count one
segment's rows, so the scan's costs divide a distributed table's pages
and tuples by its segments (`tess_rel_segments` in `compat.h`); a
replicated table's are whole.

**Append-optimized.** A batch parent over the core's scan of such a
table gets a `TessPack`, as over any row path. Where the scan has no
clause of its own and returns plain columns, the pack does not run the
scan: it reads the table's blocks itself (`nodes/ao_reader.c`), through
the primitives the core uses for its own scans of both formats, and
gives batches of the columns the plan asks for, with a mask of the rows
the query may see: its **snapshot** says whose writes it sees. A batch
never spans two blocks of a column, so a value passed by reference
points into a block the reader keeps. The core's node stays in the plan,
with its partitions, its visibility and its **targets**, the expressions
a node returns for each row. Otherwise the pack copies the scan's rows,
as over any row path: as with a clause, a system column, or an
**InitPlan** on the scan, a subquery the executor runs once and the
scan's expressions read.

A pack gives batches only. A parent that reads rows, or a Motion, or the
core's join or `Append`, would read the core's scan instead. So
`TessFilter` offers a path without a clause over such a pack: it keeps
every row and computes the targets the pack does not. Where it computes
none of its own, a batch parent reads the pack directly through the
filter's `batch_input` callback. [docs/nodes.md](../../../docs/nodes.md)
gives the costs.

Refused:

- **Sources of their own**, a scan node for each format. Each would
  repeat the core's planning of the table, its partitions and its
  visibility, which the pack over the core's scan keeps for free.
- **Packing the rows of the core's scan every time.** It forms a tuple
  a row and deforms it again; the block reader skips both.

## The grouping in stages

Greengage plans a grouping in two stages when the groups are spread
over the segments: a partial stage on each segment, a Redistribute
Motion by the keys, and a final stage. The grouping planner takes the
core's two-stage paths before `add_path` changes the list and puts
`TessAgg` in place of each stage, the Motion as it was between them.
The partial values cross the Motion in the node's own format where the
aggregates have one, or in the core's, and the final `TessAgg` merges
them from its `TessPack`. Where the core groups in one stage, on the
segment that holds each group, `TessAgg` takes that stage.

A `DISTINCT` aggregate has Greengage's own stages: groupings that drop
the argument's duplicates within each group, on each segment and after
the Motion, then the aggregates without `DISTINCT`. `TessAgg` takes
each, alone or beside other aggregates, whose partial values those
stages carry. Where the core kept only its one-stage sorted grouping,
which won a tie by its order, the planner builds the stages in the
core's shape itself. A few groups after a selective filter make such
ties common, so the core's groupings drop, at the top level, an order
no part of the query reads before the node's paths go in.
[docs/nodes.md](../../../docs/nodes.md) gives the stages and their
gates; the spec lists what stays the core's.

`HAVING` over these stages is applied once, by the top stage, as the
core applies it. The stages collect the aggregates `HAVING` names with
those of the targets and carry their states up. One case stays the
core's: an ordinary aggregate that `HAVING` alone names, where every
aggregate of the targets is `DISTINCT`. Greengage looks for ordinary
aggregates in the targets alone when it chooses its stages
(`recognize_dqa_type`), so it builds the stages of `DISTINCT`
aggregates alone, and its top stage computes the aggregate of `HAVING`
over the rows left once the duplicates are dropped: `count(*)` of a
group of 80 000 rows with 400 values of the argument gives 400. Those
stages cannot carry such an aggregate, so Tessera takes none of them,
and the rows are the core's with Tessera on and off. Where the core
kept only its one-stage grouping, which counts right, the stages
Tessera builds carry it.

A `FILTER` of one `DISTINCT` aggregate alone is applied by the top
stage to the rows left once the duplicates are dropped, by the core and
by the node alike. Beside other aggregates the final stage would apply
it, which no combining stage does, so that grouping stays the core's.

Where the `DISTINCT` aggregates have different arguments, Greengage
first makes one row of each row for each argument, in its node
TupleSplit, the other arguments NULL. It tags each copy with the
number of its argument and `FILTER`, the column `AggExprId`, counted
from zero. A streaming grouping on each segment drops the duplicates of
the keys, the tag and the argument, a Redistribute Motion brings each
group together, and above it a grouping drops them again, then the
partial and the final stage compute the aggregates around a Gather
Motion. Tessera takes the groupings above the first Motion, where the
query has groups and every aggregate is `DISTINCT`, and where the core
kept these stages among its paths: its planner of them is not exported.
In the partial stage each aggregate reads only the rows of its tag, as
the core's executor does. The node adds to the aggregate's `FILTER` a
condition that the tag equals the aggregate's number less one. The
NULLs in the other arguments cannot stand for the tag: a NULL argument
of the tagged row is a value of its own. Without groups the core's stage
after the Motion keeps `DISTINCT`; beside ordinary aggregates the stages
differ; a `FILTER` goes into TupleSplit. These stay the core's.

TupleSplit and the streaming grouping below the first Motion stay the
core's. A `TessAgg` in place of the streaming grouping would pack every
row TupleSplit makes before it groups them, and the planner's costs put
that above the core's grouping, which the core costs by one key of its
four: on 100 000 rows in seven groups and two arguments the plan with
it cost 1282 against the core's 856, and the core kept its own. Left to
the core, it costs 840, and `TessAgg` takes the stages above.

Greengage's flat target lists ignore a relabeling (`add_to_flat_tlist`
in `tlist.c`), so a key and its relabeled copy, such as `t` and
`t::varchar`, are one column. A stage whose keys hold both stays the
core's.

Refused:

- **Shapes of Tessera's own**, such as one grouping over all the rows
  gathered. They would move more rows than the core's stages, and
  Tessera would have to place Motions, which it never does.
- **Only the final stage in Tessera.** The partial stage reads the
  table and does most of the work.
- **`HAVING` in a `TessFilter` above the stages.** It adds a node and a
  pass over the groups where the node's own condition costs nothing
  more.
- **A plan of Tessera's own for several `DISTINCT` arguments**, such as
  one table of each argument in one node. It would need Motions of its
  own.
- **TupleSplit in a node of Tessera's.** It makes rows of a row, and the
  Motion above it passes rows anyway.

## Joins

The join planner calls the core's own constructor of a hash join first.
It places the Motions that bring a key's rows together, may shield a
side with a `Material`, or declines the join. `TessHashJoin` takes the
sides it chose, with their Motions, and its distribution. Where its
outer side is `TessAppend` over a partitioned table that the key
prunes, the node prunes the partitions by the keys of its build. It
takes the place of the core's Partition Selector, a node Greengage
puts on the build side to tell the `Append` which partitions the keys
reach. The keys reach `TessAppend` through an ordinary executor
parameter of the key's type: Greengage sends every parameter a plan
names to the segments with its type, which PostgreSQL's special
parameters lack.

Greengage also plans a semi join as an inner join whose pairs a
`Unique` above dedupes by a row's id. The node takes it as an inner
join under the core's `Unique`. The id is computed below one side and
carried in that side's batches. Computed over the pairs, every pair
would get an id of its own, and the `Unique` would keep them all.

Greengage adds such expressions that read no column and still differ
by row: a row's id, and the ids of the group or the aggregate a stage
of a grouping is at. The expression compiler never takes them for
constants of a batch (`runtime/expr.c`).

At its end, with no rescan to come, the join squelches both sides, the
outer one too where it never read it, as Greengage's hash join does.
Lookups by index are off on the family.

Greengage plans `NOT IN` as a join type of its own,
`JOIN_LASJ_NOTIN`. The planner offers `TessHashJoin` for it through the
core's constructor, where the key is one column, and the node runs it
as an anti join with the rules of Greengage's executor on each segment:

1. An inner row with a NULL key: the segment returns no row. The node
   stops reading the inner side, squelches both sides and ends.
2. An outer row with a NULL key is dropped, unless the inner side has
   no row on this segment.

The node notes the NULL and whether an inner row came before a row
enters its table or a spill file, so a spill changes neither rule. It
notes them anew on each build and keeps them with a table a rescan
keeps. Greengage wraps the comparison of a key that may be NULL:
`(a = b) IS NOT FALSE`. The rules then hold only where each segment
sees the whole inner side, so for a wrapped clause the planner takes
only a distribution where the inner side is on every segment whole or
both sides are on one; otherwise the join stays the core's. A plain
clause means that Greengage found the key not nullable, and the rules
run on each segment, as the core's do. Where that finding is wrong, as
for an inner side filtered by `k IS NULL OR k > 0`, the rows are the
core's, wrong in the same way. `EXPLAIN` names the type as the core
does, `Left Anti Semi (Not-In)`. The join's other modes stay off for
it: the Bloom filter and the pruning of partitions serve joins that
drop an outer row without a pair, which an anti join keeps.

The core differs on a rescan. It never clears its mark of an inner
NULL, so a rebuilt table without NULLs still returns no row, and a
rescan that keeps the table skips the check. The node gives SQL's
answer on every scan; a `NOT IN` in a correlated subquery is where the
two differ.

Refused:

- **A plain anti join for keys that cannot be NULL.** The core applies
  the rules to every such join; where its finding is wrong, a plain
  anti join would return other rows than the core's.
- **The core's rescan.** It is a fault of the core, which a test of
  Tessera should not keep.

## Sorts and limits

Greengage sorts on each segment under a Gather Motion that merges the
sorted streams, and puts a preliminary limit on each segment below it.
`TessSort` takes the sort, and `TessLimit` the preliminary limit, so the
bound reaches the sort, which then keeps only that many rows where they
fit its memory. Over a projection that calls a **volatile** function,
one that may answer anew at each call such as `random()`, the limit
cannot stand, `TessLimit` goes below it: the projection then computes
the limit's rows alone. At its end, with no rescan to come, `TessLimit`
squelches its subtree, so the senders below stop.

## Set operations

`UNION`, `INTERSECT` and `EXCEPT` group the rows of their branches,
which a Redistribute Motion brings together. `TessAgg` takes that
grouping where the core plans one. PostgreSQL names a set operation's
columns by their place alone; Greengage's planner names them so too, or
as the columns of the node below (`runtime/planner.c` reads both).

The node's plan shows its first branch's targets in place of the
operation's columns. Some Motions look the columns up among the targets
below by expression: the one that merges the sorted rows of an `ORDER
BY`, and the one that sends the rows of `CREATE TABLE AS` or of a
materialized view to their segments. There the planner puts the node's
path under the core's `Append` of one child, whose targets are the
operation's own columns, and the Motion finds them in it. When the plan
is finished, Greengage removes an `Append` of one child once its
parents have taken their references, as it does for its own, so the
Motion stands over `TessAgg`.

A set operation whose column has another typmod than its first
branch's, such as `timestamp` over `timestamp(0)` and `timestamp(6)`,
stays the core's: a plan whose top is the node would describe its rows
by the first branch's typmod, and `CREATE TABLE AS` would make its
column so.

Refused: **the operation's columns in the node's targets, the first
branch's only in its scan tuple** (`custom_scan_tlist`). Setrefs
resolves the targets of a custom scan without a relation of its own
against that tuple, on every core, and fails on a column that is not
in it (`setrefs.c`).

## Ends, squelches and rescans

A node whose parent will read no more rows until a rescan frees its
table now, its files on disk too, and squelches its children:
`TessAgg`, `TessHashJoin` and `TessSort` give Greengage a squelch
callback. A rescan builds the table again from the children read
again. A sort that its parent may scan again keeps its rows, as
Greengage's sort does. Once a child has ended, the batch input of a
parent returns the end again without running the child, which may be
squelched by then (`runtime/input.c`).

## Memory and temporary files

A node that builds a table asks the core for an operator share of
`statement_mem` (`tess_path_ask_memory` in `nodes/memory_limit.h`). A
join or a set operation keeps its table while the operators under it
run, so it asks for a share beside theirs. While the node runs, its
share is its limit of memory, where on PostgreSQL the limit is
`hash_mem` or `work_mem`. The planner prices the table before the
shares are known, with the memory Greengage's planner sizes its own
hash join with: the work memory of all the segments
(`tess_planned_memory_limit` in the same header).

A temporary file of Tessera's spill opens in a workfile set of
Greengage's manager (`runtime/spill.c`), which counts it against the
query's limits of workfiles and removes it at any end of the query.

Refused: `hash_mem` or `work_mem` as the limit on the family. Greengage
sizes its own nodes by their shares. A node of Tessera that took
`work_mem` beside them would use memory `statement_mem` does not count,
and a plan of many such nodes would go past the query's memory.

## EXPLAIN

`EXPLAIN ANALYZE` shows, for a node on the segments, the rows of the
busiest segment, as for any node of Greengage. Tessera's own counters
of a node read zero on the segments: `ExplainCustomScan` runs on the
coordinator, whose copy of the node did not run. The counters of nodes
on the coordinator are right.

## Parquet files on the segments

The module `tessera_parquet` reads Parquet files through its foreign
data wrapper and writes them by `COPY ... (FORMAT parquet)`; the
capabilities `parquet-fdw` and `parquet-copy` describe both. On a
cluster the files can also live where the rows do, each segment reading
and writing its own. Greengage has a convention for that, which the
module keeps as it is: the core's `COPY ... ON SEGMENT`, and its
`file_fdw` for a table whose option `mpp_execute` is `all segments`,
name a segment's file by the tokens `<SEGID>` and `<SEG_DATA_DIR>`. One
path then serves the core's copy, `file_fdw`, the module's copy and its
wrapper. The spec gives the rules of a path.

**Where a table is read.** The core strips `mpp_execute` before a
wrapper's validator sees it, keeps the placement with the table, and
gives the wrapper's path its **locus**, the spread of its rows over the
segments, by it. The wrapper reads the placement from the table, as
`file_fdw` does. With `coordinator`, the default, it does what it does
on PostgreSQL. With `all segments` the path has the locus of every
segment, and the source's path, a copy of the wrapper's, keeps it.
`any` is refused: its locus lets every segment read the whole table, so
a join would read each file's rows once a segment. The rows of such a
scan are built in a slot of heap tuples, as `file_fdw`'s are, so the
core refuses to give them a system column such as `gp_segment_id` with
Tessera off, as it refuses it for `file_fdw`.

**The tokens of a path.** On a table of every segment each item of
`files` names one file of each segment. A segment replaces `<SEGID>` by
its number, then puts its data directory in place of a leading
`<SEG_DATA_DIR>`, so that the directory's characters stay as they are.
It expands no pattern: an item is a fixed text around the segment's
number, so two segments' paths of it differ.

```
item        /data/t_<SEGID>.parquet    <SEG_DATA_DIR>/t_<SEGID>.parquet
segment 1   /data/t_1.parquet          <its data directory>/t_1.parquet
segment 11  /data/t_11.parquet         <its data directory>/t_11.parquet
```

**Planning without the files.** The coordinator opens no file of such
a table: it knows neither the segments' data directories nor their
files. Its rows are those `ANALYZE` stored, which hands the sampling to
the core's `gp_acquire_sample_rows_func`, so that each segment samples
its own files; before the first `ANALYZE` they are the core's guess of
a table it cannot see. The paths take a segment's share of the rows
and costs, as the core's scans of its tables do. Each segment's scan
finds its files when it begins.

A scan begins only where its table is read: a table of every segment
on a segment, a table of the coordinator on the coordinator. The core
can place a scan elsewhere, as its plan of a copy on every segment
runs the whole query there; such a scan raises an error rather than
read the coordinator's files on every segment, or on none. A segment
past the server's `num_segments` reads no file. A backend in utility
mode reads the files of its own number, `-1` on the coordinator, as
the core's `COPY` there names its file.

**`COPY` on every segment.** With the option `on_segment` the module's
hook of utility statements checks the rights and the path on the
coordinator, then plans the query as the core plans its own `COPY ...
ON SEGMENT`: it marks the query as a copy's, so the planner runs the
top slice on every segment, with no Motion to the coordinator. On top
of the finished plan it puts the module's node `TessParquetWrite`. On
each segment the node replaces the tokens, writes its input's rows
through the writer of the serial copy into a temporary file, and
renames it over the target when its input ends. Each segment's file
holds the rows the core's would: the core's planner places every row.

```
coordinator                      each segment
-----------                      ------------
COPY ... (FORMAT parquet,        TessParquetWrite      top slice
          on_segment)              └ the core's plan,
  check rights, <SEGID>              its Motions as they are
  plan as the core's copy
  put the node on top     ───►   write t_<n>.parquet.tmp,
  sum the counts          ◄───   rename, count the rows
```

The coordinator sums the counts the segments' replies name. A segment
runs the plan in a portal whose tag is `MPPEXEC SELECT`, and its reply
names a count only when the tag is `SELECT`: the core's own copy gets
its counts by another run of the portal, which also puts the core's
receiver of a copy in place. So the node, once it has written its file,
sets the tag of the segment's active portal to `SELECT`. It does so
only in a segment's process, and only to the portal that runs its own
plan: a function that copies on a segment runs its plan in no portal of
its own.

A query that changes rows, or whose `WITH` query does, is refused: the
core gathers the rows of a change to the coordinator, which would write
one file numbered `-1`. The rights to write files are PostgreSQL's
rule, which a member of the role `pg_write_server_files` without its
privileges does not pass, where Greengage's own `COPY` lets any member
write. Each file is replaced whole, but the set is not: a segment that
fails after another renamed its file leaves a new file beside an old
one. [docs/greengage.md](../../../docs/greengage.md) shows the switch
to a new set at once, through a new directory.

Refused:

- **Splitting one shared list of files among the segments.** Each
  segment would expand the patterns alone, so a file added meanwhile
  could be read twice or never. It needs one list made on the
  coordinator and shipped with the plan.
- **Patterns on the segments, kept apart by a rule around
  `<SEGID>`**, such as neither a pattern nor a digit right after it.
  Such a rule is easy to get wrong: through `\`, `t_<SEGID>\1*` would
  let segments 1 and 11 both match `t_111`.
- **Tokens of the module's own**, which would split one path into two
  dialects; and **a missing file read as a segment of no rows**, which
  would show a lost disk as fewer rows.
- **Asking the segments for their files' footers at every planning**:
  exact rows at the cost of a dispatch in every plan.
- **The node under the top `Gather Motion`, its counts sent up through
  it.** It would change the Motion's target list, which the rule "No
  Motion of Tessera's own" forbids, and write differently from the core
  where the core gathers the rows to one segment.
- **The core's receiver of a copy beside the node**, to get the counts
  by the core's run of the portal: it opens and empties the target on
  each segment before the node writes. **A plan marked as holding a
  modifying `WITH` query**, which gets that run too, makes a
  transaction that only reads refuse the copy.
- **Renaming the set once every segment wrote**, by a second dispatch:
  it needs names without the process's number and cleanup across
  processes.

## How the code is checked

- `test/greengage` holds the suites. They run on a cluster through
  `make installcheck`. The suites of the nodes compare each query's
  rows with Tessera on and off, by order where the query has one, and
  print the plan with Tessera's nodes named. The suites of the
  settings, of GPORCA and of the workfiles check the values, the errors
  and the files themselves. Autovacuum is off while they run, so that
  the statistics and the plans stay fixed.
- CI runs in the image of Greengage's own CI for the commit of 7.x
  that `.github/greengage.env` names, whose core has assertions. It
  builds the modules there, starts a demo cluster of three segments
  with Tessera preloaded, and runs the suites with release and with
  debug kernels. Another job builds Greengage with AddressSanitizer,
  at the commit the same file names for it, and runs the suites
  there.
- The Rust tests and Miri run with the feature `network-varlena` too.
- The rules of the part's build, that no code names Greengage and
  that Tessera builds no Motion of its own, are its contract,
  [contract.md](contract.md); `.github/scripts/check-greengage.sh`
  checks both in CI.

## What we decided not to do

- **GPORCA's plans.** Not built, as above.
- **Batches through a Motion.** A Motion of the core passes rows. A
  Motion of batches would be a change of the core's interconnect, the
  layer that carries rows between slices, which Tessera does not own.
- **Parallel workers.** Greengage has none; the parallelism is the
  segments'.
- **Index paths.** The heap scan's modes by index and by bitmap are
  built on PostgreSQL 18's interfaces, and the join's lookups by index
  do not check where the index's rows are.
- **Expected files of a second core in PostgreSQL's suites.** A
  cluster's plans name segments and Motions, and the suites of the
  family need a running cluster: they are a directory of their own.
- **A `FILTER` of a `DISTINCT` aggregate beside others or over
  TupleSplit.** A rare form; its general case needs the filter's result
  carried through the stage that drops duplicates.
- **A set operation in a correlated subquery.** It runs again for each
  outer row, where batches gain little, and its plan must keep the
  parameters and the `Material` above a Motion.
- **`TessLimit` over `INTERSECT` or `EXCEPT`**, whose rows carry their
  side's flag past the operation's columns: the set operation below is
  Tessera's already, and only the limit stays the core's.

## Files

- `host.mk`: the core told by what pg_config answers.
- `include/tessera/compat.h`: the two numbers of a core and the
  shims.
- `include/compat/pg13`, `include/compat/pg14`, `include/compat/pg15`,
  `include/compat/pg16`, `include/compat/pg17`, `include/compat/pg18`:
  headers later releases added.
- `include/compat/pg14/gen_fmgroids.py`: the names of built-in
  functions for PostgreSQL 12.
- `rust.mk`: the kernels for the network order.
- `kernels/int.c`: the check of the headers' order at load.
- `bridge/bridge.c`: the switch and its default.
- `nodes/module.c`: the refusal of GPORCA.
- `nodes/mpp_stubs.c`: the gather nodes' entry points.
- `nodes/registry.h`: the flags of the children and their order.
- `nodes/memory_limit.h`: the operator share.
- `nodes/ao_reader.c`, `nodes/ao_reader.h`: the reader of
  append-optimized blocks.
- `nodes/pack.c`, `nodes/scan_planner.c`: the pack over such a scan
  and the filter without a clause.
- `nodes/agg_planner.c`: the grouping's stages.
- `nodes/join_planner.c`, `nodes/hashjoin.c`,
  `nodes/hashjoin_begin.c`, `nodes/hashjoin_spill.c`: the joins and
  the rules of NOT IN.
- `nodes/limit_planner.c`, `nodes/limit.c`, `nodes/sort.c`: sorts and
  limits.
- `runtime/planner.c`: a set operation's columns.
- `runtime/input.c`: the end kept until a rescan.
- `runtime/expr.c`: the family's expressions that differ by row.
- `runtime/spill.c`: the workfiles.
- `runtime/resowner.c`: resource owners before PostgreSQL 17.
- `crates/tessera-parquet/src/values.rs`: the headers of the reader's
  text values.
- `parquet/options.c`, `parquet/files.c`: the placement of a table,
  the rules of a path and its tokens.
- `parquet/fdw.c`, `parquet/scan.c`, `parquet/analyze.c`: the paths,
  the scan where its table is read, the sampling on the segments.
- `parquet/copy.c`, `parquet/write_node.c`: the copy on every segment
  and its node.

## Tests

- `test/greengage/sql/settings.sql`: the settings on the segments.
- `test/greengage/sql/orca.sql`: the refusal of GPORCA.
- `test/greengage/sql/scan.sql`, `test/greengage/sql/ao_reader.sql`:
  the scans.
- `test/greengage/sql/agg.sql`: the grouping's stages.
- `test/greengage/sql/join.sql`: the joins.
- `test/greengage/sql/sort_limit.sql`: sorts and limits.
- `test/greengage/sql/setop.sql`: set operations.
- `test/greengage/sql/rescan.sql`: nodes read again.
- `test/greengage/sql/memory.sql`: the workfiles.
- `test/greengage/sql/regexp.sql`: the kernels on the segments.
- `test/greengage/input/parquet.source`: Parquet files on the
  coordinator and on every segment.
- `test/greengage/sql/include/helpers.sql`: the comparisons on and off.
- `.github/scripts/test-check-greengage.sh`: the cases of the check of
  the contract.
