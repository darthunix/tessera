## 1. The proposal and the rules

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer with his answers of 2026-12-05 to the plan's six
      questions, written into the design's "Decisions of the maintainer"
      and followed through the artifacts; the roadmap's entry
      `regexp-case-insensitive` names the change, and its What follows
      the design: the calls taken, every deterministic collation by the
      core's cases that Tessera gives the crate, and on PostgreSQL 18
      the copy of its strategies for `C`, the builtin provider and libc,
      ICU left to the core. Check: `openspec validate
      regexp-case-insensitive --strict`;
      `.github/scripts/check-specs.sh`
- [x] 1.2 A pull request of its own, on a branch of its own, that
      changes nothing but contracts and designs: the words of the rule
      "PostgreSQL's answer or a refusal" of
      `openspec/specs/pg-regex/contract.md` changed, for a pattern
      compiled without regard to case, to a deterministic collation
      whose lower and upper case of each character the pattern folds are
      those its caller gives, as the design's section on the rule
      proposes, its checks kept; and the rule "The crate computes a
      taken pattern" of `openspec/specs/regexp-functions/contract.md`
      gains in its list the kind of the design's section on that rule,
      the patterns read without regard to case whose cases Tessera does
      not give the crate, on PostgreSQL 18 under a collation of ICU,
      whose mapping of one character it does not build there, and on
      every release where the mapping gives a case that is not a
      character of Unicode, every row of them, and its review the
      conditions of the marks of such entries, its checks kept. With
      what each rule costs, the ways weighed and why the words of today
      cannot hold; the reasons written into
      `openspec/specs/pg-regex/design.md` and
      `openspec/specs/regexp-functions/design.md` as decisions, what
      was, what will be and why. The maintainer decides it by the merge,
      before task 2.2. Check: `.github/scripts/check-specs.sh` with
      `SPECS_BASE` the base of the pull request, whose check of
      contracts warns of the changed rules as the rules of contracts say

## 2. The forms

- [x] 2.1 `bench/pg/regexp.sql` gains the design's ten cases, each
      naming its collation, eight over the family's table and two over
      the table `bench_regexp_cases` it makes once, `bench_regexp`'s `u`
      with `site` written in turn as `ſite`, `Site`, `SITE` and `site`,
      and their names join the two lists of cases whose plans the family
      writes to `plans.txt`; the flags of `guard_flags_refused` become
      `gx`, with its comment there and in `bench/pg/README.md`, which
      describes the new cases; and the four twins `regexp_filter_path`,
      `regexp_like_q29`, `regexp_g_path` and `regexp_match_piece` read
      their column under `COLLATE "C"`, as their cases do, so that each
      pair differs by case alone, changes of existing cases' SQL that
      the record of the count names. No code changes: this commit is the
      base of the count. Check: on a local cluster, its database's
      `datlocprovider`, `datcollate` and `datctype` read and written
      into the pull request; each new case run once with `EXPLAIN
      (VERBOSE)`, its call computed, but for the twin `regexp_word`,
      which a batch filter computes, by the core's interpreter, inside
      TessFilter's filter or a batch projection's row expression, or by
      the step's rows of the core for `regexp_replace` with `gi` and
      `guard_flags_refused`, `guard_ci_flags` by the interpreter inside
      TessFilter's filter, its plan a batch node's, as the count needs;
      the changed existing cases run once in both modes, their plans
      and results read; no count
- [x] 2.2 `pg-regex`, once the pull request of 1.2 is merged: first the
      diagnosis the roadmap's entry `pg-regex-boundary` asks of a fourth
      departure over its boundary, the caller's cases being an input the
      contract's forecast does not name: each new item, whether a caller
      other than Tessera needs it, and whether its rules name a caller's
      use rather than a rule of PostgreSQL, written into the pull
      request's Architecture; if the boundary has worn, a stop for the
      maintainer before anything is added; if not, the forecast
      corrected to name the facts of a collation a caller gives, and the
      entry records the departure and the diagnosis. Then `Cases`, the
      caller's rows of a character and its lower and upper case, checked
      ascending by `Cases::new`, `Options` and `Regex::with_options`,
      with `without_groups` and `case_insensitive` of a `Cases`, as the
      maintainer chose, the two constructors of today kept; the parser's
      folding as `allcases` and `range` fold: a plain character and a
      single member of a bracket expression the class of its two cases,
      a written range itself and the cases of each of its characters, a
      bracket expression with `^` complemented after, a character whose
      cases are itself alone kept plain, and a character the rows lack
      refusing the pattern, and no code of the caller run while
      compiling; their documentation, which holds the rules of the
      reading, its forms and limits and the collation of its answers,
      and an example in the crate's page; the documentation of
      `Regex::find_batch`, `Regex::find_batch_from`, `Regex::matches`
      and `Replacement` saying that a pattern so compiled answers as
      PostgreSQL with `i` beside the flags they name; the link of the
      requirement "Patterns compiled without regard to case" moved to
      `Regex::with_options` once the item is declared. Tests: unit tests
      of `Cases::new` over rows out of order, and of the folding by the
      table of `C`, by Unicode's simple mappings and by a Turkish `i`,
      of `ǅ`, `[ǅ]` and `[ǅ-ǅ]`, of the Kelvin sign and `ſ`, of a
      character the rows lack, and of the places of refusals and the
      limits, the same as with case, both ways; the property tests
      against the model drawing the reading without regard to case by
      drawn tables, for the first match and every match, over strings
      with capitals and those letters; the test of allocations and the
      fuzz target the four ways; the snapshot of the public API made
      again. Check: `make rust-check`; `cargo public-api -p pg-regex
      -sss` against `openspec/specs/pg-regex/public-api.txt`, as CI runs
      it; `cargo publish --dry-run --locked -p pg-regex`;
      `RUSTFLAGS="--cfg count_allocations"
      CARGO_TARGET_DIR=target/count-allocations cargo test --locked -p
      pg-regex --test alloc`; `.github/scripts/check-specs.sh`; the
      mutants of the diff
- [x] 2.3 `pg-regex-check`: the worlds of case of the design under `C`,
      `pg_c_utf8` and `und-x-icu`, a file each under a megabyte and a
      half, their atoms bounded to keep them so, of 144 patterns of one
      piece and 216 of two, over 52 strings, each with the cases the
      crate's tests give the crate, derived from the core by the quoted
      probe `regexp_like(d COLLATE x, c, 'iq')` over the characters of
      the world and of ASCII but U+0000, a character found with no case
      among them given a character of the Private Use Area twice; the
      files' sizes and the package's checked by `cargo publish
      --dry-run`, the pairs narrowed where a file passes a megabyte; the
      list written by hand gains the design's lines under each of the
      three, and `[ǅ-ǅ]` as a pattern the crate refuses, PostgreSQL's
      answer kept for `regexp-brackets-and-escapes`; the live comparison
      compiles half its patterns without regard to case, its cases
      derived the same way among the characters of the strings it
      compares, under the C locale, and with `--icu-locale` and a new
      `--libc-locale` under such collations, a Turkish one among them,
      where the machine has them; the job `postgres` of
      `.github/workflows/nightly.yml` gains a step that makes
      `en_US.UTF-8` and `tr_TR.UTF-8` by `locale-gen` before its
      clusters are made, and runs the comparison under both, the
      comparison failing rather than skipping a locale where
      `GITHUB_ACTIONS` is set; the same step serves that job's suites
      and crosscheck in task 2.7. The corpus made again, and the crate's
      tests read it: `the_worlds_of_case` in
      `crates/pg-regex/tests/corpus.rs` compares the matches, the groups
      and the strings replaced, both ways, under each collation, and
      `the_list_written_by_hand` the new lines. The test of the worlds
      of case named among the checks of the contract's rule
      "PostgreSQL's answer or a refusal" of pg-regex, as a check in CI
      may gain items. Check: `cargo pg-regex-check corpus` on PostgreSQL
      master, then `git diff --exit-code crates/pg-regex/tests/corpus`
      once the files are kept; `cargo pg-regex-check compare` on master,
      with `--icu-locale en-US`, and with `--libc-locale` under the
      machine's libc collations; `cargo test --locked -p
      pg-regex-check`; `make rust-check`;
      `.github/scripts/check-specs.sh`; no mutants, which leave the tool
      and the crate's tests out
- [x] 2.4 `pg-regex-check`: a command `cases`, which writes to a file
      the cases of the characters of given patterns and of ASCII under a
      named collation, by the quoted probe against a running server over
      the candidates of the design's "Cases for strings the tool does
      not hold", each character, the characters of its `lower`, `upper`
      and `initcap` and ASCII, refusing every ICU collation but the
      root; and `count --cases <file>` beside each mode of `count`, the
      calls, `--filter`, `--every`, `--start` and `--compile`, which
      compiles the patterns by `Regex::with_options` and the file's
      table, read before any count; and `--filter` taken with `--steps`,
      counting the steps of a filter's match alone within `--budget`,
      and with `--compile`, counting the compiling of a pattern without
      its groups, where the tool refuses both today; the guide in its
      `main.rs` says so, the budget in the tool's unit, a step. A
      regression of `cases`, which `compare` runs before its draws on
      each PostgreSQL in CI: under `und-x-icu` and `pg_unicode_fast`,
      the table `cases` builds for `ᾳ` is `ᾳ` and `ᾼ`, which only
      `initcap` brings among the candidates, as `ᾳ` lowers to itself and
      uppers to `ΑΙ`, checked against an independent probe of the core
      over `ᾳ`, `ᾼ`, `Α` and `Ι`. Tests of the tool: each new
      combination parsed, a file of cases read and refused out of order,
      the table `cases` writes for the characters of the worlds of case
      equal to the corpus's derived cases under its three collations,
      and over a file of a few lines the steps of a filter without
      regard to case and with it, and the strings given up and the calls
      a batch took at a small budget. Check: `cargo test --locked -p
      pg-regex-check`; `cargo pg-regex-check compare` on PostgreSQL
      master, the regression of `cases` among its checks; `cargo test
      --locked -p pg-regex-check --features steps`; `make rust-check`;
      no mutants, which leave the tool out
- [x] 2.5 The entry points `tess_regex_compile` and
      `tess_regex_compile_filter` take a word `uint32 flags`, its bit
      `TESS_REGEX_CASE_INSENSITIVE`, `0x1`, and a pointer to
      `TessRegexCollation`, its fields, offsets, minimum size and most
      rows, `TESS_REGEX_COLLATION_MIN_SIZE` and `TESS_REGEX_CASES_MAX`,
      as the spec draws them, which `tessera-capi` checks, the count
      before any row, then the Unicode scalar values and the order, and
      turns into the crate's `Cases`; a bit not defined, a description
      missing or short with the bit, a count past the most, no table for
      a count above 0, or a table out of order or not of characters
      failing the call with a status; `tessera/text.h` and
      `docs/kernels.md` say so; their one caller, `regex_compile` of
      `kernels/regexp.c`, passes 0 and no description, so that no result
      changes until task 2.7. Rust tests: the scenarios "A word without
      regard to case" and "A flag or a table refused" in
      `crates/tessera-capi/tests/text.rs`, with patterns small enough
      for Miri, and the calls of the first in
      `crates/tessera-capi/tests/regexp_alloc.rs`. Check: `make
      rust-check`; `RUSTFLAGS="--cfg count_allocations"
      CARGO_TARGET_DIR=target/count-allocations cargo test --locked -p
      tessera-capi --test regexp_alloc`, as CI runs it;
      `.github/scripts/check-entry-points.sh`; Miri as CI runs it, on
      the toolchain `nightly-2026-09-11` with its components `miri` and
      `rust-src` and `cargo miri setup` done:
      `RUSTUP_TOOLCHAIN=nightly-2026-09-11 PROPTEST_CASES=16
      MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-recursive-validation"
      cargo miri test --locked -p tessera-capi --lib --tests`; `make &&
      make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions, the suites unchanged;
      `.github/scripts/check-specs.sh`; the mutants of the diff
- [x] 2.6 The forms with flags of `regexp_like` and `regexp_match`, with
      regard to case: first the diagnosis the roadmap's entry
      `regexp-functions-boundary` asks before the next change of the C
      API of batch functions: whether the compiler reads the count of a
      flagged function's own arguments, and whether it names a function
      of regular expressions, written into the pull request's
      Architecture; if the boundary has worn, a stop for the maintainer.
      Then the promise of `TESS_FUNCTION_SUBSCRIPT` widened to five
      arguments of a function's own, in `include/tessera/function.h` and
      `docs/function.md`; the filter of the compiler, `runtime/expr.c`,
      which took a predicate of two arguments alone, widened, as the
      maintainer chose on 2026-12-05, to a predicate of one value and
      scalars after it, up to the six arguments of any call, its rules
      for two arguments kept and no function of regular expressions
      named there, `docs/expr.md` and `include/tessera/expr.h` saying
      so, and `test/tessera_expr_test.c` testing such a filter and the
      shapes it refuses, a column after a scalar, a second column and
      more than six arguments; `kernels/regexp.c` reads the flags of a
      call, the letters `g`, `i` and `c`, for `regexp_replace` as well,
      in one function in place of `replace_form`'s check of empty flags
      and `g`, takes `c` and the letters written twice, and leaves to
      the core's function, as before, every call whose case does not
      matter;
      `regexp_like(text, text, text)` and `regexp_match(text, text,
      text)` registered, the latter with the flag, its step telling the
      subscript by its count of arguments and calling its core's
      function without it; `test/tessera_kernels_module_test.c` calls
      the steps of both with flags that keep case, the subscript among
      them, and with `i`, against the core's functions of three
      arguments, and the counts of arguments they refuse. The entry
      `regexp-functions-boundary` records the diagnosis and the change
      of the filter. `test/sql/types.sql`
      and `test/sql/source_scan.sql` gain the scenarios of the
      requirement "regexp_like and regexp_match with flags" with their
      marks, the scenario "Every match replaced" the flags `gc` and `cg`
      and `c` with a start and a count, and the scenario "Flags and
      arguments left to the core" its new flags; `test/sql/coverage.sql`
      lists `regexp_like` with flags and, for the scenario "A subscript
      of a function of three arguments", `(regexp_match(t, p,
      'i'))[1]` in batches, its expected file's diff read before it is
      copied; `docs/limitations.md` and `docs/parquet.md`
      name the forms. Check: `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points;
      `.github/scripts/check-specs.sh`; the machine code of the filter
      of two arguments read against the base, `tessera-bench --base
      <the commit of 2.1> --disasm --module nodes`; no mutants, as the
      diff holds no Rust: the check of builds with assertions, the
      compiler's and the kernels' module tests stand for them
- [x] 2.7 Matching without regard to case in `kernels/regexp.c`: the
      cache's key gains the case; the builder of the table of cases, in
      one place, over the entry's collation's `pg_locale_t` and the
      pattern: the pattern's code points and the 128 ASCII characters,
      sorted, each with its lower and upper case by `pg_towlower` and
      `pg_towupper` on PostgreSQL 19 and master, and on 18 by a copy of
      its strategies, as the maintainer chose, for the C character type,
      the builtin provider and libc in UTF-8, chosen by `provider`,
      `ctype_is_c` and `is_default`, an entry under ICU marked left to
      the core when it is made; a case the mapping gives that is not a
      character of Unicode marking the entry left to the core too; the
      table built in the call's memory when the entry compiles, given
      with `TESS_REGEX_CASE_INSENSITIVE`, and freed after; `~*` and
      `!~*` of `text` and `char(n)` registered as predicates; the calls
      with a last `i` taken. The kernels' module gives the builder to
      the test module by a function it reaches with
      `load_external_function`, as for the cache's bound. The kernels'
      test module gains `tessera_test_kernels_module_regexp_case()`: the
      scenario "The rows the crate computes under a collation" over real
      collations resolved by name, `"C"`, `pg_c_utf8`, `"und-x-icu"` and
      the libc collation for a language that
      `test/sql/kernels_module.sql` makes, `en_US.UTF-8` or, where it is
      missing, `C.UTF-8`, as `tools/tessera-crosscheck/src/schema.rs`
      makes its `lc`, each row against the core's function and the rows
      the crate computed read in the cache's counts, by release; and the
      table of cases under each of them and a Turkish collation, for the
      characters of the worlds of case, `i`, `I`, `ı`, `İ` and ASCII but
      U+0000, against the quoted probe of the core, failing rather than
      falling back where `GITHUB_ACTIONS` is set and a locale is
      missing. `test/sql/kernels_module.sql` makes a database whose
      locale is libc's `tr_TR.UTF-8`, where the machine has it, connects
      to it, creates the extension and the test's functions, runs there
      the scenario "A Turkish default and a Turkish collation", and
      drops it, printing nothing when it passes, so that its expected
      output does not depend on the machine. A step that makes
      `en_US.UTF-8` and `tr_TR.UTF-8` by `locale-gen` before the
      clusters are made, in every job that runs the suites or the
      crosscheck and lacks it: in `.github/workflows/ci.yml` the job
      `postgres`, its suites on PostgreSQL 18, 19 and master and its
      crosscheck, and the job `sanitizers`, its suites; in
      `.github/workflows/nightly.yml` the job `sanitizers`, its
      crosscheck, the job `postgres` having it from task 2.3. The test
      is named among the checks of the rule "The crate computes a taken
      pattern" of `openspec/specs/regexp-functions/contract.md`, as a
      check in CI may gain items. `test/sql/types.sql` and
      `test/sql/source_scan.sql` gain the scenarios of the requirement
      "Matching without regard to case" with their marks, the libc
      collations for a language and Turkish made with the fallback of
      `lc` on a machine without them, the counts of the crate's rows
      read under `"C"` and `pg_c_utf8` alone; `test/sql/parquet.sql` the
      forms among the functions of a Parquet column;
      `test/sql/coverage.sql` `~*` in batches, its expected file's diff
      read before it is copied;
      `docs/function.md`, `docs/limitations.md` and `docs/parquet.md`
      say how the crate follows a collation's cases and what PostgreSQL
      18 leaves to the core. Check: `make && make install`; `make
      installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points, and on 19
      and 18, as the step reads `pg_locale_t` and a mapping of case that
      18 does not export (CONTRIBUTING.md);
      `.github/scripts/check-specs.sh`; no mutants, as the diff holds no
      Rust: the check of builds with assertions and the kernels' module
      tests stand for them
- [x] 2.8 `tessera-crosscheck` draws `~*` and `!~*`, `regexp_like` and
      `regexp_match` with the flags `i`, `c`, `ic`, `ci` and `g`, and
      `regexp_replace` with `i`, `gi`, `ig`, `c` and `gx`, in outputs
      and in conditions, with patterns in capitals and with the letters
      of the worlds of case, under a list of collations of their own,
      `C`, `pg_c_utf8`, `lc`, ICU's `und-x-icu` and `tr`, a Turkish
      collation of libc that `tools/tessera-crosscheck/src/schema.rs`
      makes as it makes `lc`, which CI's jobs have by task 2.7, the
      setup failing rather than falling back where `GITHUB_ACTIONS` is
      set and a locale is missing, its other draws, as LIKE, the
      comparisons and the keys, keeping their collations; in
      `tools/tessera-crosscheck/src/generate.rs`, `REGEXP_FLAGS` and its
      comment, which says `gi` is left to the core, and its test of the
      flags drawn. The new choices change the random stream, so a kept
      seed draws other queries after this task, as after any change of
      the generator; its README says so, which flags Tessera computes
      and which it leaves, and that the cluster's `--no-locale` makes
      its default collation `C`. Check: `cargo test --locked -p
      tessera-crosscheck`; `make crosscheck SEED=1 QUERIES=2000`
- [x] 2.9 The rows of the core of a predicate, in
      `kernels/regexp.c`, reset the step's scratch context after the
      rows of a word computed together rather than after each row, in
      the step and in the check of builds
      with assertions, and after a row that leaves it holding more than
      1 MiB, as a compressed string the core detoasts there does; a
      value's rows still reset it each row. `test/sql/types.sql`: a
      filter left to the core over compressed strings of more than
      1 MiB, Tessera on against off. The design of `regexp-functions`
      and the roadmap's entry of the rows of the core say so. The
      maintainer's decision of 2026-12-06 on the guard
      `guard_ci_flags`. Check: the suites on PostgreSQL master with
      assertions; the guards counted again against the base of 2.1,
      task 3.1

## 3. The count

- [x] 3.1 The design's measurement plan on an idle machine, after the
      maintainer's word, on PostgreSQL 19rc2 built for release: the
      stand's `datlocprovider`, `datcollate` and `datctype` written into
      the record; `tessera-bench --base <the commit of 2.1> --disasm
      --module kernels`, its loops read against the base's before any
      run with counters; the run that builds both sides and measures
      nothing, which ends with its expected error; the six counts
      against the base of 2.1, cycles then instructions, each with
      `--deadline 300` and none run again; the family's columns written
      to files by `\copy`, the cases of the patterns under `C` and
      `pg_c_utf8` written by `pg-regex-check cases`, and the counts of
      the crate alone by the modes of task 2.4, in cycles run by the
      maintainer and in steps at the default budget, which show no
      string of the family given up and no batch in a second call; then
      one timed run of the cases whose search or checks of literals
      change, `regexp_ci_match_piece`, `regexp_ci_beyond_ascii` and
      `regexp_ci_cases_ascii` among them, and of their twins, as the
      design says, read beside the cycles, a contradiction a stop for
      the maintainer. Past a threshold, a stop for the maintainer's
      decision. Check: the counts and the ids of the runs in the pull
      request's Performance item

## 4. The close

- [ ] 4.1 First the outcome, in the description of the pull request that
      closes the change, as "Closing a change" of `CONTRIBUTING.md`
      asks, approved by the maintainer; every "Verified by: pending" of
      the change's specs replaced by the tests that show it. Then
      `openspec archive regexp-case-insensitive --yes`, the folder it
      makes under `openspec/changes/archive/` deleted; the record of the
      count kept in `docs/benchmarks/<date>-regexp-case-insensitive/`,
      as `docs/measuring.md` asks, with the stand's locale; the Purpose
      of `openspec/specs/regexp-functions/spec.md` naming the forms, and
      of `openspec/specs/pg-regex/spec.md` the reading without regard to
      case by a caller's cases; the change's design written into
      `openspec/specs/regexp-functions/design.md` and, for the folding
      and the worlds of case, `openspec/specs/pg-regex/design.md`, whose
      "Files" name only tracked paths; the forecasts of both contracts
      brought up to date; the entry `regexp-case-insensitive` leaves the
      roadmap; `regexp-class-escapes` says what it builds on, the
      builder of a collation's facts, `TessRegexCollation` and
      `Options`, `regexp-brackets-and-escapes` that its ranges widen the
      table of cases, and `regexp-constraints` that its bounds of a word
      read the classes; the findings the maintainer has not decided go
      to "Not placed", PostgreSQL 18 under ICU among them. Check:
      `.github/scripts/check-specs.sh`, which finds no pending "Verified
      by" once the change is archived
