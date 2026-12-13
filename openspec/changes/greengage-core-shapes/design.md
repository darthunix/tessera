# Design

## Context

Greengage 7 is an MPP fork of PostgreSQL 12. Its planner cuts a plan
into slices, which the segments run, and moves rows between them by a
**Motion**. Tessera's planners take the core's paths and put their
nodes in place of the core's, keeping every Motion as the core placed
it (the contract of `greengage`, "No Motion of Tessera's own"). Three
kinds of path have no such place yet. The proposal says why they
matter; this design says how each gets one.

```
 NOT IN                  DISTINCT of two arguments    a set operation
                                                      under ORDER BY
 Hash Join (Not-In)      Agg final                    Gather Motion
   outer side              Gather Motion                (merge by its
   Broadcast Motion          Agg partial                 columns)
     inner side                Agg (dedup)              Sort
                                 Redistribute Motion      Agg (setop)
                                   Agg (streaming)          Append
                                     TupleSplit               ...
                                       Tessera's scan

 today: the core's       today: every Agg the core's  today: the Agg
 Hash Join over                                       the core's
 Tessera's scans

 will be: TessHashJoin   will be: each Agg a TessAgg; will be: TessAgg
 under the same Motions  TupleSplit and the Motions   under an Append
                         the core's                   of one child
```

## Goals / Non-Goals

**Goals:**

- The rows of each plan are the core's, on every segment and in every
  slice, with the Motions the core placed. The one exception is a
  `NOT IN` read again, where the core keeps a stale answer (below).
- Each piece is chosen by cost, as the node's other paths are: the core
  keeps a plan where its cost is lower.
- All the code is under `TESS_MPP`: the builds for PostgreSQL compile
  none of it, and their suites do not change.

**Non-Goals:**

- No new Motion, locus or slice: where the core's plan needs one that
  Tessera's node would change, the core keeps the plan.
- `NOT IN` over several columns: Greengage plans one over keys that can
  be NULL without a hash join, and one over keys that cannot as a hash
  join whose rules look at all its keys at once. Rare; one column first.
- `DISTINCT` aggregates of different arguments without groups or beside
  ordinary aggregates. The core builds other stages there: without
  groups the partial stage keeps `DISTINCT`, and beside ordinary
  aggregates their states pass through an extra stage. They go back to
  the roadmap at the close.
- A `FILTER` of a `DISTINCT` aggregate, a set operation in a correlated
  subquery and `TessLimit` over `INTERSECT` or `EXCEPT`: the maintainer
  decided against them on 2026-12-13.

## Decisions

### NOT IN: an anti join with the core's rules for NULLs

**Was:** the join planner refuses the join type `JOIN_LASJ_NOTIN`, and
the core's hash join computes it over Tessera's scans.

**Will be:** the planner offers `TessHashJoin` for it through the
core's constructor of a hash join, as for any other type, so the
Motions are the core's. It does so where the key is one column. The
node runs the join as an anti join and adds the rules of Greengage's
executor for this type, on each segment:

1. An inner row with a NULL key: the segment returns no row. The node
   stops reading the inner side, squelches both sides, so the senders
   below stop, and ends, as the core's join does.
2. An outer row with a NULL key is dropped, unless the inner side has
   no row on this segment.

The node notes the NULL and whether any inner row came before a row
enters its table or a spill file, so a spill changes neither rule. It
notes them anew on each build; where a rescan keeps the table, it keeps
them with it.

The core differs on a rescan. It never clears its mark of an inner
NULL, so a rebuilt table without NULLs still returns no row; and a
rescan that keeps the table skips the check, so it probes a table that
stopped at the NULL. The node gives SQL's answer on every scan. The
tests of a rescan compare its rows with that answer, computed without
`NOT IN`. A plan that rescans such a join, such as `NOT IN` inside a
correlated subquery, is the only place the two differ.

Greengage marks a `NOT IN` whose key may be NULL by wrapping the
comparison: `(a = b) IS NOT FALSE`. Such a clause is not a key by which
the core redistributes rows, so it usually sends the inner side to every
segment or brings both sides to one; but it can still redistribute a
side through a constant of the same equivalence class. Where the clause
is wrapped, the planner checks the distribution its constructor chose:
each segment must see the whole inner side, replicated or general, or
the outer side must be on one segment. Otherwise it offers no path, so
that Tessera never makes the core choose a plan whose rules would give
other rows than SQL asks for. Where the clause is plain, Greengage
found the keys not nullable, and the rules still run, in case its guess
is wrong, as the core's do.

`EXPLAIN` names the type as the core does for its join: `Left Anti Semi
(Not-In)`. The node's other modes stay off for this type. Lookups by
index are off on the family, and the Bloom filter and the pruning of
partitions serve only joins that drop an outer row without a pair,
which an anti join keeps.

Refused:

- **Taking only the keys that cannot be NULL, as a plain anti join.**
  The core's executor applies the rules to every such join. Where
  Greengage's guess that a key cannot be NULL is wrong, as with an
  operator that returns NULL for non-NULL arguments, a plain anti join
  would return other rows than the core's.
- **Copying the core's rescan.** It is an error of the core, which a
  test of Tessera should not keep.

### HAVING over one DISTINCT aggregate

**Was:** the grouping planner leaves to the core every query whose
`HAVING` names a `DISTINCT` aggregate, in three places: the entry of
the planner of `DISTINCT` aggregates, the stages it builds in the
core's shape where the core kept none, and the stages it takes from
the core's paths. The planner of these stages collects the aggregates
of the targets alone.

**Will be:** it collects those of `HAVING` too, as Greengage puts them
in its partial stage, and carries their states through every stage.
The final stage, the one that computes the aggregates after the
duplicates are dropped, applies `HAVING`, as the core's final stage
does. The stages below apply none. A second `DISTINCT` argument that
only `HAVING` names is TupleSplit's form, below.

An ordinary aggregate that `HAVING` alone names, where every aggregate
of the targets is `DISTINCT`, stays the core's. Greengage looks for
ordinary aggregates in the targets alone when it chooses the stages
(`recognize_dqa_type`), so it builds the stages of `DISTINCT` aggregates
alone, and its top stage computes the aggregate of `HAVING` over the
rows left once the duplicates are dropped: `count(*)` of a group of 80
000 rows with 400 values of the argument gives 400. This is a fault of
the core, found while the tests of this change were written; with
`gp_enable_agg_distinct` off the core answers right. The stages below
cannot carry such an aggregate, so the planner takes none of them, and
the rows stay the core's, with Tessera on and off. Where the core kept
only its one-stage grouping, which computes the aggregate right, Tessera
builds the stages of one `DISTINCT` aggregate beside others, which carry
it.

Refused: **applying `HAVING` in a `TessFilter` above.** It adds a node
and a pass over the groups where the node's own qual costs nothing
more.

### DISTINCT aggregates of different arguments: around TupleSplit

**Was:** where the aggregates hold `DISTINCT` over more than one
argument, the core's stages go through its node TupleSplit, which no
planner of Tessera knows, and every grouping stays the core's.

**Will be:** TupleSplit, the two Motions and the streaming grouping
between TupleSplit and the first Motion stay the core's. The planner
puts `TessAgg` in place of each grouping above the first Motion, as it
does for one `DISTINCT` aggregate:

- **The grouping that drops duplicates** of the keys, the tag and the
  argument after the Motion. Below it the core's streaming grouping
  drops them on each segment while `gp_enable_agg_distinct_pruning` is
  on, its default.
- **The partial and the final stage**, with a Gather Motion between
  them, of the core.

TupleSplit copies each row once for each distinct pair of an argument
and a `FILTER`, and tags each copy with the pair's number, the column
`AggExprId`. In the partial stage each aggregate counts only the rows
of its number, as the core's executor does. The node does it through
the machinery of `FILTER`: a condition that the row's tag is the
aggregate's number. The tag counts from zero and the aggregate's
number from one, so the condition subtracts one. The NULLs TupleSplit
leaves in the other arguments cannot replace it: a NULL argument of the
tagged row is a value of its own.

The planner takes these stages where:

- the query has groups;
- every aggregate is `DISTINCT`, with the aggregates `HAVING` names;
- TupleSplit holds no `FILTER`. Greengage moves a `FILTER` into
  TupleSplit and clears it from the aggregates, so the planner reads it
  there;
- the core kept the stages among its paths. Tessera cannot build them
  itself: the core's planner of these stages is not exported. Where a
  one-stage grouping of the core wins, the query stays the core's.

The streaming grouping stays the core's, which departs from the design
the maintainer approved, where `TessAgg` took it too. That way was built
and weighed: it reads TupleSplit's rows, a node of the core's, which the
node packs into batches before it groups them, and the planner's costs
put packing and grouping every row TupleSplit makes above the core's
streaming grouping, which the core costs by one key of its four. On 100
000 rows in seven groups and two arguments the whole plan with it cost
1282 against the core's 856, so the core kept its own; with the
streaming grouping left to the core it costs 840, and `TessAgg` takes
the stages above. Since the first never wins by these costs, the planner
does not build it.

Refused:

- **`TessAgg` in place of the streaming grouping below the Motion**, for
  the costs above.
- **A plan of Tessera's own for several `DISTINCT` arguments**, such as
  one table of each argument in one node. It would need Motions of
  Tessera's own, which the contract forbids.
- **Taking TupleSplit in a node of Tessera's.** It is a projection of a
  row into several; the Motion above it needs rows anyway.

### The columns of a set operation: the core's Append of one child

**Was:** where the plan above a set operation looks its columns up by
expression, the set operation stays the core's. This is the Motion that
merges the sorted rows of an `ORDER BY`, and the Motion that sends the
rows of `CREATE TABLE AS` or of a materialized view to their segments.
The node's plan names the first branch's columns in their place, and
the Motion would not find them.

**Will be:** above the `TessAgg` of a set operation, the planner puts
the core's `Append` path of one child, whose targets are the
operation's own columns. The Motion above finds them there. When the
plan is finished, Greengage removes an `Append` of one child after its
parents have taken their references, as it does for its own; the
parallel awareness of the two must match. The planner does it only on
Greengage and only where `setop_columns_searched` holds today; on
PostgreSQL the node already takes these plans.

Refused: **keeping the operation's columns in the node's targets and
the first branch's only in its scan tuple** (`custom_scan_tlist`).
Setrefs resolves the targets of a custom scan without a relation of its
own against that tuple, on every core, and fails on a column that is
not in it (`setrefs.c`). A probe of both ways, planned at first, is not
needed.

Only the operations that group take this path: `UNION` without `ALL`,
`INTERSECT` and `EXCEPT`. Where the core places no Motion, such as a
randomly distributed table that keeps the rows where they are, the
wrapper does no harm and is removed the same way.

The tests compare rows in order for `ORDER BY`; check each row's
segment for a table distributed by a column; compare the rows as a
whole for one distributed randomly; and compare a materialized view's
rows after its inputs change and it is refreshed, since `EXPLAIN`
cannot show the plan of a refresh.

### Measurement

The builds for PostgreSQL compile none of the new code, so no hot path
of theirs changes: the object code of their nodes is compared before
and after. On Greengage the plans of TPC-H's 22 queries are taken
before and after with `cargo tpch`: only queries with these forms may
change, and Q16 shows both joins as `TessHashJoin`. Q16's time is taken
too; it is not a goal of the change.

## Risks / Trade-offs

- [The rules of `NOT IN` differ from the core's in a corner] → the
  tests run each rule with the inner side spilled, empty on some
  segments, a NULL arriving after a spill and in a batch of NULLs
  alone, and with the outer side never read, against the core's rows.
- [The tag of TupleSplit is read wrong, and an aggregate counts the
  rows of another] → the tests hold two aggregates of one argument, an
  argument that is also a key, and NULL arguments.
- [The grouping after the Motion spills where the core's would not]
  → the rows are the same; the node's cost counts the spill, and the
  core keeps the plan where it is cheaper.
- [The wrapper of a set operation stays in a plan] → the tests read
  each plan; `EXPLAIN` would show an `Append` of one child.
- [The contract's forecast names no change of this kind] → the pull
  request says under "Architecture" which parts it touched, and the
  forecast gains the kind.
