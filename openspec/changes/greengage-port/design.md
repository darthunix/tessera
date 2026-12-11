## Context

The design is written after the code, by the maintainer's decision of
2026-12-11: it records what the branch `greengage-7` did and why,
where it left the steps of the roadmap's entry `greengage-port`, and
what it left undone. How the part is built goes, at the close, to the
design of the capability `greengage`.

Greengage 7 is PostgreSQL 12.22 with an MPP layer. The coordinator
plans a query, cuts the plan into slices at its Motions and sends them
to the segments. A Motion moves rows between slices: it gathers them to
one process, redistributes them by a hash of keys, or sends them to
every segment. A segment's process runs its slice's nodes as
PostgreSQL's executor runs a plan. So Tessera's nodes can run there,
inside the slices, if the plan holds them and every segment has the
modules loaded.

## Goals and what they cost

- One tree and one set of modules for both cores. The cost: a flag,
  `TESS_MPP`, and shims for the headers PostgreSQL 12 lacks, kept
  narrow so that PostgreSQL's code stays as it was.
- No patch of the core beyond what its maintainers take. The two
  changes Tessera needed went into Greengage's 7.x as pull requests:
  custom scans with children (#691) and the scan primitives of
  append-optimized tables (#695).
- The core's plan shape. Tessera takes the paths the core builds,
  Motions included, and replaces nodes inside slices; it moves no
  rows between segments itself. The cost: where the core's plan is
  poor, Tessera's is too.
- The same rows as the core's, checked by suites that compare each
  query with Tessera on and off on a cluster.

## Was and will be

- **The build.** Was: `abi.h` stopped the build of a core older than
  18. Will be: the build knows Greengage by `pg_config --gp_version`,
  defines `TESS_MPP`, and builds through the shims of `compat.h` and
  `include/compat/`; the kernels take the Cargo feature
  `network-varlena`, and the Parquet wrapper is left out.
- **The switch.** Was: `tessera.enable` on by default. Will be: off by
  default on Greengage, and refused together with `optimizer`, since
  GPORCA calls none of the path hooks.
- **The settings.** Was: a session's settings. Will be: every setting
  of Tessera is marked to be synchronized to the segments, whose
  further slices start with those alone.
- **The scans.** Was: `TessHeapScan` over PostgreSQL's heap. Will be:
  the same over Greengage's heap, counting one segment's rows for its
  costs, and `TessPack` over the core's scan of an append-optimized
  table, reading the table's blocks itself through the scan primitives
  of #695.
- **The grouping.** Was: `TessAgg` in one stage, or in PostgreSQL's
  parallel stages. Will be: `TessAgg` in each stage of Greengage's
  plans, its partial values crossing the Motion as bytes the final
  `TessAgg` reads; in the three stages of one `DISTINCT` aggregate,
  and in stages of the core's shape where the core kept only its
  one-stage sorted grouping.
- **The joins.** Was: `TessHashJoin` over PostgreSQL's sides. Will be:
  over the sides the core's Motions bring together, starting its inner
  side first and squelching its children at its end as Greengage
  expects; a semi join done as an inner join under the core's
  `Unique` by a row's id, which Tessera's nodes carry.
- **Sorts and limits.** Was: `TessSort` and `TessLimit` over one
  server's rows. Will be: `TessSort` on each segment under the
  merging Motion, and `TessLimit` in place of the core's preliminary
  limit, which squelches its subtree at its end.
- **Set operations.** Was: `UNION`, `INTERSECT` and `EXCEPT` through
  `TessAgg` on one server. Will be: `UNION`, `INTERSECT` and `EXCEPT`
  through `TessAgg`, where the core groups them.
- **Memory.** Was: `work_mem` and PostgreSQL's temporary files. Will
  be: a node takes the query's share of
  `statement_mem`, and its temporary files are workfiles of
  Greengage's manager.
- **Tests and CI.** Was: the suites of `test/sql` on a temporary
  instance. Will be: the suites of `test/greengage`, run on a
  cluster by `make installcheck`, and two CI jobs, one under ASan.

## Where the work left the roadmap's steps

- Step 7.3 planned patches in a branch of Greengage's tree. They went
  upstream instead (#691, #695), so a released core will need none.
- Steps 7.6 and 7.8 planned sources of their own, `TessAocsScan` and
  `TessAoScan`. `TessPack` reads the blocks instead, over the core's
  scan: the core keeps its planning of these tables, its visibility
  and its partitions, and Tessera adds no source.
- Step 7.9 planned alternative expected files and `\if` by version in
  the suites of PostgreSQL. The suites of Greengage are a directory of
  their own: plans name segments and Motions, and a cluster is many
  servers, which a temporary instance cannot be.
- Step 7.10 left for later counters of the segments in `EXPLAIN` and
  rewriting GPORCA's plans. Both are still left; GPORCA is refused.

## Decisions of the maintainer

- 2026-09-22: the port is designed, with no code.
- 2026-10-05: `greengage-port` and `tpch-on-greengage` leave the queue
  for the entries not ordered.
- 2026-12-08: GPORCA comes last; until then `tessera.enable` with
  `optimizer` on is an error. First the CI job and the suites, with
  `UNION`, `INTERSECT` and `EXCEPT` among them; then the sanitizers;
  then the small gaps; then the benchmarks; Parquet after. Tessera's
  index paths on Greengage wait.
- 2026-12-10: the benchmarks compare the execution, both modes with
  `optimizer` off, with no mode of GPORCA; ClickBench runs over
  append-optimized tables too.
- 2026-12-11: this change is written after the code, to take the
  branch into `main`.

## Speed

The change ports Tessera and promises no speed, so it sets no
threshold. Two of its commits did work on speed where the port had
lost it, each measured in its message: b7030ad2 reads the fixed-width
columns of a heap batch at cached offsets, as PostgreSQL 18 does,
after a profile found 42 percent of a count in the walk of each row;
d2dcc81f lets the cost choose between the node's grouping and the
core's sorted one where the core's order wins a tie nobody asked for.
The run of 2026-12-10 in `docs/benchmarks/` shows where Tessera stands
on Greengage, and the participation files of `bench/tpch` pin which
nodes run in each plan of TPC-H.

## What we do not do

- GPORCA's plans: its planner calls none of Tessera's hooks; taking
  its plans needs a rewrite of them, which comes last.
- Parquet: the wrapper is not ported and is not built on Greengage;
  it comes after.
- Index paths: the heap scan's modes by index and by bitmap are
  PostgreSQL 18's, and the join's lookups by index are off on MPP;
  they wait.
- Parallel workers: Greengage has none.
- Batches through a Motion: the Motions pass rows, and a `TessPack`
  above one makes batches again.
- Counters of the segments' nodes in `EXPLAIN ANALYZE`: Tessera's own
  counters of a node on the segments read zero.
- Mirrors, a standby's failover, resource groups and clusters of
  several hosts: no suite runs on them yet.

## Risks

- The suites run on one shape of cluster, three primaries on one
  machine; plans that depend on the number of segments are checked for
  three alone.
- CI builds against `1da153c0601`, a commit of Greengage's 7.x
  after #691 and #695, pinned in `.github/greengage.env`; no release
  of Greengage holds those two yet.
- Two promises have no test: the kernels' refusal to load into a
  server of the other byte order, and the SQLSTATE of the error with
  GPORCA, which the suite does not print.
- The tasks are series of commits, not one commit each: the work came
  before the change.
