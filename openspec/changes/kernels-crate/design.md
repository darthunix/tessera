## Context

Words used below. A **batch** is a group of rows kept by columns. A
**word** is 64 rows of it, and a **mask** has a bit a row: which rows
are selected, which are not NULL. A **kernel** is a function over a
batch.

**Where the kernels are today.** `tessera-core` holds the columns
(`column.rs`, `reader.rs`), exports the masks of `relhash` again, and
holds the driver of a call in pieces (`pieces.rs`). `tessera-kernels`
holds everything else, in three layers that no boundary marks: kernels
of any engine, PostgreSQL's kernels, and the work of Tessera's nodes.

**The trial.** On 2026-12-15 the cut was made in a scratch copy of
`main` (35f4b63a), step by step, on an Apple M5 Pro. The C library was
built after each step with one codegen unit, and the instructions of its
636 functions that name Tessera were counted:

- **The files moved.** `source::map_rows`, `source::Unary` and nothing
  else became public; `tessera-capi` and `tessera-parquet` compiled as
  they were, and the same 621 Rust tests passed. No count changed.
- **The bytes of `numeric` left `decimal`.** Through `Decimal::new`,
  which checks what their reader has checked, 25 functions changed their
  length, some longer. Through a constructor that trusts its caller, no
  count changed.
- **The states of a record left `decimal`.** No count changed.

The tests of `decimal` were not moved for the last two steps; the
libraries and the tools compiled.

Beside the counts, six functions hold other instructions: five build or
tell apart `anyhow` errors, by a number that hangs on the crate's name,
and one lists its rare paths in another order. `decimal::read_long` and
`Decimal::write` have new names. Built for x86-64, the first and the
last state of the trial keep every count too, but for two instructions
that pad a function after its return. Nothing was timed.

## Goals / Non-Goals

**Goals:**

- Another engine takes the filters, the arithmetic, the sums, the sets,
  decimals and strings as one crate, without PostgreSQL's formats.
- Tessera keeps one copy of each kernel, its names and its machine code.

**Non-Goals:**

- A new kernel, a new form of an error or of a call.
- Publishing, and any promise of a stable API before that.

## Decisions of the maintainer

Approved on 2026-12-15: the proposal; the name `relkernels`, a pair to
`relhash` and `relspill`; and one crate, not several smaller ones.

## Decisions

### The whole

```
 tessera-capi          tessera-parquet         another engine
      |                       |                      |
 tessera-kernels              |                      |
   numeric   bytes of numeric |                      |
   decimal   states of records|                      |
   error     SQLSTATEs        |                      |
   float, calendar            |                      |
   accumulate, sort, ...      |                      |
      |                       |                      |
      +-----------------------+----------------------+
                              |
                         relkernels
   ColumnReader, int, set, count, cast, decimal, text, simd
                              |
                     relhash (masks), memchr
```

`tessera-core` keeps `pieces` and exports the columns and the masks
again; it stands between `tessera-kernels` and `relkernels` and is left
out of the picture.

One crate, not one for integers, one for decimals and one for strings:
they share the columns and the loops, and `memchr` is all a user of
fewer would save.

### What goes and what stays

Was: the three layers in `tessera-kernels`. Will be: the first layer in
`relkernels`, the others where they are. Four choices at the edge:

- **`smallint` goes**, though it computes int2 in lanes of int4 as
  PostgreSQL's functions need it: left behind, it would need the private
  generic kernels of `int/` made public.
- **`float` and `calendar` stay**: their errors and their calendar are
  PostgreSQL's. They use the loop `source::map_rows`, which becomes
  public for them, for results that are `Copy`: after a failed row
  nothing tells which results of its word were written, so one that owns
  memory would leak.
- **The batch function `decimal::read` goes**: it splits decimals of any
  source into values and scales, and knows no bytes.
- **Results that follow PostgreSQL where engines differ go**, such as
  the last of equal decimals as an extreme: their text says so, and an
  engine that needs another result sees it before it calls.

### The bytes of `numeric`

Was: `Decimal::read`, `Decimal::write`, `Special::read` and the check
that the machine is little-endian, in `decimal`. Will be: a module
`numeric` of `tessera-kernels`, with functions `read`, `write` and
`special`, as a type of another crate takes no new methods. It stays
beside `varlena`, the headers of PostgreSQL's values, with the feature
`network-varlena` of both: the new crate reads no header and has no
feature.

`read` makes a decimal through a new public constructor,
`Decimal::trusted`, for a value and a scale its caller has checked. It
is safe code, checks them in a build with debug assertions, and says
that a wrong value makes wrong answers, as `KeySet::new` does with keys
out of order. Refused: `Decimal::new` there, which checks twice and
lengthened nine functions of the trial.

### The states a record keeps

Was: `decimal` holds `SumState`, `Partial`, `Partials` and
`merge_partials`, and `ExtremeValue`, `ExtremeState` and `Offer`: words
of a record of Tessera's hash table, with an address of the node's own
memory among them. Will be: a file of `tessera-kernels` for them,
`decimal_state.rs`, and a module `decimal` there that exports them and
the crate's `decimal` together, so that no path changes. `Sum`, the
running sum of a column, goes to the crate. The private loop over words
that both use, eight lines, is copied: written out in `merge_partials`,
it made a function an instruction longer.

### The SQLSTATEs

Was: `ArithmeticError::sqlstate` and `TextError::sqlstate`, which the
trait `SqlError` of `tessera-kernels` calls. Will be: the codes in the
implementations of `SqlError`. The errors keep their texts.

### The tests

The moved tests and proofs go along. They take their strategies, the
ways to draw values and masks, from `tessera-testing`, as the tests of
`tessera-kernels` and `tessera-capi` do. It stays a dev-dependency by
its path, which packing leaves out: the packed crate builds alone, and
its tests run in the repository. Refused: a copy in the crate, as
`relspill` made of two helpers, since these tests use nearly all of the
236 lines, and two copies of a strategy drift apart.

### LIKE for the Parquet reader

Was: `tessera-parquet` depends on `tessera-kernels` for `Like`. Will be:
it depends on `relkernels`, and CI's list of its dependencies names
that. Its feature `network-varlena` then turns on nothing of another
crate: the headers it writes are its own. The sentence of the contract
that allows the exception ends by its own words. It leaves the contract
in a pull request of its own, as a rule's words change only there.

### After this change

What another engine would gain by, each with what the reviews of this
proposal found. The close writes them into the roadmap as one entry that
waits for the prototype in Tarantool.

- **An error in one word without memory**, as `relhash`'s, in place of
  `anyhow`. It reaches the signatures of `ColumnReader`, both readers of
  `tessera-capi`, and the classes of errors in `tessera-kernels`, some
  of which still meet `ArithmeticError` directly. The counters refuse
  two revisions whose manifests differ, so `anyhow` leaves the manifest
  in a commit of its own.
- **Loops for a function of one row.** `map_rows` is public with this
  change and returns an `anyhow` error. With an error of the crate it
  needs two types, the function's and the call's: with one, the
  functions of `float` and `calendar` do not compile. The loop that
  keeps rows is private in `float` and turns its arguments into `f64`.
- **The first among equal decimals** as an extreme. Tarantool keeps the
  first, PostgreSQL the last.
- **A sum of int8**: the crate has none over a column of integers; a
  caller goes through `decimal::sum_terms`.

### The text of the public items

Was: some limits of a call are known only in Tessera. Will be: the items
say them, and no check is added to a loop.

- A sum of int4 holds for at most 2^31 rows, and the lengths and places
  of a string are numbers of 32 bits.
- The slot of a NULL row in an output holds no value to read: the
  kernels of whole words leave some of them unwritten. `kernels.h`
  promised an initialized placeholder there; it says now that a buffer a
  kernel reads next is zeroed when it is allocated, as Tessera's are.
  Not chosen: a zero written by the kernel, which the counts refused. On
  an Apple M5 Pro, over 1024 rows, a word of zeros ahead of the lanes
  done one by one (int8's `*`, `/` and `%`, int4's `/` and `%`) cost
  nothing without NULLs, but took a column of NULLs alone from 0.25 to
  0.5 cycles a row, and one half of NULLs with a tenth of its rows
  selected from 0.4 to 0.6; writing the NULL rows alone cost such a
  column of NULLs six times its cycles.
- The hashes a call takes are initialized, to any contents, as the Rust
  slice made of them asks; `kernels.h` asked nothing. Three buffers of
  the nodes are zeroed when they are allocated, as the others were.
- `Terms::fold_decimals` hands over its rows in their order, as
  Tessera's sources do: the last of equal decimals rests on it.
- An extreme may ask `Terms` for a row twice, so a source gives the same
  term each time; and when a source breaks its rules, words of `rest`
  before the fault may have changed.

### What we do not do

- **Rename `bpchar` and `WordBlock::Datum`.** Their layouts and rules
  are any engine's; only the words are PostgreSQL's, and they reach into
  every reader.
- **Promise that a caller's source is long enough.** The sources of
  decimals and strings have no count of rows to check.

## Measurement plan

Nothing is timed: the machine code is the evidence. For AArch64 and
x86-64, `tessera-bench --disasm` over every program, `sort` and
`table_passes` among them, and `--module kernels`, the base against each
commit of section 2 that moves code. Accepted: the same instructions,
but for the differences the trial names. A hot loop that changes is
measured as `docs/measuring.md` says, or the step is made another way.

## Risks / Trade-offs

- **The order with `whole-word-decisions`.** Both edit the drivers of
  the integer kernels. A move between two of its pull requests is a
  rename that git follows; its commands and paths are edited by hand.
- **The crate's API is not what another engine would draw.** It is
  Tessera's, with `anyhow` in it. The crate may break until it is
  published.

## Steps

1. The crate, with its checks, and the Parquet reader on it: one pull
   request, so that no state of `main` breaks the crate's contract.
2. The sentence of `parquet-fdw`'s contract: a pull request of contracts
   and designs alone.
3. The close.

## Files

- `crates/relkernels/`: the crate
- `crates/tessera-core/src/lib.rs`, `crates/tessera-kernels/src/lib.rs`:
  the names exported again
- `crates/tessera-kernels/src/numeric.rs`,
  `crates/tessera-kernels/src/decimal_state.rs`,
  `crates/tessera-kernels/src/error.rs`: the bytes, the states and the
  codes that stay
- `crates/tessera-capi/src/c/decimal.rs`,
  `crates/tessera-capi/tests/decimal.rs`: the users of the bytes
- `crates/tessera-parquet/src/clause.rs`: LIKE from the crate
- `tools/tessera-bench/src/disasm.rs`,
  `tools/tessera-bench/src/main.rs`: the listings across a renamed crate
- `.github/workflows/ci.yml`, `.github/workflows/mutants.yml`,
  `.cargo/mutants.toml`, `.cargo/mutants-avx2.toml`,
  `.github/valgrind.supp`, `crates/tessera-parquet/fuzz/Cargo.lock`: the
  checks that name the crates

## Tests

- `crates/relkernels/tests/`: the tests of the moved kernels, through
  the public API, over readers with and without whole words.
- `crates/tessera-kernels/tests/`: the bytes of `numeric` and the states
  of a record, from the tests of `decimal`.
