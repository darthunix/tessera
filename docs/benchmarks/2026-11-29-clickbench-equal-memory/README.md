# ClickBench against pg_duckdb at equal memory, 2026-11-29

Every query of ClickBench over `hits.parquet`, Tessera against
pg_duckdb, each given the same memory, counted by pg_pmu: where Tessera
stands against the goal of the entry `clickbench-entry`, no slower than
pg_duckdb.

- **Tessera**: `main` 324dd5d3 ([source.txt](source.txt)), its
  release libraries built and installed by each run
  ([machine.txt](machine.txt)), serial (`--workers 0`), `work_mem` 2
  GB: with `hash_mem_multiplier` 2, 4 GB for its hash tables.
- **pg_duckdb** 1.2.0 in the same server, one thread of DuckDB, its
  `duckdb.max_memory` of 4 GB ([pg_settings.txt](pg_settings.txt), the
  same for every run; the settings of each session in
  [meta.txt](meta.txt)).
- **PostgreSQL** 19rc2, built without assertions, at `-O2`, with
  pg_pmu; `hits.parquet`, 100 M rows, read by each run's warm-up before
  its readings.
- **Method**: `cargo clickbench run --mode <on|duckdb> --counters
  --tries 5 --workers 0 --work-mem 2GB --queries <n>`, one query a run,
  the two modes in turns, the medians of the five readings each run
  keeps after its own that warms up; Q23, Q29, Q34 and Q35 one reading
  each. Before each run a check waited until no process took more than
  60 per cent of a core, this agent's, Codex's and another agent's test
  under Miri left aside, as the maintainer ruled for Miri: six checks
  10 s apart up to Q8 on Tessera ([chain-1.sh](chain-1.sh)), two after
  ([chain-2.sh](chain-2.sh)); every run passed it, as
  [runs.txt](runs.txt) holds no line of a run that did not. The scripts
  are kept as they ran: their opening comments, a quiet minute with
  Codex not left aside, are older than their code.
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains for every run
  ([machine.txt](machine.txt)), run at the maintainer's request.

## Result

Billions of cycles, Tessera's over pg_duckdb's; lower is better
([cycles.txt](cycles.txt), with the seconds and the runs' ids; every
reading in [times.csv](times.csv), every plan in
[plans.txt](plans.txt)):

- Tessera faster: Q43 0.30, Q21 0.39, Q39 0.41, Q41 0.42, Q42 0.47,
  Q4 0.61, Q20 0.68, Q1 0.75, Q38 0.93.
- Even, up to 1.3: Q37 1.03, Q2 1.04, Q25 1.04, Q24 1.08, Q17 1.17,
  Q18 1.27, Q40 1.27.
- 1.4 to 2.0: Q19 1.47, Q35 1.53, Q34 1.54, Q5 1.61, Q16 1.65, Q31
  1.67, Q7 1.68, Q28 1.74, Q32 1.75, Q14 1.83, Q22 1.83, Q33 1.86, Q9
  1.88, Q10 1.95, Q13 2.00.
- Past 2: Q23 6.39, Q12 3.65, Q11 3.54, Q3 3.36, Q30 2.71, Q8 2.68,
  Q36 2.27, Q15 2.22, Q6 2.09, Q26 2.04, Q27 2.04.
- Not counted: Q29, whose warm-up with Tessera passes the timeout of
  60 s; pg_duckdb's takes 156.5 billion cycles.

Over the 42 queries counted, Tessera runs 1.41 times pg_duckdb's
cycles by their geometric mean, 859 billion against 448 in all.

## Findings

- **Q23 runs in the core's grouping.** `SearchPhrase, MIN(URL),
  MIN(Title), COUNT(*), COUNT(DISTINCT UserID)` grouped by
  `SearchPhrase` over the rows of two `LIKE` clauses: the plan is the
  core's `Sort` and `GroupAggregate` over Tessera's scan, at 6.39 times
  pg_duckdb's cycles, the most of any query; why TessAgg does not take
  it is to be found.
- **Q29's key is computed by the core row by row.** Its key,
  `REGEXP_REPLACE(Referer, ...)`, is the core's function, called for
  each row the scan passes with a `Referer` that is not empty.
- **Spills at 4 GB of hash tables.** `EXPLAIN (ANALYZE)` of the four
  heaviest groupings at a `work_mem` of 2 GB, as counted
  ([memory-2gb.txt](memory-2gb.txt), made by
  [memory-2gb.sql](memory-2gb.sql)), and of 8 GB, 16 GB of hash tables
  ([memory-8gb.txt](memory-8gb.txt), [memory-8gb.sql](memory-8gb.sql));
  TessAgg's `Memory Usage`, in PostgreSQL's units, a kB of 1024 bytes:
  - Q19, grouped by `UserID`, a minute and `SearchPhrase` with
    `COUNT(*)` alone: 2.50 GB in memory and 1.20 GB written; 3.44 GB
    without a spill.
  - Q33, grouped by `WatchID` and `ClientIP` over 100 M rows: 3.50 GB
    and 1.14 GB written; 12.92 GB without a spill.
  - Q34 and Q35, grouped by `URL`: 0.59 GB and 2.12 GB written each;
    1.00 GB without a spill.

  `Memory Usage` leaves out the keys' dictionaries, which the decision
  to spill counts (`note_memory_alive` and `groups_memory` in
  `nodes/agg_group.c`), and Q19, Q34 and Q35 have a string key: whether
  their dictionaries fill the rest of the 4 GB, and so whether they
  spill by right, is not shown. Without a spill, Q19 takes
  10.1 s against 12.4, Q33 13.2 against 13.4, Q34 11.2 against 12.4 and
  Q35 11.4 against 12.6; pg_duckdb's take 8.3, 7.1, 7.8 and 8.1.
