# Proposal

## Why

Tessera reads Parquet files: the module `tessera_parquet` makes any
Parquet file a foreign table, and Tessera's batch nodes read it. It
cannot write one. A user who wants a heap table, or the rows of a query,
in a Parquet file has to leave PostgreSQL for another tool, such as
DuckDB, and the file that tool writes may use types or a compression
that the wrapper refuses. Today:

- `COPY t TO '/data/t.parquet' (FORMAT parquet)` fails with SQLSTATE
  `22023`, `COPY format "parquet" not recognized`. PostgreSQL 18 knows
  three formats, text, CSV and binary, and 19 and master JSON too; none
  gives an extension a way to add one: the choice of a format is closed
  inside the core's COPY.
- Writing through the foreign table (`INSERT INTO` a table of the
  wrapper) does not fit the format. A Parquet file keeps its footer, the
  list of its groups of rows and columns, at its end, so rows cannot be
  added to a file: each `INSERT` would make a new file, and a table
  would become a growing set of files with its own rules for appends,
  concurrent writers and rollback.

What a writer needs is mostly there. The crate `datum-arrow` already
converts PostgreSQL's values into Apache Arrow's buffers, for every type
the wrapper reads, and its contract names "a writer of Parquet files,
such as `COPY` to a file" as a change it expects. The workspace already
depends on the `parquet` crate with its writer of Arrow's data and its
Snappy codec. What is missing is the statement, the path of the rows to
that writer, and the file's safe replacement. No entry of
`openspec/roadmap.md` covers this; the maintainer asked for it.

## What Changes

- **`COPY ... TO ... (FORMAT parquet)`.** The module `tessera_parquet`
  takes the statement through PostgreSQL's hook of utility statements,
  `ProcessUtility_hook`, before the core parses its options. It takes
  both forms, a table with an optional list of columns and a query in
  parentheses, to a file on the server. Every other statement, other
  forms of COPY included, goes to the previous hook or the core
  unchanged. The hook works in a backend that has loaded the module, so
  the module goes into `shared_preload_libraries`, beside Tessera's
  other modules; the wrapper itself still needs no preload.
- **Options.** `FORMAT parquet` and `COMPRESSION`, `snappy` by default
  or `uncompressed`: the two the wrapper reads, so that every file
  Tessera writes, Tessera can read back. Other codecs of the format are
  refused until the reader decodes them too. `COPY FROM`, `TO STDOUT`
  (and so psql's `\copy`), `TO PROGRAM` and the options of the text
  formats are refused, `0A000`.
- **The rules of the core's COPY TO.** The same rights to write a file
  on the server (superuser or `pg_write_server_files`), an absolute
  path, the same rows, columns, privileges and row security policies
  for a table, both of the core's ways of reading one, and the same
  kinds of query, checked in the core's order and read through the
  core's executor, so that Tessera's nodes run inside the query as in
  any other. Each rule is tested against the core's own `COPY` in the
  CSV format. A file that exists is replaced, as the core replaces it;
  a path where a link, a pipe or a device lies is refused, since a new
  file would replace it.
- **Types.** The twelve types of `datum-arrow`'s write plans,
  `boolean`, `smallint`, `integer`, `bigint`, `real`, `double
  precision`, `date`, `timestamp`, `timestamptz`, `text`, `varchar` and
  `bytea`, and a domain over one of them. A column of another type is
  refused before any file is made, `0A000`; the user casts it, such as
  to `text`. Each type is written with the mark the wrapper maps back to
  it, so a table copied out and read back gives the same values. A time
  past the year 294,247, which a Parquet file's 64-bit count of
  microseconds since 1970 cannot hold, is refused, `22008`, as an
  infinity is.
- **A whole file or none.** Rows go to a temporary file created new
  beside the target. Once its footer is written, it is synced to disk
  and renamed over the target; the rename publishes it. An error, a
  cancel or the end of the backend before the rename removes the
  temporary file, through a resource of PostgreSQL's resource owners,
  and leaves the target as it was.
- **A writer in the reader's crate.** `crates/tessera-parquet` gains a
  module that turns portions of rows into the bytes of a Parquet file
  through `datum-arrow`'s write plans and the `parquet` crate's
  `ArrowWriter`. It touches no file: the module's C code writes the
  bytes, syncs and renames through PostgreSQL's own functions of
  files. Its C entry points follow the reader's: a status instead of an
  error raised, panics caught. It holds one group of rows and one
  portion of rows at a time, and the footer's metadata, which grows
  with the pages it writes.
- **Proofs and counts.** Kani proves the arithmetic of the writer's
  entry points: the check of a portion's shape and the slices made from
  it, and the sizes of the buffers a write plan fills. The processor's
  cycles of a COPY, counted by `pg_pmu`, are compared with the core's
  COPY of the same rows in the CSV and binary formats and with
  pg_duckdb's COPY to Parquet, in a new family of `bench/pg`.

## Capabilities

### New Capabilities

- `parquet-copy`: `COPY ... TO ... (FORMAT parquet)` of the module
  `tessera_parquet`: the statement and its options, who may write and
  where, the rows copied, the columns and their types, the values, the
  layout of the file written, and its replacement as a whole.

### Modified Capabilities

None in `openspec/specs/`. The wrapper's requirements (`parquet-fdw`)
and `datum-arrow`'s do not change. The contract of `parquet-fdw` gains
a line in its forecast, a writer beside the reader in the same module
and crate. The open change `bounded-rust-calls` names, among its
accepted bounds, one unit of a Parquet file, worded for reading; its
spec and design gain "read or written", an edit of that change, since
its capability `bounded-calls` is not yet in `openspec/specs/`.

## Impact

- **Capabilities:** `parquet-copy` (new, with its contract);
  `parquet-fdw` (forecast only); `datum-arrow` (used as it is);
  `bounded-calls` of the open change `bounded-rust-calls` (the writer's
  entry points get their lines in its list of entry points, and its
  bound of a unit of a Parquet file covers a written one).
- **SQL:** `COPY ... TO ... (FORMAT parquet, COMPRESSION ...)`. No new
  setting and no new SQL object.
- **Headers:** none in `include/tessera`. The module's own header of
  the crate's entry points, `parquet/tessera_parquet_writer.h`, is new.
- **Code:** `parquet/copy.c` (new), `parquet/node.c` (`_PG_init`
  installs the hook), `parquet/Makefile`;
  `crates/tessera-parquet/src/write.rs` and its tests and proofs (new),
  `src/c.rs` (entry points), `src/lib.rs`; `.github/entry-points.txt`.
- **Dependencies:** none new. `arrow-array`, `arrow-buffer` and
  `parquet` with `arrow` and `snap` are already the crate's.
- **Suites:** `test/sql/parquet_copy.sql` (new), with an injection
  point for the cancel in a build with them, and an expected file of
  PostgreSQL 18; `test/tessera_parquet_test.c` gains functions that
  make a `text` whose bytes are not UTF-8 or hold a zero byte, that set
  and read a file's mode, and that make a symbolic link and a named
  pipe.
- **Benchmarks:** `bench/pg/copy.sql`, a new family; `bench/pg/run.sh`
  records the module's digest.
- **Documents:** `docs/parquet.md` (a section on COPY and the preload),
  `README.md` (the preload line).
