# greengage: the architecture contract

On Greengage 7, Tessera's nodes run inside the **slices** of a plan,
the pieces that the coordinator cuts the plan into and that each
segment runs. A **Motion** is the core's node that moves rows between
slices: it sends each row to the segment that must see it. The port
keeps one tree for PostgreSQL and for the Greenplum family, to which
Greengage belongs. These rules keep the differences between the cores
in one seam and the movement of rows with the core. Each rule says what
must not happen and why; how the code is laid out is left to the work.

## Rules

### No name of Greengage in the code
No macro, function, type or variable of the code Tessera ships, and of
its build, names Greengage, since the code tells a core by what it has,
`TESS_MPP` for the family and `TESS_PG_MAJOR` for its release of
PostgreSQL, so that another fork of the family, or Greengage on a newer
PostgreSQL, needs only its facts in `compat.h` and `host.mk`.
- **Checked by:**
  `.github/scripts/check-greengage.sh::names Greengage outside a comment`;
  `.github/scripts/test-check-greengage.sh::test-check-greengage: all passed`

### No Motion of Tessera's own
Tessera builds no Motion and sets no **locus**, the spread of a path's
rows over the segments, and where its node takes a place under a
Motion of the core it copies that Motion whole and changes only what
lies below it, its costs and the order it keeps, so that only the
core's planner decides on which segment each row is read and joined,
and a wrong guess of Tessera's about where a table's rows live can
never send a row to the wrong segment and change a result.
- **Checked by:**
  `.github/scripts/check-greengage.sh::builds a Motion`;
  `.github/scripts/check-greengage.sh::a CdbMotionPath not copied whole`;
  `.github/scripts/check-greengage.sh::writes a field of a Motion`;
  `.github/scripts/test-check-greengage.sh::test-check-greengage: all passed`

## Forecast

### Another fork of the family
Another fork of the Greenplum family, or Greengage on a newer release
of PostgreSQL: its facts in `compat.h` and `host.mk`, the shims of
headers under `include/compat`, and the expected files of the suites
in `test/greengage` where its plans differ. Not the nodes, whose code
for the family tests `TESS_MPP`.

### GPORCA's plans
A rewrite of GPORCA's finished plans into plans with Tessera's nodes:
a hook of the planner over a finished plan, the switch that refuses
GPORCA today, and the nodes' plans built from a finished plan in place
of a path. Not the executor of the nodes, and no Motion: the plan keeps
GPORCA's.

### Batches through a Motion
A Motion that passes batches: a change of the core's interconnect,
which Tessera does not own, a form of a batch sent between servers,
and `TessPack` above a Motion, which would no longer repack its rows.
Not the core's choice of where rows go.

### Parquet on Greengage
A list of Parquet files shared by the segments, one replacement of a
set of files, or the Parquet module on another core of the family: the
wrapper's options and the tokens of a path, its paths, scan and
sampling, the copy's hook and its node on each segment, the calls of
the core through `compat.h` and the runtime's resource owners, and the
build in the `Makefile` and `rust.mk`. Not the nodes, and no Motion.

### Counters of the segments
Tessera's counters of a node on the segments, sent to the coordinator
for `EXPLAIN ANALYZE`: the nodes' functions of `EXPLAIN` and one shared
step that sends them. Not the nodes' execution.

### Index paths
The heap scan's modes by index and by bitmap, and the join's lookups by
index: the interfaces of index scans of PostgreSQL 12 through
`compat.h`, and a check of where an index's rows are before a lookup.
Not a Motion: a lookup whose rows are elsewhere stays the core's.

### Plans only the family builds
A type of join, a stage of a grouping or a shape of a set operation
that only the family's planner builds, taken in a batch node: the
node's planner, which reads the core's path for it, the node's executor
where the type has rules of its own, both under `TESS_MPP`, and the
suites of `test/greengage`. Not a Motion: the core's constructor places
it, and the node takes its sides.
