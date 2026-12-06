## Context

`TessAgg` groups its input in a hash table of `relhash`: each row finds
or makes the record of its keys, and a string key or a key of another
type that is not a word first gets a number from a dictionary of the
node's own (`nodes/agg_keydict.c`). When the input ends the groups go
out, in no order. Under `ORDER BY count(*) DESC LIMIT n` a `TessSort`
above keeps the n largest in a heap: `TessLimit` hands it the bound,
the offset included, through `set_tuple_bound`, and the sort does not
hand it further down.

So the table holds every key of the input. ClickBench's Q33 has
99,997,493 groups in 99,997,497 rows, four of two rows and the rest of
one, and returns 10 of them; without a spill its table takes 12.92 GB.
Q34 and Q35 hold some 18 M strings of `URL`. Q19 groups by `UserID`, a
minute and `SearchPhrase`.

A **counting Bloom filter** keeps small counters in place of bits: an
add raises the counters a hash picks, and the estimate of a hash is the
least of its counters. Other hashes can share a counter and raise it,
never lower it, so an estimate can overstate a key's rows but never
understate them.

## Goals / Non-Goals

**Goals:**

- The core's answer: the groups returned are groups the core can
  return, with the core's aggregates and errors.
- Fewer groups made, so less memory and no spill, for a top-N by count
  over many groups, and no cost to a grouping that stays small.
- No new setting: the node decides alone, by what it has read.

**Non-Goals:**

- A floor for `COUNT(DISTINCT)`, for the partial or the final stage of
  a parallel plan, or under `HAVING`.
- A grouping under `LIMIT` with no sort (`agg-limit-groups`).
- A cost of the planner for the two passes: the plan stays the same,
  and the node chooses while it runs.

## The whole in one picture

```
 TessLimit  ── bound n ──▶  TessSort  (first key: count(*) DESC)
                               │ each time it reads its child: the
                               │ bound, and whether the count is its
                               │ only key
                               ▼
                            TessAgg   (its conditions met)
  ─────────────────────────────────────────────────────────────────
  1. as today      group the rows; when the groups pass a share of
                   the rows read, drop the table and rescan the input
  2. first pass    keys only:
                     each row's hash of its keys' values
                       ──▶ one filter: add (twice where the table
                           foretells a floor of 1, counters else)
                     rows whose hash is sampled, 1 in 128
                       ──▶ the node's table, counting rows
                   floor = the n-th greatest count of the sample
                   (1 and the count the only key: 2, with n fillers)
                   drop the sample, rescan the input
  3. second pass   each row's hash ──▶ the filter, if the floor needs it
                   below the floor: the row is dropped
                   the rest: today's grouping, dictionaries, arguments
```

## Decisions

### The floor is exact

The sample's counts are exact: its rows go through the node's own
table, which compares keys, not hashes. Let F be the n-th greatest
count of the sample. Then n groups have at least F rows, so the n-th
greatest count of all groups is at least F, and every group the sort
can return, the ties at the bound among them, has at least F rows. A
row that the filter puts below F belongs to a group of fewer than F
rows, since a filter never understates. So no group the answer may
hold is dropped, and a group kept has every row of its own, since the
filter answers the same for all rows of one key.

The table the node built before it switched holds exact counts of the
rows read so far, never more than a group's rows in all, so its n-th
greatest count is a floor too, by the same argument; the node takes
the greater of the two. It is the higher where the sample, a 128th of
the keys, holds none of the few largest groups.

A sample keyed by hashes alone would merge two keys that share a hash,
count them as one, and could raise F past a group of the answer.
Collisions in the filters only keep a row that could have been
dropped, never the reverse.

### Two filters for two kinds of floor

A counter of the first filter holds the rows of every key that falls
on it. With N rows and C counters, two counters a row, a counter holds
2N/C rows of other keys on average. A filter of 32 MB over Q33's 100 M
rows holds six: a key of one row then reads below a floor of 2 only
where one of its counters has no other key, for about one row in 200.
Counters help only where the floor is well above that load, as for
`URL`, whose tenth group has thousands of rows.

So a second filter answers the question of the low floors, whether a
key has more than one row. It is two arrays of bits in blocks of 64
bytes: a hash picks a block and two bits in it. An add sets the bits
in the second array where both are already set in the first, and in
the first otherwise. A key added twice always has its bits in the
second array: its first add set them in the first, and bits are never
cleared. A key of one row is marked only where other keys set its
bits first, one or two in a hundred at 16 bits a key in each array.

The second pass keeps a row where the filter it consults admits the
floor: the second filter, for a floor of 2 or more, that the key is
marked; the counters, where the floor is at least four times their
load, that the estimate reaches it. Either answer can only overstate,
so a row it refuses has fewer rows than the floor.

The counters are bytes and stop at 255; a floor past 255 is taken as
255, and a counter at 255 stands for 255 or more. The counters take
32 MB or an eighth of `hash_mem`, whichever is less. The second
filter takes 16 bits in each array for each key the switch predicts,
from the share of groups to rows it saw and the rows of the input,
within a quarter of `hash_mem`; past that it takes the quarter and
marks more keys of one row. The spill of the second pass counts the
filters with the groups, so both stay within `hash_mem`.

The second filter costs more than the counters, as it is larger:
on one core of the M5 Pro an add takes 31 cycles a row and a probe 30
at the 512 MB of Q33's 100 M keys, 28 and 26 at 128 MB, against 12 for
either on 32 MB of counters (run `compare-McwaTc`; the asks of a
batch's blocks save some 30 per cent of each). So the first pass keeps
one filter, chosen by the table at the switch: the second filter where
the n-th greatest count among its groups is 1, which foretells a low
floor, and the counters otherwise. The table's counts are exact counts
of a part of the input, so a count of 2 or more there is a floor of 2
or more for the whole, and most often far more, which the counters
answer. Where the guess is wrong, the filter kept drops fewer rows:
the counters none under a floor of 2, the second filter only the keys
of one row under a higher floor; and the answer is the same.

- **Refused: one filter of counters large enough for a floor of 2.**
  deltax keeps eight counters a row for its Q32, a gigabyte over 100 M
  rows, to mark 3.3 per cent of the keys of one row; the bits mark
  fewer in half the memory.
- **Refused: both filters where the floor is foretold low.** The
  counters' adds then serve no probe: Q33's floor of 2 is below four
  times their load, so its second pass never reads them, and their
  adds took 6 per cent of its samples (`profiles.txt` of the record).
- **Refused: 8 MB of counters.** Q16 took 8.12 G cycles against 8.39
  at 32 MB (run `clickbench-CgRN0B`), 3 per cent fewer, but the
  counters answer a floor of 255, at four times their load, over 250 M
  rows at 8 MB and over a thousand million at 32 MB.

### Fillers where the floor is 1

When fewer than n groups of the sample have more than one row, the
floor is 1 and drops nothing. Q33 is such a case. Where the count is
the sort's only key, the node takes 2 as the floor and keeps, beside
the rows the second filter marks, the first n rows it does not. A key
not marked has one row, so each such row is a group of its own, and
all of them tie at 1. Every group of more rows is kept, and the n
fillers make up the rest of the answer, which may be any groups of one
row. With a further key of the sort, ties at 1 are ordered by it, so
no filler is chosen, and the floor stays 1.

### Keys of words alone

A pass reads every key of every row, and a key of a string costs far
more to read than to group. The count of step 1 of the measurement
plan read each query's keys alone, as a pass would, and compared two
such reads with the query today, in cycles: Q33, keyed by `WatchID` and
`ClientIP`, 0.07; Q36, by `ClientIP`, 0.20; Q16, by `UserID`, 0.24;
Q32 and Q31, by integers among the rows of a clause on `SearchPhrase`,
0.60 and 0.70; but Q19, with `SearchPhrase` among its keys, 0.53, Q34
by `URL` 0.85, Q17 0.88, Q15 1.27 and Q13 1.34. Two reads of a string
key leave little or nothing for the filters, and the share of groups
to rows does not tell those queries apart: Q34 and Q16 have some 18
groups in 100 rows each. So the node takes the passes only where every
key is a word: an integer, a date, a time or a boolean. Q19 would gain
some 35 per cent by the count and is left for a cheaper hash of
strings.

### The hash of a row is the hash of its keys' values

With keys of words alone (above), the table's own hash of a row's keys
is a hash of their values: the grouping keeps integers, dates, times,
timestamps, booleans and money as words, whose equality is the words',
and hashes them in key order with `NULL` as a value of its own. The
first pass computes that hash without the table's index, and the
filters take it widened to 64 bits; the second pass computes it for
every row before it drops any. No dictionary takes part.

The hash is 32 bits, so past some 10^5 keys two keys share one now and
then, and a key of one row is marked by another of the same hash:
over Q33's 100 M keys some 2 per cent more, beside the filter's own one
or two. A collision only keeps a row, so the answer is the same.

- **Refused: keys of strings and of dictionaries, for now.** Their
  hashes are the dictionary's, which the first pass would have to make
  without numbering a value, and two reads of a string key cost more
  than their table saves (step 1 of the measurement plan).

### The node switches while it runs

The planner's estimate of the groups of a Parquet table, or of a table
not analyzed, can be far off, so the node does not decide from it. It
groups as today, and once the records of its groups take a share s
of `hash_mem`, not the index the planner's estimate sized, it compares
the groups it has made with the rows it has read: past a bar
b it drops the table and its dictionaries and takes the two passes;
below the bar, or with no bound given, it goes on as today, and never
checks again. A grouping of few groups pays nothing. A grouping that
switches pays the rows it read before the switch once more. s and b
are constants, set by the count of the measurement plan at s = 1/64
and b = 1/8: deltax took the two passes where the groups are at least
an eighth of the rows for a key of strings, and nine tenths for keys
of integers. Tied to `hash_mem`, the switch is reached by the suites
and the random queries under a small `work_mem`, as the spill is.

- **Refused: the planner's estimate.** It would gate the queries the
  change is for on statistics a Parquet table often lacks.
- **Refused: a count of rows read.** A suite or a random query would
  need millions of rows, or a setting for tests, to reach it.
- **Refused: the filters during the first, normal pass.** They would
  cost every grouping under a bound an add a row, and the rows before
  the switch must be read again in any case.
- **Refused: b = 1/16.** It takes in Q36, keyed by `ClientIP` and three
  expressions of it, whose groups are a tenth of the rows where it
  switches. Its floor came out at 2250, which the counters take as
  255; 27 M of its 100 M rows passed, in groups of hundreds of rows,
  and the query took 14.78 G cycles against 13.15 in one pass (run
  `clickbench-8ABA1s`). A floor past 255 would drop more of them.

### The input is read again

The node rescans its child for each pass, as it does on a rescan now.
The Parquet source makes a column only when a consumer asks for it, so
the first pass reads the keys' columns alone; the heap source deforms
the rows anyway. The node takes the passes only where its child is a
`TessHeapScan` or a `TessParquetScan`, with their clauses, and nothing
below it is volatile, so that each pass reads the same rows under the
query's snapshot or the same files. A join below would cost too much
to read three times, and another source of rows makes no promise of
the same rows on a rescan. A Parquet file replaced while the query
runs is found at the next pass, as a rescan finds it now, by the error
of a changed file: a single pass would have read the old file to its
end.

A pass also reads the columns of the clauses below the node, for every
row. Q31 and Q32 group by words, but under `SearchPhrase <> ''`: each
pass decompressed and compared the strings again. The floor left 0.2
and 1.5 per cent of their filtered rows, and still the queries took
18.67 and 19.47 G cycles against 14.11 and 16.53 in one pass (runs
`clickbench-29uPUx`, `clickbench-p8yqQn`); their profiles show the
reads of `SearchPhrase` first, the filters at 5 per cent. So the node
takes the passes only where every column that the clauses below it and
its keys read has a fixed length, a key computed from a string as well
as a clause over one: a value of variable length, a string or a
`numeric`, costs a pass more than the groups it drops save.

### When the passes keep the core's answer

The planner writes into the plan's data whether the node may take the
passes, with the index of `count(*)` among its aggregates. It may where
it groups with `GROUP BY` and no grouping sets, has no `HAVING`, is not
a stage of a parallel plan, its child is as above, its keys and its
child hold no volatile function, every key is a word, its outputs are
its keys, its aggregates and constants, the `count(*)` the sort reads
has no `FILTER`, and each aggregate cannot fail on a row the second pass
drops: `count` of anything, `min` and `max` of integers, dates, times
and timestamps, `sum` and `avg` of `smallint`, `integer` and `bigint`,
each of a column or a constant, with no `FILTER` and no `DISTINCT`;
the node checks again that each state is one it folds itself, a word
or a sum state of integers. The second
pass neither computes the arguments of a dropped row nor steps a
transition with them, so an aggregate that can fail there, as `sum` of
`float8` past its range or any aggregate through the core's functions,
would no longer raise the core's error. An expression over a group, as
`1 / k` in a sort, is computed only for the groups kept, so it too must
be absent. A `FILTER` on the sort's count would count other rows than
the filters do, and break the floor. The keys are computed for every row
in both passes, so a key that fails fails as in the core. A value of a
Parquet column that only a dropped row would have asked for is never
made, so its check of UTF-8 or of a length raises nothing: the source
promises its values only where a consumer asks, as when a filter drops
the row.

### How the bound reaches the node

`TessSort` and `TessAgg` are nodes of one module. When the sort is
begun over a child that is `TessAgg`, it asks the node whether its
output column of the sort's first key is that `count(*)` and the order
descending. Then, each time the sort reads its child, the first time
and each time again, after a rescan or a bound grown past the one it
used, it hands the node its bound, or none, and whether the count is
its only key, through a call of `nodes/internal.h`. A rescan of the
node rebuilds its groups as now, with the bound last handed.

- **Refused: an optional callback of `TessNode` in the C API.** No
  node of another module needs it, and a callback is a boundary to
  keep.
- **Refused: the bound written into the plan by the planner.** The
  bound of a `LIMIT` with a parameter is known only at run time, and
  the executor already carries it.

### The filters in `relhash`

`relhash` owns the Bloom filter of a join's keys; the two filters are
its siblings, over words the caller gives, so they take no memory. A
row touches one block of 64 bytes of each filter it consults, one
cache line, and a batch's blocks are asked of memory first, as the
table's probes are. They are in the node's memory and counted in
`Memory Usage`.

- **Refused: the filters in the C of the node.** The crate holds the
  proofs and the model tests of the other filter, and Kani proofs of
  "never below the adds" and "a key added twice is marked" are short
  there.

The node hands the filters the hashes of a batch widened to 64 bits,
and chooses the sample by them. It widens every row's hash and tests
every row for the sample in plain loops, which the compiler widens,
and keeps the selected rows by their mask after.

- **Refused: a walk of the selected rows, row by row.** It was a fifth
  of Q16's samples; the plain loops took Q16 from 10.91 to 8.39 G
  cycles, and Q33 from 27.95 to 23.79 with one filter (runs
  `clickbench-rCvKWA` and `clickbench-t2yCdA`, `clickbench-vc8aZQ` and
  `clickbench-q3yPBm`).

### What EXPLAIN shows

Under `ANALYZE`, a node that took the two passes shows `Count Floor`,
the floor its second pass used, and `Rows Below Floor`, the rows it
dropped; with `VERBOSE`, `Sampled Groups` and the bytes of the one
filter kept, under its name, `Floor Counters` or `Floor Keys Met
Twice`, so that a test sees which it was. A node that did not switch
shows none of them.

## Risks / Trade-offs

- **The keys read twice, and the filters touched, may cost more than
  the table saves.** The second filter of Q33 is 512 MB, past the
  caches: a row costs a miss in each pass, which the asks of a batch
  must hide. After the count, its add and probe are a third of Q33's
  samples, and the counters' a quarter of Q16's.
- **A floor of 1 with a further key of the sort drops nothing.** Both
  passes are then paid for today's grouping. The share of groups to
  rows makes this rare among the queries switched, and the count shows
  it.
- **A sample too small.** With fewer than n groups sampled the floor is
  1. Where the groups are many, as the bar requires, 1 in 128 of them
  is many more than n for any usual n.
- **The hash mixed twice a row.** Each add and probe mixes a row's hash
  once to ask memory for its block and again to use it; reusing the
  first would save some instructions a row. The count of step 2 found
  the filters' time in their misses, not their instructions, and left
  it.
- **A sample that would spill.** It holds a 128th of the groups. If it
  would pass `hash_mem` the node gives up the floor and groups as
  today from a rescan.

## Measurement plan

The method of the record `2026-12-03-clickbench-equal-memory`: cycles
of each query by pg_pmu, `cargo clickbench run --counters --tries 5
--workers 0 --work-mem 2GB` over `hits.parquet`, PostgreSQL 19, the
machine checked idle and the maintainer asked first.

1. **Before code of the node**, the cost of a pass. Counted on
   2026-12-06: the reads of the keys in `keyscan-20261206` and the
   queries in `clickbench-GgpANp` (Q34 and Q36 from the record of
   2026-12-03, past the run's deadline); the filters in
   `compare-McwaTc`. What they show is in "Keys of words alone" and
   "Two filters for two kinds of floor".
   - The scan of each query's keys alone, made into values, against
     the query, for Q10, Q13, Q15, Q16, Q17, Q19, Q31 to Q38 and Q40:
     the query's own clauses and one more that computes every key and
     that the source cannot answer from its statistics or its flags of
     `NULL`, such as `length(URL) >= 0` or `WatchID + ClientIP <> 0`.
     The hashing of the keys is read from a profile of the same scan
     grouped as today, apart from the decoding.
   - The filters' add and probe a row, by a benchmark of `relhash` on
     one thread, at the sizes the design gives for Q33, Q19 and Q34,
     with and without the asks of a batch.

   Two such scans, the filters' cost of two passes and the switch's
   share must leave room below today's cycles; where they do not, the
   query is named as not gaining, and if none gains the change stops
   and reports.
2. **After**, base and branch, the same queries, the queries of this
   form that do not switch, the queries that sort by a distinct count
   (Q9, Q11, Q12, Q14), and `bench/pg`'s families of grouping, against
   the bar of no loss past noise where the node does not switch. R,
   s, b and the factor of the counters' load are set from these
   counts, with every value tried named in the design.

   Counted on 2026-12-06, the record `2026-12-06-agg-count-floor`:
   origin/main and the branch in turns, a query a run, pg_duckdb
   beside, over Q9 to Q17, Q19 and Q31 to Q41. Where the node does not
   switch the branch took 0.990 to 1.015 of the base's cycles, its
   instructions within 0.3 per cent. The values tried are named above,
   with their runs; the factor four of the counters' load was kept
   untried, as no floor counted lay within four times the load, and
   R, a count of rows for the switch, was refused before the count
   (above), the switch taking a share of `hash_mem` in its place. The
   build kept, base and branch again in one
   session, in G cycles:
   - Q16: 11.32 against 8.39, 0.741; pg_duckdb 6.83
   - Q33: 61.25 against 23.86, 0.390; pg_duckdb 32.62
   - Q31, Q32: 1.003 and 1.000, one pass
   - Q36: 1.001 and 1.011 in two rounds, one pass

   The base's Q33 took 67.34 in the first session and 61.25 in the
   second: a table of 12.92 GB moves with the memory it is given.
