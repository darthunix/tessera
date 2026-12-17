# relkernels: how it is built

A **batch** is a group of rows kept by columns. A **kernel** is a
function over a batch: it filters, adds, compares or sums a column. A
**word** is 64 rows of a batch, and a **mask** has a bit a row: which
rows are selected, which are not NULL. The crate `relkernels` holds the
kernels that more than one SQL engine can use: integers, sets of
constants, counts, casts, decimals and strings.

The crate's page ([README](../../../crates/relkernels/README.md)) shows
it at work, and the text of each item holds its rules and limits. The
spec says what the crate promises ([spec.md](spec.md)), and the contract
what its code must keep ([contract.md](contract.md)). This page says how
the crate is built and why. How a word is taken whole by vector code is
told where the code is, in `crates/relkernels/src/simd/mod.rs`, and what
the kernels give to C in [docs/kernels.md](../../../docs/kernels.md).

## The problem

Most kernels of a batch executor follow the rules of any SQL engine, yet
an engine's own code ties them to its formats: the bytes of its decimal,
the records of its hash table, its error codes. Another engine then
takes them with all of that, or writes them again.

## Goals and what they cost

- **Any engine takes the crate as it is.** It knows no storage format,
  no record and no error code of an engine. The cost: what PostgreSQL
  adds to a kernel lives in another crate, `tessera-kernels`, and some
  values pass a border of crates on their way.
- **One copy of each kernel.** Tessera uses the same functions as
  another engine, with no second set to keep in step. The cost: a change
  another engine asks for is judged by Tessera's loops too.
- **No cost to Tessera.** A hot loop compiles as it would inside
  Tessera. The cost: the crate's API has the shape that Tessera's loops
  need, not one drawn for a newcomer.

## The whole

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
                 relhash (masks), memchr, anyhow
```

`tessera-core` and `tessera-kernels` export the crate's items again, so
that Tessera's code names them by one path; `tessera-core` is left out
of the picture. The Parquet reader takes one item of the crate, the
pattern of LIKE, so that a file's scan and `TessFilter` match a string
by one rule.

It is one crate, not one for integers, one for decimals and one for
strings: they share the columns and the loops, and `memchr` is all that
a user of fewer would save.

## What is here and what is not

The line between the crate and an engine: arithmetic over values is
here, and how an engine stores a value, keeps it in a record or reports
its error is not. Where that line needs a choice:

- **`smallint` is here**, though it computes int2 in lanes of int4 as
  PostgreSQL's functions need it: elsewhere it would need the private
  generic kernels of `int/` made public.
- **Floats and the calendar are not**: their errors and their calendar
  are PostgreSQL's. They use the crate's loop `source::map_rows`, which
  is public for such functions of one row. Its results are `Copy`: after
  a failed row nothing tells which results of its word were written, so
  a result that owns memory would leak.
- **The bytes of `numeric` are not.** `decimal` computes with an `i64`
  and a scale; `tessera-kernels` reads and writes PostgreSQL's bytes of
  it, and knows the headers of PostgreSQL's values. They are functions
  of its module `numeric`, as a type of another crate takes no new
  methods. Its reader makes a
  decimal through `Decimal::trusted`, for a value and a scale it has
  checked: safe code, which checks them in a build with debug
  assertions and says that a wrong value makes wrong answers. Refused:
  `Decimal::new` there, which checks twice and made nine functions of
  Tessera longer.
- **The states a record keeps are not**: the words in which a record of
  Tessera's hash table holds a sum or an extreme. `Sum`, the running sum
  of a column, is here. The loop over words that both need, eight lines,
  is private and copied. Written out in `merge_partials`, the one
  function of the states that uses it, it compiled an instruction
  longer.
- **Error codes are not.** The crate's errors are types with a text;
  Tessera gives each its SQLSTATE.
- **A result that follows PostgreSQL where engines differ is here**,
  such as the last of equal decimals as an extreme. Its text says so, so
  that another engine sees it before it calls.

## The caller's columns

A kernel of integers reads a column through
[`ColumnReader`](../../../crates/relkernels/src/reader.rs), which the
caller implements over its own storage. One value a row is enough; a
column that keeps a word of values in an array hands it over whole, and
vector code can take it, where the machine has it and enough rows of the
word are selected. Decimals and strings come through small traits of
their own. A row the crate does not take, such as a string the caller
cannot give in place, is left to the caller: most calls set its bit in a
mask of such rows, and `decimal::read` leaves it out of the mask of rows
it took. So a new form of a column is the caller's code, and no kernel
changes.

The sources of decimals and of strings have no count of rows to check:
the crate does not promise to notice a source that is too short.

## What a call leaves in its outputs

- **The slot of a NULL row holds no value to read.** The kernels of
  whole words leave some of them unwritten, so a buffer that a kernel
  reads next is zeroed when it is allocated, as Tessera's are. Refused:
  a zero written by the kernel. On an Apple M5 Pro, over 1024 rows, a
  word of zeros ahead of the lanes done one by one, for int8's `*`, `/`
  and `%` and int4's `/` and `%`, cost nothing without NULLs, but took a
  column of NULLs alone from 0.25 to 0.5 cycles a row, and one half of
  NULLs with a tenth of its rows selected from 0.4 to 0.6. Writing the
  NULL rows alone cost such a column of NULLs six times its cycles.
- **The hashes a call takes are initialized**, as a Rust slice of them
  asks: to any contents for the first key, and to the hashes of the keys
  before it for a further one.
- **After an error the results are the caller's to discard**, but for a
  call refused for its counts of rows, which changes nothing.

## What we decided not to do

- **Rename `bpchar` and `WordBlock::Datum`.** A `Datum` word is a value
  in 64 bits, which any engine may use; `bpchar` is `char(n)`, whose
  trailing spaces do not count in PostgreSQL, as its text says. The
  words are PostgreSQL's, and a new name would reach into every reader.
- **A copy of the strategies of the tests.** The tests draw values and
  masks from `tessera-testing`, a dependency of the tests by its path,
  which packing leaves out: the packed crate builds alone, and its tests
  run in the repository. They use nearly all of its 236 lines, and two
  copies of a strategy would drift apart.
- **Publishing on crates.io**, and with it a promise of a stable API.
  `publish = true` marks the crate's public API, the surface its rules
  and checks keep.

## Files

- **`crates/relkernels/Cargo.toml`**, **`crates/relkernels/README.md`**:
  the crate, and its page with an example.
- **`crates/relkernels/src/lib.rs`**: the crate's root, the rules of
  masks and errors, the bound of whole words.
- **`crates/relkernels/src/column.rs`**,
  **`crates/relkernels/src/reader.rs`**: the columns a kernel reads.
- **`crates/relkernels/src/int/`**, **`crates/relkernels/src/int32/`**,
  **`crates/relkernels/src/int64/`**,
  **`crates/relkernels/src/smallint.rs`**,
  **`crates/relkernels/src/ops.rs`**: the integers, their drivers shared
  by the widths, and their operations and errors.
- **`crates/relkernels/src/set.rs`**,
  **`crates/relkernels/src/count.rs`**,
  **`crates/relkernels/src/cast.rs`**: the sets, the count, the casts.
- **`crates/relkernels/src/decimal.rs`**,
  **`crates/relkernels/src/text.rs`**: decimals and strings.
- **`crates/relkernels/src/source.rs`**: the loop over a function of one
  row.
- **`crates/relkernels/src/simd/`**: the vector code, NEON and AVX2.
- **`crates/tessera-core/src/lib.rs`**,
  **`crates/tessera-kernels/src/lib.rs`**: the names exported again.
- **`crates/tessera-kernels/src/numeric.rs`**,
  **`crates/tessera-kernels/src/decimal_state.rs`**,
  **`crates/tessera-kernels/src/error.rs`**: the bytes, the states and
  the codes that are PostgreSQL's or Tessera's.
- **`openspec/specs/relkernels/public-api.txt`**: the snapshot of the
  public API, which CI compares.

## Tests

- `crates/relkernels/tests/`: the kernels through the public API,
  against a model of one row at a time, over columns with whole words
  and without.
- The tests beside the modules of `simd`, `set` and the others: the
  private loops, on the machine's vector code.
- `crates/relkernels/src/reader/proofs.rs`,
  `crates/relkernels/src/decimal/proofs.rs`,
  `crates/relkernels/src/int32/divisor/proofs.rs`,
  `crates/relkernels/src/int64/divisor/proofs.rs`,
  `crates/relkernels/src/text/proofs.rs`: the proofs by Kani, a model
  checker, as [docs/kernels.md](../../../docs/kernels.md) tells.
- CI's job "relkernels alone": the crate's tests as the only package,
  its documentation, its packing, its dependencies and its public API.
- `tessera-bench --disasm`, over every program and with `--module
  kernels`: the machine code of Tessera's loops through the crate, which
  the contract's rule "No cost to Tessera" reads.
