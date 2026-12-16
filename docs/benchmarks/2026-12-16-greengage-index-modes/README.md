# The scan's index modes on Greengage 7: the measurement, 2026-12-16

The measurement of the change `greengage-index-paths` after the port
of `TessHeapScan`'s modes by an index, by an index alone and by a
bitmap to PostgreSQL 12 (its task 2.6), against
[its base](../2026-12-16-greengage-index-paths/README.md), taken before
any code of the change. The machine, the cluster's data and its
settings are the base's: three primaries of a demo cluster on one Apple
M5 Pro, on mains, the other sessions idle by agreement, `pg_pmu` not
preloaded. The server's version string names the base's build; the
hash of its file differs (the `source-*.txt` of both records).

- **Tessera**: the branch `greengage-index-paths`, release. The final
  runs at 10b92d5d ([source-index.txt](source-index.txt),
  [source-tpch-heap.txt](source-tpch-heap.txt)), whose code is that of
  the fix of the batch's pins below, b330b42f. The runs before the fix
  at 0d6a0e40 ([source-tpch-ao-column.txt](source-tpch-ao-column.txt)),
  the code of 94b1dd47 before its messages were reworded; the fix does
  not touch the code of the tables by column.
- **The threshold** of the design: no query of TPC-H slower with
  Tessera than without by more than 5 % beyond the spread of its
  pairs, no case of the family `index` by more than 5 % beyond the
  spread its report gives. A case of the family is past it when its
  median with Tessera is over 1.05 times the median without and its
  10th percentile above the other's 90th. A case past it gets a
  profile, then a rule that leaves its form to the core, or the change
  stops and asks.

## TPC-H

`cargo tpch run --attach 7400 --schema indexed`, PostgreSQL's planner,
one warm-up and 11 pairs in ABBA order; the ratio is the median with
Tessera over the median without it. Each run found the 22 answers the
published ones in both modes.

- **Heap** (run Xhml4L, [tpch-heap.md](tpch-heap.md)): 0.519 by the
  geometric mean, the base 0.516. The scan's bitmap mode now reads
  `lineitem` and `orders` in the seven queries whose plans had the
  core's bitmap scans under a `TessPack` or a Motion: Q06 0.917 (the
  base 0.994), Q15 0.866 (0.888), Q20 0.752 (0.793), Q04, Q05, Q10 and
  Q14 as in the base. Q09, 0.551 against 0.440, changed its plan in
  both modes, with no read by an index in either: `cargo tpch run`
  analyzes the tables before it runs, and the estimate of `part` fell
  from 2,694 rows to 673
  ([q09-off-before-pins.json](q09-off-before-pins.json),
  [q09-off.json](q09-off.json)). Q22, 1.164 with the interval 0.724 to
  1.277, keeps the base's plan; its spread covers the threshold. A
  first run before the fix of the pins, v4CcAc
  ([tpch-heap-before-pins.md](tpch-heap-before-pins.md)), gave 0.501,
  Q06 0.923 and Q20 0.680. The times without Tessera of run Xhml4L are
  16 to 21 % above the base's, its load average 4.75 at the start: the
  ratios compare times of one run.
- **By column** (run 2I1R5s, [tpch-ao-column.md](tpch-ao-column.md)):
  0.410, the base 0.419. The plans with Tessera are the base's: the
  tables' bitmap scans stay the core's. Q09's plan without Tessera
  changed the order of a join's inputs.

## The family index

`PGOPTIONS='-c optimizer=off' ATTACH=7400 bench/pg/run.sh measure
index`, 31 repetitions a case and mode (the base had 11); run UQRaNW
([index.txt](index.txt)), and before the fix of the pins ifToES
([index-before-pins.txt](index-before-pins.txt)) and a rerun of the
cases past the threshold, WoYBdU
([index-before-pins-rerun.txt](index-before-pins-rerun.txt)).

- **Gains.** The scan's own modes read in batches where the base had
  the core's scan by an index, or Tessera's scan of the whole table:
  the BRIN cases 0.47 to 0.64 (the base 0.99 to 1.06), `ix_filter`
  0.49 (1.02), `ix_short` 0.54 (0.93), `ix_range` 0.43 (0.70, the whole
  table), `ix_rows` 0.79 (1.01), `ios_count` 0.84 (1.03), `ios_sum`
  0.86 (1.00).
- **Past the threshold**, three cases:
  - `ix_order`, 3 % of the rows by the index of `id` in its order to
    an ordered Motion and a limit's offset: 1.125 and 1.133 before the
    fix, 1.077 after it; the base 0.952, the core's scan alone. Below.
  - `ios_sparse`, a count of 1 % of the rows by an index alone, half a
    millisecond: 1.087, 1.077 and 1.202 in the three runs; the base
    1.109, with the core's scan under a `TessPack`. Below.
  - `ios_fifth`, a count of 20 %: 1.128, 1.42 and 1.184, with the
    plan of the base, 1.188, where Tessera reads the whole table
    against the core's scan by an index alone. On PostgreSQL master
    the case runs at 0.71 (`docs/benchmarks/2026-10-01`). Below.
- **Drift.** `aor_bm_1` ran 1.163 and 1.123 before the fix and 0.934
  after it, its plan the base's and its code untouched; the cases of a
  bitmap over the append-optimized tables move by 0.75 to 1.16 across
  the runs kept here, their plans the same.

## The batch's pins

A profile of segment 0's backend (`sample`, 8 s, `ix_order` looped by
`pgbench`, [profile-ix_order.txt](profile-ix_order.txt)) put the cost
of `ix_order` in the pins of pages. On a segment the rows of a range
of `id` lie on few pages but in turns: 20,166 rows on 44 pages of 32
kB, the page changing 13,471 times, 3.1 pages a batch of 64 rows but
43 runs of one page's rows (the query that counts them is in the same
file). The batch pinned a page for each run unless it was the page of
its last pin: some forty pins and releases a batch, each through the
backend's count of the buffer's pins (`GetPrivateRefCountEntry`) and
its resource owner's list (`ResourceArrayRemove` on a release). At the
top of the stack, `GetPrivateRefCountEntry` took 496 samples against
the core's 114, `UnpinBuffer` 516 against 335 and `ResourceArrayRemove`
240 against 133; under `keep_tuple`, the batch's pins took 130
samples.

The fix, b330b42f: a row's page is looked for among the batch's last
eight pins; a scan of pages, which gives each page once a batch, keeps
the check of the last pin alone. The batch's own pins fell to 11
samples, `UnpinBuffer` to 301, `ResourceArrayRemove` to 93, and
`ix_order` to 1.077. `GetPrivateRefCountEntry` still took 333 samples
against the core's 114, none of its lookups in the hash table: the
profile does not say why. The filter above the scan checks again the
index's condition the core's scan checked. On PostgreSQL master the
data keeps its order and the case runs at 0.88.

On PostgreSQL 19, counted by `pg_pmu`, the fix against its parent:

- **The family `index`**: the instructions of every case are the
  parent's to 0.04 % ([counts-instructions.md](counts-instructions.md),
  run ab-bTBxgg). The cycles of two rounds a side
  ([counts-cycles.md](counts-cycles.md), ab-wOAidO) moved with the
  control by up to 11 %; with the functions aligned to 64 bytes on
  both sides ([counts-cycles-aligned.md](counts-cycles-aligned.md),
  ab-nffT7A), 14 cases fewer, 7 the same, 5 more, the median change
  -1 %. Of the cases of an index alone, whose code the fix does not
  touch, `ios_rows` and `ios_sum` took 7 and 8 % more cycles unaligned
  and 3 and 2 % fewer aligned: the place of the code. `ix_order`,
  whose rows the look serves, took 1.4 % more aligned and 0.9 % more
  unaligned.
- **The family `indexjoin`**, the join's lookups, whose rows come from
  pages in any order: the instructions are the parent's in every case
  but `scattered`, 0.5 % more
  ([counts-indexjoin-instructions.md](counts-indexjoin-instructions.md),
  ab-2bKofE). The cycles, aligned, flagged `sparse` 10 % more,
  `pk_shuffled` and `scattered` 3 and 1 %
  ([counts-indexjoin-cycles.md](counts-indexjoin-cycles.md),
  ab-YIm2xH); three rounds of the flagged cases gave `sparse` 0.980,
  `pk_shuffled` 0.995, `scattered` 0.971, and flagged `pk` 2.5 % more,
  which the first run had at 1.003
  ([counts-indexjoin-cycles-repeat.md](counts-indexjoin-cycles-repeat.md),
  ab-XqkG22): the place of the code.

## The two counts by an index alone

`EXPLAIN ANALYZE` of each on the cluster, the end of the Gather
Motion, the median of 11 runs:

- **`ios_fifth`** reads 133,580 rows a segment of 667,670. Tessera's
  plan reads the whole table in batches under a `TessFilter`, 11.4 ms;
  the core's scan by an index alone takes 7.0 ms, and Tessera's own
  mode by an index alone, with `enable_seqscan` off, 4.4 ms. The
  ranking chooses the whole table: the plan above it costs 4,808
  against the core's 5,630, though its scan alone costs 9,540 against
  the scan by the index's 5,304.
- **`ios_sparse`** reads 6,814 rows a segment by Tessera's mode by an
  index alone; in one run each, its scan, its filter and its partial
  aggregate took as long as the core's scan and aggregate, within 0.1
  ms, and the filter
  checks again the index's condition, removing no row. The query takes
  half a millisecond, most of it dispatch.

## Append-optimized tables

The design's cases, the median with Tessera on, in milliseconds: the
core's bitmap scan under a `TessPack` (`ao*_bm_`) against Tessera's
reader of the whole table under a `TessFilter` (`ao*_scan_`), at 1, 5
and 25 rows in a thousand.

- **By column**: the bitmap 7.38, 6.16 and 6.06, the whole table 3.42,
  5.41 and 7.43; in the base 4.29, 4.98 and 5.99 against 2.92, 5.25
  and 6.41. At one row in a thousand the whole table took 0.46, 0.68
  and 0.72 of the bitmap's time in the three runs that read both
  (UQRaNW, the base, ifToES; the bitmap's 7.38 ms of UQRaNW is above
  its 3.96 and 4.29 of the others). At five it took 0.88 and 1.05 of
  it, at 25 1.23 and 1.07.
- **By row**: the bitmap 4.90, 6.58 and 7.26, the whole table 8.66,
  11.38 and 13.17. The bitmap always wins, the batches taking 1.73 to
  1.85 of its time.

By column, at one row in a thousand, the whole table in batches is the
faster: a reader of the table's blocks a bitmap names, in batches, has
room to win there. The roadmap's entry `greengage-ao-bitmap-reader`
keeps these numbers.
