## Why

The Parquet module has two parts. The node, in C, gives PostgreSQL its
batches and its rows. The reader, in Rust, reads the files. They talk
through the C entries of `parquet/tessera_parquet_reader.h`. The
reader decides how a column of a group of rows is read: which window
of 1024 rows, read forward or anew after a gap, which rows it holds.
The node predicts those decisions and keeps a copy of them:

- The rule "a window is read forward, or anew after a gap" is written
  twice, in `ColumnReader::read` and in the node's `window_asked`
  ("As the reader decides"). The node addresses a row by the copy it
  keeps. Were the two to differ, only a count of the rows held would
  stand between that and wrong rows.
- The node keeps, for each column, the reader's window: where it
  starts, where the forward reads ended, which rows it holds, and
  arrays of 1024 values, about 25 kB a column. It turns a batch's rows
  into places among the rows held, through six functions of its own.
- The node chooses between a reader of every row and a reader for the
  rows left by a threshold of 32 rows a run, which follows the
  `parquet` crate's own choice of how to read a selection. The reader
  steers that choice with a trailing skip in `pages.rs`.
- Read a window, then make its values: the same steps are written
  three times, in the node, in the wrapper's rows and in `ANALYZE`.
  The check of a damaged file, a column of fewer rows than its group,
  is written three times too, twice in the node and once in the
  wrapper's rows, beside the reader's own.

The boundary was crossed beside the contract's forecast twice: by the
bytes form, whose node holds references to the reader's arrays, and by
the views of strings, which reached the clauses. A third crossing, of
the pass over the clauses, opened a second entry. The header grew from
14 entries to 25 and `node.c` from 650 lines to 1 808, most of the
growth in the pass, the bytes form and the copy of the window. Of the
eight entries the roadmap holds for this part next, six or seven touch
the node, the header and the reader together as the code stands. By
the rules of contracts, two crossings of one boundary call for a
diagnosis first; the diagnosis found the copies above, and the
maintainer took the rework.

It takes up the roadmap's entries `parquet-reader-boundary` and
`parquet-scan-readers`. The maintainer took it on 2026-12-07, before
`parquet-min-max-statistics`, and chose on 2026-12-08 that the reader
own a whole group of rows, the larger of the two ways weighed. The
change moves the hottest path of the Parquet source, so it comes with
a measurement plan: no ClickBench query may get slower.

## What Changes

- The reader gets an object that reads a group of rows,
  `TessParquetGroup`, one a file, aimed at each group in turn. It owns
  the group's selection, the readers of its columns, the windows they
  read, and every decision of how they are read. It also runs the
  group's skipping by the footer and the dictionaries and its pass over
  the clauses, in steps the node calls until the group is ready.
- The node asks the group for a column of a batch: the batch's rows in
  their window, and which of them to make. It borrows the selection
  once the pass has frozen it, and cuts batches from it as now. The
  group writes their values, their text or their bytes form in the
  batch's order. The node keeps no copy of the reader's window and no
  place among the rows held.
- The node keeps what is PostgreSQL's: the clauses found in the plan
  and the values of their sides, the tests made from them, the
  parallel handing out of groups, the cutting of batches from the
  selection, the batch's arrays, the memory of the text, the
  references of the bytes form, errors, cancels and the injection
  points of the suites, which fire between the group's steps.
- The wrapper's rows and the sample of `ANALYZE` read through the
  same object, so the steps "read, then make" are written once.
- The entries of a reader of a column, of a window's test and of the
  skipping of a group go away when nothing calls them.
- No result, plan, `EXPLAIN`, setting or error of SQL changes, the
  refusal of a group too large to select included. The change sets
  `skip_specs`.
- Three stages, a pull request each: the batches' values first, then
  the pass and the selection, then the contract's rule and the close.
  The design of `parquet-fdw` follows each stage in that stage's pull
  request. Each stage is counted against the base.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None: the source's results, plans, `EXPLAIN`, settings and errors stay
as they are. The design and the contract of `parquet-fdw` change.

## Impact

- `parquet/node.c`, `parquet/scan.c`, `parquet/tessera_parquet.h`,
  `parquet/analyze.c`, `parquet/tessera_parquet_reader.h`: the node,
  the wrapper's rows and `ANALYZE` over the group.
- `crates/tessera-parquet`: a module of the group, its C entries and
  their tests; the reader's entries over a window removed with their
  tests, which move to the group's.
- `test/tessera_parquet_test.c`, `test/sql/parquet.sql`,
  `test/sql/parquet_cancel.sql`: the injection points keep their names
  and their meaning; their expected outputs stay.
- `openspec/specs/parquet-fdw/design.md` and `contract.md`: the
  reading of a group, a rule that its decisions have one owner, and
  the forecast. The design also loses its claim that a top-N sort
  reads behind the forward reader, which no sort does.
- `.github/entry-points.txt` and the map of entries in the design of
  `bounded-rust-calls`: the new entries with their classes, the old
  ones removed.
- `openspec/roadmap.md`: the two entries leave.
- No public header of `include/tessera/`, setting, format or crate of
  another part changes. `datum-arrow` stays as it is. If the
  measurement shows that a batch's rows must be read straight into its
  arrays, which needs a change of that published crate, the work stops
  and this proposal names `datum-arrow` among the modified capabilities
  first; the maintainer allowed its API to change on 2026-12-07.
