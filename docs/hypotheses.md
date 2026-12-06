# Hypotheses not confirmed

Ideas that were measured and closed without being built. Each was
written down as a hypothesis before the count, with a threshold or the
gain expected, as [measuring.md](measuring.md) asks; the count fell
short of it, or could not separate the gain, and the maintainer closed
it. The page keeps them so that none is tried again without a new
fact: each entry names what was not measured, and a count of that is
the fact that reopens it. An idea refused without a measurement is in
"Decided against" of [the roadmap](../openspec/roadmap.md) instead.

An entry says:

- **Idea**: what would change, and where it came from;
- **Threshold**: the gain that would have taken it on, or the gain
  expected, fixed before the count;
- **Counted**: on what machine, core and data, by which tool, and the
  numbers;
- **Not counted**: what would reopen it;
- **Run**: the folder of `docs/benchmarks/` that keeps the run;
- **Closed**: by whom, and when.

## Range fusion in filters

- **Idea**: two clauses of one range on one column, `x >= a AND x <
  b`, checked as one unsigned compare, `(x - a) < (b - a)`, in one
  pass over the batch instead of two. pg_cpjit, a copy-and-patch JIT
  and page-batch scan for PostgreSQL, fuses such clauses on `int4`,
  `date` and `float8`.
- **Threshold**: at least 3 % of the cycles of TPC-H's Q6, whose two
  clauses on `l_shipdate` are such a range.
- **Counted**: Apple M5 Pro, PostgreSQL 19, TPC-H at scale factor 1
  in memory, one process, pg_pmu. Fusion saves at most the pass of the
  second clause. Over the batches Q6's first clause leaves, where 72 %
  of the rows reach it, that pass costs 14.3 million cycles by the
  median of 11 rounds' differences, **2.7 %** of Q6's 533 million;
  1.8 % by the difference of medians. A pass over whole batches costs
  3.5 to 3.7 cycles and 31 instructions a row, whether the bound is a
  date or a `timestamp`; over masked ones 38 instructions a row that
  reaches it: the cost goes mostly by the batch.
- **Not counted**: a source whose rows cost less to read than the
  heap's, such as the Parquet source, where a clause's pass weighs
  more; a processor other than the M5 Pro. The cost of a clause itself,
  31 instructions a row, is a finding of its own in "Not placed" of the
  roadmap.
- **Run**:
  [2026-12-06-range-fusion-and-shared-arguments](benchmarks/2026-12-06-range-fusion-and-shared-arguments/README.md).
- **Closed**: the maintainer, 2026-12-06.

## Shared subexpressions of aggregates' arguments

- **Idea**: a subexpression that two aggregates' arguments share
  computed once a row, as `l_extendedprice * (1 - l_discount)` in
  TPC-H's Q1, where `sum_disc_price` and `sum_charge` both hold it.
  TessAgg already computes once an argument equal to another as a
  whole, such as the argument of `sum(x)` and `avg(x)`; pg_cpjit
  interns every node of its expressions.
- **Threshold**: at least 3 % of Q1's cycles.
- **Counted**: on the same stand. Summing the product rather than
  `l_extendedprice` costs 37 cycles and 246 instructions a row, at most
  **8.6 %** of Q1's 2 536 million cycles. The bound is above the
  threshold, but it also holds summing a value of four decimal places
  rather than two, which sharing would not remove, and the count does
  not separate the two. Among TPC-H's queries Q1, Q8 and Q14 repeat a
  subexpression across aggregates, Q8 through a subquery's column. The
  maintainer judged the gain not shown.
- **Not counted**: the cost of the product apart from the cost of
  summing a wider value; a workload whose aggregates share a costlier
  subexpression.
- **Run**:
  [2026-12-06-range-fusion-and-shared-arguments](benchmarks/2026-12-06-range-fusion-and-shared-arguments/README.md).
- **Closed**: the maintainer, 2026-12-06.

## A reading of numeric without division

- **Idea**: `Decimal::read` (`crates/tessera-kernels/src/decimal.rs`)
  brings a stored numeric to its scale by dividing by a power of ten
  from a table, an `udiv` for nearly every value with cents; the
  extension pg_genexec reads `numeric(15,2)` by dividing by the
  constant 100, which a compiler turns into a multiply. The division is
  one part of the first hypothesis of the roadmap's `numeric-reading`,
  a fast path of numeric parsing for the short header and the scale of
  the sum; the rest of that fast path was not counted.
- **Threshold**: none for the first try, which was expected to gain a
  few per cent of reading's cycles at most; the second confirms it if
  the cycles of `twin_ten_numeric` fall by at least 1 % beyond the
  move of the core's run of the same case.
- **Counted**: Apple M5 Pro, PostgreSQL 19, release, against `main` at
  `41a14d39`, by `cargo ab measure --counters --cycles` in two rounds,
  the second try's cases again in three, and instructions by
  `--counters`; each ratio stands beside the core's run of the same
  case, which moves with the machine. The cases of `aggfold` read a
  `numeric(12,2)` with cents, so nearly every value divides by 100
  (`twin_ten_numeric`: `avg(n), count(n)` over 2 million rows;
  `fold_ten_numeric`, `fold_mixed`, `fold_ten_numeric_m1m`,
  `twin_ten_numeric_m1m`); `anyagg`'s `g_max_numeric_col` and
  `g_group_numeric_col` read a numeric of scale 1 that divides by 1000
  for half the rows; its `g_sum_numeric` and `g_group_sum_numeric` read
  whole numerics, which never divide, and `g_sum_numeric` is the
  control the protocol names.
  - A table of reciprocals for 10^1 to 10^18, after Granlund and
    Montgomery: no division left in the functions that read a numeric
    (83 `udiv` on ARM, 86 `div` on x86-64), but about 9 more
    instructions a row; instructions +2.8 %, cycles +1.7 to +5.3 % in
    the cases that read almost alone (`twin_ten_numeric` 1.017 and
    1.018, the core's run 0.996).
  - A numeric the core stores ends in a group of digits that is not
    zero, so reading it drops at most three digits, and with at most
    four groups the value is below 10^16, so a division by 10, 100 or
    1000 is the high word of one multiply: instructions −0.6 %;
    cycles of `twin_ten_numeric` 0.987 and 0.991 against 0.992 of the
    core's run, no fall beyond it; `fold_ten_numeric` 0.991 and 0.987
    against 1.020; `g_max_numeric_col` 0.999 and 0.993 against 0.995.

  The core's runs moved from 0.992 to 1.020 across the cases, so the
  count cannot tell no gain from a gain of about 1 % of these queries'
  cycles; the rows do not wait on each other's division. A first count
  in two rounds showed −5 % on `twin_ten_numeric`; the count in three
  rounds did not repeat it. Spotlight held a core at 100 % during
  both.
- **Not counted**: x86-64, where a 64-bit division costs several times
  more; GitHub's x86 runners give no counters of the processor.
- **Run**:
  [2026-12-06-numeric-reading-division](benchmarks/2026-12-06-numeric-reading-division/README.md).
- **Closed**: the maintainer, 2026-12-06.
