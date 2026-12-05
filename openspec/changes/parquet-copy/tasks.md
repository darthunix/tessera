# Tasks

## 0. How the work goes

Every task is one commit on the branch `parquet-copy`, in the worktree
`~/git/tessera-copy`. No code is written before the maintainer approves
the proposal. The change reaches `main` in one pull request that holds
the proposal with its implementation and counts, opened when the
maintainer says so; a second pull request closes the change.

Each commit passes `make rust-check` and
`.github/scripts/check-specs.sh`. A commit that changes C passes `make
&& make install` and then `make installcheck
EXTRA_REGRESS_OPTS="--temp-instance=..."` on a PostgreSQL master built
with assertions and injection points, as
`.github/scripts/build-postgres.sh` builds it; below, `make
installcheck` names that sequence. The check a task names comes on
top. A commit past 500 lines of production code says why in its
message.

The words used below:

- **"The proofs"**: `cargo kani -p tessera-parquet` with the harness
  timeout of the crate's line in CI's job `kani`: every harness
  passing, every `kani::cover` satisfied, and each check the proofs
  guard, broken by hand, failing them.
- **"Miri"**: `cargo +nightly miri test --locked -p tessera-parquet
  --lib c::tests`, the filter CI's job uses, over the writer's tests
  of entry points beside the reader's.
- **"The three cores"**: `make installcheck` on PostgreSQL master, 19
  and 18, at the revisions `.github/postgres.env` names, before the
  pull request is pushed: the hook reads interfaces of the core.
- **"The counts"**: the runs of the design's measurement plan, on an
  idle machine that the maintainer confirms first, the release build
  installed, each run within five minutes.

## 1. The proposal

- [x] 1.1 Write the proposal, the spec, the design, the contract and
      the tasks of this change, and take Codex's and Fable's reviews
      until neither has a remark. Check: `openspec validate
      parquet-copy --strict`; `.github/scripts/check-specs.sh`
- [x] 1.2 The maintainer approves the proposal; the design records the
      date. Check: the design's "Decisions of the maintainer" names it
- [x] 1.3 The forecast of `parquet-fdw`'s contract gains a writer
      beside the reader in the same module and crate, and the roadmap
      an entry for simplifying the module, naming the boundary the
      writer crosses: `_PG_init` and the crate's C entry points. The
      accepted bound of one unit of a Parquet file in the spec and the
      design of the open change `bounded-rust-calls` becomes "read or
      written", or, if that change has closed by then, a MODIFIED
      requirement of `bounded-calls` in this change's delta. Check:
      `.github/scripts/check-specs.sh`

## 2. The writer in Rust

- [x] 2.1 The module `write` of `crates/tessera-parquet`: a writer of a
      schema from the columns' types, modifiers and names, refusing two
      equal names and none, with `datum-arrow`'s write plans, the
      checked `Utf8` arrays and the refusal of a zero byte,
      `ArrowWriter` into a buffer of its own, the flush at 64 MiB of
      the larger of `memory_size` and `in_progress_size`, the codecs
      `snappy` and `uncompressed`, and the group past the 32,768th as
      `54000`. Its tests: a property test of
      the round trip of every type of the spec, `NULL`s and edges, the
      last time a file holds and the one after, through the crate's own
      reader; the marks of the footer; groups by rows, by memory and
      past the last, with groups made small for the test, and a portion
      that crosses the count of rows of a group with a large last value;
      the codecs and the statistics of chunks of `NULL`s, of `NaN`, of
      booleans and of a `bytea` all `0xFF`, and a column index for
      integers but none for strings; an empty input; each refusal
      and each error. Check: `make rust-check`
- [x] 2.2 The writer's C entry points in `src/c.rs` and
      `parquet/tessera_parquet_writer.h`, with the reader's statuses,
      the index of a failing column beside them, and caught panics;
      their lines in `.github/entry-points.txt`, `new` `constant`,
      `append` `batch A2 A4`, `finish` and `free` `accepted A2`; their
      tests in `src/c/tests.rs`, of every status and of the bytes a call
      returns, which CI's Miri runs. Check: Miri;
      `.github/scripts/check-entry-points.sh`; the review of each new
      line that the contract of `bounded-calls` asks
- [x] 2.3 Kani's proofs of the design, a portion's shape and the
      buffers of a write, in `src/write/proofs.rs`, the file excluded
      from the mutants' builds. Check: the proofs

## 3. The statement in C

- [x] 3.1 `parquet/copy.c`, its first half: the hook installed in
      `_PG_init`, working on a copy of a statement given read only; the
      refusal of `FROM`, `STDOUT` and `PROGRAM`; the rights; the
      options; the path and the kind of the target; every accepted
      statement still refused, `0A000`. The functions of the test module
      that set and read a file's mode and make a symbolic link and a
      named pipe. The suite `test/sql/parquet_copy.sql` with the
      scenarios of these refusals, each compared with the core's `COPY`
      in the CSV format where the core has the rule, and of the other
      statements left to the core. The order of the checks is not yet
      the core's: the table's lock and the plan come in 3.2 and 3.3,
      which put each check in its place. Check: `make installcheck`
- [x] 3.2 Its second half for a query: the core's checks of a query, the
      plan and the executor with the receiver and its portions, the
      columns' types, the temporary file created new, its resource
      remembered after the writer, the resource owner enlarged before
      it, the target's checks and permission bits, the bytes written
      with a turn every mebibyte, the sync and the rename, the
      `QueryCompletion`; the functions of the test module that make a
      `text` whose bytes are not UTF-8 or hold a zero byte. The
      scenarios that take a query: a query to a file, a statement run
      twice from a function, the types, the values, the groups and their
      statistics on one shared file of 2.1 million rows, an empty
      result, a file replaced, a temporary name taken, an error at the
      top and in an `EXCEPTION` block, a transaction rolled back, the
      `LATIN1` database; each file read back through the wrapper with
      Tessera off and on. Check: `make installcheck`
- [x] 3.3 The form of a table: its lock, the privileges of the columns
      of `CopyGetAttnums`, the branch of row security and its query as
      the core builds it, the core's refusals of a kind of relation by
      its version, `ONLY` or the partitions; the scenarios on tables,
      each compared with the core's `COPY` in the CSV format, the
      partitioned table by the value of each core in one expected file;
      `docs/parquet.md` (a section on `COPY`) and the preload line of
      `README.md`. Check: `make installcheck`; the three cores
- [x] 3.4 The cancel and the end of a backend: an injection point in
      the loop that writes a call's bytes, the scenarios of a cancel
      and of `pg_terminate_backend` that leave the target, skipped as
      `parquet_cancel` skips in a build without injection points.
      Check: `make installcheck`
- [x] 3.5 The contract's checks: each `pending` of `contract.md`
      replaced by its check, the suite's marks and the tests above, and
      the agent reviews it names, with their reports kept for the pull
      request. Check: `.github/scripts/check-specs.sh`

## 4. The count

- [x] 4.1 The family `bench/pg/copy.sql`, its `bench_exec`, and its
      entry in `bench/pg/README.md`: the cases of the measurement plan,
      each table by its name and as a query, mode `off` the core's CSV
      or binary `COPY` by the variable `core_format`, the module loaded
      by `LOAD`, a pair function of the family's own, warm-ups and
      repetitions that fit a run in five minutes, the inner plan of the
      query case written beside the counts; `bench/pg/run.sh`
      recording the module's library's digest and passing
      `core_format`. Check: one run of each mode with `-v
      repetitions=1` on a debug build ends without an error
- [x] 4.2 The counts: cycles and instructions against the core's CSV
      and binary `COPY`, then the times and the files' sizes, and
      pg_duckdb's cycles beside, on PostgreSQL 19; the threshold of the
      measurement plan checked and every case past it explained; the
      case furthest from pg_duckdb profiled; the runs kept in
      `docs/benchmarks/` as `docs/measuring.md` says, and what the
      profile names written as entries of the roadmap. Check: the
      counts
- [x] 4.3 The dictionary chosen from the first rows: the spec's
      promise and its scenario, the design's section and the recount's
      plan; the writer made at its first portion with the dictionary
      of each column turned off where its values there are more than
      seven eighths distinct; the test of the scenario; the roadmap's
      entry `parquet-copy-dictionary-choice` removed. Check: `make
      rust-check`, the suites, `.github/scripts/check-specs.sh`
- [x] 4.4 The recount: the family's case `codes`, `cargo ab` against
      the count's commit, cycles and instructions, the files' sizes,
      pg_duckdb's cycles of `codes`; the record of the count updated.
      Check: the counts
- [x] 4.5 Whether the writer can write in parallel: a profile of the
      cases after 4.4, the ways weighed, threads of the writer and
      parallel workers, what each would take and gain, for the
      maintainer's decision. Check: the maintainer's decision

## 5. The pull request

- [ ] 5.1 The three cores; the mutants of the pull request's diff run
      locally; Codex's and Fable's reviews, their findings fixed or
      placed; the pull request opened when the maintainer says, its
      description an index of evidence, with what was touched against
      the forecasts of `parquet-fdw` and `parquet-copy`. Check: CI
      green on the pull request

## 6. The close

- [ ] 6.1 Once the maintainer approves the outcome: `openspec archive
      parquet-copy`, its archive folder deleted; the contract moved to
      `openspec/specs/parquet-copy/`; `design.md` of the part written
      from this design without dates or references to the change; the
      roadmap's entries for `TO STDOUT`, other codecs, more types, the
      progress of a `COPY`, batches straight from the nodes, a writer a
      parallel worker, an option of the `parquet` crate that drops a
      bound that cannot be cut, and what the count found; this folder
      deleted.
      Check: `.github/scripts/check-specs.sh`
