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
- [x] 2.6 The replacement: its parse, the length of a batch, the
      writing into the caller's buffer with the end of each string, the
      error of a buffer too short, with unit tests of each escape, the
      test of the strings against the files, the counts of its steps
      for replacements that write nothing, and the test of allocations
      grown to the length, the writing and the buffer too short. Check:
      `make rust-check`; `RUSTFLAGS="--cfg count_allocations" cargo
      test -p pg-regex`
- [x] 2.7 The fuzz target `crates/pg-regex/fuzz`, with the feature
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
- [x] 2.9 `count` in the tool, and the count of the measurement plan on
      an idle machine, after the maintainer's word: Q29's pattern and
      the two others over a million values of `Referer` that are not
      empty; the machine code of the walk's loop read. Above 10 cycles
      a byte, a stop for the maintainer's decision, which took the
      ways of 2.11 to 2.14. Check: the counts of the plan, kept in the
      pull request's Performance item
- [x] 2.10 The crate's mutants all caught by its tests, the corpus
      among them, or named, as the mutants job of a pull request judges
      them. Check: `cargo mutants -p pg-regex --test-package pg-regex`
- [x] 2.11 `count` over the set of patterns of the measurement plan,
      and `--steps`, the crate's own count of steps a byte over the
      same strings, in a build with the feature `model` apart from the
      one that counts cycles. Check: the steps of the set, and its
      counts by the maintainer, the base of 2.12 to 2.14
- [x] 2.12 The literals before the automata: the literals a match
      begins with and a literal every match holds, by the prefilters of
      `regex-automata` with its literal features, within their limits
      and the budget of memory; the starts of a pattern with neither
      `^` nor `$` from them, within a budget; the bound of steps with
      the scans in it; the crate's documentation of its limits, its
      README and the workspace's features. Tests: a batch of more than
      sixteen strings where a later one lacks the literal, and the
      batch's property test drawing such batches; the allocations of
      calls over each kind of prefilter (one byte, a substring, several
      literals, a span shorter than the packed search takes); `aab` on
      `aaab`; `ab$` on `abXab`; the literal of `x(?:ab)+y`, `ab{0}c`
      and `(?:abc){0}`; candidates past the budget; the steps of
      `ab[^z]*` over a string that begins with `ab` and holds no `z`,
      within one walk; the additivity of
      a long string among short ones held as a bound; the list written
      by hand with long strings and characters of several bytes; the
      time of compiling 64 literals of 16 bytes, held to the tenth of a
      second the limits promise. Check: `make rust-check`; the mutants
      of the new code; the steps and the counts of the set
- [x] 2.13 The division in PostgreSQL's order within a budget: the right
      part's forward automaton, the candidates of the left part, the
      walk back past the budget; the limits and their examples in the
      documentation measured again, and the bound of walks a value that
      the roadmap's entry of the batch function cites. Tests: answers
      past the budget, `^(.*)a*ba*$` over `b` and many `a` among them,
      and the property test drawing long strings over few letters; the
      steps of a division within three walks. Check: as 2.12
- [x] 2.14 Walks that stop in a state from which every rest of valid
      UTF-8 matches. Tests: `^/[^/]*$` on `/a/b`, a state not of the
      set; `^a[^é]*$` on `aXé`, `^a[^€]*$` on `aX€` and `^a[^😀]*$` on
      `aX😀`, no match, and the same without `$`, a match that ends
      before the character refused; `^a.?.?$` on `aXYZ`, no match,
      `^a.?.?` on `aXYZ`, `0..3`, and `^(a)(.?.?)$` on `aXYZ`, states
      that a single look would keep but the largest set does not; atoms
      such as `[^é]` and `.{0,2}` among the pieces of the property
      tests; the steps of tails of characters of one to four bytes,
      differently aligned, as `^abc.*` over emoji, stopping early; the
      time of finding the states near the bound of memory with many
      states that match at the end, as `.*a.{0,11}`, and over a long
      chain of them, as `(?:.{0,250}){2}`, held to a quarter of the
      automaton's building in a build that optimizes, as a machine of
      CI may be slower than the one measured; a walker whose automaton
      fits and whose bits do not, refused and taking no memory. Check:
      as 2.12; Q29's pattern at most 10 cycles a byte

## 3. The spec, the design and the contract

- [x] 3.1 The rules and lists of the spec delta move into the crate's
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
