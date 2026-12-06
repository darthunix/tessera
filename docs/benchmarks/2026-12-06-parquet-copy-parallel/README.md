# `COPY ... TO` a Parquet file in parallel, 2026-12-06

The count of the OpenSpec change `parquet-copy-parallel`, which writes
a `COPY ... TO '<file>' (FORMAT parquet)` in parallel when the plan of
its query has the core's `Gather` at its top: each worker, and the
backend unless `parallel_leader_participation` is off, writes the
groups of rows it reads into one temporary file, and the backend
writes the footer. The family `copy` of `bench/pg`, run with workers
(`run.sh measure copy N`), copies each table to Parquet twice: in mode
on with `N` workers a `Gather`, in mode off by the backend alone. Cycles
decide, by the maintainer's rule; instructions and times stand beside.

- **Tessera**, release build of `11d96c46`, the branch
  `parquet-copy-parallel` when it was counted, "parquet-copy-parallel
  4.2: the findings of the reviews", with the family `copy` and its
  README as the commit that holds this record leaves them, which the
  runs' `source.txt` shows as changed files beside that head. A merge
  by rebase gives the commits other ids.
- **PostgreSQL** 19rc2 at `e2b2267d`, the revision of CI, release,
  without LLVM, with pg_pmu at `ecf99a7`, in the worktree's
  `target/pg19`.
- **The data set** at scale 8 (`run.sh setup 8`), shared_buffers 2 GB.
  The protocol was fixed before the runs ([runs/protocol.md](runs/protocol.md)).
- **The cases**, each a table copied by its name, Tessera on:
  - `narrow`: `bench_narrow`, eight `integer` columns of 16 M rows,
    920 MB;
  - `wide`: `bench_wide`, 60 `integer` columns of 2 M rows, 521 MB;
  - `mixed`: `bench_mixed`, strings and integers with `NULL`s, 4 M
    rows, 285 MB;
  - `urls`: the family's `bench_copy_urls`, 1.6 M URLs of 60 to 100
    bytes, which the core scans with three workers at this size, not
    four;
  - `floor_core`, Tessera off: the family's `bench_copy_floor`, eight
    `integer` columns of 280 000 rows, about 17 MB, the fewest rows by
    40 000 that the core's default costs copy in parallel, with one
    worker. Tessera's scan keeps a table of this size serial, so the
    case turns Tessera off to see the core's.

  Each plan of a large table was a `Gather` over Tessera's parallel
  scan, four workers planned, three for `urls` (`plans.txt`).
- **The runs**: `bench/pg/run.sh measure copy N`, cycles and
  instructions three readings a case and a mode after a warm-up, times
  eleven, each run under a minute ([runs/](runs)). A statement runs
  through the function `bench_exec`, so that `EXPLAIN (ANALYZE, PMU)`
  counts the call that runs it whole, the workers' counts included:
  its planning, the reading of the rows, the writing of the file and
  its syncs.
- **Machine**: Apple M5 Pro, on AC power, as each run's `power.txt`
  says. The other sessions on the machine held their work during the
  runs. A virtual machine of QEMU used some 3 per cent of one core.

## The thresholds

From the measurement plan of the change's design: the cycles of all
processes of a copy in parallel at most 1.15 of the copy by the backend
alone, each case; its time with two workers at most 0.5 of the
backend's alone on `narrow` and `wide`, with four at most 0.35; the
case at the floor no slower than the backend alone.

## Result: cycles

The cycles of all processes in millions, the median of three readings;
lower is better. Runs: two workers `pg-copy-w2-FQSDSa`, four
`pg-copy-w4-yrpbto`, `floor_core` `pg-copy-w2-8RlKRe`.

| case | alone | 2 workers | ratio | 4 workers | ratio |
|---|--:|--:|--:|--:|--:|
| `narrow` | 4 680 | 4 851 | 1.04 | 5 275 | 1.09 |
| `wide` | 4 898 | 5 196 | 1.06 | 5 431 | 1.09 |
| `mixed` | 2 188 | 2 352 | 1.08 | 2 463 | 1.13 |
| `urls` | 1 051 | 1 122 | 1.07 | 1 122 | 1.10 |
| `floor_core` | 80.1 | 91.5 | 1.14 | | |

"alone" is mode off of the run with two workers; the run with four
counted it at 4 853, 4 970, 2 174 and 1 023. Every case is under the
line; `floor_core` by the least, with readings that spread by 7 and 8
per cent, and `mixed` with four workers. The readings of the large
cases spread by at most 3.4 per cent, but for one reading of `narrow`
alone in the run with two workers, 6.5 per cent above the others.

## Result: instructions, times, groups and sizes

The instructions of all processes with four workers against the
backend alone (`pg-copy-w4-Ql96ST`), spreads within 0.3 per cent:
`narrow` 1.002, `wide` 1.033, `mixed` 1.012, `urls` 1.030. A copy in
parallel does the same work; its cycles grow by more, 4 to 13 per
cent, so each instruction takes more cycles when several processes
encode at once.

The times of a statement in milliseconds, the median of eleven, from
`pg-copy-w2-2IY9BD` and `pg-copy-w4-g4Zm41`, and for `floor_core` from
`pg-copy-w2-7GM5p5`:

| case | alone | 2 workers | ratio | 4 workers | ratio |
|---|--:|--:|--:|--:|--:|
| `narrow` | 1 099 | 456 | **0.42** | 332 | **0.30** |
| `wide` | 1 170 | 486 | **0.42** | 343 | **0.27** |
| `mixed` | 509 | 192 | 0.38 | 138 | 0.27 |
| `urls` | 243 | 105 | 0.43 | 83 | 0.35 |
| `floor_core` | 18.8 | 13.1 | 0.70 | | |

The thresholds in bold hold: 0.42 against 0.5 with two workers, 0.30 and
0.27 against 0.35 with four. The times in parallel spread more than
those alone, up to 44 per cent between the least and the greatest of
eleven, by one or two slow readings. Their ninetieth percentile lies
within 5 per cent of the median for `mixed` and `urls`, 11 to 13 for
`narrow` and `wide` with two workers and `floor_core`, 17 for `narrow`
and `wide` with four; the tenth within 4.2 per cent. At their ninetieth
percentiles the ratios are 0.47 and 0.46 with two workers and 0.35 and
0.32 with four, `narrow`'s 0.354 just past its line. With two workers
and the backend, three processes, the time falls to about 0.4, not to a
third; with four and the backend to about 0.3, not to a fifth. The
cycles per instruction above are one part of that; the backend's last
steps, the footer and the sync of the whole file, which no worker
shares, were not measured apart.

The groups of rows of each file (`groups.txt`): mode off writes a
group of 1 048 576 rows or of 64 MiB, mode on a group's worth by each
participant and one partial group more at each one's end. With four
workers `narrow` took 20 groups against 16, `wide` 10 against 8,
`mixed` 5 against 4, `urls` 4 against 2, `floor_core` 2 against 1. The
files of a copy in parallel are as large as the backend's, within 1.5
per cent (`sizes.txt`): `narrow` 512 MB, `wide` 480 MB, `mixed` 96 to
98 MB, `urls` 73 MB, `floor_core` 9 MB.

## The case at the floor counted again

The protocol named a table of 160 000 rows, about 9 MiB, just above
`min_parallel_table_scan_size`. The first runs found its file of one
group in both modes and its plan a `Seq Scan`: at that size the core's
`parallel_setup_cost`, 1 000, outweighs what one worker saves, so a
copy of it is the backend's alone, and both modes timed the same
statement (ratios 0.99 to 1.04 of cycles, 1.00 of time, in the runs
above, kept as they are). The plans of tables of 160 000 to 400 000
rows of the same columns found the first `Gather` at 280 000 rows,
17 MB, one worker; 240 000 rows are scanned serially. The family's
table now holds 280 000 rows, and `floor_core` was counted and timed
again alone (`pg-copy-w2-8RlKRe`, `pg-copy-w2-7GM5p5`): 1.14 of the
cycles, 0.70 of the time.

## What departed from the plan

- `urls` has three workers at the scale of the other tables, as the
  protocol foresaw; its rows grow with the scale, and four workers
  would need scale 12.
- The case at the floor is the floor of a copy in parallel under the
  core's default costs, 17 MB, not the floor of a parallel scan, 8 MiB,
  as the section above says.
- pg_duckdb was not timed beside: its `COPY` to a Parquet file runs on
  one thread, since DuckDB keeps the order of the rows it is given and
  pg_duckdb's scan of a table gives no order it could merge by, so its
  counts of the record of 2026-12-05 stand for it.
