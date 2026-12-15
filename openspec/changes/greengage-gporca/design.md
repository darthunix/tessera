# Design

## Context

See proposal.md for why. The facts the design rests on, read in
Greengage 7's sources and Tessera's, and checked by Codex and Fable on
2026-12-14:

- **No way into GPORCA before its plan is finished.** GPORCA reads the
  query as DXL, its own language, optimizes it, and turns the DXL plan
  into the core's plan in one call whose switch of operators is closed:
  an operator it does not know raises an error
  (`gpopt/translate/CTranslatorDXLToPlStmt.cpp`). Its one hook,
  `plan_hint_hook`, passes hints in before the optimization
  (`gpopt/utils/COptTasks.cpp`). The DXL of a plan can be printed, by a
  second optimization, but nothing takes a changed one back.
- **The finished plan reaches Tessera.** `planner_hook` wraps the whole
  planning, GPORCA's too (`optimizer/plan/planner.c`); `tessera_nodes`
  holds it today to refuse GPORCA (`nodes/module.c`). GPORCA's plan
  comes back marked `planGen = PLANGEN_OPTIMIZER`, with its slices,
  Motions, ids of nodes and parameters, estimates of rows a segment,
  and the stages of its groupings in each aggregate's split.
- **Its references are final.** GPORCA never runs
  `set_plan_references` (`optimizer/plan/orca.c`, `setrefs.c`): a
  scan's columns name the range table, and a node above names its
  child's columns by position, `OUTER_VAR` and `INNER_VAR`. A plain
  column keeps its table's column beside, in `varnoold` and
  `varoattno`.
- **What GPORCA leaves for the executor.** It sets each node's
  `extParam` and `allParam` itself, as `finalize_plan` would
  (`CTranslatorDXLToPlStmt.cpp`); a node whose `allParam` is empty is
  never told that a parameter changed, and keeps a result it built
  before. Its aggregates carry no transition type, which the executor
  looks up, and `count(*)` comes without its star
  (`CTranslatorDXLToScalar.cpp`). A final stage's aggregate takes the
  partial stage's column as its argument. A hash join by `IS NOT
  DISTINCT FROM` keeps an equality in `hashclauses` and the condition
  itself in `hashqualclauses`.
- **A custom scan's columns in EXPLAIN.** The core prints a custom
  scan's `INDEX_VAR` through its `custom_scan_tlist`, and has no child
  to print an `OUTER_VAR` by when the scan's children are
  `custom_plans` (`utils/adt/ruleutils.c`).
- **Tessera's planners build from paths.** Each planner checks what it
  can take, builds a path whose cost competes with the core's, and its
  callback of the plan turns the path into a `CustomScan` through the
  runtime's `tess_plan_create`, which takes the `CustomPath` for the
  node's kind, its flags and its children's kinds
  (`runtime/planner.c`, `include/tessera/planner.h`).

What GPORCA does with a partitioned table, read in the same sources
and checked by Codex and Fable:

- **One level, one column.** GPORCA plans a table partitioned on one
  level by range or list of one plain column. A table of several
  levels, or partitioned by composite keys, expressions or hash, sends
  the query back to the PostgreSQL planner
  (`gpopt/translate/CTranslatorRelcacheToDXL.cpp`), where `TessAppend`
  reads it.
- **A dynamic scan.** A `Dynamic Seq Scan` carries the table's
  partitions, `partOids`, the ones GPORCA chose when it planned,
  `selected_parts`, and the parameters of the selectors that prune it,
  `join_prune_paramids`. At its first read it intersects its choice
  with the selectors' by `ExecFindMatchingSubPlans`, then opens each
  partition in turn as a plain scan
  (`executor/nodeDynamicSeqscan.c`). The dynamic index, index-only,
  bitmap and foreign scans do the same. A table with foreign
  partitions gets an `Append` over two dynamic scans, one of the local
  partitions and one of the foreign, which share the list and the
  selector, each with its own `selected_parts`
  (`gpopt/xforms/CXformExpandDynamicGetWithForeignPartitions.cpp`).
- **No pruning at the start of execution.** Before GPORCA plans,
  `optimize_query` folds the bound parameters and the stable functions,
  such as `now()`, into constants (`optimizer/plan/orca.c`), so what
  they exclude is in `selected_parts`. A generic plan's unbound
  parameter prunes nothing, in the core's scan either.
- **Selectors in hash joins only.** GPORCA puts a `Partition Selector`
  on the inner side of an inner, a semi and a right outer hash join
  (`CPhysicalHashJoin::PppsRequiredForJoins`), and never across a
  Motion (`CPhysicalMotion::PppsRequired`): the selector and its scan
  run in one process. The selector chooses the partitions row by row
  with the core's pruning steps, which compare by the key's operators
  and collation and know the default partition, and publishes its
  choice in a parameter when its input ends
  (`executor/nodePartitionSelector.c`). A scan that reads before then
  warns and reads every partition it planned: more rows, never fewer.
- **Neither is read again as it should be.** The selector's rescan does
  nothing, so it neither reads its input again nor forgets what it
  chose, and a dynamic scan applies the selectors' choice once and
  keeps it over its rescans (`did_pruning`).
- **The partitions scanned.** Each dynamic scan counts the partitions
  it opens in its instrumentation, `numPartScanned`, which the
  segments send to the coordinator for every node; the coordinator
  prints "Partitions scanned" only for the core's dynamic scans
  (`commands/explain_gp.c`).

## Goals / Non-Goals

**Goals:**

- GPORCA's plans with Tessera's nodes, with no change of Greengage's
  core, its Motions as GPORCA made them.
- One builder of each node's plan for both planners: no second copy of
  what a node's plan holds or of the checks of what Tessera takes.
- GPORCA's plans measured as the base, before and after.

**Non-Goals:**

- A choice by cost between the core's node and Tessera's under GPORCA:
  it needs an operator of Tessera inside GPORCA.
- `Sequence` and `Shared Scan`; a Parquet foreign table under GPORCA;
  groupings in three stages and of `DISTINCT` aggregates; set
  operations. Each can follow once the census of plans (below) shows
  how often it stands in the way.
- The dynamic index, index-only, bitmap and foreign scans read in
  batches: Tessera reads by an index in batches only on PostgreSQL 18
  and later, and Greengage 7 is PostgreSQL 12.
- Partitioning GPORCA does not plan, and pruning GPORCA does not do,
  such as by a generic plan's unbound parameter.

## Decisions

### Rewrite GPORCA's finished plan

- **Was:** with `optimizer` and `tessera.enable` on, the planner hook
  of `tessera_nodes` raises "tessera.enable conflicts with optimizer".
- **Will be:** the hook calls the planner, and when the plan it gets is
  GPORCA's and `tessera.enable` is on, it walks the plan and each of
  its subplans and puts Tessera's nodes in place of the core's. A plan
  of the PostgreSQL planner, a query GPORCA handed back among them,
  already holds Tessera's nodes from its paths and is left as it is.
  As Tessera's paths do, it takes a statement that only reads: no rows
  locked, no cursor that scrolls back.

The maintainer chose this way on 2026-12-14: the core's nodes of a
finished plan translated into Tessera's.

Refused:

- **A hook in GPORCA's translation of DXL**, a patch of Greengage's
  C++: the DXL plan holds nothing the finished plan lacks, and the hook
  would tie Tessera to GPORCA's internals.
- **An operator of Tessera inside GPORCA**, the one way to let GPORCA
  choose Tessera's nodes by their cost: work inside the optimizer, not
  a small patch.
- **The PostgreSQL planner for the queries Tessera would take**: it
  gives GPORCA's plans away, as `optimizer = off` does today.

### One builder for both planners

- **Was:** each planner's callback of the plan reads its path: the
  path's own data, its clauses as the PostgreSQL planner's
  `RestrictInfo`, its relation's target, its keys as path keys, and
  passes the path to `tess_plan_create`.
- **Will be:** each kind of node, `TessHeapScan` among them, has a
  description of its plan: its children and their kinds, its targets and
  conditions, its keys with their operators and collations, its
  aggregates and their stage, its flags. The callback of the path fills
  it from the path; the rewrite fills it from the core's node it
  replaces (an `Agg`'s columns, operators and split, a `Sort`'s columns
  and operators, a `Hash Join`'s hash clauses and conditions). One
  builder turns a description into the `CustomScan`, and the checks of
  what Tessera takes read the description, so both sides share them.
  What only one planner knows stays in its own side and reaches the
  builder as a field of the description: the condition of a grouping,
  from the query on one side and from the `Agg` on the other; the
  relations and the target of a join's side; a decision the path made
  from its own data, such as a join's pruning or a fold of an
  aggregate's argument. In the runtime, `tess_plan_create` keeps its
  signature and behavior, and calls a new entry of the public C API that
  takes the node's kind, its flags and its children's kinds in place of
  a path; `tess_plan_child` gains the same twin.

The maintainer asked on 2026-12-14 for no second copy of this code,
with a refactoring first if needed. The refactoring changes no plan:
every suite's expected file stays as it is.

Refused:

- **A path made up for each node of a finished plan**, to call the
  callbacks as they are: they read the PostgreSQL planner's relations,
  clauses and path keys, which a finished plan does not have.
- **A builder of its own for finished plans**: two copies of what each
  node's plan holds, which drift.
- **A callback of the node registry for finished plans**, which would
  let a module outside `tessera_nodes` take a core's node: no module
  needs it yet; Parquet's scan under GPORCA would be the first.

### A child's columns by position

A description names each column it reads from a child by its position
in the child's targets, as a finished plan does: the rewrite takes the
position from the `OUTER_VAR` or `INNER_VAR` of the core's node, and
the callback of the path finds it as it does today, by the
expression's place in the child plan's targets. A value computed below
is then read from the child, never computed again above it: a constant
under the side of an outer join that may be NULL, or in the first
branch of an `Append`, is NULL where the child returns NULL.

The rewrite also resolves each column into its table's column, down to
the scans, for one use only: the node's `custom_scan_tlist`, through
which the core's EXPLAIN prints an `INDEX_VAR`. Once a node is built, a
pass of Tessera's own writes its targets, conditions and expressions as
`INDEX_VAR` over that list: the work the core's
`set_customscan_references` does for the PostgreSQL planner, which the
core keeps to itself.

The rewrite completes GPORCA's aggregates as the PostgreSQL planner's
are: `count(*)` comes with no argument and without its star, which the
node's checks read; GPORCA sets the transition type itself. On
PostgreSQL 12 `equal()` compares a column's origin too, which GPORCA
sets to the table's column in a reference to a child's: the rewrite
makes the origin the reference, so that two references to one column
are equal. GPORCA fills no `relkind` in its range table either: the
rewrite reads a relation's kind from the catalog. In a grouping
in two stages it pairs each final aggregate with the partial one whose
column it reads, so that the builder sees one aggregate of the query's
arguments in both stages, as the callback of the path gives it. The
builder knows an aggregate of the final stage by that expression,
resolved to the tables' columns, where two partial values can look
alike: through an `Append`'s first branch alone, or as a constant under
the side of an outer join that may be NULL. A grouping whose partial
values look alike stays the core's; the alternative, an aggregate known
by its column's position, would print the partial column in place of
the query's argument in EXPLAIN.

A node put in place of a core's takes that node's costs, rows and
width, and its `extParam` and `allParam`, joined with those of the
nodes it takes in with it, such as a `Hash` under a `Hash Join`; it
gets an id past the plan's largest.

```
GPORCA's plan                         after the rewrite
-------------                         -----------------
Gather Motion                         Gather Motion
  Agg (final)                           TessAgg (final)
    Redistribute Motion                   TessPack
      Agg (partial)                         Redistribute Motion
        Seq Scan  t  (qual)                   TessAgg (partial)
                                                TessFilter
                                                  TessPack
                                                    Seq Scan  t
```

### The columns of a node kept

A node put in place of a core's returns the same columns, in the same
order and of the same types, so that the core's nodes above it, a
Motion among them, keep their references by position and stay as
GPORCA made them. The contract's rule "No Motion of Tessera's own"
holds as it is written: the rewrite changes no Motion. The partial
value of a sum in the node's own format is a `bytea`, the type of the
core's serialized state of the same aggregate, so the column a Motion
carries keeps its type.

### The order and the forms kept

A node put in place of a core's gives rows in the order the core's
gave, where a node above may rely on it. A grouping over sorted input,
a `GroupAggregate` over a `Sort`, gives its groups in the order of the
`Sort`'s keys, and `TessAgg` gives them in none: the pair becomes a
`TessAgg` under a `TessSort` by the same keys, operators and
collations, those of them the grouping returns, up to the first it
does not, which are all the order a node above can see. Sorting the
groups costs less than sorting the rows: the core's `Sort` sorts every
partial row, the `TessSort` one row a group. Under a Motion that does
not merge its rows the order is lost anyway, and the `TessSort` is
left out.

GPORCA plans most groupings so, even one without `ORDER BY`: the
census found the form in the final stage of 6 of TPC-H's 22 queries,
and the suite `orca` shows it for a plain `GROUP BY` of a column other
than the key of distribution. Left to the core, it would keep both
stages of such a grouping the core's. The maintainer chose to take it,
against leaving it to the core.

Refused: a `TessSort` over every replaced `GroupAggregate` whatever
stands above, which sorts where no node can see the order.

A `Sort` under a `Merge Join`
stays the core's: the join marks and restores its inner side, which
`TessSort` does not. A `Hash Join` with a condition in
`hashqualclauses`, a key compared by `IS NOT DISTINCT FROM`, stays the
core's: `TessHashJoin` never matches NULL keys. `NOT IN` is taken only
over columns declared `NOT NULL`: over a column that may be NULL the
PostgreSQL planner's join asks where the inner side's rows are, which
a finished plan does not say.

### Rules in place of costs

GPORCA chose the plan's shape for the core's executor, and nothing
compares Tessera's cost with the core's in a finished plan. The rewrite
takes every node of the kinds and forms the spec names, by the checks
the PostgreSQL planner's side makes of the same description, and leaves
the comparisons of cost out. Where the measurement finds a form of
GPORCA's plans that runs slower in Tessera's node, that form gets a rule
of its own and stays the core's.

A grouping in two stages is Tessera's in both or in neither, its
partial values in the node's own format: the maintainer chose that the
stages be Tessera's from the first step, the fewer of the core's nodes
the better.

A core's node between two of Tessera's, such as a `Result` or a
`Material`, stays; the node above reads its rows through a `TessPack`.
A scan is read in batches only under a node of Tessera: alone it would
only add work.

### Partitioned tables: a dynamic scan of Tessera's

- **Was:** a `Dynamic Seq Scan` and everything below and above a
  `Partition Selector` stay the core's: a partitioned table is read row
  by row, and a hash join that prunes it is the core's `Hash Join`.
- **Will be:** under a node of Tessera, the `Dynamic Seq Scan` becomes
  a `TessDynamicScan`, a node of `nodes/` under `TESS_MPP`, and its
  conditions a `TessFilter` over it, as for a plain scan. The hash join
  over a selector becomes a `TessHashJoin`, and the selector stays the
  core's, read through a `TessPack`.

```
GPORCA's plan                         after the rewrite
-------------                         -----------------
Hash Join  (k = d.k)                  TessHashJoin  (k = d.k)
  Dynamic Seq Scan  f  (qual)           TessFilter
  Hash                                    TessDynamicScan  f
    Partition Selector  (f, d.k)        TessPack
      Seq Scan  d  (qual)                 Partition Selector  (f, d.k)
                                            Seq Scan  d  (qual)
```

The maintainer decided that the change takes partitioned tables in
full, not in part.

Refused:

- **Tessera's own choice of partitions in the join**, from the keys of
  the table it built, as `TessHashJoin` prunes a `TessAppend` under the
  PostgreSQL planner: it would repeat the selector's steps, every
  operator of a key's family, `AND` and `OR`, each type's comparison
  and collation, lists and the default partition, and a partition
  skipped wrongly loses rows without a sign. The join's pruning of
  today knows integer keys alone.
- **A `TessAppend` with a scan of each partition**, built when the plan
  is rewritten: the plan grows by nodes for each partition, goes to
  every segment, and every child starts; the core's dynamic scans exist
  to avoid it, for plans of a hundred megabytes and more.
- **The join alone Tessera's**, the scan the core's under a `TessPack`:
  the table is still read row by row. It is the first step of the work.
- **A change of GPORCA** to plan the partitioning it hands back:
  Greengage's optimizer, not Tessera's, and the PostgreSQL planner with
  `TessAppend` reads such a table already.

### The core chooses the partitions

`TessDynamicScan` reads the partitions the core's scan would read. It
keeps the plan's list of partitions as it is and, each time it starts
or is read again, takes GPORCA's `selected_parts`, intersects them with
the selectors' choice by the core's `ExecFindMatchingSubPlans`, and
opens what is left one at a time. The core's pruning code decides, so
every type of key, every collation, the default partition and NULL keys
are pruned as in the core. It chooses at every start, where the core's
scan keeps its first choice; the two agree, as no join of Tessera reads
a selector again.

Under GPORCA, `TessHashJoin` reads its inner side whole before its
outer one: the rewrite turns off its lookups and its own pruning. The
selector publishes its choice before the scan's first read, as under
the core's join.

Refused: a selector of Tessera's that reads the inner rows in batches.
It would still run the core's steps row by row; it can follow if the
measurement finds the selector slow.

### A join over a selector read again

`TessHashJoin` builds its table again on a rescan after the table
spilled, after a squelch let it go, or when a parameter of its inner
side changed, and reads its inner side again. The core's selector
gives no rows then: its rescan does nothing, and its input is at its
end. A join that may be read again, on a nested loop's inner side or
in a subplan read many times, stays the core's when a selector stands
anywhere in its inner side, under its Hash or deeper, under another
join; its rows are the core's.

Refused: a `TessPack` over the selector that rescans the selector's
input and forgets its choice when read again. It reaches into the
core's selector, and it misses a selector under another one, whose
input no one rescans: the join's table is then empty. Such joins are
rare in GPORCA's plans; their speed is not worth patching the core's
selector from outside.

### A partition read in batches

`TessDynamicScan` reads a heap partition by the page loop of
`TessHeapScan`, shared, and a partition append-optimized by row or by
column by the batches `TessPack` reads such a table by, shared
(`nodes/ao_reader.c`): they read the columns the node's targets name,
mapped to the partition's attributes. Its batch holds the root table's
columns by the root's numbers, so the `TessFilter` above and every node
above it see one layout. A partition whose columns differ, attached with
a dropped column or in another order, is read through the core's map of
attributes by name, as the core's scan reads it. It closes a partition,
and frees its batch, before it opens the next.

### The scans by an index and the foreign ones

The dynamic index, index-only, bitmap and foreign scans stay the
core's: each reads the selectors' choice itself, and Tessera has no
batch reader by an index on PostgreSQL 12. A `TessPack` reads them, so
the join and the grouping above are Tessera's. They keep the core's
rule of rescans.

The `Append` GPORCA puts over a table with foreign partitions becomes a
`TessAppend`, built from the finished plan as the other nodes are: its
branch of the local partitions a `TessDynamicScan`, its branch of the
foreign ones a `TessPack` over the core's dynamic foreign scan. Each
branch keeps its own `selected_parts` against the choice they share.
Other `Append`s, of set operations, stay the core's.

### The partitions in EXPLAIN

`TessDynamicScan` prints "Number of partitions to scan: N (out of M)"
itself, as the core prints it for its dynamic scans. It counts the
partitions it opens in its instrumentation's `numPartScanned`, which
the segments already send to the coordinator. The coordinator prints
"Partitions scanned" only for the core's dynamic scans. The node
prints it through hooks of `EXPLAIN ANALYZE` that Greengage is to give
an extension; CI's Greengage moves to a commit that holds them.

Refused: a `Dynamic Seq Scan` kept under the node, started but never
read, to carry the count: EXPLAIN would show a node that does not run.

### The contract's forecast

The forecast "GPORCA's plans" names no code of the nodes' execution.
The change touched it: the join's rescans and the sort's, fixes of
faults that `main` had too, and now a node read again.
The close corrects the forecast on that evidence: a rewrite of finished
plans also brings the nodes the core's plans need and that the
PostgreSQL planner never builds.

### A check that no Motion changes

`.github/scripts/check-greengage.sh` finds code that builds a Motion,
not code that changes one. It gains an item: the rewrite writes no
field of a Motion but its child.

### The setting

`tessera.enable` turns the rewrite on and off, as it turns Tessera's
paths. Refused: a setting of the rewrite alone; `optimizer = off`
already chooses the PostgreSQL planner's plans.

### Measurements with GPORCA

`cargo tpch` and `cargo clickbench` set `optimizer = off` on
Greengage. They gain an option to plan with GPORCA, so that the same
tools measure its plans as the base: GPORCA alone, and GPORCA with
Tessera.

## Measurement plan

- **The base, before any code of the rewrite.** On the demo cluster,
  with the tables append-optimized by column. A query with both
  settings on fails until the rewrite, so no run has GPORCA and
  Tessera together; the tools' option `--gporca` names the modes that
  plan with GPORCA:
  - a census of GPORCA's plans of TPC-H's 22 queries and ClickBench's
    43: the nodes of each kind, the forms Tessera takes, and the nodes
    that break a chain of batches (`Result`, `Dynamic Seq Scan`,
    `Sequence`, groupings in three stages);
  - times of GPORCA alone, of the PostgreSQL planner alone, and of the
    PostgreSQL planner with Tessera, as the run of 2026-12-10 took
    them: `cargo tpch run --attach 7400` in 11 pairs, the mode first
    alternating, Tessera on against off under the PostgreSQL planner,
    and with `--gporca off`, Tessera on under the PostgreSQL planner
    against GPORCA alone; `cargo clickbench run --attach 7400` in the
    modes on and off, and off with `--gporca off`, five tries a query,
    its hot time the least of the tries after the first.
- **After each step of the rewrite:** the same runs with
  `--gporca on,off`, Tessera on against off both under GPORCA, every
  answer the published one.
- **Threshold.** A step is kept when no query runs slower with Tessera
  than with GPORCA alone by more than 5 % beyond the spread of its
  pairs. A query past it gets a rule that leaves its form to the core,
  or the step stops for a profile. The geometric means are reported
  beside.
- **The refactoring** changes planning code only: every suite's
  expected file unchanged on PostgreSQL and on Greengage.
- **Partitioned tables.** `cargo tpch` and `cargo clickbench` gain
  tables partitioned by date, heap and append-optimized by column:
  `lineitem` by month of `l_shipdate` and `orders` by month of
  `o_orderdate`, `hits` by day of `EventDate`. TPC-H's queries with a
  condition on those dates show the choice when planned; queries of
  the tools' own join a small table of days to `lineitem` by
  `l_shipdate`, with a condition on the days that leaves none, one,
  several and all months, for the choice by a join. The type of the key
  is not measured: the core's selector compares the keys in both modes
  alike, and the suite checks each type. The base is GPORCA alone and
  Tessera as it stands before the dynamic scan; each step is measured
  against GPORCA alone, with the threshold above.
- Times, not counts: `pg_pmu` does not count on Greengage yet.

## Risks / Trade-offs

- [No cost decides] A form GPORCA chose for the core's executor may
  run slower in Tessera's node. → The threshold above, and a rule for
  each such form.
- [Forms Tessera never saw] GPORCA builds forms the PostgreSQL planner
  does not, such as a `Result` that filters rows by a hash. → Each
  kind takes only the forms its description knows; any other stays
  the core's.
- [References written by hand] A reference set wrong fails at run time
  or in EXPLAIN. → The suites print each plan with `EXPLAIN (VERBOSE)`
  and compare the rows with Tessera on and off.
- [The public C API grows] → The new entries follow the ABI's rule of
  struct sizes; `docs/writing-a-node.md` and `docs/runtime.md` describe
  them; `tess_plan_create` keeps its behavior.
- [A parameter's change missed] A node read again under a correlated
  subquery must learn of its parameters. → Its `extParam` and
  `allParam` are the replaced node's, and a suite reads such nodes
  again under GPORCA.
- [A Motion on each side of a join] Greengage starts a join's inner
  side first where both sides wait on Motions (`prefetch_inner`). →
  `TessHashJoin` always starts its inner side first.
- [A cached plan] A prepared statement keeps the plan the rewrite made,
  as it keeps a plan of Tessera's paths.
- [A partition skipped wrongly] Rows lost without an error. → The
  core's code chooses; the suite compares the rows with Tessera on and
  off over every type of key, the default partition, NULL keys, empty
  inner sides and two selectors.
- [A wrong map of columns] A partition read with another's layout
  returns another column. → The core's map by name; the suite attaches
  a partition with a dropped column and its columns in another order.
- [The core's rescans] A core's dynamic scan under a `TessPack` keeps
  its first choice over rescans, and a selector read again gives no
  rows. → `TessDynamicScan` chooses anew; a join over a selector that
  may be read again stays the core's; the core's other dynamic scans
  give the core's rows.
- [Greengage's hooks late] "Partitions scanned" waits for hooks of
  `EXPLAIN ANALYZE` in Greengage. → If they are not in when the change
  closes, the line becomes an entry of the roadmap and its scenario
  leaves the spec.
