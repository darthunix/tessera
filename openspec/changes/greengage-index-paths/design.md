# Design

## Context

See proposal.md, "Why", for the cases that show the gap.

- **The heap scan's index modes.** `TessHeapScan` has four modes beside
  the sequential one. By an index it runs the core's `Index Scan` as
  its child and packs the tuples it returns. By an index alone it walks
  the index itself, in a copy of the core's loop, and reads the table's
  page only where the visibility map does not show it all visible. By
  a bitmap it builds the core's bitmap from its child and reads the
  table page by page. In lookup mode it is the inner child of a
  `TessHashJoin` and looks a batch's keys up in a btree index at once,
  as one array of keys. All four are compiled only on PostgreSQL 18
  and later (`HEAP_INDEX_MODES` in `nodes/heapscan.c`): 18 walks a
  bitmap inside the table's access method and begins an index scan
  with its instrumentation, and older cores do neither.
- **Greengage 7 is PostgreSQL 12.** Its table interface for bitmaps is
  12's: the executor iterates the bitmap and hands the table one page
  at a time (`table_scan_bitmap_next_block`), which collects the page's
  visible tuples. `index_beginscan` takes no instrumentation. Its btree
  searches an array of keys one distinct key at a time, a descent each;
  PostgreSQL 17 made keys on one leaf share a descent. Greengage has no
  parallel workers: its planner sets `parallelModeOK` off. Its own
  bitmap index access method returns a bitmap of another kind, a
  stream, which the core reads through `tbm_generic_*`, and `AND` or
  `OR` with such a bitmap gives a stream too.
- **An index on a segment.** Each segment's index covers that
  segment's rows only. A lookup that reads the index where the join
  runs finds every match only if the outer rows of each key reach the
  segment that holds the key's inner rows. The core's own index nested
  loop is placed so: its constructor, `create_nestloop_path`, finds a
  parameterized inner side, one that reads the outer row's values, and
  then never moves it; the core moves the outer rows by the join key,
  sends them to every segment, leaves them where they are, or declines
  the join. It never sends the outer rows of a left, semi or anti join
  to every segment. GPORCA does the same: a Motion over a side that
  reads the outer row's values is forbidden (`CEnfdDistribution`), and
  its index nested loop takes the outer side redistributed to the
  inner's distribution, broadcast for an inner join, or on one segment
  (`CPhysicalInnerIndexNLJoin`, `CPhysicalLeftOuterIndexNLJoin`).
- **The join's lookup on the family today.** `find_lookup` returns
  false under `TESS_MPP`. The lookup scan's path is built from an empty
  template, so on the family it would carry no distribution.
- **Targeted dispatch.** Greengage sends a slice only to the segments
  its scans' conditions name, where it can tell them; a slice fed by a
  Motion goes everywhere. For a custom scan it reads the path: a scan
  of a table whose locus, the spread of its rows over the segments, is
  the table's own counts as a `Seq Scan` with the table's conditions; a
  scan of no table with `CUSTOMPATH_GP_CHILD_ROWS_ONLY` follows its
  children; any other turns targeted dispatch off
  (`DirectDispatchUpdateContentIdsFromCustomPath`). A constant on a
  join key reaches both sides through the core's classes of equal
  values and usually removes the join's clause, so a join that keeps
  its key and runs on one segment is rare: a left join with the
  constant in `ON` and on the outer key in `WHERE` is one.
- **Append-optimized tables.** Greengage's planner reads such a table
  by a btree only through a bitmap or by the index alone; a plain index
  scan only by its own bitmap index or by an index that builds no
  bitmap (`indxpath.c`). GPORCA reads it by an index scan only with its
  bitmap index (`CXformIndexGet2IndexScan`). A fetch of one row finds
  its block through the block directory and decompresses the whole
  block.
  Tessera's reader of such tables walks the blocks forward only, with
  no seek: the scan's seek to a block (`scanToFetchTuple`,
  `fetchNextBlock`) is static in Greengage, though the block
  directory's own search is exported.
- **GPORCA's plans today.** The rewrite of a finished plan puts a
  `TessHeapScan` or a `TessDynamicScan` only in place of a sequential
  scan; any other scan under a node of Tessera, the index scans among
  them, goes under a `TessPack`. A `Nested Loop` stays the core's, its
  children walked. The rewrite knows which nodes may be read in order
  (`READ_ORDERED`): every node but the inputs of Tessera's nodes and
  the nodes under a Motion that does not merge.
- **Lookups on PostgreSQL 12 may not pay.** The lookup's prices were
  fitted on PostgreSQL 17 and later, where a batch's keys on one leaf
  share a btree descent: a descent costs 4.70 and a key 0.40, against
  the core's nested loop at 1.45 a key, 2.94 a descent and 0.177 a
  row, and a lookup is offered only within 0.8 of the loop. With a
  descent for every distinct key, as PostgreSQL 12 makes them, the
  lookup costs more than the loop for each key and is never offered.
  Whether a lookup is faster than the core's loop on PostgreSQL 12 at
  all is not known; a probe decides it before the lookups are built.
- **The contract.** The rule "No Motion of Tessera's own" forbids
  Tessera to build a Motion or to set a locus, and its check fails a
  call of the core's functions that place Motions
  (`cdbpath_motion_for_join` among them): Tessera reaches a placement
  only through the core's constructors of paths. The forecast "Index
  paths" expects the port through `compat.h` and a check of where an
  index's rows are before a lookup.

## Goals / Non-Goals

**Goals:**

- The index modes on PostgreSQL 12 with the same rows and the same
  plan data as on 18, from one source, the differences under
  `TESS_PG_MAJOR`, not under `TESS_MPP`.
- A lookup on the family only where the core itself would read the
  inner table's index for that join, placed by the core's constructor.
- GPORCA's index plans taken by the same builders as the PostgreSQL
  planner's paths.

**Non-Goals:**

- A dynamic scan read by an index in batches: `TessDynamicScan` would
  open an index of each partition; left to the roadmap.
- Lookups in a partitioned or an append-optimized inner table.
- A reader of append-optimized blocks fed by a bitmap, decided by the
  measurement below.
- Read-ahead of a bitmap's pages on PostgreSQL 12, and the skip of the
  table's pages a bitmap scan needs no column of, unless the
  measurement asks for them.
- The count of a lookup's index searches in `EXPLAIN` on a core before
  18, which has no counter of them; on the family no count of the
  segments would reach the coordinator's `EXPLAIN ANALYZE` anyway.
- Other cores before 18: `compat.h` accepts PostgreSQL 12 only with
  Greengage, and no release from 13 to 17.

## Decisions

### The index modes on cores before 18

- **Was:** the planner functions of the bitmap and index paths return
  NULL below 18, and the executor raises an error in the bitmap's and
  the lookup's code.
- **Will be:**
  - The planner offers the modes on every core. The index path's
    estimate of rows, the index's selectivity times the table's rows,
    is divided on the family as the core divides a distributed table's
    rows, by its segments, and not for a replicated one; it feeds the
    gate `tessera.index_min_rows`. The bitmap's pages come from the
    core's `compute_bitmap_pages`, which counts one segment already.
  - The index mode needs nothing new: it runs the core's `Index Scan`.
  - The index-only mode begins its scan without instrumentation below
    18, and `compat.h` gives `ScanDirectionCombine`, which 16 added.
    The copy of the core's loop is the same on 12. The filter over an
    index-only mode evaluates the clauses the core's index-only scan
    checks, those the index's predicate does not imply, so that it
    asks the index for no column it lacks. The suite checks a partial
    index on PostgreSQL master first, where the mode exists today; a
    fault found there is fixed on its own before the port.
  - The bitmap mode below 18 keeps its own iterator of the bitmap. For
    each page it calls `table_scan_bitmap_next_block`, which collects
    the page's visible tuples, goes on past a page without one, and
    reads the tuples as it reads a page of a sequential scan, every row
    counted, where on 18 the access method's first call has counted
    one. The node counts the exact and the lossy pages itself, and
    ends its iterator on a rescan and at the end. A page the bitmap
    keeps whole is read whole and checked again by the filter above,
    as on 18.
  - A bitmap whose tree holds an index of Greengage's bitmap access
    method stays the core's: the planner offers no bitmap mode for it,
    and the core's `Bitmap Heap Scan` goes under a `TessPack`.
  - The parallel bitmap stays off below 18; the family has no workers.
  - The lookup begins its scan without instrumentation below 18 and
    keeps no count of its index searches there.
- **Alternatives refused:**
  - A shim in `compat.h` that walks the bitmap as 18's access method
    does. It would hold a copy of the executor's loop, iterator and
    page state included, in a header of facts about cores; the loop
    belongs in the node, beside 18's.
  - The bitmap read through `tbm_generic_*`, which would take
    Greengage's stream bitmaps too. Its index is rare, and the core
    reads it well; the node keeps one kind of bitmap.
  - The port under `TESS_MPP`. The code tells a core by what it has:
    PostgreSQL 12's interfaces belong to `TESS_PG_MAJOR`.

### A lookup placed as the core's index nested loop

- **Was:** no lookup on the family.
- **Will be:** for a join that has a lookup, the planner asks the
  core's constructor of a nested loop to place it:
  `create_nestloop_path` over the outer path and the cheapest of the
  core's paths of the inner relation that read values of the outer
  relations, and of no other. A parameterized inner side is one the
  core never moves, so the constructor places the join as the
  core's own index nested loop and puts the core's Motions over the
  outer side. The lookup join takes that outer side, Motions included,
  and the nested loop's distribution. The lookup is offered only where
  the core has such an inner path, the constructor returns a nested
  loop, and the inner path in it is the one it was given, with nothing
  over it; otherwise only the join without a lookup is offered.
- **The call:** as the core calls it for its own loop: the join's
  own type, its whole list of conditions and its clauses of
  redistribution, the join's order none, as the lookup join returns
  its pairs in rounds. The inner path is the core's scan of the table
  by an index, a bitmap or a sequential scan, and the outer path reads
  no value of an outer query, so that the core places no Motion over a
  path of another query's slice. The constructor leaves out of its own
  list the conditions it moves into the inner path; the lookup join
  takes its keys and conditions from the join's whole list, as now.
- **The lookup scan's path** takes a private copy of that
  parameterized path of the core as its template, so that it carries
  the table's locus by a copy of the core's path, not by a write of a
  locus; the copy's parameterization is dropped, and its target, rows,
  costs and order are the lookup's. Targeted dispatch then reads the
  lookup scan as a scan of the table with the table's conditions.
- **The types of joins:** inner, left, semi and anti, as on PostgreSQL.
  Greengage's semi join done as an inner join under a `Unique` adds a
  row's id to a side, and `NOT IN` needs the whole inner side, so
  neither takes a lookup: the planner tests the join's own type, as it
  does today.
- **A partitioned outer side:** where the join's key prunes the outer
  table's partitions, the core's Partition Selector does it, and
  Tessera's join does it only when it builds a table of the whole inner
  side. A lookup builds a table of one outer batch's keys and prunes
  nothing. The planner therefore offers no lookup where the outer
  relation is a table partitioned by the join's key, decided on the
  relation before the placement, whose Motions would hide the
  partitions from the planner's walk; and it counts on its own pruning
  only for a join without a lookup.
- **Memory:** the bound of a key's rows is a quarter of the memory the
  join is priced with: on the family, the memory Greengage's planner
  sizes its own hash join with, as for the join without a lookup. While
  the join runs, the share of the query's memory the resource manager
  gave it is its limit; a lookup's table never spills, and a table past
  the share counts in the node's overrun, as past `hash_mem` on
  PostgreSQL. The suite runs a lookup of a key with many rows under a
  small `statement_mem`.
- **`CUSTOMPATH_GP_CHILD_ROWS_ONLY`:** the join keeps the flag. The
  lookup scan is its inner child, a plan of its own in the join's
  `custom_plans`, and it is the only reader of the inner table, so the
  join still returns only rows its children give, and targeted
  dispatch follows the outer child and the lookup scan. The suite
  checks a join whose key is limited to a list of values on one
  segment, and a left join with the list in `ON` alone, which runs on
  every segment. A constant in place of the list leaves the core no
  clause to place the loop by, and no lookup.
- **Why this check:** it is the core's own rule for reading an index
  where a join runs, decided by the core for every distribution it
  knows. It covers the cases the maintainer named on 2026-12-15, a
  replicated inner table and one distributed by the join key with the
  outer rows moved to it, and one more: an inner join's outer rows sent
  to every segment, each segment looking them up in its own part of
  the index.
- **Alternatives refused:**
  - `cdbpath_motion_for_join` called by Tessera with the inner side
    held in place: the contract's check forbids the call.
  - The core's hash join placement, with a lookup only where it left
    the inner side unmoved. It misses the joins where the core moves a
    small inner side because that is cheaper for a hash join, which a
    lookup would leave in place.
  - `create_hashjoin_path` over the parameterized inner path, which
    also holds the inner side in place: the hash join's constructor
    then costs and parameterizes a hash join over a side it cannot
    take; the nested loop's constructor is the one made for such a
    side.
  - The check the maintainer named first, written by hand: the inner
    table replicated, or distributed by the join key with the outer
    rows distributed alike. It repeats the core's reasoning about loci,
    and can disagree with it, for example on the number of segments of
    a table or on keys of different types; the core's placement cannot.

### The lookup's worth and cost before PostgreSQL 17

- **First a probe.** Before any code of the lookups is kept, a branch
  that is never merged compiles the lookup mode below 18, offers it on
  the family for replicated inner tables alone, where no placement is
  needed, and forces it as the family `lookupcost` forces it. The
  family `indexjoin` then times those lookups against the core's
  nested loop on the demo cluster. Where no lookup is faster than the
  loop, the lookups on the family stop there, and the maintainer
  decides; the rest of the change does not depend on them.
- **Was:** the model counts the btree's descents for a batch's keys as
  PostgreSQL 17 and later make them: keys in the index's order share a
  descent where they lie on the same leaf.
- **Will be:** on a core before 17 the model counts a descent for every
  distinct key of a batch that is not NULL, as such a btree descends,
  and the defaults of the prices of a descent and of a key on such a
  core are fitted by the family `lookupcost` on the cluster, once the
  lookups exist. The counts its fit needs come from the samples' keys,
  which the family knows, as the coordinator gets no count from the
  segments.
  The model's rows fetched for repeated keys of a batch are checked by
  samples with repeated keys; a fault found there holds on every core
  and goes to the roadmap's "Not placed".

### Append-optimized tables

- **Was and will be:** the core's bitmap and index-only scans of such
  a table go under a `TessPack`, under both planners; the change adds
  the tests. A lookup in such a table is not offered.
- **What we do not do:** a reader of the table's own blocks fed by the
  bitmap. A bitmap scan decompresses each block it touches once, in
  the order of the rows, so the reader could save only the work per
  row: the full deform of a row by row, the visibility check, the slot
  and the copy into a batch. It would also need the scan's seek to a
  block, static in Greengage, so a patch of the fork, and filters in
  the reader, which it does not have yet. The measurement below gives
  the room such a reader would have, and records it: an entry of the
  roadmap where the reader has room to win, a closed hypothesis
  otherwise.

### GPORCA's scans by an index

- **Was:** under a node of Tessera, GPORCA's `Index Scan`, `Index Only
  Scan` and `Bitmap Heap Scan` of a heap table go under a `TessPack`.
- **Will be:** each becomes a `TessHeapScan` in its mode, built from
  the finished plan by the builder the PostgreSQL planner's paths use.
  The `Index Scan` stays its child, kept whole but for its filter,
  which a `TessFilter` above evaluates, with the table's physical
  columns as its targets; the node returns the rows in the index's
  order, as the core's scan does. The `Index Only Scan` stays its
  child, its references to the index resolved as the rewrite resolves
  them now; its filter, on a column the index carries but the query may
  not return, goes to a `TessFilter` above, which the node's columns
  then include: the node walks the index itself and evaluates no filter
  of its child. A `Bitmap Heap Scan` gives its bitmap tree as the child,
  and its conditions, those it rechecks among them, go to a `TessFilter`
  above. A bitmap of Greengage's bitmap index, and any scan of an
  append-optimized table, stay the core's under a `TessPack`. A scan
  that is not the input of a node of Tessera stays the core's, as a
  sequential one does.

### GPORCA's index nested loop

- **Was:** the `Nested Loop` is the core's; its inner `Index Scan` runs
  once for each outer row, reading the outer row's values through the
  loop's parameters.
- **Will be:** a `Nested Loop`, inner or left, whose inner side is an
  `Index Scan` of a heap table by a btree index, with an equality of
  the index's first column to a parameter the loop sets from a column
  of the outer side, becomes a `TessHashJoin` in lookup mode, where the
  walk does not read the loop in order:
  - its outer child is the loop's outer side, taken as any batch input
    of the rewrite;
  - its inner child is a `TessHeapScan` in lookup mode of the same
    table and index, the equality's operator and types its scan key,
    its targets every column of the table the join's conditions or
    targets read;
  - the key and the columns are those the join takes on the PostgreSQL
    planner's path, a key the join hashes among them; the equality
    itself stays among the conditions that decide a match where the
    join keeps a hash of the key, as for a key of text, whose hashes
    two values may share;
  - the index's other conditions, read from the scan's original form
    of them over the table's columns, the scan's filter and the loop's
    join conditions decide which pairs match, each parameter of this
    loop replaced by the outer column the loop sets it from; the
    loop's other conditions filter the rows the join returns, a left
    join's rows without a pair among them, as the rewrite of a hash
    join keeps the two apart; any other parameter stays a parameter,
    and a condition the rewrite cannot move keeps the core's loop;
  - the key's rows are bounded as on the PostgreSQL planner's path:
    the rows of the most frequent value of the index's first column,
    from the table's statistics, for a batch of outer rows, within a
    quarter of the memory Greengage's planner sizes a hash join with,
    as on the path; without statistics the loop stays the core's. The
    lookup reads every row of a key before the other conditions run,
    and its table never spills, so the estimate of the scan's rows
    after its conditions is not the bound.
- **Why it is correct:** GPORCA never moves an index nested loop's
  inner side, so the lookup reads on each segment the same part of the
  index the loop reads there, and GPORCA's Motions stay as they are.
- **The order:** GPORCA lets a nested loop give its outer side's order
  to the nodes above, and `TessHashJoin` returns a batch's pairs in
  rounds, a left join's rows without a pair after the others. The
  rewrite therefore takes a loop only where no node above reads it in
  order.
- **What stays the core's:** a loop read in order; a key that is an
  expression of the outer columns, or of a type or a width the join
  does not take; an inner side that is a dynamic
  index scan, a bitmap, an index-only scan, a scan of an
  append-optimized table, or anything over the scan, as a `Result`; a
  key whose rows do not fit or have no statistics.
- **No cost decides,** as for every other node under GPORCA: the rule
  takes the form, and the measurement below checks the rule.

### The dynamic scans by an index and the foreign ones

- **Was:** task 4.5 of the change `greengage-gporca`.
- **Will be:** the dynamic index, index-only, bitmap and foreign scans
  stay the core's under a `TessPack`, as the rewrite places them now;
  the suites test them. The `Append` GPORCA puts over a table with
  foreign partitions becomes a `TessAppend`, built from the finished
  plan as the other nodes are: its branch of the local partitions a
  `TessDynamicScan`, its branch of the foreign ones a `TessPack` over
  the core's dynamic foreign scan. Each branch keeps its own
  `selected_parts` against the choice they share. Other `Append`s, of
  set operations, stay the core's.

### The contract's forecast

The forecast "Index paths" expected the port through `compat.h`. The
bitmap's walk below 18 is a path of its own in the node, beside 18's,
and `compat.h` gets only `ScanDirectionCombine`. The pull request
names the deviation under "Architecture", and an entry of the roadmap
records it, as for the earlier crossings of a core older than 18. The
forecast's last sentence, "a lookup whose rows are elsewhere stays the
core's", becomes "the join without a lookup" at the close. The rewrite
of GPORCA's index scans and nested loops lies inside the forecast
"GPORCA's plans". The placement keeps the rule: Tessera calls the
core's constructor of a nested loop, which places the Motions.

## Measurement plan

- **The base, before any code.** On the demo cluster, three primaries
  on one machine, the other sessions idle by agreement:
  - TPC-H at scale factor 1 with indexes on the foreign keys and the
    dates (`cargo tpch --attach 7400 --schema indexed`), heap tables
    and append-optimized by column: one run without `--gporca`, Tessera
    on against off under the PostgreSQL planner, and one with
    `--gporca on,off`, both under GPORCA; the census of index nodes in
    the plans, and the times in pairs, the mode first alternating.
  - `bench/pg`'s families `index` and `indexjoin` on the cluster,
    Tessera on against off, the answers of both compared. The tool
    gains a way to measure a running cluster of the family, as `cargo
    tpch --attach` does, and the family `index` gains the
    append-optimized cases below.
- **The probe of lookups** (above): `indexjoin`'s samples with the
  lookup forced against the core's nested loop, on replicated inner
  tables.
- **After the port of the modes:** the same runs. Threshold: no query
  of TPC-H runs slower with Tessera than without by more than 5 %
  beyond the spread of its pairs, and no case of the family `index`
  by more than 5 % beyond the spread its report gives. A case past it
  gets a profile, then a rule that leaves its form to the core, or the
  change stops and asks.
- **After the lookups:** `lookupcost` fits the prices of a core before
  17; `indexjoin` on the cluster, Tessera on, where the planner chooses
  between its lookup, its join without one and the core's nested loop,
  against Tessera off, with the threshold above, every plan of a lookup
  shown in its report.
- **After GPORCA's index nested loops:** TPC-H's indexed schema under
  GPORCA, Tessera on against GPORCA alone; the threshold of the change
  `greengage-gporca`: no query slower by more than 5 % beyond the
  spread of its pairs, else a rule that leaves the form to the core.
- **Append-optimized tables:** cases of the family `index`: a grouping
  over a table append-optimized by column and one by row, with a
  condition that keeps one, five and twenty-five rows in a thousand,
  timed with the core's bitmap scan under a `TessPack`, and again with
  the bitmap scans off, where Tessera's own reader reads the whole
  table and a `TessFilter` keeps the rows. Where the whole table in
  batches is faster than the bitmap at a share of rows the core reads
  by a bitmap, a reader fed by a bitmap has room to win, and the
  roadmap gets its entry with these numbers; otherwise
  `docs/hypotheses.md` records it as closed, with them.
- Times, not counts: `pg_pmu` does not count on Greengage yet.

## Risks / Trade-offs

- [No read-ahead, no skip] The core's bitmap scan on PostgreSQL 12 asks
  the kernel to read ahead the pages it will need, and skips the pages
  of an all-visible table when it needs no column; the node does
  neither. → The measurements run with the tables in memory, as every
  measurement of the project, and the family `index` has a count over
  a bitmap; a table read from the disk is a residual risk, named in the
  pull request.
- [A placement the core declines] The nested loop's constructor may
  decline, or the core may have no parameterized inner path: where the
  join's clause is redundant or chooses nothing, where the inner
  relation is estimated at one row, or where the outer rows are in one
  process and the inner table replicated. → The join keeps its plan
  without a lookup; the suite has such a case, and its other tables
  are sized so that the core keeps the path.
- [Rows counted twice or lost] On the family a scan's rows are one
  segment's, and a wrong scale would move the gates and the costs. →
  The suites show each mode chosen where the core's scan was, and the
  costs are compared in the plans.
- [GPORCA's parameters] A parameter of the loop may be read in the
  inner side beyond the index's equality. → Every one of this loop's is
  replaced by its outer column in the join's conditions; a form the
  rewrite cannot move keeps the core's loop.
- [Two changes open on one spec] `greengage-gporca` is still open and
  replaces the requirement that refuses GPORCA and Tessera together.
  This change adds requirements under GPORCA that need that
  replacement. → This change closes after `greengage-gporca`; the
  promises moved from it leave its delta in the same commit.
