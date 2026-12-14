# Runtime library

`libtessera_runtime.a` (`runtime/`) holds the helpers a batch node needs
beyond the bridge's contract: building batches from rows, the node's output
and input sides, the unary node helper over both, the named plan-data codec,
the path and plan helpers, and the batch expression compiler. It is a static library, installed next to the bridge in
`pkglibdir` with its headers, one a part (`tessera/runtime_api.h`,
`runtime_builder.h`, `runtime_heap_batch.h`, `runtime_project.h`,
`runtime_qual.h`, `runtime_output.h`, `runtime_input.h`, `runtime_unary.h`,
`runtime_shared_stats.h`, `runtime_spill.h`, `runtime_rows.h`,
`runtime_node.h`, `runtime_loop.h`) and
`tessera/runtime.h`, which includes them all; a node module links it
rather than calling through the bridge, so the bridge stays a small contract
and the helpers can change with the nodes that use them. The headers go
with the bridge into `$(includedir_server)/extension/tessera`, and a
module includes them as `tessera/...` with that directory's parent on its
include path:

```make
MODULE_big = my_node
PG_CPPFLAGS = -I$(shell $(PG_CONFIG) --includedir-server)/extension
SHLIB_LINK += $(shell $(PG_CONFIG) --pkglibdir)/libtessera_runtime.a
```

`make installcheck` checks that this is enough: every installed header
compiles by itself, and TessLimit's files (`nodes/limit.c`,
`nodes/limit_planner.c`), written against the public headers and the
runtime library alone, build into a module of their own from copies
against the installed headers and library (`test/installed`).

## Building a batch from rows

`TessBuilder` collects rows from tuple slots into an owned column-major
Datum batch. A node whose child returns rows, such as the pack node,
creates one builder for the scan:

```c
TessBuilderConfig config = TESS_STRUCT_INITIALIZER(TessBuilderConfig);

config.parent_context = estate->es_query_cxt;
config.tuple_desc = ExecGetResultType(child);
config.ncolumns = ncolumns;
config.capacity = 64;
builder = tess_builder_create(&config);
```

and fills a batch per `ExecProcNode` cycle:

```c
tess_builder_reset(builder);
while (!tess_builder_is_full(builder))
{
    TupleTableSlot *slot = ExecProcNode(child);

    if (TupIsNull(slot))
        break;
    tess_builder_append_slot(builder, slot);
}
batch = tess_builder_finish(builder, InvalidOid);   /* NULL without rows */
```

`append_slot` materializes the leading `ncolumns` attributes of the slot
with `slot_getsomeattrs`, which works for every kind of slot: a virtual slot
is already deformed, a heap or minimal-tuple slot deforms just that prefix.
A builder with zero columns only counts rows, for a parent that needs no
values, as a scan under `count(*)` does.
Pass-by-reference values are copied into the builder's own memory context,
because a slot's values point into the tuple's memory, which the child's
next call may free; so the slot may be cleared or reused right after the
append. A batch of pass-by-value columns is copied without that context.

The finished batch selects all its rows, holds every row initialized (a NULL
row stores 0), exposes only `get_datum_column`, whose result covers the
whole column for any requested mask, and has no release callback: the
builder owns the storage and `reset` reuses it. Kernels therefore read the
builder's columns with `prepared = NULL`. Before `reset`, the node takes the
previous batch off its slot binding; the builder does not check that, the
bridge does when the next batch is published. Finishing again returns the
same batch; `is_full` is true after `capacity` rows or after finishing.

Errors are raised with `ERROR`: a configuration without a context or
descriptor, a column count outside `0..natts`, a capacity below one, an
append after finishing or into a full builder, a slot with fewer
attributes than columns, and a column request out of range or with an
undersized result structure.

## Keeping heap tuples

`TessHeapBatch` is the provider for a child that returns buffer heap tuple
slots, as a sequential scan without projection does. Instead of copying
columns it keeps each row as a tuple header pointing into its page, pins
the page once per batch with `IncrBufferRefCount` until the batch is
released, and deforms a column only when a consumer asks for it through
`get_datum_column`, for the rows the mask names that were not deformed
before; a row from any other slot is copied as a tuple into a per-batch
context. The batch therefore exposes `release`, which drops the pins, and
by-reference values point into the tuples until then:

```c
TessHeapBatchConfig config = TESS_STRUCT_INITIALIZER(TessHeapBatchConfig);

config.parent_context = estate->es_query_cxt;
config.ncolumns = ncolumns;
config.capacity = 64;
heap = tess_heap_batch_create(&config);
...
tess_heap_batch_reset(heap);
while (!tess_heap_batch_is_full(heap))
    tess_heap_batch_append_slot(heap, ExecProcNode(child));   /* not NULL */
batch = tess_heap_batch_finish(heap, InvalidOid);
```

A scan that reads pages itself appends the visible tuples of a page in one
call with `tess_heap_batch_append_page`, by their line pointers, which
pins the page once and fills the rows in a plain loop; single tuples go
by their headers through `tess_heap_batch_append_tuple`, pinning their
page or copying a tuple given without one. Such a scan supplies the
descriptor and the guaranteed prefix in the configuration instead of a
first slot.

Deformation resumes: every row keeps a `TessDeformCursor`
(`tessera/heap_deform.h`), the attributes passed so far and the byte
offset in the tuple data, and `tess_deform_advance` moves it to one target
attribute without materializing the ones in between, through cached
offsets while they hold and by walking past the first variable-length or
NULL attribute. A column before a row's cursor goes through the row's
back cursor, the cursor of its last restart: it continues that one when
it lies before the column, and starts it again from the row's start,
counted as restarted, when it has passed the column too, so that
columns read in ascending order behind the row's cursor walk the tuple
once between them, not once each; an expression that compares two
columns reads the one before in the tuple first. The second cursor is
set at a row's first restart, a bit a row, and not when the row is
appended, which would cost every scan a store a row (2 % to 5 % of
TPC-H Q3, Q6, Q10 and Q12); TPC-H Q1 and Q21 take 7 % to 13 % less
(see [2026-11-02-deform-without-restarts](benchmarks/2026-11-02-deform-without-restarts/README.md)). A by-value column at
a cached offset is read at that offset in a plain loop with the width
fixed per call, for the rows whose tuple has the attribute and no NULL
before it, leaving their cursors alone, since a later column starts from
the cached offsets anyway; such reads are never counted as restarted, and
the other rows go through the cursor.

A walk forward also keeps the columns its consumers read behind the
cursor, so that they start no second walk: see "Columns a walk keeps"
below.

The cursor is the deformation of PostgreSQL's own slots reduced to one
target and made resumable, ported from pg_batch; it relies only on
public inline helpers, so PostgreSQL is not patched. A walk forward to a
column past the cached offsets is the batch's own loop of the same
steps: it reads a value of varying length with a one-byte header, the
form of every short value, without the general step's checks for
padding, an external value and a four-byte header. With that step TPC-H
Q6 takes 4 % less time; the same loop with the general step took 5 % to
17 % more than with it. A tuple shorter than the descriptor yields
the missing value, as a slot does. `tess_heap_batch_stats` gives the
deformed and restarted values and the copied rows for `EXPLAIN`. The
guaranteed prefix (`tts_first_nonguaranteed` of the first slot) and the
descriptor are taken from the slots appended, so a node needs no
descriptor of its own. PostgreSQL 18 has no guaranteed prefix, and
there the batch takes none. A slot of another descriptor is taken when
its tuples deform the same (the same attributes, each of the same type,
length, passing, alignment, dropped and missing-value flags), with the
smaller guaranteed prefix of the two: a `Gather` returns the leader's rows
in its child's slot, of the relation's descriptor, and the workers' in its
own, of one made from the target list. Any other change of descriptor is
an error.

### Columns a walk keeps

**Where the cost is.** A row of a table is a heap tuple: a header, a
bitmap of its NULLs (`t_bits`) and a data area from `t_hoff` on, where
the attributes lie one after another in `attnum` order. The
fixed-width attributes before the first one of varying length have an
offset known from the descriptor (`attcacheoff`); the descriptor's
`firstNonCachedOffsetAttr` counts them. PostgreSQL 18 keeps no such
count and sets those offsets as it deforms tuples, not all ahead of
them, so there the batch counts them itself when it takes the
descriptor, the same way. Past them the offset of an
attribute is the sum of the lengths of the values before it, so, as
PostgreSQL's documentation says of the page layout, there is no way to
get an attribute directly except when there are only fixed-width fields
and no NULLs. Reaching it is a walk: a step an attribute, each reading
the value's header for its length. TPC-H's `lineitem`:

```
 attnum   1        2        3        4     5     6     7 … 10    11
        ┌────────┬────────┬────────┬─────┬─────┬─────┬─────────┬────────┐
        │orderkey│partkey │suppkey │lnum │ qty │price│disc…lst │shipdate│
        │ fixed  │ fixed  │ fixed  │fixed│varln│varln│ varlena │ fixed  │
        └────────┴────────┴────────┴─────┴─────┴─────┴─────────┴────────┘
 offset  0        8        16       24    28    28+L5 …          ?
        └────── attcacheoff known ──────┘└─ the lengths of the values
                                             before it, read one by one ─┘
```

A row's cursor is what a slot keeps in `tts_nvalid` and its saved
offset: the attributes walked and the offset after them. A request for
a column after the cursor continues the walk; one for a column before
it walks from the tuple's start again, a restart, which `EXPLAIN`
counts as `Restarted Datums`. Consumers read a batch column by column,
each for its own rows: a filter reads its column on every row, and an
aggregate above it reads its columns on the rows the filter kept.

**An example.** TPC-H Q1 reads `l_shipdate`, attribute 11, in its
filter and `l_quantity` and `l_extendedprice`, 5 and 6, in its
aggregate. In a batch of 8 rows (64 in the nodes), the filter keeps
rows 0, 2, 3, 5 and 6. Without kept columns:

```
⇢ jump by attcacheoff   · walked over, value dropped   ■ value stored
│ the row's cursor      ↻ a walk from the tuple's start again

the filter reads 11 on every row:
            attnum: 1-4  5  6  7  8  9 10 11
   row 0            ⇢    ·  ·  ·  ·  ·  ·  ■│
   row 1            ⇢    ·  ·  ·  ·  ·  ·  ■│
     …     every row, every cursor at 11

the aggregate reads 5 and 6 on rows 0, 2, 3, 5, 6, behind the cursor:
   row 0     ↻      ⇢    ■  ■              ■│
   row 1            (not read)
   row 2     ↻      ⇢    ■  ■              ■│
     …     five walks again
```

With 5 and 6 kept, the filter's walk stores them as it passes them, and
the aggregate takes them without a walk:

```
            attnum: 1-4  5  6  7  8  9 10 11
   row 0            ⇢    ■  ■  ·  ·  ·  ·  ■│
     …     every row; rows 1, 4, 7 stored for nothing
```

**When keeping pays.** On each row a walk carries over a column, the
two ways cost:

- kept: a store on that row, read later or not;
- not kept: on the rows read later, a walk from the cached offsets to
  the column again.

Three counts per column measure it, over a window of rows:

- **reached**: the rows a walk carried to the column or past it, each
  a store if the column is kept;
- **behind**: the rows read for the column after a walk had carried
  their cursor past it, each a walk again if it is not. With a filter
  on a column to the right, `behind / reached` is the share of the rows
  the filter keeps;
- **distance**: the steps of that walk again, `attnum` less the
  attributes at cached offsets: in `lineitem`, 1 for `l_quantity`, 3
  for `l_discount`, 7 for `l_shipdate`, 8 for `l_commitdate`.

A store costs about half a step of a walk, by measurement: a step reads
a header and adds a length, a store puts a value in an array. So
keeping costs half a step a reached row, not keeping
`behind / reached × distance` steps, and a column is kept when

```text
behind × distance × 2 ≥ reached
```

The share alone does not decide: it says how often a row is walked
again, the distance how far. At the same share of 15 %, Q6's
`l_discount` comes out at 0.15 × 3 = 0.45 steps against 0.5, not kept,
and keeping it measured no gain; Q12's `l_shipdate` at 0.15 × 7 = 1.05,
kept, and Q12 took 11 % less time.

**Counting from the masks.** A batch keeps a mask a column, the rows
read for it, and the counts are taken from the masks, never from a row.
A row's cursor stands past a column when the row was read for a column
to its right, so:

```
masks after the example, row 0 on the left:
   attnum 11:  1 1 1 1 1 1 1 1     the filter
   attnum  5:  1 0 1 1 0 1 1 0     the aggregate
   attnum  6:  1 0 1 1 0 1 1 0     the aggregate

behind, at the request of 5:
   rows asked              1 0 1 1 0 1 1 0
   OR of the masks of 6…   1 1 1 1 1 1 1 1     (11 only, so far)
   AND                     1 0 1 1 0 1 1 0  →  5

reached, when the batch is reset:
   OR of the masks of 5…   1 1 1 1 1 1 1 1  →  8
```

| attnum | behind | reached | distance | behind × distance × 2 | kept |
|---|---|---|---|---|---|
| 5 | 5 | 8 | 1 | 10 | yes |
| 6 | 5 | 8 | 2 | 20 | yes |
| 7 to 10 | 0 | 8 | 3 to 6 | 0 | no |
| 11 | 0 | 8 | 7 | 0 | no |

The filter's own column is read on every row it is reached, but never
behind the cursor, so it is not kept: keeping it would save nothing.
A short row whose walk stopped before a column still counts as reached:
the counts are an estimate, not the path of a row.

**The window.** The counts add up on one batch in four, and when 1024
rows are counted, about 4096 read, each column reached in the window is
kept or not for the next window; then they start again. A kept column
is counted as any other, so a scan whose reads change drops it in the
next window. The first window keeps nothing, so a scan shorter than a
window runs as without kept columns, and a scan that has read one
column past the cached offsets counts nothing.

```
batches:   #0  #4  #8 …  #60 │ #64 #68 … #124 │ #128 …
counted:    ✓   ✓   ✓ …   ✓  │  ✓   ✓  …   ✓  │   ✓
kept:      none              │ decision 1     │ decision 2
```

**The paths.** The flags change only between batches, so a row's
cursor tells which kept values the row holds: every kept column before
it. Every forward step past a kept column stores it, rows with NULLs and
rows shorter than the column included, and builds with assertions check
that a value taken behind the cursor was stored. A request picks its
path once: one that reads a kept column or walks past one takes the
path of kept columns, any other the plain path, whose code is the one
before kept columns.

**TPC-H.** Q1 and Q12 keep the columns their aggregate and their later
clauses read behind the cursor, and their walks from the tuple's start
fall from 5.9 M and 2.8 M to a few thousand, Q1 taking 0.80 of its time
and Q12 0.80 to 0.84. Q6 and Q14, which read such columns on 15 % and
1 % of the rows near the cached offsets, keep none (see
[2026-11-03-deform-past-varlena](benchmarks/2026-11-03-deform-past-varlena/README.md)).

**Ways measured and left.**

- Keeping every column a consumer asked for: Q14 paid for stores of
  values read on 1 % of its rows.
- The share of all reads in place of those behind the cursor: a
  filter's own column was kept, and its request took the path of kept
  columns on every row; Q6 was slower.
- One share for every column, without the distance: a half left Q12's
  columns unkept, an eighth kept Q6's `l_discount` for nothing.
- `reached` counted from the rows' cursors, a row at a time: the
  increments of one counter wait for each other, and the reset took
  3.1 % of Q14's profile.
- The counts on every batch: Q3, Q8 and Q21, which keep nothing, took
  2 % to 7 % longer.
- The test of a kept column in the plain path of every value.

**Known limits.** The half step a store is fitted on Q6 and Q12. A
consumer that reads several columns behind the cursor in ascending
order walks again once for all of them, not once each, so the rule
overstates what not keeping costs and keeps a little more readily than
it would need to.

## Computing columns on demand

`TessProjection` gives a batch computed columns: a wrapper around a child's
batch whose columns come first, with one more column per computed target,
evaluated when a consumer asks for it and for the rows it asks for. It is
how a node with `CUSTOMPATH_SUPPORT_PROJECTION` publishes the expressions
PostgreSQL installs in its target list (see `TESS_LAYOUT_PROJECTED` under
"Building plans"):

```c
TessProjectionConfig config = TESS_STRUCT_INITIALIZER(TessProjectionConfig);

config.parent_context = estate->es_query_cxt;
config.parent = &css->ss.ps;
config.econtext = css->ss.ps.ps_ExprContext;
config.scan_slot = css->ss.ss_ScanTupleSlot;
config.scan_tuple = &scan_tuple_layout;
config.base_columns = child_layout.ncolumns;
config.computed = info.computed;
projection = tess_projection_create(&config);
...
batch = tess_projection_wrap(projection, child_batch);
```

A target the [expression compiler](expr.md) accepts, a column and
registered calls over it with constants and parameters, is computed by
its batch chain over the batch's selected rows the first time a consumer
asks for it, once per batch, and the chain's own result column is handed
out without a copy. The wrapper shares the child's row mask, so a filter or
a limit above that narrows the wrapper before asking narrows what the
chain computes. A released wrapper forgets the child, which stays the
node's to finish through its input; the next `tess_projection_wrap` takes
the next batch, and `tess_projection_reset` forgets one at a rescan. `tess_projection_stats` counts the values
computed for `EXPLAIN`.

Any other target, a text expression, a cast, a `CASE`, a function, is
computed row by row by the executor: `ExecInitExpr` at creation, and per
request the scan tuple slot is filled, for each row asked for and not
computed yet, with only the attributes the expression reads, fetched from
the child for those rows, and `ExecEvalExprSwitchContext` evaluates it in
an expression context of the projection's own, whose per-tuple memory is
the wrapped batch's: a by-reference result is handed out without a copy
and lives until the wrapper is released, when that memory is reset, and a
read-write expanded object is made read-only, as the executor's projection
makes its results. The rows computed are remembered per column, so a
filter above and the projection never compute a row twice, and an
expression that fails, a division by zero at some row, fails only when a
consumer asks for that row, as the core's `Result` would evaluating output
rows only.

## Publishing batches and serving rows

`TessOutput` is the output side of a node: a virtual slot bound to the
bridge. The node creates it in `BeginCustomScan` on its result slot, with
the layout that maps every slot attribute to a batch column (extra batch
columns for resjunk targets are allowed), and passes its `PlanState` so
that the helper can adjust the instrumentation the executor allocates
after `Begin`:

```c
output = tess_output_create(estate->es_query_cxt, &node->ss.ps,
                            node->ss.ps.ps_ResultTupleSlot, &layout);
```

The parent configures the request through `tess_output_binding`; the node
reads it, frozen, with `tess_output_request`. Each `ExecProcNode` of a node
that owns batch storage then goes:

```c
tess_output_release(output);            /* the parent finished the last batch */
tess_builder_reset(builder);
... fill ...
batch = tess_builder_finish(builder, InvalidOid);
if (batch == NULL)
    return NULL;                        /* end of input */
return tess_output_publish(output, batch);
```

`publish` leaves the slot non-empty, so a parent never sees the end of the
input by mistake: in row mode it shows the batch's first selected row, in
batch mode an all-NULL row, since a batch-aware parent reads the batch
through the binding and never looks at the slot's values, which would cost
a lazy provider the whole first row of every batch. A batch with no
selected rows cannot be published, the node skips it. A batch-aware parent
finds the binding through the slot and reads the batch; it marks the batch
consumed when done, and the node's next `release` or `publish` returns the
storage, refusing while the batch is unconsumed. A row-wise parent sees one row per call: the node walks the
selection with `tess_row_mask_next`, shows each row with
`tess_output_select`, and marks the batch consumed itself with
`tess_output_finish` before fetching the next. The output reads the
column of every slot attribute once per batch, for all its selected
rows, at the first row it shows, and then only copies values; a node
with a row mode of its own reads them the same way with
`tess_batch_target_columns`.

In batch mode one `ExecProcNode` call returns the whole batch, which the
executor's instrumentation counts as one row; `publish` therefore adds the
batch's other selected rows to `instrument->tuplecount`, so `EXPLAIN
ANALYZE` reports the rows a batch node produced. In row mode nothing is
adjusted. `tess_output_clear` releases an active batch, finished or not, for
the end and rescan paths; `tess_output_end` also detaches the binding and
must precede destroying the slot.

`tess_runtime_api()` returns the bridge's API, validated once per backend;
the bridge must be loaded first (`LOAD 'tessera'`, which `CREATE EXTENSION
tessera` does in its own backend, or first in the preload list), and the
error without it says so.

`tess_runtime_kernels()` returns the operations of the Rust kernels
(`tessera/kernel_ops.h`) that the `tessera_kernels` module installed in
the bridge, or `NULL` when it is not loaded in this backend. It raises
`ERROR` for a table built against another ABI version or table format,
and is not cached, because the kernels module may be loaded after the
node; a planner hook asks before it offers a path that needs them, and
the executor asks again. A node module thus calls the hashes and the hash
table (`openspec/specs/hash-table/`) without linking Rust.
`tess_status_report(status)`
raises the `ERROR` a failed kernel call stored in its `TessStatus`, with
its SQLSTATE and message, after the call returned; a status that reports
success or holds no five-character SQLSTATE of `[0-9A-Z]` raises `XX000`
`Tessera call failed without a valid status` instead.
`tess_status_check(code, status)` raises it only when the code says the
call failed: the check a node makes after every kernel call.

## Reading batches from a child

`TessInput` is the input side of a node over one batch-producing child.
The node creates it in `BeginCustomScan` after `ExecInitNode` of the child,
whose result slot then carries the binding, and sends its request before
the first fetch:

```c
child = ExecInitNode(outerPlan(cscan), estate, eflags);
input = tess_input_create(estate->es_query_cxt, child);
request.filter_columns = ...;
request.output_mode = TESS_OUTPUT_BATCH;
tess_input_set_request(input, &request);
```

Each cycle fetches a batch, works on it and finishes it; `NULL` ends the
input:

```c
while ((batch = tess_input_next(input)) != NULL)
{
    ... clear rows, read columns ...
    tess_input_finish(input);
}
```

`next` refuses while the previous batch is unfinished, unless a forwarding
parent finished it directly through the bridge. A child that forwards its
own child's batch returns that child's slot; the input finds the binding of
whatever slot it receives and caches it by slot pointer. The batch belongs
to the child, which releases it when it publishes the next one or ends.

Rescan follows the node contract: the node clears its own output, finishes
its input, calls `ExecReScan` on the child, and then `tess_input_rescan`,
which forgets the cached slot and binding.

## Gathering sparse batches

A node pays a fixed cost for each batch it reads besides its cost for
each row: the kernels' calls, the masks, the requests for columns, its
expressions. After a selective filter, or out of a join, batches come
with one or two rows selected, and that fixed cost is most of the
node's time: in TPC-H Q14 the join and the aggregate above a filter
that keeps 1 % of `lineitem` received 76 000 rows in 41 000 batches,
and the aggregate spent 24 ms on them where it spends 4 on the same
rows in 1 200 batches. A node that reads its input as a whole, a hash
join's outer side or an aggregate, asks its input to gather such
batches:

```c
tess_input_set_request(input, &request);
tess_input_set_gather(input, true);
```

The input then copies the selected rows of sparse child batches, the
columns of the request only, into a batch of its own of 64 rows, or of
the request's smaller `max_batch_rows`:

```
child:  [2]    [1]    [3]   [20]  [30]  [25]         [40]   [1]
        first  after  copy  copy  copy  11 copied,   as is  after
        as is  first                    14 copied    after  a full
                                        next         them   one
input:  [2]    [1]    [3 + 20 + 30 + 11 = 64]  [14]  [40]   [1]
```

A number is a batch's selected rows. The rules, at a capacity of 64:

- A scan's first batch goes as it is, so that a node that stops after
  its first batch, under `EXISTS` say, reads no further than before.
- A batch with half the capacity or more selected goes as it is, after
  the rows gathered before it, and is never copied: copies stay bounded
  by the rows of sparse batches.
- A batch whose columns are not stored values (below) goes as it is,
  after the rows gathered before it.
- A sparse batch right after a batch that went as it is goes as it is
  too. A heap scan cuts a page of more than 64 rows into a batch of 64
  and a short one; under a filter that keeps more than half the rows,
  the short one, copied alone, would go out alone before the next full
  batch, the copy for nothing.
- Any other sparse batch has its rows copied, in order, until the
  gathered batch is full. A batch that does not fit gives the rows that
  fit, which leave its mask, and waits, unfinished, with its rest.
- At the child's end the gathered rows go.

A copy reads every requested column of every row, before the node
drops any: it evaluates nothing only because the input copies batches
whose `values_stored` says their columns are stored values
([batch.md](batch.md)). The heap batch, the builder's, TessSort's,
TessAgg's groups and the hash join's copies are; a projection's batch,
which computes its columns on request, is not, and goes as it is. A
value by reference is copied into a context the next gathered batch
resets, its length from the child's result type through the layout; a
numeric column is copied as numerics, and the gathered batch reads its
decimals for a consumer that asks, as the heap batch does, through the
same cache: child batches fix their decimals' scales apart, and their
decimals would not mix in one column. The gathered batch selects all
its rows, has stored values and its child batches' table if they share
one.

While gathering, `tess_input_slot` returns `NULL`, so a node that
forwards its child's slot cannot gather. The choice takes effect at a
scan's first batch and a rescan keeps it, so that a limit, which hands
its bound down before its child's first batch, can turn it off for the
scan: TessHashJoin turns its outer side's gathering off under a bound
and on without one. `tess_input_rescan` drops the gathered rows and
forgets a waiting batch, which the child's rescan clears. A key filter
goes to the child as before; a batch that waits keeps the rows it had.
`tess_input_gathered_rows` counts the rows copied over the input's
life, which nodes show as `Gathered Rows`.

The input reads its child until a gathered batch fills, which after a
selective filter may take thousands of rows. A data error in a row the
core never reaches can then stop the query, and volatile functions run
in another count and order than the core's: both are written in
[limitations.md](limitations.md), as the maintainer decided.

Refused ways:

- A node of its own between child and consumer: a place the planner
  must choose, a cost for every kind of parent, and the machinery of a
  node (EXPLAIN, workers, rescans), for what a function of the input
  does at its consumer's request, adapting to the batches that come.
- Copying any batch: a projection's expressions would run on rows the
  consumer drops, an aggregate's `FILTER` or a join's rows without a
  pair, and raise their errors there.
- Copying a full batch into the gathered rows so as to fill them: it
  gains more on pages of 64 rows and a short one, but copies whole
  batches, wide rows too, and its count of batches hangs on the order of
  full and sparse batches.

## Unary nodes

`TessUnary` joins the output and input sides for the common node with one
batch child that only removes rows from the child's batches: a limit, a
filter. A node that builds a new physical batch, changes the column layout
or has several children uses the output and input helpers directly.

The node initializes its child, keeps it in `custom_ps` and creates the
helper in `BeginCustomScan`:

```c
child = ExecInitNode(linitial(cscan->custom_plans), estate, eflags);
css->custom_ps = list_make1(child);
config.parent_context = estate->es_query_cxt;
config.node = css;
config.child = child;
config.layout = &plan.layout;
config.filter_columns = columns_read_while_processing;
config.process = trim_batch;
config.private_data = state;
unary = tess_unary_create(&config);
```

`create` binds the node's result slot, which is where the parent sends its
request, and wraps the child, which must be a batch node. Nothing is ever
published through the node's own binding: a batch can be on one binding
only, and the child's batches stay on the child's.

The first execution derives the child's request from the parent's, frozen
at that point, and the node's own: the filter and projection columns are
the unions of both, the batch limit is the smaller of the two nonzero
limits, and the child is always asked for batches. The node's layout must
have the child's number of columns, since batches pass through unchanged.
`tess_unary_child_request` returns what was sent.

Each fetch takes the child's next batch, hands it to `process`, which
clears rows from the mask and returns how many remain, counts the removed
rows as filtered in the node's instrumentation, and skips a batch left
without rows. For a batch-aware parent, execution returns the child's slot
with the batch: the parent finds the binding of that slot and finishes the
batch there, and the helper adds the batch's other rows to the node's
instrumentation, since one call returned them all. For an ordinary parent,
the helper serves the batch's rows one per call from the node's own slot:
it adds the batch column of every slot attribute to the child's projection
request, reads those columns once per batch and copies one row at a time,
so a node needs no row-wise code of its own. `tess_unary_stop` ends the
input early, as a limit does once it is satisfied; execution then returns
`NULL`.

A node that needs only the first rows, such as a limit, tells the child
so with `tess_unary_set_tuple_bound`, the helper's form of
`ExecSetTupleBound`: a batch child whose node kind takes bounds (the
optional `set_tuple_bound` callback of its `TessNode`) receives it and
forwards it below, as the pack node does, so a sort under the limit stays a
top-N sort and the pack node pulls no more rows than the bound; any other
child goes to `ExecSetTupleBound` itself. A node with several children or
a child outside the helper, such as an append or a gather, passes the bound
with `tess_set_child_bound(child, bound)`, which chooses the same way.

`tess_input_set_key_filter(input, filter)` hands the input's child a key
filter (`TessKeyFilter`, [node.md](node.md)) through its kind's
`set_key_filter` callback, or takes it back with `NULL`, and returns
whether the child took it; a child of another kind refuses.
`tess_batch_node_of` gives the kind of a batch node's execution state
built by the plan helpers, as both this and the tuple bound find it.

`tess_unary_rescan` performs the node contract's whole rescan order: it
clears the node's output, finishes the input, rescans the child, resets the
input and the helper's counters. `tess_unary_end` detaches the node's
binding; the node ends the child itself.

## Counters over parallel participants

A node's counters (batches, pages, kernel calls) live in its backend, and
`EXPLAIN ANALYZE` reads the leader's node: in a parallel query the
workers' counts would be lost, while PostgreSQL sums its own
instrumentation over the workers. `TessSharedStats` lays out one row of
counters per participant in the node's chunk of the query's shared memory,
the leader's row first, so that the leader can report the totals.

PostgreSQL calls the shared memory callbacks of a custom scan only for a
plan marked parallel-aware, so a node with such counters declares its
partial path parallel-aware, whether or not it shares anything else, and
installs the five callbacks:

```c
/* EstimateDSMCustomScan */
return tess_shared_stats_estimate(NCOUNTERS, pcxt->nworkers);
/* InitializeDSMCustomScan */
state->stats = tess_shared_stats_setup(state->stats, estate->es_query_cxt,
                                       coordinate, NCOUNTERS, pcxt->nworkers,
                                       pcxt->seg);
/* ReInitializeDSMCustomScan */
tess_shared_stats_reset(state->stats);
/* InitializeWorkerCustomScan */
state->stats = tess_shared_stats_attach(estate->es_query_cxt, coordinate,
                                        ParallelWorkerNumber + 1);
/* ShutdownCustomScan */
tess_shared_stats_store(state->stats, values);
```

`tess_shared_stats_setup` is `tess_shared_stats_init` that ends the
handle of an earlier call first: a `Gather` that a limit above shut down
sets the plan up anew when rescanned, calling the callback again.

A node whose only shared memory is its counters writes none of these by
hand: `TESS_NODE_STATS_CALLBACKS(prefix, State, NCOUNTERS, counters)`
(`tessera/runtime_node.h`) defines the five as static functions over the
state's `stats` field and a function that fills this participant's
counters, and `TESS_NODE_STATS_METHODS(prefix)` names them in the
node's `CustomExecMethods`. `TessFilter`, `TessSort` and `TessAgg` use
them.

A node with other shared state, such as a parallel scan descriptor, puts
the rows after it in the same chunk and adds the estimate to its size.
It writes its callbacks itself and calls the same functions for the
counters' part.

Every participant stores its counters into its row when its node shuts
down, which the executor does after the last row of a plan, in the leader
and in every worker. The leader sums the rows into a backend-local array
when the segment is detached: the `Gather` above waits for every worker to
finish before it destroys the segment, and when a limit above the `Gather`
stops it early, the leader detaches its ends of the tuple queues first,
which ends the workers' plans normally, so the totals are complete either
way. When the leader's node ends while the rows are still mapped, as the
children of a `Gather` end before it destroys the segment, `end` sums them
then and cancels the callback. `EXPLAIN` prints
`tess_shared_stats_totals_or(state->stats, own)`: the totals once
collected, and the node's own counters otherwise, in a serial plan. A rescan of the `Gather` reinitializes the
chunk and zeroes every row.

## The parts every node repeats

`tessera/runtime_node.h` holds what the nodes would otherwise copy:

- `tess_node_require_forward(eflags, name)`, in `BeginCustomScan`: an
  error for a backward scan or mark/restore, for which the planner puts
  `Material` above a batch subtree;
- `tess_rescan_child(parent, child, input)`, in `ReScanCustomScan`: the
  node's changed parameters passed to the child, which the core passes to
  outer and inner plans only, the child rescanned, and its batch input, if
  any, started anew;
- `tess_node_projection(css, scan_slot, scan_tuple, base_columns,
  computed)`: the projection of the computed columns the planner asks the
  node for (see [Computing columns on demand](#computing-columns-on-demand));
- `tess_explain_kb(label, bytes, es)`: memory in `EXPLAIN`, in kB rounded
  up, as the core's nodes show it;
- the shared memory callbacks of the counters, above.

`tessera/runtime_loop.h` holds the turn of a loop that can run long,
`tess_loop_turn(name)`: a check for a cancel, then the injection point
`tessera-loop` given the loop's name, through which a test marks a
cancel pending in the loop's first turn (see `docs/node.md`).

The injection point `tessera-batch` stands at both sides of the
boundary of a batch: in `tess_input_next`, once the parent is done with
the last one and before the child gives the next, and in
`tess_output_publish`, once a node has made its next batch and before
its parent, of Tessera or of the core, takes it; and in the hash join's
rows to a parent of the core, which it serves without publishing, at
each round. Its argument names the place: `pull`, `publish` or `rows`.
A test raises an error at a pass it counts while the nodes below hold
their memory and files, in a node's output too after its input is
done, as a sort's; the suite `batch_errors` raises one at each pass of
a plan in turn.

A node whose rescan leaves its children to the executor, which rescans a
child when its changed parameters say so, keeps that rescan its own, as
`TessHashJoin` and `TessGather` do.

## Keeping rows

A node that must hold every row of its input before it returns one, such
as a sort, keeps them in `TessRows` (`tessera/runtime_rows.h`): records of the
kernels' table format
([hash-table](../openspec/specs/hash-table/design.md)) in chunks of
its memory, each with the row's keys in their slots and a payload of
the kept columns, a
word of their NULL bits per 64 of them and then a word each, up to the
1664 columns of a tuple. A by-value column's word is
its Datum; a by-reference value is copied into value chunks, an expanded
object flattened, and its word is the chunk's number plus one and the
byte, never an address, so a chunk reads the same from a temporary file.
Records never move and are named by their 32-bit references:

```c
rows = tess_rows_create(&config);   /* keys, kept columns and their types */
tess_rows_append(rows, keys, columns, &mask, refs);   /* refs[row] per row */
tess_rows_gather(rows, column, refs, &mask, values, isnull);
tess_rows_gather_columns(rows, refs, &mask, values_by_column, isnull_by_column);
```

`tess_rows_gather` reads any rows in any order, a batch at a time, and
gives a by-reference value as the address of its copy, valid as long as
the rows; `tess_rows_gather_columns` reads every column of them in one
call of the kernels, each record located once. The index holds only the layout: nothing is linked or hashed.
`tess_rows_reset` forgets every record for a rescan. `TessHashJoin` keeps
its rows in the same format with code of its own, which also shares them
between processes and partitions.

Every node that keeps, spills or sends a by-reference value copies it
the same way: `tess_value_size` counts the bytes of its copy and
`tess_value_copy` writes them. An expanded object, such as the array
`array_append` returns, is a pointer to a structure in its owner's
memory, freed with the batch and never seen by another process; the copy
flattens it into plain bytes. A writer that hands a batch's columns to
the kernels, which copy values by their bytes, first calls
`tess_value_flatten_column`, which flattens the column's expanded
values into a context of the writer's; `tess_spill_columns_append`
refuses an expanded value it is given. The grouping's dictionary of
keys copies its values the same way.

A chunk of columns goes to disk through one writer and comes back
through one reader (`TessColumnsWriter`, `TessColumnsReader`,
`runtime/spill_columns.c`). The writer appends a batch's rows to its
chunk and copies their values into the chunk's own chunk of values,
growing them for a row that does not fit an empty chunk; when an append
leaves rows, the node writes the chunk out as its pair of blocks, the
values first, under one number, or as its rows alone when it has no
values, and goes on, or sends the chunk elsewhere and starts it anew
(`tess_columns_writer_reset`). The reader reads a pair, checks it once
(the pair's kinds and number, `tess_spill_columns_pair`; the chunk's
words, rows and references, and where each value ends by its type, in
one pass, `tess_spill_columns_check`), and gives windows of its rows as
Datums (`tess_spill_columns_window`); it shows a chunk a writer of the
query filled in memory the same way, unchecked
(`tess_columns_reader_show`). The grouping and the join write their rows
by partition with loops of their own, which cost less than the writer's
appends by partition, and read them back through the reader; the sort
writes and reads its runs through both, and the gather of parallel
workers writes its messages with the writer and shows them through the
reader.

A node that reads its spilled blocks back checks each one against what
it wrote before it uses it: `tess_spill_expect_kind` and
`tess_spill_expect_number` check a block's kind and a block of values'
number. `tess_spill_value_read` and `tess_spill_value_at` give
the value a reference names only when it lies whole inside a chunk of
values that was read, by the length its type gives
(`tess_spill_value_of`, `tess_spill_value_fits`); a reader of chunks of
columns checks every value of a chunk once, when it loads it, so that a
sort's merge, which reads a value at every comparison, reads it
unchecked. A call of the hash table over
chunks of records read back is checked with `tess_spill_table_check`,
which reports the table's refusal of a chunk as damaged data, not as a
wrong argument. Each failure is damaged data, SQLSTATE `XX001`.

## Named plan data

A `CustomPath` and a `CustomScan` carry a node's private data in
`custom_private`, a `List` that PostgreSQL copies with `copyObject` for
cached plans and serializes with `nodeToString` for parallel workers. The
codec in `tessera/plan.h` stores that data as named, typed fields behind a
record kind and version, so that a node reads back exactly what it wrote
and never silently ignores a field. A path's or plan's private data is
written once, when the path or plan is created:

```c
List *
make_limit_data(Node *offset, Node *count)
{
    TessPlanWriter *writer = tess_plan_writer_create("my.limit", 1);

    tess_plan_write_node(writer, "offset", offset);
    tess_plan_write_node(writer, "count", count);
    tess_plan_write_int(writer, "scan_direction", 1);
    return tess_plan_writer_finish(writer);
}
```

and read back with the same kind and version, in any order:

```c
TessPlanReader *reader = tess_plan_reader_create(scan->custom_private,
                                                 "my.limit", 1);

direction = tess_plan_read_int(reader, "scan_direction");
offset = tess_plan_read_node(reader, "offset");
count = tess_plan_read_node(reader, "count");
tess_plan_reader_finish(reader);
```

Fields hold an `int`, a string, a node (copied, `NULL` allowed), a `List`
of nodes, an `IntList`, or a `Bitmapset` stored as the list of its members.
Values are copied when written; a reader returns borrowed pointers into the
record, except a bitmap, which is rebuilt.

The writer refuses an empty name, a duplicate name, a `NULL` string, a list
of the wrong kind and any write after `finish`. The reader refuses data
without the header, another kind, another version, a malformed or duplicate
field, a missing field, a field of another type and a field read twice;
`finish` raises an error naming the first field that was never read.
Increment the record version when required fields or their meaning change,
so that a plan cached by an older module revision is rejected instead of
misread. `tess_plan_data_kind` returns a record's kind, or `NULL` without an
error for a list that is not a record, which lets a node tell its own paths
from other custom paths.

## Building paths

A node module owns its planner hooks, path selection and costs. The
helpers in `tessera/planner.h` only build the `CustomPath` the same way for
every batch node, so that other nodes recognize a batch path. Start from
the core path whose planner properties the node keeps, with the cost
already adjusted by the node:

```c
TessPathConfig config = TESS_STRUCT_INITIALIZER(TessPathConfig);
Path template = *seqscan_path;

template.total_cost *= 0.9;
config.template_path = &template;
config.methods = &my_path_methods;
config.node = &my_node;
config.children = list_make1(seqscan_path);
config.expressions = list_make1(limit_count);
config.flags = CUSTOMPATH_SUPPORT_PROJECTION;
add_path(rel, (Path *) tess_path_create(&config));
```

`tess_path_create` copies rows, costs, path keys and parallel properties
from the template, and refuses a parameterized one, since a batch path is
never the inner side of a nested loop. A partial path is built the same
way from the core's partial path, whose number of workers and rows per
participant come along; a node that installs no shared memory callbacks
clears `parallel_aware` afterwards, and the helpers below over a partial
core path give a partial batch path. `node` is the registered kind of
node that owns the path; the helper stores its name, `expressions` and
`node_data` through the plan-data codec. `tess_path_node` returns that node
for a path built here and `NULL` for any other path, including a custom
path of another provider, which is how a node tells a batch child from a
row-producing one. `tess_path_get_info` reads the stored expressions and
data back in `PlanCustomPath`, and `tess_path_matches` recognizes a node's
own paths by their methods. Never `copyObject` a path: PostgreSQL does not
copy path nodes, and neither does this library.

A batch parent may stand above any core path: `tess_batch_input_path`
returns a batch path over the path it is given, the path itself when it is
one, or the path the `batch_input` callback of its node kind names in its
place, the heap scan node's path (through the `scan_rows` callback registered
under `TESS_HEAP_SCAN_NODE_NAME`) when the path is a sequential scan of a
plain heap table without clauses, the append node's path (through the
`wrap_append` callback registered under `TESS_APPEND_NODE_NAME`) in place
of an `Append` path whose children it can read as batches, and otherwise
the pack node's path over it, through the `wrap_rows` callback registered
under `TESS_PACK_NODE_NAME`.
A parent that evaluates the relation's clauses itself, as the filter node
does, asks `tess_batch_scan_path` for the native scan first. Both return
`NULL` for a parameterized path, for a relation with a pseudoconstant clause
(the planner gates every scan of it with a `Result` the parent could not
read through), or when no node kind takes it, and the parent then adds no
path:

```c
Path *child = tess_batch_input_path(root, copy_of_seqscan);

if (child == NULL)
    return;
config.children = list_make1(child);
```

A parent that adds its path to the same relation as the child copies the
child first (`*copy = *seqscan`): `add_path` frees a core path that the new
path dominates, and the wrapped child must outlive it.

A foreign table is read in batches by a source of the source registry,
not by a node kind: the scan planner offers each registered source,
through `TessSource.scan_rows`, the wrapper's foreign path and the
relation's clauses, and adds the path the first source returns, alone
or under `TessFilter`, to the relation's paths ([source.md](source.md)).
`tess_batch_scan_path` and `tess_batch_input_path` ask no source: a
batch parent reads the source's path when the planner chose it, and
packs the wrapper's rows otherwise.

A set operation's output columns are `Var`s of no relation (`varno` 0),
which the core's `Append` and aggregate above it replace by references to
their first child's targets, and a custom scan's target lists cannot
carry: setrefs offsets them as a relation's, and `EXPLAIN` cannot name
them. `tess_plan_create` replaces each of them in every list of the plan
by the expression of the target of the same number of the first plan down
from the first child (through the first child of each) whose targets are
not the set operation's columns, which is what `EXPLAIN` of the core's
`Append` shows; the nodes above a set operation, a sort and a limit, read
columns by position. A node that matches its expressions to its child's
targets in `PlanCustomPath` first calls `tess_plan_setop_columns` on them
with the child's plan, as `TessAgg` and `TessSort` do.

The pack node sees through a subquery scan: a `SubqueryScanPath` without
clauses, whose targets are columns of the subquery and whose subquery is
planned as a batch path, gets a pack that forwards the batches of the plan
under the scan instead of packing its rows (see `TessPack` in
[nodes.md](nodes.md)), so that a subquery with `LIMIT`, which the planner
cannot pull up, does not break a batch chain into rows.

## Building plans

`PlanCustomPath` turns the path into a `CustomScan` the same way for every
batch node:

```c
static Plan *
plan_custom_path(PlannerInfo *root, RelOptInfo *rel, CustomPath *best_path,
                 List *tlist, List *clauses, List *custom_plans)
{
    TessPathInfo path = TESS_STRUCT_INITIALIZER(TessPathInfo);
    TessPlanConfig config = TESS_STRUCT_INITIALIZER(TessPlanConfig);
    Plan *child = linitial(custom_plans);

    tess_path_get_info(best_path, &path);
    config.methods = &my_scan_methods;
    config.layout_policy = TESS_LAYOUT_DENSE;
    config.scan_targetlist = child->targetlist;
    config.expressions = path.expressions;
    return tess_plan_create(best_path, tlist, custom_plans, &config);
}
```

`tess_plan_create` sets the methods, the path's flags, `scanrelid`, and
copies of the target list, `qual`, `expressions` (as `custom_exprs`) and
`scan_targetlist` (as `custom_scan_tlist`), and records the owning node,
which children are batch nodes, the output layout and `node_data` through
the plan-data codec. PostgreSQL copies costs and relids from the path
afterwards.

`tess_plan_build` takes the registered node, the `CustomScan`'s flags,
the target list, the children's plans and the same configuration, for a
planner that has no path for the node, such as a rewrite of a plan that
another planner finished. It reads which children are batch nodes from
their plans: `tess_plan_node` gives the node of a plan built here and
`NULL` for any other. It takes the expressions as given. Costs, rows,
width, relids and parameters are the caller's to set on the plan it
returns. `tess_plan_build_child` is its `tess_plan_child`, with no path.

`tess_plan_create` builds the same plan from the path's node and flags,
with two differences. A child is a batch node when its path is one:
the core plans some paths as their child's plan, a `Unique` that
removes nothing or a Motion it skips, so a plan built here can stand
where the path said rows, and the node reads it as rows. And a set
operation's columns, which the core's planner names by position until
setrefs runs, are resolved to the first child's targets.

The output layout has four policies. `TESS_LAYOUT_DENSE` publishes one
column per entry of the final target list; it is derived again whenever the
plan is read, because a node with `CUSTOMPATH_SUPPORT_PROJECTION` gets its
target list replaced after `PlanCustomPath` returns, which then receives an
empty list. `TESS_LAYOUT_EXPLICIT` copies the layout the node supplies.
`TESS_LAYOUT_PRESERVE_CHILD` keeps the layout of the batch child at
`layout_child`, for a pass-through node whose target list is the child's;
a row-producing child there is an error. `TESS_LAYOUT_PROJECTED` is for a
node with `CUSTOMPATH_SUPPORT_PROJECTION` whose batches have more columns
than its targets: the node supplies the layout of its scan tuple, one
target per `scan_targetlist` entry, or per attribute of the relation with
`scan_tuple_is_relation` (then the plan has no `custom_scan_tlist`); the
final targets are derived whenever the plan is read, a target that is a
scan tuple entry (equal to it before setrefs, an `INDEX_VAR` after; a
column of the relation in the relation mode) maps to that entry's column,
and every other target is a computed column after the scan tuple's, listed
in `TessPlanInfo.computed` for the node to evaluate (see "Computing
columns on demand" below). `tess_plan_child` describes one
child the same way for a node's own planning: its path, plan, the
registered node or `NULL` for ordinary rows, and the batch child's layout.

A node without a scan relation (`scanrelid` 0) describes its scan tuple in
`scan_targetlist`, usually its child's target list; the executor evaluates
the final target list against that tuple. `NULL` takes the preserved
child's target list, or otherwise the plan's own, for a node whose scan
tuple is its output. Qualifiers and expressions
are never inferred: set them to exactly what the executor evaluates. A
wrapper around a complete child path passes no clauses, since the child
already enforces them.

`BeginCustomScan` reads the plan once:

```c
TessPlanInfo plan = TESS_STRUCT_INITIALIZER(TessPlanInfo);

tess_plan_get_info(cscan, &plan);
input = tess_input_create(estate->es_query_cxt, child);
output = tess_output_create(estate->es_query_cxt, &css->ss.ps, slot,
                            &plan.layout);
```

`child_names` holds the registered name of each batch child and `NULL` for
a child that produces ordinary rows. `tess_plan_get_layout` returns the
layout alone, for a parent reading a child's plan. Both allocate the names
and the layout's map for the caller.

Register the scan methods with `RegisterCustomScanMethods` in `_PG_init`: a
parallel worker reads the plan back from its text form and finds the methods
by name. The [planner test](../test/tessera_planner_test.c) is a complete
forwarding node built this way, with a `set_rel_pathlist` hook that calls
the previous hook, checks `tessera.enable` and wraps a sequential scan.

## Clauses over batches

`TessQual` applies a node's clauses to its batches, as TessFilter and
TessHashJoin do, in the planner's order, each over the rows the ones
before it kept. `tess_qual_create` takes the clauses in two lists, each in
that order: the ones `tess_expr_supports_filter` accepted, compiled for
whole batches with the [expression compiler](expr.md); and the others,
compiled with `ExecInitQual` and evaluated row by row. The configuration's
`order`, an integer list, interleaves them: 1 takes the next batch clause,
0 the next row-wise one. Clauses of one kind next to each other form a
stage, and the row-wise ones of a stage share one `ExprState`. Keeping the
order matters for errors and for security: a guard such as `b IS DISTINCT
FROM 0` that the compiler does not take still runs before the batch
division `10 / b > 1` it protects, and a policy's clause before the
user's. Each clause's `Var` is an attribute of the
node's scan tuple, and the configuration's `scan_tuple` layout gives the
batch column of each attribute. For the row-wise clauses the helper
shows each row in the configured virtual scan slot, with the attributes
the clauses read taken from the batch's columns; the other attributes
stay NULL and nothing is allocated per row. `tess_qual_columns` is the
set of batch columns the clauses read, for the request to the producer;
`tess_qual_apply(qual, batch, econtext, rows)` narrows the batch's
selection and returns the rows kept, the caller having reset the
expression context; `tess_qual_stats` counts the rows the batch stages and the row-wise ones removed.
`tess_qual_set_row_prefilter` adds a step that runs once per batch right
before the first row-wise clause and may only remove rows (TessFilter
checks a parent's key filter there), and `tess_qual_has_row_clauses`
says whether there is a row-wise clause for it to precede; without one,
TessFilter checks the filter itself before it calls `tess_qual_apply`.

## Batch expressions

`tessera/expr.h` compiles a PostgreSQL expression over one batch column
into a chain of calls of the functions the registry implements, and
evaluates it over a batch's selected rows as a value column or as a filter
that narrows the row mask in place. The [expression guide](expr.md)
describes the language, what the planner checks and what a node does per
batch.
