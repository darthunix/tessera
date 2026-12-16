## 0. How the work goes

Every task is one commit on the branch `bounded-rust-calls`, except the
opening of a pull request, which is a step of the work. The sections
reach `main` in four pull requests, as the design's "Steps" says, and a
fifth closes the change. No code is written before the maintainer
approves the proposal.

Each commit passes `make rust-check` and
`.github/scripts/check-specs.sh`, run with the version of OpenSpec that
`ci.yml` names. A commit that changes C passes `make && make install`
and then `make installcheck EXTRA_REGRESS_OPTS="--temp-instance=..."`
on a PostgreSQL master built as `.github/scripts/build-postgres.sh`
builds it, with assertions and injection points, so that the suites
load the modules of that commit and not older ones. Below, `make
installcheck` names that sequence. The check named in a task
comes on top. A commit that changes a signature changes every caller,
every C test module and every Rust test of it, and so builds alone; one
past 500 lines of production code says so in its message, with that
reason. A commit that adds a public item of `relhash` updates
`openspec/specs/relhash/public-api.txt` in the same commit.

The words used below:

- **"The proofs"**: `cargo kani -p <crate>` with the harness timeout of
  the crate's line in CI's job `kani`: every harness passing, every
  `kani::cover` satisfied, and the harness marked
  `#[kani::should_panic]` failing as it must.
- **"Strict Miri"**: `cargo +nightly-2026-09-11 miri test --locked -p
  tessera-capi --lib --tests` with `-Zmiri-disable-isolation
  -Zmiri-recursive-validation`, the tests of CI's job `miri-capi`,
  which runs them side by side by `cargo miri nextest run`.
- **"The counts"**: the runs of the design's measurement plan, on an
  idle machine on mains power that the maintainer confirms first, the
  release build installed, each run within five minutes, with the runs'
  directories under `target/bench-runs` and their ids in the commit and
  the pull request.
- **"The three cores"**: `make installcheck` on PostgreSQL master, 19
  and 18, at the revisions `.github/postgres.env` names, run before the
  pull request is pushed, since the change reads an interface of the
  core.
- **"The review of the contract"**: the agent reviews of the rules of
  `contract.md` that the task names, their reports in the pull
  request.

## 1. The proposal

- [x] 1.1 Write the proposal, the specs, the design, the contract and
      the tasks of this change, and take Fable's and Codex's reviews
      until neither has a remark. Check: `openspec validate
      bounded-rust-calls --strict`; `.github/scripts/check-specs.sh`
- [x] 1.2 The maintainer approves the proposal; the design records the
      date. Check: the design's "Decisions" names it

## 2. The list of entry points and the turns of the loops in C

- [x] 2.1 `tessera-bench` cases of the calls of P1 to P6 and of A9, at
      the base, before any change of an entry point: the waits of plan
      item 1 at the reference size; `tess_sort` over 1 thousand, 1
      million and 16 million items of 1, 2, 4 and 17 words in every
      order of plan item 3, and `tess_sort_items`; the passes over
      tables of 1, 4 and 16 million records. Their counts, the waits
      written into the design's map; A9 decided by the threshold, and
      if it is long a task of its cut added after 4.2, in pieces of a
      fixed count of chunks, with its accepted bound taken out of the
      spec.
      Check: `cargo test --locked -p tessera-capi --benches`; the counts
- [x] 2.2 `tess_loop_turn` moved from `nodes/internal.h` to
      `include/tessera/runtime_loop.h`, which the nodes include, with no
      other change; its path in `docs/node.md` and its place in
      `docs/runtime.md`. Check: `make installcheck`, which builds the
      Parquet module too; `.github/scripts/check-specs.sh`
- [x] 2.3 `.github/entry-points.txt`, every entry point that
      `libtessera_capi.a`, `libtessera_parquet.a` and
      `libtessera_parquet_testing.a` define, with its class; P1 to P6
      of the class `whole`, which the script accepts until 5.5 takes it
      out; `.github/scripts/check-entry-points.sh`, over `nm -g
      --defined-only`, with the leading underscore of macOS taken off,
      and its step in CI's job that builds the libraries on Linux; the
      "Checked by" of the contract's rule "Every entry point is listed"
      set to it; `.github/scripts/test-check-entry-points.sh`, run in
      CI's job of the specs as the tests of the other checks are, whose
      cases remove one line, add a name that no library defines,
      misspell a class, and remove the line of an entry point a macro
      makes, such as one of `c/int.rs`. Check: the script passes, and
      each case of its test fails and names the entry point; on Linux
      and on macOS
- [x] 2.4 The review of every class of the list, the contract's rule
      "A class is read in the code", its report kept for the pull
      request; a class it corrects corrected. Check: the review of the
      contract
- [x] 2.5 In `test/tessera_interrupt_test.c`, the turn at which the
      watch cancels, and a mode that sets `InterruptPending` alone at
      every turn, at the turns before a cancel too; cases over a loop
      that already turns, a spill's partitions, in `interrupt_loops`.
      Check: `make installcheck`; a cancel at the third turn ends the
      loop after three turns, and the mode of the flag alone gives the
      loop's result with its count of turns
- [x] 2.6 The copy and the compaction of a top-N heap
      (`nodes/sort_topn.c`), and the marks, the scan, the gathering of
      the values and the copy back of the groups of ties of a sort
      (`nodes/sort.c`), turn with `tess_loop_turn` every 64 rows; the
      copy and the removal of repeats of the keys of an `IN` or `ANY`
      set (`runtime/expr.c`), every 1024 keys a turn, those a `continue`
      skips too, and their sort through `qsort_interruptible`; the copy
      of the values of a Parquet scan's `IN` or `ANY` clause
      (`compute_values` of `parquet/node.c`), every 1024 values a turn,
      then their sort with their NULLs through `qsort_interruptible` and
      the removal of their repeats, once at the scan's start and at each
      rescan; `tess_parquet_test` asks its values not NULL in ascending
      order with no repeat, checks it in one pass and refuses another
      with an invalid argument, in place of its sort, the check in
      `ClauseTest::new`, which the entry point inherits, with its header
      in `parquet/tessera_parquet_reader.h`, its Rust documentation, its
      tests in `crates/tessera-parquet/src/c/tests.rs` and
      `crates/tessera-parquet/src/clause/tests.rs` given values in
      order, and a case of values out of order or repeated refused; the
      free of an external sort's runs and the count of their rows
      (`nodes/sort_external.c`, `nodes/sort.c`), every run a turn; each
      loop with a name of its own; cases in `interrupt_loops` that mark
      a cancel pending at their first turn and count their turns, the
      set's over a constant array of 100,000 elements that the suite
      builds. Check: `make installcheck`; each case fails with SQLSTATE
      57014 after one turn, and fails the suite with the turn taken out
- [x] 2.7 The open of a spill's set (`runtime/spill.c`), every page of
      entries a turn, and its finish, a turn every step, which writes
      each list in portions of 256 entries, a turn between, measured as
      plan item 6 says, with a case of a partition whose list is longer
      than a page (portions of 4,096 entries in the end, as the map's L3
      says); in `nodes/hashjoin_shared.c`, the walk of a shared
      join's partitions, every visit a turn, and the flush of every
      partition's tail of outer rows, every partition a turn, the
      numbering of every participant's record chunks when the shared
      table is sized, every chunk a turn, the directory of the value
      chunks and the handing on of a partition's value chunks, made and
      attached, every chunk a turn, the free of the lists of a shared
      table's chunks and of a participant's own value chunks when the
      table splits (`shared_switch`), every block a turn, the list's
      head moved before each block is freed, and a round's chunks
      attached and released and every round released, every chunk a
      turn; in `nodes/hashjoin_spill.c`, the value chunks a partition
      forgets, the loaded values cleared at the end of a partition, a
      piece or a level, and the chunks and value slots a level frees,
      every chunk a turn; each freed block's slot cleared as it is
      freed, in the release of a round and the free of a level;
      `runtime/spill.c` includes `tessera/runtime_loop.h`; their cases
      in `interrupt_loops`, the frees' with a split (no query rescans a
      shared join: a rescan frees through the loops of the end of the
      query, which the cases cross); the
      comments of the open and the finish of a spill's set in
      `tessera/runtime_spill.h`, which can now raise a cancel, and what
      they leave then. Check: as 2.6
- [x] 2.8 Every loop over the files or the row groups of a Parquet
      table, every file or row group a turn: the split of the table's
      option of files into patterns (`parquet/options.c`); the copy of
      the patterns and paths into the plan and their reading back for
      the scan and for a verbose EXPLAIN (`parquet/fdw.c`); the check
      and the copy of the files' paths, and their sort through
      `qsort_interruptible` inside the `PG_TRY` of the `glob`
      (`parquet/files.c`); a scan's start, the sizing, the building and
      the attaching of a parallel scan's lists, and the skip of files
      without row groups or taken by other workers (`parquet/scan.c`);
      the count of rows and the loop over row groups of ANALYZE, and its
      draws of sampled positions, the removal of their doubles, their
      complement, and within one row group the bits of its rows and the
      marks of its sampled positions, every 1024 positions a turn, and
      their sort through `qsort_interruptible` (`parquet/analyze.c`);
      their cases in the suite of the Parquet wrapper, with a table of
      many files, a parallel scan among them, in
      `test/sql/parquet_cancel.sql`. Check: as 2.6
- [x] 2.9 The review of every loop of `nodes/`, `runtime/`, `parquet/`,
      `bridge/` and `kernels/`, the contract's rule "A turn at every
      turn", its report kept for the pull request; a loop it finds
      without a turn and without an accepted bound gains its turn and
      its case, or is added to the design's map with its reason. Check:
      the review of the contract
- [x] 2.10 Open the first pull request. Check: the three cores; every
      item of its description points to a test, a command or the id of
      a run

## 3. The driver

- [x] 3.1 `crates/tessera-core/src/pieces.rs`: the trait of a step and
      the driver of one call, and their documentation, the rules of the
      spec's "A call in pieces" and "The flag of a pending interrupt" as
      they bind the driver, with the count of pieces compared with the
      most before every piece, by checked arithmetic, and raised after
      it. Check: `cargo test --locked -p tessera-core`, tests of a
      counting machine with the flag set at every moment, with an error
      at every piece, with an empty input, with a state already at the
      most with work left, which runs no piece, and with one that
      reaches the most while work is left
- [x] 3.2 `pieces/proofs.rs`: the driver's proofs, as the design's
      "What a proof shows" lists, with covers of a stop by the flag, of
      an end and of an error; the harness that must fail, a driver that
      tests the flag before its first step. Check: the proofs for
      `tessera-core`
- [ ] 3.3 Open the second pull request. Check: as 2.10

## 4. The passes over a table

- [x] 4.1 `relhash`: the resumable forms of the regrowth and of the
      clearing of a key, their check, zero and records phases, and
      their cursors; `regrow` and `clear_key` as those forms run to
      their end; the check of a cursor as a pure function; their
      documentation, which holds the rules the spec's delta of
      `relhash` names, and the links of that delta set to the new
      items; the new forms in the every-call checks of `tests/world.rs`,
      `tests/damage.rs` and `tests/arguments.rs`, the guard of memory,
      and the fuzz target; property tests against the model; the
      region of the proofs that keeps its stores; the proofs of the
      pieces of the two passes against the model and of their most
      pieces. Check: `cargo
      test --locked -p relhash`; the proofs for `relhash`; `diff -u
      openspec/specs/relhash/public-api.txt target/public-api.txt` as CI
      runs it; `tessera-bench --base <base> --disasm --module kernels`,
      no loop of a chunk's records longer than the base's
- [x] 4.2 `relhash`: the resumable forms of the filling of a Bloom
      filter and of the shared build, with its claim and its
      publication; the one-call forms as they run to their end; their
      documentation, the every-call checks and the fuzz target as in
      4.1; the loom model of a build in two pieces of different hashes
      against a probing participant, and of a claimant that stops; the
      proofs of the pieces of the two passes against the model. Check:
      `make rust-loom`; the proofs for `relhash`; `cargo test --locked
      -p relhash`; the diff of the public API; the listing as in 4.1
- [x] 4.3 The loop macro in `tessera/runtime_loop.h`: the turn with
      its loop name before every call, the call again while it writes
      `false` to `done`, a check after the last, and an end at a status
      other than `TESS_OK`; a function of `test/tessera_interrupt_test.c`
      that runs it over a call in pieces of its own, of one piece, of
      several and failing at a piece, whose last piece can make a cancel
      pending, with a counter right after the macro and a check of its
      own after the counter; its cases in `interrupt_loops`. Check:
      `make installcheck`; the cases count the calls and the turns each
      outcome gives; with a cancel at the last piece, of one piece and
      of several, the error comes and the counter stays 0, and with the
      macro's last check taken out it counts one
- [x] 4.4 The script of 2.3 refuses a volatile read in `crates/` outside
      the one file of `tessera-capi` that will read the flag, with its
      case in `.github/scripts/test-check-entry-points.sh`. Check: the
      script and its test pass, and the test's case of a volatile read
      elsewhere fails as it must
- [x] 4.5 The entry points of the passes in pieces, in one commit:
      `tess_table_regrow`, `tess_table_clear_key`, `tess_table_bloom`
      and `tess_table_try_build_bloom` in `tessera-capi`, each with its
      state, its count of words, its flag and `done`, through the
      driver; `TESS_TABLE_PASS_STATE_WORDS` and the static assertions of
      `sig_atomic_t` in `tessera/table.h`; every caller through the
      macro of 4.3 with its loop name: `runtime/rows.c` for the cleared
      key, with the comment of `tess_rows_clear_key` in
      `tessera/runtime_rows.h` on the cancel it can now raise,
      `nodes/agg_group.c` and `nodes/agg_keydict.c` for the regrowth,
      `nodes/hashjoin.c` for the two filters; the C tests
      `test/tessera_table_test.c` and
      `test/tessera_kernels_module_test.c`, and
      `crates/tessera-capi/tests/table.rs` and
      `benches/support/tabling_large.rs`; tests that give each state any
      words and any count of them; the ABI versions left at 0, as
      decided; the four lines of the list become `pieces`;
      in `interrupt_loops`, for a regrowth, a cleared key, a join's
      filter and a shared filter, a case of the flag alone, and cases of
      a cancel at the first piece, at the last piece and in a call of
      one piece, the turn of the last piece taken from the count of the
      case of the flag alone, not written as a constant; the shared
      filter's cases with `max_parallel_workers` at 0, so that the
      leader is the one participant and the claimant. Check: strict
      Miri; `make installcheck`; the script of 2.3; each case of a
      cancel fails with SQLSTATE 57014; each case of the flag alone
      counts more than one turn and gives the query's result, and counts
      one with the read of the flag taken out
- [x] 4.6 The mode of `tessera-bench` that times one step of a
      machine, with its test and its line in the tool's README, and the
      counts of the passes: the pieces (plan item 2),
      the families (item 4), the machine code (item 5); the count of
      records a piece set so that the longest takes at most 3 million
      cycles; a loop of a chunk's records longer than the base's stops
      the work.
      Check: the counts, within the plan's bounds, written into the
      design
- [x] 4.7 `docs/table.md` and `docs/kernels.md`: the calls in pieces,
      who holds the state and for how long, and what a pass left half
      done leaves; the review of the contract's rules "One way to work
      in pieces" and "Rust looks, C checks". Check:
      `.github/scripts/check-specs.sh`; the review of the contract
- [ ] 4.8 Open the third pull request. Check: as 2.10

## 5. The sort

- [ ] 5.1 `crates/tessera-kernels/src/sort/pieces.rs`: the sort
      machine, its first look, its stack, its partition, its heapsort,
      its short ranges and the pass of the references; the header's most
      pieces, by checked arithmetic, at least 1, with tests for 0 and 1
      item and for a count that would not fit 64 bits; the check of its
      state as a pure function, which uses that count; the sort in one
      call stays `sort_unstable` until 5.5. Check: `cargo test --locked
      -p tessera-kernels`, property tests against `sort_unstable` with
      the flag set at random moments, for every width and every order of
      2.1, that also assert no sort takes more pieces than the header's
      count
- [ ] 5.2 `sort/proofs.rs`: the sort's proofs, as the design's "What a
      proof shows" lists, with the short count, the block size, the
      depth limit and the pieces as parameters; the proofs' insertion
      sort in place of `sort_unstable`, and a harness that proves it
      sorts; covers of the first look in both orders, the partition,
      equal items, the heapsort, a short range, a stop inside a sift and
      a stop by the flag; the harness that must
      fail, a partition that leaves an item on the wrong side of the
      pivot. Check: the proofs for `tessera-kernels`
- [ ] 5.3 `relhash`: the scan that stops at the end of a chunk, with the
      scan of today as that one run to its end over the same cursor; its
      documentation, the snapshot of the public API, the every-call
      checks of 4.1 and the fuzz target; its proof over the region that
      keeps its stores, against the model of a scan that 5.4's harness
      uses, and of its bound. Check: `cargo test --locked -p relhash`;
      the proofs for `relhash`; the diff of the public API; the listing
      as in 4.1
- [ ] 5.4 The items of a sort in pieces (`order::items`) over the scan
      of 5.3, a fixed count of records within one chunk a piece, with
      the check of its state, the machine generic over its scan and the
      builder of its errors; the proof, over the model scan of 5.3 and
      with errors Kani can compile, that its pieces visit every chunk
      once and write the items of a call in one. Check: `cargo
      test --locked -p tessera-kernels`; the proofs for
      `tessera-kernels`
- [ ] 5.5 The entry points of the sort in pieces, in one commit:
      `tess_sort` and `tess_sort_items` through the driver, the sort in
      one call as the machine run to its end; `TESS_SORT_STATE_WORDS`
      and `TESS_SORT_ITEMS_STATE_WORDS` in `tessera/sort.h` and
      `tessera/kernels.h`; through the loop macro, `runtime/rows.c`,
      which sorts for `nodes/sort.c` and `nodes/sort_external.c`, with
      the comments of `tess_rows_sort` and `tess_rows_sort_items` in
      `tessera/runtime_rows.h` on the cancel they can now raise, and
      `nodes/sort.c` for the last sort of a top-N; the C test
      `test/tessera_rows_test.c` and the Rust tests; the ABI versions
      left at 0; the two lines of the list become
      `pieces`, and the class `whole` leaves the script; in
      `interrupt_loops`, for a sort in memory, a run of an external sort
      and a top-N, a case of a cancel and a case of the flag alone.
      Check: strict Miri; `make installcheck`; the script of 2.3, which
      no longer accepts `whole`; the cases as in 4.5, at the first, the
      last and the one piece
- [ ] 5.6 The counts of the sort (plan items 2, 3 and 5), against the
      counts of 2.1; the partition in blocks tuned if the plan's bound
      asks for it, each try a hypothesis written first. Check: the
      counts, within the plan's bounds, written into the design
- [ ] 5.7 `docs/node.md`, where a single long kernel call is said not to
      be interrupted, `docs/nodes.md`, `docs/table.md` for the calls of
      a sort, `docs/runtime.md` for the loop macro, and
      `docs/limitations.md` for the accepted bounds; the review of the
      contract's rules "One way to work in pieces" and "Rust looks, C
      checks". Check: `.github/scripts/check-specs.sh`; the review of
      the contract
- [ ] 5.8 Open the fourth pull request. Check: as 2.10

## 6. The close

- [ ] 6.1 `openspec archive bounded-rust-calls`; what this design
      decided written into the designs of `bounded-calls`,
      `hash-table` and `relhash`; the contract moved beside the new
      spec; the roadmap's entry `bounded-rust-calls` removed, and
      entries added for the simplification of `relhash` that its
      contract asks for a crossed boundary and for pieces inside a
      Parquet row group; every `pending` of a "Verified by" and of a
      "Checked by" replaced by its test or check; the folder that
      `archive` makes under `openspec/changes/archive/` deleted. Check:
      `.github/scripts/check-specs.sh`; no folder of the change left
- [ ] 6.2 Open the pull request that closes the change, its description
      as "Closing a change" of CONTRIBUTING.md asks. Check: as 2.10
