## Why

A **kernel** is a function of Tessera that works over a batch, a group
of rows kept by columns: it filters, adds, compares or sums a column.
Most of Tessera's kernels follow the rules of any SQL engine, yet no
other engine can take them alone. On 2026-12-15 the maintainer asked how
to shape them so that another engine can use as much of the code as
possible. The first is the SQL of Tarantool, a database in C, which
plans batches of 64 rows. Three things stand in the way today:

- **No boundary.** The kernels live in `tessera-kernels`, beside the
  sort, the keys of a grouping, and PostgreSQL's calendar and floats. It
  pulls in the spill and is not meant for use outside Tessera. About
  12,000 lines of it and of `tessera-core` need only the masks of rows
  of `relhash`, the search of bytes of `memchr`, and `anyhow`.
- **PostgreSQL's formats sit inside neutral arithmetic.** The decimal of
  18 digits also reads and writes the bytes of PostgreSQL's `numeric`,
  its module holds the words in which a record of Tessera's hash table
  keeps a sum, and the errors of the arithmetic name SQLSTATEs,
  PostgreSQL's error codes.
- **An exception waits for such a crate.** The contract of `parquet-fdw`
  lets the reader of Parquet files link one crate of Tessera,
  `tessera-kernels`, for the pattern of LIKE alone, "until that pattern
  moves to a crate meant for use outside Tessera".

A trial on 2026-12-15 made the cut in a scratch copy. No kernel in the C
library changed its count of instructions, on AArch64 or on x86-64.

## What Changes

- A new crate, `relkernels`, meant for use outside Tessera as `relhash`
  and `relspill` are: the columns a kernel reads, and the kernels of
  integers, sets of constants, counts, casts, decimals and strings.
- Three things stay in Tessera, in `tessera-kernels`: the bytes of
  `numeric`, the states of decimals that a record keeps, and the
  SQLSTATEs.
- `tessera-core` and `tessera-kernels` export the moved items again, so
  that their users keep the paths they have.
- The Parquet reader takes LIKE from the new crate, and the exception
  leaves the contract of `parquet-fdw`.
- Nothing changes in the C API, in a format, in what SQL sees, or in the
  instructions of a kernel.

Not in this change: an error without `anyhow`, public loops for a
caller's own function, and the choice of the first among equal decimals.
Only another engine gains by them, so the prototype in Tarantool decides
which of them it wants; the design says what is known of each. Nor does
the change publish the crate on crates.io.

## Capabilities

### New Capabilities

- `relkernels`: the crate of its own, columns of the caller's form, and
  calls refused.

### Modified Capabilities

None. The rule "Only the public C API" in the contract of `parquet-fdw`
loses its exception; no requirement changes.

## Impact

- Code: a new `crates/relkernels`, from `column.rs`, `reader.rs` and
  `check_rows` of `tessera-core`, and from `int/`, `int32/`, `int64/`,
  `simd/`, `ops.rs`, `set.rs`, `cast.rs`, `count.rs`, `source.rs`,
  `smallint.rs`, `decimal.rs` and `text.rs` of `tessera-kernels`, with
  their tests and proofs. In `tessera-capi`, `src/c/decimal.rs` and
  `tests/decimal.rs` alone change, where they read and write `numeric`.
- C API, settings, SQL suites: none change.
- Tools: `tessera-bench --disasm` compares functions across a renamed
  crate.
- CI: a job of the crate alone, and its place in the jobs of the proofs,
  the mutants and Valgrind.
- Open changes: `whole-word-decisions` edits the same files, so the move
  reaches `main` between its pull requests and updates its paths and the
  crate it names. `bounded-rust-calls` edits `pieces.rs` and the sort,
  which stay where they are.
- Roadmap: takes up the "Not placed" item "The pattern of LIKE in a
  crate meant for use outside Tessera", on which
  `parquet-pattern-clauses` builds.
