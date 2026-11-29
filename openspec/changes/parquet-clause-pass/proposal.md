## Why

The Parquet source checks the clauses it takes in a first pass over a
group of rows, before it publishes the group's rows. The pass goes
window by window, a window being 1024 rows, and on each window checks
the clauses in the order of their columns; a window where no row passes
the clauses so far stops early, and the columns of the clauses after
are not read there. Each column of a clause is read through a reader of
every row of the group.

A reader goes forward over its column and keeps the dictionary page and
the data page it decompressed last. A window after windows it skipped
comes after a gap that holds selected rows, since every row is selected
for such a reader, so the reader is built anew from that window: it
decompresses the column's dictionary page and the page under the window
again, though it held both a window or two before, walks the headers of
the pages before the window again, and decodes the rows of the window's
page before it to skip them. Where the first clause leaves rows in many
windows apart, the later columns are decompressed many times over.

ClickBench's Q23 checks `Title LIKE '%Google%' AND URL NOT LIKE
'%.google.%' AND SearchPhrase <> ''`. Its clauses alone take 13.9 s
with Tessera under `EXPLAIN ANALYZE`, of Q23's 15.4 s; each alone
takes 2.8, 2.6 and 0.7 s. `Title`'s clause leaves 37 368 of the 100
million rows, spread over many of the some 97 700 windows, at most 38
per cent of them. A probe that reads every clause column in each
window, so that no reader is built anew, takes the clauses to 6.2 s and
Q23 to 7.5 s, against pg_duckdb's 7.3 s for the whole query.

It takes up the finding of "Not placed" on the clause pass. It is work
on speed, so it comes as a change with a measurement plan.

## What Changes

- The first pass checks the clauses a column at a time over the group.
  The first column of the clauses is read for every row; each column
  after it through a reader made for the rows the clauses before it
  left. That reader reads forward only the windows that hold such a
  row, goes on past the windows that hold none, and passes the pages
  that hold none without decompressing them. The clauses of one column
  are checked on one read of it, as now.
- The pass stops at the first column that leaves no row, as a window
  stops now.
- No result changes: the group's selection is the same rows, which the
  SQL suites compare with heap tables of the same rows.
- The design of `parquet-fdw` describes the pass so.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None: the source's results, plans, `EXPLAIN` and settings stay as they
are. The change sets `skip_specs`.

## Impact

- `parquet/node.c`: the first pass, `select_rows`; `parquet/scan.c` and
  `parquet/tessera_parquet.h`: the scan's making of a reader of a column
  for a selection, in a context of the pass's own.
- `test/sql/parquet.sql` and its expected output: a case of clauses on
  several columns whose first leaves rows in some windows only.
- `openspec/specs/parquet-fdw/design.md`: the two passes over a group.
- `openspec/specs/parquet-fdw/contract.md`: its forecast's entry of
  when a reader is built anew names the scan's making of a reader.
- No public header, setting, format, dependency or C entry of the
  reader changes under way A of the design. Way B, counted only if way
  A breaks a hypothesis, would add a parameter to the reader's making,
  a C entry, and change the page reader's construction: a deviation of
  the forecast, said so if it is taken.
