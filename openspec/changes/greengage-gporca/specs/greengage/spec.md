# Spec Delta

## MODIFIED Requirements

### Requirement: The switch on Greengage
Greengage 7 is an MPP fork of PostgreSQL 12: a coordinator plans a
query and cuts the plan into slices, and the segments, the servers
that hold the data, run them. There, `tessera.enable` SHALL be off by
default. While `optimizer` is on, the coordinator plans a query with
GPORCA, Greengage's own optimizer, which calls none of the hooks
through which Tessera adds its paths: with `tessera.enable` on too,
Tessera SHALL put its nodes in GPORCA's finished plan, as the
requirement "Tessera's nodes in GPORCA's plans" says. A query that
GPORCA hands back to the PostgreSQL planner, and one that the core
itself keeps from GPORCA, a parallel retrieve cursor's and a `COPY ...
IGNORE EXTERNAL PARTITIONS`, SHALL be planned by the PostgreSQL
planner with Tessera's paths.

#### Scenario: Both settings on
- **WHEN** the default of `tessera.enable` is read, and a query runs
  with `optimizer` on, with `tessera.enable` on and then off
- **THEN** the default is off, both runs return the same rows, and the
  first plan holds Tessera's nodes beside GPORCA's Motions, the second
  none
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Both settings on`

#### Scenario: A query GPORCA hands back
- **WHEN** a query that GPORCA hands back to the PostgreSQL planner,
  as `optimizer_trace_fallback` reports, runs with both settings on
- **THEN** its plan holds Tessera's nodes from the PostgreSQL planner's
  paths, and its rows are those with `tessera.enable` off
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/A query GPORCA hands
  back`

#### Scenario: Queries the core keeps from GPORCA
- **WHEN** a parallel retrieve cursor is declared and a `COPY ...
  IGNORE EXTERNAL PARTITIONS` runs with both settings on
- **THEN** both are planned and run
- **Verified by:**
  `test/greengage/sql/orca.sql::Queries the core keeps from GPORCA are
  planned.`

## ADDED Requirements

### Requirement: Tessera's nodes in GPORCA's plans
In a plan GPORCA finished, Tessera SHALL put its nodes in place of the
core's scans, filters, groupings, sorts, limits and hash joins of the
forms the requirements below name, and leave every other node the
core's. A node put in place of a core's SHALL return the same columns,
in the same order and of the same types, and its rows in the core's
order where the core's node gives one, so that the nodes above it stay
as GPORCA made them. GPORCA's slices and Motions SHALL stay as GPORCA
made them: Tessera adds, removes and changes none. A query SHALL
return the rows it returns with `tessera.enable` off, in the same order
where the query has one, and a node read again for new values of a
correlated subquery's parameters SHALL return the rows for those
values. Tessera SHALL leave the core's set operations, `Sequence` and
`Shared Scan` and the nodes below them as they are; GPORCA's dynamic
scans and selectors of partitions are taken as the requirements
"Partitioned tables in GPORCA's plans" and "Partitions chosen by a join
under GPORCA" say.

#### Scenario: The same rows and the same Motions
- **WHEN** each query of the suite runs with `optimizer` on, with
  `tessera.enable` on and off
- **THEN** both return the same rows, and the plans show the same
  Motions at the same places, one with Tessera's nodes between them
- **Verified by:** pending

#### Scenario: Read again under GPORCA
- **WHEN** a correlated subquery whose plan holds a sort, a grouping and
  a hash join runs for each row of an outer table, with `optimizer` on,
  with `tessera.enable` on and off
- **THEN** both return the same rows
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Read again under
  GPORCA`

#### Scenario: Forms left to the core
- **WHEN** queries share a common table expression between slices,
  join by a key compared with `IS NOT DISTINCT FROM`, group by a
  `DISTINCT` aggregate, and put two branches together by `UNION ALL`,
  with `optimizer` on, with `tessera.enable` on and off
- **THEN** those nodes are the core's, and so is what lies below the
  `Sequence` and the `Append`, and the rows are those with
  `tessera.enable` off
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Forms left to the
  core`

### Requirement: Scans and filters in GPORCA's plans
Under a node of Tessera, a `Seq Scan` of a heap or an append-optimized
table in GPORCA's plan SHALL be read in batches as the requirement
"Tables read in batches on the segments" says: a heap table by a
`TessHeapScan`, an append-optimized one by a `TessPack` over the core's
scan, whose filter SHALL be a `TessFilter` over it, its conditions kept
in their order.

#### Scenario: A filtered scan under a grouping
- **WHEN** a grouping over a filtered scan of a table append-optimized
  by column runs with `optimizer` on, with `tessera.enable` on and off
- **THEN** the plan shows `TessFilter` over `TessPack` over the `Seq
  Scan`, and the rows are the same
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/A filtered scan
  under a grouping`

### Requirement: Groupings in GPORCA's plans
A grouping of GPORCA's by hashing, or without keys, in one stage SHALL
be one `TessAgg`. Such a grouping in two stages, a partial one below a
Motion and a final one above it, SHALL be a `TessAgg` in both, or stay
the core's in both: the partial values cross the Motion in the node's
own format where the requirement "Grouping in Greengage's stages" gives
one, in a column of the type of the core's partial value. A grouping
over sorted input, a `GroupAggregate` over a `Sort` in one stage or in
the final one, SHALL be a `TessAgg` under a `TessSort` by the `Sort`'s
keys, so that its groups come in the core's order; the sort is left
out under a Motion that does not merge its rows. A grouping in three
stages, whose middle one combines partial values, and a grouping whose
aggregate is `DISTINCT` SHALL stay the core's; the groupings GPORCA
makes in place of a `DISTINCT` aggregate, which hold none, are
groupings as any other.

#### Scenario: Two stages under GPORCA
- **WHEN** a grouping by a column other than the key of distribution,
  with `sum` and `avg` of `numeric` and `bigint`, runs with `optimizer`
  on, with `tessera.enable` on and off
- **THEN** the plan shows a `TessAgg` below the Redistribute Motion and
  one above it, and the rows are the same
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Two stages under
  GPORCA`

#### Scenario: A grouping over sorted input under GPORCA
- **WHEN** a grouping that GPORCA plans as a `GroupAggregate` over a
  `Sort`, its groups merged in order by the Gather Motion above, runs
  with `optimizer` on, with `tessera.enable` on and off
- **THEN** the plan shows a `TessSort` over a `TessAgg` in the
  `GroupAggregate`'s place, and the rows are the same, in the same
  order
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/A grouping over
  sorted input under GPORCA`

### Requirement: Sorts and limits in GPORCA's plans
A `Sort` of GPORCA's on the segments SHALL be a `TessSort` by the same
keys, and a `Limit` on the segments over such a sort a `TessLimit`,
whose bound reaches the sort, under the rules of the requirement "Sorts
and limits on the segments". A sort under a `Merge Join` SHALL stay the
core's. The rows SHALL be in the core's order.

#### Scenario: Sorted and limited under GPORCA
- **WHEN** a query ordered by two keys with a `LIMIT` runs with
  `optimizer` on, with `tessera.enable` on and off
- **THEN** the plan shows `TessLimit` over `TessSort` below the Gather
  Motion, and the rows are the same, in the same order
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Sorted and limited
  under GPORCA`

### Requirement: Hash joins in GPORCA's plans
A `Hash Join` of GPORCA's over its `Hash` SHALL be a `TessHashJoin`
over the same two sides, by the same keys and conditions, for every
type of join the requirement "Hash joins under the core's Motions"
takes, and `NOT IN` over columns declared `NOT NULL`. A join by a key
compared with `IS NOT DISTINCT FROM` and a `NOT IN` over a column that
may be NULL SHALL stay the core's.

#### Scenario: Joins under GPORCA
- **WHEN** an inner, a left, a semi and an anti join, and a `NOT IN`
  over a column declared `NOT NULL`, each by a key other than the key
  of distribution, run with `optimizer` on, with `tessera.enable` on
  and off
- **THEN** each plan shows a `TessHashJoin` under GPORCA's Motions, and
  the rows are the same
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Joins under GPORCA`

### Requirement: Partitioned tables in GPORCA's plans
GPORCA reads a partitioned table by a dynamic scan: one node that opens
the table's partitions one after another. Under a node of Tessera, a
`Dynamic Seq Scan` SHALL be a `TessDynamicScan`, which opens one
partition at a time and reads it in batches, whether the partition is
a heap table or append-optimized by row or by column, and returns the
root table's columns in their order whatever a partition's own order.
It SHALL read the partitions the core's scan would read: those GPORCA
chose when it planned, less those the query's partition selectors
leave out, chosen anew each time the scan starts again. Its conditions
SHALL be a `TessFilter` over it. EXPLAIN SHALL print the number of
partitions to scan of the table's, and under `ANALYZE` the number
scanned, as for the core's dynamic scan. The dynamic index, index-only,
bitmap and foreign scans SHALL stay the core's, read through a
`TessPack`.

#### Scenario: Partitions chosen when planned
- **WHEN** a grouping reads a table partitioned by range of a date,
  with a condition on the date by a constant, by a parameter of a
  prepared statement and by `now()`, with `optimizer` on, with
  `tessera.enable` on and off
- **THEN** the plan shows a `TessDynamicScan` with the number of
  partitions the core's plan scans, and the rows are the same
- **Verified by:**
  `test/greengage/sql/orca_partition.sql::-- spec: greengage/Partitions
  chosen when planned`

#### Scenario: Partitions of every storage
- **WHEN** a table holds a heap partition, partitions append-optimized
  by row and by column, and a partition attached with a dropped column
  and its columns in another order, and a grouping reads it, with
  `optimizer` on, with `tessera.enable` on and off
- **THEN** the plan shows a `TessDynamicScan`, and the rows are the
  same
- **Verified by:**
  `test/greengage/sql/orca_partition.sql::-- spec: greengage/Partitions
  of every storage`

#### Scenario: Dynamic scans by an index
- **WHEN** a join reads a partitioned table by a dynamic index-only
  scan and by a dynamic bitmap scan, with `optimizer` on, with
  `tessera.enable` on and off
- **THEN** the scans are the core's under a `TessPack`, and the rows
  are the same
- **Verified by:** pending

#### Scenario: Partitions scanned
- **WHEN** a query that reads two partitions of four runs under
  `EXPLAIN (ANALYZE)`, with `optimizer` on and `tessera.enable` on
- **THEN** the `TessDynamicScan` shows two partitions to scan of four,
  and two partitions scanned
- **Verified by:** pending

### Requirement: Partitions chosen by a join under GPORCA
GPORCA prunes a partitioned table by a hash join: a `Partition
Selector` over the join's inner side reads the inner rows and chooses
the partitions they can match, and the dynamic scan on the outer side
reads only those. Such a join SHALL be a `TessHashJoin` over the core's
selector, so that the choice holds for every key type, default
partition and NULL key the core prunes by. The join SHALL read its
inner side whole before its outer side. A join that may be read again,
as on a nested loop's inner side, with a selector anywhere in its inner
side, SHALL stay the core's: the core's selector gives no rows when it
is read again. Where GPORCA puts an `Append` over several dynamic scans
of one table, as for a table with foreign partitions, the `Append`
SHALL be a `TessAppend` over them, each pruned by the selector they
share.

#### Scenario: Partitions chosen by a join
- **WHEN** inner and semi joins by keys of `integer`, `date`, `numeric`
  and `text`, over tables partitioned by range and by list with a
  default partition, the inner side holding NULL keys, run with
  `optimizer` on, with `tessera.enable` on and off
- **THEN** each plan shows a `TessHashJoin` over the `Partition
  Selector` and a `TessDynamicScan` on its outer side, and the rows are
  the same
- **Verified by:**
  `test/greengage/sql/orca_partition.sql::-- spec: greengage/Partitions
  chosen by a join`

#### Scenario: A join read again stays the core's
- **WHEN** a join over a selector is on a nested loop's inner side,
  under a grouping, with `optimizer` on, with `tessera.enable` on and
  off
- **THEN** the plan shows the core's `Hash Join` over its `Partition
  Selector`, and the rows are the same
- **Verified by:**
  `test/greengage/sql/orca_partition.sql::-- spec: greengage/A join
  read again stays the core's`

#### Scenario: A table with foreign partitions
- **WHEN** a join reads a table with a foreign partition and local
  ones, its partitions chosen by the join, with `optimizer` on, with
  `tessera.enable` on and off
- **THEN** the plan shows a `TessAppend` over a `TessDynamicScan` and a
  `TessPack` over the core's dynamic foreign scan, and the rows are the
  same
- **Verified by:** pending
