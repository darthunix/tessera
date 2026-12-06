# Hypotheses not confirmed

Ideas that were measured and did not pay. Each was written down as a
hypothesis with a threshold before the count, as
[measuring.md](measuring.md) asks, and the count fell short of it. The
page keeps them so that none is tried again without a new fact: each
entry names what was not measured, and a count of that is the fact
that reopens it. An idea refused without a measurement is in "Decided
against" of [the roadmap](../openspec/roadmap.md) instead.

An entry says:

- **Idea**: what would change, and where it came from;
- **Threshold**: the gain that would have taken it on, fixed before the
  count;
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
  in memory, one process, pg_pmu. A pass of one clause on a date costs
  3.5 to 3.7 cycles and 31 instructions a row, whether the bound is a
  date or a `timestamp`. In Q6, 72 % of the rows reach the second
  clause, so fusion would save at most **2.9 %** of its 545 million
  cycles.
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
  not separate the two. Among TPC-H's queries only Q1 and Q14 repeat
  a subexpression across aggregates. The maintainer judged the gain
  not shown.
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
  constant 100, which a compiler turns into a multiply. It was the
  first hypothesis of the roadmap's `numeric-reading`, a fast path of
  numeric parsing for the short header and the scale of the sum.
- **Threshold**: the second try confirms it if the cycles of
  `twin_ten_numeric` fall by at least 1 % beyond the shift of the
  control; the first was expected to gain a few per cent of reading's
  cycles at most.
- **Counted**: Apple M5 Pro, PostgreSQL 19, release, against `main` at
  `41a14d39`, by `cargo ab measure --counters --cycles` in two rounds,
  the cases it flagged again in three, and instructions by
  `--counters`. The cases of `aggfold` and `anyagg` that read a
  `numeric(12,2)` column with cents (`twin_ten_numeric`: `avg(n),
  count(n)` over 2 million rows; `fold_ten_numeric`, `fold_mixed`,
  their `_m1m` forms, `g_max_numeric_col`), with `g_sum_numeric`, whose
  numerics are whole and need no division, as the control.
  - A table of reciprocals for 10^1 to 10^18, after Granlund and
    Montgomery: no division left in the functions that read a numeric
    (83 `udiv` on ARM, 86 `div` on x86-64), but about 9 more
    instructions a row; instructions +2.8 %, cycles +1.7 to +5.3 % in
    the cases that read almost alone (`twin_ten_numeric` 1.017 and
    1.018, the control 0.996).
  - A numeric the core stores ends in a group of digits that is not
    zero, so reading it drops at most three digits, and with at most
    four groups the value is below 10^16, so a division by 10, 100 or
    1000 is the high word of one multiply: instructions −0.6 %, cycles
    within the control's spread (`twin_ten_numeric` 0.987 and 0.991,
    the control 0.992; `fold_ten_numeric` 0.991 and 0.987, the control
    1.020; `g_max_numeric_col` 0.999 and 0.993).

  On that processor the division costs under 1 % of reading's cycles:
  the rows do not wait on each other's division. A first count in two
  rounds showed −5 % while Spotlight held a core at 100 %; the count in
  three rounds did not repeat it.
- **Not counted**: x86-64, where a 64-bit division costs several times
  more; GitHub's x86 runners give no counters of the processor.
- **Run**:
  [2026-12-06-numeric-reading-division](benchmarks/2026-12-06-numeric-reading-division/README.md).
- **Closed**: the maintainer, 2026-12-06.
