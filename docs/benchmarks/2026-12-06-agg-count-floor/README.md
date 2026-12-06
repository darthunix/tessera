# A top-N by count past a floor, `agg-count-floor`, 2026-12-06

The count of the OpenSpec change `agg-count-floor`. Under `ORDER BY
count(*) DESC LIMIT n`, `TessAgg` may now read its input twice: a
first pass adds each row's hash to a filter of counts and counts a
sample of the keys, whose n-th greatest count is a floor; the second
groups only the rows the filter does not put below it. The count asked
where the node switches and what it gains, and whether a query that
does not switch loses anything. Cycles decide, by the maintainer's
rule; instructions stand beside them.

- **Tessera**, release builds. The base is `41a14d39`,
  "regexp-case-insensitive 4.1: the change closed", `main` at the
  branch's point, in a worktree of its own. The branch was counted at
  `34229cca`, "agg-count-floor 5.3: the places of a hash pinned to the
  layout", then with each try on its worktree, and the build kept,
  `262ee729`'s code, "agg-count-floor 6.1: the count, and the costs it
  found", again against the base in one session. The commits after it,
  to `b5d4af4e`, which the families and the machine code took, refuse
  keys computed from strings, which no query counted has, name the
  filter in `EXPLAIN`, and hand the asks of the filters' blocks the
  offset their hashes take. The branch was then rebased onto `main`,
  whose new commits touch the random queries, contracts and the
  roadmap alone; the ids here are those the runs measured, and on the
  rebased branch `34229cca` is `1152913e`, `262ee729` is `3ca146de`
  and `b5d4af4e` is `c1b5aa80`, the same code.
- **pg_duckdb** 1.2.0 in the same server, one thread of DuckDB, its
  `duckdb.max_memory` of 4 GB.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu
  (`~/git/tessera-duckdb/target/pg19`); `hits.parquet`, 100 M rows.
- **Method**: as the count of
  [2026-12-03](../2026-12-03-clickbench-equal-memory/README.md):
  `cargo clickbench run --mode <on|duckdb> --counters --tries 5
  --workers 0 --work-mem 2GB --queries <n>`, one query a run, the
  medians of the five readings each run keeps after its own that warms
  up, Q34 and Q35 one reading each; the base, the branch and pg_duckdb
  in turns, a quiet check before each run
  ([chain.sh](clickbench/chain.sh), [final.sh](clickbench/final.sh),
  kept as they ran; audiomxd, which held three quarters of a core all
  day, was let through it). Every run ended well, as
  [runs.txt](clickbench/runs.txt) and
  [runs-final.txt](clickbench/runs-final.txt) show; the runs of the
  tries are named in [tries.txt](clickbench/tries.txt). The final
  session ran the branch's worktree with the tries kept, not yet
  committed, which `runs-final.txt` heads with the commit below them,
  `34229cca`; they were committed after it as `262ee729`.
- **Step 1**, the cost of a pass, counted before the node's code
  ([step1](step1)): the scans of each query's keys alone, made into
  values, against the query in one pass
  ([keyscan/summary.txt](step1/keyscan/summary.txt), the queries in
  [queries-clickbench-GgpANp.txt](step1/queries-clickbench-GgpANp.txt),
  Q34's and Q36's from the count of 2026-12-03, 56.66 and 13.14 G);
  and the filters' add and probe a row, `tessera-bench --bench
  count_filters`, which runs the filters on both sides
  ([filters-compare-McwaTc.txt](step1/filters-compare-McwaTc.txt)).
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains for every run,
  run at the maintainer's request, the other sessions of the machine
  told and quiet.

## The first count

Billions of cycles, the branch over the base and over pg_duckdb, lower
is better ([cycles.txt](clickbench/cycles.txt), with the instructions
and the runs' ids):

- Where the node does not switch, Q9 to Q15, Q17, Q19, Q34 to Q41:
  0.989 to 1.015 of the base's cycles, the instructions within 0.3 per
  cent but for the two smallest queries, Q39 by 1.4 per cent and Q41
  by 0.5, of 0.57 G, whose readings spread by a per cent.
- Q33, grouped by `WatchID` and `ClientIP`: 67.34 against 27.95, 0.415;
  0.857 of pg_duckdb's.
- Q16, by `UserID`: 11.26 against 10.91, 0.969.
- Q31 and Q32, by integers under `SearchPhrase <> ''`: 1.324 and 1.178,
  a loss.
- Q36, by `ClientIP` and three expressions of it: 1.004, one pass.

[explain.txt](clickbench/explain.txt) holds the plans of the five
under `EXPLAIN (ANALYZE, VERBOSE)`, and
[profiles.txt](clickbench/profiles.txt)
where their time went.

## The tries

[tries.txt](clickbench/tries.txt) holds each hypothesis as it was
written before its run, its runs and its result:

- **A**, kept: the node's walks of the selected rows made plain loops,
  and one filter where the table at the switch foretells a floor of 1;
  Q16 10.91 to 8.39, Q33 27.95 to 23.79.
- **B**, refused: counters of 8 MB in place of 32; Q16 3 per cent
  fewer cycles, but the counters would answer a floor of 255 over a
  quarter of the rows.
- **C**, kept: no passes where a clause below the node reads a column
  of variable length; Q31 and Q32 read once, as before.
- **D**, refused: a bar of a group in 16 rows in place of 8; Q36
  switched and took 1.12 times the base's cycles, its floor of 2250
  taken by the counters as 255.

## The build kept

Base and branch again in one session
([cycles.txt](clickbench/cycles.txt), its second part):

- Q16: 11.32 against 8.39, 0.741; pg_duckdb 6.83.
- Q33: 61.25 against 23.86, 0.390; pg_duckdb 32.62.
- Q31 and Q32: 1.003 and 1.000, one pass.
- Q36: 1.036, then 1.001 and 1.011 in two rounds more, one pass, its
  instructions 0.2 per cent above the base's.

The base's Q33 took 67.34 in the first session and 61.25 in the
second: a table of 12.92 GB moves with the memory it is given.

## The families of grouping

`cargo ab measure --base 41a14d39 --counters` over `bench/pg`'s
families of grouping, `wordkey`, `anyagg`, `anykey` and `aggfold`, on
PostgreSQL 19 with a bench cluster of its own on port 5491, one round
a side, a family a run under a deadline of 300 s, after a quiet check
([ab-chain.sh](family/ab-chain.sh), [ab-chain2.sh](family/ab-chain2.sh),
[ab-chain3.sh](family/ab-chain3.sh); [runs.txt](family/runs.txt)). The
first chain took the worktree as the candidate, and the documents
edited meanwhile made it build again within `aggfold`'s deadline; the
later runs took the branch's commit `b5d4af4e`, the same code.
`aggfold` passed the deadline twice more at that commit, at its 31
repetitions and at 11, its two sides together taking more than five
minutes, and was then run in two halves of its cases. A case
is flagged past 1 per cent by its minimum and its median beyond the
control. None of these groupings sorts by a count under a bound, so
the node's only work is a check of its phase once a batch.

- **Cycles**: `wordkey` flagged none slower
  ([report](family/wordkey-cycles-ab-1v1VXz.md)); `anyagg` 12 cases
  slower by 1.7 to 6.9 per cent in one run, among them plain
  aggregations the passes never reach, and 3 in the next, by 1.3 to
  3.9, `g_sum_numeric` the one flagged in both
  ([1](family/anyagg-cycles-ab-WG6TSF.md),
  [2](family/anyagg-cycles-ab-LXA9mG.md)); `anykey` 2 slower and 2
  faster in each of two runs, `any_numeric` flagged in both, its
  median 1.001 and 1.016
  ([1](family/anykey-cycles-ab-jdm9kN.md),
  [2](family/anykey-cycles-ab-yVJkLC.md)); `aggfold`, in two halves of
  its cases, 7 slower by 1.2 to 2.9 per cent and 6 faster
  ([1](family/aggfold-cycles-ab-ivyNhU.md),
  [2](family/aggfold-cycles-ab-eVZ1oZ.md)).
- **Instructions**, where cycles flagged: no case of `anyagg`,
  `anykey` or `aggfold` moved past 1 per cent; `any_numeric` 1.001
  ([anyagg](family/anyagg-instructions-ab-N1Se8G.md),
  [anykey](family/anykey-instructions-ab-KGle4H.md),
  [aggfold 1](family/aggfold-instructions-ab-eeV44f.md),
  [aggfold 2](family/aggfold-instructions-ab-FkuozG.md)).

The cycles moved both ways and on other cases from run to run, with
the same instructions: the place of the code, whose functions the
node's new fields and its batch's new test moved (the machine code
below), not its work.

## The machine code

`tessera-bench --base 41a14d39 --disasm`, the branch at `b5d4af4e`
([disasm](disasm)):

- The benchmark programs, with the branch's code and the base's
  benchmarks (a scratch commit, as the tool refuses a side whose
  benchmarks differ): the same, every function
  ([programs.txt](disasm/programs.txt)).
- The kernels' module: the same but the formatting of `relhash`'s
  error, which gains a rule, and the new functions of the filters and
  their entry points ([kernels.txt](disasm/kernels.txt)).
- The nodes' module: 84 functions changed, 39 in their immediates
  alone, the offsets of the node's state, which gains the fields of
  the floor; the others are the grouping's batch and drain, which test
  the pass once a batch, the sort's hand-over of its bound, and the
  memory and the spill, which count the filter
  ([nodes.txt](disasm/nodes.txt)).
