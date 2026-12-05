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
- **Checked by:** pending

### The core's rules checked against the core
Each rule of the core's `COPY TO` that the module keeps for itself,
the rights, the paths, the kinds of relation and query and the columns
of a table, has a scenario that runs the same statement through the
core's own `COPY` in another format and compares the outcome, so that a
core that changes a rule fails the suite instead of drifting from it.
- **Checked by:** pending

### A target whole or as it was
No target is replaced by a file that is not whole, and no statement
that ends with an error or a cancel leaves a temporary file, so that a
reader of the target never sees half a file.
- **Checked by:** pending

### What it writes, the wrapper reads
Every type and codec the writer writes, the wrapper reads back into
the same type and value, so that a file Tessera writes is never one
Tessera refuses.
- **Checked by:** pending

### No file touched from Rust
The writer does no input or output and calls no function of
PostgreSQL; the module does every operation on files through
PostgreSQL's functions of files, so that their errors, rights and
descriptors are PostgreSQL's, and an error never unwinds through a Rust
frame.
- **Checked by:** pending

### Nothing left after a failure
Every object of the writer and the temporary file are released when
the transaction or subtransaction that made them aborts, or the backend
exits, whatever step failed, so that a failed, cancelled or ended
`COPY` leaves no temporary file and no memory behind.
- **Checked by:** pending

### Memory bounded by a group, a portion and the footer
Beside the footer's metadata, which grows with the pages written, the
writer holds what the limits of a group of rows and of a portion
bound, whatever the count of rows, so that a `COPY` of any table runs
in a memory that only its footer makes grow.
- **Checked by:** pending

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
