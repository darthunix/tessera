## MODIFIED Requirements

### Requirement: Hash joins under the core's Motions
A hash join that Tessera takes SHALL be a `TessHashJoin` on the
segments over the sides that the core's Motions bring together: both
moved by the key, a small side sent to every segment, a replicated
side, or sides already together on the key of distribution. Every type
of join SHALL give the core's rows. A semi join that the core plans as
an inner join under a `Unique` by a row's id SHALL be a `TessHashJoin`
under the core's `Unique`. A join by a key whose partitions the core's
Partition Selector prunes and Tessera's join cannot SHALL stay the
core's. Rows deleted or updated through a join SHALL each go back to
the segment that holds them.

#### Scenario: Every type of join
- **WHEN** two tables are joined by every type of join, with the
  Motions the core places for each
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::Every type of join on a, with the
  Motions the core places for it: the`

#### Scenario: A side sent to every segment
- **WHEN** the small side is sent to every segment, or is replicated
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::The small side sent to every segment,
  as inner side; a replicated`

#### Scenario: Greengage's semi join
- **WHEN** the core plans a semi join as an inner join under a `Unique`
- **THEN** the join is a `TessHashJoin`, and the rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::A semi join the core plans as an inner
  join, whose pairs its Unique`

#### Scenario: Joins the core keeps
- **WHEN** a join by a text key prunes the partitions of its other side
- **THEN** the core's nodes compute it, over Tessera's scans, and the
  rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::Partitions by a text key, which
  Tessera's join does not prune: the`

#### Scenario: Rows changed through a join
- **WHEN** rows are deleted and updated through a join, the key of
  distribution among them
- **THEN** the table holds the rows of the core's statement
- **Verified by:**
  `test/greengage/sql/join.sql::Rows deleted and updated through a
  join: the Explicit Redistribute`

### Requirement: Set operations
`UNION` without `ALL` that Tessera takes SHALL be a `TessAgg` over the
Motion that brings the copies of a row to one segment, or over the
`Append` of branches that are on every segment alike. `INTERSECT` and
`EXCEPT`, with `ALL` or not, that Tessera takes SHALL be a `TessAgg` in
place of the core's `SetOp`, over its two sides and their flag. Such a
set operation under `ORDER BY`, in `CREATE TABLE AS` or in a
materialized view being refreshed SHALL be a `TessAgg` too, below the
Motion the core places above it, if any. The rows SHALL be the core's,
and rows written to a table distributed by a column SHALL each be on
the segment that column names. A set operation in a correlated
subquery, with a branch's constant column, or with a column whose
typmod differs between its branches SHALL stay the core's, as SHALL one
whose grouping the core costs lower, such as one of a single column or
of text.

#### Scenario: UNION
- **WHEN** branches with NULLs and duplicates are combined by `UNION`
- **THEN** the rows are the core's, grouped by `TessAgg`
- **Verified by:**
  `test/greengage/sql/setop.sql::Two columns of words; NULL is a value
  of its own, duplicates within a`

#### Scenario: INTERSECT and EXCEPT
- **WHEN** two sides are combined by `INTERSECT` and `EXCEPT`, with
  `ALL` and without
- **THEN** the rows are the core's, grouped by `TessAgg`
- **Verified by:**
  `test/greengage/sql/setop.sql::INTERSECT and EXCEPT, with ALL or not:
  both sides grouped by every`

#### Scenario: Under ORDER BY
- **WHEN** a set operation is sorted, by a column whose type differs
  between its branches too
- **THEN** it is a `TessAgg` under the core's Motion, and the rows are
  the core's, in their order
- **Verified by:**
  `test/greengage/sql/setop.sql::Where the core looks the set
  operation's columns up among the targets`;
  `test/greengage/sql/setop.sql::Under ORDER BY and in CREATE TABLE AS,
  TessAgg under the core's`

#### Scenario: Written to a table
- **WHEN** a set operation fills a table by `CREATE TABLE AS`,
  distributed by a column that is not its first and distributed
  randomly, and fills a materialized view that is refreshed after its
  inputs change
- **THEN** the rows are the core's, and each row of the table
  distributed by a column is on the segment that column names
- **Verified by:**
  `test/greengage/sql/setop.sql::Where the core looks the set
  operation's columns up among the targets`

#### Scenario: Set operations the core keeps
- **WHEN** a set operation stands in a correlated subquery, has a
  branch's constant column, has a column of `timestamp(0)` in one branch
  and of `timestamp(6)` in the other, or groups one column
- **THEN** the plan holds the core's node for it, and the rows are the
  core's; a table it fills has the core's column types
- **Verified by:**
  `test/greengage/sql/setop.sql::In a correlated subquery, which runs
  where its outer row is: the`;
  `test/greengage/sql/setop.sql::A column whose typmod differs between
  the branches, timestamp(0) and`;
  `test/greengage/sql/setop.sql::A branch's constant column: the
  core's`;
  `test/greengage/sql/setop.sql::One column: the core's grouping costs
  less than the node's batches of`

## ADDED Requirements

### Requirement: Grouping in Greengage's stages
A Motion moves rows between slices: it gathers them, redistributes them
by a hash of keys, or sends them to every segment. A grouping that the
core plans in two stages, and that Tessera takes where its cost is
lower, SHALL be a `TessAgg` in each: the partial one on each segment,
whose partial values cross the Motion, and the final one where the
Motion brings each group together. A grouping by the key of distribution
SHALL be one `TessAgg` on the segment of each group. The core's
aggregates that Tessera computes a row at a time SHALL take both stages
through their own combine functions. Grouping sets SHALL leave the
grouping to the core. The results SHALL be the core's, with no rows on
some segments or on all.

#### Scenario: Two stages
- **WHEN** counts, sums, averages and extremes of each type, and
  aggregates that Tessera computes through the core's functions, are
  grouped in two stages
- **THEN** the rows are the core's, and both stages are `TessAgg`
- **Verified by:**
  `test/greengage/sql/agg.sql::Two stages: counts, sums, averages and
  extremes of each type a word`;
  `test/greengage/sql/agg.sql::The core's aggregates in two stages: the
  partial one sends its`

#### Scenario: One stage on the segment of each group
- **WHEN** rows are grouped by their key of distribution
- **THEN** one `TessAgg` on each segment gives the core's rows
- **Verified by:**
  `test/greengage/sql/agg.sql::One stage, grouped by the key of
  distribution of agg_g: each group on`

#### Scenario: Grouping sets
- **WHEN** rows are grouped by `ROLLUP`
- **THEN** the core groups them over Tessera's scan, and the rows are
  the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::Grouping sets and ROLLUP, which the core
  computes over Tessera's scan.`

#### Scenario: No rows
- **WHEN** no segment, or all but one, has rows to group
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::No rows on any segment, an InitPlan's
  bound leaving none when the`

### Requirement: DISTINCT aggregates in Greengage's stages
Greengage computes a `DISTINCT` aggregate in stages of its own:
groupings that drop the duplicates of the argument within each group,
on each segment and after the Motion, then the aggregates without
`DISTINCT`. Where the aggregates hold `DISTINCT` over different
arguments, a node of the core, TupleSplit, first makes one row of each
row for each argument. One `DISTINCT` argument that Tessera takes,
alone or beside other aggregates, SHALL take these stages, each a
`TessAgg`, also where the core kept none but its one-stage sorted
grouping, and also under `HAVING`. `DISTINCT` aggregates of different
arguments, with groups and with no other aggregate, SHALL take each
grouping of the core's stages above its first Motion as a `TessAgg`,
where the core's plan holds them and Tessera's cost is lower,
TupleSplit, the grouping below that Motion and the Motions staying the
core's. The grouping SHALL stay the core's for a `FILTER` of a
`DISTINCT` aggregate beside other aggregates or where the core kept
only its one-stage grouping; for different arguments without groups,
beside other aggregates or with a `FILTER`; for an ordinary aggregate
that `HAVING` alone names where every aggregate of the targets is
`DISTINCT` and the core built its stages; and for one argument beside
an aggregate without a combine function, under a key named twice or as
its argument under a relabeling, or with `gp_enable_agg_distinct` off.
The results SHALL be the core's.

#### Scenario: A DISTINCT aggregate
- **WHEN** one `DISTINCT` aggregate is computed alone, also with a
  `FILTER` of its argument, and beside others, also over a few groups
  after a selective filter; and with a `FILTER` beside others, beside
  an aggregate without a combine function, under a key named twice, of
  an argument relabeled, and with `gp_enable_agg_distinct` off
- **THEN** the rows are the core's; each of Greengage's stages is a
  `TessAgg` where Tessera takes the grouping, and the last five are
  grouped by the core
- **Verified by:**
  `test/greengage/sql/agg.sql::One DISTINCT aggregate beside others:
  Greengage's stages by the keys`;
  `test/greengage/sql/agg.sql::A FILTER of the DISTINCT aggregate
  alone, of its argument, which the`;
  `test/greengage/sql/agg.sql::The same with a DISTINCT aggregate: the
  core keeps only its one-stage`

#### Scenario: Under HAVING
- **WHEN** `HAVING` names the `DISTINCT` aggregate of the targets, or
  one of its own, or an ordinary aggregate beside one of the targets,
  with a bound that a group passes only once its stages merge; and an
  ordinary aggregate where the targets hold `DISTINCT` ones alone,
  over the stages the core built and over those Tessera builds where
  the core kept only its one-stage grouping
- **THEN** each stage is a `TessAgg`, but over the stages the core
  built, which the core groups, and the rows are the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::HAVING over a DISTINCT aggregate's
  stages, which the top one applies`;
  `test/greengage/sql/agg.sql::An ordinary aggregate that HAVING alone
  names, the targets' all`

#### Scenario: Different arguments
- **WHEN** rows are grouped with `DISTINCT` aggregates of two and of
  three arguments, two aggregates sharing one, an argument also a key,
  NULLs among them, one only in `HAVING`
- **THEN** TupleSplit, the grouping below the first Motion and the
  Motions are the core's, each grouping above is a `TessAgg`, and the
  rows are the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::DISTINCT aggregates of different
  arguments: the core's TupleSplit`

#### Scenario: Different arguments without pruning, and spilled
- **WHEN** the same is computed with `gp_enable_agg_distinct_pruning`
  off, and with more distinct values than the node's memory holds
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::DISTINCT aggregates of different
  arguments, 200000 values of one and`

#### Scenario: Different arguments the core keeps
- **WHEN** `DISTINCT` aggregates of different arguments have no groups,
  or stand beside an ordinary aggregate, or one has a `FILTER`
- **THEN** the core groups the rows over Tessera's scan, and the rows
  are the core's
- **Verified by:**
  `test/greengage/sql/agg.sql::Different arguments the core groups:
  without groups, where its stage`

### Requirement: NOT IN on the segments
Greengage plans `NOT IN` as a hash join of its own type. It returns an
outer row only where no inner row equals it, and it takes NULLs as the
SQL standard asks: an inner side that holds a NULL leaves no row, and
an outer row whose value is NULL is left out unless the inner side is
empty. The core applies these rules on each segment. Where the
comparison is of one column and Tessera's cost is lower, Tessera SHALL
take this join as a `TessHashJoin` that applies the same rules on each
segment, and `EXPLAIN` SHALL name its type `Left Anti Semi (Not-In)`.
Where the column can be NULL, Tessera SHALL take it only where each
segment sees the whole inner side. The rows SHALL be the core's, but
where the core reads such a join again: there they SHALL be those SQL
asks for. A comparison of several columns SHALL stay the core's.

#### Scenario: A column that cannot be NULL
- **WHEN** `NOT IN` compares columns declared `NOT NULL`, as TPC-H's
  Q16 does, with the inner side empty on some segments and spilled
- **THEN** the join is a `TessHashJoin` named as the core's, and the
  rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::NOT IN of one column declared NOT NULL,
  which Greengage plans as a`;
  `test/greengage/sql/join.sql::The same past a statement_mem of 3 MB:
  600000 rows against a column`

#### Scenario: A column that can be NULL
- **WHEN** the inner side holds a NULL on one segment only, after a
  spill and in a batch of NULLs alone; and outer NULLs meet an empty
  and a non-empty inner side
- **THEN** the join is a `TessHashJoin`, and the rows are the core's
- **Verified by:**
  `test/greengage/sql/join.sql::NOT IN of a column that can be NULL,
  whose comparison the core wraps`;
  `test/greengage/sql/join.sql::Columns that can be NULL, the inner
  side sent to every segment and`

#### Scenario: Read again
- **WHEN** `NOT IN` stands in a correlated subquery, with an inner NULL
  and without one
- **THEN** the rows are those of the same query written without
  `NOT IN`
- **Verified by:**
  `test/greengage/sql/join.sql::Read again in a correlated subquery,
  whose join keeps its table over`

#### Scenario: NOT IN the core keeps
- **WHEN** `NOT IN` compares two columns at once, declared `NOT NULL`
  and not
- **THEN** the core computes it over Tessera's scans, and the rows are
  the core's
- **Verified by:**
  `test/greengage/sql/join.sql::Two columns at once, declared NOT NULL
  and not: the core's join, whose`

## REMOVED Requirements

### Requirement: Aggregation in Greengage's stages
**Reason**: Split in two, each of one topic: "Grouping in Greengage's
stages" and "DISTINCT aggregates in Greengage's stages", which together
promise what it did, and more for `DISTINCT` aggregates.
**Migration**: The scenarios moved with their tests: those of a
grouping to the first, "A DISTINCT aggregate" to the second.
