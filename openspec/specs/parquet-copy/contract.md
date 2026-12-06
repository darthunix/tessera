# parquet-copy: the architecture contract

`COPY ... TO ... (FORMAT parquet)` lives in the module
`tessera_parquet`, beside the wrapper that reads such files: a hook of
the core's utility statements in C over a writer in Rust. These rules
keep the hook from changing any other statement, keep a target whole,
keep every file readable by the wrapper, and keep the writer's work,
memory and errors inside PostgreSQL's rules. Each rule says what must
not happen and why; how the code is laid out is left to the work.

## Rules

### Every other statement is the core's
The hook acts only on a `COPY` whose options name the format `parquet`
and hands every other statement to the previous hook or to the core
as it came, and never changes a statement it is given read only, so
that loading the module changes no other statement and no cached
plan.
- **Checked by:** `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/Every other COPY is the core's`, the other forms and
  formats of `COPY` with the module loaded against the output and rows
  the core gives without it; `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/A statement run twice from a function`, the statement of
  a cached plan run twice

### The core's rules checked against the core
Each rule of the core's `COPY TO` that the module keeps for itself,
the rights, the paths, the kinds of relation and query and the columns
of a table, has a scenario that runs the same statement through the
core's own `COPY` in another format and compares the outcome, so that a
core that changes a rule fails the suite instead of drifting from it.
- **Checked by:** `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/Options and forms refused`,
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Rights and paths
  refused`, `test/sql/parquet_copy.sql::-- spec: parquet-copy/Targets
  that are not regular files`, `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/Privileges and row security`,
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/A table, its columns
  and its children`, `test/sql/parquet_copy.sql::-- spec: parquet-copy/A
  partitioned table` and `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/Relations and queries refused`, each statement against
  the same one in the format `csv`

### A target whole or as it was
No target is replaced by a file that is not whole, and no statement
that ends with an error or a cancel leaves a temporary file, so that a
reader of the target never sees half a file.
- **Checked by:** `test/sql/parquet_copy.sql::-- spec: parquet-copy/A
  file replaced`, `test/sql/parquet_copy.sql::-- spec: parquet-copy/A
  rolled back transaction` and `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/A temporary name taken`, the file at the target and the
  temporary files of its directory; `test/sql/parquet_copy.sql::-- spec:
  parquet-copy/An error or a cancel leaves the target` and
  `test/sql/parquet_cancel.sql::-- spec: parquet-copy/An error or a
  cancel leaves the target`, the old file after an error, a cancel and
  the end of a backend

### What it writes, the wrapper reads
Every type and codec the writer writes, the wrapper reads back into
the same type and value, so that a file Tessera writes is never one
Tessera refuses.
- **Checked by:**
  `crates/tessera-parquet/src/write/tests.rs::every_type_round_trips_through_the_reader`,
  `crates/tessera-parquet/src/write/tests.rs::rows_written_in_portions_read_back_the_same`
  and
  `crates/tessera-parquet/src/write/tests.rs::codecs_statistics_and_dictionaries`,
  the writer's file through the reader, in each codec;
  `test/sql/parquet_copy.sql::-- spec: parquet-copy/Every type read
  back` and `test/sql/parquet_copy.sql::-- spec: parquet-copy/Values at
  the edges of their types`, a copy read back by the wrapper against its
  query

### No file touched from Rust
The writer does no input or output and calls no function of
PostgreSQL; the module does every operation on files through
PostgreSQL's functions of files, so that their errors, rights and
descriptors are PostgreSQL's, and an error never unwinds through a Rust
frame.
- **Checked by:** agent review — list every call that the writer's code
  in `tessera-parquet` makes outside its own memory, to a file, a
  process or a function of PostgreSQL, and every call from the module's
  C into the writer during which PostgreSQL may raise an error; any one
  fails

### Nothing left after a failure
Every object of the writer and the temporary file are released when
the transaction or subtransaction that made them aborts, or the backend
exits, whatever step failed, so that a failed, cancelled or ended
`COPY` leaves no temporary file and no memory behind.
- **Checked by:** `test/sql/parquet_copy.sql::-- spec: parquet-copy/An
  error or a cancel leaves the target`, the temporary files and the
  writers alive after an error at the top, inside an `EXCEPTION` block
  and where the temporary file cannot be made;
  `test/sql/parquet_cancel.sql::-- spec: parquet-copy/An error or a
  cancel leaves the target`, the temporary files and the writers alive
  after a cancel, and the temporary files after the end of a backend;
  `crates/tessera-parquet/src/c/tests.rs::the_writers_alive_are_counted`,
  the count of the writers alive

### Memory bounded by a group, a portion and the footer
Beside the footer's metadata, which grows with the pages written, the
writer holds what the limits of a group of rows and of a portion
bound, whatever the count of rows, so that a `COPY` of any table runs
in a memory that only its footer makes grow.
- **Checked by:** agent review — list every buffer that the module's
  receiver and the writer keep from one row or one call to the next,
  with what bounds its size; one whose size grows with the rows written,
  other than the footer's metadata, fails

### One range for each group
No two processes of a copy write the same byte of the file, and the
footer names each range written once, from the file's mark to the
footer without a gap, so that a group never overwrites another and no
byte a footer names is left unwritten.
- **Checked by:**
  `crates/tessera-parquet/src/write/shared/loom.rs::ranges_reserved_by_several_processes`,
  the ranges that processes reserve in the orders loom explores;
  `crates/tessera-parquet/src/write/shared/proofs.rs::a_reservation_never_wraps_or_passes_the_limit`
  and
  `crates/tessera-parquet/src/write/merge/proofs.rs::an_offset_moves_inside_its_range_or_is_refused`,
  a range and a moved offset for any value;
  `crates/tessera-parquet/src/write/merge/tests.rs::ranges_that_do_not_cover_the_file_are_refused`,
  the merger's check of the ranges on every copy

## Forecast

- **`TO STDOUT`, the protocol of `COPY`.** The module's C side that
  sends the writer's bytes; not the writer, the receiver or the rules
  of the core.
- **Another codec, such as zstd.** The list of the option, the
  writer's properties and the reader's decompression, together; not
  the hook or the receiver.
- **More types, such as `numeric` into decimals.** `datum-arrow`'s
  plans, and the receiver's columns where the form of a value is new;
  not the hook or the writer's file.
- **Batches straight from Tessera's nodes.** A receiver of batches
  beside the receiver of rows; the writer's entry points as they are.
- **Options of the writer, such as the size of a group.** The hook's
  options and the writer's properties; not the receiver.
- **`COPY ... FROM` a Parquet file.** The hook's choice of a statement
  and the reader's entry points; not the writer.
- **A table written by parallel workers.** The hook's planning of the
  copy's query, with Tessera's setting of its own `Gather` turned off
  by name, a nested level of settings around it; a rewrite of the
  finished plan that puts a node of the module under the core's
  `Gather`; that node in each participant, which packs rows as the
  receiver does, writes its groups' bytes into the temporary file and
  sends their descriptions; a receiver of descriptions in the backend;
  the writer's entry points, which give a group as a small file of its
  own, reserve ranges of the file in shared memory and merge the
  descriptions into one footer; not the rules of the core, the reader
  or Tessera's nodes.
