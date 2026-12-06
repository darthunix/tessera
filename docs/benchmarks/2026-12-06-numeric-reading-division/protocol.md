# Protocol: reading a numeric without a division

Written before the runs, in Russian, and kept here in English. The
first part was written before the first candidate was built, the
second after its counts and before the second candidate's.

## The first candidate

Hypothesis. `Decimal::read` divides a 64-bit value by 10^k from a
table, with the divide instruction, for nearly every numeric with
cents: at a scale of 2 the last digit group is filled by half. A
multiply by a reciprocal computed in advance (Granlund and
Montgomery) in place of the division lowers the cycles of reading
such a column.

Expectation. On an Apple M5 Pro a division is cheap, and the rows do
not depend on each other's, so the gain is small: a few per cent of
the cycles of reading at most. On x86, the target platform, a
division costs more and the gain may be larger, but it cannot be
counted on this machine.

Order:

1. A test: the division by a reciprocal equals `/` at the edges and
   at random.
2. The machine code: `tessera-bench --disasm --module kernels` of
   `tess_decimal_read` and its neighbours; no `udiv` in the loop of
   reading, the loop no longer without a reason.
3. The counts: `cargo ab measure --counters --cycles --rounds 2` on
   an own release build of PostgreSQL 19 with pg_pmu, the family
   `aggfold` (a numeric(12,2) with cents: `twin_ten_numeric`,
   `fold_ten_numeric`, `fold_ten_numeric_m1m`, `fold_mixed`) and the
   family `anyagg` (`g_sum_numeric`: whole numerics, no division, the
   control; `g_max_numeric_col`: n = fk * 1.5, a division by 1000 for
   half the rows). Then the same cases without `--cycles`, for the
   instructions.
4. A quiet machine: agreed with the other sessions before each stage
   of load.

## The second candidate

The first candidate removed the `udiv` from every path that reads a
numeric, but added about 9 instructions a row: the instructions +2.8
per cent, the cycles +1.8 to +5 per cent in reading
(`twin_ten_numeric`, `fold_ten_numeric`), the control in place.

Hypothesis. The first candidate lost on its extra instructions (the
address of a 24-byte entry, three loads, two shifts), not on the
`umulh`. A numeric the core stores never drops more than three digits
when read at its scale: its last digit group is not zero, so the
exponent is at least -3. On the path of at most four groups the value
is below 10^16 < 2^54, and a division by 10^k, k from 1 to 3, is
exactly the high word of the product by ceil(2^64 / 10^k), with no
shifts (the error is below 10^k <= 2^10). An entry of 16 bytes is
read by one `ldp`. The instructions are as many as at the base, a
`umulh` in place of the `udiv`.

Expectation. The cycles of `twin_ten_numeric` fall by at least 1 per
cent; if not, the division costs nothing on the M5 Pro, and the
hypothesis is closed for this machine.

The original says no more of the threshold: it does not name the
control the fall is judged against. Step 3 names `g_sum_numeric`
the control.

## The recount of the second candidate

Written after the counts of both candidates and before the recount.
A review found that the verdict of the three rounds compared
`twin_ten_numeric` with the report's column `control`, the same case
with Tessera off, while step 3 names `g_sum_numeric`, whole numerics
with Tessera on, the control. Against `g_sum_numeric` the case fell
by 1.8 to 2.3 per cent, past the threshold; against the column by
0.1 per cent. The threshold itself, as written, names no control.
The maintainer chose to count again.

The recount, the candidate the base with try2.patch, both builds
from the tool's cache:

```sh
cargo ab measure --base 41a14d39 --family aggfold --family anyagg \
  --cases '^(twin_ten_numeric|fold_ten_numeric|twin_ten_int4|g_max_numeric_col|g_sum_numeric)$' \
  --counters --cycles --rounds 10
```

`twin_ten_int4` is added as a third control: the same table, Tessera
on, no numeric read, nearer the twin in size than `g_sum_numeric`
(14 million cycles against 85 million).

The rule, by the median, the minimum beside it:

- r is the ratio of `twin_ten_numeric`'s cycles, candidate over base.
- Confirmed if r <= 0.99, and r over the ratio of each of the three
  controls (`g_sum_numeric` of the protocol, the twin's column
  `control`, `twin_ten_int4`) is <= 0.99 as well.
- Not confirmed if r > 0.99 or if any control explains the fall (its
  quotient > 0.99); the record then says which control, and by how
  much.
- This recount replaces the three rounds in the verdict; both runs
  stay in the record.
