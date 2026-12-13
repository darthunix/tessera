## ADDED Requirements

### Requirement: The Parquet module on the coordinator
On Greengage the module `tessera_parquet` SHALL be built and installed
with Tessera's modules, and it SHALL be preloaded on the coordinator
and on every segment. A foreign table of its wrapper SHALL take
Greengage's option `mpp_execute` of a table, a server or the wrapper,
and the core's default, `coordinator`. A table whose `mpp_execute` is
`coordinator` and a `COPY ... TO` a file with `FORMAT parquet` without
the option `on_segment` SHALL behave as the capabilities `parquet-fdw`
and `parquet-copy` say, the files read and written on the coordinator,
a path's `<SEGID>` and `<SEG_DATA_DIR>` taken as they are written, as
the core's `COPY` takes them; neither SHALL run in parallel. An item of
such a table that begins with `<SEG_DATA_DIR>/`, which is relative
there, SHALL be refused when a query is planned, `22023`.
`mpp_execute 'any'` SHALL be refused when a query is planned, `22023`,
as the core's `file_fdw` refuses it. Greengage's own options of `COPY`
other than `on_segment` SHALL be refused as options of the core's
other formats are, `0A000`. `COPY table_name` SHALL copy a partitioned
table with its partitions and refuse a materialized view, `42809`, as
Greengage's `COPY` does.

#### Scenario: A table and a copy on the coordinator
- **WHEN** a table is copied with `FORMAT parquet` to a file, and a
  foreign table of the wrapper with no `mpp_execute` reads the file
  with Tessera on and off
- **THEN** the copy reports the table's count of rows, and the foreign
  table returns the table's rows
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A table and a
  copy on the coordinator`

#### Scenario: Placements and options refused
- **WHEN** a table with `mpp_execute 'any'` is read, a table on the
  coordinator whose item begins with `<SEG_DATA_DIR>/` is read, and a
  copy with `FORMAT parquet` names `fill_missing_fields`
- **THEN** the first two raise `22023` and the third `0A000`
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Placements and
  options refused`

### Requirement: A Parquet table on every segment
A foreign table of the wrapper whose `mpp_execute` is `all segments`
SHALL be read on every segment, each reading its own files. Each item
of `files` SHALL name one file of each segment, not a pattern. It SHALL
hold the token `<SEGID>`, which each segment replaces by its number,
and SHALL begin with `/` or with the token `<SEG_DATA_DIR>/`, which
each segment replaces by its data directory. It SHALL hold no other
`<SEG_DATA_DIR>`, no character of a pattern (`*`, `?`, `[`, `\`), and
no part of the path that is `.` or `..`, so that one item names a
different path on each segment; that two paths are not one file, of
two items or through a link, is for the table's owner to keep. An item
that breaks these rules SHALL be refused when a query is planned,
`22023`, and a relative one when it is set. The coordinator SHALL open
no file of such a table: each segment SHALL open its files when its
scan begins, and a file missing there SHALL raise `58P01`, which
reaches the client with the segment that raised it. A segment past the
server's `num_segments` SHALL read none of the table's files. A backend
in utility mode SHALL read the files of its own number, `-1` on the
coordinator, as the core's `COPY` names its file there. `EXPLAIN` SHALL
show the items as the table holds them, `Parquet Paths`, in place of
the counts of files and groups of rows planned.

#### Scenario: Files of each segment
- **WHEN** a table with `mpp_execute 'all segments'` names an item of
  one file a segment, and another names two such items, and they are
  read with Tessera on and off and with GPORCA
- **THEN** they return the rows of every segment's files, each once an
  item, `EXPLAIN` shows the items, and an item that begins with
  `<SEG_DATA_DIR>/` names each segment's own data directory
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Files of each
  segment`

#### Scenario: Items refused
- **WHEN** a table with `mpp_execute 'all segments'` is read whose item
  lacks `<SEGID>`, holds `*` or `[`, a part `..` or `.`, or
  `<SEG_DATA_DIR>` past its start, and an item set is relative
- **THEN** each raises `22023` before any segment reads a file
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Items refused`

#### Scenario: A segment without its file
- **WHEN** a table with `mpp_execute 'all segments'` is read and one
  segment lacks the file of an item, and a table of a server whose
  `num_segments` leaves that segment out is read and analyzed
- **THEN** the first query raises `58P01` from that segment, which
  names the path; the second table returns the rows of the other
  segments' files
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A segment
  without its file`

#### Scenario: A backend in utility mode
- **WHEN** a backend in utility mode on the coordinator copies a query
  with `on_segment`, and reads a table with `mpp_execute 'all
  segments'` over the same path
- **THEN** the copy writes the file numbered `-1` and counts its rows,
  and the table returns them
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A backend in
  utility mode`

### Requirement: Estimates and ANALYZE of a table on every segment
`ANALYZE` of a table whose `mpp_execute` is `all segments` SHALL sample
the rows of every segment's files, as the core samples a distributed
table, and store their count and their statistics on the coordinator.
The planner SHALL take the table's rows from the last `ANALYZE`, and
before the first from the core's estimate of a table it cannot see,
opening no file; it SHALL scale them by the clauses' selectivity, as
the capability `parquet-fdw` says, and count a path's rows on one
segment, as the core counts its tables'.

#### Scenario: Rows after ANALYZE
- **WHEN** a table with `mpp_execute 'all segments'` is planned before
  and after `ANALYZE`
- **THEN** after it the plan's rows equal the rows of all segments'
  files, and `pg_stats` holds the table's columns
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Rows after
  ANALYZE`

### Requirement: COPY to a Parquet file on every segment
`COPY table_name TO 'path'` and `COPY ( query ) TO 'path'` with
`FORMAT parquet` and the option `on_segment` SHALL write on every
segment one file of the rows that the core's `COPY ... ON SEGMENT`
of the same statement writes there, in a file of no rows where it
writes none, to the path with `<SEGID>` and `<SEG_DATA_DIR>` replaced
as for a table on every segment. The option SHALL be taken by its
presence, whatever its value, as the core takes it. A path that breaks
the rules of an item of such a table, or holds a comma or ends with a
space, so that it is one item of `files` as written, SHALL be refused
before any file is written, `22023`; the core refuses only a path
without `<SEGID>`. A relative path SHALL be refused as the core's
`COPY` refuses it, `42602`. A query that changes rows, or whose `WITH`
query does, SHALL be refused, `0A000`: the core's planner gathers the
rows of a change to the coordinator and counts a `WITH` query's change
apart. A plan that reads on a segment a table read on the coordinator,
which the core's plan of such a copy does, SHALL be refused, `0A000`.
The rights to write files SHALL be checked on the coordinator, and
each segment SHALL check its own path, as the capability
`parquet-copy` says for a path. Each segment SHALL replace its file
whole, as `parquet-copy` says; a statement that fails on one segment
SHALL leave the files of the others either as they were or replaced. A
statement that ends without an error SHALL report the sum of the
segments' rows, as the core's `COPY ... ON SEGMENT` reports it.

#### Scenario: A table and a query to every segment
- **WHEN** a table, and a query over it, are copied with
  `FORMAT parquet` and `on_segment` to a path with `<SEGID>`, and a
  table with `mpp_execute 'all segments'` reads the same path
- **THEN** each copy reports its count of rows, and the tables return
  the rows copied
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A table and a
  query to every segment`

#### Scenario: The rows of each segment, as the core's
- **WHEN** a query over a distributed table that names one value of its
  key, a replicated table and a query over it, an aggregate without
  groups, a query with `LIMIT`, a function's rows and a partitioned
  table are copied with `FORMAT parquet` and with `FORMAT csv`, each
  with `on_segment`
- **THEN** each segment's Parquet file holds the rows of its file in
  CSV, and both statements report the same count
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/The rows of each
  segment, as the core's`

#### Scenario: Paths refused
- **WHEN** a copy with `on_segment` names a path without `<SEGID>`, one
  a path with `*`, one a path with a comma, and another a path that is
  a directory on one segment
- **THEN** the first three raise `22023` and write no file; the last
  raises `42809` from that segment, and its path stays a directory
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Paths refused`

#### Scenario: Statements refused
- **WHEN** a query that deletes rows, a query whose `WITH` query
  updates rows and a query over a table read on the coordinator are
  copied with `on_segment`, and a materialized view is copied
- **THEN** the first three raise `0A000` and change no row, and the
  last raises `42809`
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Statements
  refused`

#### Scenario: A copy that fails on one segment
- **WHEN** a copy with `on_segment` over the files of an earlier one
  fails on one segment, `22008`
- **THEN** that segment keeps its earlier file, every other one has its
  earlier file or its new one, and no temporary file is left
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A copy that
  fails on one segment`
