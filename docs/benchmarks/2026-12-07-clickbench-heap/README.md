# ClickBench over a heap table, against the core, 2026-12-07

The 43 queries of ClickBench over a heap table of 10 million rows in
memory, Tessera against PostgreSQL's own executor, the core: the
figure the README cites. It repeats a run of 2026-11-20 that was not
kept, with the same data, settings and scripts.

- **Tessera**: `main` 35f4b63a ([source.txt](source.txt)), release,
  its libraries installed into a copy of the server's installation
  ([binaries.sha256](binaries.sha256)).
- **PostgreSQL** 19rc2, built without assertions, without LLVM.
  ClickBench's settings of its `postgresql` entry for 64 GB and 18
  threads: `shared_buffers` 16 GB, `work_mem` 64 MB,
  `max_parallel_workers_per_gather` 9, `max_parallel_workers` 18.
  pg_duckdb is preloaded with `duckdb.force_execution` off and runs
  nothing.
- **Data**: table `hits` of ClickBench's `postgresql/create.sql`, 10 of
  the 100 files of `athena_partitioned` (`hits_0`, `hits_10`, ...,
  `hits_90`), 10 000 000 rows, a heap of 6.5 GB, frozen
  ([create.sql](source/create.sql), [load.sql](source/load.sql)). It
  fits in `shared_buffers`: this is a run in memory.
- **Method**, fixed before the run in [protocol.md](protocol.md): mode
  `core` is `tessera.enable` off, mode `tessera` on
  ([modes.sh](source/modes.sh)); every try a new `psql`, the time its
  `\timing` ([query.sh](source/query.sh)), `statement_timeout` 60 s.
  Try 1 of every query in both modes warms the caches and gives the
  answers; tries 2 to 6 alternate the two modes by query
  ([chain.sh](source/chain.sh), kept as it ran). Per query the median
  of tries 2 to 6, and ClickBench's own hot time, the lesser of tries 2
  and 3 ([summarize2.py](source/summarize2.py)).
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains; the other
  sessions on the machine paused for the run, and the top of the
  processes before each part is in [power.txt](power.txt). The run
  took from 11:25 to 11:32 and gave no timeout.

## Results

The medians, per query, are in [summary.txt](summary.txt), with the
ratio tessera/core (less is faster), the same ratio of the hot times,
and the spread of the five readings in per cent; the readings are in
[times.csv](times.csv). The queries are numbered from 1, as
ClickBench numbers them; the files of the run number them from 0.

- **Over all 43**: the sum of the medians is 42.83 s in the core and
  21.07 s in Tessera. The geometric mean of tessera/core is 0.668,
  Tessera 1.50 times faster; the hot times give 0.669.
- **Faster on 40 of 43.** Seven queries are 2.1 to 6.3 times faster:
  groupings into many groups, by user, by user and phrase, by client
  address, or by a key computed with `regexp_replace` (Q16, Q17, Q19,
  Q29, Q31, Q33, Q36). Of the other 36, 22 are 1.1 to 2 times faster,
  and 14 are within 10 per cent of the core.
- **Not faster**: Q1 (1.04) and Q8 (1.03) are within the spread of
  their readings. Q10 is 1.08 slower. Its plan has the core's shape:
  workers sort by region and user under a Gather Merge, and one
  process groups. The cause was not looked into.
- **Against 2026-11-20** (the hot times; that run measured 0.677 and
  sums of 40.5 s and 21.4 s): the same within the spread.

Every query ran with Tessera's nodes, as
[plans-tessera.txt](plans-tessera.txt) shows; in Q5, Q6 and Q18 only
the scan, under the core's aggregate. The core's plans are in
[plans-core.txt](plans-core.txt).

## Answers

Tessera's answers of try 1 equal the core's in 33 queries. In the
other ten the rows at the end of an `ORDER BY ... LIMIT` tie on the
sort key, and Tessera returned other rows of the same key or the same
rows in another order. [ties.py](source/ties.py) checks these: the
sort keys of the two answers are the same, and every row of Tessera's
is a row of the core's answer without `LIMIT`, once
([ties.txt](ties.txt)). For Q25, whose key is not in the answer,
[ties-q24.txt](ties-q24.txt) shows that both last rows have the same
`EventTime` as the next rows.

## What it does not show

- A table larger than memory: here every read hits
  `shared_buffers`.
- ClickBench's full table of 100 million rows, and the speed against
  other engines: the runs over Parquet do that
  ([stage 2](../2026-11-22-clickbench-stage2/README.md),
  [2026-12-03](../2026-12-03-clickbench-equal-memory/README.md)).
- Counts of the processor: these are times of one machine.
