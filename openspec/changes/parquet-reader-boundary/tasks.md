Each task is one commit that builds and passes its checks alone. Old
entries live beside the new until their last caller moves; a commit
that removes entries runs the checks of specs too, as a test a
contract or a spec names keeps its file and its name.

## 1. The proposal

- [x] 1.1 The proposal, the design and the tasks, reviewed by Fable and
      Codex and approved by the maintainer. Check: `openspec validate
      parquet-reader-boundary --strict`;
      `.github/scripts/check-specs.sh`

## 2. Stage 1: the batches' values over the group

- [x] 2.1 A move, no change of behavior: the code that makes a window's
      values, sizes and writes its text and gives its bytes form, with
      the checks of UTF-8 a window keeps and the numbering of
      dictionaries, leaves the reader's handle in `c.rs` for a module
      of its own that the handle calls; the Kani proofs of
      `c/proofs.rs` follow the code they prove. Check: `make
      rust-check`; `cargo kani -p tessera-parquet`
- [x] 2.2 The group in `crates/tessera-parquet`, exported as the reader
      is: made once a file, aimed at a group with a selection given
      whole, copied, or none; a column's reader made at its first ask,
      a group past the limit of rows refused there, and its work arrays
      kept across groups; the rows asked, by places or as a
      run, read forward, anew or behind by the reader's rule; the count
      of selected rows before each word; values, text and the bytes
      form in the order asked; a column's window forgotten on demand.
      Tests: every case the reader's entries show today, through the
      group; a property test that any asks of a window in any order
      give the rows asked, against a read row by row; a forward read
      under a sample holding the sampled rows alone; the allocations
      of a call that reads no window. Check: `make rust-check`
- [x] 2.3 The C entries of the group and their structures in
      `parquet/tessera_parquet_reader.h`: the object, its start with a
      selection, the values, the text, the bytes form and the forgetting
      for the suites; the states, the failure's rules and the text
      sized as the design says; tests in
      `crates/tessera-parquet/src/c/tests.rs`; the entries listed in
      `.github/entry-points.txt` with their classes. Check: `make
      rust-check`; `make`; `.github/scripts/check-entry-points.sh`
- [x] 2.4 The node's batches over the group, made with the file and
      freed with its memory, aimed when the pass ends with its
      selection, or with none when there is no clause; the refusal of
      a large group raised as today's `54000`; the
      node's copy of the window and its places among the rows held
      removed; the injection points fired as the design says. Each path
      of the design's risks shown by a test, one added where missing.
      Check: `make installcheck`; `make crosscheck`
- [x] 2.5 The wrapper's rows and `ANALYZE` over the group, `ANALYZE`
      aiming it with its sample. Check: `make installcheck`
- [x] 2.6 The reader's entries of values, text and bytes over a window,
      which nothing calls, removed with their tests, whose cases 2.2
      and 2.3 carry; the test
      `the_cheaper_check_is_the_plan_s_row_by_row`, which the contract
      names, kept in its file over the group; the entries' lines of
      `.github/entry-points.txt` and of the map of bounded calls
      removed. Check: `make rust-check`; `make installcheck`;
      `.github/scripts/check-entry-points.sh`;
      `.github/scripts/check-specs.sh`
- [x] 2.7 The design of `parquet-fdw`: the group's values in place of
      the node's windows, the claim that a top-N sort reads behind
      removed; the contract's forecast names the group. Check:
      `.github/scripts/check-specs.sh`
- [x] 2.8 The machine code and the count of stage 1 against the base,
      as the measurement plan says, after the maintainer's word on the
      load. The report under `docs/benchmarks/`. Check:
      `.github/scripts/check-specs.sh`
- [ ] 2.9 The pull request of stage 1, with the proposal, reviewed by
      Fable and Codex; the mutants of its whole diff run before it is
      pushed, and the lines `mutants.toml` names moved with their code.
      Check: CI

## 3. Stage 2: the pass and the selection in the group

- [ ] 3.1 The group's steps in the crate: the tests held as shared
      references and ordered by column; the skipping by the statistics,
      then each clause's dictionary, then each clause column a window a
      step, read when it holds a row left and passed when it holds
      none; the reader of every row or of the rows left chosen by the
      threshold; one column's reader at a time; the selection allocated
      at the first window, refused past the limit of today, copied for
      a later column, frozen at the end; the states. Tests: every case
      of the node's pass and skipping today, the bound of a step, what a
      step says, the calls refused after a failure. Check: `make
      rust-check`
- [ ] 3.2 The C entries of the start with the tests, of the steps and of
      the selection borrowed, and their tests; their lines in
      `.github/entry-points.txt`. Check: `make rust-check`; `make`;
      `.github/scripts/check-entry-points.sh`
- [ ] 3.3 The node's pass over the steps, a turn of the loop `pass
      windows` before each, the injection points fired as a step says,
      the counters of `EXPLAIN` as now, batches cut from the borrowed
      selection; the node's pass and skipping rounds removed.
      Each path of the design's risks shown by a test, one added where
      missing. Check: `make installcheck`; `make crosscheck`
- [ ] 3.4 The entries nothing calls, the reader of a column, its read,
      the window's test, the skipping of a group and the scan's readers,
      removed with their tests, whose cases 3.1 and 3.2 carry, and
      with their lines of `.github/entry-points.txt` and of the map of
      bounded calls. Check: `make rust-check`; `make installcheck`;
      `.github/scripts/check-entry-points.sh`;
      `.github/scripts/check-specs.sh`
- [ ] 3.5 The design of `parquet-fdw`: the pass and the skipping as the
      group's steps; the forecast. Check:
      `.github/scripts/check-specs.sh`
- [ ] 3.6 The machine code and the count of stage 2 against the base
      and against stage 1, and the 43 queries in one pair, as the
      measurement plan says, after the maintainer's word on the load.
      The report under `docs/benchmarks/`. Check:
      `.github/scripts/check-specs.sh`
- [ ] 3.7 The pull request of stage 2, reviewed by Fable and Codex; the
      mutants of its whole diff run before it is pushed. Check: CI

## 4. Stage 3: the close

- [ ] 4.1 The contract of `parquet-fdw` gains the rule that how a group
      is read has one owner, with its review. Check:
      `.github/scripts/check-specs.sh`
- [ ] 4.2 The roadmap loses `parquet-reader-boundary` and
      `parquet-scan-readers`; what is left and the findings the
      maintainer has not decided go to "Not placed". The change is
      archived and its folder deleted. Check: `openspec validate
      --specs --strict`; `.github/scripts/check-specs.sh`
- [ ] 4.3 The pull request that closes the change, its description as
      CONTRIBUTING.md asks of such a pull request, reviewed by Fable
      and Codex. Check: CI
