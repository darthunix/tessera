# GPORCA's partitioned tables on Greengage 7: the base, 2026-12-15

The base of the part of the change `greengage-gporca` that reads
GPORCA's partitioned tables in batches (its task 4.1), taken before
any code of it: the census of GPORCA's plans over tables partitioned
by date, and the times of GPORCA alone against Tessera as it stands,
which leaves every dynamic scan and every join over a partition
selector to the core.

- **Tessera**: `greengage-gporca-partitions` at b8b4f6e6, which adds
  the partitioned tables to the tools on `main` at 537bb740, before
  the fixes of the tools' review (the branch keeps them in the same
  commits, 9f3172eb and 460badf2); release,
  installed into the cluster's tree
  ([source-tpch.txt](source-tpch.txt),
  [source-clickbench.txt](source-clickbench.txt)).
- **Greengage, cluster and machine**: as in
  [the base of the change](../2026-12-14-greengage-gporca/README.md):
  three primaries on one machine, TCP interconnect, autovacuum off,
  the tables append-optimized by column; an Apple M5 Pro on mains, the
  other sessions on the machine idle by agreement, a system process
  (`mediaanalysisd`) busy on one core through all the runs.
- **The tables.** TPC-H at scale factor 1 with `--partitioned`:
  `lineitem` by month of `l_shipdate` and `orders` by month of
  `o_orderdate`, 84 partitions each, and the table of days of the
  queries P1 to P4. ClickBench's 10 million rows of the base with
  `--partitioned`: `hits` by day of `eventdate`, 31 partitions.
- **Modes.** Both modes plan with GPORCA (`--gporca on,off`); on is
  `tessera.enable` on.
- **Storage.** Append-optimized by column, the cluster's default, as in
  the base of the change. The tools load heap partitions too
  (`--storage heap`); their times come with the dynamic scan of heap
  partitions, as the base side of its measurement.

## Answers

- **TPC-H** (`cargo tpch check --attach 7400 --partitioned --gporca
  on,off --queries all,joined`, run GDvTsi,
  [tpch-answers.txt](tpch-answers.txt)): the 22 answers are the
  published ones in both modes, and P1 to P4, which have none, give
  the same answer in both.
- **ClickBench** (`cargo clickbench check --attach 7400 --partitioned
  --modes off,on --gporca on,off`, run FWYJD2,
  [clickbench-answers.txt](clickbench-answers.txt)): 43 answers the
  same in both modes, each with as many rows as in the check of the
  table without partitions (run 8OfOvz); the check keeps no values to
  compare beyond that.

## Census

In TPC-H's plans (run GDvTsi), GPORCA reads the two tables by 37
`Dynamic Seq Scan`s, in every query but Q02, Q11 and Q16, which read
neither. It leaves out partitions when it plans in 11 queries: Q01
reads 81 of 84, Q03 46 and 39, Q04 3, Q05 12, Q06 12, Q07 and Q08 24,
Q10 3, Q14 1, Q15 3, Q20 12. TPC-H joins no table by its date, so a
`Partition Selector` comes only in P1 to P4, one each, on the inner
side of the hash join to the days, above a Broadcast Motion. Of the
66 hash joins, 60 are `TessHashJoin`; Q15's two, under the `Sequence`
of a common table expression, and the four over a selector are the
core's.

In ClickBench's plans ([clickbench-plans.txt](clickbench-plans.txt)),
each of the 43 queries reads `hits` by a `Dynamic Seq Scan` under a
`TessPack`: Q43 2 partitions of 31, the others all 31. ClickBench has
no join.

## TPC-H

`cargo tpch run --attach 7400 --partitioned --gporca on,off --queries
all,joined`, one warm-up and 11 pairs in ABBA order; the ratio is the
median with Tessera over the median without it, with its 95 %
interval ([tpch.md](tpch.md), [tpch-timings.csv](tpch-timings.csv),
run lVW9UQ).

- The geometric mean of the ratios is 0.723 over the 26 queries, 0.713
  over the 25 with Tessera's nodes; 19 faster by more than 3 %, 2
  slower, 5 even. The medians of the 22 queries sum to 3.97 s without
  Tessera and 2.67 s with it; at step 3.5 over the same tables without
  partitions, run MM21qd, 4.92 s and 1.88 s, a ratio of 0.431.
- The queries whose work is mostly the scan of `lineitem` gain least:
  Q06 1.026 [0.942, 1.106], Q19 0.970, and Q05 0.985 and Q08 1.022,
  whose joins read it too. Q01 is 0.526: Tessera's grouping over the
  core's scan.
- Q22 is slower by more than the threshold: 1.078 [1.054, 1.101]. Its
  plan reads `orders` by a dynamic scan under a `TessPack` into a
  `TessHashJoin`. Without partitions it was 0.939 at step 3.5, with an
  interval from 0.745 to 1.466. It is the first query to look at once
  the dynamic scan reads in batches.
- P1 is 1.064 of 2.3 ms. In this run the table of days held no day of
  1991, so its hash join found nothing to build and never read
  `lineitem`; the review of the tools found it, and the table now
  holds 1991, which no partition holds, so P1 reads days the selector
  matches to no partition. Its base in that form is the base side of
  the first measurement that times it. P2 is 0.781, P3 0.697, P4 0.675:
  Tessera's grouping over the core's join and scan.
- The column "rows via Tessera" of this run counts no dynamic scan,
  which the tool did not know before the fixes of task 4.1: Q01 shows
  0 % of no rows read, Q14 100 %, the rows of `part` alone. The census
  above reads the plans themselves.

## ClickBench

`cargo clickbench run --attach 7400 --partitioned --tries 5`, one mode
a run: GPORCA alone (`--mode off --gporca off`, run qWaThs,
[clickbench-off.txt](clickbench-off.txt)) and Tessera as it stands
(`--mode on --gporca on`, run TSKgu0,
[clickbench-on.txt](clickbench-on.txt)); the hot time the least of
the tries after the first, the means geometric of the hot times plus
10 ms ([clickbench-report.txt](clickbench-report.txt)).

- GPORCA alone 0.353 s, Tessera 0.319 s, a ratio of 0.90. Over the
  table without partitions at step 3.5, runs KxDBMG and OzzQ7A, 0.361
  s and 0.206 s: the dynamic scan, read row by row and packed into
  batches, takes most of what Tessera gained.
- The groupings still gain where they cost most: Q16 0.54, Q30 0.54,
  Q36 0.58, Q28 0.65. Fourteen queries take 1.03 to 1.12 of GPORCA's
  time, Q27 the most; a run a mode is one state of the machine, so they
  are not read query by query.
