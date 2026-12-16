# The lookup on PostgreSQL 12: the probe, 2026-12-16

The probe of the change `greengage-index-paths` (its task 1.3): before
any code of the join's lookups on Greengage is kept, does a lookup pay
on PostgreSQL 12? A lookup reads the inner table by its index for a
batch of outer keys, one array of keys a call. Before PostgreSQL 17 a
btree sorts the array, drops its repeated keys and descends once for
each distinct key, as the core's nested loop descends once for each
outer row, so the price of a key may leave the lookup nothing to win
but where keys repeat within a batch.

- **The probe's code**: [probe.diff](probe.diff), on a branch that is
  never merged. It builds the scan's lookup below PostgreSQL 18 (a scan
  there keeps no count of its index searches), offers the lookup on
  Greengage for an inner table replicated to every segment, which no
  Motion moves, gives the lookup's scan the locus of the core's scan of
  the table, and refuses a join whose inner side the core would move.
- **Tessera**: the probe over this branch's tools before the fixes of
  their last review, release, installed into the cluster's tree
  ([source.txt](source.txt), run sS0uji's, which records the cases but
  not yet `PGOPTIONS`: each run's settings are named below, and its
  plans show them). The case `clustered` ran later, the same build of
  the nodes with this branch's `run.sh` and `setup.sql` as they are
  now, which record both: its runs' `source.txt` lists the two files
  as changed in the probe's tree.
- **Cluster and machine**: as in
  [the base](../2026-12-16-greengage-index-paths/README.md): Greengage
  7, three primaries on one machine; an Apple M5 Pro on mains, the
  other sessions idle by agreement.
- **The tables**: `bench/pg`'s data set at scale 1, its inner tables
  `bench_lookup` and `bench_four` made replicated (`ALTER TABLE
  bench_lookup SET DISTRIBUTED REPLICATED`, and so `bench_four`, its
  rows in the order the copy left them, not their key's), the outer
  `bench_lookup_outer` spread by its key; for the case `clustered`,
  `bench_lookup` alone, its outer `bench_four` spread by its key and
  in its key's order on each segment, as the setup now leaves it. The
  family `indexjoin`, `ATTACH=7400`, PostgreSQL's planner, 11
  repetitions a case and mode; each case answered the same in both
  modes before it was timed.
- **Forced**: the lookup's prices at zero and the loop's per key at a
  million (`tessera.join_lookup_batch_cost`, `_descent_cost` and
  `_key_cost` 0, `tessera.join_loop_key_cost` 1000000). **Loop
  only**: the lookup's prices at 1e10, so Tessera takes no lookup.

## The lookup against the loop

Two runs forced and two runs loop only, one after the other, each
with nested loops on and 20 of the 22 cases (`hot_key` and
`semi_shuffled` take no lookup forced): [forced-1.txt](forced-1.txt)
(run WIoq5y), [loop-1.txt](loop-1.txt) (XVZnza),
[forced-2.txt](forced-2.txt) (HK5Gej), [loop-2.txt](loop-2.txt)
(oopHLj). The time without Tessera, the core's own plan, moved by 6 %
at most between the four runs, by 2 % or less in 12 of the 20 cases,
so runs compare. In milliseconds, the
mean of the two medians of each kind; "under Tessera" is the plan with
Tessera on and no lookup, its join the core's nested loop (loop) or
`TessHashJoin` (hash); the ratio is the lookup's time over it; "core"
is the plan without Tessera, a nested loop in each case but the three
semi joins of `bench_four`, which the core joins by a hash.

| case | lookup | under Tessera | ratio | core |
|---|--:|--:|--:|--:|
| `pk` | 2.12 | 1.94 loop | 1.09 | 2.86 |
| `pk_shuffled` | 2.73 | 2.42 loop | 1.13 | 3.24 |
| `scattered` | 1.95 | 1.71 loop | 1.14 | 2.53 |
| `text_key` | 3.54 | 2.93 loop | 1.21 | 3.70 |
| `date_key` | 1.76 | 1.63 loop | 1.08 | 2.43 |
| `cross_type` | 1.82 | 1.59 loop | 1.15 | 2.46 |
| `four` | 1.12 | 1.11 loop | 1.02 | 1.95 |
| `left_miss` | 1.54 | 1.47 loop | 1.05 | 2.26 |
| `sparse` | 1.89 | 1.78 loop | 1.06 | 2.96 |
| `few` | 0.81 | 0.72 loop | 1.12 | 1.59 |
| `repeated` | 5.33 | 4.17 loop | 1.28 | 5.00 |
| `pk_20k` | 5.44 | 4.52 loop | 1.20 | 5.25 |
| `semi_pk` | 1.72 | 1.54 loop | 1.12 | 2.37 |
| `anti_miss` | 1.54 | 1.35 loop | 1.14 | 2.22 |
| `anti_none` | 1.75 | 1.79 loop | 0.98 | 2.58 |
| `semi_fifth` | 1.85 | 1.75 hash | 1.06 | 2.66 |
| `anti_fifth` | 1.83 | 1.62 loop | 1.13 | 2.45 |
| `semi_three_fifths` | 1.86 | 1.92 hash | 0.97 | 3.42 |
| `semi_all` | 1.82 | 2.04 hash | 0.90 | 3.59 |
| `anti_both_sides` | 1.95 | 1.57 loop | 1.24 | 2.39 |

- Against the core's nested loop kept under Tessera's nodes, the
  lookup is slower in both pairs of runs in 14 of the 17 cases, by 3
  to 32 %; slower in one and even in the other in `left_miss`; 0.99
  and 1.05 in `four`; and 1.00 and 0.96 in `anti_none`, even or a
  small gain two runs cannot confirm. `repeated`, whose keys repeat
  only from batch to batch, a thousand rows apart, loses 28 and 27 %.
- Against the core's plan without Tessera, the lookup's plan takes
  0.51 to 0.93 of the time in 18 of the 20 cases
  ([forced.txt](forced.txt), run sS0uji, all 22 cases). Where the
  alternative is the core's loop, that is what Tessera's other nodes
  gain, not the lookup.
- Where Tessera joins by its hash join instead, in the semi joins of
  `bench_four`, four rows a key, whose clause on a column without an
  index keeps a fifth, three fifths or all of them, the lookup takes
  1.06, 0.97 and 0.90 of its time: it gains in both pairs in
  `semi_three_fifths` (0.98 and 0.96) and `semi_all` (0.93 and 0.86),
  over a hash join.

## Keys repeated within a batch

No case above repeats a key within a batch but by chance: the
lookups of `repeated`, whose keys come back a thousand rows apart,
find 55 rows for the 55 outer rows of each. The case `clustered`
does: 5000 rows of `bench_four` in the order of their key, every 160th
key four times, as a foreign key read from a table kept in its order,
joined to `bench_lookup` by its primary key. The lookup's plan shows
it ([clustered-plans.txt](clustered-plans.txt), run p20a3X's): on a
segment, 1700 outer rows in 29 lookups, 59 rows and 15
distinct keys a lookup. Two runs forced and two loop only, alternated,
with `pk`, `pk_shuffled` and `sparse` beside it
([clustered-forced-1.txt](clustered-forced-1.txt), run p20a3X;
[clustered-loop-1.txt](clustered-loop-1.txt), 7sEmsi;
[clustered-forced-2.txt](clustered-forced-2.txt), zPuHmT;
[clustered-loop-2.txt](clustered-loop-2.txt), GXejvf), each case's
median of each run in milliseconds:

| case | lookup | loop | pairs | core |
|---|--:|--:|--:|--:|
| `clustered` | 2.39, 2.42 | 2.86, 2.87 | 0.84, 0.84 | 6.44 to 6.49 |
| `pk` | 2.17, 2.29 | 1.85, 1.85 | 1.17, 1.23 | 2.73 to 2.92 |
| `pk_shuffled` | 2.68, 2.66 | 2.36, 2.40 | 1.13, 1.11 | 3.19 to 3.23 |
| `sparse` | 1.81, 1.80 | 1.69, 1.71 | 1.07, 1.05 | 2.90 to 2.94 |

The lookup of `clustered` takes 0.84 of the loop's time in both
pairs, the two kinds' ranges from the 10th to the 90th percentile
apart in each, while the cases of distinct keys repeat their loss.
Runs before the setup kept `bench_four` in its key's order on
Greengage
([clustered-interleaved-forced-1.txt](clustered-interleaved-forced-1.txt),
run ysQVE1;
[clustered-interleaved-loop-1.txt](clustered-interleaved-loop-1.txt),
09jOpL;
[clustered-interleaved-forced-2.txt](clustered-interleaved-forced-2.txt),
psKojf;
[clustered-interleaved-loop-2.txt](clustered-interleaved-loop-2.txt),
SWyxPN; their plans in
[clustered-interleaved-plans.txt](clustered-interleaved-plans.txt),
ysQVE1's) found a key's four rows over about two and a half batches, 36
distinct keys of 59 rows a lookup, and the lookup at 0.96 and 0.91 of
the loop: the gain grows with the repeats of a batch.

## Where the core has no loop

Greengage turns nested loops off by default. With them off
([greengage-defaults.txt](greengage-defaults.txt), run gbREq2), the
lookup's default prices, fitted on PostgreSQL master (20devel), take
a lookup in 10
of the 22 cases. Nine take 1.8 to 6.1 ms against the core's hash
join's 25 to 90 ms, which reads the whole replicated table on every
segment; `four` 1.28 against 2.30, the core reading its inner rows by
an index. Where the prices refuse the lookup, Tessera's hash join takes
18 to 25 ms (`pk_shuffled`, `left_miss`, `sparse`, `few`, `repeated`)
and 75 ms (`anti_miss`); forced, with nested loops on, the same cases
take 0.8 to 5.2 ms. The prices refuse `text_key`'s lookup too, and
the plan keeps the core's hash join: 81 ms against 3.3 to 3.7 forced.
The lookup's choice does not look at `enable_nestloop`, as on
PostgreSQL. These runs plan with PostgreSQL's planner; Greengage's
default planner is GPORCA, which plans index nested loops of its own
and was not run here.

With nested loops on and the default prices
([default-prices.txt](default-prices.txt), run Aq7k5K), the planner
takes the lookup in 5 cases (`pk`, `scattered`, `date_key`,
`cross_type`, `four`), the core's loop in 14 and Tessera's hash join
in the three semi joins of `bench_four`; in those 5 the table above
shows the loop faster or even.

## Counts

The comparison counted instead of timed: the cycles and the
instructions that pg_pmu counts in the coordinator and in every QE of
a statement under EXPLAIN ANALYZE (its `Execution PMU`), each case's
median of 11, where a time is the wall clock of one execution. The
setup had by then put `bench_four` in its key's order before its copy
was replicated, which the timed runs of the twenty cases did not
have. The
cluster's Greengage carried the fork's hooks of EXPLAIN for
extensions, which pg_pmu needs and which change no plan; the probe's
build of the nodes was the same, compiled against their headers
([source-counts.txt](source-counts.txt)). One run a kind and a count:
the twenty cases with both inner tables replicated
([counts-cycles-forced.txt](counts-cycles-forced.txt), run ezeWrM;
[counts-cycles-loop.txt](counts-cycles-loop.txt), BuDtAW;
[counts-instructions-forced.txt](counts-instructions-forced.txt),
JSY36M; [counts-instructions-loop.txt](counts-instructions-loop.txt),
4Vav9d), and `clustered` with the three beside it, `bench_lookup`
alone replicated
([counts-clustered-cycles-forced.txt](counts-clustered-cycles-forced.txt),
JrWOZ5;
[counts-clustered-cycles-loop.txt](counts-clustered-cycles-loop.txt),
eQ9qDT;
[counts-clustered-instructions-forced.txt](counts-clustered-instructions-forced.txt),
13ysvp;
[counts-clustered-instructions-loop.txt](counts-clustered-instructions-loop.txt),
4O8lAc). The core's plan, the same in both runs of a pair, moved by
0.1 % at most in instructions, and in cycles by 2 % at most but in
`four` (4.3 %) and `sparse` of the second set (3.5 %). The lookup's
count over the other plan's:

| case | cycles | instructions |
|---|--:|--:|
| `pk` | 1.16 | 1.03 |
| `pk_shuffled` | 1.13 | 1.10 |
| `scattered` | 1.16 | 1.05 |
| `text_key` | 1.13 | 1.08 |
| `date_key` | 1.08 | 1.00 |
| `cross_type` | 1.15 | 1.03 |
| `four` | 1.09 | 1.01 |
| `left_miss` | 1.11 | 1.02 |
| `sparse` | 1.07 | 1.05 |
| `few` | 1.04 | 1.01 |
| `repeated` | 1.29 | 1.09 |
| `pk_20k` | 1.20 | 1.05 |
| `semi_pk` | 1.13 | 1.01 |
| `anti_miss` | 1.11 | 1.02 |
| `anti_none` | 0.90 | 0.84 |
| `semi_fifth` | 0.86 hash | 0.73 hash |
| `anti_fifth` | 0.99 | 0.94 |
| `semi_three_fifths` | 0.77 hash | 0.68 hash |
| `semi_all` | 0.75 hash | 0.64 hash |
| `anti_both_sides` | 1.13 | 1.07 |
| `clustered` | 0.82 | 0.78 |

- Against the core's loop the lookup takes 4 to 29 % more cycles in 15
  of the 17 cases of distinct keys, but only 0.5 to 10 % more
  instructions: about the loop's work for a key, a descent each, run
  at fewer instructions a cycle, for a reason these counts do not
  show (pg_pmu counts no more on Greengage; a profile of a QE would).
  The most instructions are added where the keys of a batch come out
  of order or compare as text (`pk_shuffled` 1.10, `text_key` 1.08),
  which the btree sorts for the lookup alone.
- Where a batch repeats its keys, `clustered`, the lookup takes 0.82
  of the loop's cycles and 0.78 of its instructions, as times found.
- The counts part from the times in three cases that read
  `bench_four`: `anti_fifth`, 0.99 in cycles and 1.11 and 1.15 in
  time; `semi_fifth`, 0.86 and 1.01 and 1.11 against the hash join;
  `anti_none`, 0.90 and 1.00 and 0.96. Why is not known.
  The candidates: `bench_four`'s order, which differed; a time
  follows how the processes' work overlaps, a count sums it; and
  pg_pmu counts neither a QE's work before its executor starts nor its
  executor's end.

## The answer

On this cluster, a lookup on PostgreSQL 12 is faster than the core's
index nested loop under Tessera's nodes where keys repeat within a
batch: by 16 % where a batch holds each key four times, by 4 to 9 %
where it holds one about 1.6 times. Where keys do not repeat, it is
slower by 3 to 32 % in 14 of 17 cases, and mixed or even in three:
each distinct key costs a descent in both, and the loop has no table
to build. It is much faster than a hash join that reads the whole
inner table, which is what PostgreSQL's planner chooses on Greengage
by default, nested loops off there.
