## Context

A scan of the Parquet source reads a group of rows in two passes. The
first reads the columns of the clauses the source checks, for every row
of the group, and makes the group's selection, a bit a row. The second
reads the columns the scan outputs, each through a `ColumnReader` made
for that selection, window by window as the consumer above asks for
them. A window is 1024 rows; the source asks a column only for the
windows that hold a selected row, and a consumer above, such as a clause
the core checks or a top-N sort, may pass over more.

`ColumnReader::read` reads a window forward, through its forward reader,
when the window starts at or after the end of the last window read
forward; otherwise, behind, through a reader of its own for the rows
asked. The forward reader reads arrays of 1024 selected rows and keeps
the rows past the window in a list of its own for the next window. When
the window does not start where the last ended, it is dropped with that
list and built anew from the window, which passes the gap's pages
without decompressing them.

```
 group:   |w0|w1|w2|w3|w4|w5|w6|w7|   * a selected row
             *        *     *
 asked:      w1       w4    w6
 now:     w1 builds, reads *,*,*; w4 builds, reads *,*; w6 builds, reads *
 after:   w1 builds, reads *,*,*; w4 and w6 take the rows read before
```

## Goals / Non-Goals

**Goals:**

- Each page of a column read forward is decompressed once a group
  where the gaps hold no selected row.
- The rows of every window stay as they are.

**Non-Goals:**

- A gap that holds selected rows, as a clause above the scan leaves:
  the reader is still built anew there and drops what it read ahead.
  The design's reason, not to decode the gap's rows, holds for it.
- The time of the clauses themselves: Q23's 13.9 s for its clauses
  alone against pg_duckdb's 7.3 s for the whole query.
- TessAgg's choice for Q23's grouping: the core's sorted plan wins a
  tie of costs on an estimate of 867 rows, and the grouping takes 5 ms.

## Decisions

### The gap is the selected rows passed over

The forward reader is built anew only when the rows from the end of the
last forward window to the window's start hold a selected row of the
reader's selection, counted over the selection's words. With none there,
the forward reader's next selected row is the window's first, and the
rows it holds past its last window are the window's.

The C side keeps its mirror of the choice between forward and behind,
a window at or after the end of the last forward window, and its check
that a forward read gives every selected row of the window: neither
changes, as the choice does not.

Refused:

- **Arrays as long as a window's selected rows.** A forward read would
  read no further than its window, so a new reader would read no row
  twice, but each new reader still decodes the dictionary and
  decompresses the page under the window's start again, and a dense
  selection would read in arrays of a few rows.
- **Read and drop the rows of every gap.** It decodes the rows of a gap
  that holds selected rows no one asked for, which the design refuses.

### The count of decompressions in a test

The test counts the streams the page reader decompresses, the counter
the tests of the pages already keep, made visible to the crate's tests.
It reads a chunk of 120 pages of 50 rows, plain and compressed by
Snappy, with a selected row in 20 pages, window by window where a
window holds one, and asserts at most 20 decompressions; the base
decompresses 210. A second sequence on a small array size reads forward,
then a window behind, then forward again past its list of rows read
ahead into a new array, then a window past the last selected row.

## Measurement plan

- **Counts**: pg_pmu, cycles deciding, instructions beside, of
  ClickBench's queries over `hits.parquet`, 100 million rows, on
  PostgreSQL 19 release with pg_pmu: `cargo clickbench run --mode on
  --counters --workers 0 --work-mem 2GB`, Tessera serial.
- **Sides**: the base is the proposal's commit, the code of `main`; the
  end is the commit of the change. One worktree switched to each side by
  `git switch` before each run, a run ending if the switch fails; each
  run builds and installs the release libraries.
- **Order**: two pairs a query, base then end, each run's medians over
  all its readings.
- **Queries**: Q23, the target, two readings a run, as a reading of the
  base takes 52 s and the warm-up one more within the run's deadline of
  300 s. Q22 and Q24, a `LIKE` on `URL` with output columns, and Q37 to
  Q43, filters on `CounterID` and dates with output columns, five
  readings. Q1 and Q21, which read no output column after a selection,
  as controls.
- **Machine**: checked quiet before each run, no process past 60 per
  cent of a core; on mains.
- **Answers**: after the counts, `cargo clickbench check` of the same
  queries on the end, Tessera on against Tessera off, `--work-mem 2GB
  --workers 0`.
- **Times**: the seconds of the same readings beside the cycles, so that
  a query called faster is faster in time too.
- **Hypotheses**:
  - Q23 takes fewer than half its cycles, near the cycles of its
    clauses alone.
  - No query takes 2 per cent more cycles than its base in both pairs;
    the controls stay within their spread.
- **Report**: `docs/benchmarks/2026-11-29-parquet-forward-gaps`, with
  every reading, the plans, the settings and the sources' hashes.

## Risks / Trade-offs

- [A gap's count of selected rows walks the selection's words for each
  window asked forward past a gap] → a word for 64 rows, at most the
  group's words, against the decompression of a page it saves.
- [A forward reader kept over a long gap holds the arrays it read ahead
  for the rest of the group] → they were held before until the next
  window asked; now they are used by it.
