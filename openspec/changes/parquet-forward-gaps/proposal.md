## Why

The Parquet source reads a column a scan outputs window by window, a
window being 1024 rows of a group of rows. A column read forward keeps
one reader of the `parquet` crate over the group, its **forward
reader**, so that each page of the column is decompressed once a group,
as the part's design promises. The reader reads the group's selected
rows in arrays of 1024 selected rows, so it may read past the window it
is asked for and keeps those rows for the next window.

A window asked past windows no one asked for is read after a **gap**:
the reader is built anew from that window, so as not to decode the rows
of the gap. The source asks an output column only for the windows that
hold a selected row. Where the clauses the source checks pass few rows,
each window it asks comes after a gap that holds no selected row, and
each new reader reads again the rows the last one read past its window.
For a group with n selected rows in n windows, the pages that hold them
are decompressed about n(n+1)/2 times, not n.

ClickBench's Q23 passes 7 128 of its 100 million rows, some 31 a group
of 442 467, through `Title LIKE '%Google%' AND URL NOT LIKE
'%.google.%' AND SearchPhrase <> ''`, and outputs `MIN(URL)`,
`MIN(Title)` and `UserID`. It takes 52.4 s with Tessera (`EXPLAIN
ANALYZE`, PostgreSQL 19), 6.39 times pg_duckdb's cycles, the most of any
query. All of it is in the scan; the core's sort and grouping above take
5 ms. A profile of the backend puts 80 per cent of the time in the
decompression of Snappy, 72 per cent of all under the reads of the
output columns. The same clauses with `count(*)`, no output column,
take 13.9 s. A test of the reader over a chunk of 120 pages with a
selected row in 20 of them decompresses 210 pages where 20 hold the
rows.

It replaces the roadmap's entry `agg-q23-grouping`, which took the
grouping for the cause. It is work on speed, so it comes as a change
with a measurement plan.

## What Changes

- The forward reader is built anew after a gap only when the gap holds
  a selected row. Past windows with none it goes on: it has no row of
  them to read, and the rows it read past its last window are the next
  window's.
- No result changes: the reader gives the same rows of each window,
  which its property test of windows read forward, passed over and read
  again checks.
- The design of `parquet-fdw` says what a gap is now.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None: the source's results, plans, `EXPLAIN` and settings stay as they
are. The change sets `skip_specs`.

## Impact

- `crates/tessera-parquet/src/reader.rs`: the forward read after a gap,
  and its documentation; `crates/tessera-parquet/src/reader/tests.rs`;
  the test counter of decompressions in
  `crates/tessera-parquet/src/pages/tests.rs` visible to the crate's
  tests.
- `openspec/specs/parquet-fdw/design.md`: the forward reader's gap.
- No public header, setting, format, dependency or SQL suite's result
  changes. The C side of the scan, `parquet/node.c` and
  `parquet/scan.c`, keeps its code.
