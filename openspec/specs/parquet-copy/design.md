# parquet-copy: how it is built

`COPY ... TO '<file>' (FORMAT parquet)` writes the rows of a table or
of a query into a Parquet file on the server. A Parquet file keeps a
table by columns: its rows come in **groups of rows**, each column of
a group is a **column chunk**, compressed and encoded apart, and the
file's **footer**, at its end, says where each chunk lies and what it
holds. This page explains how the statement is built and why. What it
promises is in its spec, [spec.md](spec.md), and the rules of its
build in its contract, [contract.md](contract.md).

## The problem

The module `tessera_parquet` (folder `parquet/`) holds a foreign data
wrapper, a source of Tessera's batches and a batch node, over a reader
in Rust, `crates/tessera-parquet`, which it links as a static library.
It reads Parquet files; nothing in PostgreSQL wrote them. The crate
`datum-arrow` converts PostgreSQL's values both ways: its write plans
(`WritePlan`) fill Apache Arrow's buffers from `Datum` words and
bytes. The workspace's `parquet` crate has a writer of Arrow's data,
`ArrowWriter`, and the Snappy codec. This part joins them: the module
takes `COPY ... TO ... (FORMAT parquet)` through PostgreSQL's hook of
utility statements and runs the rows through the crate's module
`write` into a file. The module is preloaded, beside Tessera's other
modules, so that the hook is there before any such statement.

Three facts of PostgreSQL shape the design. Its `COPY` chooses among
its own formats inside the core (text, CSV and binary on PostgreSQL 18,
JSON too on 19 and master) and refuses another while it parses the
options, before any extension's code runs, so the statement must be
taken before the core sees it, by `ProcessUtility_hook`. Its `COPY TO`
of a table reads the table itself, and of a query runs the executor
with a receiver of rows, a `DestReceiver`, that gets one row at a time.
And the core's `COPY TO` a file has rules a user relies on: who may
write, absolute paths, which rows and columns a table gives.

## Goals and what they cost

- The rules of the core's `COPY TO` for everything that is not the
  format: rights, paths, rows, columns, privileges, row security, the
  count reported, the order of the checks. A user who knows the core's
  statement knows this one. The cost: the hook repeats the core's
  checks in the core's order, and a later core may change them; each
  rule's test compares the module with the core's own `COPY`.
- Every file written reads back through the wrapper into the same
  types and values. The writer writes only the codecs and types the
  reader reads, so a type the reader lacks is refused, not written.
- A target is replaced whole or left as it was. The cost: a temporary
  file beside it, so the directory must be writable.
- The Rust code stays as the reader's is: no PostgreSQL call, no error
  raised across its frames, every object owned by PostgreSQL's
  resource owners, every call bounded in its work.
- Memory bounded by one group of rows and one portion of rows, plus the
  footer's metadata, which grows with the pages written and nothing
  else.
- A table the core's plan reads in parallel is also encoded and written
  in parallel, by the processes that read it, with the same rows,
  values, faults and count as the copy by the backend alone; the core's
  settings choose the workers, and the module has no setting of its own.
  The cost: a node of the module in the plan, a counter in shared memory
  that several processes move, and a merger of the groups' descriptions
  in the backend, each checked by a model, by proofs and, for the ranges
  of the file, on every copy.

Not built: `COPY ... FROM` a Parquet file, since the wrapper reads
files and `INSERT INTO t SELECT * FROM` a foreign table loads one;
`TO STDOUT` and psql's `\copy`; writing through the wrapper, `INSERT`
into a foreign table; a query with `ORDER BY` written in parallel.
"What we do not do" at the end says why.

## The whole

```
 COPY t TO '/d/t.parquet' (FORMAT parquet)
   |
   v
 ProcessUtility_hook of tessera_parquet ---- any other statement ---->
   |  a copy of the statement           previous hook or the core
   |  the core's checks, in its order
   |  a table becomes a query, as the core makes one
   v
 the core's planner and executor  (Tessera's nodes run inside)
   |  one row at a time
   v
 the module's DestReceiver: a portion of rows, kept by column
   |  Datum words and NULL masks; bytes in an arena with offsets
   |  one call into Rust a portion (8,192 rows or 16 MiB)
   v
 crates/tessera-parquet, module write
   |  datum-arrow's WritePlan::write -> Arrow arrays
   |  ArrowWriter: pages, dictionaries, Snappy, groups of rows
   |  the file's bytes collected in a buffer, no file touched
   v
 the module writes the bytes to /d/.t.parquet.tmp.<pid>.<n>
   |  at the end: the last group and the footer
   v
 fsync of the file, rename over /d/t.parquet, fsync of the directory
```

This is the copy by the backend alone: every step from the hook to the
rename runs in the backend that runs the statement. When the plan's top
is the core's `Gather`, a node of the module under it takes the place of
the receiver of rows, and every process that runs the plan's part under
the `Gather` encodes and writes groups of its own; "Writing in parallel"
below shows that whole.

## The statement: `COPY` through the hook of utility statements

`COPY` was chosen over two other forms. A Parquet file cannot take
more rows once its footer
is written, so a write through the wrapper would make each `INSERT` a
new file, and the wrapper's table a set of files with rules of its own;
a function such as `tessera_parquet_write(query, path)` would take its
query as a string. `COPY` is the statement users already know for this.

The module installs `ProcessUtility_hook` in `_PG_init` and keeps the
previous hook. The hook looks only at a `CopyStmt` whose first option of
the format names `parquet`; it hands everything else on unchanged, so
that a loaded module changes no other statement. A statement that names
another format first is the core's even when `parquet` comes second: the
core checks the options in their order and refuses the first format if
unknown, or else the second as a format given twice. It does not look
for a file name ending in `.parquet`, as some extensions do: a name is
not a format, and the core writes such a file as text today.

When the core passes the statement read only (`readOnlyTree`), as it
does for a statement of a cached plan, the hook works on a copy, as
`standard_ProcessUtility` does: parse analysis changes the tree it is
given, and a PL/pgSQL function would run a changed statement the
second time. The hook builds its own `ParseState` from the query's text
and environment, and fills the `QueryCompletion` with `COPY` and the
rows, which SPI reads for a function's `GET DIAGNOSTICS`.

Refused: pluggable formats of the core. `copyapi.h` has the routines of
a format, `CopyToRoutine`, but `CopyToGetRoutine` in `copyto.c` chooses
among the formats built in, on PostgreSQL 18, 19 and master alike.

## The preload

The hook exists only in a backend that has loaded the module, and no
earlier event loads it: the core refuses the format while it parses the
options. So the module is preloaded,
`shared_preload_libraries = 'tessera, tessera_nodes, tessera_kernels,
tessera_parquet'`, in the README. A session also has the hook once the
module is loaded by `LOAD` or by the wrapper's first use. The wrapper
alone still needs no preload, as `docs/parquet.md` says.

Refused: the hook in Tessera's bridge, which the README already
preloads, finding a handler of the format by a function of the catalog,
as the core finds a wrapper's handler. It needs no preload of its own,
but adds an interface to the bridge's C API for one module.

## The core's rules, in the core's order

The hook first refuses the forms it does not take, `FROM`, `STDOUT`
and `PROGRAM`. Then it follows `DoCopy` and `BeginCopyTo`, the core's
code of `COPY`, in their order, so that a statement with two faults
fails with the core's SQLSTATE:

1. the right to write a file, as `DoCopy` checks it;
2. for a table, its lock, the privileges of its columns, which the
   core's own `CopyGetAttnums` lists (the list given, or every column
   but the dropped and the generated ones, and a column named twice,
   missing or generated refused), and `check_enable_rls`, as `DoCopy`
   does;
3. for a table without row security, the kinds of relation that
   `BeginCopyTo` refuses, by the core's version;
4. the options, where `BeginCopyTo` parses the core's, refusing the
   options of the other formats and checking `COMPRESSION`;
5. for a query, the checks of `BeginCopyTo` after analysis and rules;
6. the plan and `ExecutorStart`;
7. the path: absolute, as `BeginCopyTo` checks it after the plan.

Then come the module's own steps, before any row is read: the columns'
types, through the writer's creation; the target, which must be
missing or a regular file, by `lstat`, and, if a file, one the server
may write, as the core's opening of it checks; and the temporary file,
created (spec, "Who may write and where"). Only then does the executor
run.

A table becomes a query, built as a parse tree. Where row security
applies, it is the query the core builds itself, `SELECT *` or the
list, with `ONLY` but for a partitioned table on 19 and later. Where it
does not, the query is `SELECT` of the columns `CopyGetAttnums` gave,
`FROM ONLY` the table, or without `ONLY` for a partitioned table on 19
and later, after the core's refusals of step 3. Both name the table
qualified by its schema, and in both the plan's relations are checked
to hold the table the module locked, as the core checks them in the
first, `55000`: a schema renamed in between, which locks no table,
cannot point the query at another relation. The core reads a table
without row security without its executor; the module reads it
through a query, which gives the same rows and lets Tessera's scans
read it. A plan may read the rows in parallel or by an index, so their
order is not the core's; the core promises none, and the spec promises
none either.

A query is analyzed, rewritten and checked as `BeginCopyTo` does, then
planned with parallel plans allowed and run by `ExecutorStart`,
`ExecutorRun`, `ExecutorFinish` and `ExecutorEnd` with the module's
receiver, under a copy of the active snapshot. The calls whose
signatures differ between PostgreSQL 18, 19 and master, such as
`ExecutorRun` and `pg_plan_query`, are written under `PG_VERSION_NUM`,
as `nodes/` does.

The suite holds each rule against the core: a scenario runs the
statement once with `FORMAT parquet` and once with `FORMAT csv`, and
compares the SQLSTATE or the rows. A later core that changes a rule
fails the suite on the night it changes.

Refused: the core's own `BeginCopyTo` with a callback as the
destination. It would keep every rule by construction, but it parses
the options, so it refuses the format, and it gives the rows as the
bytes of a text or binary format, which the writer would have to parse
back; `datum-arrow` refuses the binary format of `COPY` for that
reason.

## Rows into portions, kept by column

The receiver keeps rows in a **portion**, rows kept by column, and
calls the writer once a portion. A portion ends at 8,192 rows, or
before a row that would carry its bytes, a `Datum` word a value and the
strings' bytes, past 16 MiB, so that a wide table makes short portions,
and only a portion of one row passes 16 MiB.

- A type passed by value gives its `Datum` word, the form `datum-arrow`
  takes: a `real`'s bits in the word's low 32 bits, as the server makes
  them.
- A `text`, `varchar` or `bytea` value is detoasted and its bytes,
  without PostgreSQL's header of length, are copied into the column's
  **arena**, one buffer of bytes a portion, with an offset a row. The
  copy is needed: a row's values live only until the next row.
- A `NULL` sets the row's bit in the column's mask of 64-bit words, the
  form of a batch's masks, and adds no bytes.
- A domain is read as its base type, found once with
  `getBaseTypeAndTypmod`.

The portion's memory is a memory context of its own, reset after each
call. A value of PostgreSQL is less than a gigabyte, so an arena holds
at most 16 MiB or one value: it stays below the gigabyte that one
allocation of PostgreSQL may take, without the allocations for huge
sizes, and below the 2 GiB that the 32-bit offsets of Arrow's strings
hold.

Refused: an array of pointers to the values instead of the arena. It
spares no copy, since the values must be copied out of the row anyway,
and would make the Rust side build slices from raw pointers, which no
proof can bound. Refused too: Tessera's batches straight from a batch
node at the top of the plan. It may spare the rows, but the core gives
`COPY` rows, and a query's top node is often the core's; it waits for
a case that shows the rows' cost.

## The writer: `datum-arrow` and `ArrowWriter`, no file

The module `write` of `crates/tessera-parquet` holds one `Writer` a
statement:

- at its start, a `WritePlan` a column, from the column's type and
  type modifier, which refuses the types outside its set and text in a
  database that is not UTF-8; the names, refused when two are equal or
  when there is none; and the schema of Arrow, every field nullable;
- at each portion, each column through `WritePlan::write` into
  buffers sized as the plan documents, wrapped without a copy into an
  Arrow array, the arrays into a `RecordBatch`, the batch into
  `ArrowWriter`;
- after a portion, when the larger of the writer's two estimates for
  the group in progress reaches 64 MiB, a flush that closes the group;
  `ArrowWriter` closes one at 1,048,576 rows by itself. The memory of
  the encoders, `ArrowWriter::memory_size`, counts the bytes encoded and
  the encoders' buffers, but not the pages a column keeps back while its
  dictionary lasts, which it must write after the dictionary's page; the
  encoded bytes, `ArrowWriter::in_progress_size`, count those pages but
  not the encoders' buffers;
- at the end, `ArrowWriter::finish`, the last group and the footer.

`ArrowWriter` writes into a buffer of the writer's own, never into a
file. After each call the C side takes the bytes the buffer holds and
writes them; the next call clears the buffer. The crate counts the
file's offsets apart from the buffer, so clearing it changes no offset.
The crate keeps some bytes in a buffer of its own; the writer passes
them on by `ArrowWriter::sync` at the end of each call, so a call gives
every byte it made. A portion goes to `ArrowWriter` in slices no longer
than a group: its `write` splits a batch at each group it crosses by
calling itself, and a slice crosses one at most. So the Rust side does
no input or output: the module creates, writes, syncs, renames and
removes the files with PostgreSQL's own functions, whose errors are
PostgreSQL's errors of files, with their SQLSTATEs, and whose
descriptors PostgreSQL counts and closes after an error.

The writer's properties: the compression of the option; statistics of
pages and chunks, the crate's default, for the columns of fixed width,
and of chunks only for strings and `bytea`, as DuckDB writes them;
a dictionary for a column whose first rows repeat, with the crate's
fallback to plain pages, and none for a column whose first rows are
nearly all distinct, as the next section says; version 1 pages, which
every reader reads; the schema of Arrow kept in
the footer. The crate cuts the least and greatest values of strings and
bytes to 64 bytes, as bounds that still hold. A greatest value whose
first 64 bytes cannot be raised to a greater bound of that length, bytes
all `0xFF` or characters whose next one takes more bytes, it keeps
whole, so a column of strings keeps at most one such value a chunk; the
wrapper uses a string's bounds only to decide emptiness. The crate
refuses a file's group past the 32,768th, and the writer raises it as
`54000`: at 1,048,576 rows or 64 MiB a group, that is past 34 billion
rows or about 2 TiB, and `docs/parquet.md` says that the error comes
after the rows are written.

The strings of a `text` or `varchar` column become an Arrow `Utf8`
array by its checked constructor, which checks that the bytes are
UTF-8. PostgreSQL checks text on input, so a failure means damaged
data; it raises `22021` and names the column, not the row, since the
constructor does not tell it. Refused: the unchecked constructor.
Arrow's `Utf8` promises valid UTF-8 to safe Rust code, and the writer's
encoders and statistics read the values as strings, so damaged bytes
would be undefined behavior in safe code. The writer also refuses a
string that holds a zero byte, `22021`, which UTF-8 allows but
PostgreSQL's text never holds, and which the wrapper refuses to read
back. The cost of both checks is counted.

Refused: the crate's property of a group's bytes,
`set_max_row_group_bytes`, which `ArrowWriter` enforces by itself. It
watches the encoded bytes the crate estimates, not the memory the
writer holds, which also holds the dictionaries' values; the flush on
the larger estimate bounds what the goal bounds. Refused too: a flush
on the sum of the two estimates, which would keep the group within the
64 MiB but count the bytes encoded twice, and so close a group of
columns without dictionaries at half the size. Refused too: the crate's
lower writer of columns, which the tests' writer uses. It takes bytes
as they are and needs no Arrow arrays, but the schema, the marks of the
types and the statistics would be written by hand, a second copy of
the mapping that `ArrowWriter` and `datum-arrow` already keep.

## A dictionary where the first rows repeat

A dictionary page lists a column chunk's distinct values once, and the
pages after it hold a small index into the list for each row. It pays
where values repeat. The `parquet` crate encodes every column so until
the dictionary's page passes 1 MiB, then falls back to plain pages for
the rest of the group. A column whose values are all distinct still
pays the dictionary's work up to that size: each value goes into a
hash table that grows by doubling, and the file keeps the dictionary
and the indexes, larger than the plain values. The count of 60 columns
of distinct integers, 250,000 rows, all under 1 MiB a column, spent 55
per cent of its time in those hash tables and took 1.4 to 1.5 times
the cycles of the core's CSV `COPY`; eight such columns of 2 million
rows, which fall back after 262,144 values a group, 31 per cent.

So the writer chooses a column's dictionary once, from the first portion
it takes, at most 8,192 rows, and fewer where the rows are long: a
portion ends at 16 MiB, so rows of 1 MiB give 16, and a row longer than
16 MiB is a portion alone. One value is distinct, so such a column loses
its dictionary, a price for values that long, which seldom repeat. It
counts the distinct values the column's array holds there, `NULL`s left
out, and turns the dictionary off for the file where they are more than
seven eighths of the values; a column of no value there keeps it. The
writer makes the crate's writer at that first portion, with the column's
choice in its properties, rather than when the statement starts; an
empty statement makes it at the end. DuckDB keeps a dictionary where a
group's distinct values are at most a fifth of its rows, 122,880 rows by
default, that is up to 24,576 values; values drawn evenly from some
30,000 make seven eighths of 8,192 rows distinct, so the two rules part
about there. The cost: a column whose values repeat only past its first
rows, such as one of 100,000 values in turn, loses a dictionary that
would pay, and its file grows, as DuckDB's does. A column chosen to keep
its dictionary falls back as before.

Refused: a choice for each group, from its first portion. The crate's
writer fixes its properties for the file; writers of columns with
properties a group come only from its deprecated `get_column_writers`,
and the module would assemble its groups itself. Refused: a lower
limit of the dictionary's page, which would cut the work of distinct
values but take their dictionary from columns of some thousands of
values, where it pays. Refused: a group kept whole and counted first,
as DuckDB does, which would hold a group's arrays beside its encoded
pages.

## The C entry points of the writer

A new header of the module, `parquet/tessera_parquet_writer.h`, beside
the reader's, with the reader's conventions: a call that can fail
returns `true`, or `false` with a `TessParquetStatus`, its SQLSTATE and
message; a panic is caught and comes back as `XX000`; the writer calls
no function of PostgreSQL.

```
tess_parquet_writer_new(fields, nfields, compression, server_utf8,
                        &writer, &column, &status)
tess_parquet_writer_append(writer, columns, rows,
                           &bytes, &len, &column, &status)
tess_parquet_writer_finish(writer, &bytes, &len, &status)
tess_parquet_writer_free(writer)
```

A field gives a column's name in UTF-8, its type and its modifier. A
column of a portion gives its `Datum` words, or its arena and its
`rows + 1` offsets, and its mask of `NULL` rows. The bytes a call
returns stay valid until the next call on the writer. A failure of
`new` or `append` gives the index of its column in `column`, or `-1`
when it has none, such as a group past the last; the C side names the
column in the error. The status keeps the reader's layout, whose `row`
gives the row's place in the portion.

Each entry point gets its line in `.github/entry-points.txt`, the list
of the contract of `bounded-calls`:

- `new` is `constant`, bounded by the columns of a row, at most 1,664;
- `append` is `batch A2 A4`: bounded by the rows of the portion the
  caller passes, with the close of at most two groups, each a unit of a
  Parquet file under the accepted bound, and the check of one value's
  bytes as the bound of one value;
- `finish` is `accepted A2`: the last group and the footer, a unit of
  the file;
- `free` is `accepted A2`: it drops one group's buffers and the
  footer's metadata.

The accepted bound of `bounded-calls` on a unit of a Parquet file
names a file "read or written": "its footer and the mapping of its
columns, one dictionary page, or the selection, the pages or the
writing of one row group".

The C loop that writes a call's bytes takes a turn of the runtime every
mebibyte, so a cancel ends it. A turn checks for a cancel before it
writes, so one that comes while the last bytes are written is checked
again right before the rename, which it must not let through.

## A whole file or none

The rows go to a temporary file beside the target, named by a dot, the
target's file name, `.tmp.`, the backend's process number and a counter
of the backend. A name in the same directory makes the rename one step
of the file system; the dot hides the file from a pattern such as
`dir/*`, which the wrapper expands without the names that begin with a
dot, so a table of the wrapper over the directory never reads a file
half written, or one a crash left. It is created by
`OpenTransientFilePerm` with `O_CREAT | O_EXCL`, so that a file or a
link already at that name is never opened or followed: on `EEXIST` the
next number is tried, ten names in all, then the `EEXIST` is raised,
`58P02`. A new target's file gets the bits the core's umask gives a new
file, `0644`, so that others may read it; a file that replaces another
takes the other's permission bits of its owner, its group and others, so
that a private file stays private, as the core keeps them by writing
over it; its setuid and setgid bits, which the core's write clears, are
not taken. The file is created with the mode `0600` and keeps it until
it is whole, so that rows of a private file are never readable by others
in the meantime, and so that the workers of a copy written in parallel,
which open it by its path as the server's user, may open it for writing
whatever bits the old file gives its owner. It gets its bits, the old
file's or the `0644` of the core's umask, just before it is made durable
and renamed.

The Rust writer and the file are owned by a resource of the current
resource owner, a kind of the module's own (`ResourceOwnerDesc`,
PostgreSQL 17 and later). Its release frees the writer and removes the
temporary file, if the resource names one, ignoring a file already
gone. PostgreSQL releases a resource owner when its transaction or
subtransaction aborts, after an error or a cancel, and when the
backend exits, also by `FATAL`; a memory context would not do, since a
context of the statement may outlive an error caught by an `EXCEPTION`
block, and none is deleted at exit. The order keeps every step owned:
`ResourceOwnerEnlarge`, which may fail, then the writer's creation,
then the resource remembered with the writer and no file; the file's
name is set in it only once `O_EXCL` has created the file, so that it
never removes a file it did not make. The descriptor itself is the
transient file's, which PostgreSQL closes at the end of its
(sub)transaction.

When the footer is written, the module syncs the file by its descriptor,
closes it, renames it over the target and syncs the directory, then
forgets the resource. Each sync is `pg_fsync` on a descriptor of the
module's, with an `ERROR` of its own when it fails: the core's
`fsync_fname` would raise `PANIC` for a failure, as it does for the
cluster's own files, and a user's file is no reason to stop the server.
For the directory, it ignores what `fsync_fname` ignores, a directory it
may not open for reading and a system that does not sync directories, so
that it asks no right beyond the core's. The rename is the point of
publication: an error before it leaves the old target; the directory's
sync comes after, so an error there leaves the new file at the target,
whole, as the spec says. Refused: `durable_rename`, which does the same,
but first opens an existing target for reading and writing and syncs it,
so a target the server may write but not read would fail at the end, a
right the core does not ask.

A file at the target is replaced, as the core replaces it. The core
truncates and rewrites the same file in place, so a failure leaves half
a file; the rename never does. The new file is a new inode: a process
that has the old one open reads the old one, and the reader's cache of
footers, keyed by the inode and the time of change, sees the new one. A
rename replaces a symbolic link, a pipe or a device at the path rather
than writing through it, so the module refuses such a target before any
row (spec, "Who may write and where"). A file at the target is opened
for writing and closed before any row, so that a file the server may not
write is refused at once, `42501`, as the core refuses it. A file of
another user in a directory with the sticky bit, such as `/tmp`, may be
written but not renamed over; the module refuses it before any row too,
`42501`, when the directory has the bit and neither the file nor the
directory belongs to the server's user, the system's own rule, rather
than fail at the rename after every row.

## Writing in parallel

The profile of a copy of integers puts 44 to 57 per cent of its time in
the conversion to Arrow and the encoders and 21 to 35 in the scan ("What
it gained"); only the file's first bytes and its footer need one
process. So a copy whose plan reads the rows in parallel is encoded and
written in parallel too. The terms:

- A **participant** is a process that runs the part of a plan under a
  `Gather`: each parallel worker, and the backend unless
  `parallel_leader_participation` is off.
- A **fragment** is one group of rows written as a whole small Parquet
  file in memory: the mark `PAR1`, the group's column chunks, its page
  indexes, its own footer, the footer's length and `PAR1` again.
- The **body** of a fragment is its column chunks; its **tail** is what
  follows them: the page indexes, the footer, its length and the mark. A
  tail is the group's description.

```
 backend                                  workers 1 … n
 ───────────────────────────────────────  ─────────────────────────────
 plan; a Gather of the right shape on
 top?  no → the receiver of rows
       yes → the write node under it
 the node's id fixed; ExecutorStart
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

### A node under the core's `Gather`

A custom scan node of the module, `TessParquetWrite`, stands between the
top `Gather` and its input. In each participant it reads its input's
rows, writes fragments, and returns their tails to the `Gather`, which
collects them for the backend's receiver of tails. The core then gives
what a copy in parallel needs: the shares of the table's blocks, the
partitions under a `Parallel Append`, the quals of row security,
Tessera's batch scans in the workers, the snapshot, and the errors and
cancels of workers. `pg_pmu` counts the workers, since they run the
executor through its hooks.

Refused:

- A parallel context of the module, as the core builds a B-tree in
  parallel (`nbtsort.c`). The module would scan a heap table itself
  through `table_beginscan_parallel`: a second path of reading beside
  the plan, for plain tables only, without partitions, row security or
  Tessera's scans, with its own choice of workers, and workers that
  `pg_pmu` does not see.
- Workers that only encode, the backend scanning and handing them
  portions. Its scan, 21 to 35 per cent, would stay in one process: some
  two times faster at most.
- Threads in the backend, as "What we do not do" says.

### When a copy is written in parallel

The rule is the spec's requirement "When a copy is written in parallel".
How the module keeps it:

- **A query with `ORDER BY`** is known before planning: it is planned
  with the session's settings and written by the backend alone. A plain
  `Gather` keeps no order, so this is also what the plan would say; the
  rule is kept plain because an `ORDER BY` whose keys a condition makes
  constant can still leave a `Gather` on top.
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
  plain reference to the input's column of the same position. A `Gather`
  computes in the backend what is not safe in a worker, such as
  `pg_backend_pid()`, and such a plan does not qualify.
- **A plan that does not qualify** is thrown away and the query planned
  again with the session's settings, so that a copy written by the
  backend alone keeps `TessGather` and every other choice it would have.
  The planner changes the query it is given, so the first planning takes
  a copy of the query and the second the original. Planning twice costs
  a planning, not a scan.

The choice is the planning's result, kept in a local variable of the
statement: a static would be overwritten by a copy that a function of
the query runs while it is planned. Tessera's scan of a table is cheaper
than a `Gather` up to about a million rows of eight integers, so with
Tessera on such a table is planned without one and written by the
backend alone; the core's settings and Tessera's costs decide, as for
any query.

Refused: a path of the copy's own in the planner's upper stage, which
cannot change the shape of the tuple the planner labels with the query's
columns; and a write node under `TessGather`, which would make the node
a batch node.

### The plan's rewrite

The rewrite works on a finished plan, after the planner set its
references. The node's methods are registered by name in the module's
`_PG_init`, so that a worker, which gets the plan as text, finds them.
The node:

- has `scanrelid` 0 and a `custom_scan_tlist` of one `bytea` column; its
  own target list is one reference to that column (`INDEX_VAR`), and the
  `Gather`'s target list becomes one reference to the node's column
  (`OUTER_VAR`);
- holds the `Gather`'s input in `custom_plans` and starts it into
  `custom_ps`, so that the core's walks of a parallel plan reach the
  scans below;
- takes `extParam` and `allParam` from its input; the `Gather`'s
  `initParam` stays as it is, since no expression moves;
- is `parallel_safe` and `parallel_aware`, so that the core calls its
  callbacks of shared memory;
- carries in `custom_private` the columns' names, types and modifiers,
  taken from the `Gather`'s target list before the rewrite, and the
  codec.

**The node's id.** The core keys the shared memory of nodes and their
counts by `plan_node_id`, which the planner gives and does not keep the
last of. Before `ExecutorStart`, the backend walks the plan's nodes and
those of its subplans and gives the node an id one past the largest. The
walk is over the plan, not over the executor's states: a node the
backend prunes at its start has no state there, and a worker, which
prunes on its own, may still run it and look up its shared memory by its
id.

**The order of the start.** `ExecutorStart` begins the node; then the
backend makes the temporary file and hands its path, device and inode to
the node's state; the first call of the `Gather` fills the shared piece
and starts the workers. A node whose shared piece was never set up, in
the backend or in a worker, raises an internal error before it writes
anything. The backend checks the columns' types before it makes any
file, in the core's order, from the saved columns: the planned tuple is
one `bytea`.

### A group in a participant: the writer of fragments

The copy by the backend alone has one writer, and the `parquet` crate's
writer closes a group by its count of rows inside a call. In a copy
written in parallel each participant has a writer of fragments, which
takes the count of rows on itself: where a portion would carry a group
past 1,048,576 rows, it writes the portion's first rows, closes the
fragment, and gives the rest to the next fragment, so a fragment always
holds exactly one group. A group also closes by memory after a portion.
The writer chooses a column's dictionary once, from the first portion
the participant takes, and keeps the choice for every fragment: choosing
again for each group would cost the hash tables the choice exists to
avoid.

```
 fragment:  PAR1 | column chunks … | page indexes | footer | len | PAR1
            0    4        4 + body_len                          frag_len
                 └── body ────────┘└───────────── tail ─────────────────┘
```

The body goes into the file at the participant's range; the tail goes to
the backend. A participant's last group closes with the rows it has, so
a file written in parallel holds one smaller group a participant more
than the backend's, as "What it gained" counts.

### The ranges of the file

The layout of the shared piece and the rule of a reservation are the
spec's requirement "The state the participants share". The piece is laid
out by Rust: a `#[repr(C)]` type whose size and offsets are fixed by
constant assertions, with `next` an `AtomicU64`. C asks Rust for the
piece's size from the path's length, and never reads or writes `next`
itself; a worker reads the path through Rust, which refuses a length
past the bound before it reads past the head.

A reservation is a loop of compare-and-swap with checked arithmetic:
read `next`, compute `old + len` with a checked addition and compare it
with the format's largest offset, then swap; another process's swap in
between sends it round again. A refused reservation changes nothing. A
plain `fetch_add` would wrap without a word and publish a `next` past
the limit. The count of groups is not shared: the merger counts the
groups it takes and refuses the one past the last, so a worker may write
a group's body that the backend then refuses, and the statement fails.

loom runs the reservation of production, the same type built over loom's
atomics: three participants of lengths 3, 5 and 7 reserve two ranges
each under a limit that refuses some of them, one of them stopping after
a reservation, as a worker that fails does. In every order loom explores
within its bound of preemptions, three as `make rust-loom` sets it,
given ranges never overlap; a refused reservation stores nothing; and
once all are done the given ranges cover `[4, next)` without a gap. The
model is not a proof over every order; Kani proves the arithmetic ("What
Kani proves"), and Miri runs the C entry points over a buffer of bytes
laid out as the shared piece.

### A participant writes its own body

A worker opens the temporary file by its path, for writing, without
creating or truncating it, without following a link and without waiting
on a pipe, then checks through the descriptor that it is a regular file
of the device and inode in the shared piece. A file found changed raises
`55000`, as the wrapper raises for a file replaced between participants;
so does an open that fails where the name no longer leads to that file,
such as one replaced by a link that leads nowhere. It writes the body at
its base through PostgreSQL's functions of files, in C, and closes the
file at the end of its part of the plan. The backend writes through its
own descriptor. No Rust code touches the file. A body is written before
its tail is sent, so every byte a tail names is written once the backend
has the tail. The file keeps `0600` until its footer is written, so that
a worker, the server's user, may open it whatever bits the old file
gives its owner ("A whole file or none").

Refused: the groups through the tuple queues. A worker would send each
fragment whole to the backend, which would append its column chunks with
the `parquet` crate's `append_column`. The backend would hold up to one
group a worker while pieces of several arrive, copy each byte several
times, and do every write itself, so it could not take a share of its
own.

### The backend: tails, offsets and the footer

**A tail in pieces.** A tail holds the greatest value of each chunk,
kept whole where it cannot be cut, so it may pass the 1 GiB of one value
of PostgreSQL. The node sends a tail in pieces of at most 32 KiB, each
one `bytea`, and the merger in Rust joins them in memory of its own, so
no joined tail is a value of PostgreSQL. A tail past the footer's 4 GiB
raises `54000` at its first piece, which carries `tail_len`; pieces that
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
between the tuples of the backend's own part. A tail of a wide table may
pass a queue's 64 KiB, and a worker's send then waits for the backend.
So the node in the backend, and only there, returns a tuple whose
`bytea` is `NULL` after each portion it encodes; the receiver passes it
over and goes on. An empty slot would end the backend's part for good,
since the `Gather` takes it for the end of the local plan. These tuples
count in the executor's count of rows, so the count `COPY` reports comes
from the merger alone.

**The merger.** For a tail, the merger in Rust reads the footer and both
page indexes through the `parquet` crate's reader, told the fragment's
length, `4 + body_len + tail_len`, so that offsets counted from the
fragment's start fall inside the tail. It checks the fragment's schema
against the file's, field by field, and that it holds one group. It then
rebuilds the group's metadata:

- the group's start and each chunk's first data page and dictionary page
  move by `base − 4`, each checked inside the body;
- each page's place in the offset index moves the same way;
- a chunk's own `file_offset`, which the format no longer uses, stays 0,
  and a Bloom filter, an index page or a chunk in another file, which
  the writer never makes, is refused;
- the places of the page indexes are not kept: they are written anew
  with the footer.

At the end the merger sorts the groups by their base, gives them their
ordinals in that order, and checks that their ranges cover `[4, end)`
without a gap or an overlap, `end` the end of the last range: the
contract's rule, checked on every copy. It counts the groups against the
file's 32,768, `54000` at the group past the last. It writes the page
indexes and the footer through the `parquet` crate's
`ParquetMetaDataWriter` over a `TrackedWrite` that first takes `end`
bytes and drops them, in slices of a fixed buffer, so that the offsets
it writes are those of the file; for a file of 100 GiB that is some 1.6
million calls that copy nothing. It measures the footer against 4 GiB,
`54000`. The file's schema and the Arrow schema of its key-value
metadata come from the columns, as the writer makes them, so a copy of
no row still gives a file of the columns and no group; the fragments'
own key-value metadata is dropped. The backend writes the result at
`end`. The count of rows is the sum of the groups' rows.

The shared piece is gone once the `Gather` ends, before the footer is
written; the merger does not need it, since the ranges come with the
tails.

### Errors and cancels

An error in a worker reaches the backend through the `Gather` with its
SQLSTATE and message, and the statement aborts as it would in the
backend. In a copy written in parallel no process names the row of a
refused value, since no process counts the file's rows; the backend's
own share follows the same rule, so a suite's expected output does not
depend on which process met the value. A cancel stops the workers
through the core. At an abort the core stops the workers before the
resources are released, so the backend removes the temporary file after
every worker ended; each worker's writer is released by the worker's own
resources. The backend publishes only after the executor finished, when
the core has seen every worker end.

## Errors

Every error is raised by the C side after the Rust call has returned: a
refused type or name at `new`, before any file is made; a value out of
range, an infinite date or time or a time past what a 64-bit count since
1970 holds (`22008`), bytes not UTF-8 or a zero byte in a string
(`22021`), or a group past the 32,768th (`54000`) at `append` or
`finish`; a failure of the file system at the C side's own calls. A
failure gives the column's index and, where it has one, the row's place
in the portion; the message, in UTF-8, is converted back to the
database's encoding, as the reader's are.

## Memory

What the writer holds at most, for a table of any size:

- the portion in C: 16 MiB, or one row larger than that, in arenas
  that double as they fill, from 1 KiB a column of strings, and so hold
  at most twice their bytes; and the detoasted values of the row being
  added;
- the same portion in Arrow's buffers while the writer encodes it: a
  string is copied a third time there, after its detoasted copy and
  the arena, and the writer makes a slice a value for `WriteInput`;
- the group in progress, up to the 64 MiB the flush watches, plus one
  portion's encoding. The flush watches the larger of the crate's two
  estimates, the memory of the encoders and the encoded bytes of the
  group; the group holds both, so it reaches twice the 64 MiB at most,
  when the two are equal, as in a table of many columns of dictionaries;
- the bytes of the groups one call closed, until the C side has
  written them. A call closes two at most: the one `ArrowWriter` closes
  at 1,048,576 rows in the middle of a portion, and the one the flush
  closes after it, which holds only the rest of that portion. About
  64 MiB and a portion more at the peak;
- the footer's metadata: for every group, its chunks' places and
  statistics, each bound of a string at most 64 bytes but for a
  greatest value kept whole, as above; for every page of every column,
  its place, and of a column of fixed width, its least and greatest
  values, of 8 bytes at most. It grows with the pages of the file, about
  a hundred bytes a page a column: a file of 100 million rows of 20
  columns, at 20,000 rows a page, holds about 10 MB. A column whose
  greatest values cannot be cut grows it by their size, at most one
  value a group. Past 4 GiB the format cannot give the footer's length,
  in 32 bits, and the `parquet` crate would write it wrapped; the
  writer measures the footer it wrote and refuses the file, `54000`,
  so that the target stays as it was.

The memory is Rust's own, outside PostgreSQL's contexts, but owned by
the statement's resource. When Rust's allocator fails, the backend
aborts, by Rust's rule for its collections, as the wrapper's reader
does, and PostgreSQL restarts every backend of the cluster, where its
own allocator would raise an error. The bounds above keep what one
statement asks for near 200 MiB; a quota of Rust's memory, checked by
a part before the work that allocates, is not built yet.

In a copy written in parallel each participant holds one group in its
writer of fragments, one portion, and one fragment while it writes it.
The backend holds, beside its own share, at most one tail a participant
being joined and the merger's metadata and page indexes of the groups,
which grow with the pages written, as the footer's do. The statement as
a whole holds a group and a portion once a participant: three times the
copy by the backend alone under the default two workers.
Refused: the statistics of pages for strings and `bytea`, the crate's
default, which could keep a whole value for every page. The wrapper
reads of a string's bounds only its emptiness, which a chunk's give, and
Tessera reads no column index yet. Refused too: no statistics for
strings and `bytea`, which would bound the footer whatever the values,
but the crate drops a chunk's count of `NULL`s with its bounds, and the
wrapper reads the counts. DuckDB drops the bounds of a chunk whose
greatest value cannot be cut and keeps its count of `NULL`s, so it never
keeps a whole value; the crate has no such option yet.

## What Kani proves, and what it does not

Kani proves the code of the writer's own
arithmetic, over every input within small bounds:

- **A portion's shape.** For up to 3 rows, an arena of up to 8 bytes,
  any offsets and any masks: the check of a portion accepts it exactly
  when its offsets do not go down and end inside the arena, and its
  masks have the words of its rows with no bit past them; the slices
  made from an accepted portion lie inside the arena, in the order of
  the rows; no call panics.
- **The buffers of a write.** For any count of rows up to a portion's
  and any count of bytes up to what a portion's column holds, the sizes
  the writer gives each `WritePlan::write` output (values, offsets,
  bytes, bitmaps) are those the plan's documentation asks, and nothing
  overflows. The proof checks agreement with the documented sizes;
  that `WritePlan::write` keeps its documentation is `datum-arrow`'s
  own tests'.
- **A reservation of the file.** For any `old`, `len` and limit: a range
  given ends at or below the limit and never wraps, and one refused is
  exactly one whose end passes the limit.
- **An offset moved.** For any 64-bit offset read from a tail, an offset
  outside the body, or a page whose offset plus its compressed size
  passes the body's end, is refused, and one inside lands at exactly
  `offset − 4 + base`, its whole span inside `[base, base + len)`.

Kani does not reach `ArrowWriter`'s encoders, the Snappy codec of the
crate `snap`, Arrow's arrays or the check of UTF-8: they are large
crates of others, past what a model checker unwinds. What covers them:
a property test that writes random columns of every type, `NULL`s and
edges and reads them back through the crate's own reader; Miri over
the tests of the entry points, which live with the reader's in
`src/c/tests.rs`, the tests CI's Miri runs; the SQL suite; and the
mutants of the changed lines, which only Rust tests judge, so each
entry point has its Rust tests. The conversions of values that
`datum-arrow` makes are proved in that crate.

## What it gained

Counted on an Apple M5 Pro with PostgreSQL 19 built for release, by
`pg_pmu`, cycles deciding and instructions beside them, 11 readings a
case; the runs are kept under `docs/benchmarks/`, which lists them. A
`COPY` is a utility statement, which `EXPLAIN` does not take, so the
family `copy` of `bench/pg` runs it through a function that executes a
statement, `bench_exec`, and `EXPLAIN (ANALYZE, PMU)` counts that call
whole: the planning, the reading of the rows, the writing of the file
and its syncs. Mode on copies to Parquet with Snappy; mode off copies
the same rows by the core's `COPY` in CSV, Tessera on in both; the
`COPY` of pg_duckdb to a Parquet file, DuckDB in one thread, is
counted beside. Cycles a row against the core's CSV and against
pg_duckdb, lower is better:

- `narrow`, eight `integer` columns of 2 million rows, each value
  distinct: 0.34 of CSV's, 0.72 of pg_duckdb's;
- `narrow_half`, the half of those rows a filter of Tessera keeps:
  0.37 and 0.48;
- `wide`, 60 `integer` columns of 250 000 rows: 0.53 to 0.58, and 1.07
  to 1.10;
- `mixed`, strings and integers with `NULL`s: 0.69 to 0.75, and 0.67
  to 0.68;
- `urls`, 200 000 URLs: 1.13 to 1.15, and 0.84 to 0.85; Snappy takes
  58 per cent of its profile;
- `urls_plain`, the same uncompressed: 0.47 to 0.48, and 0.61 to 0.62;
- `codes`, a million rows of 10, 1,000 and 100,000 integers in turn
  and 1,000 strings, whose dictionaries pay: 0.57 and 0.76.

Instructions are fewer than both in every case: 0.30 to 0.68 of CSV's,
0.39 to 0.82 of pg_duckdb's. The files are as large as pg_duckdb's,
60.1 MB for `wide` against 60.0, and 1.6 to 1.9 times smaller than
CSV's. The choice of a dictionary from the first rows took `wide` to
0.37 to 0.39 of the cycles of a writer that kept every column's
dictionary, and `narrow` to 0.59 to 0.64. Where the time goes, in per
cent of a profile: on the tables of integers the conversion to Arrow
and the encoders 44 to 57, the scan 21 to 35, the receiver's copies 13
to 17 and the file's writes 2 to 6; on the URLs with Snappy the
encoders and the codec 72.

Written in parallel, counted the same way, the cycles of all processes
against the copy of the same table by the backend alone, Tessera on, at
some ten times the rows above: `narrow`, 16 million rows, 1.04 with two
workers and 1.09 with four; `wide`, 2 million, 1.06 and 1.09; `mixed`, 4
million, 1.08 and 1.13; `urls`, 1.6 million, 1.07 and 1.10, with three
workers where four were allowed. The instructions grow by 0 to 3 per
cent, so the processes do the same work and each instruction takes more
cycles when several encode at once. The time of the statement falls to
0.38 to 0.43 of the backend's alone with two workers and to 0.27 to 0.35
with four: not to a third and a fifth, by those cycles and by the
backend's last steps, the footer and the sync of the whole file, which
no worker shares and which were not counted apart. A table of eight
integers of 280,000 rows, 17 MB, the least the core's default costs plan
in parallel, with one worker and Tessera off, took 1.14 of the cycles
and 0.70 of the time. A file written in parallel holds one more group a
participant and is as large as the backend's, within 1.5 per cent.

## The contracts

The part keeps a contract of its own, [contract.md](contract.md). The
writer lives in the module and the crate of `parquet-fdw`, whose
contract names a writer of Parquet files beside the reader: the
module's `_PG_init` and Makefile, and the crate's modules and C entry
points of a writer; not the reader, its windows, its clauses, the node
or the wrapper. The rule "Only the public C API" of `parquet-fdw` holds
for the writer's code: it reads no private structure of Tessera.
`datum-arrow` is used as any caller uses it. The accepted bound of
`bounded-calls` on a unit of a Parquet file names a file written, as
above.

The writer and the reader share, in the crate, the error type and its
SQLSTATEs, the catch of panics at the C boundary and the mapping of
`datum-arrow`; the crate's build, one static library, since a shared
library that linked two Rust static libraries would hold two copies of
Rust's standard library and their symbols would clash; and the module's
library and its one preload. They share no path of code: the reader's
modules never call the writer's, and the writer calls none of the
reader's. So they stay one part, the crate and the module each holding a
reader and a writer side by side, and the crate's C entry points of the
writer have a module of their own, `src/c/write.rs`.

The rule "One range for each group" of the contract is the one that
writing in parallel adds: no two processes write the same byte, and the
footer names each range once. The plan of a copy depends on Tessera's
nodes through one setting, `tessera.batch_gather`, which the module
turns off by name for its planning and leaves alone where it is not
defined.

## Risks / Trade-offs

- [Three copies of a long string: detoasted, into the arena, into
  Arrow's buffer] → Counted with the URLs' case. The arena with its
  `rows + 1` offsets is already the layout of Arrow's strings, so a
  plan of `datum-arrow` that takes it whole could spare the last copy
  and the slices. The count: the copies into the arena and out of it
  take 8 per cent of the samples of the uncompressed URLs, a case at
  half the cycles of CSV's `COPY`; sparing one saves at most half of
  that, below the few per cent that `docs/measuring.md` drops, so the
  copy stays.
- [The check of UTF-8 costs cycles on every string] → Counted; the
  unchecked constructor stays refused for the reason above, whatever
  the cost. The count: 1.9 per cent of the samples of the uncompressed
  URLs, and the search for a zero byte 3.4.
- [Rules of the core copied into the hook drift from a later core] →
  Each rule's scenario compares the module with the core's own `COPY`,
  and CI runs the suite on PostgreSQL 18, 19 and master each night.
- [Two hundred MiB or so at the peak, outside `work_mem`, and the
  footer's metadata growing with the file] → Bounded, written above; a
  `COPY` is rare and one a backend. Where the system refuses that
  memory, the backend aborts and the cluster restarts its backends, as
  with the wrapper's reader. Greatest values kept whole grow the footer
  by their size, one a group at most; see "Memory".
- [A crash leaves a temporary file] → Its name says what it is, and
  its dot hides it from the wrapper's patterns; the target is never
  half written.
- [A file replaced by rename loses the old file's owner and group] →
  It keeps the old file's permission bits of its owner, its group and
  others; the owner becomes the server's user and the group that of a
  new file of the server, so bits that gave the old group access give
  it to that group, written in the spec.
- [The directory must be writable, where the core needs only the file
  writable] → Written in the spec; the price of a whole file.
- [A target's name within about 20 bytes of the system's longest name
  is too long for the temporary name, where the core writes it] → The
  error of the file system names it; such names are rare.
- [The hook takes the statement and calls no hook after it, so a
  module loaded before `tessera_parquet`, such as `pg_stat_statements`
  or `pgaudit`, never sees a `COPY` to Parquet] → `docs/parquet.md`
  says to list such modules after `tessera_parquet` in
  `shared_preload_libraries`, whose hooks then run first and hand the
  statement on.
- [`ArrowWriter`'s estimates of its memory are estimates, and each
  misses a part] → The flush watches the larger after every portion;
  each passes 64 MiB by at most one portion's encoding, and the group
  holds at most the two together; see "Memory".
- [A table just above the core's floor goes parallel where the backend
  alone would be as fast] → Counted: the least table the core plans in
  parallel took 0.70 of the time; the core's setup cost and floor stay
  in force.
- [Each participant closes its own last group: small groups compress
  worse and add footer] → Counted: one group more a participant, files
  within 1.5 per cent of the backend's.
- [An offset moved wrong makes a file some reader refuses] → Kani's
  proofs; the merger's check of the ranges; the merged file read back by
  the crate's reader, by the `parquet` crate's own reader and by the
  wrapper, with its page indexes compared.
- [Groups listed in the footer in another order than their places] → The
  merger sorts them by place, so the file has the shape of one written
  by one process.
- [Workers open the file by its path, in a directory others may write] →
  No link followed, no pipe waited on, never created, checked by its
  device and inode through the descriptor; `55000` otherwise.
- [The backend syncs data that other processes wrote] → `fsync` syncs a
  file, not a descriptor, on Linux and macOS; no test can show it,
  review only.
- [A worker writes a body the merger then refuses, past the last group]
  → The statement fails and the file is removed; the bound is 32,768
  groups of up to 64 MiB, far past a common copy.
- [PostgreSQL 18 and 19 differ in parallel plans of partitioned tables]
  → CI runs the suites on both.

## What we do not do

- `TO STDOUT` and `\copy`: the module would speak the protocol of
  `COPY` itself, and bytes sent before an error cannot be taken back.
  pg_duckdb refuses it too.
- Other codecs, such as zstd: the reader decodes Snappy and plain
  pages only, and a file Tessera writes must read back. Codecs go into
  the reader and the writer together; zstd needs a crate with a
  library in C, which the policy of external crates weighs.
- `numeric`, `uuid`, `time`, arrays and the rest: `datum-arrow` has no
  plan for them; its forecast names `numeric` and `Decimal128` as a
  change of its own. A user casts such a column, as the error says.
- `timestamp(p)` below microseconds: `datum-arrow` refuses it in both
  directions; a cast to `timestamp` writes it.
- The progress of a `COPY` in `pg_stat_progress_copy`, which the core
  reports; its test needs a second session.
- Options of the size of a group or of a page: fixed here, an option
  when a user needs one.
- Batches straight from Tessera's nodes: they may spare the receiver's
  copies, 13 to 17 per cent of a profile, but a query's top node is
  often the core's.
- Threads in the backend: Tessera starts no thread in a backend, and
  threads need the signals blocked in them, no call of PostgreSQL, a
  join at each error and cancel, and a count of cycles over all threads.
  PostgreSQL's parallel workers keep the module's rules, and the core
  starts and stops them.
- A query with `ORDER BY` written in parallel. Workers that only encode,
  each group numbered and written in order, could keep the order; the
  gain is bounded by the backend's scan.
- A `Gather` below the plan's top, or `Gather Merge`: the write node
  needs every row of the copy under it.
- A setting of the module's own, or a floor of size of its own: the
  core's settings already choose the workers by the table's size.
- `COPY ... FROM` a Parquet file and writing through the wrapper: the
  wrapper reads files, and `INSERT INTO t SELECT * FROM` a foreign
  table loads one; a Parquet file takes no rows after its footer, so
  each `INSERT` would be a file of its own.

A server that does not preload the module answers `FORMAT parquet` as
the core does, `22023`; removing the module from
`shared_preload_libraries` takes the statement away.

## Files

- `parquet/copy.c`: the hook, the core's rules, the receiver, the
  choice of a plan written in parallel and its rewrite, the receiver of
  tails, the temporary file, its resource and its rename.
- `parquet/portion.c`: the packing of rows into portions, for the
  receiver and the write node.
- `parquet/write_node.c`: the write node of a copy in parallel.
- `parquet/tessera_parquet_writer.h`: the writer's entry points.
- `parquet/node.c`: the module's start installs the hook.
- `parquet/Makefile`: the object of `parquet/copy.c`.
- `crates/tessera-parquet/src/write.rs`: the writer.
- `crates/tessera-parquet/src/write/fragment.rs`: the writer of
  fragments.
- `crates/tessera-parquet/src/write/merge.rs`: the merger of tails.
- `crates/tessera-parquet/src/write/shared.rs`: the shared piece and
  the reservation.
- `crates/tessera-parquet/src/write/tests.rs`,
  `crates/tessera-parquet/src/write/proofs.rs`,
  `crates/tessera-parquet/src/write/merge/tests.rs`,
  `crates/tessera-parquet/src/write/merge/proofs.rs`,
  `crates/tessera-parquet/src/write/shared/tests.rs`,
  `crates/tessera-parquet/src/write/shared/proofs.rs`,
  `crates/tessera-parquet/src/write/shared/loom.rs`: their tests,
  proofs and the loom model.
- `crates/tessera-parquet/src/c/write.rs`,
  `crates/tessera-parquet/src/c/tests.rs`: the entry points and their
  tests.
- `.github/entry-points.txt`: their lines.
- `test/sql/parquet_copy.sql`, `test/expected/parquet_copy.out`: the
  suite, one expected file for every core, where a statement that
  differs between the cores prints whether it gave its core's value;
  `test/tessera_parquet_test.c`: functions that make a text whose
  bytes are not UTF-8 or hold a zero byte, that set and read a file's
  mode, that make a fresh directory, a symbolic link and a named pipe,
  and that describe a file's columns in their order with their
  physical types and codecs, which
  `crates/tessera-parquet-testing/src/lib.rs` reads from the footer,
  and that hold a backend at a turn of a loop until a signal ends it;
  `test/sql/parquet_cancel.sql`: the cancels and the end of a backend.
- `bench/pg/copy.sql`, `bench/pg/run.sh`, `bench/pg/README.md`: the
  family and the module's digest.
- `docs/parquet.md`, `README.md`: COPY, the preload and the order of
  the modules' hooks, and the limit of groups.

## Tests

- `test/sql/parquet_copy.sql`: every scenario of the spec that SQL can
  reach, each file read back through the wrapper with Tessera off and
  on, each rule of the core compared with the core's `COPY`; one table
  of 2.1 million rows shared by the scenarios of groups, copied whole
  and by a query ordered by its key; after each error, the temporary
  files and the writers alive, which the writer's library counts in
  each backend.
- `crates/tessera-parquet/src/write/tests.rs`: the property test of
  the round trip, the marks of the footer, the groups by rows, by
  memory, by the pages a dictionary keeps back and past the last, the
  codecs and statistics, the dictionary chosen from the first rows,
  the refusals.
- `test/sql/parquet_cancel.sql`: a copy cancelled at a turn of the
  loop that writes its bytes, at the top and inside an `EXCEPTION`
  block, and one held at that loop in a second session, a `psql` in the
  background, and ended by `pg_terminate_backend`, each followed by the
  temporary files and, but after the end, the writers alive; the suite
  runs only on a build with injection points.
- `crates/tessera-parquet/src/c/tests.rs`: the entry points and their
  statuses, and the count of the writers alive, under Miri in CI.
- `crates/tessera-parquet/src/write/proofs.rs`: Kani's proofs.
- `test/sql/parquet_copy.sql`, for a copy in parallel: each scenario
  tells from the suite's test function whether the copy was rewritten,
  how many workers started and how many groups workers and the backend
  wrote; a table, a partitioned table, row security, an initplan and
  Tessera on against the same copy in CSV; an empty result; a refused
  value in a worker, at the top and in a block that catches it.
- `test/sql/parquet_cancel.sql`, for a copy in parallel: the temporary
  file's bits while a worker writes; a cancel from a worker's write; the
  file replaced by a rename and by a link before a worker opens it; a
  backend ended while its workers write.
- `crates/tessera-parquet/src/write/merge/tests.rs`: fragments of
  several writers merged and read back by the crate's reader and by the
  `parquet` crate's reader, page indexes compared; a base past 4 GiB;
  tails refused; the limits of groups and of the footer; the ranges
  checked.
- `crates/tessera-parquet/src/write/shared/loom.rs`,
  `crates/tessera-parquet/src/write/shared/proofs.rs`,
  `crates/tessera-parquet/src/write/merge/proofs.rs`: the model and the
  proofs of what the participants share.
