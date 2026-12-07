# ClickBench on a 10 % sample over heap: core against Tessera, 2026-12-07

Fixed before the timing. A repeat of clickbench-kh13CL (2026-11-20,
~/git/tessera-duckdb/target/bench-runs/clickbench-kh13CL) with Tessera
at main, for a figure in the README; its scripts, copied to source/.

## Question

How much faster than PostgreSQL's core is Tessera on the ClickBench
queries over a heap table in memory, at main 35f4b63a?

## Data and server

- The same cluster and table as kh13CL: 10 of the 100 files of
  athena_partitioned (hits_0, hits_10, ..., hits_90), 10 000 000 rows,
  6466 MB heap, frozen; data directory
  ~/git/tessera-duckdb/target/bench-runs/pgdata-clickbench, port 55492,
  ClickBench's postgresql settings for 64 GB and 18 threads
  (shared_buffers 16GB, max_parallel_workers_per_gather 9, work_mem
  64MB).
- PostgreSQL 19rc2, release, no LLVM: a copy of
  ~/git/tessera-duckdb/target/pg19 in ~/git/tessera-cbheap/target/pg19,
  so that the shared install, which serves a cluster on 5433, is not
  touched.
- Tessera at origin/main 35f4b63a, release, built in
  ~/git/tessera-cbheap (build.log, hashes in binaries.sha256).
- pg_duckdb stays preloaded as in kh13CL; its mode is not run.

## Method

- Modes core (tessera.enable off) and tessera (on); statement_timeout
  60 s; every try a new psql, the time psql's \timing, the result to
  the client (query.sh, unchanged).
- Plans of both modes first (plans-core.txt, plans-tessera.txt).
- Try 1 of every query, core then tessera: warms the caches, gives the
  results; Tessera's results against the core's exactly, ties at a
  LIMIT checked by hand.
- Tries 2 to 6 of every query, the two modes alternating by query,
  each run at most 5 minutes (three runs by query ranges).
- Per query: the median of tries 2 to 6 in each mode, and ClickBench's
  hot time, the lesser of tries 2 and 3, for comparison with kh13CL.
  Over the queries: the geometric mean of tessera/core, the sums, the
  count of queries faster (summarize2.py).
- No retries; a timeout is a null and stays one. Machine: Apple M5
  Pro, 64 GB, on AC power; quiet window agreed with the other sessions;
  power and load recorded before each run.
