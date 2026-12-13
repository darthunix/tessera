# Tasks

Each task is one commit, checked by the commands it names:

- "the Greengage suites": `make installcheck` on the demo cluster
  ([docs/greengage.md](../../../docs/greengage.md#testing)), with
  Tessera built and installed for it and the cluster restarted;
- "the PostgreSQL suites": `make installcheck` on master with
  assertions and injection points;
- "the spec check": `.github/scripts/check-specs.sh`.

Each task names its tests in the "Verified by" of its scenarios in the
change's spec, brings `docs/greengage.md`, `docs/limitations.md` and
`docs/nodes.md` up to date with what it takes from the core, and runs
the spec check. Where it changes a test that the spec of `greengage`
names, it changes that "Verified by" in the same commit. The PostgreSQL
suites run where a task touches a file that their builds compile: all
the new code is under `TESS_MPP`, and the object code of the nodes for
PostgreSQL master is compared before and after.

## 1. NOT IN

- [x] 1.1 `TessHashJoin` takes Greengage's join for `NOT IN` of one
  column whose comparison is plain: the join planner offers it through
  the core's constructor, the node runs it as an anti join with the
  core's two rules for NULLs, noted before the table and the spill, and
  ends early on an inner NULL; `EXPLAIN` names the type
  `Left Anti Semi (Not-In)`. Tests in `test/greengage/sql/join.sql`:
  columns declared `NOT NULL`, a Q16-shaped query, the inner side empty
  on some segments, spilled; two columns, which stay the core's. The
  contract of `greengage` gains in its forecast the plans that only the
  family builds. Check: the Greengage suites; the plans of TPC-H's 22
  queries on the cluster with `cargo tpch`, before and after, only Q16's
  changed; the object code for PostgreSQL unchanged; the spec check.
- [x] 1.2 The same where the comparison is wrapped, because the column
  can be NULL: the planner takes it where each segment sees the whole
  inner side. Tests: a NULL inner value on one segment only, after a
  spill and in a batch of NULLs alone; outer NULLs against an empty and
  a non-empty inner side; an early end with a Motion below; a
  correlated subquery, with an inner NULL and without, against the same
  query written without `NOT IN`, which shows where the core's rescan
  differs. Check: the Greengage suites, the spec check.

## 2. DISTINCT aggregates

- [x] 2.1 `HAVING` over one `DISTINCT` argument: the three refusals go,
  the stages carry the aggregates that only `HAVING` names, and the
  final stage applies `HAVING`. Tests in `test/greengage/sql/agg.sql`:
  the `DISTINCT` aggregate of the targets in `HAVING`, one of `HAVING`
  alone, an ordinary aggregate in `HAVING`, a bound a group passes only
  after its stages merge, with groups and without. An ordinary
  aggregate that `HAVING` alone names beside `DISTINCT` targets stays
  the core's, whose stages compute it wrong: the design says why, and
  a test holds the query. Check: the Greengage suites, the spec check.
- [x] 2.2 The stages around TupleSplit, grouped, all aggregates
  `DISTINCT`, no `FILTER` in TupleSplit: `TessAgg` in place of the
  one that drops duplicates after the Motion, and the partial and
  final stages, each aggregate filtered by its tag; the streaming
  grouping below the Motion stays the core's, as the design says why.
  Tests: two and
  three arguments, two aggregates of one argument, an argument that is
  a key, NULLs, one only in `HAVING`, rows on some segments only,
  `gp_enable_agg_distinct_pruning` off, past the node's memory; without
  groups, beside an ordinary aggregate and with a `FILTER`, which stay
  the core's. The commit may pass 500 lines of production code; its
  message says why it is not split. Check: the Greengage suites; the
  plans of TPC-H's 22 queries before and after; the spec check.

## 3. The columns of a set operation

- [ ] 3.1 A set operation under `ORDER BY`, in `CREATE TABLE AS` and in
  a materialized view being refreshed is a `TessAgg` under the core's
  `Append` of one child. Tests in `test/greengage/sql/setop.sql`: a
  column whose type differs between branches sorted on, the rows in
  order; a table distributed by a column that is not the first, each
  row's segment checked; a table distributed randomly, its rows
  compared as a whole; a refresh after the inputs change, its rows
  compared; the plans; a correlated subquery, which stays the core's.
  Check: the Greengage suites, the spec check.

## 4. Close

- [ ] 4.1 After the maintainer approves the outcome: `openspec archive
  greengage-core-shapes`, its folder under `openspec/changes/archive/`
  deleted; the decisions of this design written into
  `openspec/specs/greengage/design.md` without naming the change; the
  three roadmap entries removed, with an entry for the forms left to
  the core (different `DISTINCT` arguments without groups and beside
  ordinary aggregates, `NOT IN` of several columns) and the findings
  not decided in "Not placed". Check: the spec check, `openspec
  validate --all`.
