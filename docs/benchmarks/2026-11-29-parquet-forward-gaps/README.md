# The forward reader past empty gaps, ClickBench, 2026-11-29

The count of the OpenSpec change `parquet-forward-gaps`: the Parquet
source's forward reader of an output column goes on past windows with
no selected row, where it was built anew after each of them and read
again the rows it had read ahead.

- **Sides**: the base, `2856c1b3`, the change's proposal over `main`
  ([source-base.txt](source-base.txt)); the end, `9849196d`, the
  change's code ([source-end.txt](source-end.txt)). Only the library of
  the Parquet source differs between them.
- **Method**: `cargo clickbench run --mode on --counters --workers 0
  --work-mem 2GB --queries <n>`, pg_pmu's cycles and instructions of
  the backend and the seconds of each reading, Tessera serial with 4 GB
  of hash tables ([count.sh](count.sh)). One worktree switched to each
  side before its runs, each run building and installing the release
  libraries ([machine.txt](machine.txt)); the twelve queries on the
  base, then on the end, then again on each: two pairs a query. Five
  readings a run after one that warms up, two for Q23, whose reading on
  the base takes 49 s within the run's deadline of 300 s.
- **PostgreSQL** 19rc2, built without assertions, at `-O2`, with
  pg_pmu; `hits.parquet`, 100 M rows; the server's settings, the same
  in every run, in [pg_settings.txt](pg_settings.txt), each session's in
  [meta.txt](meta.txt).
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains. Before each run
  a check waited until no process but this agent's and Codex's took
  more than 60 per cent of a core, two checks 10 s apart, for 20
  minutes at most. Before the base's first runs of Q22 and Q24 it did
  not pass, Spotlight's `spotlightknowledged` taking a core
  ([runs.txt](runs.txt)), and the runs went on. Q22 and Q24 took a
  third pair, each run of it made only past a passed check
  ([count-3.sh](count-3.sh)).

## Result

The medians of each run's readings, end over base, in both pairs
([cycles.txt](cycles.txt); every reading in [times.csv](times.csv)):

- Q23, `SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT
  UserID)` over the rows of `Title LIKE '%Google%' AND URL NOT LIKE
  '%.google.%' AND SearchPhrase <> ''`: cycles 0.315, 223.1 billion to
  70.3; instructions 0.331; 48.9 s to 15.3.
- Q22, `SearchPhrase, MIN(URL), COUNT(*)` over `URL LIKE '%google%' AND
  SearchPhrase <> ''`: cycles 0.696, 0.695 and, in the third pair,
  0.692; 6.73 s to 4.68.
- Q24, `SELECT *` over `URL LIKE '%google%'`, sorted by `EventTime`, 10
  rows: cycles 0.491, 0.491 and 0.489; 7.29 s to 3.58.
- Q37 to Q43, filters on `CounterID` and dates with output columns:
  cycles 0.983 to 1.022, no query past 1.02 in both pairs; their
  instructions within 0.8 per cent.
- The controls, which read no output column after a selection: Q21
  0.999 and 0.997; Q1 1.031 and 1.012, its instructions the same, the
  base's first run spread over 13.7 per cent.

Of the twelve queries, three take fewer cycles, Q23, Q22 and Q24, nine
the same within their spreads, and none more; the median change of
cycles over the twelve is -0.39 per cent in the first pair and -0.46
in the second.

The design's hypotheses, judged: Q23 takes fewer than half its cycles.
Whether it comes near its clauses alone is judged by time, not by
cycles, as the clauses alone were timed and not counted: 15.4 s under
`EXPLAIN ANALYZE` on the end, its clauses alone 13.9 s
([diagnosis](#diagnosis)). No query takes 2 per cent more cycles in
both pairs, and the controls stay within their spreads.

Every query keeps its plan on both sides ([plans.txt](plans.txt)), and
gives the answers of Tessera off on the end ([check.txt](check.txt),
`cargo clickbench check --modes on,off --work-mem 2GB --workers 0`).
Tessera off takes 30.0 s for Q23: the base was slower than the core.

Against pg_duckdb's cycles in the full count of the same day
(`docs/benchmarks/2026-11-29-clickbench-equal-memory`), Q23 goes from
6.39 times to 2.01, Q22 from 1.83 to 1.27, and Q24 from 1.08 to 0.53.
Those three ratios carried into that count move its geometric mean over
42 queries from 1.41 to about 1.34, an estimate, not a new full count.

## Diagnosis

The files under [diagnosis](diagnosis), each with the SQL that made it:

- [q23-base.txt](diagnosis/q23-base.txt): `EXPLAIN (ANALYZE, VERBOSE)`
  of Q23 on the base's code, as `main` at `324dd5d3` built it, whose
  code the base keeps unchanged: 52.4 s, all in the scan, which passes
  7 128 rows where the planner estimates 867; the core's sort and
  grouping above it take about 6 ms.
- [q23-base-profile.txt](diagnosis/q23-base-profile.txt): a profile
  of that backend, macOS `sample`, 10 s: the decompression of Snappy on
  top of the stack in 6 028 samples of the 7 630 of the executor's
  chain, most of it under the reads of the output columns.
- [q23-end.txt](diagnosis/q23-end.txt) and
  [clauses-end.txt](diagnosis/clauses-end.txt): Q23 on the end, 15.4 s,
  and its clauses alone with `count(*)`, 13.9 s.
- [tie.txt](diagnosis/tie.txt): `EXPLAIN` of Q23's grouping with parts
  of its aggregates, with the core's sort on and off, on the end, whose
  planner is the base's. Without `COUNT(DISTINCT)` TessAgg's path costs
  less than the core's sorted one by less than 1 per cent and loses with
  the sort on; with it, TessAgg is not chosen even with the sort off,
  where its path may carry the disabled sort of the core's path it
  stands in for: which it is, these plans do not show.
- [clauses-split.txt](diagnosis/clauses-split.txt): Q23's clauses one
  at a time and in pairs on the end, each alone 2.8, 2.6 and 0.7 s, two
  of them 7.5 and 9.1 s; [clauses-probe.txt](diagnosis/clauses-probe.txt):
  the same on a probe never merged that reads every clause column in
  each window ([clauses-probe.diff](diagnosis/clauses-probe.diff)), the
  three clauses 6.2 s and Q23 7.5 s.
