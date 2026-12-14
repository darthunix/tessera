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
values. Tessera SHALL leave the core's set operations,
`Dynamic Seq Scan`, `Partition Selector`, `Sequence` and `Shared Scan`
and the nodes below them as they are.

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
- **WHEN** queries read a partitioned table, which GPORCA scans
  dynamically, share a common table expression between slices, join by
  a key compared with `IS NOT DISTINCT FROM`, group by a `DISTINCT`
  aggregate, and put two branches together by `UNION ALL`, with
  `optimizer` on, with `tessera.enable` on and off
- **THEN** those nodes are the core's, and so is what lies below the
  selector of partitions, the `Sequence` and the `Append`, and the rows
  are those with `tessera.enable` off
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
compared with `IS NOT DISTINCT FROM`, a `NOT IN` over a column that may
be NULL, and a join whose side GPORCA prunes by a `Partition Selector`
SHALL stay the core's.

#### Scenario: Joins under GPORCA
- **WHEN** an inner, a left, a semi and an anti join, and a `NOT IN`
  over a column declared `NOT NULL`, each by a key other than the key
  of distribution, run with `optimizer` on, with `tessera.enable` on
  and off
- **THEN** each plan shows a `TessHashJoin` under GPORCA's Motions, and
  the rows are the same
- **Verified by:**
  `test/greengage/sql/orca.sql::-- spec: greengage/Joins under GPORCA`
