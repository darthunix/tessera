# Proposal

## Why

Greengage 7 plans a query with GPORCA, its own optimizer, while the
setting `optimizer` is on, as it is by default. GPORCA calls none of
the PostgreSQL planner's hooks of paths, through which Tessera adds its
nodes, so today a query with both `optimizer` and `tessera.enable` on
fails with "tessera.enable conflicts with optimizer", and a session
must give up GPORCA's plans to run in batches. With the PostgreSQL
planner Tessera makes TPC-H's queries 2.1 to 2.7 times faster by the
geometric mean and ClickBench's 1.6 to 3.1 times
(`docs/greengage.md`), but a cluster that keeps GPORCA, its default,
gets none of it. GPORCA's plans as a base are not measured.

GPORCA gives an extension no way into its plan before the plan is
finished: its plan in DXL, its own language, becomes the core's plan in
one closed translation. The finished plan reaches the planner hook that
Tessera already holds, and it carries all GPORCA decided: its slices,
its Motions, its stages of aggregation and its estimates. The
maintainer chose on 2026-12-14 to translate the core's nodes of that
plan into Tessera's.

## What Changes

- **GPORCA's plans in batches.** With `optimizer` and `tessera.enable`
  on, the coordinator plans with GPORCA, then Tessera puts its nodes in
  place of the core's where it can take them: the scans of heap and
  append-optimized tables read in batches, their filters, the
  groupings, both stages of a grouping in stages among them, the sorts,
  the limits and the hash joins. GPORCA's Motions stay as they are, and
  a node Tessera cannot take stays the core's. The error "tessera.enable
  conflicts with optimizer" goes.
- **One builder of a node's plan.** Each of Tessera's planners builds
  its node's plan from a path today. The building moves to code that
  takes a description of the node, filled either from a path or from a
  node of a finished plan, so that both planners share it. The public
  C API gains the builder's entry that takes no path.
- **Measurements with GPORCA.** `cargo tpch` and `cargo clickbench`
  gain a way to plan with GPORCA on Greengage, so that its plans can be
  measured as the base.
- **Left out:** GPORCA's dynamic scans of partitions and their
  selectors, its `Sequence`, a Parquet foreign table under GPORCA, and
  a choice by cost between the core's node and Tessera's.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `greengage`: the switch beside GPORCA; GPORCA's plans with Tessera's
  nodes, the same rows, its Motions kept.

## Impact

- Capabilities: `greengage`.
- Code: `nodes/module.c` (the planner hook), a new walk of a finished
  plan in `nodes/`, the planners of `nodes/` (scan, pack, filter,
  grouping, join, sort, limit), `runtime/planner.c`.
- Public C API: `include/tessera/planner.h` gains the builder's entry
  without a path; `docs/writing-a-node.md` and `docs/runtime.md` say
  so. The existing entries keep their behavior.
- Tools: `tools/tessera-tpch`, `tools/tessera-clickbench`.
- Suites: `test/greengage` (`orca.sql` and new suites with GPORCA).
- Docs: `docs/greengage.md`.
- The roadmap's entry `greengage-gporca`.
