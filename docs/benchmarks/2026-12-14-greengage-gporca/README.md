# GPORCA alone against Tessera on Greengage 7: the base, 2026-12-14

The base of the change that puts Tessera's nodes in GPORCA's plans,
taken before any code of it: the times of GPORCA alone, of
PostgreSQL's planner alone and with Tessera, on TPC-H at scale factor
1 and on the 43 queries of ClickBench over 10 million rows, and a
census of the nodes of GPORCA's plans. Until the change, a query with
both `optimizer` and `tessera.enable` on fails, so no run here has
GPORCA and Tessera together.

- **Tessera**: `greengage-gporca` at a23c32ab, 2defae0a once the branch
  moved onto `main`, which changes only the bench tools against `main`
  at 7e7952da; release, its libraries
  installed into the cluster's tree ([source-tpch.txt](source-tpch.txt),
  with their hashes).
- **Greengage, cluster and machine**: as in
  [the run of 2026-12-10](../2026-12-10-greengage/README.md): the same
  build of the server, three primaries on one machine, TCP
  interconnect, `shared_buffers` 125 MB, autovacuum off, the tables
  append-optimized by column; an Apple M5 Pro on mains, the other
  sessions on the machine idle.
- **Modes.** Off is `tessera.enable` off, on is `tessera.enable` on;
  the tools' option `--gporca off` has mode off plan with GPORCA,
  `optimizer` on, while mode on keeps PostgreSQL's planner.
  `statement_mem` is 1 GB.

## TPC-H

`cargo tpch run --attach 7400`, one warm-up and 11 pairs in ABBA
order, the answers checked against the published ones and between the
modes ([bench/tpch](../../../bench/tpch/README.md)). The ratio is the
median with Tessera over the median without it.

- **PostgreSQL's planner, Tessera on against off**
  ([tpch-pg.md](tpch-pg.md)): 0.366, the medians summed 4.04 → 1.33 s,
  the figures of the run of 2026-12-10.
- **Tessera on with PostgreSQL's planner against GPORCA alone**
  (`--gporca off`, [tpch-gporca.md](tpch-gporca.md)): 0.366, the
  medians summed 4.95 → 1.61 s; every query faster by more than 3 %,
  from 0.125 (Q04) to 0.879 (Q22).

All 22 answers are the published ones in every run.

The two runs do not share a state of the machine. Mode on is the same in
both, and its medians in the run with GPORCA are 1.08 to 1.40 times
those of the other, every query slower: the whole run went slower. So
GPORCA alone and PostgreSQL's planner alone are compared through that
common mode, the ratio of the ratios, not by their times: by it, GPORCA
alone takes 0.999 of the time of PostgreSQL's planner alone in the
geometric mean of the 22 queries, from 0.55 (Q15) to 1.71 (Q04). A
comparison of Tessera with GPORCA reads the ratios of one run, whose
pairs share the state.

[tpch-pg-first.md](tpch-pg-first.md) is the first run of PostgreSQL's
planner, kept: it started a minute after the cluster restarted and
the ClickBench table was loaded, while the segments still wrote
checkpoints every 10 to 20 seconds, and Q01 to Q12 took 1.4 to 1.7
times as long in both modes as in the repeat. Its ratio, 0.356, holds,
as a pair shares the state; its times do not.

## ClickBench

The table `hits` comes from the 10 files `hits_0`, `hits_10`, ...,
`hits_90` of ClickBench's `athena_partitioned`.
`cargo clickbench check --attach 7400 --modes off,on --gporca off`
finds Tessera on with PostgreSQL's planner giving GPORCA's answers to
all 43 queries ([clickbench-answers.txt](clickbench-answers.txt)).
`cargo clickbench run --attach 7400 --tries 5` timed mode off, mode
on, and mode off with `--gporca off`, one run each
([clickbench-off.txt](clickbench-off.txt),
[clickbench-on.txt](clickbench-on.txt),
[clickbench-gporca.txt](clickbench-gporca.txt));
[clickbench-report.txt](clickbench-report.txt) sets them side by side.

The geometric means of the hot times plus 10 ms are 0.350 s for
PostgreSQL's planner alone, 0.137 s with Tessera, 0.373 s for GPORCA
alone. Each mode is a run of its own, so a ratio between them carries
the drift of the machine between runs, which TPC-H shows to reach
20 % and more; these are the coarse figures, and the change compares
Tessera with GPORCA in pairs.

## The census of GPORCA's plans

The plans are those GPORCA gave mode off:
[tpch-gporca-plans.txt](tpch-gporca-plans.txt) holds each TPC-H
plan's tree of nodes, read from the run's plans in JSON, and
[clickbench-gporca-plans.txt](clickbench-gporca-plans.txt) the plans
of ClickBench whole.

TPC-H, 22 plans:

- scans: 85 `Seq Scan`, one bitmap scan (Q20);
- hash joins: 53 inner, 3 semi, 3 right, 2 anti and one `NOT IN`;
  3 nested loops (Q11, Q20, Q22);
- groupings: 9 in one stage by hashing; 17 in two stages, whose final
  stage is by hashing in 4, without keys in 7 and over sorted input
  in 6 (Q01, Q04, Q07, Q08, Q09, Q12); 2 in one stage over sorted
  input (Q18, Q22); a `DISTINCT` aggregate as two groupings in one
  stage (Q16);
- 18 `Sort`, 10 `Limit`;
- what breaks a chain of batches: a `Sequence` with 3 `Shared Scan`
  (Q15), 2 `Materialize` (Q11, Q22), one `Result` (Q18);
- 88 Motions.

ClickBench, 43 plans:

- 43 `Seq Scan` of `hits`, a filter in most;
- groupings: 10 in one stage by hashing; 22 in two stages, 9 without
  keys, 12 by hashing, 11 of them with GPORCA's streaming partial
  stage, and one whose final stage is over sorted input (Q8); one in
  one stage over sorted input (Q43); `DISTINCT` aggregates as two
  groupings in one stage (Q9, Q11, Q12, Q14) and as three stages
  (Q23);
- 33 `Sort`, 59 `Limit`;
- 6 `Result` (Q25, Q27, Q28, Q29);
- 80 Motions.

In the forms the design takes, the census finds one common form it
leaves out: a final stage over sorted input, a `Sort` below a
`GroupAggregate` above the Motion, in 6 of TPC-H's 22 queries, and the
two stages of each stay the core's under the design's rule.
