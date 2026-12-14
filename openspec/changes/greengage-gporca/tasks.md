# Tasks

## 1. The base

- [x] 1.1 `cargo tpch` and `cargo clickbench` gain `--gporca`, the
  modes that plan with GPORCA on Greengage, `optimizer = on`, none by
  default: with `off` alone a pair times Tessera on with PostgreSQL's
  planner against GPORCA alone, and no query runs with both settings on
  before the rewrite; `bench/tpch/README.md` and
  `bench/clickbench/README.md` name it. Checks: `make rust-check`;
  `cargo tpch check --attach 7400 --gporca off` and `cargo clickbench
  check --attach 7400 --modes off,on --gporca off` on the demo
  cluster.
- [x] 1.2 The base of the measurement plan on the demo cluster, the
  tables append-optimized by column: the census of GPORCA's plans of
  TPC-H's 22 queries and ClickBench's 43, and the times of GPORCA
  alone, of the PostgreSQL planner alone and with Tessera, kept as
  `docs/measuring.md` says, in `docs/benchmarks/`. The census sizes
  group 3: a form it finds common that the design leaves out is
  raised with the maintainer before 3.2. Checks: the runs' answers
  match the published ones; `.github/scripts/check-specs.sh`.

## 2. One builder for both planners

Each task changes no plan: every expected file of `test/` and
`test/greengage` stays as it is. Each moves out of the builder what
only the PostgreSQL planner knows, into the callback of the path.

- [x] 2.1 The runtime's builder of a node's plan takes the node's kind,
  its flags and its children's kinds in place of a path, a new entry of
  `include/tessera/planner.h` with its twin of `tess_plan_child`;
  `tess_plan_create` calls it, its behavior kept; `docs/runtime.md`
  and `docs/writing-a-node.md` describe the entries. Checks: `make
  installcheck` on PostgreSQL master, the installed-header check of
  `test/installed`, the Greengage suites.
- [x] 2.2 `TessHeapScan`, `TessPack` and `TessFilter`: the description
  of each node's plan, its child's columns by position, filled from
  the path, and the builder that reads it. Checks: as 2.1, and `make
  crosscheck`.
- [x] 2.3 `TessAgg`: the description of a grouping, its keys, its
  aggregates and their stage, its condition and its flags, the
  decisions of the path among them. Checks: as 2.2.
- [x] 2.4 `TessSort` and `TessLimit`: the description of a sort's keys
  by their operators and collations and of a limit's bound. Checks: as
  2.2.
- [x] 2.5 `TessHashJoin`: the description of a join's keys, its
  conditions on the join and after it, its type, its sides' relations
  and targets, and its pruning. Checks: as 2.2.

## 3. GPORCA's plans

Each task from 3.2 adds its suite to `test/greengage`, every query
with `optimizer` on and `tessera.enable` on and off, the rows compared
and the plan printed with `EXPLAIN (VERBOSE)`, and runs the
measurement plan's step against GPORCA alone, its run ids in the
commit.

- [x] 3.1 The planner hook stops refusing GPORCA and rewrites nothing
  yet: a query with both settings on runs GPORCA's plan;
  `test/greengage/sql/orca.sql` shows it and a query GPORCA hands
  back; `.github/scripts/check-greengage.sh` gains the item that the
  rewrite writes no field of a Motion but its child. Checks: the
  Greengage suites, `.github/scripts/test-check-greengage.sh`,
  `.github/scripts/check-specs.sh`.
- [x] 3.2 The rewrite: the walk of the plan and its subplans, the
  descriptions filled from the core's nodes, GPORCA's aggregates
  completed, the pass that sets Tessera's nodes' references, ids,
  costs and parameters; scans and filters under a grouping in one
  stage. Checks: the Greengage suites, `make installcheck` on
  PostgreSQL master, `.github/scripts/check-greengage.sh`,
  `.github/scripts/check-specs.sh`.
- [x] 3.3 Groupings in two stages, both Tessera's, the partial values
  in the node's own format; a grouping over sorted input, in one
  stage or the final one, a `TessAgg` under a `TessSort` by the
  `Sort`'s keys, none under a Motion that does not merge. Checks: as
  3.2.
- [x] 3.4 Sorts and limits, a suite of nodes read again under a
  correlated subquery among the tests. Checks: as 3.2.
- [x] 3.5 Hash joins of every type the PostgreSQL planner's plans take,
  and `NOT IN` over columns declared `NOT NULL`. Checks: as 3.2.
- [ ] 3.6 `docs/greengage.md`: GPORCA's plans in batches, what stays
  the core's, and the figures against GPORCA alone. Checks:
  `.github/scripts/check-specs.sh`.

## 4. The close

- [ ] 4.1 After the maintainer approves the outcome: the requirements to
  `openspec/specs/greengage/spec.md`, the decisions to its `design.md`,
  the forecast "GPORCA's plans" of its contract updated by what the
  change touched; in the roadmap the entry `greengage-gporca` removed
  and the forms left to the core entered; the change's folder deleted.
