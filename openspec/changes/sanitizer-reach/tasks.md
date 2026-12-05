## 0. How the work goes

Every task is one commit, on a branch for each group below, which a
pull request of its own closes; the proposal's was `sanitizer-reach`.
Each commit passes
`.github/scripts/check-specs.sh`; the check named in a task comes on
top.

## 1. The proposal

- [x] 1.1 Write the proposal, the design and the tasks of this change,
      with `skip_specs: true`; move the per-release coverage of
      `unwritten-bytes-and-c-coverage` and the runner's record of
      `crosscheck-draws` into it. Check: `openspec validate
      sanitizer-reach --strict`; `.github/scripts/check-specs.sh`

## 2. The measurement

- [x] 2.1 The pilot, locally on macOS: the C of Tessera with gcov and
      the Rust with `-Cinstrument-coverage`, both beside ASan, in the
      flavour `asan`; two suites run, the counts merged; a call made
      only in a parallel worker shows in the Rust's report. The design
      takes the result. Check: the reports of the pilot
- [x] 2.2 The job `sanitizers` measures its two runs on x86-64 and keeps
      the reports, C and Rust, as artifacts; the nightly queries the
      same. Check: a run of CI and its artifacts; the node that sends a
      worker's batches to the leader, which runs in workers alone,
      reached in the C's report, and the Rust it calls in the Rust's

## 3. The sites

- [x] 3.1 `sanitizer-sites.sh` lists the sites of the design's kinds
      with whether the reports of the runs together reached them.
      Check: its test over a tree with a site added and one removed
- [x] 3.2 `sanitizer-sites.txt` lists the unreached sites of today, each
      with its reason, and the job fails on a site unreached and not
      listed and on a listed site reached. Check: a run of CI

## 4. The past faults

- [x] 4.1 The patches of 6abe638c, of the class of a5f5ac6e and
      24222429 and of a read past a value in `datum_bytes`, each with
      its suite and its report, and the nightly job that tries them.
      Check: each patch caught locally by its suite, the suite clean
      without it

## 5. The stress runs

- [x] 5.1 The nightly runs of the suites under `work_mem` of 64 kB,
      under `debug_parallel_query=regress`, and of a part of them under
      `debug_discard_caches=1`, judged by their reports. Check: each
      run locally, its time

## 6. Errors in the middle of a batch

- [x] 6.1 The injection point `tessera-batch` at the boundary of a
      batch, in `tess_input_next`, `tess_output_publish` and the hash
      join's rows, and the test module's callback that raises an error
      at its Nth pass. Check: `make installcheck`
- [ ] 6.2 The suite `batch_errors`, each of its queries with N from 1,
      under both runs of the sanitizers; its expected output shows each
      plan. Check: `make installcheck` under `asan` and
      `asan-every-chunk`

## 7. What the random queries ran

- [ ] 7.1 The runner counts, from the plans, the nodes with their path,
      spills, workers and rescans, and prints them with each seed.
      Check: `cargo test --locked -p tessera-crosscheck`
- [ ] 7.2 The list of combinations a night must reach, the failure of a
      night that misses one, and the weights of the forms drawn least.
      Check: a run of 3000 queries

## 8. The close

- [ ] 8.1 The roadmap's entries without what this change took; the
      reach of each source in the design. Check:
      `.github/scripts/check-specs.sh`
