# Proposal

## Why

On Greengage 7 the Parquet module, `tessera_parquet`, is not built:
the `Makefile` leaves it out, and its code calls interfaces of
PostgreSQL 13 to 18 that PostgreSQL 12, which Greengage forks, does
not have. A Greengage cluster cannot read Parquet files through
Tessera's wrapper or write them with `COPY ... (FORMAT parquet)`.

On a cluster the files can also live where the rows do: each segment,
a server that holds a share of a table's rows, reading and writing its
own files. Greengage has a convention for that already. Its
`COPY ... ON SEGMENT` writes and reads one file a segment, and its
wrapper of files, `file_fdw`, reads one file a segment for a table
whose `mpp_execute` is `all segments`; both name a segment's file by
the tokens `<SEGID>` and `<SEG_DATA_DIR>` in the path.

The maintainer agreed the convention on 2026-12-13, after a
consultation with Fable and Codex: Greengage's tokens and options as
they are, the core's defaults, and a file of `COPY` readable by a
foreign table through the same path. It takes up the roadmap's entry
`greengage-parquet`.

## What Changes

- **The build.** `tessera_parquet` is built and installed on the
  family, its calls of PostgreSQL's newer interfaces given their forms
  of PostgreSQL 12 in Tessera's seam of cores, `compat.h` and the
  headers of `include/compat`. It is preloaded on every segment beside
  Tessera's modules.
- **A table on the coordinator.** A foreign table whose `mpp_execute`
  is `coordinator`, the core's default, reads its files on the
  coordinator, and `COPY ... TO` a file writes one file there, as on
  PostgreSQL; neither runs in parallel. `mpp_execute 'any'` is refused.
- **A table on every segment.** With `mpp_execute 'all segments'` each
  segment reads its own files: each item of `files` names one file of
  each segment, `<SEGID>` replaced by the segment's number and a
  leading `<SEG_DATA_DIR>` by its data directory. An item holds
  `<SEGID>` and no pattern, so that no two segments name one path. The
  coordinator opens no file: the segments open theirs when their scans
  begin, and the planner's rows come from `ANALYZE`, which samples on
  the segments.
- **`COPY` to a file on every segment.** `COPY ... TO 'path'
  (FORMAT parquet, on_segment)` writes on each segment the rows the
  core's `COPY ... ON SEGMENT` would write there, each segment a whole
  file through the module's node `TessParquetWrite`, which the module
  puts on top of the plan the core makes for such a copy. `<SEGID>` is
  required. Each file is replaced whole; the set of files is not.
- **Left out:** a list of files shared by the segments and split among
  them, one replacement of a whole set of files, and the counters of
  the module's nodes on the segments in `EXPLAIN ANALYZE`, which waits
  for the roadmap's `greengage-segment-counters`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `greengage`: four new requirements: the Parquet module on the
  coordinator, a Parquet table on every segment, its estimates and
  `ANALYZE`, and `COPY` to a Parquet file on every segment. The
  capabilities `parquet-fdw` and `parquet-copy` keep their promises;
  the new requirements say where Greengage differs.

## Impact

- **Code:** `Makefile` and `parquet/Makefile` (the build on the family);
  `include/tessera/compat.h` and `include/compat/` (PostgreSQL 12's
  forms of the module's calls); `parquet/options.c`, `files.c`,
  `fdw.c`, `scan.c`, `analyze.c` (the tokens, the placement and the
  estimates); `parquet/copy.c` and `write_node.c` (`on_segment`). What
  only the family does is under `TESS_MPP`; what PostgreSQL 12 lacks is
  under its release.
- **Suites:** `test/greengage/sql/parquet.sql`, new, in the family's
  schedule. The PostgreSQL suites stay as they are.
- **CI:** the Greengage jobs of `ci.yml` build the module and its Rust
  library and run the new suite.
- **Headers, settings, formats:** none. The files are the format the
  module writes on PostgreSQL.
- **Contract:** the rules of `greengage` hold. `COPY` on the segments
  adds a node on top of the core's plan of a copy on the segments and
  changes no Motion; the core places every row. The forecast "Parquet
  on Greengage" named this change.
- **Documents:** `openspec/specs/greengage/spec.md` and `design.md`,
  `docs/greengage.md`, `docs/parquet.md`, `docs/limitations.md`, the
  README's lines on Greengage.
