# `COPY ... TO` a Parquet file, `parquet-copy`, 2026-12-05

The count of the OpenSpec change `parquet-copy`, which adds `COPY ...
TO '<file>' (FORMAT parquet)` to the module `tessera_parquet`: the
module's hook takes the statement, the rows of the table or the query
reach a receiver of its own, and the crate `tessera-parquet` writes
them by the `parquet` crate's `ArrowWriter` into a temporary file the
module renames over the target. The family `copy` of `bench/pg` copies
the same rows to a Parquet file in mode on and by the core's `COPY` in
the CSV or the binary format in mode off, Tessera on in both, and with
`WRITER=duckdb` by pg_duckdb's `COPY` to a Parquet file in mode on.
Cycles decide, by the maintainer's rule; instructions, times and the
sizes of the files stand beside them.

- **Tessera**, release build of `6f36ea75`, the branch `parquet-copy`
  when it was counted, "test: a name the suite parquet's pattern does
  not take"; the family `copy` and `run.sh` with the writer `duckdb`
  as the commit that holds this record leaves them, which the runs'
  `source.txt` shows as changed files beside that head. A merge by
  rebase gives the commits other ids.
- **The recount** after the writer chose its dictionaries, by `cargo
  ab`: the base the release build of `de15a006`, "parquet-copy 4.2",
  the candidate that of `faf35bc4`, "parquet-copy 4.3: a dictionary
  where the first rows repeat", with the family's case `codes` as the
  commit that holds the recount leaves it, which both sides ran.
- **PostgreSQL** 19rc2 at `e2b2267d`, the revision of CI, release,
  without LLVM, with pg_pmu at `ecf99a7`, built for this count in the
  worktree's `target/pg19`.
- **pg_duckdb** at `78021d8`, DuckDB 2.0.0, in its own build of the
  same PostgreSQL revision (`~/git/tessera-duckdb/target/pg19`), whose
  Tessera is an older `main` that has no `COPY` of its own; a cluster of
  its own on the same port, made by `run.sh setup` with
  `EXTRA_PRELOAD=pg_duckdb`. One thread of DuckDB, no workers under its
  scan of a table.
- **The cases**, each table copied by its name (`*_table`) and as `COPY
  (SELECT * FROM t)` (`*_query`):
  - `narrow`: `bench_narrow`, eight `integer` columns of 2 M rows, each
    value distinct; `narrow_plain` the same uncompressed;
  - `narrow_half`: the 1 M rows of `bench_narrow` that `c1 % 2 = 0`
    keeps, which TessFilter runs;
  - `wide`: `bench_wide`, 60 `integer` columns of 250 000 rows, each
    value distinct;
  - `mixed`: `bench_mixed`, strings and integers with `NULL`s, 500 000
    rows;
  - `urls`: the family's own `bench_copy_urls`, 200 000 URLs of 60 to
    100 bytes; `urls_plain` the same uncompressed.

  Parquet is compressed by Snappy unless the case says uncompressed.
- **The runs**: `bench/pg/run.sh measure copy`, one warm-up and 11
  readings a case and a mode, `REPETITIONS=11`, one run a metric and a
  format, each under a minute ([runs/](runs)). A statement runs through
  the function `bench_exec`, so that `EXPLAIN (ANALYZE, PMU)` counts
  the call that runs it whole: its planning, the reading of the rows,
  the writing of the file and its syncs.
- **Machine**: Apple M5 Pro, on AC power, as each run's `power.txt`
  says. The other sessions on the machine held their work during the
  runs. Spotlight's `spotlightknowledged` used a core when the runs
  began, after the build of PostgreSQL, and a virtual machine of QEMU
  some 4 to 24 per cent of one.

## The threshold

From the measurement plan of the change's design: the core's CSV `COPY`
of the same rows is the line. A case where the writer takes more
cycles stops the close for a profile, and the outcome explains the case
before the maintainer decides. The binary format and pg_duckdb are read
beside, without a threshold. The case that takes the most cycles
against pg_duckdb's is profiled, and what the profile names becomes an
entry of the roadmap. The design wrote no hypothesis a case.

## Result: cycles

Cycles a row, the median of 11 readings, a row being one the `COPY`
writes; lower is better. "binary" is mode off of the run with
`CORE_FORMAT=binary`, and its ratio is that run's own on against off.

| case | Parquet | CSV | binary | pg_duckdb |
|---|--:|--:|--:|--:|
| `narrow_table` | 490 | 877 | 807 | 420 |
| `narrow_query` | 468 | 901 | 822 | 420 |
| `narrow_plain_table` | 467 | 878 | 815 | 412 |
| `narrow_plain_query` | 463 | 890 | 834 | 415 |
| `narrow_half` | 516 | 944 | 879 | 728 |
| `wide_table` | 7 193 | 4 794 | 4 396 | 2 539 |
| `wide_query` | 7 204 | 5 162 | 4 777 | 2 538 |
| `mixed_table` | 728 | 753 | 800 | 844 |
| `mixed_query` | 727 | 823 | 867 | 839 |
| `urls_table` | 667 | 578 | 555 | 787 |
| `urls_query` | 667 | 566 | 574 | 776 |
| `urls_plain_table` | 287 | 582 | 553 | 444 |
| `urls_plain_query` | 282 | 568 | 540 | 450 |

The ratios of Parquet's cycles:

| case | to CSV | to binary | to pg_duckdb |
|---|--:|--:|--:|
| `narrow_table` | 0.56 | 0.61 | 1.17 |
| `narrow_query` | 0.52 | 0.59 | 1.11 |
| `narrow_plain_table` | 0.53 | 0.60 | 1.13 |
| `narrow_plain_query` | 0.52 | 0.59 | 1.12 |
| `narrow_half` | 0.55 | 0.61 | 0.71 |
| `wide_table` | **1.50** | 1.66 | 2.83 |
| `wide_query` | **1.40** | 1.54 | 2.84 |
| `mixed_table` | 0.97 | 0.92 | 0.86 |
| `mixed_query` | 0.88 | 0.85 | 0.87 |
| `urls_table` | **1.15** | 1.18 | 0.85 |
| `urls_query` | **1.18** | 1.14 | 0.86 |
| `urls_plain_table` | 0.49 | 0.50 | 0.64 |
| `urls_plain_query` | 0.50 | 0.51 | 0.63 |

Runs: Parquet and CSV `pg-copy-38o8fm`, binary `pg-copy-lgOSgY`,
pg_duckdb `pg-copy-yoh3iW`. A first count of three readings,
`pg-copy-TCKLVQ`, put the wide table at 1.25 and 1.34 of CSV's cycles
and every other case below the line, `urls` at 0.94: CSV's `COPY` of
the URLs took 138 M cycles there and 140 M in pg_duckdb's run, against
113 M and 116 M in `pg-copy-38o8fm`, while Parquet's took 130 M to
133 M in every run. Parquet's readings spread by 0.7 to
8.8 per cent between the lowest and the highest of a case; CSV's by 1.2
to 6.4; the binary format's by 3 to 66 in `pg-copy-lgOSgY`, unsettled,
and pg_duckdb run's CSV, its control, by 6 to 20. The binary format's
medians stand, without a threshold.

## Result: instructions, times and sizes

Parquet's instructions against CSV's, from `pg-copy-Yu98ap`, and
against pg_duckdb's, from `pg-copy-ZOBfnL`; spreads within 2.6 per
cent:

| case | to CSV | to pg_duckdb |
|---|--:|--:|
| `narrow_table` | 0.41 | 0.87 |
| `narrow_query` | 0.40 | 0.87 |
| `narrow_plain_table` | 0.41 | 0.86 |
| `narrow_plain_query` | 0.40 | 0.86 |
| `narrow_half` | 0.43 | 0.51 |
| `wide_table` | 0.84 | 1.96 |
| `wide_query` | 0.81 | 1.96 |
| `mixed_table` | 0.80 | 0.70 |
| `mixed_query` | 0.71 | 0.70 |
| `urls_table` | 0.69 | 0.65 |
| `urls_query` | 0.68 | 0.65 |
| `urls_plain_table` | 0.41 | 0.49 |
| `urls_plain_query` | 0.40 | 0.49 |

The times of a statement in milliseconds, the median of 11, from
`pg-copy-CYS6Xw` (Parquet, CSV), `pg-copy-DkkxLI` (binary) and
`pg-copy-tb8k9v` (pg_duckdb):

| case | Parquet | CSV | binary | pg_duckdb |
|---|--:|--:|--:|--:|
| `narrow_table` | 217.8 | 417.7 | 386.3 | 185.7 |
| `narrow_query` | 223.0 | 415.7 | 395.1 | 186.6 |
| `narrow_plain_table` | 212.7 | 420.5 | 383.2 | 184.3 |
| `narrow_plain_query` | 213.6 | 414.8 | 397.1 | 184.7 |
| `narrow_half` | 122.0 | 229.9 | 206.0 | 167.8 |
| `wide_table` | 409.7 | 284.9 | 266.1 | 143.2 |
| `wide_query` | 408.5 | 312.9 | 284.0 | 142.9 |
| `mixed_table` | 83.3 | 86.7 | 79.8 | 97.1 |
| `mixed_query` | 83.1 | 96.8 | 87.0 | 97.1 |
| `urls_table` | 31.5 | 26.8 | 19.6 | 35.7 |
| `urls_query` | 30.5 | 26.3 | 18.9 | 35.9 |
| `urls_plain_table` | 13.6 | 26.6 | 19.5 | 20.5 |
| `urls_plain_query` | 13.4 | 26.3 | 18.9 | 20.4 |

The sizes of the files in megabytes (10^6 bytes), each case's last
file:

| case | Parquet | CSV | binary | pg_duckdb |
|---|--:|--:|--:|--:|
| `narrow` | 73.1 | 119.1 | 132.0 | 64.0 |
| `narrow_plain` | 73.1 | 119.1 | 132.0 | 64.0 |
| `narrow_half` | 36.5 | 59.6 | 66.0 | 32.0 |
| `wide` | 89.5 | 98.3 | 120.5 | 60.0 |
| `mixed` | 14.0 | 21.4 | 31.9 | 12.1 |
| `urls` | 9.2 | 14.9 | 15.9 | 9.1 |
| `urls_plain` | 15.5 | 14.9 | 15.9 | 15.5 |

## The cases past the line

Two kinds of case take more cycles than the core's CSV `COPY`, and
each takes fewer instructions.

**`wide`, 1.40 and 1.50 of CSV's cycles**, 2.83 and 2.84 of
pg_duckdb's, the case furthest from pg_duckdb. A profile of `COPY
bench_wide` ([profile-wide.txt](profile-wide.txt), `sample` of the
backend for 8 s once a millisecond, the statement run again and again)
puts 55 per cent of the samples in the dictionaries of the columns: 29
in `Interner::intern` of the `parquet` crate's dictionary encoder, 25 in
hashbrown's `reserve_rehash` under it. The `parquet` crate encodes a
column by a dictionary until the dictionary passes its page's limit,
1 MiB, then falls back to plain pages for the rest of the group. A
column of `bench_wide` holds 250 000 distinct values, under the 262 144
of 4 bytes that fit 1 MiB, so every value of every column goes through
a hash table that grows by doubling, and the file keeps a dictionary as
large as its values and the indexes beside it: 89.5 MB against
pg_duckdb's 60.0, the 60 MB of the values with little more. pg_duckdb
writes no dictionary that does not pay. `narrow` holds 1 M distinct
values a column a group: its columns fall back after 262 144 values,
and the dictionaries take 31 per cent of its samples
([profile-narrow.txt](profile-narrow.txt)), which leaves it at 1.11 to
1.17 of pg_duckdb's cycles and its files at 73.1 MB against 64.0. The
fewer instructions with more cycles fit a hash table of some megabytes
a column, touched at random: in `wide` 60 of them at once.

**`urls` with Snappy, 1.15 and 1.18 of CSV's cycles**, and 0.85 and 0.86
of pg_duckdb's. The case sits near the line: CSV's count of these rows
moved by a fifth between runs, as above, and put it at 0.94 in the first
count; by time it is past the line, 1.16 and 1.17 of CSV's 26.3 to 26.8
milliseconds. The same rows uncompressed, `urls_plain`, take 0.49 and
0.50 of CSV's cycles: compression costs some 380 cycles a row of 73
bytes, five a byte, and shrinks the file from 15.5 MB to 9.2. The core's
CSV compresses nothing; Snappy is the default by the maintainer's
choice.

## The design's risks, counted

The design asked two costs of strings counted on the URLs: three copies
of a long string, and the check of UTF-8. A profile of `urls_plain_table`
([profile-urls-plain.txt](profile-urls-plain.txt)) splits its samples
so:

- copies of memory, 24 per cent: 8 into the receiver's arena
  (`copy_receive`) and from it into Arrow's buffer
  (`WritePlan::convert`), 14 on the way out, into the pages, the output
  buffer and its growth;
- the file's `write`, `fsync` and `rename`, 20;
- comparisons of bytes in the `parquet` crate's encoder of strings, 10:
  the least and greatest value of the chunk's statistics;
- the check of a zero byte (`data.contains(&0)`), 3.4, and of UTF-8,
  1.9.

Sparing the arena's copy would save at most the half of 8 per cent, in a
case that already takes half of CSV's cycles and 0.63 of pg_duckdb's:
below the few per cent `docs/measuring.md` drops, so no entry of the
roadmap.

## After the dictionary's choice

The count above made the writer choose a column's dictionary from its
first 8,192 rows: a column whose values there are more than seven
eighths distinct is written plainly. The family gained `codes_table`,
`bench_copy_codes`: a million rows of 10, 1,000 and 100,000 integers in
turn and 1,000 strings, whose dictionaries pay. `cargo ab measure
--counters --cycles --rounds 2 --repetitions 11` ran the base and the
candidate in turn, twice each, and `--counters --rounds 1` counted the
instructions ([runs/ab-cycles-report.md](runs/ab-cycles-report.md),
[runs/ab-instructions-report.md](runs/ab-instructions-report.md)).

The threshold of the recount's plan: no case takes more cycles than at
the base beyond the control's move, and the file of `codes` grows by no
more than its column of 100,000 values written plain. Both hold. Every
case of integers takes fewer cycles, and the URLs, whose column the
writer now writes plainly from the start, a few per cent fewer.

Cycles a row, the mean of the two runs' medians a side; "CSV" is mode
off of the candidate's runs, pg_duckdb's from the count above and, for
`codes`, from `pg-copy-Y3Xgxj`; lower is better:

| case | base | candidate | CSV | pg_duckdb | to CSV | to pg_duckdb |
|---|--:|--:|--:|--:|--:|--:|
| `narrow_table` | 496 | 300 | 881 | 420 | 0.34 | 0.72 |
| `narrow_query` | 492 | 303 | 880 | 420 | 0.34 | 0.72 |
| `narrow_plain_table` | 489 | 290 | 877 | 412 | 0.33 | 0.70 |
| `narrow_plain_query` | 481 | 301 | 890 | 415 | 0.34 | 0.73 |
| `narrow_half` | 549 | 352 | 950 | 728 | 0.37 | 0.48 |
| `wide_table` | 7 183 | 2 790 | 4 813 | 2 539 | 0.58 | 1.10 |
| `wide_query` | 7 231 | 2 726 | 5 121 | 2 538 | 0.53 | 1.07 |
| `mixed_table` | 743 | 564 | 751 | 844 | 0.75 | 0.67 |
| `mixed_query` | 731 | 570 | 822 | 839 | 0.69 | 0.68 |
| `urls_table` | 672 | 659 | 583 | 787 | **1.13** | 0.84 |
| `urls_query` | 667 | 661 | 573 | 776 | **1.15** | 0.85 |
| `urls_plain_table` | 287 | 277 | 584 | 444 | 0.47 | 0.62 |
| `urls_plain_query` | 281 | 276 | 581 | 450 | 0.48 | 0.61 |
| `codes_table` | 307 | 279 | 486 | 366 | 0.57 | 0.76 |

Runs: base `pg-copy-CdWoOx` and `pg-copy-MWSQ22`, candidate
`pg-copy-PaZTm6` and `pg-copy-XejqjJ`. Against the base, by the least
count and by the median, `wide` takes 0.37 to 0.39 of its cycles,
`narrow` 0.59 to 0.64, `mixed` 0.76 to 0.78, `codes` 0.91 to 0.93, the
URLs 0.95 to 0.99; the control, CSV's `COPY` in mode off, moved by 0.80
to 1.00, most on the URLs, as in the count above. Only the URLs with
Snappy stay past the core's CSV, by the cost of compression, as above.

Instructions, from `pg-copy-Zq1tyl` (base) and `pg-copy-lEedc2`
(candidate), the control at 1.000 to 1.003: `wide` 0.42 of the base's,
`narrow` 0.74 to 0.77, `mixed` 0.85, `codes` 0.93, the URLs with Snappy
1.00 to 1.01. The URLs uncompressed run 3 per cent more, 7.5 M a
statement, with 2 to 5 per cent fewer cycles. The profile below puts
the count of distinct values, which sorts the first 8,192 URLs once a
statement, at 0.7 per cent of the samples; it does not place the rest.
The likely place, not checked, is the plain encoding of the first
14,000 URLs, which the dictionary took before it fell back. Against
the core's CSV the candidate runs 0.30 to 0.41 of its instructions in
`narrow`, `wide` and `urls_plain`, 0.58 to 0.68 in `mixed`, `urls` and
`codes`; against pg_duckdb's, 0.39 to 0.82.

The sizes of the files in megabytes, each case's last file of the
candidate; the base's from the count above:

| case | base | candidate | pg_duckdb |
|---|--:|--:|--:|
| `narrow` | 73.1 | 64.1 | 64.0 |
| `narrow_half` | 36.5 | 32.0 | 32.0 |
| `wide` | 89.5 | 60.1 | 60.0 |
| `mixed` | 14.0 | 12.0 | 12.1 |
| `urls` | 9.2 | 9.1 | 9.1 |
| `urls_plain` | 15.5 | 15.5 | 15.5 |
| `codes` | 2.8 | 4.3 | 4.4 |

The footer of `codes`, read by DuckDB's `parquet_metadata`, gives a
dictionary to the columns of 10 and 1,000 integers and of 1,000
strings, and none to the column of 100,000 integers in turn, whose
first 8,192 rows are all distinct: 4.0 MB plain, where its dictionary
took some 2.5. DuckDB writes it plainly too, as more than a fifth of a
group of 122,880 rows is distinct there.

The times were not taken again: the times above are the base's.

**Where the time goes now.** The profiles of the candidate
([profile-after-narrow.txt](profile-after-narrow.txt),
[profile-after-wide.txt](profile-after-wide.txt),
[profile-after-urls.txt](profile-after-urls.txt),
[profile-after-urls-plain.txt](profile-after-urls-plain.txt),
[profile-after-codes.txt](profile-after-codes.txt)) split their
samples so, in
per cent of each profile, a frame counted with all it calls:

| case | scan | receiver | Arrow | encoding | I/O |
|---|--:|--:|--:|--:|--:|
| `narrow` | 25 | 17 | 15 | 36 | 6 |
| `wide` | 35 | 13 | 14 | 30 | 6 |
| `codes` | 21 | 14 | 13 | 44 | 2 |
| `urls_plain` | 14 | 10 | 9 | 35 | 29 |
| `urls` | 7 | 5 | 3 | 72 | 7 |

"scan" is the Tessera scan and the executor under the receiver;
"receiver" the module's copies of the rows into a portion; "Arrow"
`datum-arrow`'s conversion of a portion into arrays; "encoding" the
`parquet` crate's encoders, statistics and compression, Snappy 58 per
cent of `urls`; "I/O" `write`, `fsync`, `rename` and the freeing of the
file the rename replaces, which the loop that overwrites one file
makes large in `urls_plain`. The rest, a few per cent, is the
executor's own.

## What the profiles name

- **A dictionary only where it pays**: fixed in the same change, as
  above.

## Files

- [runs/](runs): each run's `source.txt`, `power.txt`, `summary.txt`,
  `timings.csv`, `sizes.txt` and `plans.txt`. The plans are those of
  the queries the cases copy, run by PostgreSQL with Tessera; pg_duckdb
  runs its `COPY` by a plan of its own, which the runs do not show.
- [profile-wide.txt](profile-wide.txt),
  [profile-narrow.txt](profile-narrow.txt),
  [profile-urls-plain.txt](profile-urls-plain.txt): the functions on
  top of the stacks at the count;
  [profile-after-wide.txt](profile-after-wide.txt),
  [profile-after-narrow.txt](profile-after-narrow.txt),
  [profile-after-urls.txt](profile-after-urls.txt),
  [profile-after-urls-plain.txt](profile-after-urls-plain.txt),
  [profile-after-codes.txt](profile-after-codes.txt): the same after
  the dictionary's choice.
- [runs/ab-cycles-report.md](runs/ab-cycles-report.md),
  [runs/ab-instructions-report.md](runs/ab-instructions-report.md):
  the recount's reports of `cargo ab`.
