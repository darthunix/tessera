# Design

## Context

The proposal says why a writer is needed; the spec,
[specs/parquet-copy/spec.md](specs/parquet-copy/spec.md), says what it
promises. This design says how it is built.

- **Was.** The module `tessera_parquet` (folder `parquet/`) holds a
  foreign data wrapper, a source of Tessera's batches and a batch node,
  over a reader in Rust, `crates/tessera-parquet`, which it links as a
  static library. The module is loaded when the wrapper's handler is
  first called, so it needs no preload. The crate `datum-arrow`
  converts PostgreSQL's values both ways; its write plans
  (`WritePlan`) fill Apache Arrow's buffers from `Datum` words and
  bytes, but nothing calls them outside the crate's tests. The
  workspace's `parquet` crate has its writer of Arrow's data,
  `ArrowWriter`, and the Snappy codec, but only the tests use them.
- **Will be.** The module also takes `COPY ... TO ... (FORMAT
  parquet)`, through PostgreSQL's hook of utility statements, and runs
  the rows through a new module of the crate, `write`, into a file. The
  module is preloaded, beside Tessera's other modules, for the hook to
  be there before any such statement.

Three facts of PostgreSQL shape the design. Its `COPY` chooses among
its own formats inside the core (text, CSV and binary on PostgreSQL 18,
JSON too on 19 and master) and refuses another while it parses the
options, before any extension's code runs, so the statement must be
taken before the core sees it, by `ProcessUtility_hook`. Its `COPY TO`
of a table reads the table itself, and of a query runs the executor
with a receiver of rows, a `DestReceiver`, that gets one row at a time.
And the core's `COPY TO` a file has rules a user relies on: who may
write, absolute paths, which rows and columns a table gives.

## Goals / Non-Goals

**Goals:**

- The rules of the core's `COPY TO` for everything that is not the
  format: rights, paths, rows, columns, privileges, row security, the
  count reported, the order of the checks. A user who knows the core's
  statement knows this one.
- Every file written reads back through the wrapper into the same
  types and values. The writer writes only the codecs and types the
  reader reads.
- A target is replaced whole or left as it was.
- The Rust code stays as the reader's is: no PostgreSQL call, no error
  raised across its frames, every object owned by PostgreSQL's
  resource owners, every call bounded in its work.
- Memory bounded by one group of rows and one portion of rows, plus the
  footer's metadata, which grows with the pages written and nothing
  else.

**Non-Goals:**

- `COPY ... FROM` a Parquet file. The wrapper reads files; `INSERT INTO
  t SELECT * FROM` a foreign table loads one.
- `TO STDOUT` and psql's `\copy`.
- Writing through the wrapper, `INSERT` into a foreign table.
- The fastest possible writer. This change builds the path and counts
  it; what the count finds goes to the roadmap.

## The whole in one picture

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

Every step from the hook to the rename runs in the backend that runs
the statement. A parallel plan reads the rows in parallel; the writer
is one, in the leader.

## Decisions

### The statement: `COPY` through the hook of utility statements

The maintainer chose `COPY` (2026-12-05), after a comparison with
Codex and Fable. A Parquet file cannot take more rows once its footer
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

### The preload

The hook exists only in a backend that has loaded the module, and no
earlier event loads it: the core refuses the format while it parses the
options. The maintainer chose (2026-12-05) to preload the module,
`shared_preload_libraries = 'tessera, tessera_nodes, tessera_kernels,
tessera_parquet'`, in the README. A session also has the hook once the
module is loaded by `LOAD` or by the wrapper's first use. The wrapper
alone still needs no preload, as `docs/parquet.md` says.

Refused: the hook in Tessera's bridge, which the README already
preloads, finding a handler of the format by a function of the catalog,
as the core finds a wrapper's handler. It needs no preload of its own,
but adds an interface to the bridge's C API for one module.

### The core's rules, in the core's order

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

### Rows into portions, kept by column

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
`COPY` rows, and a query's top node is often the core's; it is an entry
of the roadmap, after the count.

### The writer: `datum-arrow` and `ArrowWriter`, no file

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

### A dictionary where the first rows repeat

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

### The C entry points of the writer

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

The accepted bound of a unit of a Parquet file is worded for reading
in the open change `bounded-rust-calls`: "its footer and the mapping of
its columns, one dictionary page, or the selection and the pages of one
row group". Its spec and design gain "read or written", in a commit of
this change, since that capability is not yet in `openspec/specs/`.

The C loop that writes a call's bytes takes a turn of the runtime every
mebibyte, so a cancel ends it. A turn checks for a cancel before it
writes, so one that comes while the last bytes are written is checked
again right before the rename, which it must not let through.

### A whole file or none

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
not taken. The file is created with the mode `0600` and given its bits,
the old file's or the `0644` of the core's umask, right after it is
created, before any byte is written, so that rows of a private file are
never readable by others in the meantime.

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

The maintainer chose (2026-12-05) to replace a file at the target, as
the core does. The core truncates and rewrites the same file in place,
so a failure leaves half a file; the rename never does. The new file
is a new inode: a process that has the old one open reads the old one,
and the reader's cache of footers, keyed by the inode and the time of
change, sees the new one. A rename replaces a symbolic link, a pipe or
a device at the path rather than writing through it, so the module
refuses such a target before any row (spec, "Who may write and
where"). A file at the target is opened for writing and closed before
any row, so that a file the server may not write is refused at once,
`42501`, as the core refuses it. A file of another user in a directory
with the sticky bit, such as `/tmp`, may be written but not renamed
over; the module refuses it before any row too, `42501`, when the
directory has the bit and neither the file nor the directory belongs
to the server's user, the system's own rule, rather than fail at the
rename after every row.

### Errors

Every error is raised by the C side after the Rust call has returned: a
refused type or name at `new`, before any file is made; a value out of
range, an infinite date or time or a time past what a 64-bit count since
1970 holds (`22008`), bytes not UTF-8 or a zero byte in a string
(`22021`), or a group past the 32,768th (`54000`) at `append` or
`finish`; a failure of the file system at the C side's own calls. A
failure gives the column's index and, where it has one, the row's place
in the portion; the message, in UTF-8, is converted back to the
database's encoding, as the reader's are.

### Memory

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
statement asks for near 200 MiB; a quota of Rust's memory that a part
checks before the work that allocates is an entry of the roadmap.
Refused: the statistics of pages for strings and `bytea`, the crate's
default, which could keep a whole value for every page. The wrapper
reads of a string's bounds only its emptiness, which a chunk's give, and
Tessera reads no column index yet. Refused too: no statistics for
strings and `bytea`, which would bound the footer whatever the values,
but the crate drops a chunk's count of `NULL`s with its bounds, and the
wrapper reads the counts. DuckDB drops the bounds of a chunk whose
greatest value cannot be cut and keeps its count of `NULL`s, so it never
keeps a whole value; the crate has no such option, and adding one to it
is an entry of the roadmap.

### What Kani proves, and what it does not

The maintainer asked (2026-12-05) that the writer's entry points be
covered by Kani's proofs. Kani proves the code of the writer's own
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

Kani does not reach `ArrowWriter`'s encoders, the Snappy codec of the
crate `snap`, Arrow's arrays or the check of UTF-8: they are large
crates of others, past what a model checker unwinds. What covers them:
a property test that writes random columns of every type, `NULL`s and
edges and reads them back through the crate's own reader; Miri over
the tests of the entry points, which live with the reader's in
`src/c/tests.rs`, the tests CI's Miri runs; the SQL suite; and the
mutants of the pull request, which only Rust tests judge, so each
entry point has its Rust tests. The conversions of values that
`datum-arrow` makes are proved in that crate.

### Measurement plan

The maintainer asked (2026-12-05) that the writer be counted in the
processor's cycles by `pg_pmu`. A `COPY` is a utility statement, which
`EXPLAIN` does not take, so a case runs it through a function that
executes a statement, `bench_exec`, and `EXPLAIN (ANALYZE, PMU)` counts
that function's call: the whole statement, its planning, the reading
of the rows, the writing of the file and its syncs. SPI runs a `COPY`
to a file, and `pg_pmu` counts what runs inside the outer statement.

- **Family.** `bench/pg/copy.sql`, which defines `bench_exec` as the
  ClickBench count does, loads `tessera_parquet` by `LOAD`, since
  `run.sh`'s list of modules to preload does not hold it, and has a pair
  function of its own, a statement a mode, since `measure_pair` of
  `exec.sql` runs one statement in both. `bench/pg/run.sh` records the
  module's library's digest with the others' and passes the family's
  variables `core_format` and `writer`.
- **Modes.** Mode `on` copies to Parquet; mode `off` copies the same
  rows by the core's `COPY` in the CSV format, or in the binary format
  with `-v core_format=binary`. Unlike the other families' `measure`,
  the family's pair function does not switch `tessera.enable` with the
  mode: it is on in both, so that a pair differs only in the format.
- **Cases.** `bench_narrow`, eight `integer` columns of 2 M rows;
  `bench_wide`, 60 `integer` columns of 250 k rows; `bench_mixed`,
  strings and integers with `NULL`s, 500 k rows; a table of the family
  of URLs of 60 to 100 bytes, as the regexp family's; each with Snappy,
  and `bench_narrow` and the URLs uncompressed too. Each table is
  copied by its name and as `COPY (SELECT * FROM t)`: the core reads a
  table without its executor and the module reads it through a query,
  so the pair tells the cost of the executor from the writer's. A query
  that keeps half of `bench_narrow`'s rows runs with Tessera's nodes;
  its inner plan is written beside the counts, to show they ran.
- **Readings.** Cycles decide, instructions beside, on PostgreSQL 19.
  The times and the sizes of the files are recorded after the counts,
  as `docs/measuring.md` asks.
- **pg_duckdb.** The same cases by pg_duckdb's `COPY ... TO` a Parquet
  file, on its build of PostgreSQL 19, with its cycles beside
  Tessera's. Whether pg_duckdb takes a `COPY` inside `bench_exec` is
  checked first; if it does not, the comparison is timed instead and
  says so. pg_duckdb's hook takes a `COPY` in the format `parquet`, so
  the family's statements stay as they are: with `writer` set to
  `duckdb` the family loads no module of its own, runs DuckDB in one
  thread with no workers under its scan, and allows its execution
  inside a function. `run.sh` preloads pg_duckdb after Tessera's
  modules when `EXTRA_PRELOAD` names it.
- **Threshold.** The core's CSV `COPY` of the same rows is the line: a
  case where the writer takes more cycles than it stops the close for
  a profile, and the outcome explains the case before the maintainer
  decides. The two do different work, the writer builds dictionaries,
  compresses and syncs its file, so a loss is a question, not a fault
  by itself. The binary format and pg_duckdb are read beside, without
  a threshold: nothing existed before to compare with. The case that
  takes the most cycles against pg_duckdb's is profiled, and what the
  profile names becomes an entry of the roadmap. On macOS `pg_pmu`
  counts the kernel's cycles too, so the writer's count holds the
  writes of its file and its syncs; the outcome says so beside the
  line.
- **Rules.** `docs/measuring.md`: a release build, an idle machine,
  asked of the maintainer before the load, five minutes a run at most,
  the run kept in `docs/benchmarks/`. A run holds both modes and every
  case, so the family sets its own warm-ups and repetitions for the
  whole run to fit five minutes.

- **The recount of the dictionary's choice.** `cargo ab measure --base`
  the count's commit `--family copy --counters --cycles --rounds 2`,
  and once with `--counters` alone for the instructions, the files'
  sizes from each side's runs. The family gains `codes`, a table of a
  million rows whose columns repeat: 10, 1,000 and 100,000 integers in
  turn and 1,000 strings, so that dictionaries that pay are seen kept.
  Hypotheses: `wide` drops near half its cycles, below CSV's, and its
  file near pg_duckdb's 60 MB; `narrow` drops a third, near or below
  pg_duckdb's, its file near 64 MB; `mixed`, whose columns are all
  distinct, drops some; `urls` moves within a few per cent, since its
  dictionary takes some 14,000 URLs before it falls back; `codes`
  keeps its dictionaries and cycles but for the column of 100,000
  values in turn, which is written plain, its file larger and its
  cycles fewer. Threshold: no case takes more cycles than at the base
  beyond the control's move, and `codes`' file grows by no more than
  its column of 100,000 values written plain; past it, a stop for the
  maintainer.

### The contracts

The new part keeps a contract of its own,
[contract.md](contract.md), in this change's folder until it closes.
The change also touches the module and the crate of `parquet-fdw`
beside its forecast: `_PG_init` and the Makefile of the module, and the
crate's C entry points and modules. Its forecast gains "a writer beside
the reader", and the deviation gets an entry of the roadmap for
simplifying the module, as `CONTRIBUTING.md` asks. The rule "Only the
public C API" of `parquet-fdw` holds for the new code: it reads no
private structure of Tessera. `datum-arrow` changes nothing: its
forecast named this writer as "its callers only". The accepted bound
of `bounded-calls` on a unit of a Parquet file gains "read or written",
as above.

## Risks / Trade-offs

- [Three copies of a long string: detoasted, into the arena, into
  Arrow's buffer] → Counted with the URLs' case. The arena with its
  `rows + 1` offsets is already the layout of Arrow's strings, so a
  plan of `datum-arrow` that takes it whole could spare the last copy
  and the slices; an entry of the roadmap if the count says so. The
  count: the copies into the arena and out of it take 8 per cent of
  the samples of the uncompressed URLs, a case at half the cycles of
  CSV's `COPY`; sparing one saves at most half of that, below the few
  per cent that `docs/measuring.md` drops, so no entry.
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

## What we do not do

- `TO STDOUT` and `\copy`: the module would speak the protocol of
  `COPY` itself, and bytes sent before an error cannot be taken back.
  pg_duckdb refuses it too. An entry of the roadmap.
- Other codecs, such as zstd: the reader decodes Snappy and plain
  pages only, and a file Tessera writes must read back. Codecs go into
  the reader and the writer together, an entry of the roadmap; zstd
  needs a crate with a library in C, which the policy of external
  crates weighs.
- `numeric`, `uuid`, `time`, arrays and the rest: `datum-arrow` has no
  plan for them; its forecast names `numeric` and `Decimal128` as a
  change of its own. A user casts such a column, as the error says.
- `timestamp(p)` below microseconds: `datum-arrow` refuses it in both
  directions; a cast to `timestamp` writes it.
- The progress of a `COPY` in `pg_stat_progress_copy`, which the core
  reports: an entry of the roadmap, with a test from a second session.
- Options of the size of a group or of a page: fixed here, an option
  when a user needs one.
- Batches straight from Tessera's nodes, and a writer a parallel
  worker: entries of the roadmap, after the count.
- `COPY ... FROM` a Parquet file and writing through the wrapper: see
  Non-Goals.

## Migration Plan

Nothing to migrate: a new statement form. A server that does not
preload the module answers `FORMAT parquet` as before, `22023`. To roll
back, remove the module from `shared_preload_libraries`.

## Decisions of the maintainer

- 2026-12-05: `COPY ... TO`, not a write through the wrapper.
- 2026-12-05: the module is preloaded; no hook in the bridge.
- 2026-12-05: a file at the target is replaced, as the core does.
- 2026-12-05: the Rust entry points are covered by Kani, and the
  writer is counted in cycles by `pg_pmu`.
- 2026-12-05: an option `COMPRESSION`, Snappy by default.
- 2026-12-05: strings and `bytea` get statistics of chunks only, as
  DuckDB writes them; an option of the `parquet` crate that drops a
  bound that cannot be cut, as DuckDB does, is left to the roadmap.
- 2026-12-05: the proposal approved.
- 2026-12-05: after the count, the dictionary that does not pay is
  fixed in this change; whether the writer can write in parallel is
  to be found.
- 2026-12-05: the writer stays in one process in this change; a table
  written by PostgreSQL's parallel workers goes to the roadmap, and
  threads in the backend are not taken.

## Files

- `parquet/copy.c`: the hook, the core's rules, the receiver and its
  portions, the temporary file, its resource and its rename.
- `parquet/tessera_parquet_writer.h`: the writer's entry points.
- `parquet/node.c`: `_PG_init` installs the hook.
- `parquet/Makefile`: `copy.o`.
- `crates/tessera-parquet/src/write.rs`: the writer.
- `crates/tessera-parquet/src/write/tests.rs`,
  `crates/tessera-parquet/src/write/proofs.rs`: its tests and proofs.
- `crates/tessera-parquet/src/c.rs`, `src/c/tests.rs`: the entry
  points and their tests.
- `.github/entry-points.txt`: their lines.
- `openspec/changes/bounded-rust-calls/specs/bounded-calls/spec.md`
  and its `design.md`: "read or written" in the bound of a unit of a
  Parquet file.
- `test/sql/parquet_copy.sql`, `test/expected/parquet_copy.out`: the
  suite, one expected file for every core, where a statement that
  differs between the cores prints whether it gave its core's value;
  `test/tessera_parquet_test.c`: functions that make a `text` whose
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
