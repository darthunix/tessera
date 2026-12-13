# Proposal

## Why

On Greengage 7 Tessera leaves to the core three kinds of plan it could
take:

- **`NOT IN`.** Greengage plans it as a hash join of its own type, a
  left anti semi join that knows NULLs, which Tessera does not take.
  In TPC-H's Q16 it is the one join of two that stays the core's, under
  a `TessPack`; on PostgreSQL both joins of Q16 are Tessera's.
- **`DISTINCT` aggregates in stages.** Where `HAVING` names a
  `DISTINCT` aggregate, or the aggregates hold `DISTINCT` over
  different arguments, which the core splits by its node TupleSplit,
  every grouping of the plan stays the core's, over Tessera's scan.
- **Set operations under a Motion that reads their columns.** A
  `UNION`, `INTERSECT` or `EXCEPT` under `ORDER BY`, in `CREATE TABLE
  AS` or in a refreshed materialized view stays the core's: the Motion
  above looks the operation's columns up by expression, and Tessera's
  plan shows the first branch's columns in their place.

The maintainer approved the plan on 2026-12-13, after a consultation
with Fable and Codex, and asked for the three in one change and one
pull request. It takes up the roadmap's entries `greengage-not-in`,
`greengage-two-stage-aggregates` and `greengage-setop-columns`.

## What Changes

- **`NOT IN` of one column.** `TessHashJoin` takes Greengage's hash
  join for `NOT IN` where its cost is lower, with the core's rules for
  NULLs: a segment whose inner side holds a NULL key returns no row,
  and an outer row with a NULL key is dropped unless the segment's
  inner side is empty. Where the key can be NULL, the node takes the
  join only where each segment sees the whole inner side. `EXPLAIN`
  names the type as the core does.
- **`HAVING` with one `DISTINCT` argument.** Greengage's stages become
  `TessAgg` also under `HAVING`: the stages carry the aggregates that
  only `HAVING` names, and the final stage applies it.
- **`DISTINCT` aggregates of different arguments, grouped.** Around the
  core's TupleSplit and Motions, each grouping of the core's stages
  becomes a `TessAgg`, where the aggregates are all `DISTINCT` and have
  no `FILTER`.
- **Set operations under `ORDER BY`, in `CREATE TABLE AS` and in a
  materialized view.** The `TessAgg` of a set operation gets the core's
  `Append` of one child above it, which shows the Motion the
  operation's own columns; Greengage removes it once the Motion has
  found them.
- **Left to the core:** `NOT IN` over several columns; `DISTINCT`
  aggregates of different arguments without groups or beside ordinary
  aggregates, whose stages differ, which go back to the roadmap; a
  `FILTER` of a `DISTINCT` aggregate, a set operation in a correlated
  subquery and `TessLimit` over `INTERSECT` or `EXCEPT`, which the
  maintainer decided against.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `greengage`: the requirement on aggregation splits into one on the
  grouping and one on `DISTINCT` aggregates, which takes the new forms;
  the requirements on joins and set operations take theirs; a new
  requirement promises `NOT IN`.

## Impact

- **Code:** `nodes/join_planner.c` and `nodes/hashjoin*.c` (the join
  type and its rules for NULLs), `nodes/agg_planner.c` (the stages of
  `DISTINCT` aggregates and the wrapper of a set operation). All of it
  under `TESS_MPP`: the builds for PostgreSQL compile none of it.
- **Suites:** `test/greengage/sql/join.sql`, `agg.sql`, `setop.sql`.
- **Headers, settings, formats:** none.
- **Contract:** the rules of `greengage` hold: Tessera builds no Motion
  and sets no locus; the wrapper is the core's `Append`, which moves no
  row. Its forecast gains this kind of change.
- **Documents:** `openspec/specs/greengage/spec.md` and `design.md`,
  `docs/greengage.md`, `docs/limitations.md`, `docs/nodes.md`, the
  roadmap.
