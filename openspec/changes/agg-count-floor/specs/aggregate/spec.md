## ADDED Requirements

### Requirement: The groups of a top-N by count
When a `TessSort` with a bound of n rows sorts the groups of its child
`TessAgg` by the node's `count(*)` first, descending, the node MAY read
its input twice and make groups only for the keys that a first pass
can not rule out of the n largest groups. It MAY do so only where it
groups with `GROUP BY` and no grouping sets, has no `HAVING`, is no
stage of a parallel plan, reads a `TessHeapScan` or a
`TessParquetScan` whose clauses read columns of a fixed length alone,
has no volatile function in its keys or its input, groups by keys of
integers, dates, times, timestamps, booleans or money alone, gives as
outputs only its keys, its aggregates and constants, sorts by a
`count(*)` without `FILTER`, and computes only `count`, `min` and
`max` of integers, dates, times and timestamps, and `sum` and `avg` of
`smallint`, `integer` and `bigint`, each of a column or a constant,
with no `FILTER` and no `DISTINCT`. The rows SHALL
then be ones the core can return: every group returned SHALL be a
group of the input with the core's aggregates, and the groups SHALL be
n largest by count, ordered as the sort's keys order them, ties at the
bound among any of the groups tied. The errors SHALL be the core's,
but that a value of a Parquet column which only a dropped row would
ask for SHALL not be made, as the source makes only the values asked,
and a Parquet file replaced while the node reads it MAY raise the
error of a changed file at the next pass, as a rescan does.

`EXPLAIN (ANALYZE)` of a node that read its input twice SHALL show
`Count Floor`, the count below which its second pass dropped rows, and
`Rows Below Floor`, the rows it dropped; with `VERBOSE`, `Sampled
Groups`, the groups of its sample, and the memory of the one filter
its passes kept: `Floor Counters` or `Floor Keys Met Twice`. A node
that read its input once SHALL show none of them.

#### Scenario: A top-N by count past a floor
- **WHEN** 200 000 rows, ten keys of a thousand rows and the others
  mostly of one, are grouped by their key and ordered by `count(*)`
  descending under `LIMIT 10`, with a `sum` of a `smallint`, an `avg`
  of a `bigint` and a `min` of a `date`
- **THEN** `EXPLAIN (ANALYZE)` shows a `Count Floor` above 1 and rows
  below it, with `VERBOSE` `Floor Counters` alone, and the rows are
  the core's
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/A top-N by count past a floor`

#### Scenario: Keys of several kinds
- **WHEN** such groupings are keyed by `smallint`, `bigint`, `date`,
  `timestamp` and `boolean`, by two columns, and by keys `NULL` in some
  rows, over a heap table and over a Parquet table
- **THEN** `EXPLAIN (ANALYZE)` shows a `Count Floor`, and the rows are
  the core's, the group of `NULL` keys among them where it is among
  the largest
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/Keys of several kinds`;
  `test/sql/parquet_copy.sql::spec: aggregate/Keys of several kinds`

#### Scenario: Ties and floors past a counter
- **WHEN** many groups have the count of the tenth, and the sort orders
  by the count and then by the key, under `LIMIT 10` and under `LIMIT
  10 OFFSET 5`; and when the tenth group has more than 255 rows
- **THEN** the rows are the core's, in the core's order, and the
  second shows a `Count Floor` past 255
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/Ties and floors past a counter`

#### Scenario: Groups of one row
- **WHEN** almost every key has one row, four have two, and the sort
  orders by the count alone, and then by the count and the key
- **THEN** with the count alone `EXPLAIN (ANALYZE, VERBOSE)` shows a
  `Count Floor` of 2 and `Floor Keys Met Twice` alone, and the result
  holds the four groups of two rows, the core's, and six groups of one
  row, each a key of the input; with the key, the core's rows in the
  core's order
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/Groups of one row`

#### Scenario: A bound at run time and a rescan
- **WHEN** the bound is a parameter of a prepared statement executed
  with 10 and then 20, and the grouping is the inner side of a
  lateral join whose clause and bound change with the outer row, so
  that each rescan has other largest groups
- **THEN** `EXPLAIN (ANALYZE)` shows a `Count Floor`, and each
  execution's rows are the core's
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/A bound at run time and a rescan`

#### Scenario: Groupings that read their input once
- **WHEN** a grouping has a key of `text`, of `numeric` or of
  `float8`, a clause over a column of `text` below it, `HAVING`, a
  volatile function, a `sum` of
  `float8` two of whose rows in a small group pass its range, an
  argument that can fail, an output `1 / k` of a key 0 in a small
  group, a sort by `count(*) FILTER (...)`, an ascending sort, a sort
  by another aggregate first, no bound, few groups, a sample past
  `hash_mem`, or reads the rows of a gather
- **THEN** `EXPLAIN (ANALYZE)` shows no `Count Floor`, and the rows and
  errors are the core's
- **Verified by:**
  `test/sql/agg.sql::spec: aggregate/Groupings that read their input once`
