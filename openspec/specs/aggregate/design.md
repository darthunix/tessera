# aggregate: how it is built

`TessAgg` is Tessera's node of a plain aggregation, without `GROUP
BY`, and of a grouping: it reads batches from its child and folds them
into a state for each aggregate of each group. This page covers three
of its parts: how it folds aggregates of one expression into states
they share, how many aggregates one node takes, and how a grouping
under a top-N by count keeps only the groups that can reach it. Its
other parts, the
table of groups, the generic aggregates, the dictionaries of keys, the
`DISTINCT` sets and the spill, are described in
[docs/nodes.md](../../../docs/nodes.md).

This page explains the idea and how it is built. The exact rules, the
errors and what `EXPLAIN` shows are in the capability's spec,
[spec.md](spec.md), next to this page.

## Background

The node's planner collects the query's distinct aggregates into the
node's **scan tuple**, after the grouping expressions. The plan's
targets and `HAVING` refer to the scan tuple; expressions above the
aggregates stay in the plan's own projection. For each aggregate the
node computes its argument, and its `FILTER` condition where it has
one, as a **computed column** of the batch, and folds the column into
a **state**. A state is of one of three kinds:

- a **word state**: a count, a sum of `integer`, and the extremes of
  the types a 64-bit word holds, which the kernels fold a batch at a
  time into a word of the group's record;
- a **sum state**, of `sum` and `avg` of `numeric` and `bigint`, of
  `avg` of `integer` and `smallint`, and of `sum` of `smallint`: a
  128-bit sum below 10^36 at the largest scale met, the count of the
  finite values, the scale, flags of `NaN` and the infinities, and a
  `numeric` rest for what passes 10^36
  ([table.h](../../../include/tessera/table.h));
- a **generic state**, which the core's transition function advances
  row by row over a batch.

With `GROUP BY`, a group lives in the hash table as a **record**: its
keys, then a payload of **words of flags**, a bit for each state that
has a value, then the states' words. A sum of no rows is `NULL`, not 0,
so the merge of a group's records read back after a spill needs the
flags.

## The problem

A query often computes several aggregates of one expression shifted or
scaled by constants. ClickBench's Q30 sums a `smallint` column and that
column plus each integer from 1 to 89: 90 sums. A node that computes
each aggregate from its own argument computes 90 arguments a batch and
keeps 90 states a group, though the 90 sums follow from two numbers, the
sum of the column and the count of its values.

A record also held one word of flags, so a node took at most 64
aggregates, and a query of more ran in the core's aggregate, row by
row.

## Goals and what they cost

- **One state for the aggregates of one expression.** At least two
  aggregates of one expression, one of them under constants, share the
  states of that expression, and the node computes neither their
  arguments nor states of their own. It costs a derivation of each
  output when a group is emitted, and the planner's work to read the
  forms.
- **The core's answers.** Values, types, scales, `NULL`s and errors as
  the core gives them, for groups of fewer than 2^32 rows. An argument
  the node no longer computes can no longer fail at its row, so a
  folded argument that can fail costs a check of errors over the whole
  input, and the error comes at the end of the input.
- **No count of aggregates.** The words of flags grow with the
  aggregates. It costs the merge a few instructions an aggregate, to
  find each flag's word, and two bounds take the count's place: the
  columns the node computes and the size of a group's record.

## The whole in one picture

Q30's aggregates, computed apart and folded:

```
 SELECT sum(w), sum(w + 1), ..., sum(w + 89)        w a smallint

 apart:  90 arguments a batch      w, w + 1, ..., w + 89
         90 states a group         sum, sum, ..., sum

 folded: 1 argument a batch        w
         2 states a group          sum(w), count(w): S and n
         90 outputs at the end     S + k * n, k = 0 to 89
```

Where each piece works:

```
 planning       each aggregate's argument read as a form a·e + b
                aggregates of one e, FILTER and DISTINCT grouped
                the states of a group chosen; an output for each
                aggregate: a state, or a derivation from states
                the probes of the forms that can fail
                        │ plan data: states, outputs, checks
                        ▼
 each batch     the states' arguments computed and folded
                the least and the greatest e of the rows read
                        │
 input's end    the probes evaluated at both extremes:
                an error there is the query's
                        │
 each group     the outputs derived from the group's states
                into the scan tuple, which the targets read
```

## The outputs apart from the states

The scan tuple stays the query's aggregates. The plan data carries the
states the node keeps, each an aggregate with its argument and its
`FILTER`, and for each aggregate of the scan tuple an **output**: the
index of a state, or a derivation from states. The node keeps the
states, computes the outputs of a group when it emits it, into the
scan slot or the groups' batch, and resets both with the node. Without
a fold every output is its own state, and the node works as before.

Arguments that are equal expressions with no volatile function, in them
or in their `FILTER`, share one computed column: `sum(x), max(x)`
computes `x` once. `sum(nextval('s'))` and `max(nextval('s'))` keep two
columns, as the core evaluates them twice.

- **Refused: a rewrite of the query before planning,** each aggregate
  replaced by an expression over others. The core's paths and every
  other node would see the rewritten query, and the core's path would
  no longer be the query the user wrote.

## The form of an argument

The planner (`fold_form` in `nodes/agg_planner.c`) reads an argument
as a **folded form**: an expression `e` under steps it knows, each the
core's own function, recognized by its identity: the additions,
subtractions and products of `smallint`, `integer` and `bigint` and
their mixed versions, their unary minus, the casts of an integer to a
wider one or to `numeric`, and `numeric`'s addition, subtraction,
product and unary minus. Each step's other side is a non-`NULL`
constant once the planner has folded constants: a literal, an
immutable function of literals and a parameter of a custom plan are;
a parameter of a generic plan and a stable function are not, as their
value is known only when the query runs.

`e` is where the steps stop: any expression the node computes, a
column, `x / 2` or `x + y`, with no volatile function in it or in the
`FILTER`. A cast to a `numeric` precision, a narrowing cast and a cast
from `numeric` end the steps and stay in `e`. `e` is of an integer
type, or a column of a table of `numeric` with a declared precision. A
table enforces the precision on every value it stores; a function in
`FROM` with a column list does not, so only a table's column is sure to
hold a finite value or `NaN` with at most `precision - scale` digits
before the point.

A form records its factor `a` and its offset `b`, as integers while its
type is an integer, and in `numeric` from the step that makes it
`numeric`, as the core's `numeric` functions build them, so that their
scales stay. `a` and `b` of an integer form are 128-bit:
`((x + 2^30) * 2^30) * 2^30` has `a` = 2^60 and `b` = 2^90. A form
whose `a` or `b` passes 128 bits is not folded.

- **Why identities:** an operator of an extension or a user's function
  is not a step, so its argument is left as it is.

## The forms of `numeric` proved safe

A `numeric` value fails or rounds only past the format: more than
131 072 digits before the point, or a product of more than 16 383
digits of scale, which `numeric_mul` rounds to. The planner bounds
every step of a `numeric` form, and the derived `a * S + b * n` for up
to 2^63 rows, from the precision of `e`, or the digits of an integer
`e`'s type, and the constants' digits. It folds the form only where
every bound stays within a margin of the format: 100 000 digits before
the point and a scale of 1 000, checked before the arithmetic of the
bounds. No row of such a form fails, no derived value fails or rounds,
and `NaN` passes each step as it passes the core's. A form of
`numeric` needs no check of errors.

`numeric` without a precision has no such bound: two rows of
`6e131071` minus that constant succeed alone, and their sum fails in
the core where the sums of the forms would not. It is not folded.

## The states shared by the aggregates of one expression

The planner (`fold_aggregates`) groups the aggregates of the scan
tuple by `e`, `FILTER` and `DISTINCT`, before it checks the bounds of
the node, estimates the pairs of `DISTINCT` and prices the path. A
group is folded where it has at least two aggregates it can fold, one
of them of a form other than `e` itself, and where the states they
would share are no more than they are (`fold_states`): `sum(x + 1),
max(x)` would keep three states, `sum(x)`, `count(x)` and `max(x)`, so
it keeps its own two. A folded group keeps:

- for a `smallint` or an `integer` `e`, `sum(e)` and `count(e)`, word
  states: below 2^32 rows the 64-bit sum of `e` holds every sum the
  forms' own sums would, `sum(x - 2147483647)` of many rows of
  2147483647 among them;
- for a `bigint` `e`, the sum state of `avg(e)`, its 128-bit sum, its
  `numeric` rest and its count;
- for a `numeric` `e`, the sum state of `avg(e)` and `count(e)`: the
  sum state counts the finite values alone and keeps `NaN` as a flag,
  so the count of the rows comes from `count(e)`;
- `min(e)` and `max(e)`, where it has extremes.

The sum states need 128-bit integers and the kernels module: without
them the planner folds only the integer forms of `smallint` and
`integer`. The states are aggregates the planner makes, with the fields
the core's preprocessing of aggregates fills, the group's `FILTER` and
its `DISTINCT`, so the node computes them as any other. `sum(x)`,
`avg(x)` and `count(x)` with no other form fold nothing: each is
already a state of `x`.

The partial and final aggregations of a parallel plan fold nothing:
their partial states of `bigint` and `numeric` are the core's
serialized ones or the node's own, and building them from shared states
is work of its own.

## The values derived

When the node emits a group (`agg_derive` in `nodes/agg.c`), it derives
each output from the group's states, `n` the count of the rows and `S`
the sum, `NaN` where the sum state met one. A form whose type is an
integer is derived in 128-bit integers, each step checked, and in
`numeric` where a step passes 128 bits; a form whose type is `numeric`
in `numeric`.

- `sum` of a form of `smallint` or `integer`, a `bigint`: `a * S + b *
  n` cast to `bigint`, which fails with the core's error, `22003`
  "bigint out of range"; `NULL` where `n` is 0.
- `sum` of a form of `bigint` or `numeric`, a `numeric`: `a * S + b *
  n`, whose scale, the greater of `a`'s plus `S`'s and `b`'s, is the
  greatest scale of the forms' values, as the core's sum's is; `NULL`
  where `n` is 0.
- `avg`: that sum divided by `n` as the core divides it, through the
  cast to `bigint` first for a form of `smallint` or `integer`, whose
  average the core keeps in a `bigint`; `NULL` where `n` is 0, `NaN`
  where `S` is.
- `count`: `n`.
- `min` and `max` (`agg_derive_extreme`): `a * v + b` in the form's
  type, `v` the least `e` of the group, or its greatest where `a` is
  negative; `NULL` without one. The check of errors below keeps every
  step of the form within its type at the extremes of `e` over the
  whole input, which hold each group's, so this is the value the core's
  steps compute, and the node evaluates no expression a group.

## The errors of an argument

The core fails at the first row whose argument fails: `x + c` past the
range of `integer`, say. A folded argument is not computed row by row,
so the node finds such a row another way. Every integer step is
monotone in `e` and fails only past its type's range, and an integer
has no infinity nor `NaN`. So the values of `e` whose argument succeeds
form an interval, and an argument that fails for some row fails at the
least or at the greatest `e` of the rows read.

For each folded integer `e` and `FILTER` whose form can fail, the node
keeps the least and the greatest `e` of the rows its aggregates read,
over the whole input, not per group:

- taken from each batch after the `FILTER`, in one pass over the
  batch's words of 64 rows (`agg_check_take`). Where the table is full
  and the node spills the rows of groups it lacks, it takes them from
  those rows too, before it sends them to disk; the rows read back from
  disk are not taken again;
- checked once the input ends, before the node reads a partition or a
  `DISTINCT` set back and before it returns a row (`agg_check_finish`):
  the original argument, every step in its own type, is evaluated at
  both extremes by the core's executor, its **probe**, and the error
  that evaluation raises is the query's;
- kept in the node's own memory, which no reset of a partition's
  memory frees, and cleared at a rescan, which checks the rows it reads
  alone.

`HAVING` and a `LIMIT` above the node come after the check, so they do
not keep an error from the query. A nested form whose steps fail in
different rows may report another step's message than the core's first
row would; the SQLSTATE is the same, `22003`.

Where the types rule an error out, the node keeps no extremes: the
planner computes each step's range from `e`'s type and the constants,
and `w + k` of a `smallint` `w` and an `integer` `k` between -2^31 +
2^15 and 2^31 - 2^15 cannot fail.

The pass over whole words costs some 1.6 cycles a row. Reading each
row through a call and two branches took some 9, and the kernels'
batch functions of `min` and `max`, two calls a batch, some 6.

- **Refused: extremes in every group,** which cost two states a group
  where one pair for the node gives the same answer.
- **Refused: an error at the row,** which only computing the argument
  for every row gives, the work the fold saves.

## Aggregates of a constant

`sum(c)`, `avg(c)`, `min(c)`, `max(c)` and `count(c)` of a constant
read no column. In a plain aggregation or a grouping, not a partial or
final one, they are derived from `count(*)` under the aggregate's
`FILTER`. Where `n` is 0, `sum`, `avg`, `min` and `max` are `NULL` and
`count` 0; otherwise `sum` is `c * n`, a `bigint` for an integer of at
most 32 bits and a `numeric` for a `bigint` or a `numeric`, `avg` that
sum divided by `n`, `min` and `max` `c`, and `count` `n`. With
`DISTINCT` they keep their own states. A constant's scale is checked
when the node reads its plan, so a plan of another build cannot give it
a scale the derivation does not hold.

## DISTINCT

A form whose factor is not 0 maps the distinct values of an integer `e`
one to one, and those of a `numeric` `e` with a precision by their
value, `NaN` to `NaN`. So `sum(DISTINCT a·e + b)` is `a *
sum(DISTINCT e) + b * count(DISTINCT e)`, and `count(DISTINCT a·e + b)`
is `count(DISTINCT e)`. For an integer `e` the state is the sum state
of `avg(DISTINCT e)`, one set of distinct values for all the group's
aggregates, which gives both; for a `numeric` `e`, `count(DISTINCT e)`,
which counts `NaN` once, as the core does.

Not folded: `sum(DISTINCT)` of `numeric`, whose scale depends on which
of equal values comes first, and `min` and `max` of `numeric` with
`DISTINCT`, which the node leaves to the core. The check of errors reads
the extremes of every row, as the core computes the argument of every
row before it drops duplicates.

## EXPLAIN and the costs

`EXPLAIN VERBOSE` shows `Folded Aggregates`, the count of the outputs
derived from states kept for several aggregates, with the properties
the node shows without `ANALYZE`. The planner prices a folded node by
its own sum of the states' arguments and transitions, from the costs of
their functions, and a derivation of each output for each group, and
leaves the core's costs of the query's aggregates as they are.

## The words of flags and the bounds of a node

A record keeps one word of flags for each 64 states, `max(1, (n + 63) /
64)` words for `n` states: the flag of state `i` is bit `i % 64` of word
`i / 64`, and the states follow the flags. The layout and the rules of
the merge are in the spec of the hash table,
[Merging groups read
back](../hash-table/spec.md#requirement-merging-groups-read-back). A
record of 64 states or fewer is the same as with one word. In the node
the flags of a batch's groups are read and gathered a word at a time;
the masks of 64 rows of a batch do not change.

Two bounds take the place of a count of aggregates. The planner checks
them (`states_fit`), and the node checks them again when it reads its
plan. The planner counts the columns as the node lays them out: an
argument equal to an earlier column, alone in its aggregate and with
no volatile function, shares that column, so 900 sums of one column
under 900 `FILTER` conditions take 902 columns; and in a parallel plan
the final aggregation's columns count too, where each state reads its
partial value, `count(*)` among them.

- The node's computed columns, its keys, its states' arguments and
  their `FILTER` conditions, are at most 1 664, PostgreSQL's bound of a
  tuple's columns. The spill of a grouping's rows holds 4 096 words a
  row, so the bound keeps a margin.
- A group's record fits the table's first chunk, 64 kB less the chunk's
  header: a record larger than a chunk would make the table add a chunk
  at every try. The planner counts each state's words from above, a sum
  state's and a numeric extreme's where the kernels fold them, so the
  node lays out no more than the planner counted.

Past either bound the grouping is the core's.

- **Refused: nodes of 64 aggregates each over one input,** which would
  read the input twice or copy it to each.

## A top-N by count past a floor

### The problem

Under `ORDER BY count(*) DESC LIMIT n` a `TessSort` above the node keeps
the n largest groups in a heap, but the node makes every group of its
input first. ClickBench's Q33 groups 100 M rows by `WatchID` and
`ClientIP` into 99,997,493 groups, four of two rows and the rest of
one, and returns 10 of them; its table takes 12.92 GB without a spill.
A group with fewer rows than the n-th largest can never be returned,
and where the n-th largest has one row, as in Q33, any n groups of one
row will do. Most groups of such a query need never be made.

A **counting Bloom filter** keeps small counters in place of bits: an
add raises the counters a hash picks, and the estimate of a hash is the
least of its counters. Other hashes can share a counter and raise it,
never lower it, so an estimate can overstate a key's rows but never
understate them.

### The whole in one picture

```
 TessLimit  ── bound n ──▶  TessSort  (first key: count(*) DESC)
                               │ each time it reads its child: the
                               │ bound, and whether the count is its
                               │ only key
                               ▼
                            TessAgg   (its conditions met)
  ─────────────────────────────────────────────────────────────────
  1. as always     group the rows; when the groups pass a share of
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
                   the rest: the grouping as always
```

The conditions, what `EXPLAIN` shows and the answer the node keeps are
the spec's requirements "The groups of a top-N by count" and "The
groupings a top-N by count may read twice". The filters are the module
`counts` of `relhash`: its documentation holds their layout and rules,
and the design of `relhash` how they are built. Under `VERBOSE` the
node names the filter it kept, `Floor Counters` or `Floor Keys Met
Twice`, with the most bytes it took, so that a test sees which it was.
The filter is in the node's memory, counted in `Memory Usage` and in
the memory its spill weighs, so that the groups and the filter stay
within `hash_mem` together.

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
the keys, holds none of the few largest groups. With fewer than n
groups in the sample and in the table, the floor is 1, which drops
nothing; where the groups are many, as the switch requires, a 128th of
them is far more than n.

- **Refused: a sample keyed by hashes alone.** It would merge two keys
  that share a hash, count them as one, and could raise F past a group
  of the answer. Collisions in the filters only keep a row that could
  have been dropped, never the reverse.

### One filter of two, by the floor foretold

The filter of counters answers a floor well above the rows other keys
put on its counters, and stops at 255; the filter of keys met twice
answers whether a key has more than one row, the floor of 2, where the
counters of a large input are too crowded to tell. With N rows and C
counters, two counters a row, a counter holds 2N/C rows of other keys
on average: over Q33's 100 M rows, 32 MB of counters hold six, and a
key of one row reads below a floor of 2 only where one of its counters
has no other key, one row in 200. The design of `relhash` shows both
filters on an example.

The second pass consults the filter only where it can drop rows: the
filter of keys met twice for a floor of 2 or more, the counters where
the floor is at least four times their load. Below four times the
load, a counter holds too many rows of other keys to drop many. The
four was kept as chosen: no floor counted lay between one and four
times the load. Where the filter cannot drop rows, the node gives the
floor up and groups in one pass from a rescan, its input read a third
time.

The node sizes the counters at 32 MB or an eighth of `hash_mem`,
whichever is less, and the filter of keys met twice for the keys the
switch predicts, from the share of groups to rows it saw and the rows
of the input, within a quarter of `hash_mem`; past that it takes the
quarter and marks more keys of one row.

The filter of keys met twice costs more, as it is larger: on one core
of an M5 Pro an add takes 31 cycles a row and a probe 30 at the 512 MB
of Q33's 100 M keys, 28 and 26 at 128 MB, against 12 for either on
32 MB of counters, with the blocks of a batch asked of memory first.
So the first pass keeps one filter, chosen by the table at the switch:
the filter of keys met twice where the n-th greatest count among its
groups is 1 or less, which foretells a low floor, as does a table of
fewer than n groups, and the counters otherwise. The table's counts are
exact counts of a part of the input, so a count of 2 or more there is
a floor of 2 or more for the whole, and most often far more, which the
counters answer. Where the guess is wrong, the filter kept drops fewer
rows: the counters none under a floor of 2, the filter of keys met
twice only the keys of one row under a higher floor; and the answer is
the same.

- **Refused: both filters where the floor is foretold low.** The
  counters' adds then serve no probe: Q33's floor of 2 is below four
  times their load, so its second pass never reads them, and their
  adds took 6 per cent of its time.
- **Refused: 8 MB of counters.** Q16 took 3 per cent fewer cycles, but
  the counters answer a floor of 255, at four times their load, over
  250 M rows at 8 MB and over a thousand million at 32 MB.

### Fillers where the floor is 1

When fewer than n groups of the sample have more than one row, the
floor is 1 and drops nothing. Q33 is such a case. Where the count is
the sort's only key, the node takes 2 as the floor and keeps, beside
the rows the filter of keys met twice marks, the first n rows it does
not. A key not marked has one row, so each such row is a group of its
own, and all of them tie at 1. Every group of more rows is kept, and
the n fillers make up the rest of the answer, which may be any groups
of one row. With a further key of the sort, ties at 1 are ordered by
it, so no filler can be chosen: the floor stays 1, and the node groups
in one pass from a rescan, having paid the first pass for nothing.
The share of groups to rows that the switch asks makes this rare.

### Keys of words, clauses of a fixed length

A pass reads every key of every row, and a key of a string costs far
more to read than to group. A count read each query's keys alone, as a
pass would, and compared two such reads with the query in one pass, in
cycles: Q33, keyed by `WatchID` and `ClientIP`, 0.07; Q36, by
`ClientIP`, 0.20; Q16, by `UserID`, 0.24; but Q19, with `SearchPhrase`
among its keys, 0.53, Q34 by `URL` 0.85, Q17 0.88, Q15 1.27 and Q13
1.34. Two reads of a string key leave little or nothing for the
filters, and the share of groups to rows does not tell those queries
apart: Q34 and Q16 have some 18 groups in 100 rows each. So the node
takes the passes only where every key is a word, of the kinds the
spec lists.

A pass also reads the columns of the clauses below the node, for every
row. Q31 and Q32 group by words, but under `SearchPhrase <> ''`: each
pass decompressed and compared the strings again. The floor left 2.9
and 0.6 per cent of their 13.2 M filtered rows, and still the two
passes took 1.32 and 1.18 times the cycles of one; Q32's profile puts
the reads of `SearchPhrase` first and the filter at 5 per cent. So the
planner takes the passes only where every column that the keys and the
clauses below the node read has a fixed length, a key computed from a
string as well as a clause over one: a value of variable length, a
string or a `numeric`, costs a pass more than the groups it drops save.

- **Refused: keys of strings and of dictionaries.** Their hashes are
  the dictionary's, which the first pass would have to make without
  numbering a value, and two reads of a string key cost more than
  their table saves.

### The hash of a row is the hash of its keys' values

With keys of words alone, the table's own hash of a row's keys is a
hash of their values: the grouping keeps integers, dates, times,
timestamps, booleans and money as words, whose equality is the words',
and hashes them in key order with `NULL` as a value of its own. The
first pass computes that hash without the table's index; the second
pass computes it for every row before it drops any. No dictionary
takes part.

The node hands the filter the hashes of a batch made 64 bits wide,
and chooses the sample by them. It copies every row's hash and tests
every row for the sample in plain loops, which the compiler turns into
vector instructions, and keeps the selected rows by their mask after.

The hash is 32 bits, so past some 10^5 keys two keys share one now and
then, and a key of one row is marked by another of the same hash:
over Q33's 100 M keys some 2 per cent more, beside the filter's own one
or two. A collision only keeps a row, so the answer is the same.

- **Refused: a walk of the selected rows, row by row.** It took a fifth
  of Q16's time; the plain loops took Q16 from 10.91 to 8.39 G cycles,
  and Q33 from 27.95 to 23.79 with one filter.

### The node switches while it runs

The planner's estimate of the groups of a Parquet table, or of a table
not analyzed, can be far off, so the node does not decide from it. It
groups as always, and once the records of its groups take a 64th of
`hash_mem`, not the index the planner's estimate sized, it compares
the groups it has made with the rows it has read: past one group in
eight rows it drops the table and takes the two passes; below it, or
with no bound given, it goes on in one pass and never checks again. A
grouping of few groups pays nothing. A grouping that switches pays the
rows it read before the switch once more. The eighth follows deltax,
an extension of PostgreSQL that takes such passes for keys of strings
past one group in eight rows, and for keys of integers past nine in
ten. Tied to `hash_mem`, the switch is reached by the suites and the
random queries under a small `work_mem`, as the spill is.

- **Refused: the planner's estimate.** It would gate the queries the
  passes are for on statistics a Parquet table often lacks; the plan
  stays the same, with no cost of the passes, and the node decides.
- **Refused: a count of rows read.** A suite or a random query would
  need millions of rows, or a setting for tests, to reach it.
- **Refused: the filters during the first, normal pass.** They would
  cost every grouping under a bound an add a row, and the rows before
  the switch must be read again in any case.
- **Refused: one group in sixteen rows.** It takes in Q36, keyed by
  `ClientIP` and three expressions of it, whose groups are a tenth of
  the rows where it switches. Its floor came out at 2250, which the
  counters take as 255; 27 M of its 100 M rows passed, in groups of
  hundreds of rows, and the query took 1.12 times the cycles of one
  pass. A floor past 255 would drop more of them.

### The input is read again

The node rescans its child for each pass, as it does on a rescan. The
Parquet source makes a column only when a consumer asks for it, so the
first pass reads the keys' columns alone; the heap source deforms the
rows anyway. The node takes the passes only where its child is a
`TessHeapScan` or a `TessParquetScan`, under a `TessFilter` or not,
and nothing below it is volatile, so that each pass reads the same rows
under the query's snapshot or the same files. A join below would cost
too much to read three times, and another source of rows makes no
promise of the same rows on a rescan. A Parquet file replaced while
the query runs is found at the next pass, as a rescan finds it, by the
error of a changed file: a single pass would have read the old file to
its end.

A sample holds a 128th of the groups. If it would pass `hash_mem` the
node gives the floor up and groups in one pass from a rescan.

### When the passes keep the core's answer

The planner writes into the plan's data whether the node may take the
passes, with the index of `count(*)` among its aggregates; the spec
lists the conditions. Each one keeps an error or a row of the core:

- The second pass neither computes the arguments of a dropped row nor
  steps a transition with them, so an aggregate that can fail there,
  as `sum` of `float8` past its range or any aggregate through the
  core's functions, would no longer raise the core's error. The node
  takes `count` of anything, `min` and `max` of the types the spec
  lists and `sum` and `avg` of integers, each of a column or a
  constant, and checks again that each state is one it folds itself,
  a word or a sum state of integers.
- An expression over a group, as `1 / k` in a sort, is computed only
  for the groups kept, so it too must be absent: the outputs are the
  keys, the aggregates and constants.
- `HAVING` can drop groups of the n largest, so the n-th group the
  sort sees may have fewer rows than the floor, and a group it would
  return could have been dropped.
- A `FILTER` on the sort's count would count other rows than the
  filter does, and break the floor.
- Grouping sets make several groupings of one input, each of its own
  largest groups; a stage of a parallel plan reads its rows in another
  order on each rescan, and its counts are a part of each group's.
- The keys are computed for every row in both passes, so a key that
  fails fails as in the core.
- A value of a Parquet column that only a dropped row would have asked
  for is never made, so its check of UTF-8 or of a length raises
  nothing: the source promises its values only where a consumer asks,
  as when a filter drops the row.

### How the bound reaches the node

`TessSort` and `TessAgg` are nodes of one module. When the sort is
begun over a child that is `TessAgg`, it asks the node whether its
output column of the sort's first key is that `count(*)` and the order
descending. Then, each time the sort reads its child, the first time
and each time again, after a rescan or a bound grown past the one it
used, it hands the node its bound, or none, and whether the count is
its only key, through a call of `nodes/internal.h`. A rescan of the
node rebuilds its groups with the bound last handed.

- **Refused: an optional callback of `TessNode` in the C API.** No
  node of another module needs it, and a callback is a boundary to
  keep.
- **Refused: the bound written into the plan by the planner.** The
  bound of a `LIMIT` with a parameter is known only at run time, and
  the executor already carries it.

### What it gained

Counted on an Apple M5 Pro with PostgreSQL 19 built for release, by
`pg_pmu`, cycles deciding, over ClickBench's `hits.parquet` serially
with a `work_mem` of 2 GB, five readings a query; the runs are kept
under `docs/benchmarks/`, which lists them. Cycles in billions, one
pass against the two, and pg_duckdb's in one thread:

- Q33: 61.25 against 23.86, 0.39; pg_duckdb 32.62
- Q16: 11.32 against 8.39, 0.74; pg_duckdb 6.83

Every other query of the top-N form keeps one pass: Q31 and Q32 by
their clauses, Q36 by its share, and those of strings by their keys.
They and the queries sorted by a distinct count took 0.99 to 1.02 of
the cycles they took before, Q36 1.00 to 1.04 in three runs, with the
same instructions but for the smallest queries, whose readings spread
by a per cent; the groupings of `bench/pg`'s families took the same
instructions. Of what is left, the second filter's adds and probes are
a third of Q33's time, waiting on memory, and the counters three
tenths of Q16's.

## What we decided not to do

- **Dates and times.** `timestamp` plus a month clamps the day and
  keeps the time, so Jan 30 23:00 and Jan 31 01:00 come out in the
  other order; `timestamptz` plus a day goes through the local time,
  which a change of the clock reorders; and an infinite date stays
  infinite where the last finite one fails. The least and the greatest
  value do not tell whether a row fails.
- **Floating-point numbers, `money` and `interval`.** Floats round, so
  a sum of shifted values is not the shifted sum.
- **Products of two expressions of the input,** which no state of one
  of them gives.
- **Groups of 2^32 rows or more.** The core's 64-bit sum of `integer`
  values wraps or fails there, and the node's sum states, folded or
  not, keep 128 bits.
- **A spill of rows for wide records.** The node spills a partition's
  records whole, and a partition that went to disk makes new records of
  its next rows. With many states and groups whose rows lie far apart,
  nearly every row becomes a record on disk: 65 sums in 100 000 groups
  of 20 rows past a `work_mem` of 4 MB write ten times the bytes the
  core's hashed aggregation writes of its input rows, and take 1.85
  times its time; 16 sums take 0.79 of it. The node's spill of rows
  writes the computed arguments, as wide as the record. A spill of the
  child's columns, the arguments computed again when the rows are read
  back, is work of its own.

## Files

- `nodes/agg_planner.c`: the form of an argument, the bounds of a
  numeric form, the groups and their states, the outputs and the
  probes, the costs of a folded path, and the bounds of a node
- `nodes/agg.c`: the plan data and its checks, the derived values, the
  check of errors and its extremes
- `nodes/agg_group.c`, `nodes/agg_spill.c`: the words of flags of the
  groups' records, read, gathered and merged
- `nodes/agg_generic.c`: the conversion of a 128-bit integer to
  numeric, and the sum and the count of a sum state
- `nodes/agg.h`, `nodes/agg_node.h`: the words of flags, the outputs
  and the node's state
- `crates/tessera-kernels/src/accumulate.rs`,
  `crates/tessera-capi/src/c/table.rs`, `include/tessera/table.h`: the
  merge of records over words of flags
- `bench/pg/aggfold.sql`: the family of benchmarks of the fold and of
  more than 64 aggregates
- `nodes/agg_planner.c`: whether a node may take the two passes of a
  top-N by count, its functions of the floor
- `nodes/agg_group.c`: the watch, the switch, the passes, the sample,
  the floor and the drops, its functions of the floor and the drain
- `nodes/agg.c`: the bound handed by the sort, and what EXPLAIN shows
  of the floor
- `nodes/sort.c`, `nodes/internal.h`: the hand-over of the bound from
  the sort to its child grouping
- `crates/relhash/src/table/counts.rs`: the filters of counts

## Tests

- `test/sql/agg.sql`, the section of aggregates folded from shared
  states: every query against the same with Tessera off, with
  `pg_typeof` of each value and `EXPLAIN VERBOSE`'s `Folded Aggregates`
  so that a test shows the fold took place: every aggregate and type
  under each step, a constant on either side, negation, nested forms,
  `NULL` values and `NaN`, no rows, a `FILTER` that leaves a group no
  row, `GROUP BY`, groups past `hash_mem`; the groups and forms not
  folded; the errors at each integer's least and greatest value, nested,
  a failing row left out by `WHERE` and by `FILTER`, kept past `HAVING`,
  a `LIMIT` and a spill, against the core's hashed aggregation, and a
  rescan with other rows; aggregates of a constant; `DISTINCT`; 65 and
  200 aggregates, grouped and not, generic and `DISTINCT` among them,
  past `hash_mem`; groupings past 1 664 columns and past 64 kB a group.
- `test/sql/parallel.sql`: folded aggregates in a parallel plan,
  folding nothing, and 65 aggregates in a partial and a final
  `TessAgg`.
- `test/sql/coverage.sql`: 65 sums of different expressions in the
  node.
- `test/sql/agg.sql`, the section of a top-N by count past a floor:
  each query against the same with Tessera off, with what `EXPLAIN
  (ANALYZE, VERBOSE)` shows of the floor and the filter kept; keys of
  each word, `NULL` keys, ties at the bound and an offset, a floor past
  255, groups of one row and the fillers, a bound at run time and
  rescans, and every condition that keeps one pass, with the errors a
  floor would hide; `test/sql/parquet_copy.sql`: the passes over a
  Parquet table, and one pass under its source's clause over text.
- `tools/tessera-crosscheck`: random queries that sort a grouping by
  its count first and descending under a bound.
- `crates/tessera-kernels/src/accumulate.rs` and
  `crates/tessera-capi/tests/table.rs`: the merge of 0, 63, 64, 65,
  127, 128 and 130 states, flags set and clear in each word, payloads
  exact and one word short, and an unknown kind past the 64th.
