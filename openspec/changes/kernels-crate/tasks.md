## 0. How the work goes

Every task is one commit on the branch `kernels-crate`, but the opening
of a pull request, which is a step of the work. The design's "Steps"
says how the sections reach `main`. No code is written before the
maintainer approves the proposal, and section 2 opens its pull request
when none of `whole-word-decisions` is open.

Each commit passes `make rust-check` and
`.github/scripts/check-specs.sh`. One that changes code of the C library
passes `make && make install`, then `make installcheck`, so that the
suites load its modules and not older ones. The check named in a task
comes on top.

**"The listings"** are the runs of the design's measurement plan against
the commit before, with the functions that changed named in the commit.

## 1. The proposal

- [x] 1.1 Write the proposal, the spec, the design, the contract and the
      tasks of this change, and take Fable's and Codex's reviews until
      neither has a remark. Check: `openspec validate kernels-crate
      --strict`; `.github/scripts/check-specs.sh`
- [x] 1.2 The maintainer approves the proposal and the crate's name; the
      design records the date. Check: the design's "Decisions of the
      maintainer" names it

## 2. The crate

- [x] 2.1 `tessera-bench --disasm` takes pairs of crate names to match,
      before it filters the names, and then compares revisions whose
      manifests differ; it keeps the functions of `relhash`, `relspill`
      and `relkernels` beside Tessera's. Check: `cargo test --locked -p
      tessera-bench`
- [x] 2.2 `numeric.rs` of `tessera-kernels`, over `Decimal::trusted`,
      with its tests and its two callers in `tessera-capi`. Check: the
      listings
- [x] 2.3 The states of a record in a file of their own, with their
      tests, their half of the proofs of `decimal` and a copy of the
      loop over words. Check: the listings; the proofs of the states
- [ ] 2.4 The SQLSTATEs in `SqlError`, with the tests that name them.
      Check: the listings
- [ ] 2.5 `crates/relkernels` with the files the design names, a move of
      more than 500 lines: beside the renames only paths, visibility,
      links of the documentation and the `Copy` of the results of
      `map_rows` change. `column.rs` and `reader.rs` keep
      `forbid(unsafe_code)`. With it, the checks of the design's "Files"
      that name the crates, CI's matrix of the proofs, the paths in
      `docs/`, in the specs and in `whole-word-decisions`. Check: `git
      diff --find-renames HEAD~1`, its other hunks read one by one; the
      listings; `cargo clippy --locked` in
      `crates/tessera-parquet/fuzz`; on x86-64 Linux, the suites under
      Valgrind
- [ ] 2.6 `publish = true`; the texts of the design's "The text of the
      public items", of the items that follow PostgreSQL and of those
      that have none, with `#![deny(missing_docs)]`; the crate's page
      with an example; and CI's job "relkernels alone", as that of
      `relspill` but for the tests of the packed files: the tests, the
      documentation, the dry run of publishing with `relhash`, the list
      of dependencies, and the public API against `public-api.txt` in
      this change's folder. The spec and the contract name these checks
      and the tests. Check: each step of the job, run by hand
- [ ] 2.7 The Parquet reader takes `Like` from `relkernels`, with its
      check in `ci.yml` and the lockfile of its fuzz targets. Check:
      `cargo test --locked -p tessera-parquet`; the step of `ci.yml`
- [ ] 2.8 The mutants of the whole branch: the exclusions that name
      lines of `decimal.rs` follow their code, and code that only moved
      and shows as new gets a test or an exclusion with its reason, as
      the four `|` of disjoint bits in `numeric::write`. Check: `cargo
      mutants --in-diff` over the diff against `main`, none missed
- [ ] 2.9 Open the pull request, with the review of entry points that
      the contract of `bounded-calls` asks for code they call. Check:
      every item of its description points to a test, a command or a run

## 3. The contract of `parquet-fdw`, and the close

- [ ] 3.1 The rule "Only the public C API" without its exception, in a
      pull request of contracts and designs alone. Check:
      `.github/scripts/check-contracts.sh main` warns and passes
- [ ] 3.2 Close the change: the spec, the contract and `public-api.txt`
      to `openspec/specs/relkernels/`, with the paths that CI and the
      contract name, and with a design of the crate as it is, without
      dates and steps. The "Not placed" item on LIKE leaves the roadmap,
      `parquet-pattern-clauses` names the crate, and "After this change"
      becomes an entry. Check: `.github/scripts/check-specs.sh`
