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
