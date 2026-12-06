# Reading a numeric without a division, 2026-12-06

A check of an idea from the extension pg_genexec, which reads a
numeric(15,2) of TPC-H's `lineitem` by a division by the constant
100. Tessera's `Decimal::read` (`crates/tessera-kernels/src/decimal.rs`,
its `rescale`) divides by a power of ten taken from a table, so its
division is the processor's divide instruction, `udiv`, for nearly
every value with cents: at a scale of 2 the last digit group is filled
by half, and the reader drops its two last digits by dividing by 100.
Two candidates replaced that division by a multiply by a reciprocal
computed in advance; neither lowered the cycles past the machine's
noise. Cycles decide, by the maintainer's rule; instructions stand
beside them.

- **Tessera**, release builds. The base is `41a14d39`,
  "regexp-case-insensitive 4.1: the change closed". The candidates
  were the base's files with one patch each, never committed:
  [try1.patch](try1.patch) and [try2.patch](try2.patch). `cargo ab`
  builds both sides in its own directories and takes the families
  from the base.
- **PostgreSQL** 19rc2 at `e2b2267d`, the revision CI names, release,
  without LLVM, with ICU, with pg_pmu at `b08cf4e`, built for this
  check alone.
- **The families**, `bench/pg` at the base, cluster made by `run.sh
  setup` at scale 1:
  - `aggfold`'s table `bench_fold`, 2 million rows, whose `n` is a
    numeric(12,2) from -10 000.01 to 10 000.01 with cents in no order,
    so that nearly every value divides by 100 when read:
    `twin_ten_numeric`, `SELECT avg(n), count(n)`, the reading almost
    alone; `fold_ten_numeric`, ten sums of `n + K`; `fold_mixed`, four
    sums of integers, a sum of a float8 and `max(n)`;
    `fold_ten_numeric_m1m` and
    `twin_ten_numeric_m1m`, the same grouped into a million groups;
  - `anyagg`'s table `bench_tfact`, 2 million rows, whose `n` is
    `fk * 1.5`, a numeric of scale 1 that divides by 1000 when `fk` is
    odd and multiplies when it is even, every 13th NULL:
    `g_max_numeric_col`, `max(n)`, and `g_group_numeric_col`,
    `max(n)` by 101 groups, the 100 values of `w = fk % 100` and its
    NULL; the query's `min(n)`, which the outer query does not read,
    the core drops from the plan;
  - the control the protocol names, `g_sum_numeric`,
    `sum(a::numeric)` over the 500 000 rows of `bench_mixed`, and
    `g_group_sum_numeric`, the same by 100 groups: whole numerics,
    which never divide;
  - a third control, added for the recount: `twin_ten_int4`, `SELECT
    sum(i), count(i), min(i), max(i)` over `bench_fold`, which reads
    no numeric.
- **The plans.** Every case ran `TessAgg` over `TessHeapScan` with
  Tessera on, at both sides and in every run, as the reports say by
  flagging no plan; the plans of one base run of each family are kept,
  [family/plans-aggfold-8ZlbkB.txt](family/plans-aggfold-8ZlbkB.txt)
  and [family/plans-anyagg-9fAPrn.txt](family/plans-anyagg-9fAPrn.txt),
  and of the recount's `aggfold`, with `twin_ten_int4`,
  [family/plans-aggfold-7KrJkM.txt](family/plans-aggfold-7KrJkM.txt).
- **The counts**: `cargo ab measure --base origin/main --family
  aggfold --family anyagg --cases '<the cases>' --counters --cycles
  --rounds 2`, then the flagged cases again with `--rounds 3`, then
  `--counters` alone for the instructions, one round a side. Last, the
  second candidate again with `--rounds 10` and `--base 41a14d39`,
  the same base, by the recount of the protocol. The reports are under
  [family/](family); the runs' raw files are not kept.
- **Machine**: Apple M5 Pro, 18 cores, on AC power, as each report
  says. The other sessions on the machine held their work by agreement
  during every count. During both counts of the second candidate the
  system's indexer, `spotlightknowledged`, held one core at nearly
  100 per cent; it was not running during the first candidate's.
  During the recount the system's `routined` held one core at 98 per
  cent.

## Hypotheses

Written before the runs, [protocol.md](protocol.md):

1. A multiply by the reciprocal of 10^k, for k from 1 to 18, in place
   of the division lowers the cycles of reading a numeric with cents:
   by a few per cent of the reading at most on the M5 Pro.
2. Written after the first candidate's counts: its loss is its extra
   instructions, not the multiply. A numeric the core stores drops at
   most three digits, so a division by 10, 100 or 1000 by one multiply,
   with as many instructions as the base, lowers the cycles of
   `twin_ten_numeric` by at least 1 per cent. The protocol names
   `g_sum_numeric` the control, but does not say against which control
   the fall is judged. The rule of the recount, written before it,
   judges it against three.

## The machine code

[disasm/divides.md](disasm/divides.md) sums up the first candidate's
code, from `tessera-bench --base origin/main --disasm --module
kernels` ([disasm/report.txt](disasm/report.txt)) and from the C entry
points built for x86-64. On ARM the 26 changed functions lose every
`udiv` they had, 83 in all, `_tess_decimal_read`, the filters, the
computations, the sums and the extremes among them. One value with
cents takes 19 instructions on its way through the division in place
of 13: the address of a 24-byte entry, two more loads and two shifts
around the `umulh`. On x86-64 the 86 `div` of the 29 functions that
read a numeric are gone. Both counts are of the divide instructions of
64 bits: the candidate leaves the division of 128 bits in `read_long`,
for a value past 1.8 * 10^19 before its scale, which the compiler
makes a call to its library routine, not an instruction. The second
candidate was counted, not disassembled.

## The first candidate

`candidate / base`; the cycles by the minimum and the median of two
rounds ([family/cycles-ab-g8iXin.md](family/cycles-ab-g8iXin.md)),
the control the same with Tessera off; the instructions by the median
of one round
([family/instructions-ab-wsHW4P.md](family/instructions-ab-wsHW4P.md));
lower is better.

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `twin_ten_numeric` | 1.017 / 1.018 | 0.996 | 1.028 |
| `fold_ten_numeric` | 1.030 / 1.053 | 0.979 | 1.028 |
| `fold_mixed` | 1.018 / 1.017 | 1.014 | 1.015 |
| `fold_ten_numeric_m1m` | 0.999 / 1.002 | 0.994 | 1.002 |
| `twin_ten_numeric_m1m` | 1.003 / 1.002 | 0.989 | 1.001 |
| `g_max_numeric_col` | 1.028 / 1.062 | 1.032 | 1.025 |
| `g_group_numeric_col` | 1.013 / 1.027 | 1.064 | 1.008 |
| `g_group_sum_numeric` | 1.001 / 0.999 | 1.002 | 0.999 |
| `g_sum_numeric` | 1.009 / 1.022 | 0.984 | 1.000 |

`twin_ten_numeric` took 42.6 cycles and 320.6 instructions a row at
the base: the candidate added 8.9 instructions a row, and 0.8 cycles.
Over the ratio of `g_sum_numeric`, the control the protocol names,
`twin_ten_numeric` is 1.008 / 0.996 and `fold_ten_numeric`
1.021 / 1.030.

## The second candidate

The instructions by one round
([family/instructions-ab-VOI4xh.md](family/instructions-ab-VOI4xh.md));
the cycles in three counts, of which the verdict reads the last, ten
rounds ([family/cycles-ab-k7dwhb.md](family/cycles-ab-k7dwhb.md)):

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `twin_ten_numeric` | 0.989 / 0.996 | 1.014 | 0.994 |
| `fold_ten_numeric` | 1.000 / 1.010 | 1.005 | 0.994 |
| `g_max_numeric_col` | 1.017 / 0.994 | 0.983 | 1.000 |
| `twin_ten_int4` | 0.995 / 1.003 | 1.004 | not counted |
| `g_sum_numeric` | 1.001 / 1.004 | 1.002 | 1.000 |

`twin_ten_numeric` over each control's ratio, by the median and, in
brackets, by the minimum: `g_sum_numeric` 0.992 (0.988), the column
`control` 0.982, `twin_ten_int4` 0.993 (0.994). The report flags the
case faster by its own rule, past 1 per cent by the minimum and by the
median beyond the column `control`, and `g_max_numeric_col` slower by
the same rule, 1.017 by the minimum and 0.994 by the median against a
control of 0.983. The other cases kept their instructions:
`fold_mixed` 0.997, the two groupings of a million groups 0.999,
`g_group_numeric_col` 0.999, `g_group_sum_numeric` 1.001.

The two counts before it, both with the indexer on a core. Two rounds
([family/cycles-ab-x6nwhe.md](family/cycles-ab-x6nwhe.md)):
`twin_ten_numeric` 0.947 / 0.947, but `fold_mixed`'s control 1.088 and
`g_max_numeric_col` 1.011 / 1.081, so the cases were counted again.
Three rounds ([family/cycles-ab-uNNqh3.md](family/cycles-ab-uNNqh3.md)):

| case | cycles, min / median | control |
|---|--:|--:|
| `twin_ten_numeric` | 0.987 / 0.991 | 0.992 |
| `fold_ten_numeric` | 0.991 / 0.987 | 1.020 |
| `g_max_numeric_col` | 0.999 / 0.993 | 0.995 |
| `g_sum_numeric` | 1.010 / 1.009 | 1.005 |

Over the column `control`, `twin_ten_numeric` fell 0.1 per cent; over
`g_sum_numeric`, 1.8 per cent by the median and 2.3 by the minimum. A
review saw the two controls disagree, and the ten rounds were counted
by a rule written before them.

## Verdict

1. Fails: the first candidate lowered the cycles of no case that reads
   a numeric. It took 1.7 to 5.3 per cent more cycles in the two cases
   that read almost alone, `twin_ten_numeric` and `fold_ten_numeric`,
   whose controls did not move up, and 0.996 to 1.030 over the ratio
   of `g_sum_numeric`; it ran 2.8 per cent more instructions.
2. Fails by the rule of the recount, which reads the median:
   `twin_ten_numeric` 0.996 of the base's cycles, short of 0.99, and
   over the medians of `g_sum_numeric` and `twin_ten_int4` 0.992 and
   0.993, which explain the fall. Only over the column `control`,
   which itself moved 1.4 per cent, is the fall past 1 per cent,
   0.982. By the minimum the case fell 1.1 per cent, 0.989: past
   1 per cent over the minimum of `g_sum_numeric`, 0.988, and not over
   that of `twin_ten_int4`, 0.994. `fold_ten_numeric`, which reads the
   same column, took 1.0 per cent more by the median. The instructions
   fell 0.6 per cent.

On the M5 Pro the division the second candidate removes is not seen
in the cycles of a query that reads 2 million numerics. The ratios are
of the whole query, and the controls of the ten rounds moved by up to
1.7 per cent, so a gain below about 1 per cent of the query's
cycles cannot be told from the machine's noise: the counts do not show
that the division costs nothing.

Not counted on x86-64, the target platform, where a 64-bit division
costs several times more: GitHub's x86 runners give no counters of the
processor. Such a count is the new fact that would reopen the
hypothesis. The maintainer closed it on 2026-12-06.
