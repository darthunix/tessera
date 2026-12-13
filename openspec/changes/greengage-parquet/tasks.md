# Tasks

Each task is one commit, checked by the commands it names:

- "the Greengage suites": `make installcheck` on the demo cluster
  ([docs/greengage.md](../../../docs/greengage.md#testing)), with
  Tessera and `tessera_parquet` built, installed and preloaded for it
  and the cluster restarted;
- "the PostgreSQL suites": `make installcheck` on master with
  assertions and injection points;
- "the spec check": `.github/scripts/check-specs.sh`, and
  `.github/scripts/check-greengage.sh`.

Each task names its tests in the "Verified by" of its scenarios in the
change's spec, brings `docs/greengage.md`, `docs/parquet.md` and
`docs/limitations.md` up to date, and runs the spec check. Where a task
touches a file the PostgreSQL builds compile, it compares the module's
object code for PostgreSQL master before and after, and runs the
PostgreSQL suites.

## 1. The module on the family

- [x] 1.1 The build: `parquet` in the `Makefile`'s modules on the
  family, `host.mk` in `parquet/Makefile`, and PostgreSQL 12's forms of
  the module's calls in `compat.h` and `include/compat`, each under the
  release that added the interface: `PG_FINALLY`, external file
  descriptors, `ExplainPropertyUInteger`, `strtou64`, `pg_prng`,
  `errorConflictingDefElem`, the analysis of a query, the range table's
  permissions, `create_foreignscan_path`, the hook of utility
  statements, and resource owners by a callback of release before 17;
  `uint64_t` for the variables passed to the Rust headers. The module
  builds against Greengage on macOS and in the family's CI jobs, which
  then build its Rust library. Checks: the build for Greengage, the
  object code and the PostgreSQL suites, the Greengage suites.
- [x] 1.2 A table and a copy on the coordinator: the placement read from
  the table, `any` refused, Greengage's options of `COPY` other than
  `on_segment` refused, no copy in parallel. A new suite
  `test/greengage/sql/parquet.sql` in the family's schedule, its files
  in a directory of the build: a copy to a file and a table over it,
  Tessera on and off, the refusals. `docs/greengage.md` preloads the
  module on every segment. Checks: the Greengage suites, the spec
  check.

## 2. A table on every segment

- [x] 2.1 `all segments`: each item one file, its tokens replaced on
  each segment; the rules of an item and an item of `<SEG_DATA_DIR>`
  on the coordinator, checked when planned; no file opened on the
  coordinator, each segment's scan finding its files when it begins,
  through the wrapper and through the source; `EXPLAIN` showing
  `Parquet Paths`. Tests: each segment's files written on the
  coordinator by the module's `COPY` of that segment's rows to a path
  that names its number, one item and two, read back; the data
  directory of each segment; the refusals; a segment without its file.
  Checks: the Greengage suites, the PostgreSQL suites, the spec check.
- [x] 2.2 The estimates and `ANALYZE`: the core's rows, a segment's
  share of them on a path, the bytes from the rows and widths, the
  sampling handed to `gp_acquire_sample_rows_func` on the coordinator
  and the module's sampler on each segment. Tests: the plan's rows
  before and after `ANALYZE`, and `pg_stats`. Checks: the Greengage
  suites, the spec check.

## 3. COPY on every segment

- [x] 3.1 `on_segment`: a probe on the cluster first, which found that
  the marked query gets the core's plan of a copy and that a node on
  top of it runs on every segment, but that a segment's count reaches
  the coordinator only when its portal's tag is `SELECT`; then the
  hook's checks on the coordinator, the query marked, and
  `TessParquetWrite` on top writing each segment's whole file through
  the serial writer, adding its rows to the count and setting that tag.
  Tests: a table and a query to every segment read back by a table on
  every segment; the cases of the probe, each segment's Parquet file
  against the core's CSV file of the same statement; a path without
  `<SEGID>`, one with `*`, and a directory at one segment's path.
  `docs/greengage.md`: the set of files is not replaced at once, and
  the switch to a new directory. Checks: the Greengage suites, the
  PostgreSQL suites, the spec check.

## 4. The close

- [ ] 4.1 After the maintainer approves the outcome: the requirements to
  `openspec/specs/greengage/spec.md`, the decisions to its `design.md`,
  the forecast "Parquet on Greengage" of its contract updated by what
  the change touched; in the roadmap the entry `greengage-parquet`
  removed, and new entries for a list of files shared by the segments
  and for one replacement of a set of files; the change's folder
  deleted.
