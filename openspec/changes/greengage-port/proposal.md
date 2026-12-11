## Why

Greengage 7 is an MPP fork of PostgreSQL 12: a coordinator plans a
query and sends its slices to the segments, which hold the data and run
them. Its executor works a row at a time on every segment, like
PostgreSQL's. It also has what PostgreSQL lacks: tables
append-optimized by row and by column, compressed. A table by column
keeps the values of one column of a block together, which is the input
batches want.

Tessera did not build there. The roadmap's entry `greengage-port`
asked for one tree and one set of modules for PostgreSQL and
Greengage, with the differences in narrow seams, and the entry
`tpch-on-greengage` for TPC-H over tables by column. The maintainer
decided on 2026-09-22 to design the port without code, and placed both
entries among those not ordered on 2026-10-05.

The work was then done on the branch `greengage-7`, by working plans,
without a change: 102 commits. On a demo cluster of three primaries,
against Greengage's own executor under the same planner, the queries
derived from TPC-H at scale factor 1 run 2.1 to 2.7 times faster by
the geometric mean, by the storage of the tables, and ClickBench's 43
queries 1.6 to 3.1 times, with the same answers. To take the branch
into `main` by the rules of `CONTRIBUTING.md`, the maintainer decided
on 2026-12-11 to write this change after the code: the proposal, the
design and the tasks describe what was done, and the spec states what
Tessera promises on Greengage.

## What Changes

- **The build.** One tree builds on PostgreSQL 18, 19 and master and on
  Greengage 7, which it knows by `pg_config --gp_version`. The
  differences of the core sit behind the flag `TESS_MPP` and in the
  shims of `include/tessera/compat.h`. Greengage writes the headers of
  varlena values in network byte order: the kernels are built to read
  them so, and check at load that the server writes them as they read
  them. The Parquet wrapper is not built there.
- **The plan.** Tessera adds its nodes to the plans of the PostgreSQL
  planner. GPORCA calls none of the hooks that add them: on Greengage
  `tessera.enable` is off by default, and with `optimizer` on the two
  together are refused. The settings of Tessera reach every segment.
- **The nodes on the segments.** `TessHeapScan` over heap tables;
  `TessPack` over append-optimized tables, by row and by column,
  reading their blocks itself through the core's scan primitives;
  `TessAgg` in each of Greengage's stages of a grouping and of a
  `DISTINCT` aggregate; `TessHashJoin` over the sides the core's
  Motions bring together; `TessSort` and `TessLimit` on each segment;
  `UNION`, `INTERSECT` and `EXCEPT` through `TessAgg`; `TessAppend` and
  the pruning of partitions. The Motions stay the core's, and a
  `TessPack` makes batches of the rows above one.
- **Memory.** A node takes the query's share of `statement_mem`; its
  temporary files are workfiles of Greengage's manager, under its
  limits.
- **On PostgreSQL too.** Two changes made for Greengage hold on
  every core, by the maintainer's decision of 2026-12-11:
  - a grouping of keys alone, such as the `DISTINCT` over a grouped
    query's output, no longer pays in its cost for the query's
    aggregates, which it does not compute;
  - the test of `TessSort` for a top-N counts what a rebuild holds
    besides the heap, and fits the rows kept before a rebuild to the
    memory left: a bound under little memory stays a top-N, rebuilt
    more often, and a bound near the old limit, which the old test let
    past the node's memory, sorts every row. A top-N also rebuilds once
    the bytes of its rows, values by reference too, reach the memory.
- **Tests and CI.** Eleven suites in `test/greengage`, run on a demo
  cluster by `make installcheck`; the CI jobs `greengage` and
  `greengage-asan`; the kernels' Rust tests with Greengage's headers.
- **Tools.** `cargo tpch` and `cargo clickbench` attach to a running
  cluster and load heap and append-optimized tables.
- **Documents.** `docs/greengage.md`, the Greengage parts of
  `docs/nodes.md` and `docs/limitations.md`, and the run of
  2026-12-10 in `docs/benchmarks/`.

## Capabilities

### New Capabilities

- `greengage`: what Tessera promises on Greengage 7, seen from SQL:
  the switch and GPORCA, the settings on the segments, the tables read
  in batches, the aggregation in Greengage's stages, hash joins under
  the core's Motions, sorts and limits on the segments, set
  operations, nodes read again, temporary files as workfiles, and the
  kernels on the segments.

### Modified Capabilities

None. The port changes no promise that a capability of PostgreSQL
states: the two changes above move costs and the use of memory,
which no spec promises, and the suites of PostgreSQL pass with their
expected outputs.

## Impact

- Public headers: `include/tessera/compat.h`, new;
  `include/tessera/heap_deform.h`, built on PostgreSQL 12 too;
  `include/tessera/abi.h` no
  longer stops the build of a core older than 18, as `compat.h` does
  it; `include/tessera/node.h`: the optional callback `batch_input` of
  a node's kind; `include/tessera/planner.h`:
  `tess_path_setop_constant_columns`; `include/tessera/runtime_input.h`:
  an input keeps its child's end until a rescan, on Greengage.
  `include/compat/`: shims for the headers of older cores.
- Settings: `tessera.enable` is off by default on Greengage. No other
  setting changes; every one of Tessera's is synchronized to the
  segments there.
- Code: `bridge/` (the registries and sources built on Greengage),
  `runtime/`, `nodes/` (the AO reader, `ao_reader.c`, the planners of
  the stages, the joins, the sorts and the set operations, the switch
  in `module.c`, `mpp_stubs.c`), `kernels/` (the check of the byte
  order, `EXTRACT` and the regular expressions on PostgreSQL 12),
  `crates/tessera-kernels` and `crates/tessera-capi` (the feature
  `network-varlena`, Greengage's external pointers and spill tags),
  `host.mk`, `rust.mk` and the makefiles.
- Documents beyond the guide: `README.md`, `CONTRIBUTING.md`,
  `docs/node.md`, `docs/function.md`, `docs/runtime.md`,
  `docs/testing.md`, `docs/nodes.md`, `docs/limitations.md`,
  `bench/tpch/README.md`, `bench/clickbench/README.md`.
- SQL suites: `test/greengage`, new. The suites of `test/sql` do not
  change.
- CI: `.github/workflows/ci.yml`, `.github/greengage.env` and the
  scripts that build Greengage and run its suites, under ASan too.
- Tools: `tools/tessera-tpch`, `tools/tessera-clickbench`,
  `tools/tessera-pgtool`, `bench/tpch`.
- No format on disk or in shared memory changes.
- The roadmap: this change takes up `greengage-port` and
  `tpch-on-greengage`.
