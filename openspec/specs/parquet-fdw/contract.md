# parquet-fdw: the architecture contract

The Parquet wrapper is a module apart from Tessera: a foreign data
wrapper, a source of the source registry and a batch node, over a
reader of the files in Rust. These rules keep it a module of another
extension, keep its rows the same whichever path reads them, and keep
the reader's memory and errors inside PostgreSQL's rules. Each rule
says what must not happen and why; how the code is laid out is left to
the work.

## Rules

### Only the public C API
The module builds against Tessera's installed headers and runtime
library and its own reader alone, and reads no private structure of
the bridge, the runtime or the nodes, so that it can be built, shipped
and loaded as a module of another extension would be. The one crate of
Tessera the reader links is `tessera-kernels`, for the pattern of LIKE
alone, so that the source and `TessFilter` match a string by one rule,
until that pattern moves to a crate meant for use outside Tessera.
- **Checked by:**
  `test/installed/Makefile::installcheck-parquet`, the module built
  from copies against the installed headers and runtime library;
  `.github/workflows/ci.yml::cargo tree --locked -p tessera-parquet`,
  the crates of the workspace the reader depends on, `datum-arrow`, a
  crate meant for use outside Tessera, and `tessera-kernels`, and its
  one use of `tessera-kernels`, the pattern of LIKE

### The same rows by every path
A query that ends without an error returns the same rows by the
wrapper's rows, the source's batches and a parallel plan of either,
since one reader and one making of values serve them all, so that the
plan the planner chooses never changes a result.
- **Checked by:**
  `test/sql/parquet.sql::-- spec: parquet-fdw/Batch parents over the source`
  and `test/sql/parquet.sql::-- spec: parquet-fdw/Every mapping of the list`,
  the source's batches against the wrapper's rows and a heap table;
  `test/sql/parquet.sql::-- spec: parquet-fdw/One file in parallel`,
  a parallel plan of either against the serial one;
  `.github/workflows/ci.yml::cargo run --release --locked -p
  tessera-crosscheck`, random queries over a Parquet twin with Tessera
  on against its heap table with Tessera off

### No text unchecked by its column's rule
No value of a `text` or `varchar` column reaches a query without the
check its column's read plan asks, whatever path made it, so that a
string that is not UTF-8 never becomes a value of a column that
promised to check it.
- **Checked by:**
  `test/sql/parquet.sql::-- spec: parquet-fdw/Bytes checked when they
  become values` and
  `test/sql/parquet.sql::-- spec: parquet-fdw/The length of a varchar`,
  the wrapper's rows and the source's values;
  `crates/tessera-parquet/src/c/tests.rs::the_cheaper_check_is_the_plan_s_row_by_row`,
  the bytes form against each value's check;
  `test/sql/parquet.sql::-- contract: parquet-fdw/text checked by
  ANALYZE`, the sample of `ANALYZE`

### No page decoded outside its buffers
No page of a file, valid, damaged or written to harm, makes the
reader's decoder of Snappy read or write outside the page or its
output, so that such a file fails its query with an error and never
corrupts the memory of a backend.
- **Checked by:**
  `crates/tessera-parquet/src/snappy/proofs.rs::a_turn_of_the_fast_loop_stays_in_its_buffers`
  and
  `crates/tessera-parquet/src/snappy/proofs.rs::the_copy_of_a_pattern_writes_its_64_bytes_only`,
  Kani's proofs of a turn of the fast loop from every state its guard
  admits, over any bytes;
  `crates/tessera-parquet/fuzz/fuzz_targets/snappy.rs::fuzz_target!`,
  any bytes against snap's decoder under AddressSanitizer;
  `.github/workflows/ci.yml::cargo miri test --locked -p
  tessera-parquet --lib snappy`, the decoder's tests under Miri

### No Rust frame under an error
Every call into the reader returns before PostgreSQL raises an error
about it, so that an error's unwinding never crosses a Rust frame.
- **Checked by:** agent review — list every call from C into the
  reader and every callback the reader makes into C; a call during
  which PostgreSQL may raise an error, or a callback that may, fails
  the rule

### The reader's memory is the query's
Every object of the reader that the module holds is freed when the
memory context that owns it is reset or deleted, after an error too,
so that a failed or cancelled query leaves no file open and no memory
behind; the one exception is the backend's cache of footers, bounded
by its count of files and owned by the module for the backend's life.
- **Checked by:** agent review — list every object of the reader the C
  side holds, with the memory context whose reset frees it; one freed
  only on a path an error skips fails the rule

## Forecast

- **A string's bytes in another place of the reader's arrays.** Such
  as the views a string's bytes are read through: the reader's windows,
  the bytes form the reader of groups makes and its C entry, and the
  clauses, which read the reader's arrays; not the node's batches or
  the wrapper.
- **Another decompression of pages.** Such as another codec, beside the
  reader's decoder of Snappy: a module of the reader and its page
  reader's choice by a chunk's compression; not the windows, the
  clauses or the node.
- **Another format of files, such as Arrow's own.** A reader of its own
  and its module, which take the node's pattern; not this module.
- **Another way of reading a file's bytes.** Such as a buffer over
  the reads of page headers, reads ahead of a window, or a cache of
  pages: the shared file's readers and its count of reads; not the page
  reader, the windows, the clauses or the node.
- **Files in an object store.** The reader's input and the option of
  files; not the node, the clauses or the parallel handout.
- **Page indexes and Bloom filters of a file.** The reader and the
  skipping of groups and pages; not the wrapper's options.
- **More types, such as decimals into `numeric`.** `datum-arrow`'s
  plans, the mapping of columns and the making of values; not the
  clauses already checked.
- **Another way the node keeps a batch's values.** Such as values
  given from the window's arrays without a copy, or arrays kept in
  another way: the node's batch, its asks and what it clears at each
  batch, and the C entries of the reader of groups that write a
  column's rows; not the windows' reading, the clauses or the
  wrapper.
- **When a column's reader is built anew, and what the pass over the
  clauses reads.** Such as a forward reader kept over a gap, or the
  clauses checked a clause at a time over a group: the reader's windows,
  the reader of groups, which keeps a column's reader and its window,
  the node's pass over the clauses and the scan's making of a reader
  for the pass; not the page reader, the making of values, the node's
  batches, the wrapper's rows or `ANALYZE`.
- **A writer of Parquet files beside the reader.** Such as `COPY` to a
  Parquet file: the module's `_PG_init`, which installs a hook and
  registers the writer's nodes, its Makefile, and the crate's modules
  and C entry points of a writer, in modules of their own beside the
  reader's; the reader and the writer share only the crate's errors,
  its guard of panics at the C boundary and the mapping of
  `datum-arrow`, and the build of one library preloaded once; not the
  reader, the windows, the clauses, the node or the wrapper.
- **The reader's work for an ask of a column's rows.** Such as the
  memory an ask reuses, or another way to find the rows asked among
  the rows a window holds: the reader of groups and its C entries; not
  the node, the windows' reading or the clauses.
