# Reads and joins by an index on Greengage 7: the base, 2026-12-16

The base of the change `greengage-index-paths` (its task 1.2), taken
before any code of it: the queries derived from TPC-H over the schema
with the indexes of their keys, under both planners, and the families
`index` and `indexjoin` of `bench/pg` on the cluster. Tessera as it
stands leaves every read by an index on Greengage to the core: the
scan's index modes are built only from PostgreSQL 18, and the join
takes no lookup on Greengage.

- **Tessera**: the branch `greengage-index-paths`, whose C code is
  `main`'s at f493ce94; release, installed into the cluster's tree
  ([source-tpch.txt](source-tpch.txt),
  [source-index.txt](source-index.txt): the same libraries). TPC-H ran
  with the tools of the branch's first two commits before the fixes of
  their review, which change neither its times nor its answers. The
  families ran from the working tree before the fixes were committed:
  the SQL of their `source/` is the committed one but for the check of
  answers, which then sorted every answer, an ordered one too, and the
  revision their `source.txt` names was amended since. The family
  `indexjoin` ran again after its case `clustered` was added and the
  setup put `bench_four` back in its key's order on each segment.
- **Greengage, cluster and machine**: as in
  [the base of `greengage-gporca`](../2026-12-14-greengage-gporca/README.md):
  three primaries on one machine, TCP interconnect, autovacuum off; an
  Apple M5 Pro on mains, the other sessions on the machine idle by
  agreement.
- **TPC-H**: scale factor 1, `--schema indexed`, heap tables and
  tables append-optimized by column. Without `--gporca`, both modes
  plan with PostgreSQL's planner, under which Greengage turns nested
  loops off by default; with `--gporca on,off`, both plan with GPORCA.
  On is `tessera.enable` on.
- **The families**: `bench/pg`'s data set at scale 1, its tables
  spread over the segments by their key, which keeps the order of
  their rows on a segment only roughly but for `bench_four`'s, put
  back in its key's order, and `bench_idx`'s copies
  append-optimized by column and by row; `ATTACH=7400`, under
  PostgreSQL's planner (`PGOPTIONS='-c optimizer=off'`), 11
  repetitions a case and mode. Each case answered the same in both
  modes before it was timed.

## Answers

`cargo tpch check --attach 7400 --schema indexed --storage heap`, run
e5eI9z ([tpch-answers-heap.txt](tpch-answers-heap.txt)), and the same
with `--gporca on,off`, run tyiVPM
([tpch-answers-heap-gporca.txt](tpch-answers-heap-gporca.txt)): the 22
answers are the published ones in both modes. Each timed run below
checks its answers too, and all four found 22 of 22.

## Census

What the core reads by an index in TPC-H's plans with Tessera on,
from the column of `participation.txt` that counts the core's scans by
an index:

- **PostgreSQL's planner, heap** (run QD2f1h): 8 bitmap scans in Q04,
  Q05, Q06, Q10, Q14, Q15 (two) and Q20. Six feed a `TessPack`, two a
  Redistribute Motion (Q14, Q20). No nested loop: the planner's are
  off. Over the tables by column (run ObpG7J), the same 8.
- **GPORCA, heap** (run ujqisT): 23 index scans and 1 bitmap scan in
  15 queries. Thirteen index scans are the inner side of GPORCA's
  nested loop, in Q02, Q05, Q07, Q08, Q09, Q10, Q11, Q20 and Q21; 6
  feed a `TessPack` (Q03, Q04, Q06, Q07, Q08, Q10); 3 a Redistribute
  Motion (Q05, Q14, Q20); one the core's aggregate of Q15. Q19's
  bitmap scan is the inner side of a nested loop.
- **GPORCA, by column** (run YrMN4U): 16 bitmap scans in 9 queries,
  15 of them the inner side of a nested loop (Q02, Q07, Q08, Q09, Q11,
  Q19, Q20, Q21) and one under a Redistribute Motion (Q14). GPORCA
  reads these tables by an index only through a bitmap.

## TPC-H

`cargo tpch run --attach 7400 --schema indexed`, one warm-up and 11
pairs in ABBA order; the ratio is the median with Tessera over the
median without it.

- **Heap, PostgreSQL's planner** (run QD2f1h,
  [tpch-heap.md](tpch-heap.md)): 0.516 by the geometric mean of 22;
  the medians sum to 4.56 s without Tessera and 2.09 s with it; 21
  faster by more than 3 %, none slower, Q06 even (0.994), its read of
  `lineitem` the core's bitmap scan.
- **Heap, GPORCA** (run ujqisT,
  [tpch-heap-gporca.md](tpch-heap-gporca.md)): 0.587, 0.572 over the
  21 with Tessera's nodes; 7.70 s and 4.85 s; 17 faster, Q22 slower
  (1.244, its interval 0.910 to 1.473), 4 even: Q06, Q15, Q19 and
  Q20, each reading by an index in the core.
- **By column, PostgreSQL's planner** (run ObpG7J,
  [tpch-ao-column.md](tpch-ao-column.md)): 0.419; 4.53 s and 1.63 s;
  20 faster, none slower, Q06 and Q22 even.
- **By column, GPORCA** (run YrMN4U,
  [tpch-ao-column-gporca.md](tpch-ao-column-gporca.md)): 0.523, 0.507
  over 21; 12.57 s and 9.99 s; 16 faster, Q22 slower (1.191, 1.104 to
  1.377), 5 even. Q09 takes 6.86 s without Tessera and 6.82 s with
  it, Q08 0.83 s and 0.81 s: their bitmap scans run once per outer row
  of the nested loop, which Tessera does not take. This run took 318
  s, past the five minutes a run may take: Q09's 22 timed executions
  alone took two and a half minutes. It is kept as the base, its overrun
  said; the next run of these tables under GPORCA times Q09 apart.

## Reads by an index

The family `index`, run Vnr5hg ([index.txt](index.txt), the plans of
the append-optimized cases in [index-ao-plans.txt](index-ao-plans.txt),
in milliseconds, the median of 11).

- **Append-optimized tables.** PostgreSQL's planner reads
  `bench_idx`'s copies by a bitmap at 1, 5 and 25 rows in a thousand.
  With Tessera on, the bitmap scan feeds a `TessPack`.
  - By column: the core's bitmap takes 4.29, 4.98 and 5.99 ms with
    Tessera on (`aoc_bm_`), the whole table read in batches 2.92, 5.25
    and 6.41 (`aoc_scan_`). Batches beat the bitmap at one in a
    thousand, by 0.68 of its time. At five and at 25 they take 1.05
    and 1.07 of it. One plan read under two names spreads as far:
    `aoc_5` and `aoc_25`, whose plan is `aoc_bm_`'s, read 4.62 and
    6.19 ms, so the batches tie at five and lose a little at 25, their
    6.41 ms above the 90th percentile of both.
  - By row: the bitmap takes 4.61, 6.13 and 7.15 ms, the batches 8.54,
    11.13 and 12.40. The bitmap always wins.
- **Heap.** Tessera's modes of the scan are not built on PostgreSQL
  12, so with Tessera on each heap case reads by the core's index,
  under a `TessPack` where a node of Tessera reads its rows, or with
  Tessera's scan of the whole table where its cost is lower. The
  cases the core reads by an index in both modes, Tessera's nodes
  above it, gain where Tessera groups many rows (`ios_group` 0.78,
  `ix_short` 0.93) and lose a little where they are few: `bm_sparse`
  1.15 (4.76 against 4.12 ms), `ios_sparse` 1.11, `brin_week` 1.06,
  `bm_both` 1.04. Where Tessera reads the whole table, it gains at a
  large share (`ix_third` and `ix_half` 0.25, `ios_half` 0.26,
  `bm_third` 0.34, `bm_dense` 0.42, `ix_range` 0.70) and loses against
  the core's index-only scan of a fifth (`ios_fifth` 1.19). The others
  are even.

## Joins by an index

The family `indexjoin` ([indexjoin.txt](indexjoin.txt),
[indexjoin-nestloop.txt](indexjoin-nestloop.txt), their tools and
build in [source-indexjoin.txt](source-indexjoin.txt)), whose inner
tables
are spread over the segments by the key of the join in most cases.

- **As Greengage is set up** (run BW4fcR), with nested loops off: the
  core's hash join takes 25 to 30 ms in most cases of inner joins,
  and Tessera's 0.27 to 0.38 of that; `four` 3.3 ms, its inner rows
  read by the index of `o4` in both modes, and `hot_key` 86.
  `text_key` and `semi_shuffled` keep the core's join with Tessera on
  (0.88 and 0.60: Tessera's nodes around it).
- **Nested loops on** (run 77AWR2, `-c enable_nestloop=on`): without
  Tessera, the core reads the inner table by its index in a nested
  loop in 19 of the 23 cases, in 2.3 to 6.6 ms; `hot_key`, whose key
  repeats, takes 191 ms. With Tessera on, the core keeps its loop in
  15 cases: in 14 at 0.65 to 1.11 of its time, and in `clustered` at
  0.46, whose outer table holds four times the rows of the others'. It
  leaves the loop for a hash join in the other four: `text_key` for
  the core's (3.71, 24.5 against 6.61 ms), `date_key` (2.33, 8.71
  against 3.73) and `scattered` (2.02, 8.25 against 4.08) for
  `TessHashJoin`, which builds its table from the 5,000 outer rows
  sent to every segment and reads the whole inner table against it;
  `hot_key` gains (0.35).

The loop reads a few rows of the inner table where Tessera's join
reads all of it: the room a lookup has to take, and what the probe of
the change measures first.
