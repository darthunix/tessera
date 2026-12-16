# Spec Delta

## ADDED Requirements

### Requirement: Scans by an index on the segments
A scan of a heap table by an index, by an index alone or by a bitmap
that Tessera takes on the segments SHALL be a `TessHeapScan` that reads
the table in that mode, under the PostgreSQL planner, and under GPORCA
where the scan is the input of a node of Tessera. A **bitmap** is the
set of a table's rows that one or more indexes found, gathered before
the table is read. Where a node of Tessera reads the rows, a bitmap
that Greengage's own bitmap index builds, alone or combined with
others, SHALL be read by the core's `Bitmap Heap Scan` under a
`TessPack`, and a table append-optimized by row or by column, read by
a bitmap or by an index alone, by the core's scan under a `TessPack`.
The rows SHALL be the core's: rows deleted or updated left out, the
rows of a page the bitmap kept whole checked again against its
conditions, and the same rows each time the scan is read again. A scan
by an index alone SHALL read only columns the index returns, a partial
index's among them.

#### Scenario: Heap tables by an index and by a bitmap
- **WHEN** a heap table is read by an index, by an index alone, by a
  partial index alone, by a bitmap, by two bitmaps combined by `AND`
  and by `OR`, and by a bitmap too large to keep each row, at the top
  of a query and on the inner side of a nested loop, with
  `tessera.enable` on and off
- **THEN** the plans show a `TessHeapScan` in each mode, and the rows
  are the same
- **Verified by:**
  `test/greengage/sql/index.sql::spec: greengage/Heap tables by an
  index and by a bitmap`

#### Scenario: Heap tables by an index under GPORCA
- **WHEN** groupings read a heap table by an index, by an index alone
  with a filter on a column the index carries and the query does not
  return, and by a bitmap, and a grouping reads a join GPORCA plans as
  an index nested loop, with `optimizer` on, with `tessera.enable` on
  and off
- **THEN** GPORCA's scans under the groupings are `TessHeapScan` in
  their modes, the `Nested Loop` and its inner `Index Scan` are the
  core's, and the rows are the same
- **Verified by:** pending

#### Scenario: Greengage's bitmap index
- **WHEN** a heap table is read by a bitmap of Greengage's bitmap
  index, alone and combined with a btree index's, with `tessera.enable`
  on and off
- **THEN** the plan shows the core's `Bitmap Heap Scan` under a
  `TessPack`, and the rows are the same
- **Verified by:**
  `test/greengage/sql/index.sql::spec: greengage/Greengage's bitmap
  index`

#### Scenario: Append-optimized tables by an index
- **WHEN** tables append-optimized by row and by column, with deleted
  rows, are read by a bitmap and by an index alone, with `optimizer`
  off and on, with `tessera.enable` on and off
- **THEN** the plans show the core's scans under a `TessPack`, and the
  rows are the same
- **Verified by:**
  `test/greengage/sql/index.sql::spec: greengage/Append-optimized
  tables by an index`

### Requirement: Index lookups of a join on the segments
A `TessHashJoin` of an inner, left, semi or anti join SHALL look its
outer keys up in a btree index of its inner table on the segments only
where the core places the join as it places its own index nested loop:
the inner table read where its rows lie, as the core's path of it gives
them, and the outer rows brought to it by the core's Motions, moved by
the join key, sent to every segment or left where they are. Where the
core places no such loop, the join SHALL build its hash table from its
inner side, as without a lookup. A lookup SHALL read only a heap table
that is neither partitioned nor append-optimized. Greengage's semi join
done as an inner join under a `Unique`, `NOT IN`, and a join by the key
that partitions its outer table SHALL take no lookup. A query whose join
looks up an index SHALL be sent to the segments that its scans'
conditions name, the lookup counted as the core's scan of its table with
the same conditions. The rows SHALL be the core's.

#### Scenario: A replicated inner table
- **WHEN** inner, left, semi and anti joins look up the index of a
  replicated table, with `tessera.enable` on and off
- **THEN** the plans show the join's lookup of the index and no Motion
  of the outer rows, and the rows are the same
- **Verified by:** pending

#### Scenario: An inner table distributed by the join key
- **WHEN** inner, left, semi and anti joins look up the index of a
  table distributed by the join key, the outer rows distributed by
  another key, with `tessera.enable` on and off
- **THEN** the plans show the outer rows moved by the join key under
  the join's lookup, and the rows are the same
- **Verified by:** pending

#### Scenario: An inner table distributed by another key
- **WHEN** an inner join and a left join could look up the index of a
  table distributed by a key other than the join key, with
  `tessera.enable` on and off
- **THEN** the inner join looks up the index with the outer rows sent
  to every segment, the left join builds its hash table from its inner
  side, and the rows are the same
- **Verified by:** pending

#### Scenario: Joins without a lookup
- **WHEN** joins by an indexed key read a partitioned inner table, an
  append-optimized one and one too small for the core to read by its
  index, the core plans a semi join as an inner join under a `Unique`
  and an anti join for `NOT IN`, and a join's key partitions its outer
  table, distributed by another key, with `tessera.enable` on and off
- **THEN** no plan shows a lookup of an index, and the rows are the
  same
- **Verified by:** pending

#### Scenario: A lookup on one segment
- **WHEN** a join of two tables distributed by the join key looks up
  the inner table's index, the key limited to a list of values that
  all lie on one segment, and a left join of the same tables looks it
  up with the list in `ON` alone
- **THEN** both plans show the lookup with no Motion below the join,
  the first runs its slice on one segment and the second on every
  segment, and the rows are those with `tessera.enable` off
- **Verified by:** pending

### Requirement: Dynamic index and foreign scans under GPORCA
Under a node of Tessera, GPORCA's dynamic index, index-only, bitmap and
foreign scans SHALL stay the core's, read through a `TessPack`. Where
GPORCA puts an `Append` over several dynamic scans of one table, as for
a table with foreign partitions, the `Append` SHALL be a `TessAppend`,
Tessera's node that reads the branches of an `Append` in batches, over
them, each pruned by the selector they share.

#### Scenario: Dynamic scans by an index
- **WHEN** a join reads a partitioned table by a dynamic index scan, a
  dynamic index-only scan and a dynamic bitmap scan, with `optimizer`
  on, with `tessera.enable` on and off
- **THEN** the scans are the core's under a `TessPack`, and the rows
  are the same
- **Verified by:** pending

#### Scenario: A table with foreign partitions
- **WHEN** a join reads a table with a foreign partition and local
  ones, its partitions chosen by the join, with `optimizer` on, with
  `tessera.enable` on and off
- **THEN** the plan shows a `TessAppend` over a `TessDynamicScan` and a
  `TessPack` over the core's dynamic foreign scan, and the rows are the
  same
- **Verified by:** pending
