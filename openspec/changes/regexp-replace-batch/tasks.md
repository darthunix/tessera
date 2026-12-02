## 1. The proposal and the rule

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer; the roadmap's "Decided against" and its entry
      `remaining-expression-forms` no longer list regular expressions,
      the entry `regexp-replace-batch` names the change and follows its
      design, the new entries `rust-memory-quota`, `regexp-match-batch`,
      `regexp-replace-forms`, `regexp-case-insensitive` and
      `parquet-pattern-clauses`, and the preamble's sentence of the
      order; the contract of the new part. Check: `openspec validate
      regexp-replace-batch --strict`; `.github/scripts/check-specs.sh`
- [x] 1.2 In a pull request of its own, before the code, by the
      maintainer's decision of 2026-12-02: the accepted bound A4 of the
      open change `bounded-rust-calls` gains a regular expression of
      `pg-regex` over one value, its compiling within the crate's limits
      and the string that replaces it, in its spec delta and in its
      design, with the reason this design gives and the maintainer's
      acceptance of a backend that cannot be stopped while a pattern
      compiles. Check: `.github/scripts/check-specs.sh`; the
      maintainer's merge

## 2. The batch function

- [x] 2.1 `bench/pg/regexp.sql`, the family of the design's measurement
      plan, over a table of its own of 200 000 strings;
      `bench/pg/README.md` describes it. No code changes: this commit is
      the base of the count. Check: each case run once on a local
      cluster with `EXPLAIN`, its plan computing `regexp_replace` a row
      at a time, as at the base; no count
- [x] 2.2 `pg-regex`: `Regex::memory_usage` and
      `Replacement::memory_usage`, the bytes a compiled pattern and a
      replacement hold, documented and tested; the snapshot of the
      public API made again. Check: `make rust-check`; `cargo public-api
      -p pg-regex -sss` against the snapshot, as CI runs it
- [x] 2.3 The entry points of `tessera-capi` over `pg-regex`:
      `tess_regex_compile`, `tess_regex_free`, `tess_text_regexp_find`
      and `tess_text_regexp_write`, declared in `tessera/text.h`; their
      lines in `.github/entry-points.txt`; the exception of the compiled
      value in `docs/kernels.md`. Rust tests of each entry point: both
      forms of a column, rows not selected, `NULL` and compressed
      values, the second word of a mask, a refused pattern, a pattern
      that is not UTF-8, a scratch area and a buffer too short, with
      patterns small enough for Miri; a test that the find and the write
      allocate nothing, under `--cfg count_allocations`, run by CI as
      the crate's own, and a step of CI that finds `pg-regex` under no
      crate of the workspace but `tessera-capi` and the tool: the checks
      of two rules of the contract. Check: `make rust-check`;
      `.github/scripts/check-entry-points.sh`; `cargo miri test --locked
      -p tessera-capi --lib --tests`; the review the contract of bounded
      calls asks of each new line of the list of entry points, its class
      with the loop or the argument that bounds it; the mutants of the
      diff
- [ ] 2.4 `kernels/regexp.c`: `regexp_replace(text, text, text)`
      registered; the cache bounded by 64 MiB of its entries' memory,
      each made in an order that leaks nothing on an error; the core's
      function for an entry's first rows, as many as the setting says,
      and the crate after them; the core's function for a refused
      pattern, a pattern or a replacement longer than 4 000 bytes, a
      server not in UTF-8, a call without a collation, a string longer
      than 268 435 454 bytes and a word whose results pass a gigabyte;
      words of 64 rows; the check of every row in builds with
      assertions, of valid UTF-8 with no zero byte alone; the counts of
      the cache, given to the kernels' test module by a function of the
      library that it reaches with `load_external_function`; the setting
      `tessera.regexp_compile_rows`, defined by the nodes' module
      (`nodes/module.c`) before it reserves the prefix and read by name
      by the step for an entry not compiled yet, in the table of
      settings of `docs/nodes.md`, whose sentence that each parameter
      can change a plan names it as the one that cannot, and not marked
      for `EXPLAIN (SETTINGS)`. `test/sql/types.sql` and
      `test/sql/source_scan.sql` gain the spec's scenarios with their
      marks, with the setting at 1 and each pattern over a first batch
      before the rows under test; `test/sql/parquet.sql` the function
      among those of a Parquet column; the kernels' test module calls
      the step over 200 rows until each pattern passes the setting's
      rows, then, with the bound lowered through the library for the
      test, with patterns that gain their compiled values past the
      bound, and reads the cache's counts: the checks of the contract's
      rules of kept memory and of the crate's rows. `docs/kernels.md`,
      `docs/function.md`, `docs/limitations.md` and `docs/parquet.md`
      say so. Check: `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions; the mutants of the diff
- [ ] 2.5 `pg-regex-check count` gains a count of the cycles of
      compiling each pattern, the median of several compilings; the
      tool's guide, the documentation of its `main.rs`, says so. Check:
      `cargo test --locked -p pg-regex-check`; `make rust-check`
- [ ] 2.6 `tessera-crosscheck` sets `tessera.regexp_compile_rows` to 1
      in its runs with Tessera on, and draws `regexp_replace` of a text
      column with patterns of the crate's forms, one it refuses, and
      replacements with and without references to groups; its README
      says so. Check: `cargo test --locked -p tessera-crosscheck`; `make
      crosscheck SEED=1 QUERIES=2000`

## 3. The count

- [ ] 3.1 The design's measurement plan on an idle machine, after the
      maintainer's word: the family `regexp` against the base of 2.1;
      the cycles of compiling its patterns and query 29's, run by the
      maintainer, as the counters need root on macOS; query 29 with
      Tessera and with pg_duckdb; and the check of query 29 against a
      build with assertions. Above the threshold, a stop for the
      maintainer's decision. Check: the counts and the ids of the runs
      in the pull request's Performance item

## 4. The close

- [ ] 4.1 `openspec archive regexp-replace-batch --yes`, the folder it
      makes under `openspec/changes/archive/` deleted; the change's
      design written into `openspec/specs/regexp-functions/design.md`;
      the entry `regexp-replace-batch` leaves the roadmap, and findings
      the maintainer has not decided go to "Not placed". Check:
      `.github/scripts/check-specs.sh`
