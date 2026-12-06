# Protocol of the count of parquet-copy-parallel, fixed before the runs

Written 2026-12-06 before any run of the family `copy` with workers.

- Build: release Tessera of the branch `parquet-copy-parallel` at
  11d96c46 with the uncommitted family `copy` (mode with workers),
  PostgreSQL 19 of `target/pg19` with pg_pmu.
- Cluster: `bench/pg/run.sh setup 8`, port 5481, shared_buffers 2 GB.
  Tables: bench_narrow 16 M rows, bench_wide 2 M, bench_mixed 4 M,
  bench_copy_urls 1.6 M, bench_copy_floor 160 000 (about 9 MiB).
- Window: the other sessions on the machine told «начинаю» before the
  first run and «готово» after the last; `ps` checked before each run.
- Runs, in this order, each under five minutes:
  1. `METRIC=cycles measure copy 2` (3 readings and a warm-up)
  2. `METRIC=cycles measure copy 4`
  3. `METRIC=instructions measure copy 4`
  4. `measure copy 2` with `REPETITIONS=11` (times)
  5. `measure copy 4` with `REPETITIONS=11` (times)
- Mode on: Parquet with N workers a Gather; mode off: Parquet by the
  backend alone. Tessera on, but `floor_core` with Tessera off.
- Thresholds, from the design's measurement plan:
  - cycles of all processes in mode on at most 1.15 of mode off, each
    case, with 2 and with 4 workers;
  - time with 2 workers at most 0.5 of the backend alone on `narrow`
    and `wide`, with 4 at most 0.35;
  - `floor_core` no slower than the backend alone.
- Evidence that each case ran in parallel: `groups.txt`, more groups in
  mode on than in mode off where the participants wrote them, and
  `plans.txt`, the workers planned.
- Hypotheses: the cycles in parallel exceed the serial ones by the
  participants' last partial groups and the Gather's start, a few per
  cent; times fall near 1/3 with 2 workers and the backend, 1/5 with 4,
  where the scan and the encoding share evenly; `urls` gets three
  workers at this size, not four.
- A run is kept whatever its result; a bad run is explained, not
  repeated in place of it.
