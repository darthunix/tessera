# greengage Specification

## Purpose
Tessera on Greengage 7, a fork of PostgreSQL 12 that spreads a table
over many servers, the **segments**, and runs one query on all of them
at once. A **coordinator** plans the query and cuts the plan into
**slices**; a **Motion** passes rows from the slices of one set of
servers to another. The same tree builds Tessera for either core, and
Tessera's nodes run inside the slices, on every segment that holds a
table's rows. This spec says when Tessera's nodes run there, what
plans they take part in, and what stays the core's. How the port is
built is in [design.md](design.md).

## Requirements

### Requirement: The switch on Greengage
Greengage 7 is an MPP fork of PostgreSQL 12: a coordinator plans a
query and cuts the plan into slices, and the segments, the servers
that hold the data, run them. There, `tessera.enable` SHALL be off by
default. While `optimizer` is on, the coordinator plans a query with
GPORCA, which adds no node of Tessera: a query that the coordinator
would give to GPORCA with `tessera.enable` and `optimizer` both on
SHALL fail with the error "tessera.enable conflicts with optimizer",
SQLSTATE `0A000`. A query that the core itself keeps from GPORCA, a
parallel retrieve cursor's and a `COPY ... IGNORE EXTERNAL
PARTITIONS`, SHALL be planned.

#### Scenario: Both settings on
- **WHEN** the default of `tessera.enable` is read, and a query runs
  with `optimizer` and `tessera.enable` on, then with either off
- **THEN** the default is off, the first query fails with the error
  "tessera.enable conflicts with optimizer", and the others run
- **Verified by:**
  `test/greengage/sql/orca.sql::GPORCA calls none of the hooks that
  add Tessera's paths: on Greengage`

#### Scenario: Queries the core keeps from GPORCA
- **WHEN** a parallel retrieve cursor is declared and a `COPY ...
  IGNORE EXTERNAL PARTITIONS` runs with both settings on
- **THEN** both are planned and run
- **Verified by:**
  `test/greengage/sql/orca.sql::Queries the core keeps from GPORCA are
  planned.`

### Requirement: Tessera's settings on the segments
Every setting of Tessera SHALL have, on every segment, the value it has
on the coordinator for the query: in the process of the query's first
slice, in the processes of its further slices, which start with the
settings marked to be synchronized alone, and in those that the
session started before, which take the settings with each query.
`SET LOCAL` SHALL last the transaction there too. With
`tessera.enable` off, no node of Tessera SHALL be planned.

#### Scenario: Settings off their defaults
- **WHEN** every setting of Tessera is set off its default, and read
  on every segment from the first slice and from a further one
- **THEN** every segment shows the coordinator's value
- **Verified by:**
  `test/greengage/sql/settings.sql::Every setting off its default, a
  switch turned over, a number halved`

#### Scenario: SET LOCAL
- **WHEN** settings are set by `SET LOCAL` in a transaction, read on
  the segments, and read again after its end
- **THEN** the segments show the transaction's value inside it and the
  session's after it
- **Verified by:**
  `test/greengage/sql/settings.sql::SET LOCAL lasts the transaction,
  on the segments too, in the writers`

#### Scenario: The switch decides the plan
- **WHEN** a query is planned with `tessera.enable` on, then off
- **THEN** the first plan holds nodes of Tessera and the second none
- **Verified by:**
  `test/greengage/sql/settings.sql::tessera.enable decides the plan.`

### Requirement: Tables read in batches on the segments
A scan of a heap table that Tessera takes on the segments SHALL be a
`TessHeapScan`. A scan of a table append-optimized by row or by
column, compressed or not, that Tessera takes SHALL be a `TessPack`
over the core's `Seq Scan`: the pack reads the table's blocks itself,
and `EXPLAIN ANALYZE` shows the `Seq Scan` never executed. A scan that
returns system columns, the segment of a row, its place or its table,
SHALL be a `TessPack` over the core's scan of a heap or an
append-optimized table, which then runs and returns them. The rows
SHALL be those of the core's scan: rows deleted or updated left out,
a column added after rows were written read as its missing value, and
partitions pruned when planned, at the start of a generic plan and by
an InitPlan's value. An error raised on a segment SHALL reach the
client as the core's does.

#### Scenario: Append-optimized tables read by Tessera
- **WHEN** tables append-optimized by row and by column, compressed,
  with NULLs of fixed and of variable width, are read with Tessera on
  and off
- **THEN** the rows are the same, and the pack read the blocks
- **Verified by:**
  `test/greengage/sql/ao_reader.sql::ao_row and ao_column, compressed,
  with NULLs of fixed and of variable`;
  `test/greengage/sql/scan.sql::TessPack reads an append-optimized
  table itself, by Greengage's`

#### Scenario: Rows deleted, updated and added to
- **WHEN** a heap and an append-optimized table hold deleted rows and
  old versions of updated ones, and a table by row has a column added
  after rows were written
- **THEN** the scans return the rows of the core's
- **Verified by:**
  `test/greengage/sql/scan.sql::Rows deleted and rows updated, whose
  old versions a scan must skip.`;
  `test/greengage/sql/ao_reader.sql::Deleted and updated rows, which
  the visibility map hides, over several`;
  `test/greengage/sql/ao_reader.sql::ao_row: columns added after rows
  were written, which those rows do not`

#### Scenario: System columns
- **WHEN** the segment, the place and the table of rows are read from
  a heap and an append-optimized table
- **THEN** the core's scan runs under `TessPack`, and the rows are the
  core's
- **Verified by:**
  `test/greengage/sql/scan.sql::System columns: the segment of a row,
  its place and its table, which`

#### Scenario: Partitions pruned
- **WHEN** a table partitioned by month is read with partitions pruned
  when planned, at the start of a generic plan and by an InitPlan
- **THEN** the rows are the core's, and the pruned partitions are not
  read
- **Verified by:**
  `test/greengage/sql/scan.sql::Pruned when planned.`;
  `test/greengage/sql/scan.sql::Pruned at the start of a generic plan`;
  `test/greengage/sql/scan.sql::Bounded by InitPlans, whose values
  prune`

#### Scenario: An error on a segment
- **WHEN** a clause of the filter raises an error on a segment in the
  middle of its rows
- **THEN** the query fails with the core's error
- **Verified by:**
  `test/greengage/sql/scan.sql::An error on a segment, in a clause of
  the filter, in the middle of a`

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

### Requirement: Sorts and limits on the segments
A sort that Tessera takes under the Motion that merges the segments'
rows SHALL be a `TessSort` on each segment, by the same keys. The limit
that the core puts on each segment below that Motion over such a sort
SHALL be a `TessLimit`, and its bound, from constants or from a generic
plan's parameters, SHALL reach the sort below, which sorts only the
bound's rows where all the memory that takes fits its own, and sorts
every row otherwise. A sort whose first key is a `float8` under a limit,
and one over a `UNION ALL` of columns of different types, SHALL stay the
core's. The rows SHALL be the core's, in the core's order, for a cursor
read in parts too.

#### Scenario: Sorted on each segment
- **WHEN** rows are sorted by keys of every kind, both directions and
  both places of NULL
- **THEN** the rows come in the core's order, sorted by `TessSort` on
  each segment
- **Verified by:**
  `test/greengage/sql/sort_limit.sql::TessSort on each segment, the
  Gather Motion merging by its keys.`

#### Scenario: A limit on each segment
- **WHEN** a sorted query has a limit
- **THEN** each segment's `TessLimit` bounds its `TessSort`, and the
  rows are the core's
- **Verified by:**
  `test/greengage/sql/sort_limit.sql::A limit: the core limits each
  segment's rows before the Gather Motion`

#### Scenario: Sorts the core keeps
- **WHEN** a query sorts by a `float8` first under a limit, and a
  query sorts a `UNION ALL` of an `int` and a `bigint` column
- **THEN** the core sorts, and the rows are the core's, in its order
- **Verified by:**
  `test/greengage/sql/sort_limit.sql::A first key of float8 under a
  limit: the core sorts, by design.`;
  `test/greengage/sql/sort_limit.sql::A set operation the planner does
  not make one relation of: UNION ALL`

#### Scenario: A cursor
- **WHEN** a cursor over a sort is read in parts
- **THEN** the rows are the core's, in its order
- **Verified by:**
  `test/greengage/sql/sort_limit.sql::A cursor reads the rows in parts:
  the same rows with Tessera on and`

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

### Requirement: Nodes read again
A node of Tessera that the core reads again, in a SubPlan for each
outer row, under a nested loop, in a common table expression read
twice, in a recursive query or in a generic plan run again, SHALL give
the rows of the core's plan each time, on the segments and on the
coordinator.

#### Scenario: In a SubPlan
- **WHEN** a correlated subquery aggregates, then sorts and limits, the
  rows below its outer row's value, on the coordinator and on the
  segments
- **THEN** each outer row gets the core's result
- **Verified by:**
  `test/greengage/sql/rescan.sql::An aggregate of the rows in a range
  below the outer row's a: TessAgg and`;
  `test/greengage/sql/rescan.sql::The same with the outer rows on the
  segments, which run the SubPlans,`;
  `test/greengage/sql/rescan.sql::The first row in an order, then the
  second and third, of the rows`

#### Scenario: A hash join read again
- **WHEN** a `TessHashJoin` runs in a SubPlan whose outer rows differ
- **THEN** each outer row gets the core's result
- **Verified by:**
  `test/greengage/sql/rescan.sql::TessHashJoin in a SubPlan: the outer
  side's rows differ from row to`

#### Scenario: Shared and recursive
- **WHEN** a common table expression is read twice, and a recursive
  query aggregates in its recursive term
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/rescan.sql::A common table expression read twice:
  shared, its producer runs once`;
  `test/greengage/sql/rescan.sql::A recursive query, whose recursive
  term's SubPlan aggregates anew at`

### Requirement: Temporary files as workfiles
A workfile is a temporary file that Greengage's manager counts and
removes with the query that made it. A temporary file of Tessera on
Greengage SHALL be a workfile: the limits of workfiles per query,
`gp_workfile_limit_per_query` and `gp_workfile_limit_files_per_query`,
SHALL count it and fail the query as they fail the core's, in a
cursor's reader processes too. It SHALL be removed when the query,
the cursor, its transaction or the subtransaction that made it ends:
completed, committed, rolled back, cancelled or failed.

#### Scenario: Held by a cursor
- **WHEN** a cursor over a sort that spilled is open, then closes, ends
  with its transaction, goes with a savepoint's rollback, or is kept
  past its commit
- **THEN** the file is on every segment while the cursor is open in its
  transaction, and none is left after; a cursor kept past its commit
  still gives its rows
- **Verified by:**
  `test/greengage/sql/memory.sql::An open cursor over a sort that
  spilled holds Tessera's file on every`;
  `test/greengage/sql/memory.sql::A cursor opened in a savepoint goes
  with it when the transaction rolls`;
  `test/greengage/sql/memory.sql::A cursor kept past its transaction:
  its rows are kept on the`

#### Scenario: A cancel and an error
- **WHEN** a query that spilled is cancelled, or fails in an exception
  block
- **THEN** no file of Tessera is left
- **Verified by:**
  `test/greengage/sql/memory.sql::A cancel: a cursor whose rows come
  slowly, a volatile column computed`;
  `test/greengage/sql/memory.sql::An exception block: a loop over the
  rows of a sort that spilled raises`

#### Scenario: The limits per query
- **WHEN** a sort, a grouping and a join spill past the limits of
  workfiles per query, by size and by number, with Tessera on and off
- **THEN** each fails as the core's does, and no file is left
- **Verified by:**
  `test/greengage/sql/memory.sql::The limits of workfiles per query
  count Tessera's files, with Tessera`

### Requirement: Kernels on the segments
The kernels SHALL compute on the segments, a batch at a time, the
filters by `~`, `!~` and `~*`, `regexp_replace` and `regexp_match`,
with classes of characters, under the database's default collation,
`"C"` and another collation of libc, and `EXTRACT` of a timestamp and
of a timestamptz, which is `date_part` of a `float8` on PostgreSQL 12,
but for the Julian day, the epoch, the zone and the infinities, which
the core's function computes a row at a time. The results SHALL be the
core's. A varlena value is one of variable
length, whose header holds its length: Greengage writes the header in
network byte order, PostgreSQL in the machine's. The kernels read it in
the order they were built for; loaded into a server that writes the
other, they SHALL fail to load, SQLSTATE `55000`.

#### Scenario: Classes under the collations
- **WHEN** patterns with classes filter Latin, Greek and Cyrillic words
  under `"C"` and under a collation of libc other than the default
- **THEN** the rows are the core's
- **Verified by:**
  `test/greengage/sql/regexp.sql::"C": the classes hold ASCII alone.`;
  `test/greengage/sql/regexp.sql::A collation of libc other than the
  default, by its locale.`

#### Scenario: Replacement and match
- **WHEN** `regexp_replace` and `regexp_match` are computed in a scan's
  output
- **THEN** the values are the core's
- **Verified by:**
  `test/greengage/sql/regexp.sql::The replacement and the match in a
  scan's output, where the kernels`

#### Scenario: EXTRACT
- **WHEN** every field of a timestamp, and of a timestamptz the fields
  of its time, its day, week, year, ISO year, day of the week and of
  the year and its zone, are extracted in a filter, over infinities
  and NULLs too
- **THEN** the values are the core's, to the last bit
- **Verified by:**
  `test/greengage/sql/scan.sql::EXTRACT of a timestamp and of a
  timestamptz, before PostgreSQL 14`

#### Scenario: Kernels of the other byte order
- **WHEN** the kernels built for one byte order of varlena headers are
  preloaded into a server that writes the other
- **THEN** the module fails to load, SQLSTATE `55000`
- **Verified by:** review only — no suite builds the kernels for the
  byte order the server does not write; every run of CI loads the
  right one.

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

### Requirement: The Parquet module on the coordinator
On Greengage the module `tessera_parquet` SHALL be built and installed
with Tessera's modules, and it SHALL be preloaded on the coordinator
and on every segment. A foreign table of its wrapper SHALL take
Greengage's option `mpp_execute` of a table, a server or the wrapper,
and the core's default, `coordinator`. A table whose `mpp_execute` is
`coordinator` and a `COPY ... TO` a file with `FORMAT parquet` without
the option `on_segment` SHALL behave as the capabilities `parquet-fdw`
and `parquet-copy` say, the files read and written on the coordinator,
a path's `<SEGID>` and `<SEG_DATA_DIR>` taken as they are written, as
the core's `COPY` takes them; neither SHALL run in parallel. An item of
such a table that begins with `<SEG_DATA_DIR>/`, which is relative
there, SHALL be refused when a query is planned, `22023`.
`mpp_execute 'any'` SHALL be refused when a query is planned, `22023`,
as the core's `file_fdw` refuses it. Greengage's own options of `COPY`
other than `on_segment` SHALL be refused as options of the core's
other formats are, `0A000`. `COPY table_name` SHALL copy a partitioned
table with its partitions and refuse a materialized view, `42809`, as
Greengage's `COPY` does.

#### Scenario: A table and a copy on the coordinator
- **WHEN** a table is copied with `FORMAT parquet` to a file, and a
  foreign table of the wrapper with no `mpp_execute` reads the file
  with Tessera on and off
- **THEN** the copy reports the table's count of rows, and the foreign
  table returns the table's rows
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A table and a
  copy on the coordinator`

#### Scenario: Placements and options refused
- **WHEN** a table with `mpp_execute 'any'` is read, a table on the
  coordinator whose item begins with `<SEG_DATA_DIR>/` is read, and a
  copy with `FORMAT parquet` names `fill_missing_fields`
- **THEN** the first two raise `22023` and the third `0A000`
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Placements and
  options refused`

### Requirement: A Parquet table on every segment
A foreign table of the wrapper whose `mpp_execute` is `all segments`
SHALL be read on every segment, each reading its own files. Each item
of `files` SHALL name one file of each segment, not a pattern. It SHALL
hold the token `<SEGID>`, which each segment replaces by its number,
and SHALL begin with `/` or with the token `<SEG_DATA_DIR>/`, which
each segment replaces by its data directory. It SHALL hold no other
`<SEG_DATA_DIR>`, no character of a pattern (`*`, `?`, `[`, `\`), and
no part of the path that is `.` or `..`, so that one item names a
different path on each segment; that two paths are not one file, of
two items or through a link, is for the table's owner to keep. An item
that breaks these rules SHALL be refused when a query is planned,
`22023`, and a relative one when it is set. The coordinator SHALL open
no file of such a table: each segment SHALL open its files when its
scan begins, and a file missing there SHALL raise `58P01`, which
reaches the client with the segment that raised it. A segment past the
server's `num_segments` SHALL read none of the table's files. A backend
in utility mode SHALL read the files of its own number, `-1` on the
coordinator, as the core's `COPY` names its file there. `EXPLAIN` SHALL
show the items as the table holds them, `Parquet Paths`, in place of
the counts of files and groups of rows planned.

#### Scenario: Files of each segment
- **WHEN** a table with `mpp_execute 'all segments'` names an item of
  one file a segment, and another names two such items, and they are
  read with Tessera on and off and with GPORCA
- **THEN** they return the rows of every segment's files, each once an
  item, `EXPLAIN` shows the items, and an item that begins with
  `<SEG_DATA_DIR>/` names each segment's own data directory
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Files of each
  segment`

#### Scenario: Items refused
- **WHEN** a table with `mpp_execute 'all segments'` is read whose item
  lacks `<SEGID>`, holds `*` or `[`, a part `..` or `.`, or
  `<SEG_DATA_DIR>` past its start, and an item set is relative
- **THEN** each raises `22023` before any segment reads a file
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Items refused`

#### Scenario: A segment without its file
- **WHEN** a table with `mpp_execute 'all segments'` is read and one
  segment lacks the file of an item, and a table of a server whose
  `num_segments` leaves that segment out is read and analyzed
- **THEN** the first query raises `58P01` from that segment, which
  names the path; the second table returns the rows of the other
  segments' files
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A segment
  without its file`

#### Scenario: A backend in utility mode
- **WHEN** a backend in utility mode on the coordinator copies a query
  with `on_segment`, and reads a table with `mpp_execute 'all
  segments'` over the same path
- **THEN** the copy writes the file numbered `-1` and counts its rows,
  and the table returns them
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A backend in
  utility mode`

### Requirement: Estimates and ANALYZE of a table on every segment
`ANALYZE` of a table whose `mpp_execute` is `all segments` SHALL sample
the rows of every segment's files, as the core samples a distributed
table, and store their count and their statistics on the coordinator.
The planner SHALL take the table's rows from the last `ANALYZE`, and
before the first from the core's estimate of a table it cannot see,
opening no file; it SHALL scale them by the clauses' selectivity, as
the capability `parquet-fdw` says, and count a path's rows on one
segment, as the core counts its tables'.

#### Scenario: Rows after ANALYZE
- **WHEN** a table with `mpp_execute 'all segments'` is planned before
  and after `ANALYZE`
- **THEN** after it the plan's rows equal the rows of all segments'
  files, and `pg_stats` holds the table's columns
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Rows after
  ANALYZE`

### Requirement: COPY to a Parquet file on every segment
`COPY table_name TO 'path'` and `COPY ( query ) TO 'path'` with
`FORMAT parquet` and the option `on_segment` SHALL write on every
segment one file of the rows that the core's `COPY ... ON SEGMENT`
of the same statement writes there, in a file of no rows where it
writes none, to the path with `<SEGID>` and `<SEG_DATA_DIR>` replaced
as for a table on every segment. The option SHALL be taken by its
presence, whatever its value, as the core takes it. A path that breaks
the rules of an item of such a table, or holds a comma or ends with a
space, so that it is one item of `files` as written, SHALL be refused
before any file is written, `22023`; the core refuses only a path
without `<SEGID>`. A relative path SHALL be refused as the core's
`COPY` refuses it, `42602`. A query that changes rows, or whose `WITH`
query does, SHALL be refused, `0A000`: the core's planner gathers the
rows of a change to the coordinator and counts a `WITH` query's change
apart. A plan that reads on a segment a table read on the coordinator,
which the core's plan of such a copy does, SHALL be refused, `0A000`.
The rights to write files SHALL be checked on the coordinator, and
each segment SHALL check its own path, as the capability
`parquet-copy` says for a path. Each segment SHALL replace its file
whole, as `parquet-copy` says; a statement that fails on one segment
SHALL leave the files of the others either as they were or replaced. A
statement that ends without an error SHALL report the sum of the
segments' rows, as the core's `COPY ... ON SEGMENT` reports it.

#### Scenario: A table and a query to every segment
- **WHEN** a table, and a query over it, are copied with
  `FORMAT parquet` and `on_segment` to a path with `<SEGID>`, and a
  table with `mpp_execute 'all segments'` reads the same path
- **THEN** each copy reports its count of rows, and the tables return
  the rows copied
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A table and a
  query to every segment`

#### Scenario: The rows of each segment, as the core's
- **WHEN** a query over a distributed table that names one value of its
  key, a replicated table and a query over it, an aggregate without
  groups, a query with `LIMIT`, a function's rows and a partitioned
  table are copied with `FORMAT parquet` and with `FORMAT csv`, each
  with `on_segment`
- **THEN** each segment's Parquet file holds the rows of its file in
  CSV, and both statements report the same count
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/The rows of each
  segment, as the core's`

#### Scenario: Paths refused
- **WHEN** a copy with `on_segment` names a path without `<SEGID>`, one
  a path with `*`, one a path with a comma, and another a path that is
  a directory on one segment
- **THEN** the first three raise `22023` and write no file; the last
  raises `42809` from that segment, and its path stays a directory
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Paths refused`

#### Scenario: Statements refused
- **WHEN** a query that deletes rows, a query whose `WITH` query
  updates rows and a query over a table read on the coordinator are
  copied with `on_segment`, and a materialized view is copied
- **THEN** the first three raise `0A000` and change no row, and the
  last raises `42809`
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/Statements
  refused`

#### Scenario: A copy that fails on one segment
- **WHEN** a copy with `on_segment` over the files of an earlier one
  fails on one segment, `22008`
- **THEN** that segment keeps its earlier file, every other one has its
  earlier file or its new one, and no temporary file is left
- **Verified by:**
  `test/greengage/input/parquet.source::spec: greengage/A copy that
  fails on one segment`
