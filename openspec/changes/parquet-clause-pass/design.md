## Context

The first pass over a group, `select_rows` of `parquet/node.c`, reads
the columns of the clauses the source checks and makes the group's
selection, a bit a row; the second pass reads the columns the scan
outputs for that selection. The first pass now goes a window at a time:

```
 for each window of the group:
     for each column of the clauses, in the order of the columns:
         stop if no row of the window is left
         read the window from the column's reader of every row
         check the column's clauses on its values
```

A column's reader reads forward and keeps its arrays, the dictionary
page and the page under its window. A window asked past windows it was
not asked for is read after a gap; where the gap holds selected rows,
the reader is built anew from the window, as it cannot skip rows of its
selection without decoding them. A reader of every row has every row
of a gap selected, so each window of a later column asked past skipped
windows builds its reader anew and decompresses the dictionary page and
the page under the window again.

The reader's `tess_parquet_read` gives every selected row of a window
read forward, and its mask over the window; `tess_parquet_window_test`
writes a bit for each row the window holds, in their order. Both stay.

## Goals / Non-Goals

**Goals:**

- Each page of a column of the clauses whose rows left run long, 32
  rows or more on average over the windows that hold such a row, is
  decompressed at most once a group, and a page that holds no such row
  is not decompressed. A column whose rows left run shorter is read as
  the window-major pass read it (ways C and E): a reader of every row,
  built anew after each gap of empty windows, which decompresses the
  pages of every window it reads.
- The group's selection is the rows it is now.

**Non-Goals:**

- The order of the clauses: they stay in the order of their columns,
  not of their selectivity.
- The second pass and the readers of the output columns.
- A gap with selected rows past a consumer above the scan.

## Decisions

### A column at a time over the group

```
 selection = every row of the group
 for each column of the clauses, in the order of the columns:
     stop if the selection holds no row
     the first column: a reader of every row, every window read
     a later one: a reader for the selection, the windows it holds read
     check the column's clauses on each window read, the selection's
       rows of the window that fail them cleared
```

A later column's reader is made for the selection as the columns before
it left it: a copy, which the reader keeps. The selection changes as
that column is checked, but only at the rows the reader read, so the
reader's copy and the selection agree on every window still to come.
The reader is asked only for the windows that hold a selected row: a
window past windows that hold none follows a gap with no selected row,
where the reader goes on; a page under no selected row is passed
without decompressing it, by the crate's skip of a selector that covers
it. A later column of short runs is read otherwise, as way C below
says.

Each column's reader lives in a memory context of its own, a child of
the group's, deleted when its column is checked, so that the pass holds
one reader's pages at a time where it held every clause column's. A
reader reads arrays of 1024 selected rows, so over a sparse selection
one read may take the rows of the rest of the group and hold the pages
they lie in, at most the column's chunk of the group, as the readers of
the output columns do.

The check of an interrupt stays in each column's loop over its windows,
and the injection point `tessera-parquet-window` after each window read,
so that a query is cancelled within any column's pass.

A forward read holds every selected row of its window; the count of
rows it gives is checked against the selection's rows of the window, as
the reads of the output columns are checked, and a read that holds
fewer is a damaged file.

Refused:

- **Every clause column read in each window** (the probe). It keeps the
  window-major pass and builds no reader anew, but decodes and
  decompresses every later column whole, whatever the clauses before it
  leave.
- **A dictionary page kept across the readers built anew.** It saves the
  dictionary and not the page under each window, and holds a page of
  each column across its windows.

### The tests' bits put back in the window's places

`tess_parquet_window_test` writes a bit for each row the window holds,
in their order. For a window of a reader of every row these are the
window's rows; for a later column's window they are the selected rows
of the window. The node puts each bit back at its row's place in the
window by the mask the read gave, so that the C entries keep their
contracts.

### How a later column's reader reads its selection

The crate reads a selection either by selectors, a run of rows read or
skipped at a time, which can skip a whole page, or by a mask, which
decodes every row of a batch's span and keeps the selected ones. The
readers of the output columns are made to take selectors. The ways for
a later column of the clauses, in the order they were tried:

- **Way A: selectors**, as the readers of the output columns. No change
  of the reader.
- **Way B: the crate's own choice**: a mask where the selection's runs
  are shorter than 32 rows on average, selectors otherwise. It needs a
  reader made without the trailing skip that forces selectors, a
  parameter of the reader's making that only the pass's readers take,
  so a change of a C entry and of the page reader's construction. A
  mask decodes every row of a batch's span, a long skip inside it too,
  so where short runs come before a long gap it decompresses pages
  under no selected row, which gives up this design's second goal for
  such a column.
- **Way C: by the selection's runs**, tried after way A broke the third
  hypothesis on Q38, Q39 and Q41 to Q43, 7 to 32 per cent more cycles,
  as many more instructions. A profile of Q41 put the growth in the
  making of the readers' selectors (`selectors` and the crate's
  `RowSelection::from`, 4.8 per cent of the base's samples, 6.8 of the
  end's) and in skipping rows (`RleDecoder::skip`, 1.2 and 2.4): after
  `IsRefresh = 0` and `TraficSourceID IN (-1, 6)` the selection is dense
  and in short runs, which a reader for it makes and skips a run at a
  time. A later column whose selection's runs, selected and skipped,
  average fewer than 32 rows, the crate's own threshold for a mask, is
  read as the window-major pass read it: through a reader of every row,
  for the windows that hold a selected row, where a gap of empty windows
  builds the reader anew; a column whose runs are longer is read through
  a reader for its selection. Hypothesis: Q37 to Q43 within 2 per cent
  of the base, Q23 and Q22 as under way A. It changes no C entry, and
  keeps no selectors where a mask would be chosen, which is why it is
  tried before way B.

- **Way D: the pass out of line**, tried after way C's count left Q37
  to Q43 2 to 12 per cent over the base, Q41 from 31 to 9 and 12. A
  profile of Q43 doubled the share of `next_batch`, the second pass,
  from 3.4 to 6.8 per cent, though its work is the base's: the compiler
  inlines `select_rows` into it, and its loops of counted bits make
  `next_batch` save six more registers and allocate its registers
  anew, on the path of every batch. `select_rows` runs once a group, so
  it is kept out of line. Hypothesis: `next_batch`'s machine code as
  the base's, and Q37 to Q43 within 2 per cent of the base.

- **Way E: the runs over the windows read**, tried after way D's count
  left Q37 to Q43 2 to 10 per cent over the base, Q41 7 and 9. The
  selections' shapes, counted by DuckDB over the file's row numbers,
  put the rest in the columns after `IsRefresh = 0` in the three groups
  those
  queries read: some 722 000 rows left in some 26 000 runs, 28 rows a
  run inside the block of `CounterID = 62`, but 50 over the whole
  group, whose long skip past the block way C's rule averages in. Way E
  sets the runs against the rows of the windows that hold a row left,
  the windows the column reads, in place of the group's. Hypothesis:
  Q37 to Q43 within 2 per cent of the base; Q22 and Q23, whose later
  columns have some 500 rows of such windows a run, as under way D.

Way A was to be kept unless its counts broke the hypotheses below on a
query whose later columns take a dense and scattered selection, Q37 to
Q43, and way B counted then. They broke them, and each count after
pointed to a cause of its own, which ways C, D and E took in turn, each
written down before it was tried: way C the selectors of short runs,
way D the registers of `next_batch`, way E the average over the whole
group. Way B, which keeps the selectors' making and changes a C entry,
was not counted; it stays a way should way E break a hypothesis.

Ways C and E have a cost of their own: a column read through a reader
of every row builds it anew after each gap of windows with no selected
row, as the window-major pass did, so a selection gathered in some
windows and in short runs inside them is read no better than before.
The rule averages the runs over the windows that hold a selected row,
so such a column takes it, and a group of fewer than 32 rows always
does.

## Measurement plan

- **Counts**: pg_pmu, cycles deciding, instructions beside, and the
  seconds of the same readings, of ClickBench's queries over
  `hits.parquet`, 100 million rows, on PostgreSQL 19 release with
  pg_pmu: `cargo clickbench run --mode on --counters --workers 0
  --work-mem 2GB`, Tessera serial.
- **Sides**: the base is the proposal's commit, the code of `main`; the
  end is the commit of the pass. One worktree switched to each side by
  `git switch` before its runs, the runs ending if it fails; each run
  builds and installs the release libraries.
- **Order**: the set of queries on the base, then on the end, then
  again on each: two pairs a query, each run's medians over all its
  readings.
- **Queries**: Q23 and Q22, whose later clause columns are read past
  skipped windows; Q37 to Q43, whose later clause columns read the rows
  that `CounterID`, `EventDate` and the other clauses before them
  leave; Q1, Q21 and Q24, whose one clause or none the pass reads as
  now, as controls. Five readings a run; each run is one query, within
  the five minutes of `docs/measuring.md`.
- **Shapes**: for each clause column of Q22, Q23 and Q37 to Q43, the
  rows the columns before it leave and the count of their runs,
  counted by DuckDB over the file's row numbers, so that a hypothesis
  on dense or sparse selections rests on a known shape.
- **Machine**: a run is made only after a check that no process but
  this agent's and Codex's takes more than 60 per cent of a core, two
  checks 10 s apart, within 20 minutes; on mains.
- **Answers**: after the counts, `cargo clickbench check` of the same
  queries on the end, Tessera on against Tessera off.
- **Hypotheses**:
  - Q23 takes at most 0.5 of its cycles, as the probe that reads every
    clause column in each window took 0.49 of its time: the pass must
    not lose to the way it refuses.
  - Q22 takes fewer cycles.
  - No query takes 2 per cent more cycles than its base in both pairs;
    the controls stay within their spread.
- **Report**: `docs/benchmarks/2026-11-29-parquet-clause-pass`, with
  every reading, the plans, the settings and the sources' hashes, and
  `EXPLAIN ANALYZE` of Q23's clauses alone on both sides.

## Risks / Trade-offs

- [A selection of many short runs makes the crate skip rows a run at a
  time, which over strings walks each value's length] → Q37 to Q43
  count it; way C reads such a selection as the window-major pass did,
  way B by a mask.
- [The first column is read whole, as now, whatever its selectivity]
  → the order of the columns is not this change's.
- [A copy of the selection a later column] → a word for 64 rows, 55 kB
  for a group of 442 467 rows.
