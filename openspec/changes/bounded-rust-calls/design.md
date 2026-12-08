# Design

## Context

PostgreSQL ends a query on a cancel, a `statement_timeout` or a
termination only at a **check**, `CHECK_FOR_INTERRUPTS()`. A signal
handler sets the flag `InterruptPending`. The next check calls
`ProcessInterrupts`, which raises the error. It returns without one
while interrupts are held off or a critical section runs; the flag then
stays set. Tessera's C code checks at each call of one of its nodes,
between its calls into the Rust libraries, and at the turns of its long
loops through the nodes' turn, `tess_loop_turn` of `nodes/internal.h`:
a check, then the loop's name given to the injection point
`tessera-loop`. Through that point the suite `interrupt_loops` marks a
cancel pending in a loop's first turn and counts the turns. A call into
Rust cannot check: Rust must not call PostgreSQL, and the error of a
check leaves by `longjmp`, which must not cross Rust's frames. So a
cancel waits for the longest stretch of work between two checks.

What the core does, at each of the three pinned revisions: its sort in
memory checks in the scans of its partitioning
(`ST_CHECK_FOR_INTERRUPTS` in `sort_template.h`), though not in its
swaps, so a stretch between two checks can still grow with a bad
order of items. When a hash join
grows its buckets (`ExecHashIncreaseNumBuckets` in `nodeHash.c`), it
zeroes the new bucket array in one `memset`, then checks after each
chunk of tuples it links again. It zeroes the bucket array of a new
table in one go.

`docs/node.md` records what a check is worth: a grouping of 20 million
groups spilled to disk ran 0.66 s past a cancel without a check a
chunk, and 15 ms with one.

### The threshold

A region of work between two checks is **long** when one run of it can
take more than **40 million cycles**, about 10 ms on the measuring
machine, at the **reference size**: the input that fills a `work_mem` of
1 GB with the default `hash_mem_multiplier` of 2, a sort of 25 million
items or a table of 2 GB. That is past the precedent of `docs/node.md`.
The threshold decides only A9 below, whose work is a bit for each
record, measured at the reference size; A8 and A10 are bounded by counts
they can never pass. A region with real work for each record or item is
cut whatever its time, since its time grows with the settings. A piece
of a call in pieces is bounded much lower, by 3 million cycles, under a
millisecond.

### The map

A reading, on 2026-11-28, of every C entry point of the Rust libraries
and of every loop of `nodes/`, `runtime/`, `parquet/` and
`crates/tessera-parquet` gives the map below. Each region is **cut**,
into a call in pieces or a loop with a turn, or **accepted** for one
reason of a closed list. The waits of P1 to P6 and A9 are counts of
the first item of the measurement plan, made before any change: the
cycles of one call at the reference size, the least of ten calls, and
their time at the 4 GHz of the threshold. The contract keeps the map
whole as the code changes.

**Calls into Rust that become calls in pieces.**

- **P1. `tess_sort`** (`sort::sort_items` in `tessera-kernels`): the
  standard library's `sort_unstable` over every item in memory, then a
  pass that writes the references. It is called through
  `tess_rows_sort` of `runtime/rows.c` for a sort in memory
  (`nodes/sort.c`) and for each run an external sort spills
  (`nodes/sort_external.c`), and directly through the kernels' table
  for the last sort of a top-N heap (`nodes/sort.c`). Bound: the rows
  that fit `work_mem`, about 25 million at the reference. Wait: 1.3,
  1.6 and 2.8 billion cycles, 0.3 to 0.7 s, for 25 million items of 1,
  2 and 4 words in random order. Wider items wait longer: 7.9 billion
  cycles, 2 s, for 16 million items of 17 words with few distinct
  keys.
- **P2. `tess_sort_items`** (`order::items`): an item for every record,
  just before P1, with the same bound. It walks the table through
  `TableMut::scan` of `relhash`, which crosses chunks and skips empty
  ones inside one call, so the crate gains a scan that stops at the end
  of a chunk. Wait: 0.20, 0.20 and 0.43 billion cycles, 50 to 110 ms,
  for the items of 1, 2 and 4 words of 25 million records.
- **P3. `tess_table_clear_key`** (`clear_key` of `relhash`): 0 written
  into one key of every record, when a sort gives up its abbreviated
  keys (`runtime/rows.c`, for `nodes/sort.c`). Wait: 114 million
  cycles, 28 ms, over a table of 2 GB.
- **P4. `tess_table_regrow`** (`regrow` of `relhash`): the new index
  zeroed, then every record of every chunk linked again by its keys
  (`nodes/agg_group.c`, `nodes/agg_keydict.c`).
  Bound: every group in memory, up to `hash_mem`. The core checks after
  each chunk here; Tessera does not. Wait: 5.8 billion cycles, 1.5 s,
  over a table of 2 GB.
- **P5. `tess_table_bloom`** (`bloom::fill`): a join's filter zeroed
  and the hash of every record added (`nodes/hashjoin.c`). Wait: 0.97
  billion cycles, 0.24 s, over a table of 2 GB.
- **P6. `tess_table_try_build_bloom`** (`bloom::try_build`): the
  participant that claims a shared join's filter adds the hash of every
  record of the shared table and publishes it (`nodes/hashjoin.c`).
  Bound: the shared table, up to `hash_mem` times the participants.
  Wait: 1.37 billion cycles, 0.34 s, over a table of 2 GB.

**Loops in C that gain a turn.**

- **L1. A top-N heap made anew** (`nodes/sort_topn.c`): the copy of
  every record's reference, then the compaction.
- **L2. The ties of a sort** (`nodes/sort.c`): the pass that marks
  where each group of equal abbreviated keys starts, the scan for a
  group's end, and the gathering of one group's values, 64 rows at a
  time, and the copy back of its references; one group can hold every
  row.
- **L3. A spill's set** (`runtime/spill.c`): its open, which reads the
  lists of every partition's blocks, a page of 256 entries at a time,
  and its finish, a turn at every step, whose steps give up to three
  whole lists of partitions to write. A list grows with its partition's
  blocks, so the finish writes each in portions of 4,096 entries, 64 kB,
  the spill's write buffer, a turn between, which also bounds the
  retries of a short write. Portions of a page, 256 entries, were
  refused: each is a write of the system, and a grouping whose lists
  run some 4,000 pages past their first took 1.4 % more instructions
  and 1.5 % more time; at 64 kB the same grouping takes 0.1 % more
  instructions, the same cycles, and its time stays within 1 %.
- **L4. A shared join's partitions and chunks**
  (`nodes/hashjoin_shared.c`): the walk of up to 1024 partitions, each
  an open of its set, and the flush of every partition's tail of outer
  rows to disk, a turn every partition, as the serial join's does; the
  numbering of every participant's record chunks when the shared table
  is sized, a turn every chunk, since the limit of chunks is checked
  only after it and a participant's chunks of a spill can be small; the
  directory of a shared table's value chunks, made and attached, and the
  handing on of a partition's value chunks, a turn every chunk, since
  value chunks are numbered apart from the record chunks and are not
  bounded by the most chunks of a table; the free of the lists of a
  shared table's chunks, and of a participant's own value chunks when
  the table splits (`shared_switch`), a turn every block; and a round's
  chunks attached and released, and every round released, a turn every
  chunk, since the rounds together hold more than one table's chunks.
  Each step of a free leaves its list or its directory whole: a list's
  head moves before its block is freed, and a directory's entry is
  cleared as its block is freed, which the release of a round does not
  do today. An error ends the query, whose dynamic shared memory goes
  with it.
- **L5. The files of a Parquet table** (`parquet/`): every loop over
  its files or its row groups. The check of a table's options as they
  are given, and the split of its option of files into its patterns
  (`options.c`). The check and the copy of every
  file's path at planning, at a scan's start and in ANALYZE
  (`files.c`). The copy of the patterns and of the paths into the plan,
  and their reading back for the scan and for a verbose EXPLAIN
  (`fdw.c`). A
  scan's start, the sizing, the building and the attaching of a
  parallel scan's lists of files and row groups, and the skip of files
  without row groups or whose row groups other workers took
  (`scan.c`). In ANALYZE, the count of rows over every row group, the
  loop over row groups without a sampled row, whose `continue` passes
  its check today, and, within one row group, the bits of its rows and
  the marks of its sampled positions, up to the size of the sample, a
  turn every 1024 positions (`analyze.c`). The sort of the paths at
  planning goes through `qsort_interruptible`, inside the `PG_TRY` that
  frees the `glob` in its `PG_FINALLY` (A5). A turn is a file or a row
  group; the work of one turn is a few words, or the opening of one
  file (A2). And in ANALYZE the making of the sampled positions: the
  draws, the removal of the doubles and the complement, which grow with
  the size of the sample, up to 3 million at the largest statistics
  target, a turn every 1024 positions; and their sort, the longest
  part, through the core's `qsort_interruptible`, as the core's own
  ANALYZE sorts its sample (A5).
- **L6. A join's spill** (`nodes/hashjoin_spill.c`): the value chunks
  a partition forgets, the loaded values cleared at the end of a
  partition, of a piece or of a level, and of each group of values a
  split reads back, and the chunks and value slots
  a level frees, a turn every chunk; the value chunks are numbered by
  the whole spill, not bounded by the most chunks of a table. Each slot
  is cleared as its block is freed, which the free of a level does not
  do today, so a step leaves no slot naming a freed block; an error
  ends the query, whose dynamic shared memory goes with it.
- **L7. The set of an `IN` or `ANY` condition** (`runtime/expr.c`): the
  copy of every element of a constant array into the set's keys, and the
  removal of their repeats with the narrow keys, a turn every 1024
  elements, those a `continue` skips too; their sort through the core's
  `qsort_interruptible` (A5). The array has no small limit on this path,
  so both grow with it. And the values of a Parquet scan's `IN` or `ANY`
  clause (`compute_values` of `parquet/node.c`), copied from the array,
  sorted with their NULLs through `qsort_interruptible` and cleared of
  their repeats, once at the scan's start and at each rescan, a turn
  every 1024 values; the test of each file over them is A11.
- **L8. The runs of an external sort** (`nodes/sort_external.c`,
  `nodes/sort.c`): the free of every run, a drop and a few frees each,
  and the count of their rows, a turn every run; and the steps of their
  merge, a turn every step, since a pass keeps some runs whole between
  its merges and only a merge checks. The runs number the input over
  `work_mem`, which no constant caps; the copy of their pointers for a
  pass is one `memcpy` (A5).
- **L9. A plan's statistics and an index's candidates.** The walk of
  the join's planner over the common values of its inner key
  (`nodes/join_planner.c`), a turn every value: statistics restored by
  hand need not keep to the target ANALYZE keeps. The same planner's
  law of the batches of a scan's page is bounded by the page, since a
  heap page holds at most `MaxHeapTuplesPerPage` rows whatever the
  statistics say. And the candidates of an index-only scan
  (`nodes/heapscan.c`), a turn every candidate, as the core's
  `IndexOnlyNext` checks every one: a lossy index's recheck refuses
  some, which the batch's 64 rows do not bound.

**Accepted for their reason**, whatever their wait:

- **A1. Zeroing or filling memory a node allocated for a table, in one
  go, as the core zeroes its buckets.** The buckets of a new index,
  `tess_table_create` (up to a quarter of `hash_mem`), also the one an
  index join makes for each outer batch; the new index of a regrowth
  and the words of a join's filter, each one piece of P4 and P5; the
  words of a shared filter, `tess_bloom_shared_init`, which the one
  participant the build barrier elects calls while the others wait; the
  marks of a RIGHT or FULL join, made and cleared at a rescan
  (`nodes/hashjoin_pairs.c`, `nodes/hashjoin_begin.c`).
- **A2. One unit of a file, sized by the file's writer.** The parse of
  one Parquet file's footer and the mapping of its columns over its row
  groups (`tess_parquet_open`, `tess_parquet_column`), and the sums over
  its row groups (`tess_parquet_file_info`,
  `tess_parquet_column_info`); the check of one
  dictionary page (`crates/tessera-parquet/src/c.rs`) and the index of
  one source's dictionary (`nodes/agg_keydict.c`); the selection of one
  row group and its mask (`crates/tessera-parquet/src/reader.rs`,
  `parquet/scan.c`); the decoding of the pages of one row group's
  column chunk inside one `tess_parquet_read`, or inside the ask of a
  group that reads a window (`tess_parquet_group_values`,
  `tess_parquet_group_text_size`, `tess_parquet_group_bytes`), in
  Tessera's code and in the `parquet` crate's; the copy of one file's
  counts of rows of its row groups into a parallel scan's list and
  back (`parquet/scan.c`),
  a word a row group, far less than the parse of the footer that names
  them. A file written by `COPY`, whose writer is Tessera's
  (`tess_parquet_writer_append`, `tess_parquet_writer_finish`,
  `tess_parquet_writer_free`): the close of a row group, at most two in
  one call, each of at most 1,048,576 rows or about 64 MiB of the
  writer's memory, and the footer. A row group can hold a hundred
  megabytes, so a smaller unit is a change of its own, an entry of the
  roadmap.
- **A3. One bucket's chain, for one row or one record.** A probe, a
  link, a find or insert, and the link of each record in P4 walk the
  chain of one bucket. At the index's load a chain holds less than one
  record on average. A long one needs hashes that collide, the same
  exposure as the core's `ExecScanHashBucket`. Cutting it would put a
  place inside a chain in the state of every lookup, in the hottest
  loops of `relhash`. Tessera checks once a batch of 64 rows and the
  core once a row (`nodeHashjoin.c`), so a stretch here holds up to 64
  such walks. It stays, by the maintainer's decision.
- **A4. One value.** A comparison or a LIKE over one value of up to a
  gigabyte, and the work on one string: its length in characters
  (`tess_text_lengths`), and its substring, its left and right parts
  and its trimming (`tess_text_pieces`), called from `kernels/text.c`;
  and the split of a Parquet table's option of files at its commas,
  which walks that one value once and copies each of its paths
  (`parquet/options.c`).
  At each of the pinned revisions the core's comparison, its LIKE under
  a deterministic collation, its length, its substring and its trimming
  check nothing; its LIKE under a collation that is not deterministic
  checks, but Tessera's text kernels take deterministic collations
  only.
  The batch functions of regular expressions rest here too, with a
  reason of their own: the core's engine of regular expressions checks
  while it compiles and while it walks, and a call of the crate
  `pg-regex` has no place to stop and resume. So each call works within
  a budget of the crate's steps, the setting
  `tessera.regexp_call_budget`, and the step of `kernels/regexp.c`
  checks before each call of the crate over a word of 64 rows, a write
  among them, before each row it gives to the core's function, before
  it unpacks each compressed or external value, and before it makes
  each row's result. Between two checks it does one of these at most:
  (a) one call of `pg-regex` over a word within the setting's budget
  and one unit of work, its copies counted among its steps, with the
  zeroing of the write's buffer before it; a unit is at most the larger
  of the 268 435 455 steps of the longest string the core takes and
  the replacement's longest literal piece; (b) one row of the core's
  function, a string a whole budget does not finish alone among them,
  with the unpacking of its own value, which the core's function does
  itself after the row's one turn; or the unpacking of one compressed
  or external value the crate then computes, a gigabyte at most; both
  of which PostgreSQL does with no check without Tessera, so their
  times are recorded, not held to a threshold; or (c) the making of one
  row's result, a text value or the array of `regexp_match`, a
  gigabyte at most. Counted on an Apple M5 Pro at 4.31 GHz, at the
  default of 125 506 thousand steps: (a) the budget took at most 2.15
  billion cycles, 0.50 s, on the costliest steps counted, and the
  largest unit counted past it, a walk of the longest string the core
  takes, 0.54 billion, 0.12 s, so a call stays within about 0.63 s;
  the zeroing of a gigabyte took 18 million, 4 ms; (b) a row of the
  core's `regexp_replace` over 268 435 454 bytes with a start past the
  end took 0.74 billion cycles, 0.17 s, and the unpacking of a gigabyte
  compressed by pglz 0.41 billion, 0.10 s; (c) `regexp_match` with 16
  nested groups over just below 64 MiB, Tessera on, 1.36 billion,
  0.32 s, its call of the crate included. The compiling of a pattern, a
  value of up to 4 000 bytes within the crate's limits, holds a query
  up to a tenth of a second. These are long regions, past the threshold
  of 40 million cycles, which A4 covers, and each stays within the gate
  of about a second. The maintainer accepted them.
- **A5. Calls of PostgreSQL or of the C library.** The core's
  `qsort_interruptible`, which checks in its scans but not in its
  swaps, as the core's own ANALYZE uses it. File input and
  output, the reset of a memory context, `deconstruct_array` of an
  `IN` or `ANY` set's constant, `glob` over a Parquet table's paths,
  the growth of a `simplehash` table, which is
  the core's code and grows as the core's own grouping does, and the
  core's sort of ties, which checks. And two loops that keep the core's
  plain check where the core has it: the copy of the core's
  `IndexOnlyNext` for PostgreSQL 18 and 19 (`nodes/heapscan.c`), and the
  wait of a gathering on its latch (`nodes/gather.c`), whose first wait
  no test can be sure to reach.
- **A6. Debug builds only.** `Chunks::check_all`, the check of a key
  set's order, `sort_check_bytes_refs`, the second reading of a
  Parquet window's bytes (`tess_parquet_bytes`,
  `tess_parquet_group_bytes`), and the check of a
  grouping table's bytes in a build with assertions
  (`nodes/agg_group.c`).
- **A7. Test entry points.** Those of `tessera-parquet-testing`, which
  write a whole file and which only a test module calls.
- **A11. The array of an `IN` or `ANY` clause of a Parquet scan, in one
  call into Rust a file** (`tess_parquet_test`): a constant, a
  parameter or a subquery's value, so up to the size of one PostgreSQL
  value. Once for each file a scan opens, one linear pass over its
  values: their copy; the check that the values not NULL come in
  ascending order with no repeat, which the entry point now asks of
  every caller in its header and its documentation, refusing others
  with an invalid argument, and which the scan's C gives (L7); and their
  conversion to the stored unit, which keeps that order (a floor of a
  division by a positive scale, plus a shift), so the sort of today
  becomes that check and no sort is left. The core
  walks every element of such an array in one go, for each row, with
  no check (`ExecEvalScalarArrayOp` in `execExprInterp.c`).
- **A12. The parts of the plan or of an expression**, whose count the
  statement fixes: the requests and the filters an Append sends to each
  of its children (`nodes/append.c`), some of them under a lightweight
  lock, which holds interrupts off, so that a turn there would not help;
  the arguments of a `COALESCE`, a `GREATEST` or a `LEAST`
  (`runtime/expr.c`); and the lists that the loaded libraries register
  in the bridge (`bridge/registry.c`, `bridge/source.c`); among others,
  the walks of the planners and of the nodes over a plan's clauses,
  targets, keys, paths and children, and over the bindings of its
  slots, which the review of every loop lists. The core walks the
  children of its Append and the arguments of its expressions in the
  same way, with no check.
- **A13. The retries of an atomic update of a shared word**
  (`tess_table_spill_add_bytes` and the other updates of a shared
  spill's words in `relspill`, the counters of a shared build,
  `tess_build_report`, `tess_build_take_chunk` and
  `tess_build_add_duplicates`, and the link of a record at the head of
  a shared table's bucket in `tess_table_link`): a compare and exchange
  that fails because another participant changed the word, and tries
  again. The
  loop is lock-free: each retry follows another participant's update,
  which succeeded, and the participants are at most
  `max_parallel_workers` and the leader. The core's own atomics and
  lightweight locks retry in the same way, with no check.

**Accepted for their size:**

- **A8. A few words for each record chunk of a table**, over at most
  32,768 chunks, the most the format allows: in `relhash`, the empty
  chunks a scan skips inside one call (`tess_table_scan`), and in loops
  of C the directory
  of a shared table's record chunks and the handing on of a partition's
  record chunks (`nodes/hashjoin_shared.c`); the list of a grouping
  partition's chunks (`nodes/agg_spill.c`); among others, the free of
  each chunk of an index join's table (`nodes/hashjoin.c`), the marks'
  words of each chunk (`nodes/hashjoin_pairs.c`) and the chunks of a
  table in memory (`nodes/table_chunks.c`), which the review of every
  loop lists. The format's limit bounds them: even with a miss of the
  caches at every chunk, a few hundred cycles each, 32,768 chunks stay
  under 10 million cycles, a quarter of the threshold, so they need no
  measurement. Value chunks
  are not bounded so, and take turns (L4, L6). The check of every
  chunk's header before a pass over all of them
  (`Access::check_chunks`, in release builds too) is not here: it
  becomes the first pieces of P3 to P6.
- **A9. One mark bit for each record of a table**
  (`tess_table_next_unmarked`): one call can skip the marks of every
  record, a word for 64 records and a read for each chunk; its caller
  checks at every call. Over a table of 2 GB whose every record is
  marked, a call waits 4.3 million cycles, 6.3 at the most of ten,
  1 to 1.6 ms: under a sixth of the threshold.
- **A10. A few words for each partition of a level of a spill**, at
  most 65,536 partitions (`MAX_PARTITIONS` of `relhash`): the eviction
  and the start of a shared spill's words (`tess_table_spill_evict`,
  `tess_table_spill_init`); the finish of a spill's set
  (`tess_spill_set_finish`), which checks every list at each step; the
  check of every partition's chunk when a partitioned table gains rows
  or splits (`tess_table_append_partitioned_columns`,
  `tess_table_find_or_insert_partitioned`, `tess_table_split`,
  `tess_spill_columns_append_partitioned`); and the steps of the
  machines of a spill, which clear, weigh, choose and walk the
  partitions (`tess_group_step`, `tess_rows_step`, `tess_join_step`,
  `tess_shared_build_step`); and in loops of C, among others, the start,
  the sums and the bookkeeping of the partitions' words of a grouping's
  and a join's spill (`nodes/agg_spill.c`, `nodes/hashjoin_spill.c`,
  `nodes/hashjoin_shared.c`) and the lists a spill's set writes last
  (`runtime/spill.c`), which the review of every loop lists. The
  limit bounds them: the words of the partitions lie next to each other,
  a few to a line of the caches, so even with a miss of the caches at
  every line, 65,536 partitions stay under 10 million cycles, a quarter
  of the threshold, and they need no measurement.

The threshold settled A9 by its count: had it been long, it would
have become a cut region, a call in pieces with a fixed count of
chunks a piece.

## Goals / Non-Goals

**Goals:**

- After a cancel becomes pending, and once PostgreSQL can process it,
  a query in P1 to P6 or L1 to L9 ends within one piece or one turn.
- One protocol for every call in pieces, one driver in Rust and one
  loop in C, so that their correctness is shown once.
- Proofs rather than tests where a proof can reach, and a named check
  for each part a proof cannot reach.
- A list of every entry point with its class, kept against the built
  libraries in CI, and a review of every class, so that the map does
  not go stale.
- No result, plan or setting changes; the loops of `relhash` over a
  chunk's records keep their machine code.

**Non-Goals:**

- The regions accepted for their reason, A1 to A7 and A11 to A13.
- A bound in time. A piece is bounded by a count of its unit, which a
  proof can reach; the time of the longest piece is measured.
- Interrupts other than PostgreSQL's, and platforms other than Linux
  and macOS.

## Decisions

The maintainer's decisions, 2026-11-28:

- No runs and no merge for the sort. A mechanism stops long work,
  PostgreSQL's flag can be read inside it, and the work is cut into
  fixed pieces after which a check can come.
- Correctness is shown by proofs, in Kani where it can be, rather than
  by tests that run the whole system.
- The plan goes to the maintainer once Fable's and Codex's reviews have
  no remark.
- The kernels' ABI versions stay at 0, as `docs/bridge.md` says of a
  development ABI: no one outside builds against Tessera yet (see "The
  entry points of the headers").
- The walk of one bucket's chain stays whole (A3): its exposure is the
  core's for each row, and cutting it would touch the hottest loops of
  `relhash`; no entry of the roadmap follows it.

The maintainer approved the proposal on 2026-11-29.

### A call in pieces

Was: each of P1 to P6 does all its work in one call.

Will be: each is a **call in pieces**. Its work is a sequence of
**pieces**, each bounded by a fixed count of its unit. Between two
pieces the call keeps its place in a **state**: words the caller
allocates, zeroes before the first call and passes back unchanged. A
call does pieces until its work is done, or until it finds PostgreSQL's
flag of a pending interrupt set after a piece. Then it returns, and the
caller checks for interrupts and calls again. A call with no interrupt
pending does all its work at once, as today, and a pending interrupt is
seen within one piece. The spec of `bounded-calls` holds the protocol
and its table of outcomes.

Refused:

- **Runs and a merge.** The maintainer's decision; a merge is a second
  pass over every item and needs memory for its output.
- **A call a chunk from C, with no state and no flag in Rust**, as
  `tess_table_link_grouped` is called a chunk at a time by the loops of
  a spill, each with its turn. A regrowth could be a new index from
  `tess_table_create` and then that call for every chunk. It was
  weighed and refused for three reasons. The order of a pass's phases
  and its coverage of every chunk would live in C, where no proof
  reaches: the check of every chunk before any change, the zeroing
  before the links, the claim of a shared filter before its build and
  its publication after the last chunk. A pass composed in C would not
  keep the promise of `relhash` that a wrong last chunk changes
  nothing. And the filters would need new calls anyway, a claim, a
  chunk and a publication, so the API grows either way. With the state
  and the flag, the phases are a machine in Rust that a proof reaches,
  and one protocol serves the passes and the sort.
- **A most count of pieces a call.** It bounds nothing the flag does
  not, and adds calls.
- **A thread** that does the work while the backend waits and checks:
  the work reads and writes PostgreSQL's memory, and a backend is not
  made for threads that outlive a call.
- **A coroutine in Rust**, `async` code polled by each call: its
  future lives across calls, of a type C cannot size, in memory only
  Rust's allocator gives, and its state is harder to bound in a proof
  than an explicit one.

### The flag of a pending interrupt

Was: no call into Rust knows of a pending interrupt.

Will be: a call in pieces takes `const volatile sig_atomic_t *pending`,
the address of `InterruptPending`, or a null pointer. After each piece
that leaves work to do, it reads the flag once, through the raw
pointer, by a volatile read. Rust never makes a reference to the flag,
never writes it, and never keeps its address past the call. If the
flag is not zero, the call returns with `done` false. A null pointer
runs the work to its end in one call. On Linux and macOS,
`CHECK_FOR_INTERRUPTS()` is itself a test of that flag
(`INTERRUPTS_PENDING_CONDITION` in `miscadmin.h`), so the call sees
what a check would see. There `sig_atomic_t` is a 32-bit `int`, whose
size and alignment static assertions of the header check.

The volatile read is a deliberate reliance on the platform. The flag's
writer is a signal handler of the same thread, which C's `volatile
sig_atomic_t` is made for, and which PostgreSQL's own checks rely on in
the same way; the read cannot be removed or merged by the compiler. An
atomic load, which Rust's model blesses for a flag shared with a
handler, was refused: the handler writes the flag by a plain store of
C, for which Rust's model gives no rule, so an atomic load would rest
on the platform no less, and would make a reference to the flag.

The flag can stay set with no error while interrupts are held off or a
critical section runs, and a cancel held off sets it again; an
interrupt that raises no error, such as a barrier of the processes or a
request to log the memory contexts, sets it and the check clears it. A
call reads the flag only after a piece, so each call whose state passes
its checks, with work left and room in its count, does at least one
piece, and a flag that never clears ends the work after a call a piece.

Refused: a callback that checks, which would call PostgreSQL from Rust
and let its error leave through Rust's frames; reading
`QueryCancelPending` and the other flags, which the check itself does
not test.

### One driver, one loop

Will be:

- **The driver**, in `tessera-core`, which forbids unsafe code. It takes
  a step function, which does one piece and says whether the work is
  done, a test of the flag, the state's count of pieces and the most of
  them. Before each step it checks, by checked arithmetic, that the
  count is below the most, and fails if not; then it runs the step and
  raises the count; while the work is not done, it tests the flag and
  returns if it is set, or goes on to the next step. An error of a step
  ends the call at once.
- **The machines.** Each of P1 to P6 is a step function over its input
  and its state: the sort's in `tessera-kernels`, the passes' in
  `relhash`. `relhash` depends on no crate of Tessera (its contract's
  rule "Free of Tessera"). So it gives a resumable form of each pass,
  one piece a call over a cursor, and keeps the pass in one call as
  that form run to its end in a loop of its own, with no flag. The
  driver serves Tessera's entry points; a user of the crate outside
  Tessera drives the resumable forms as it likes.
- **The entry points**, in `tessera-capi`. Each checks its state's
  count of words, reads the words into its machine, runs the driver
  with the flag read through the pointer, and writes the state back.
- **The loop**, in C. A macro runs a call in pieces to its end: the turn
  with the call's loop name, then the call, again while the call returns
  `done` false, and last a check: `tess_loop_pieces(loop, done, call)`,
  where `call` makes the call and reports its status. The turn comes
  before every call, the first too, so a test reaches a call in pieces
  through its turn even when the call ends its work at once. The last
  check sees a cancel that came during the last piece, before the work
  that follows. The turn and the macro move to a header of the runtime,
  `include/tessera/runtime_loop.h`, which the nodes, `runtime/spill.c`
  and the Parquet module include. That move is a commit of its own. L1
  to L9 take the turn at each of their turns, every 64 rows or every
  unit their item of the map names. So do the loops that checked before
  with a plain `CHECK_FOR_INTERRUPTS()`, under names of their own, so
  that a test reaches each: a join's rounds, its build over the chunks
  read back, the blocks of a partition read back, the steps of its
  machine and the outer rows read back; a grouping's output, its
  machine and the blocks and chunks it merges and splits; a sort's
  input, the runs it writes and merges and its groups of ties; a shared
  join's sending of its partitions and the files of a round; a worker's
  batches sent to the gathering; and the windows of a Parquet scan, of
  its pass over the clauses and of ANALYZE. A plain check stays at the
  start of a node's call, which the executor makes, and in the two
  loops of A5 that keep the core's. One loop, the split of a grouping
  partition's chunks in memory, has a turn and no case: the machine of
  a grouping writes those chunks to disk at the end of the input
  whenever the partition has records there, and only such a partition
  splits, so the loop takes no turn today. A call that returns a status
  other than `TESS_OK` ends the macro at once, through the caller's
  report of the status, whatever `done` holds.

### A state, its length and its words

Each call in pieces takes `uint64 *state` and `Size state_words`. A
count of words other than the header's constant fails the call with
`TESS_ERROR_INVALID_ARGUMENT` before any word is read. The caller
promises that the pointer leads to that many aligned words that
overlap neither the input nor an output.

The words themselves come back from C: a caller can pass a state that
another call wrote, or words that no call wrote. Each state holds a
version, the size of the input it was started on, its phase, its place
and a count of the pieces it did, and a call checks them all before its
first piece. A place outside the input, a phase of another machine, or a
count of pieces past the most the machine's input can need, fails the
call. The driver compares the count with the most before every piece,
so a state that passed the first check but would run on, one already at
the most with work left among them, fails with
`TESS_ERROR_INVALID_ARGUMENT` before the piece past the most: in the
call that reaches the most, or in the next one, before any piece, when
the flag stopped that call. So
whatever the words, a call reads and writes nothing outside its input,
its outputs and its state, and ends after a bounded number of pieces.
Its result may then be wrong, as `relhash` already allows for a damaged
table.

### The sort in pieces

Was: `sort_unstable` over every item, in one call.

Will be: a machine over the items, an **introsort** with an explicit
stack. An item is `w` words, from 1 to 17, compared as unsigned numbers
from the first word. The low 32 bits of its last word are its record's
reference, so the items that Tessera's callers give are distinct; the
sort does not count on it, and equal items end next to each other in
any order. The state holds:

- **The first look**, in pieces of a fixed count of item words: whether
  the items are already in order, or in strictly reverse order, which
  it then reverses in pieces. It stops at the first pair out of both
  orders, so over items in random order it reads a few of them. The
  standard library's sort finds these two orders in one linear pass,
  and without the look a sorted input would cost `n log n`.
- **The stack** of ranges still to sort, each with the depth of
  partitions that made it. A partition pushes its larger part and goes
  on with the smaller, so the stack never holds more than 64 ranges,
  whatever the count of items.
- **The partition** of the range at hand, and its place. The pivot is
  the median of three items, moved to the range's first slot. Items
  equal to the pivot may go to either side: equal whole items sort
  correctly, but a range of them partitions as badly as it can and
  reaches the fallback. Tessera's items differ in their references, so
  only a caller of its own items meets it. The partition is a
  branchless one by blocks of items, as a block
  quicksort does it, so that its loop does not pay for mispredicted
  branches. A piece moves it on by at most a fixed count of item words.
- **A short range**, of at most a short count of items, a few thousand,
  is sorted by `sort_unstable` in one piece. The standard library
  promises `O(n log n)` for it, so that piece is bounded. A sort of no
  more items runs as one piece of today's code.
- **The fallback.** A range reached after more partitions than twice
  the logarithm of the count of items is sorted by a heapsort in
  pieces. A piece does at most a fixed count of sifting steps, a
  comparison and a swap each, and keeps its place inside a sift. So the
  sort is `O(n log n)` for any order of items, as an introsort is.
- **Last, the references**, written a fixed count of items a piece.

The constants of the pieces count words, not items: a piece of a
partition or of the first look moves `B` words, a short range holds at
most `floor(S / w)` items, a heapsort piece does `floor(H / w)` steps
and a piece of references writes `floor(R / w)` items. So a piece over
items of 17 words is no longer than one over items of 1 word. The state
takes about 1 KiB for the stack and a few words more.

**The most pieces of a sort.** The header gives, for `n` items of `w`
words, a count of pieces that no sort of `n` items passes; a state whose
count of pieces passes it fails its check, so that a state of any words
ends. A piece ends at the end of a range, and a piece of a partition
moves at most `B` words. At most `n` ranges are ever made. The
partitions of one depth move each item once, and there are at most
`L = 2 * ceil(log2 n)`, with `ceil(log2 n)` taken as 0 for `n` of 0
or 1: a range is partitioned at depths 0 to `L`,
`L + 1` of them, and goes to the fallback past them. Each constant is
at least `w` words, which the parameters of the harnesses keep too, so
every capacity of a piece below is at least 1. The count is
the sum of:

- the partitions: `(L + 1) * (ceil(n * w / B) + n)`;
- the short ranges and the ranges of the fallback: `n`;
- the heapsorts, `floor(H / w)` steps a piece:
  `ceil(2 * n * ceil(log2 n) / floor(H / w)) + n`;
- the first look, with its reversal: `2 * ceil(n * w / B) + 2`;
- the references, `floor(R / w)` items a piece:
  `ceil(n / floor(R / w))`.

The count is at least 1, so that 0 items and 1 item end in one piece.
It is made with checked arithmetic, and a count that would not fit 64
bits fails the first call, which no size of a sort in memory reaches.
The check of a state, the driver and the proofs use this one count. It
is loose on purpose: its only work is to end a state that no call
wrote.

Refused:

- **A heapsort alone**: the simplest proofs, but it reads memory out of
  order and is slower than a quicksort over items larger than the
  caches. It stays as the fallback, where its order does not matter.
- **A port of the standard library's sort**, ipnsort at the pinned
  Rust: a large body of code to keep in step and to prove.
- **The core's sort in C** (`sort_template.h` with
  `ST_CHECK_FOR_INTERRUPTS`), which `nodes/sort.c` already uses for the
  sort of ties: it checks for itself, but it is C, which no proof of
  Kani reaches, as the maintainer asked; its quicksort has no fallback,
  so a bad order of items takes it to `n` squared; and its comparison
  through a function pointer is slower over items of words than the
  kernel's.
- **A radix sort**: a second buffer of every item, and a pass for every
  byte of the keys.
- **Stopping `sort_unstable` from inside a comparison**, by a panic: a
  panic marks a bug, and the sort could not resume.

### The items of a sort in pieces

Was: `tess_sort_items` writes an item for every record in one call,
through a scan of the table.

Will be: a machine whose place is the scan's cursor and the count of
items written. A piece writes at most a fixed count of items, within
one chunk; an empty chunk is a piece of its own, so the empty chunks a
scan skips are pieces too. For it `relhash` gains a scan bounded by
one chunk: the scan of today stays, as that one run to its end, with
the same cursor, so that the records the crate walks stay its own.

### The passes over a table

Was: each pass of P3 to P6 runs over every record or byte in one call
of `relhash`.

Will be: each has a resumable form over a **cursor** of the caller's,
which holds its phase and its place:

1. **Check**: every chunk's header, as `check_chunks` does today, at
   most 32,768, in pieces of a fixed count of chunks under the bound of
   a piece, all before any change. A wrong chunk fails the pass before
   it changes anything.
2. **Claim**, for P6, as the code does today after its check: the
   participant that loses the claim to another returns at once, its
   work done, with `built` false.
3. **Zero**, for P4 and P5, one piece: the new index or the filter, in
   one go, as the core zeroes the buckets it grows (A1).
4. **Records**: a piece takes at most a fixed count of records, within
   one chunk, and its place is a chunk and a byte in it, as the scan's
   cursor of today. Each record of P4, P5 and P6 touches a bucket or a
   word of a filter far larger than the caches, so the count, not the
   chunk, keeps a piece under its bound; plan item 2 sets it. An empty
   chunk is a piece of its own. In P4 each record's link walks one
   bucket's chain (A3).
5. **Publish**, for P6: the filter's state set to ready by a release
   store, after the last chunk.

The rules between two pieces:

- **P3, P4 and P5 are the work of the table's one writer.** Between the
  first piece and the last, no other call uses the table. A pass left
  half done, by an error or a cancel, leaves a table that no call may
  use, released with the query: during P4 the old index is already
  broken by the links rewritten.
- **P6 is the work of one participant of a shared join.** Its claim
  comes after the check of the chunks and before any record, as today
  (the state `BUILDING` of `bloom.rs`). Between
  its pieces the other participants read the table, which no one
  changes in that phase; they find the filter not ready and go on
  without it. The publication comes last, once every chunk is in. A
  claimant that stops, by an error or a cancel, leaves the filter
  `BUILDING`, as a failed build does today, and the others never find
  it ready. An error in a participant ends the parallel query, and the
  shared memory goes with it.

The crate's public API grows by these resumable forms and their cursors.
Its contract's rule "A small surface" asks a reason, which is this
change, and its snapshot of the API changes in each commit that adds
one. The contract's forecast did not foresee calls in pieces: the pull
request says so under "Architecture", and the close adds the entry of
the roadmap for the crate's simplification, as the contract asks for a
crossed boundary. The rule "No cost to Tessera" stands as it is, a gate
of its own beside the counts: the loops over a chunk's records, the hot
part of each pass, keep their machine code, run over a range of records
within a chunk, which a fixed record size makes a range of bytes; only
the steps between pieces are new. A pass that cannot keep it stops the
work, and the rule is the maintainer's question, in a pull request of
its own.

The cleared key keeps its loop over a chunk's records instruction for
instruction. The regrowth's loop over the records keeps its machine
code but for the walk down a chain, inlined into it, which has one
instruction more, 47 against 46: a move of the constant 64 that the
compiler no longer keeps in a register. Four forms of the code were
tried, the last two changed nothing, and beside it the link of a record
into its bucket is three instructions shorter, 42 against 45. The
maintainer accepted it on 2026-11-30, its cost left to the counts of
the passes.

The counts of the passes in pieces, on the M5 Pro, each piece timed
alone over the table of 2 GB: the longest piece of records, a
regrowth's, takes 0.6 million cycles for its 4,096 records, counted
among the last of its pass, where the new index is fullest; a piece of a
join's filter takes 0.08 million, of a shared filter 0.11 million and of
a cleared key 0.01 million; a piece of the check of 4,096 chunks'
headers, the caches emptied before it, 0.15 million. Counted again with
the longest piece of each block kept, on the battery by the maintainer's
leave, the longest piece of records seen in ten blocks of each kind is a
regrowth's, 0.64 million cycles, and of the check 1.05 million once, 0.2
million at its median. So `PASS_RECORDS` and `PASS_CHUNKS` stay at
4,096, under the bound of 3 million cycles. The clearing of the
regrowth's new index takes 11.9 million cycles, 3 ms, as a fill of as
many words does, and of a join's filter 2.3 million, both bounded by A1.
A cancel during a regrowth at the reference size thus waits at most 3
ms, where it waited 1.5 s for the whole pass. In the families of
`bench/pg` whose cases make these passes, the instructions stay within
0.13 % of the base, the most for a grouping whose partitions regrow 602
times, and the cycles within 1 % beyond the control: nine cases that a
first count flagged by 1 to 4 %, with the same instructions, came within
1 % when counted again, a move of the machine, not of the change. The
family of the costs of lookups cannot be counted, and fails its own
check of the core's plan on the base too; it makes no pass in pieces. No
case of the families gives up abbreviated keys or builds a shared
filter; the suite `interrupt_loops` reaches both.

### The entry points of the headers

Each of P1 to P6 keeps its name and gains, before its status, `uint64
*state`, `Size state_words`, `const volatile sig_atomic_t *pending` and
`bool *done`. The name `state_words` keeps apart from the `nwords` that
`tess_sort_items` already takes for its items. Each header gains the
constants of its states' words: `TESS_SORT_STATE_WORDS`,
`TESS_SORT_ITEMS_STATE_WORDS` and `TESS_TABLE_PASS_STATE_WORDS`.
`tess_table_try_build_bloom` keeps its output `built`, written by the
call that ends the work.

A changed signature does not change the size of the kernels' table of
functions, so a module built against the old one would pass the check
of its size. `docs/bridge.md` ("Version zero") makes every ABI version
0 until the first public release, a development ABI with no promise,
and an earlier change of a signature of the same table raised nothing.
The versions stay at 0, by the maintainer's decision: the modules of
one build are built and installed together, no one outside builds
against Tessera yet, and a mismatch is a mistake of the build that no
promise covers. Raising them, so that a module of another build fails
to load instead of calling a function of another signature, waits for
the first public release, which `docs/bridge.md` names for it. Every C
caller, every C test module and every Rust
test of a changed call changes in the same commit as its entry point.

### The list of entry points

Was: which entry points do bounded work is known from a reading.

Will be: `.github/entry-points.txt`, a line for each entry point: its
name, its class, and the accepted bounds it rests on, A1 to A13, for
an accepted one and for one whose units rest on one. A
script, `.github/scripts/check-entry-points.sh`, lists the symbols the
built static libraries define (`nm -g --defined-only` over
`libtessera_capi.a`, `libtessera_parquet.a` and
`libtessera_parquet_testing.a`, the names that start with `tess_`, the
leading underscore of macOS taken off), so that the entry points a
macro makes are seen. It fails when the two lists differ, when a class
is not one the spec names, or when an object of a crate of the
workspace defines a C function under another name, neither mangled by
Rust nor starting with `tess_`. It also fails when a crate reads
memory by a volatile read anywhere but in the one file of
`tessera-capi` that reads the flag, `src/c/pieces.rs`, which keeps the
contract's rule "Rust looks, C checks". It runs in CI's job that
builds the libraries on Linux. A name in the list does
not prove its class. The contract asks a review of every class: of the
whole list at its first commit, and of every line a change adds or
changes after.

### What a proof shows and what it does not

**Proven in Kani**, in CI's job `kani`. Each harness names its bounds
in its documentation.

- **The driver** (`tessera-core`), over a counting machine. For any
  count of pieces up to its bound and any answers of the flag, each
  call whose state passes its checks, with work left and room in its
  count, runs at least one step, tests the flag only
  after a step, returns when the flag is set and work is left or when
  the work is done, and passes an error on at once. Over the calls, the
  steps run once each, and the work ends after at most as
  many calls as it has pieces, exactly as many when the flag stays
  set; and for any starting count and most, no call runs more steps
  than the most allows before it fails: a state at the most with work
  left runs no step.
- **The sort's machine** (`tessera-kernels`). The short count, the
  block size, the depth limit and every piece size are parameters of
  the harnesses, set small enough that up to eight items of one word,
  or five of two, reach every branch:
  - each piece of each kind, started from any state that holds the
    invariant, keeps it. Left of the partition's place the items are
    not greater than the pivot, and right of it not less; the items
    may be equal, whole items repeated among the symbolic inputs, and
    no harness assumes them distinct. The ranges of
    the stack are disjoint, in order, and hold every item not yet in its
    final place. Inside the heapsort the heap holds, except along the
    path of the unfinished sift, and the sorted tail is greater than
    the heap;
  - the stack never holds more than 64 ranges: a step lemma over
    symbolic sizes shows that the range kept is at most half its
    parent;
  - the items stay a permutation: a harness counts a chosen item before
    and after each piece;
  - the first look finds an order or reverses one in pieces, and
    leaves any other order as it found it;
  - run end to end with any answers of the flag, the sort ends with its
    items in order and its references written, within the header's
    count of pieces;
  - a state read back from the words it was written to is the same
    machine;
  - a short range is sorted in the proofs by their own insertion sort,
    which a harness proves sorts. The standard library's sort is taken
    as correct, and its bound as its documentation states it.
- **The items' machine** and the scan of `relhash` bounded by a chunk:
  its pieces visit every chunk once and in order, read at most one
  chunk each, and write the items a scan in one call writes. The
  machine of `tessera-kernels` is generic over its scan and over the
  builder of its errors, as `Encoder::encode_with` is for the proofs of
  the sort, since the pinned Kani cannot compile the `anyhow` errors of
  `order::items` and the region that keeps its stores is private to
  `relhash`. The scan's contract is short: every record of every chunk
  once and in order, at most one chunk a call, and a cursor that names
  the next record. The proof of 5.3 shows it of the real scan in
  `relhash`, and the harness of 5.4 assumes exactly it.
- **The most pieces of a pass and of the items**: at most the pieces of
  the check, one of the zeroing, one for each chunk and one for each
  `K` records of it, and one of the publication; a harness shows that
  no pass over its tables passes the count, and the check of a state
  fails a count past it.
- **The passes of `relhash`**, one piece at a time, over tables of up to
  four chunks of two records. A piece of the check writes nothing, fails
  exactly at a chunk that fails the model's check, and moves the cursor
  on. A piece of the walk gives each record from the cursor to where the
  model says it stops, in order, with its hash, and moves the cursor and
  the count as the model says. A piece of P3 changes nothing but the key
  of the records it walks, which it clears. The piece of P4 that clears
  the new index stores the header for the new capacity and writes no
  chunk. The piece of P5 that clears the filter clears its words, and a
  piece of its records sets the bits that the filter's function of a
  hash gives for the records it walks, the function its probes test, and
  no other. The claim of P6 takes a filter no one claimed and goes on to
  the records, or ends the pass lost, changing nothing; its publication
  makes the filter ready and ends the pass. From any cursor of a pass, a
  piece of the check or of the walk that leaves work to do leaves one
  piece fewer by a model of the pieces left, with or without a piece
  before the walk and one after it, and that model's count of any cursor
  is within the most. From a cursor of the check, a piece of each of the
  four passes writes nothing and moves as the check's model says, to the
  pass's next phase past the last chunk. By induction over the pieces, a
  pass from its start checks every chunk before its first change, visits
  every record once and in order, and ends within the most pieces. A
  piece from a cursor of any value reads and writes only inside the
  blocks, but for the links of a regrowth's records: its new index then
  has a header of zeros, which the piece refuses. Three harnesses of
  those links, from a cursor of any place over buckets of any values,
  then over cleared buckets, then from the first record, each ran past
  the harnesses' limit of 25 minutes; the property tests take the links
  from a cursor of any value over a new index of the pass's own header,
  its buckets cleared or of any bytes, under Miri too, and the links are
  the same code as a regrowth in one call. The maintainer accepted that
  they are shown by the tests, on 2026-12-01. A whole pass against a
  model in one harness, P3 over four chunks, ran past half an hour, so
  the results of whole passes are compared with models written apart
  from the code by the property tests instead: for P3, every key cleared
  and every other byte as it was, and the count; for P4, every record
  found by its keys through the new index, next to each other in their
  chain, the count, and the chunks' bytes but the next fields as they
  were; for P5 and P6, the filter's words, the OR of the bits of every
  record's hash. These proofs run over a region of the proofs that keeps
  its stores: up to four chunks of two records, and an index of the
  least size, 1024 buckets (`MIN_BUCKETS`), of which it keeps the
  header's bytes and the buckets written, any value for the others until
  the buckets are cleared and 0 after, so that no proof walks 4 KiB. The
  pieces take one or two records and two or four chunks, so that these
  tables are walked in several pieces. Each harness unwinds its loops
  no further than they need, three times for a walk of two records. The
  walk's loops are nested, so their copies grow as the square of the
  bound: at a bound of ten, which a search of the seven phases and the
  rig's loop over a chunk's nine words asked, a proof took up to 27 GB
  and a runner of CI has 16. So the phase of a cursor is decoded by a
  match, and the rig has no loop longer than the walk's. It lives
  beside `AnyRegion`,
  which answers every load with any value and only shows memory safety;
  it lives in the proofs' module, under the contract's rules "One way to
  memory" and "Unsafe code where it is proven".
- **The check of a state**, a pure function in `tessera-kernels` and in
  `relhash` that builds no `anyhow` error, which the pinned Kani cannot
  compile: any words of the right count fail, or give a state within
  the input.
- Each crate's proofs keep a harness that must fail, marked
  `#[kani::should_panic]`, such as a driver that tests the flag before
  its first step, so that a rig that reaches nothing cannot pass; and a
  `kani::cover` for every kind of piece and every outcome.

**Model-checked by loom**, in `crates/relhash/src/table/loom/filter.rs`.
The claimant of a shared filter adds two chunks, whose records' hashes
set different bits, in two pieces, while another participant probes.
The other never finds the filter ready before the second piece, and
once it is ready both hashes pass. A claimant that stops after the
first piece leaves a filter that the other never finds ready.

**Not proven, and what checks it instead:**

- **The entry points' marshalling in `tessera-capi`**, which builds
  `anyhow` errors: Miri over their tests with recursive validation,
  each state given any words and any count of them.
- **That the scan's contract proven in `relhash` is the one the items'
  harness in `tessera-kernels` assumes**: `relhash` depends on no crate
  of Tessera, so the contract is written in both, and the two are
  compared by reading, in the review of the pull request that changes
  either.
- **The C side**: that every call in pieces runs through the loop macro,
  and every loop of L1 to L9 takes its turn. The suite `interrupt_loops`
  marks a cancel pending at the first turn of each, and for a call in
  pieces also at its last turn and in a call of one piece, expects
  SQLSTATE 57014, and counts the turns of a run to its end; and the
  contract's reviews. The watch of the test module names the turn at
  which it cancels, and a cancel at a turn past the first combines with
  the mode below that sets the flag alone at the turns before it, or a
  call would end its work in the first. That the macro's last check
  raises the error, and not a later check, the test module's own call in
  pieces shows: its last piece makes a cancel pending, a counter right
  after the macro, then a check of its own; the counter stays 0 while
  the macro checks, and counts one without that check. A cancel alone
  cannot tell a call that reads the flag from one that ignores it, since
  the next check anywhere raises the error. So the callback of the test
  module gains a second mode: at every turn it sets `InterruptPending`
  alone, which `ProcessInterrupts` clears and answers with no error.
  With it a call in pieces stops after every piece, its turns number its
  pieces, more than one on a large input, and the query's result is
  unchanged; a call that ignored the flag would take one turn.
- **The read of `InterruptPending`** through a volatile pointer, which
  a signal handler of the same thread writes: a property of the
  platform, in one line.
- **That the map is whole**: the list of entry points against the built
  libraries, and the contract's reviews of every class and every loop.
- **Sizes past the proofs' bounds**: the logic of a piece does not
  change with the count of items. Property tests compare the sort in
  pieces with `sort_unstable`, and each pass in pieces with its model,
  over millions of items and records, with the flag set at random
  moments.
- **That a sort never needs more pieces than its bound**, for counts
  past the end-to-end proof: the introsort's argument, the depth limit
  in the state, and the count of pieces that fails the call past the
  bound.
- **The time of a piece**: measured.

## Measurement plan

As `docs/measuring.md` says: the release build installed; an idle
machine on mains power, which the maintainer confirms before every run;
a run of five minutes at most (`--deadline 300`); counts first, the
cycles deciding, with the instructions in a run of their own beside
them; the counters of macOS run by the maintainer; times only after the
counts, where a change moves branches or memory. On the M5 Pro, and
for the sort of item 3, whose partition these counts tune, on the
Intel Mac too, where `tessera-bench` also counts. The runs' directories
are kept as the document says.

1. **The waits, before any change of an entry point.** `tessera-bench`
   cases that time one whole call of each of P1 to P6 at the reference
   size, the call a cancel waits for today: a sort of 25 million items
   of 1, 2 and 4 words, their items, a regrowth, a cleared key and a
   filter over a table of 2 GB, and the shared build over the same; and
   A9 over the marks of a table of 2 GB. The numbers replace the map's
   estimates, and decide A9 by the threshold.
2. **The longest piece.** `tessera-bench` gains a mode that times one
   step of a machine, with a test and a line in its README, as
   `docs/measuring.md` asks, and cases that run one piece of each kind
   on its largest input: a partition piece, a short range of the short
   count, a heapsort piece, a piece of the first look and one of its
   reversal, a piece of
   references, a piece of records of each pass over a table larger than
   the caches, and a piece of the check of chunks' headers, over items
   of 1, 2, 4 and 17 words. The sizes of the pieces, the count of
   records a piece and the count of chunks a check piece are set so
   that the longest takes at most 3 million cycles. The
   zeroing piece is timed too, and bounded by A1, not by this.
3. **The sort.** `cargo ab measure --base <base> --family sort
   --counters --cycles --rounds 2 --deadline 300`, and its instructions
   run. `tessera-bench` cases of `tess_sort` over 1 thousand, 1 million
   and 16 million items of 1, 2, 4 and 17 words, in random order,
   sorted, reversed, with few distinct keys, whose items still differ
   in their references, and in the order that makes a median of three
   choose its worst pivots. A sort of no more
   items than the short count is one piece of today's code: the tool
   flags neither its instructions, past 1 %, nor its cycles. A larger
   sort is within 10 % of the cycles of
   `sort_unstable` in each of these orders but the last, where the
   fallback runs, and within 3 times there. The family `sort` is within
   1 % of the base beyond the control, and within 10 % in its cases
   whose sorts are larger than the short count. Past that, each further
   form of the partition is a hypothesis written first; two in a row
   that do not improve the cycles stop the work, and the maintainer
   decides.
4. **The passes.** `cargo ab measure` of the families `anyagg`, `join`,
   `indexjoin`, `lookupcost`, `aggfold` and `sort`, with `--counters
   --cycles --rounds 2 --deadline 300`: the regrowth, the filters and
   the cleared keys in pieces within 1 % of the base, beyond the
   control.
5. **The machine code**, before the counts: `tessera-bench --base
   <base> --disasm`, and the same with `--module kernels`, as the
   contract of `relhash` asks. Every loop longer than the base's is
   named with its reason. A loop of `relhash` over a chunk's records
   that is longer than the base's fails the step, whatever the counts.
6. **The writes of a spill's lists** in portions of entries, a page of
   256 first, with no change of an entry point: a case of `bench/pg`
   whose join and grouping spill partitions with lists of many pages;
   the count of writes, the cycles and, after them, the time, against
   the base. The time is within 1 % of the base's; past that, each
   larger portion is a hypothesis written first.

## Risks / Trade-offs

- [The sort in pieces is slower than `sort_unstable`] → a sort of no
  more than the short count keeps today's code; the plan's bound
  decides the rest, and past it the maintainer.
- [The proofs' bounds are small] → their parameters reach every branch,
  shown by covers; the logic of a piece does not change with the count;
  property tests extend the sizes.
- [The standard library's sort is trusted] → it is the sort used today.
- [A caller forgets to check between calls] → one loop macro, the
  suite's case for every call and loop, and the contract's review.
- [A state that the caller changed or replayed makes a shared filter
  ready early, with bits missing, and a probe then drops rows it should
  keep] → the check of a state ends a state of any words, but cannot
  tell a replayed state of the same size from the true one; it proves
  no earlier piece ran. The protocol makes the caller pass the state
  unchanged, the one loop macro is the only C code that holds one, and
  the contract's review reads every use; a result may be wrong for a
  state no call wrote, as for a damaged table.
- [The state costs memory] → about 1 KiB for the sort and a few words
  for a pass, once for each sort or pass.
- [A whole-pass harness or the sort's end to end does not end within
  the job's harness timeout; a regrowth's harness holds an index of at
  least 1024 buckets with symbolic stores] → its bound shrinks, to no
  less than two chunks of two records or four items, while the covers
  still reach every branch; or it becomes an inductive proof, each part
  a harness: the zeroed state holds the invariant, every piece keeps it
  and moves a measure down, and the invariant at the end gives the
  result. Each harness's documentation names the bound reached, which
  is what "within the bounds of its proof" means in the specs. If
  neither fits, the work stops, and the maintainer decides a revision
  of what the proofs promise; property tests never take a proof's
  place.
- [The header's most pieces fails a valid sort] → the count is derived
  above and loose on purpose; the property tests assert that a sort of
  millions of items, in the worst order of pivots too, takes no more
  pieces than it.

## Steps

Each step is a pull request.

1. The turn moved to the runtime; the list of entry points and its
   check; the turns of L1 to L9 with their cases; the order that
   `tess_parquet_test` asks of its values. No signature of an entry
   point changes.
2. The driver in `tessera-core`, with its proofs.
3. The passes P3 to P6 in pieces: `relhash`, its proofs and the loom
   model; `tessera-capi`; the callers; the measurements of the passes.
4. The sort and its items, P1 and P2, in pieces: `tessera-kernels` and
   its proofs; the scan of `relhash` bounded by a chunk; `tessera-capi`;
   the callers; the measurements of the sort.
5. The close.

## Files

- `include/tessera/runtime_loop.h`, `nodes/internal.h`: the turn and
  the loop macro.
- `crates/tessera-core/src/pieces.rs`, `pieces/proofs.rs`: the driver.
- `crates/tessera-kernels/src/sort.rs`, `sort/pieces.rs`,
  `sort/proofs.rs`, `order.rs`: the sort and its items.
- `crates/relhash/src/table/pass.rs`, `writer.rs`, `bloom.rs`,
  `mod.rs`, `owned.rs`, `record.rs`, `header.rs`, `proofs.rs`,
  `loom/filter.rs`, `tests/pass.rs`, `tests/world.rs`,
  `tests/damage.rs`, `tests/arguments.rs`,
  `crates/relhash/src/error.rs`, `crates/relhash/fuzz/src/lib.rs`: the
  passes and their checks.
- `crates/tessera-capi/src/c/sort.rs`, `table.rs`, `tests/table.rs`,
  `benches/support/tabling_large.rs`: the entry points;
  `crates/tessera-capi/src/c/pieces.rs`: the words of a state and the
  one read of the flag.
- `include/tessera/kernels.h`, `sort.h`, `table.h`, `kernel_ops.h`;
  `bridge/kernel.c`, `runtime/api.c`: the headers and the table of
  kernels.
- `include/tessera/runtime_rows.h`, `runtime_spill.h`: the comments of
  `tess_rows_sort`, `tess_rows_sort_items`, `tess_rows_clear_key` and of
  the open and the finish of a spill's set, which can now raise a
  cancel in the middle of their work, and what they leave then.
- `runtime/rows.c`, `nodes/sort.c`, `nodes/sort_external.c`,
  `nodes/agg_group.c`, `nodes/agg_keydict.c`, `nodes/hashjoin.c`: the
  callers of the calls in pieces.
- `nodes/sort_topn.c`, `nodes/hashjoin_shared.c`,
  `nodes/hashjoin_spill.c`, `runtime/spill.c`, `runtime/expr.c`,
  `parquet/files.c`, `parquet/scan.c`, `parquet/analyze.c`,
  `parquet/node.c`, `parquet/fdw.c`, `parquet/options.c`: the turns.
- `parquet/tessera_parquet_reader.h`, `crates/tessera-parquet/src/c.rs`,
  `clause.rs`, `clause/tests.rs`, `c/tests.rs`: the order
  `tess_parquet_test` asks, checked in `ClauseTest::new`.
- `test/tessera_table_test.c`, `test/tessera_rows_test.c`,
  `test/tessera_kernels_module_test.c`: the C tests of the changed
  calls; `test/tessera_interrupt_test.c`: the mode that sets the flag
  alone, and a call in pieces of its own run through the loop macro.
- `.github/entry-points.txt`, `.github/scripts/check-entry-points.sh`,
  `.github/scripts/test-check-entry-points.sh`,
  `.github/workflows/ci.yml`: the list, its check and the check's test.
- `test/sql/interrupt_loops.sql`, `test/expected/interrupt_loops.out`,
  and `test/sql/parquet_cancel.sql` of the Parquet wrapper: the cases;
  `test/sql/table.sql`, `rows.sql` and `kernels_module.sql`: the suites
  of the changed C test modules.
- `tools/tessera-bench`: the mode that times one step.
- `docs/node.md`, `docs/nodes.md`, `docs/table.md`, `docs/kernels.md`,
  `docs/runtime.md`, `docs/limitations.md`: the documents.

## Tests

- Kani: the proofs above, each crate with its covers and its harness
  that must fail.
- loom: the shared filter built in pieces, and abandoned.
- Property tests: the sort in pieces against `sort_unstable`, and each
  pass in pieces against its model, with the flag set at random
  moments.
- The every-call checks of `relhash`, each with the resumable forms and
  a cursor of any value: no memory taken, every damage, every wrong
  argument, the guard of memory around the blocks, and the fuzz
  targets.
- Miri: every test of `tessera-capi` with recursive validation, each
  state given any words and any count of them.
- SQL: `interrupt_loops`, and `parquet_cancel` for L5, a case of a
  cancel for each of P1 to P6 and L1 to L9, and a case of the flag alone
  for each of P1 to P6, on PostgreSQL master, 19 and 18; every suite's
  results unchanged.
