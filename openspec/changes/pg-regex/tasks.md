## 0. How the work goes

The branch `pg-regex` starts from `main`. Every task is one commit,
reviewed by Codex and Claude Fable before the next starts. Each commit
passes `make rust-check`, `.github/scripts/check-specs.sh` and the
check named in its task. PostgreSQL's answers come before the code
they judge: the corpus lands before the match and the division. The
pull request opens when it holds the crate, its tests and its count,
not with the proposal alone, and its description is an index of
evidence.

## 1. The proposal

- [x] 1.1 Write the proposal, the spec delta, the design, the tasks and
      the contract of this change; in the roadmap, the entry `pg-regex`
      taken out of turn and the entry `regexp-replace-batch` after it,
      which takes the "Not placed" item of Q29's grouping key. Check:
      `openspec validate pg-regex --strict`;
      `.github/scripts/check-specs.sh`

## 2. The crate and its oracles

- [x] 2.1 `crates/pg-regex`, `publish = true`, depending on
      `regex-automata` and `regex-syntax` alone, with
      `#![forbid(unsafe_code)]`: the parser of the forms the spec lists
      and of its limits, the refusals with their kinds and places,
      PostgreSQL's tree of a pattern, unit tests of the trees of listed
      patterns, and its rustdoc; the job "pg-regex alone" in CI, as
      `relhash`'s: its tests alone, its documentation with warnings
      denied, `cargo publish --dry-run`, the list of its dependencies,
      and the diff of its public API with the snapshot
      `openspec/changes/pg-regex/public-api.txt`; `pg-regex` among the
      test packages of `.cargo/mutants.toml`. Check: `make rust-check`;
      `cargo package -p pg-regex`
- [x] 2.2 `tools/pg-regex-check` on `tessera-pgtool`, with `corpus`: the
      recognizer and the generator of the forms, written apart from the
      crate's parser; the small worlds and the list written by hand;
      PostgreSQL's verdicts, the bounds of matches and groups by
      `regexp_instr` in bytes, and the strings of `regexp_replace`; the
      files of answers in the crate's tests, about five megabytes, and
      the Rust test of the refusals that reads them. Check: `cargo
      pg-regex-check corpus` against PostgreSQL master, the files
      unchanged on a second run; `make rust-check`
- [x] 2.3 The model, a module of the library under `cfg(test)` and the
      feature `model`: its own tree, its table of parts and pieces, its
      division by every `m`, and its replacement; its unit tests against
      the files of answers; the module in `exclude_globs` of
      `.cargo/mutants.toml`; Clippy of the feature `model` outside the
      tests in the job "pg-regex alone". Check: `make rust-check`;
      `cargo clippy -p pg-regex --features model -- -D warnings`
- [x] 2.4 The automata of each pattern and its tree, built to report
      every end, anchored, forward and reverse, within the limits; the
      match and the division over the caller's scratch area, cleared a
      piece at a time; the batch call; the tests of the answers against
      the files and the property tests against the model, sized by the
      bounds of their patterns and strings so that a mutant's run stays
      within the mutants job's time. Check: `make rust-check`
- [x] 2.5 The count of steps and words of the bitmap under the feature
      `model`, and its tests: batches of empty strings, a long string
      among short ones, a scratch area left dirty, patterns that make
      backtracking engines slow; the test of allocations under
      `--cfg count_allocations`, over calls that succeed and calls
      refused for a scratch area too small, with a test that shows an
      allocation is counted, and its run in CI, as `relspill`'s. Check:
      `make rust-check`; `RUSTFLAGS="--cfg count_allocations" cargo
      test -p pg-regex`
- [ ] 2.6 The replacement: its parse, the length of a batch, the
      writing into the caller's buffer with the end of each string, the
      error of a buffer too short, with unit tests of each escape, the
      test of the strings against the files, the counts of its steps
      for replacements that write nothing, and the test of allocations
      grown to the length, the writing and the buffer too short. Check:
      `make rust-check`; `RUSTFLAGS="--cfg count_allocations" cargo
      test -p pg-regex`
- [ ] 2.7 The fuzz target `crates/pg-regex/fuzz`, with the feature
      `model`, compared with the model on short strings of valid UTF-8,
      and its row in `.github/workflows/fuzz.yml`. Check: in
      `crates/pg-regex/fuzz`, `cargo +nightly fuzz run pattern --
      -runs=1000000`
- [ ] 2.8 `compare` in the tool, and CI: the files made again and
      compared on PostgreSQL 18, 19 and master, and `compare` with
      larger bounds in the same jobs: three groups nested three deep,
      the patterns at each limit, characters of three and four bytes;
      every night with bounds larger again and once in a database of a
      collation other than `C`, on that night's PostgreSQL master, in
      `nightly.yml`. Check: CI green; the nightly workflow run by hand
- [ ] 2.9 `count` in the tool, and the count of the measurement plan on
      an idle machine, after the maintainer's word: Q29's pattern and
      the two others over a million values of `Referer` that are not
      empty; the machine code of the walk's loop read. Above 10 cycles
      a byte, the two ways of the design's risk of the threshold, each a
      commit with its count, then, still above, a stop for the
      maintainer's decision. Check: the counts of the plan, kept in the
      pull request's Performance item
- [ ] 2.10 The crate's mutants all caught by its tests, the corpus
      among them, or named, as the mutants job of a pull request judges
      them. Check: `cargo mutants -p pg-regex --test-package pg-regex`

## 3. The spec, the design and the contract

- [ ] 3.1 The rules and lists of the spec delta move into the crate's
      documentation, and each requirement links to its items; every
      scenario names its test, and every pending check of the contract
      its check. Check: `openspec validate pg-regex --strict`;
      `.github/scripts/check-specs.sh`
- [ ] 3.2 `openspec/specs/pg-regex/design.md`, written for a reader who
      knows nothing of the crate; `## Files` and `## Tests` last.
      Check: `.github/scripts/check-specs.sh`

## 4. The close

- [ ] 4.1 `openspec archive pg-regex --yes`, the folder it makes under
      `openspec/changes/archive/` deleted, the contract and the snapshot
      of the public API moved beside the spec, the job of CI reading it
      there; the entry `pg-regex` leaves the roadmap. Check:
      `.github/scripts/check-specs.sh`
