## 1. The proposal

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer on 2026-12-02 with his answers to the plan's
      questions; the roadmap's entry `regexp-match-batch` names the
      change and follows its design, the entry `pg-regex-boundary`
      records the crate's second departure, and the new entry
      `regexp-functions-boundary` records the subscript's. Check:
      `openspec validate regexp-match-batch --strict`;
      `.github/scripts/check-specs.sh`

## 2. The functions

- [x] 2.1 `bench/pg/regexp.sql` gains the design's nine cases over the
      family's table, and their names join the two lists of cases whose
      plans the family writes to `plans.txt`, with Tessera on and off;
      `bench/pg/README.md` describes them. No code changes: this commit
      is the base of the count. Check: each new case run once on a
      local cluster with `EXPLAIN`, its function computed by the core's
      interpreter a row at a time, as at the base, and the case's plan
      a batch node's, as the count needs; no count
- [x] 2.2 `kernels/regexp.c`: the cache's key gains the use of the
      pattern, `regexp_replace` its one use for now, and the hash
      table's name says patterns of regular expressions; the step's
      lookup, its rows of the core and its unpacking of a compressed
      value made the parts that the steps of the next tasks share. The
      rows of the core call the use's core function through a call
      frame of their own that reads whether the result is `NULL`, in the
      step's scratch context reset after each row, and copy a result by
      reference into the call's memory, as `regexp_match` and
      `substring` will need; `regexp_replace`'s rows of the core go so
      too. The scratch context is a child of `call->context`, made on
      the first row of a call that needs it and deleted before the call
      returns, so that an error frees it with the expression; and every
      step frees what it takes from `call->context`, which for a filter
      lives for the whole query, as the find's scratch area and buffer
      are freed today. Its results do not change: the suites and their
      expected files stay as they are. Check: `make && make install`;
      `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions, where the check of builds with
      assertions compares every row the crate computes and
      `tessera_test_kernels_module_regexp()` runs the step through both
      paths; no mutants, as the diff holds no Rust
- [x] 2.3 `pg-regex`: first the diagnosis the rules of contracts ask of
      a second departure over the boundary of `pg-regex-boundary`: each
      public item of the crate, and whether a caller other than Tessera
      needs it, written into the pull request's Architecture; if the
      boundary has worn, a stop for the maintainer before anything is
      added. Then `Regex::new_without_groups`: the parser reads `(` as
      `(?:`, the limits but that of the groups apply, a back reference
      stays refused; its documentation, which says that the value is an
      ordinary `Regex` whose `groups` is 0, whose `get(0)` holds the
      bounds of the match and `get(n)` none for a group, and which a
      `Replacement` may read, and the crate's page; the snapshot of the
      public API made again; unit tests of the forms it
      takes and refuses and of the limits, the model's test of a match
      and a property test against it, the fuzz target compiling both
      ways, the test of allocations and the count of steps with a
      pattern so compiled. The contract's forecast corrected with the
      diagnosis's evidence, and the roadmap's entry `pg-regex-boundary`
      updated with it. Check: `make rust-check`; `cargo public-api -p
      pg-regex -sss` against the snapshot, as CI runs it; `cargo
      publish --dry-run --locked -p pg-regex`;
      `.github/scripts/check-specs.sh`; the mutants of the diff
- [ ] 2.4 `pg-regex-check`: the recognizer of the forms gains the
      reading of a pattern whose groups do not capture; the worlds of
      refusals record its verdict beside the other; a world of tests,
      the generator's patterns with groups that capture quantified or
      under `|`, with PostgreSQL's bounds of the match over the strings
      of the world of answers, asked of `regexp_instr` with the
      subexpression 0, in a file of its own; the list written by hand
      gains the patterns of the spec's scenario "Patterns taken for a
      test alone" with strings for each. The corpus made again, and the
      crate's tests read it: `the_world_of_tests` compares whether each
      string matches and `get(0)`; the tests of the worlds of refusals
      check `Regex::new_without_groups` too; and those of the world of
      answers and of the list written by hand compile every pattern
      `Regex::new` takes both ways and compare the matches of both with
      the corpus. The test of the world of tests named among the checks
      of the contract's rule "PostgreSQL's answer or a refusal". Check:
      `cargo pg-regex-check corpus` on PostgreSQL master, then `git diff
      --exit-code crates/pg-regex/tests/corpus` once the files are kept;
      `cargo test --locked -p pg-regex-check`; `make rust-check`;
      `.github/scripts/check-specs.sh`; no mutants, which leave the
      tool and the crate's tests out
- [ ] 2.5 The entry points `tess_regex_compile_filter`,
      `tess_text_regexp_filter` and `tess_text_regexp_match` of
      `tessera-capi`, declared in `tessera/text.h`, with the comment of
      `TessRegex` saying a filter and a match compile an empty
      replacement; their lines in `.github/entry-points.txt`, classes
      `constant` and `batch` on A4; the sentence of A4 naming the batch
      functions of regular expressions, in
      `openspec/changes/bounded-rust-calls/design.md`, or in
      `openspec/specs/bounded-calls/design.md` if that change is closed
      first; `docs/kernels.md`. Rust tests of the three: both forms of a
      column, rows not selected, `NULL` and compressed values, the
      second word of a mask, a filter negated, a filter's pattern with
      `(www\.)?`, patterns of three groups and without groups, the
      bounds at the slots the spec draws, patterns refused for a
      filter, a scratch area and an array of bounds too short, with
      patterns small enough for Miri; a test that a filter and a match
      allocate nothing, under `--cfg count_allocations`, named among the
      checks of the rule "No memory in a call over a batch" of
      `openspec/specs/regexp-functions/contract.md`. Check: `make
      rust-check`; `RUSTFLAGS="--cfg count_allocations"
      CARGO_TARGET_DIR=target/count-allocations cargo test --locked -p
      tessera-capi --test regexp_alloc`, as CI runs it;
      `.github/scripts/check-entry-points.sh`; `cargo miri test
      --locked -p tessera-capi --lib --tests`;
      `.github/scripts/check-specs.sh`; the review the contract of
      bounded calls asks of each new line of the list of entry points;
      the mutants of the diff
- [ ] 2.6 `kernels/regexp.c`: `~` and `!~` of `text` and `char(n)` and
      `regexp_like(text, text)` registered as predicates over the use
      "a filter", compiled by `tess_regex_compile_filter`: the crate a
      word at a time once the entry is compiled, the core's functions
      `textregexeq`, `textregexne` and `regexp_like_no_flags` through
      the rows of the core where the crate does not apply, the check of
      every row the crate decides in builds with assertions. The
      kernels' test module gains
      `tessera_test_kernels_module_regexp_filter()`, which calls the
      step over its column of 200 rows until each pattern passes the
      setting's rows, against the core's functions, and reads the
      cache's counts; it is named among the checks of the contract's
      rule "The crate computes a taken pattern", and
      `tessera_test_kernels_module_regexp_bound()` gains entries of a
      filter. `test/sql/types.sql` and `test/sql/source_scan.sql` gain
      the scenarios of the requirement "Filters by a pattern in
      batches" with their marks, and `~` in the scenario "The same
      results at any value"; `test/sql/parquet.sql` the three among the
      functions of a Parquet column; `test/expected/coverage.out` shows
      `t ~ '^name 1'` in batches, its diff read before it is copied.
      `docs/function.md`, `docs/limitations.md`, `docs/parquet.md` and
      `docs/nodes.md` say so. Check: `make && make install`; `make
      installcheck EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"`
      on PostgreSQL master with assertions and injection points, where
      the check of builds with assertions and the kernels' module tests
      stand for the mutants, which judge Rust alone;
      `.github/scripts/check-specs.sh`
- [ ] 2.7 `kernels/regexp.c`: `regexp_match(text, text)` registered as a
      value of `text[]` over the use "a match": the crate's bounds a
      word at a time, each row's array made by `construct_md_array` in
      the call's memory from text values of its pieces made in the
      step's scratch context, reset after each row, `NULL` without a
      match; `regexp_match_no_flags` through the rows of the core where
      the crate does not apply; the check of each row's `NULL` and
      array bytes in builds with assertions, through the same call
      frame and scratch context. The kernels' test module gains
      `tessera_test_kernels_module_regexp_match()`, as for a filter,
      which also shows a pattern filtered past the setting's rows whose
      `regexp_match` starts with the core's function; it is named among
      the checks of "The crate computes a taken pattern", and
      `tessera_test_kernels_module_regexp_bound()` gains entries of a
      match. The suites gain the scenarios of "regexp_match in batches",
      `regexp_match` in "The same results at any value", and
      `regexp_match` among the functions of a Parquet column. The
      documents of 2.6 say so. Check: as for 2.6
- [ ] 2.8 `substring(text, text)` registered as a value of `text` over
      the use "a match": the step of a match giving the text of piece 1
      of each row that matched, copied once, with no array, `NULL`
      otherwise; its core path `textregexsubstr` through the rows of
      the core; the check of builds with assertions. No flag and no
      change of the compiler. The kernels' test module's function of a
      match calls the step as `substring`. The suites gain the cases of
      `substring` in the scenarios of "A piece of a match as text", the
      scenario "substring by SIMILAR", `substring` in "The same results
      at any value" and among the functions of a Parquet column, and
      `test/sql/coverage.sql` its condition; the documents of 2.6 say
      so. Check: as for 2.6
- [ ] 2.9 The subscript, a change of the C API of batch functions: the
      flag `TESS_FUNCTION_SUBSCRIPT`, `0x40`, in `tessera/function.h`,
      whose comment says a flagged function takes at most two arguments
      of its own and tells a subscript by the count of its call's,
      stated in `docs/function.md`; `call_of` of `runtime/expr.c` takes
      a `SubscriptingRef` over a call of a function with the flag, one
      subscript that is a constant `int4` and not `NULL`, no slice and
      no assignment, as a call of that function with a new list of its
      arguments and the subscript, and the element's type;
      `regexp_match` registered with the flag, its step giving the text
      of piece `n` with three arguments, its core path
      `regexp_match_no_flags` and `array_get_element`; the check of
      builds with assertions. The kernels' test module's function of a
      match calls the step with subscripts. The suites gain the
      subscript's cases of "A piece of a match as text", its scenario
      "Subscripts left to the core", the scenarios of "A subscript
      computed by a batch function" with `test/sql/coverage.sql`'s
      conditions and their expected levels, a subscript in "The same
      results at any value" and among the functions of a Parquet
      column; the documents of 2.6 say so. Check: as for 2.6
- [ ] 2.10 `tessera-crosscheck` draws `~`, `!~`, `regexp_like`,
      `SIMILAR TO` and `NOT SIMILAR TO` in conditions, and
      `regexp_match`, its subscripts and `substring` in outputs and
      under `IS NULL`, with the patterns it draws for `regexp_replace`
      and patterns only a filter takes; its README says so. Check:
      `cargo test --locked -p tessera-crosscheck`; `make crosscheck
      SEED=1 QUERIES=2000`
- [ ] 2.11 `pg-regex-check count` reads its strings from a file, one a
      line, as well as from a column of a Parquet file; compiles the
      patterns as a filter does where asked, with
      `Regex::new_without_groups`; and gives a count split by the
      match: it first divides the strings by the answer of
      `find_batch`, then counts the batches of each part apart; the
      guide in its `main.rs` says so. Check: `cargo test --locked -p
      pg-regex-check`; `make rust-check`; no mutants, which leave the
      tool out

## 3. The count

- [ ] 3.1 The design's measurement plan on an idle machine, after the
      maintainer's word, on PostgreSQL 19rc2 built for release: the run
      that counts nothing, which builds both sides; the two counts of
      six cases each against the base of 2.1, the second with the cases
      of `regexp_replace` whose rows of the core change their call,
      cycles then instructions, each within its deadline and none run
      again; the family's columns written to files by `\copy`, and the
      bound of a call that answers only "matches" by `pg-regex-check
      count`, run by the maintainer. Above the threshold, a stop for
      the maintainer's decision. Check: the counts and the ids of the
      runs in the pull request's Performance item

## 4. The close

- [ ] 4.1 `openspec archive regexp-match-batch --yes`, the folder it
      makes under `openspec/changes/archive/` deleted; the record of the
      count kept in `docs/benchmarks/<date>-regexp-match-batch/`, as
      `docs/measuring.md` asks, the build of PostgreSQL named there and
      not in the capability's design; the Purpose of
      `openspec/specs/regexp-functions/spec.md` widened to the functions
      taken; the change's design, its gains among them, written into
      `openspec/specs/regexp-functions/design.md` and, for the second
      way to compile, `openspec/specs/pg-regex/design.md`, whose "Files"
      name only tracked paths: the one design that holds A4 and the
      record's own folder, not their alternatives or a date to fill;
      the contract's forecast of the flags and the other functions
      brought up to date; the entry `regexp-match-batch` leaves the
      roadmap; a call of the crate that answers only "matches", if the
      count asks for it, and the findings the maintainer has not
      decided go to the roadmap. Check: `.github/scripts/check-specs.sh`
