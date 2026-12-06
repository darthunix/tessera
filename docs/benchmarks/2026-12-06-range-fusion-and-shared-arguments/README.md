# Range fusion and shared arguments of aggregates, 2026-12-06

A count of two hypotheses taken from reading pg_cpjit, a copy-and-patch
JIT and page-batch scan for PostgreSQL. Each is bounded from above by a
pair of queries that differ in exactly the work the idea would remove.
Neither went on; [docs/hypotheses.md](../../hypotheses.md) records why.

- **Tessera** `41a14d39`, release, installed into a copy of the
  PostgreSQL below, so that no other session's install changed.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu (a copy of
  `~/git/tessera-duckdb/target/pg19`).
- **Data**: TPC-H at scale factor 1 (a copy of the cluster of
  `cargo tpch`), `lineitem` 879 MB, all of it in `shared_buffers` (2 GB)
  by `pg_prewarm`. Every plan's nodes are Tessera's, every buffer a hit
  ([plans.txt](plans.txt), the warm-up, which ran before `e1` and `e2`
  were added).
- **One process**: `max_parallel_workers_per_gather = 0`, `jit = off`.
- **Counts**: `EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)`, the
  line `Execution PMU`; cycles decide, instructions beside them.
- **Rounds**: one warm-up of every query, then 11 rounds; a round is one
  session that runs every query of [queries.sql](queries.sql) in turn.
  The medians are taken over the 11 ([raw.txt](raw.txt),
  [series.txt](series.txt)).
- **Machine**: Apple M5 Pro on mains power; `spotlightknowledged` held
  one core at 100 % through the whole run. The other sessions on the
  machine ran nothing heavy during it.

## The hypotheses and the threshold, fixed before the count

1. **Range fusion.** `x >= a AND x < b` as one unsigned compare,
   `(x - a) < (b - a)`. Today the second clause is a pass of its own
   over the rows that passed the first, so fusion removes at most one
   such pass. Its bound: `r2 - r1`, two `count(*)` over `lineitem`, `r1`
   with `l_shipdate < 1995-01-01`, `r2` with it and `l_shipdate >=
   1992-01-01`, which every row passes (the least date is 1992-01-02).
   The second clause of Q6 compares a date with a `timestamp`, so `e2 -
   e1` prices that form too: `e1` has the clause every row passes, `e2`
   adds `l_shipdate < date '1998-01-01' + interval '1' year`, which
   every row passes as well. In Q6, 72.3 % of the rows reach its second
   clause on the date ([extra.txt](extra.txt)), so its bound is 0.723
   times the larger price.
2. **Shared subexpressions of aggregates' arguments.** Q1 computes
   `l_extendedprice * (1 - l_discount)` twice, in two sums; sharing it
   removes one of the two. Its bound: `c2 - c0`, `c2` summing the
   product, `c0` summing `l_extendedprice`, both with `avg(l_discount)`,
   so that the column is read in both, as it is in Q1.

A hypothesis goes on when its bound is at least 3 % of the cycles of
its query of TPC-H: Q6 for the first, Q1 for the second.

## Results

Medians of 11 rounds, millions:

| query | cycles | instructions |
|---|--:|--:|
| `q01`, first query of a session | 2 767.5 | 16 582.9 |
| `q01`, second query of a session, 5 runs | about 2 536 | 16 267 |
| `q06` | 544.8 | 3 035.5 |
| `r1` | 341.8 | 2 031.9 |
| `r2` | 363.9 | 2 217.3 |
| `e1` | 322.6 | 1 976.8 |
| `e2` | 343.6 | 2 165.5 |
| `c0` | 626.2 | 3 830.9 |
| `c2` | 845.2 | 5 285.4 |

- One pass of a clause on the date: `r2 - r1` = 22.1 million cycles,
  3.7 cycles and 31 instructions a row; `e2 - e1` = 21.0 million, 3.5
  cycles and 31 instructions a row. Per round the differences ran from
  16 to 44 million.
- Range fusion in Q6, scaled by the rows that reach the second clause:
  0.723 × 22.1 / 544.8 = 2.9 % of its cycles by the difference of
  medians, 3.1 % by the median of the rounds' differences. The scaling
  assumes the pass costs by the rows it checks; the second count below
  prices it directly.
- The product in Q1: `c2 - c0` = 219.0 million cycles, 37 cycles and
  246 instructions a row, 207 to 233 million per round; 219 / 2 536 =
  **8.6 %** of Q1's cycles. This bound also holds the difference
  between summing a product of four decimal places and a column of
  two, which sharing would not remove; the count does not separate the
  two.

## The second count: the clause over batches as in Q6

The reviews of the first count found that the scaling by 0.723 assumes
a pass over a masked batch costs by its rows, while binding the clause
and counting the mask happen once a batch, and nearly every batch of
`lineitem` holds rows past 1994-01-01. The second count, written down
before it ([queries2.sql](queries2.sql)), prices the second clause over
the batches Q6's first clause leaves: `r4` checks `l_shipdate >=
1994-01-01` alone, which 72.3 % of the rows pass; `r3t` adds `l_shipdate
< date '1998-01-01' + interval '1' year`, a `timestamp` bound as in Q6,
and `r3` a date bound, 1999-01-01, both passed by every row that
reaches them. Each session read `lineitem` once before the counted
queries. The bound is the median of the rounds' differences over Q6's
median, the difference of medians beside it; the threshold is the same.
11 rounds; the indexer no longer held a core ([raw2.txt](raw2.txt),
[result2.txt](result2.txt), [plans2.txt](plans2.txt); the plans of
`e1` and `e2` of the first count are in [plans-e.txt](plans-e.txt)).

| query | cycles, millions | instructions, millions |
|---|--:|--:|
| `r4` | 340.0 | 1 980.0 |
| `r3t` | 349.4 | 2 145.4 |
| `r3` | 345.7 | 2 141.8 |
| `q06` | 533.0 | 3 035.7 |

- `r3t - r4`: 14.3 million cycles by the median of the rounds'
  differences, **2.68 %** of Q6's cycles; 1.76 % by the difference of
  medians. Per round 6.6 to 21.2 million, 1.2 to 4.0 % of Q6; 3
  rounds of the 11 exceed the threshold.
- `r3 - r4`: 9.1 million, 1.70 %; 1.05 % by the difference of medians.
- Below the threshold by both estimates: fusion would save at most
  that pass. The count assumes a clause's pass costs the same whatever
  share of its rows passes: every row that reaches `r3t`'s second
  clause passes it, while Q6's drops most of them.
- The pass costs 27.6 instructions a row of `lineitem`, 38 a row that
  reaches it, against 31 a row for a pass over whole batches: the
  instructions go mostly by the batch. Its cycles, 14.3 million against
  22.1 for a whole pass in the first count, did not show it; the two
  counts ran under different conditions of the machine.

## A trap of the count

The first query of a new session paid about 230 million cycles and 316
million instructions more than the same query later in the session:
the backend's first touch of the pages of `shared_buffers`, whose
faults macOS counts to the process. Every round ran `q01` first, so its
denominator was taken from [q01_second.txt](q01_second.txt), five
sessions that read `lineitem` once before Q1. The other queries never
ran first.

## Refused on the way

Expressing the shared product by a subquery with `OFFSET 0` takes
another path, through `TessPack` and a Subquery Scan, and took 3 377
million cycles against Q1's 2 738, each the first query of its
session ([extra.txt](extra.txt)); it is no measure of sharing.
