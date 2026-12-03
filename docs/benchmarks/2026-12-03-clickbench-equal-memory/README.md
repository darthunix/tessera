# ClickBench against pg_duckdb at equal memory, 2026-12-03

Every query of ClickBench over `hits.parquet`, Tessera against
pg_duckdb, each given the same memory, counted by pg_pmu, as the count
of [2026-11-29](../2026-11-29-clickbench-equal-memory/README.md) was:
where Tessera stands against the goal of the entry `clickbench-entry`,
no slower than pg_duckdb, after the changes merged since.

- **Tessera**: `main` 38d89d42, "regexp-match-batch 4.1: the change
  closed" ([source.txt](source.txt)), its release libraries built by
  the first run and installed by each run ([machine.txt](machine.txt)),
  serial (`--workers 0`), `work_mem` 2 GB: with `hash_mem_multiplier`
  2, 4 GB for its hash tables.
- **pg_duckdb** 1.2.0 in the same server, one thread of DuckDB, its
  `duckdb.max_memory` of 4 GB ([pg_settings.txt](pg_settings.txt), the
  same for every run; the settings of each session in
  [meta.txt](meta.txt)).
- **PostgreSQL** 19rc2, built without assertions, at `-O2`, without
  LLVM, with pg_pmu; `hits.parquet`, 100 M rows, read by each run's
  warm-up before its readings.
- **Method**: `cargo clickbench run --mode <on|duckdb> --counters
  --tries 5 --workers 0 --work-mem 2GB --queries <n>`, one query a run,
  the two modes in turns, the medians of the five readings each run
  keeps after its own that warms up; Q23, Q29, Q34 and Q35 one reading
  each, as in the count of 2026-11-29. Before each run a check waited
  until no process but this agent's, Codex's or Miri took more than 60
  per cent of a core, two checks 10 s apart ([chain.sh](chain.sh), kept
  as it ran); every run passed it and ended well, as
  [runs.txt](runs.txt) shows: 86 runs from 08:01 to 08:56.
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains for every run
  ([machine.txt](machine.txt)), run at the maintainer's request.

## Result

Billions of cycles, Tessera's over pg_duckdb's; lower is better
([cycles.txt](cycles.txt), with the seconds and the runs' ids; every
reading in [times.csv](times.csv), every plan in
[plans.txt](plans.txt)):

- Tessera faster: Q43 0.31, Q21 0.39, Q41 0.39, Q39 0.45, Q42 0.51,
  Q24 0.53, Q4 0.61, Q29 0.66, Q1 0.67, Q20 0.67, Q22 0.83, Q25 0.84,
  Q23 0.88, Q38 0.94.
- Even, up to 1.3: Q37 1.03, Q2 1.09, Q17 1.16, Q40 1.24, Q18 1.27.
- 1.3 to 2.0: Q8 1.37, Q19 1.48, Q31 1.49, Q35 1.52, Q32 1.55, Q34
  1.55, Q5 1.59, Q7 1.63, Q16 1.65, Q27 1.65, Q12 1.70, Q14 1.71, Q28
  1.73, Q26 1.81, Q11 1.83, Q13 1.83, Q33 1.86, Q9 1.88, Q15 1.92, Q10
  1.95.
- Past 2: Q3 3.40, Q30 2.55, Q36 2.28, Q6 2.13.

Over the 43 queries, Tessera runs 1.19 times pg_duckdb's cycles by
their geometric mean, 709 billion against 601 in all. Over the 42 the
count of 2026-11-29 counted, all but Q29, the geometric mean is 1.20,
against 1.41 then, and the sums 606 billion against 444, against 859
and 448 then.

## What moved since 2026-11-29

Ratios that moved by more than 0.05 before rounding, then and now:

| query | 2026-11-29 | 2026-12-03 |
|---|--:|--:|
| Q23 | 6.39 | 0.88 |
| Q12 | 3.65 | 1.70 |
| Q11 | 3.54 | 1.83 |
| Q30 | 2.71 | 2.55 |
| Q8 | 2.68 | 1.37 |
| Q15 | 2.22 | 1.92 |
| Q26 | 2.04 | 1.81 |
| Q27 | 2.04 | 1.65 |
| Q13 | 2.00 | 1.83 |
| Q14 | 1.83 | 1.71 |
| Q22 | 1.83 | 0.83 |
| Q32 | 1.75 | 1.55 |
| Q7 | 1.68 | 1.63 |
| Q31 | 1.67 | 1.49 |
| Q24 | 1.08 | 0.53 |
| Q25 | 1.04 | 0.84 |
| Q2 | 1.04 | 1.09 |
| Q1 | 0.75 | 0.67 |
| Q29 | past the timeout | 0.66 |

Between the two counts, `main` gained, among others, the changes
`parquet-forward-gaps` and `parquet-clause-pass`, the crate `pg-regex`,
`regexp-replace-batch`, `regexp-match-batch` and `bounded-rust-calls`'
bounds of the loops, and fixes of `relhash`'s fuzz targets. The
records of the first ones
counted Q22, Q23 and Q24
([2026-11-29-parquet-forward-gaps](../2026-11-29-parquet-forward-gaps),
[2026-11-29-parquet-clause-pass](../2026-11-29-parquet-clause-pass))
and Q29
([2026-12-02-regexp-replace-batch](../2026-12-02-regexp-replace-batch/README.md));
Q8, Q11 and Q12 filter on a column the clause pass checks, but no
record of that change counted them. The other moves are not traced to
a change here.

## Noise and limits

- pg_duckdb's readings of the shortest queries spread widely: Q1 by
  30 per cent, Q42 by 14, Q41 by 12.5, Q39 by 8, and Q3 by 6; the
  ratios of the four short ones are rough. Tessera's spread stayed
  within 5 per cent.
- Q23, Q29, Q34 and Q35 have one reading a side.
- Counts of the M5 Pro alone; the entry's machine, c6a.4xlarge, is
  not counted.

## Furthest behind

Q3 3.40, Q30 2.55, Q36 2.28, Q6 2.13, Q10 1.95, Q15 1.92, Q9 1.88, Q33
1.86, Q11 1.83, Q13 1.83, Q26 1.81. Q3's cause is known from the
profile of 2026-11-29: the `Datum` values of two `smallint` columns,
the roadmap's `parquet-typed-columns`. Q30, Q6, Q10, Q9 and Q33 have
no profile on record, and Q26 none since 2026-11-24.
