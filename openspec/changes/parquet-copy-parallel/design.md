# Design: COPY to Parquet written by parallel workers

## Context

`COPY ... TO ... (FORMAT parquet)` runs in the backend alone. The
module's hook of utility statements plans the copy's query with
`CURSOR_OPT_PARALLEL_OK`, so a plan may scan in parallel, but its rows
come back to the backend through the core's tuple queues. A receiver in
the backend packs the rows into portions by column (8,192 rows or
16 MiB), and the crate `tessera-parquet` converts each portion to Arrow
and encodes it through the `parquet` crate's `ArrowWriter` into memory.
The module writes the bytes into a temporary file beside the target,
syncs it and renames it over the target. The design of the capability
`parquet-copy` explains all of this; this change keeps every piece of
it and adds a way for several processes to share the work.

The profiles of the copy family put 44 to 57 per cent of a copy of
integers in the conversion and the encoders, 21 to 35 per cent in the
scan, and 2 to 6 per cent in the file's writes. Only the writes of the
first bytes and of the footer need one process.

Terms used below:

- A **participant** is a process that runs the part of a plan under a
  `Gather`: each parallel worker, and the backend unless
  `parallel_leader_participation` is off.
- A **fragment** is one group of rows written as a whole small Parquet
  file in memory: the mark `PAR1`, the group's column chunks, its page
  indexes, its own footer, the footer's length and `PAR1` again.
- The **body** of a fragment is its column chunks; its **tail** is what
  follows them: the page indexes, the footer, its length and the mark.
  A tail is the group's description.

## Goals / Non-Goals

**Goals:**

- A large table is copied in about the time of its share of one
  participant: some 2.5 times faster with two workers and the backend,
  by the profile's shares. The measurement decides; see "Measurement
  plan".
- Each process holds what one group and one portion bound, as now; the
  statement as a whole holds that once a participant.
- The same rows, values, faults, count and replacement as the copy by
  the backend alone; the core's settings of parallel query decide the
  number of workers; no new setting.
- Every piece of state that two processes share is checked by a loom
  model and by Kani's proofs, and the rule that ranges never overlap is
  checked again at run time by every copy.

**Non-Goals:**

- A query with `ORDER BY` in parallel; `Gather Merge`; a `Gather` below
  the plan's top. See "What we do not do".
- Threads in a backend: refused on 2026-12-05.

## The whole

```
 backend                                  workers 1 … n
 ───────────────────────────────────────  ─────────────────────────────
 plan; a Gather of the right shape on
 top?  no → the receiver of rows, as now
       yes → the write node under it
 ExecutorStart; the node's id fixed
 temporary file made (mode 0600), PAR1
 written; its path, device and inode
 handed to the node
 first Gather call: the node's shared
 piece filled, next = 4; workers start ─► write node, in each participant:
                                            rows of its share → portions
                                            portion → writer of fragments
                                            a group closed → fragment:
                                              reserve len(body) → base
                                              pwrite body at base (C)
 Gather returns tuples ◄──────────────────    send the tail in pieces
 receiver: tails joined by participant;
 merger: offsets moved, group kept
 … every participant done; the shared
 piece is gone with the Gather
 merger: ranges checked, footer at end
 bits of the old file, fsync, rename
```

The backend writes the first four bytes and the footer; every group's
column chunks lie where a participant reserved them.

## Decisions

### 1. A write node under the core's Gather

**Was:** the plan's rows reach the receiver in the backend.

**Will be:** a custom scan node of the module stands between the top
`Gather` and its input. In each participant it reads its input's rows,
writes fragments, and returns their tails to the `Gather`, which
collects them for the backend's receiver of tails.

The core then gives what a parallel copy needs: the shares of the
table's blocks, the partitions under a `Parallel Append`, the quals of
row security, Tessera's batch scans in the workers, the snapshot, and
the errors and cancels of workers. `pg_pmu` counts the workers, since
they run the executor through its hooks.

Alternatives refused:

- **A parallel context of the module, as the core builds a B-tree in
  parallel** (`nbtsort.c`). The module would scan a heap table itself
  through `table_beginscan_parallel`: a second path of reading beside
  the plan, for plain tables only, without partitions, row security or
  Tessera's scans, with its own choice of workers, and workers that
  `pg_pmu` does not see.
- **Workers that only encode.** The backend scans and hands portions to
  workers. Its scan, 21 to 35 per cent, stays in one process: some two
  times at most.

### 2. When a copy is written in parallel

The rule is the spec's requirement "When a copy is written in
parallel". How the module keeps it:

- **A query with `ORDER BY`** is known before planning: it is planned
  with the session's settings and written by the backend alone, as now.
  A plain `Gather` keeps no order, so this is also what the plan would
  say; the rule is kept plain because an `ORDER BY` whose keys a
  condition makes constant can still leave a `Gather` on top.
- **Otherwise** the query is planned in a nested level of settings,
  which the end of the planning or an error undoes, with Tessera's
  `tessera.batch_gather` off, where Tessera's nodes define it, since
  otherwise Tessera's `TessGather` stands at the top in place of the
  core's `Gather`. The module looks the setting up by name and leaves it
  alone where it is not defined. A table's query is also planned with
  `parallel_tuple_cost` at 0: only a tail a group passes through the
  `Gather`, and at the default cost of moving a row a scan of all rows
  never gets a `Gather`. A query in parentheses keeps the session's
  cost, since lowering it would move every `Gather` and `Gather Merge`
  inside the query too.
- **The plan qualifies** when its top is a `Gather` that is not
  `single_copy` and whose target list is its input's columns, each a
  plain reference to the input's column of the same position. A
  `Gather` computes in the backend what is not safe in a worker, such
  as `pg_backend_pid()`, and such a plan does not qualify.
- **A plan that does not qualify** is thrown away and the query planned
  again with the session's settings, so that a copy written by the
  backend alone keeps `TessGather` and every other choice it has today.
  The planner changes the query it is given, so the first planning
  takes a copy of the query and the second the original. Planning twice
  costs a planning, not a scan.

Alternatives refused: a path of the copy's own in the planner's upper
stage cannot change the shape of the tuple the planner labels with the
query's columns; a write node under `TessGather` would make the node a
batch node.

### 3. The plan's rewrite

The rewrite works on a finished plan, after the planner set its
references. The node's methods are registered by name in the module's
`_PG_init`, so that a worker, which gets the plan as text, finds them.
The new node:

- has `scanrelid` 0 and a `custom_scan_tlist` of one `bytea` column;
  its own target list is one reference to that column (`INDEX_VAR`),
  and the `Gather`'s target list becomes one reference to the node's
  column (`OUTER_VAR`);
- holds the `Gather`'s input in `custom_plans` and starts it into
  `custom_ps`, so that the core's walks of a parallel plan reach the
  scans below;
- takes `extParam` and `allParam` from its input; the `Gather`'s
  `initParam` stays as it is, since no expression moves;
- is `parallel_safe` and `parallel_aware`, so that the core calls its
  callbacks of shared memory (decision 5);
- carries in `custom_private` the columns' names, types and modifiers,
  taken from the `Gather`'s target list before the rewrite, and the
  codec.

**The node's id.** The core keys the shared memory of nodes and their
counts by `plan_node_id`, which the planner gives and does not keep the
last of. After `ExecutorStart`, the backend walks the plan's states,
those of the subplans included, through the core's walker, and gives
the node an id one past the largest; the first call of the `Gather`,
which sends the plan to the workers, comes after. A plan the executor
pruned at its start has no state and may hold that id; it asks for no
shared memory, so the id names one node there.

**The order of the start.** `ExecutorStart` begins the node; then the
backend makes the temporary file and hands its path, device and inode
to the node's state; the first call of the `Gather` fills the shared
piece and starts the workers. A node whose shared piece was never set
up, in the backend or in a worker, raises an internal error before it
writes anything.

The backend checks the columns' types before it makes any file, in the
core's order, from the saved columns: the planned tuple is now one
`bytea`.

### 4. A group in a participant: the writer of fragments

**Was:** one writer for the statement, whose `append` and `finish`
return the next bytes of one file; the `parquet` crate's writer closes
a group by its count of rows inside a call, and the writer closes it by
memory after a portion.

**Will be:** in a copy written in parallel, each participant has a
writer that closes each group as a fragment. It takes the count of rows
on itself: where a portion would carry a group past 1,048,576 rows, it
writes the portion's first rows, closes the fragment, and gives the
rest to the next fragment, so a fragment always holds exactly one
group. A group also closes by memory after a portion, as now. The
writer chooses a column's dictionary once, from the first portion the
participant takes, and keeps the choice for every fragment: choosing
again for each group would cost the hash tables the choice exists to
avoid.

```
 fragment:  PAR1 | column chunks … | page indexes | footer | len | PAR1
            0    4        4 + body_len                          frag_len
                 └── body ────────┘└───────────── tail ─────────────────┘
```

The body goes into the file at the participant's range; the tail goes
to the backend. A participant's last group closes with the rows it has.

### 5. The ranges of the file: a counter in shared memory

The layout of the shared piece and the rule of a reservation are the
spec's requirement "The state the participants share". The piece is
laid out by Rust: a `#[repr(C)]` type whose size and offsets are fixed
by constant assertions, with `next` an `AtomicU64`. C asks Rust for the
piece's size from the path's length, and never reads or writes `next`
itself.

A reservation is a loop of compare-and-swap with checked arithmetic:
read `next`, compute `old + len` with a checked addition and compare it
with the format's largest offset, then swap; another process's swap in
between sends it round again. A refused reservation changes nothing. A
plain `fetch_add` would wrap without a word and publish a `next` past
the limit. The count of groups is not shared: the merger counts the
groups it takes and refuses the one past the last (decision 7), so a
worker may write a group's body that the backend then refuses, and the
statement fails.

What the checks state:

- **loom** runs the reservation of production, the same type built over
  loom's atomics: three participants of lengths 3, 5 and 7 reserve two
  ranges each under a limit that refuses some of them, one of them
  stopping after a reservation, as a worker that fails does. In every
  order loom explores within its bound of preemptions, three as `make
  rust-loom` sets it, given ranges never overlap; a refused reservation
  stores nothing; and once all are done the given ranges cover `[4,
  next)` without a gap. The bound is said in the test: the model is not
  a proof over every order.
- **Kani** proves the reservation's arithmetic for any `old`, `len` and
  limit: a range given ends at or below the limit and never wraps, and
  one refused is exactly one whose end passes the limit; and the move
  of an offset (decision 7): for any 64-bit offset read from a tail, an
  offset outside the body, or a page whose offset plus its compressed
  size passes the body's end, is refused, and one inside lands at
  exactly `offset − 4 + base`, its whole span inside `[base, base +
  len)`.
- **Miri** runs the C entry points over a buffer of bytes laid out as
  the shared piece: the cast from a pointer, the alignment, the
  agreement of the layout with C.

### 6. A participant writes its own body

A worker opens the temporary file by its path, for writing, without
creating or truncating it, without following a link and without
waiting on a pipe, then checks through the descriptor that it is a
regular file of the device and inode in the shared piece; a file found
changed raises `55000`, as the wrapper raises for a file replaced
between participants. It writes the body at its base through
PostgreSQL's functions of files, in C, and closes the file at the end
of its part of the plan. The backend writes through its own descriptor.
No Rust code touches the file. A body is written before its tail is
sent, so every byte a tail names is written once the backend has the
tail.

**The permission bits.** Today the temporary file is created with the
mode `0600` and given the old file's bits at once. A worker opens the
file for writing as the server's user, so a file given bits without its
owner's write could not be opened, where the backend alone writes
through the descriptor it already holds. Such a target is one the server
writes only through the bits of its group or of others, such as a file
of another user of mode `0466`; a target the server may not write at
all, such as its own file of mode `0444`, is refused before, `42501`, as
now. The file keeps `0600` until the backend has written the footer, and
is given its bits before it is made durable and renamed: no other user
reads its rows meanwhile, which is why the bits were set early. The copy
by the backend alone does the same, one path for both; the spec's
requirement "The file replaced as a whole" changes so.

Alternatives refused: **the groups through the tuple queues.** The
worker sends each fragment whole to the backend, and the backend
appends its column chunks with the `parquet` crate's `append_column`.
The backend would hold up to one group a worker while pieces of several
arrive, copy each byte several times, and do every write itself, so it
could not take a share of its own. Chosen against on 2026-12-06.

### 7. The backend: tails, offsets and the footer

**A tail in pieces.** A tail holds the greatest value of each chunk,
kept whole where it cannot be cut, so it may pass the 1 GiB of one
value of PostgreSQL. The node sends a tail in pieces of at most 32 KiB,
each one `bytea`, and the merger in Rust joins them in memory of its
own, so no joined tail is a value of PostgreSQL. A tail past the
footer's 4 GiB raises `54000` at the piece that passes it; pieces that
do not join into `tail_len` bytes in order are an internal error.

```
 offset  size  field
 0       4     participant   ParallelWorkerNumber, −1 in the backend
 4       4     flags         1 = first piece, 2 = last piece
 8       8     base          the body's first byte in the file
 16      8     body_len      the body's length
 24      8     tail_len      the tail's whole length
 32      8     at            this piece's offset in the tail
 40      …     bytes         this piece
```

A participant sends the pieces of a tail in order before it starts the
next, and the `Gather` keeps each worker's order, so the merger joins
pieces by participant, at most one tail a participant at a time.

**The backend's own share.** The `Gather` reads the workers' queues only
between the tuples of the backend's own part. A tail of a wide table
may pass a queue's 64 KiB, and a worker's send then waits for the
backend. So the node in the backend, and only there, returns a tuple
whose `bytea` is `NULL` after each portion it encodes; the receiver
passes it over and goes on. An empty slot would end the backend's part
for good,
since the `Gather` takes it for the end of the local plan. These tuples
count in the executor's count of rows, so the count `COPY` reports
comes from the merger alone.

**The merger.** For a tail, the merger in Rust reads the footer and both
page indexes through the `parquet` crate's reader, told the fragment's
length, `4 + body_len + tail_len`, so that offsets counted from the
fragment's start fall inside the tail. It checks the fragment's schema
against the file's, field by field, and that it holds one group. It
then rebuilds the group's metadata:

- the group's start and each chunk's first data page and dictionary
  page move by `base − 4`, each checked inside the body (decision 5);
- each page's place in the offset index moves the same way;
- a chunk's own `file_offset`, which the format no longer uses, stays
  0, and a Bloom filter, an index page or a chunk in another file,
  which the writer never makes, is refused;
- the places of the page indexes are not kept: they are written anew
  with the footer.

At the end the merger sorts the groups by their base, gives them their
ordinals in that order, and checks that their ranges cover `[4, end)`
without a gap or an overlap, `end` the end of the last range: the
contract's rule, checked on every copy. It counts the groups against
the file's 32,768, `54000` at the group past the last. It writes the
page indexes and the footer through the `parquet` crate's
`ParquetMetaDataWriter` over a `TrackedWrite` that first takes `end`
bytes and drops them, in slices of a fixed buffer, so that the offsets
it writes are those of the file; for a file of 100 GiB that is some
1.6 million calls that copy nothing. It measures the footer against
4 GiB, `54000`. The file's schema and the Arrow schema of its key-value
metadata come from the columns, as the writer makes them, so a copy of
no row still gives a file of the columns and no group; the fragments'
own key-value metadata is dropped. The backend writes the result at
`end`. The count of rows is the sum of the groups' rows.

The shared piece is gone once the `Gather` ends, before the footer is
written; the merger does not need it, since the ranges come with the
tails.

### 8. Errors, cancels and what is left

An error in a worker reaches the backend through the `Gather` with its
SQLSTATE and message, and the statement aborts as it would in the
backend. In a copy written in parallel no process names the row of a
refused value, since no process counts the file's rows; the backend's
own share follows the same rule, so a suite's expected output does not
depend on which process met the value. A cancel stops the workers
through the core. At an abort the core stops the workers before the
resources are released, so the backend removes the temporary file after
every worker ended; each worker's writer is released by the worker's
own resources. The backend publishes only after the executor finished,
when the core has seen every worker end.

### 9. Memory

Each participant holds one group in the crate's writer, one portion,
and one fragment while it writes it. The backend holds, beside its own
share, at most one tail a participant being joined and the merger's
metadata and page indexes of the groups, which grow with the pages
written, as the footer's do now. The statement as a whole holds a group
and a portion once a participant: three times the copy by the backend
alone under the default two workers.

### 10. The boundary of the module and the crate

The roadmap asked, before the next change of the module or its crate,
whether the writer and the reader are one part or two. They share:

- in the crate, the error type and its SQLSTATEs, the catch of panics
  at the C boundary, and the mapping of `datum-arrow`;
- the crate's build: one static library, since a shared library that
  linked two Rust static libraries would hold two copies of Rust's
  standard library and their symbols would clash;
- the module's library and its one preload.

They share no path of code: the reader's modules never call the
writer's, and the writer calls none of the reader's. One part remains,
the crate and the module each holding a reader and a writer side by
side. The one place where they mix is the file of the crate's C entry
points, which holds both: its writer's entry points move into a module
of their own, in a commit of the move alone, before any is added. The
forecast of `parquet-fdw`'s contract is corrected to say so.

### 11. The contracts

The contract of `parquet-copy` gains a rule: **one range for each
group**. No two participants write the same byte of the file, and the
footer names each range written once, so that a group never overwrites
another and no byte a footer names is left unwritten. It comes with its
checks in the commit of the merger, which holds the second half: the
loom model of the counter, the Kani proofs of a reservation and of a
moved offset, and the merger's test of the ranges; the suites' copies in
parallel join the check when they come.

The forecast "A table written by parallel workers" named the hook, a
receiver in each worker and the writer's entry points. The change also
touches the plan, through the write node and its rewrite, and Tessera's
setting `tessera.batch_gather`, which the module turns off by name for
its planning. That is a dependency the forecast did not name, between
the module and Tessera's nodes; the pull request says why, and the
forecast is updated.

## Measurement plan

Release builds, PostgreSQL 19, the family `copy` of `bench/pg`, on an
idle machine agreed with the other sessions, each run under five
minutes, by the tools: `pg_pmu` and the family's timings.

- **Cases:** `narrow` (8 integer columns), `wide` (60), `mixed`
  (strings and integers with `NULL`s) and `urls` (long strings, Snappy),
  each large enough for the core to start four workers, and one just
  above the core's floor of 8 MiB.
- **Counts first:** the cycles of all processes together, the backend
  and its workers, against the copy by the backend alone
  (`max_parallel_workers_per_gather` 0). They show the cost of working
  in parallel. Threshold: at most 1.15 times the cycles of the copy by
  the backend alone.
- **Then times:** the statement's time with two and with four workers,
  against the backend alone. Threshold: at most 0.5 of its time with two
  workers on `narrow` and `wide`, and at most 0.35 with four; the case
  just above the floor no slower than the backend alone. pg_duckdb's
  times beside, for the record.
- **Groups:** the count and the sizes of the groups of each file, to
  see what the participants' last groups cost.

## What we do not do

- **A query with `ORDER BY` in parallel.** Workers that only encode,
  each group numbered and written in order, could keep the order; the
  gain is bounded by the backend's scan. Left until a case asks for it.
- **A `Gather` below the plan's top, or `Gather Merge`.** The write
  node needs every row of the copy under it.
- **A setting of the module's own,** or a floor of size of its own:
  the core's settings already choose the workers by the table's size.
- **`TO STDOUT` in parallel.** The roadmap's entry for `TO STDOUT`
  comes first.

## Risks / Trade-offs

- [A table just above the core's floor goes parallel where the backend
  alone would be as fast] → the measurement includes such a case; the
  core's setup cost and its floor stay in force.
- [Each participant closes its own last group: small groups compress
  worse and add footer] → the measurement counts groups and sizes; a
  floor of rows a participant may come later.
- [An offset moved wrong makes a file some reader refuses] → Kani's
  proofs; the merger's check of the ranges; the merged file read back
  by the crate's reader, by the `parquet` crate's own reader and by the
  wrapper, with its page indexes compared.
- [Groups listed in the footer in another order than their places] →
  the merger sorts them by place, so the file has the shape of one
  written by one process.
- [Workers open the file by its path, in a directory others may write]
  → no link followed, no pipe waited on, never created, checked by its
  device and inode through the descriptor; `55000` otherwise.
- [The backend syncs data that other processes wrote] → `fsync` syncs a
  file, not a descriptor, on Linux and macOS; no test can show it,
  review only.
- [A worker writes a body the merger then refuses, past the last group]
  → the statement fails and the file is removed; the bound is 32,768
  groups of up to 64 MiB, far past a common copy.
- [PostgreSQL 18 and 19 differ in parallel plans of partitioned tables]
  → CI runs the suites on both.

## Decisions of the maintainer

- 2026-12-05: parallel writing left out of `parquet-copy`, with an
  entry in the roadmap; PostgreSQL's processes rather than threads in a
  backend.
- 2026-12-06: each participant writes its own groups into the file and
  only their descriptions travel, rather than the groups through the
  tuple queues; loom and Kani check what participants share.
- 2026-12-06: the proposal approved.

## Files

- `parquet/copy.c`: planning, the rewrite, the receiver of tails, the
  bits given before the rename.
- `parquet/write_node.c` (new): the write node.
- `parquet/tessera_parquet_writer.h`: the new entry points.
- `crates/tessera-parquet/src/c/write.rs` (moved and extended): the
  writer's C entry points.
- `crates/tessera-parquet/src/write.rs` and `src/write/`: the writer of
  fragments, the merger, the shared counter, their tests, the loom
  model and the proofs.
- `crates/tessera-parquet/Cargo.toml`, `Makefile`,
  `.github/workflows/ci.yml`: loom for the crate.
- `.github/entry-points.txt`: the new entry points' classes.
- `test/sql/parquet_copy.sql`, `test/sql/parquet_cancel.sql`, their
  expected files of each core, `test/tessera_parquet_test.c`,
  `bench/pg/copy`, `docs/parquet.md`.
- `openspec/specs/parquet-copy/contract.md`,
  `openspec/specs/parquet-fdw/contract.md`.

## Tests

- Rust: a fragment holds exactly one group, also where a portion
  crosses the count of rows; the dictionary chosen once for a writer's
  fragments; fragments of several writers merged into one file and read
  back by the crate's reader and by the `parquet` crate's reader, every
  page's bounds and places compared; a base past 4 GiB; a schema that
  differs refused; the limits of groups and of the footer; the ranges
  checked.
- loom, Kani and Miri: decision 5.
- SQL: the spec's scenarios of writing in parallel, each telling from
  the suite's test function whether the copy was rewritten, how many
  workers started and how many groups workers and the backend wrote;
  the injection points of a worker's write and of its open of the file;
  the scenario "Groups of rows" with the workers off; the temporary
  file's bits read while a worker writes.
