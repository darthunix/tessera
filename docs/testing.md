# How Tessera is tested

What checks Tessera in every pull request and every night, and how to
run the tests by hand.

## The checks

- **Compared with PostgreSQL's executor.** The regression suites compare
  about a thousand queries with Tessera on and off and require the same
  rows: types and NULLs, expressions, aggregates, joins of every kind,
  spilling, parallel plans, rescans. Each node's tests also cover early
  stops, empty input and errors.
- **Random queries.** Every pull request runs 3,000 generated queries,
  plus the seeds that once found a bug, with Tessera on and off, and
  fails on any difference
  ([tessera-crosscheck](../tools/tessera-crosscheck/README.md)).
  Every night 20,000 more run with a new seed, under the sanitizers too,
  and the night fails if its queries never ran a node of Tessera, or
  one that spills or runs in workers.
  The queries mix joins of every kind, `EXISTS`, grouping, set
  operations, limits and parallel plans over data full of NULLs and
  edge values. The tool found five bugs before this gate went up, among
  them a planner crash and wrong rows from an anti join; each fix
  carries its case into the suites.
- **Continuous integration** of every pull request and every push of
  `main`: Linux on x86-64, where the vector kernels run on AVX2, and
  macOS on arm64, where they run on NEON, against PostgreSQL built with
  assertions. A branch without a pull request, or whose pull request
  conflicts with its base, runs it by hand:
  `gh workflow run ci.yml --ref <branch>`. The suites also run with
  the debug build of the Rust kernels. They run under
  AddressSanitizer and UndefinedBehaviorSanitizer, with PostgreSQL
  patched so that ASan sees each palloc'd chunk and not only the memory
  contexts' blocks, and with the Rust libraries built with ASan too.
  Those runs measure the coverage of Tessera's C and Rust. They fail
  on a dangerous site that neither reaches, unless a list gives the
  reason: an entry point of the Rust libraries, a slice made from a
  pointer, a reset of a memory context. Valgrind's Memcheck runs the
  suites too, all but ASan's suites of errors and the longest, and
  fails where a branch or a spill file takes a byte that nothing
  wrote, which ASan does not see. A suite raises an error at each
  boundary of a batch of a plan in turn. Every night the past faults
  of memory come back as patches the sanitizers must report, and the
  suites run again under them with a `work_mem` of 64 kB, a gather
  above every plan, and the catalog's caches dropped. Tessera's C
  builds with warnings as errors.
- **Rust kernels** carry property tests, a loom model of the shared hash
  table's concurrent protocol, and Miri over the tests of their unsafe
  code, all in CI. Outside tests, clippy refuses `unwrap`, `expect` and
  `panic!`, and the boundary with C turns a panic into an error.
  [cargo-mutants](https://mutants.rs) checks that the tests notice a
  change to the lines a pull request touches in the Rust crates.
- **Proofs and fuzzing.** Kani proves bounded properties of the Rust
  crates, over a hundred of them, in CI: that a reference the hash table
  checks names a record inside its chunk, that a reservation of a
  file's range never wraps or passes its limit, that dates and times
  convert exactly within PostgreSQL's range. Fuzz targets of `cargo
  fuzz` feed random bytes to the regular-expression engine, the hash
  table, the spill format and the Snappy decoder, twenty minutes each
  every night.

## Running the tests

Run the regression suites against a running server, or in a temporary
instance as [CONTRIBUTING.md](../CONTRIBUTING.md) shows. The temporary
instance runs without autovacuum (`test/regress.conf`), since a vacuum
or an analyze it starts in the middle of a suite can change the suite's
plans; on a server of one's own, turn it off too, or expect a plan to
differ now and then:

```sh
make installcheck
```

On Greengage the same command runs the suites of `test/greengage` on a
running cluster ([greengage.md](greengage.md#testing)).

The Rust libraries build and test without PostgreSQL:

```sh
make rust-check    # formatting, Clippy, debug and release tests
cargo doc --workspace --no-deps --open
```

Property tests (proptest, with the strategies of
`crates/tessera-testing`) draw new cases on every run;
`PROPTEST_CASES=10000` runs more of them and `PROPTEST_RNG_SEED=<n>`
repeats one run. A failing case shrinks to a small one and is kept,
committed so that every later run replays it first: in `<test
file>.proptest-regressions` beside the test, or under the crate's
`proptest-regressions/`.
