# The clauses checked a column at a time, ClickBench, 2026-11-29

The count of the OpenSpec change `parquet-clause-pass`: the Parquet
source's first pass over a group of rows checks its clauses a column at
a time, each later column through a reader for the rows the columns
before it left, where it went window by window, each column through a
reader of every row built anew after the windows it skipped.

- **Sides**: the base, `f15a40e2`, the change's plan over `main`'s code
  ([source-base.txt](source-base.txt)), against four ways, each a
  commit of the change ([source-a.txt](source-a.txt) and the others):
  way A `9dab9c4e`, way C `fe699785`, way D `eb9dc6a3`, way E
  `dfb01abd`, the one kept. The design of the change names each way and
  the cause each was tried for, written down before it was tried.
- **Method**: `cargo clickbench run --mode on --counters --workers 0
  --work-mem 2GB --queries <n>`, pg_pmu's cycles and instructions of the
  backend and the seconds of each reading, Tessera serial with 4 GB of
  hash tables ([count.sh](count.sh)). One worktree switched to each side
  before its runs, each run building and installing the release
  libraries ([machine.txt](machine.txt)); twelve queries on the base,
  then on the way, then again on each: two pairs a query, and a third
  for Q39, Q41, Q42 and Q43 under way E, made by
  [count-3.sh](count-3.sh) after the two, kept as it ran: its opening
  comment is `count.sh`'s, though it makes one pair of four queries.
  Five readings a run after one that warms up.
- **PostgreSQL** 19rc2, built without assertions, at `-O2`, with
  pg_pmu; `hits.parquet`, 100 M rows; the server's settings, the same
  in every run, in [pg_settings.txt](pg_settings.txt), each session's in
  [meta.txt](meta.txt).
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains for all 200
  runs. A run was made only after two checks 10 s apart found no
  process but this agent's and Codex's above 60 per cent of a core; a
  check that fails writes "never quiet" and ends the chain, and no
  runs-*.txt holds such a line ([runs-e.txt](runs-e.txt) and the
  others).

## Result

Way E, end over base, the medians of each run's readings
([cycles-e.txt](cycles-e.txt); every reading of every way in
[times.csv](times.csv)):

- Q23, `MIN(URL)`, `MIN(Title)` and more over `Title LIKE '%Google%'
  AND URL NOT LIKE '%.google.%' AND SearchPhrase <> ''`: cycles 0.359
  and 0.360, 70.6 billion to 25.4; 15.4 s to 5.5.
- Q22, over `URL LIKE '%google%' AND SearchPhrase <> ''`: cycles 0.647
  and 0.646; 4.71 s to 3.04.
- Q37 to Q43, filters on `CounterID` and dates, then `IsRefresh`,
  `DontCountHits` and others: Q37, Q38 and Q40 within 2 per cent in
  both pairs; Q41 1.014 and 1.029, Q43 1.028 and 1.017, and in a third
  pair 1.015 and 0.976; Q42 1.032 and 1.047, 1.019 in a third, its
  instructions 1.000 and 1.004; Q39 1.062, 1.026 and 1.030 in three
  pairs, its instructions 0.7 to 1.2 per cent over, 3.8 to 8.9 million
  cycles of 0.143 billion.
- The controls: Q21, a clause on one column, 1.000 and 1.002, its
  instructions the same; Q24, one clause too, 0.991 and 1.021, the
  second past its spreads of 0.1 and 1.9 per cent, its instructions the
  same. Q1, `COUNT(*)` with no clause, which runs no pass at all, 0.995
  and 0.952, the second past its spreads of 3.6 and 3.3, its
  instructions 2.5 per cent under, as under way D, and 1.3 under and
  over under ways A and C. Its code is the base's; that the machine code
  of `next_batch` beside the pass moves it is likely, the listings of
  ways C and D differing, but not shown.

Of the twelve queries in the first two pairs, controls among them, two
or three take fewer cycles, five to seven the same within 2 per cent,
three or four more; the median change is +0.14 and +0.45 per cent. Q1 is
among the fewer of the second pair and Q24 among its more. Every query
keeps its plan on every side ([plans.txt](plans.txt)) and gives the
answers of Tessera off under way E ([check.txt](check.txt), `cargo
clickbench check --modes on,off --work-mem 2GB --workers 0`).

Q23's clauses alone, `count(*)` under them, take 13.9 s on the base and
4.2 s under way E (`EXPLAIN ANALYZE`,
[clauses-base.txt](diagnosis/clauses-base.txt),
[clauses-end.txt](diagnosis/clauses-end.txt)).

The design's hypotheses, judged on the two pairs it planned: Q23 takes
at most 0.5 of its cycles, as foreseen; Q22 fewer, as foreseen; no query
2 per cent over in both pairs, broken by Q39 and Q42, by 2.6 to 6.2 per
cent, their instructions within 1.2 per cent; and the controls within
their spreads, broken by Q1 and Q24 in the second pair. A third pair
stood for the repeats `docs/measuring.md` asks of cycles that move
without the instructions; the address of the loop's head, which it asks
after them, and a build at `-falign-functions=64`, were not counted. The
design kept way B for a way that breaks a hypothesis. The maintainer
took way D with its excess, then asked for way E; way B was not counted
after it, and is his to ask for. A finding of the roadmap keeps the two
queries.

Against pg_duckdb's cycles in the full count of the same day
(`docs/benchmarks/2026-11-29-clickbench-equal-memory`), Q23 takes 0.73
of them and Q22 0.82, both faster. Those ratios carried into that count
with Q24's of `parquet-forward-gaps` move its geometric mean over 42
queries from 1.41 to about 1.30, an estimate, not a new full count.

## The ways

Each way's table is its `cycles-<way>.txt`:

- **Way A**, the pass a column at a time, every later column through a
  reader for its selection: Q23 0.359, Q22 0.641, but Q38, Q39 and Q41
  to Q43 6.5 to 32 per cent over, their instructions 4.3 to 25.5 per
  cent, Q41 1.305 and 1.320. A profile of Q41
  ([q41-base-top.txt](diagnosis/q41-base-top.txt),
  [q41-end-top.txt](diagnosis/q41-end-top.txt), made by
  [q41-loop.sql](diagnosis/q41-loop.sql)) put the growth in
  `next_batch`, 0.85 to 7.4 per cent of the samples, the most, which
  way C did not yet see, in the making of the readers' selectors,
  `selectors` 4.8 to 6.8 and with the crate's `RowSelection::from` 6.5
  to 9.3, and in skipping rows, 1.2 to 2.4.
- **Way C**, a later column of short runs read through a reader of
  every row: Q41 1.09 and 1.12; Q37 to Q39 and Q41 to Q43 2 to 12 per
  cent over, Q40 0.978 and 1.012; its hypothesis broken. A
  profile of Q43 ([q43-base-top.txt](diagnosis/q43-base-top.txt),
  [q43-c-top.txt](diagnosis/q43-c-top.txt)) doubled `next_batch`'s
  share, 3.4 to 6.8 per cent: the pass inlined into it saved six more
  registers ([next_batch-base.s](diagnosis/next_batch-base.s),
  [next_batch-c.s](diagnosis/next_batch-c.s)).
- **Way D**, the pass out of line, `next_batch` without the saves
  ([next_batch-d.s](diagnosis/next_batch-d.s)): Q37 to Q39 and Q41 to
  Q43 1.8 to 9.8 per cent over, Q40 1.000 and 0.999; its hypothesis
  broken. Q38 and Q41 a little under way C, Q43 1.065 and 1.098 against
  1.099 and 1.084: the saves were gone, but no count showed their cost
  apart. The selections' shapes, counted by DuckDB over the file's row
  numbers ([summary.txt](shapes/summary.txt), each query's SQL and
  output beside it), put the rest in the columns after `IsRefresh = 0`
  in the three groups the queries read: some 722 000 rows left in some
  26 000 runs, 28.4 rows of the windows they lie in a run, 54 of the
  groups', which way C's rule averaged.
- **Way E**, the runs set against the rows of the windows read: the
  result above. By the same shapes its rule reads those columns through
  a reader of every row in all three groups, and keeps Q23's later
  columns on readers for their selections in all its 218 groups, 285
  rows of the windows a run, and Q22's in 216 of 217, 232.
