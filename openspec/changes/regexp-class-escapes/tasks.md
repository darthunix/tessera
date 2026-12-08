## 1. The proposal and the rules

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer with his answers of 2026-12-06 to the plan's five
      questions, written into the design's "Decisions of the maintainer"
      and followed through the artifacts; the roadmap's entry
      `regexp-class-escapes` names the change, and its What and Known
      follow the design: the forms taken, the classes of letters of
      Unicode by (b4) behind a measure the gate calibrates, the sets
      built by the core's test of one character for an entry while it
      compiles, and on PostgreSQL 18 the copy of its tests, ICU left to
      the core. Check: `openspec validate regexp-class-escapes
      --strict`; `.github/scripts/check-specs.sh`
- [x] 1.2 A pull request of its own, on a branch of its own, that
      changes nothing but contracts and designs: the words of the rule
      "PostgreSQL's answer or a refusal" of
      `openspec/specs/pg-regex/contract.md` changed, for a pattern
      compiled by the facts of a collation its caller gives, the cases
      of the characters it folds and the characters of the classes of
      the collation it reads, to a deterministic collation whose facts
      those are, as the design's section on the rule proposes, its
      checks kept. With what the rule costs, the ways weighed and why
      the words of today cannot hold; the reasons written into
      `openspec/specs/pg-regex/design.md` as a decision, what was, what
      will be and why. The maintainer decides it by the merge, before
      task 2.3. Check: `.github/scripts/check-specs.sh` with
      `SPECS_BASE` the base of the pull request, whose check of
      contracts warns of the changed rule as the rules of contracts say

## 2. The forms

- [x] 2.1 The gate, before any other code, in two parts. First,
      `pg-regex-check classes <file> --collation <name>`, which writes
      the nine classes of a collation, each the core's whole class by
      one query: the characters `regexp_replace` with `g` keeps of a
      string of every scalar value but U+0000 and the surrogates, by
      `[^[:name:]]+` replaced by nothing; its run on PostgreSQL master
      under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu` kept as files
      of the crate's tests in `crates/pg-regex/tests/data/`, the classes
      PostgreSQL itself gives, as the gate's reference. Then a test kept
      in `crates/pg-regex/src/tests.rs`, `the_classes_of_unicode`, that
      builds the crate's engine as `Regex::new` and
      `Regex::new_without_groups` do, from parsed patterns the test
      makes, with those classes: every pattern of the design's runs (see
      "The automata of a class of many ranges: a first measure"), the
      thirty of the first, `[[:upper:]]+` and `[[:lower:]]+` without
      regard to case, read as `[[:alpha:]]+`, the bounded repetitions of
      the second near or past the tenth, `\w{1,4}` to `\w{1,7}`,
      `\w{5}`, `[^[:alnum:]]{1,3}` and `{1,4}`, `\w{1,6}$` to
      `\w{1,12}$`, `\D{1,5}` to `\D{1,16}` and `\w{2,}`, and those of
      the third quiet run: the shapes a count by class misses, among
      them `\w{1,4}\w{0,4}$`, `\w\w\w\w\w\w\w\w$` and the class of words
      cut in seven under `{1,8}$`, four fields of `\w+`,
      `(?:\w+\s+){3}`,
      the repetitions of `[[:punct:]]`, `[[:upper:]]` and `[[:lower:]]`,
      `\D{1,n}$`, the counts of 7 and the negated brackets; each with
      its groups and as a filter, under each collation. It pins which
      the crate of today takes and which it refuses as past a limit,
      each taken within the memory `Regex::memory_usage` documents, and,
      run in a release build with `--nocapture`, prints for each its
      measure, the size in ranges of the design, and the time of
      compiling or refusing it, the median of nine. No code of the crate
      changes. Check: `cargo test --locked -p pg-regex-check`; `make
      rust-check`; `PG_REGEX_GATE_TIMES=1 cargo test --release --locked
      -p pg-regex the_classes_of_unicode -- --nocapture
      --test-threads=1`, the variable asking the median of nine, on a
      quiet machine, after the maintainer's word, its times written into
      the pull request as the record of the crate of today. A pattern
      taken or refused otherwise than the design's runs found it under
      (a), in the mode they built it, is a stop for the maintainer before
      task 2.2: the thirty with their groups and as a filter, the
      repetitions of the second run as filters. The other cases, the
      repetitions with their groups and the third run's patterns, which
      ran by (b4) alone, have no reference under (a): their outcomes
      are recorded, as the base task 2.4 compares with, not a stop. A
      time past the tenth is no stop here: the runs found the crate of
      today past it 13 times; task 2.4 holds that stop
- [x] 2.2 `bench/pg/regexp.sql` gains the design's twelve cases, each
      naming its collation, and makes once the tables
      `bench_regexp_spaces`, `bench_regexp`'s `u` with each `/` written
      as two spaces and each `-` as three, with no tab, so that `\copy`
      writes its strings with no escape, and `bench_regexp_scripts`,
      strings of words of several scripts; their
      names join the two lists of cases whose plans the family writes to
      `plans.txt`; the twins `regexp_digits` and
      `regexp_filter_not_digits` read their column under `COLLATE "C"`;
      the patterns of `guard_refused` and `guard_filter_refused` become
      `***:[0-9]+` and `***:[0-9]{3}`, the director `***:` that the
      crate refuses and no entry of the roadmap takes, with their
      comments there and in `bench/pg/README.md`, which describes the
      new cases: changes of existing cases' SQL that the record of the
      count names. No code changes: this commit is the base of the
      count. Check: on a local cluster with ICU, its database's
      `datlocprovider`, `datcollate` and `datctype` read and written
      into the pull request; each new case run once with `EXPLAIN
      (VERBOSE)`, its plan a batch node's, the calls with a class
      computed by the step's rows of the core and `regexp_space_g` and
      the twins by the crate, as the count needs; the guards' results
      equal to those of their patterns of before; no count
- [x] 2.3 `pg-regex`, once the pull request of 1.2 is merged: first the
      diagnosis the roadmap's entry `pg-regex-boundary` asks of a change
      of the crate's API that Tessera's needs bring, written into the
      pull request's Architecture: each new item, whether a caller other
      than Tessera needs it, whether its rules name a caller's use
      rather than a rule of PostgreSQL, and the entry's three signs: no
      function of a caller called while compiling, no bound of a
      caller's in the crate's types, and the ranges of the classes a
      compiled pattern keeps read as the meaning of its pattern, as a
      folded `[aA]` is, not as a fact of a collation kept; if the
      boundary has worn, or the maintainer reads the kept ranges as such
      a fact, a stop before anything is added; if not, the entry records
      the change and the diagnosis. Then `Class`, `Classes` with `new`
      and `with`, the ranges checked ascending and apart, and
      `Options::classes`, the constructors of today kept; the parser's
      classes: `\d`, `\s`, `\w`, `\D`, `\S` and `\W` alone and inside a
      bracket expression, a complemented one inside as the ranges
      between its class's, and `[:name:]` inside one for the fourteen
      names; `ascii`, `blank`, `cntrl` and `xdigit` by PostgreSQL's
      fixed rules and `word` as `alnum` and `_`, in every reading;
      without regard to case `upper` and `lower` read as `alpha` and a
      class's ranges not folded; the first member of a bracket
      expression told by its place after `[` or `[^`, so that a class
      given empty first makes neither the next `]` nor the next `-` a
      member; a class of the nine not given refusing the pattern at its
      `\` or its `[`; a class at an end of a range, another name, `[.`,
      `[=` and any other `\` inside a bracket expression refused as
      today; the limit of 16 384 ranges in the bracket expressions and
      classes of a pattern, refused as past a limit; and no code of the
      caller run while compiling. Their documentation, which holds the
      classes, the rules of the reading, its forms and limits and the
      collation of its answers, with `Regex::new`'s list of forms and
      limits; an example in the crate's page; the documentation of
      `Regex::find_batch`, `Regex::find_batch_from`, `Regex::matches`
      and `Replacement` saying that a pattern compiled with classes
      answers as PostgreSQL under the collation of its classes. Tests:
      unit tests of each escape alone, negated and in a bracket
      expression, of each name, of `word`, of the four classes the crate
      builds, of `upper` and `lower` without regard to case, of a class
      not given, of `[[:upper:]]`, `[\d]x]`, `[[:upper:]-a]` and
      `[\d-a]` with a class given empty, of `Classes::with` over ranges
      out of order and overlapping, of the places of refusals, and of
      the limit at its most and one past it; the gate's test of 2.1
      compiling its patterns through `Regex::with_options` and `Classes`
      too; the property tests against the model drawing classes by the
      classes of `C` and by drawn ranges, with regard to case and
      without it, for the first match and every match; the test of
      allocations and the fuzz target with classes; the snapshot of the
      public API made again. Check: `make rust-check`; `cargo public-api
      -p pg-regex -sss` against
      `openspec/specs/pg-regex/public-api.txt`, as CI runs it; `cargo
      publish --dry-run --locked -p pg-regex`; `RUSTFLAGS="--cfg
      count_allocations" CARGO_TARGET_DIR=target/count-allocations cargo
      test --locked -p pg-regex --test alloc`;
      `.github/scripts/check-specs.sh`; the mutants of the diff,
      `mutants.toml`'s exclusions by line moved where the diff shifts
      them
- [x] 2.4 (b4) behind a measure of the whole pattern, the maintainer's
      decision 1, and the measure's
      calibration, once task 2.3 is merged. First the diagnosis the
      roadmap's entry `pg-regex-boundary` asks of a departure, the
      building of the automata touched where the forecast names it only
      for a flag, written into the pull request's Architecture and the
      entry. Then the code, from the design's starting point: the
      backward automata of `pg-regex` built from a nondeterministic
      automaton with `shrink` only where, built first without it under a
      bound of its size, 192 KiB as the runs tested, it stays within
      it; and the measure of a pattern that names a class, its size
      with each class or bracket expression counted as its ranges,
      refused as past a limit at place 0 before any automaton where it
      passes 5 000. Then the calibration, on a quiet machine after the
      maintainer's word: the gate's test, through `Regex::with_options`
      and `Classes`, with the classes of 2.1's files, under `pg_c_utf8`,
      `pg_unicode_fast` and `und-x-icu`, with its groups and as a
      filter, times the patterns of 2.1 and the shapes the design's
      runs left untimed, as "The measure's calibration, at the gate"
      lists them: the negated classes of middle size in series,
      `[^[:punct:]]{1,n}` with `$` and without, `[^[:upper:]]{1,n}`,
      `[^[:lower:]]{1,n}` and `\W{1,n}`; fields of `\w` with `+`, `*`
      and `?`, three to six; the copies of `\w` written out seven and
      eight times, `\w{7}$`, `\w\w?\w?\w?\w?\w?\w?$` and
      `\w{1,4}\w{0,3}$`; every new shape with its groups. On that
      evidence the measure's weights may change, among the design's
      candidates or others the times support, and the limit and the
      bound are set so that nothing taken or refused passes 90 ms and
      the measure refuses nothing the gate shows within that without
      need; the pull request gives the times, the setting and what it
      refuses. The limit the specs pin, the lists of the scenario
      "Classes of Unicode within the crate's bounds", the proposal, the
      documentation of the limits in `Regex::new` and the design of
      pg-regex follow the values and the outcomes so set: the pins are
      set from the gate's results, and a pin that PostgreSQL's classes
      move from the design's runs is moved and written down, not a
      stop. The gate's test keeps the setting's pins, and for each
      pattern whether the measure fires; the patterns of the corpus and
      of the list written by hand that the new limit refuses are listed
      in the pull request; unit tests, by classes of the size of
      Unicode's, of the measure on the shapes, the class cut in seven
      under `{1,8}$` among them, and of a pattern that names no class of
      a size of 10 000, taken. Check: `make rust-check`; the gate's test
      in a release build on a quiet machine with `PG_REGEX_GATE_TIMES=1`,
      the median of nine, every compiling and refusal within 90 ms;
      `pg-regex-check count --compile` over the family's patterns and
      the corpus's of today, run by the maintainer, their cycles of
      compiling beside those of the commit of 2.2; the crate's tests of
      its limits, whose patterns at a bound may move, each move read and
      written down;
      `.github/scripts/check-specs.sh`; the mutants of the diff. No
      setting that holds 90 ms without needless refusals: a stop, and
      the maintainer chooses (n2), (n3) or another way, as decision 1
      says
- [x] 2.5 `pg-regex-check`: the recognizer of the forms reads the class
      escapes and names, told whether the classes of the collation are
      given; the worlds of refusals gain the tokens `\d` and
      `[[:alpha:]]`, and the crate's tests compile each of their
      patterns by `Regex::new` and by `Regex::with_options` with the
      classes of `C`; the worlds of classes of the design under `C`,
      `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, a file each under
      a megabyte and a half, their pairs narrowed where one passes it,
      each with the classes the crate's tests give the crate, derived
      from the core by the probe `regexp_like(d COLLATE x,
      '[[:name:]]')` over the characters of the world and of ASCII but
      U+0000; the files' sizes and the package's checked by `cargo
      publish --dry-run`; the list written by hand gains the lines of
      the spec's scenario "Classes written by hand, and past the corpus"
      under `C`, `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, and its
      refused patterns; the live comparison draws classes among the
      atoms of half its patterns, the classes derived the same way among
      the characters it compares, under the C locale and with
      `--icu-locale` and `--libc-locale`. The corpus made again, and the
      crate's tests read it: `the_worlds_of_classes` in
      `crates/pg-regex/tests/corpus.rs`
      compares the matches, the groups and the strings replaced, both
      ways, with regard to case and without it, under each collation,
      and `the_list_written_by_hand` the new lines. The test of the
      worlds of classes named among the checks of the contract's rule
      "PostgreSQL's answer or a refusal" of pg-regex, as a check in CI
      may gain items. Check: `cargo pg-regex-check corpus` on PostgreSQL
      master, then `git diff --exit-code crates/pg-regex/tests/corpus`
      once the files are kept; `cargo pg-regex-check compare` on
      master, with `--icu-locale en-US` and with `--libc-locale` under
      the machine's libc collations; `cargo test --locked -p
      pg-regex-check`; `make rust-check`;
      `.github/scripts/check-specs.sh`; no mutants, which leave the tool
      and the crate's tests out
- [ ] 2.6 `pg-regex-check`: `count --classes <file>` beside each mode of
      `count`, which compiles the patterns with the classes of a file
      that `classes` wrote, by `Regex::with_options`, read before any
      count; on the lines of `--compile`, the memory of each compiled
      pattern, each refusal, and the step's first try before it, with
      no class given; and the gate's
      patterns in `compare`: before its draws it writes the classes of
      `pg_c_utf8` and `pg_unicode_fast`, of `und-x-icu` where the server
      has ICU, and of the libc collation it is given, compiles the
      gate's patterns by them both ways, and fails where one is taken or
      refused otherwise than the gate's test pins for the collation
      while the server's classes of it are those of 2.1's file, and
      reports, without failing, where they differ, as under another
      version of Unicode (the maintainer's decision at the stop of 2.1),
      and where a libc collation's outcome differs from the builtin
      provider's. The guide in its `main.rs` says so.
      Tests of the tool: each new combination parsed, a file of classes
      read and refused out of order, the classes `classes` writes for
      the characters of the worlds of classes equal to the corpus's
      derived classes under its four collations. Check: `cargo test
      --locked -p pg-regex-check`; `cargo pg-regex-check compare` on
      PostgreSQL master with ICU, the gate's patterns among its checks,
      and with `--libc-locale` under the machine's libc collations;
      `cargo test --locked -p pg-regex-check --features steps`; `make
      rust-check`; no mutants, which leave the tool out
- [ ] 2.7 The entry points `tess_regex_compile` and
      `tess_regex_compile_filter` take the bit `TESS_REGEX_CLASSES`,
      `0x2`, and read with it the fields of `TessRegexCollation` after
      `ncases`, `classes`, `nclasses` and `given`, the class's codes
      `TESS_REGEX_CLASS_ALNUM` to `TESS_REGEX_CLASS_UPPER`,
      `TESS_REGEX_CLASS_ROWS_MAX` and
      `TESS_REGEX_COLLATION_CLASSES_SIZE` as the spec draws them, which
      `tessera-capi` checks in the spec's order, the count before any
      row, each field read through its own pointer, the size first, and
      a row's class checked against the nine before it is used as a
      shift or an index, and turns into the crate's `Classes`; with the
      bit clear no field after `ncases` read; `tessera/text.h`,
      `docs/kernels.md` and `test/installed/layouts.c` say so; their one
      caller, `regex_compile` of `kernels/regexp.c`, sets no new bit, so
      that no result changes until task 2.8. Rust tests: the scenarios
      "A word with classes", "Classes refused" and "Without the bit" in
      `crates/tessera-capi/tests/text.rs`, with patterns and tables
      small enough for Miri, descriptions allocated to 24 and to exactly
      44 bytes, a table not aligned to 4 bytes and rows of the classes
      9, 32 and `UINT32_MAX`, and the calls of the first in
      `crates/tessera-capi/tests/regexp_alloc.rs`; the layout test of
      `regex.rs` with the new offsets. Check: `make rust-check`;
      `RUSTFLAGS="--cfg count_allocations"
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
- [ ] 2.8 The classes in `kernels/regexp.c`: the builder of the
      characters of a class under the entry's collation, beside the
      table of cases, the one place that reaches a collation's rules:
      every scalar value but U+0000 and the surrogates, or U+0001 to
      U+007F under the C character type, as ranges, by `pg_iswalnum`,
      `pg_iswalpha`, `pg_iswdigit`, `pg_iswgraph`, `pg_iswlower`,
      `pg_iswprint`, `pg_iswpunct`, `pg_iswspace` and `pg_iswupper` on
      PostgreSQL 19 and master, and on 18 by a copy of its strategies,
      as the maintainer chose, for the C character type by the nine
      classes of its table as ranges of ASCII, the builtin provider by
      `common/unicode_category.h` with `casemap_full`, and libc in UTF-8
      by the wide functions of `info.lt`, a character past U+FFFF in no
      class where `wchar_t` is narrower, chosen by `ctype_is_c` and
      `provider`, no class under ICU on 18; a class past 4 096 ranges
      not given; a turn of the loop "regexp class" every 65 536 code
      points; the classes a pattern names by a scan of its bytes, an
      escape counted after an odd run of backslashes, `upper` and
      `lower` asking for themselves with regard to case and for `alpha`
      alone without it; an entry whose scan finds a class compiled in
      two tries, with no class, and, where that is refused and the step
      can give classes, with its classes after their probe, the entry
      gaining its value and its count only at the last try, the probe
      run with the entry still without a value; the sets built for an
      entry while it compiles, in the call's memory, and freed after,
      the first stage of decision 2; the description given with
      `TESS_REGEX_CLASSES` and the classes a pattern names. The kernels'
      module gives the builder to the test module by a function it
      reaches with `load_external_function`, as for the cases. The
      kernels' test module gains
      `tessera_test_kernels_module_regexp_classes()`: the scenarios "The
      rows the crate computes with classes" and "Each class holds the
      core's characters" over real collations resolved by name, `"C"`,
      `pg_c_utf8`, `pg_unicode_fast`, `"und-x-icu"` and the libc
      collation for a language that `test/sql/kernels_module.sql` makes,
      by release, the core's whole class by its `regexp_replace` called
      directly under the collation, the rows of `\w+` the crate's under
      the three collations of Unicode but on 18 under ICU, as (b4)
      takes it; the tries of an entry: `[:alpha:]x`
      outside a bracket expression taken at the first try with no probe;
      and a cancel at a turn of the loop "regexp class", marked by the
      injection point "tessera-loop", then the same call again in the
      same backend: the rows equal the core's, the entry compiles at the
      second call, and the cache's counts of entries, memory, compiled
      and refused patterns are as after one compiling; and a function
      the measurement plan calls under pg_pmu, the builder of one class
      or of the nine. The test is named among the checks of the rule
      "The crate computes a taken pattern" of
      `openspec/specs/regexp-functions/contract.md`, as a check in CI
      may gain items. `test/sql/types.sql` and
      `test/sql/source_scan.sql` gain the scenarios of the requirement
      "Classes of characters in batches" with their marks, the counts of
      the crate's rows read under `"C"` and `pg_c_utf8` alone, each
      expected file's diff read before it is copied, as the suites'
      patterns with `\d` become the crate's; `test/sql/parquet.sql` the
      forms among the functions of a Parquet column; `docs/kernels.md`,
      `docs/limitations.md` and `docs/parquet.md` say which classes the
      crate takes, which patterns of Unicode's classes its bounds leave
      to the core, and what PostgreSQL 18 leaves to the core. The pull
      request's Architecture reports the new loop and its turn, as the
      rule "A turn at every turn" of bounded-calls asks. Check: `make &&
      make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points, and on 19
      and 18, as the step reads `pg_locale_t` and tests of a class that
      18 does not export (CONTRIBUTING.md), the time of the kernels'
      suite read against its time at the commit before;
      `.github/scripts/check-specs.sh`; no mutants, as the diff holds no
      Rust: the check of builds with assertions and the kernels' module
      tests stand for them
- [ ] 2.9 `tessera-crosscheck` draws `\s+`, `\w+`, `\D`, `[[:alpha:]]+`,
      `[^[:alnum:]]`, `[\w.-]+` and `[[:upper:]]` in its patterns of
      `regexp_replace`, of the matches and of the filters, under
      `REGEXP_COLLATIONS`, and `***:\d+` in place of `\d+` as the
      pattern the crate refuses; its edges of text gain `U+00A0`, `٣`,
      `Ⅷ`, `U+3000` and `𝟘`; in
      `tools/tessera-crosscheck/src/generate.rs` and `src/schema.rs`,
      with the comment of `REGEXP_PATTERNS`, which says `\d+` is left to
      the core, and its test of the patterns drawn. The new choices
      change the random stream, so a kept seed draws other queries after
      this task; its README says so and which patterns Tessera computes.
      Check: `cargo test --locked -p tessera-crosscheck`; `make
      crosscheck SEED=1 QUERIES=2000`
- [x] 2.10 The stack the crate takes, the maintainer's decision of
      2026-12-07, way 1. First the frames: the walkers of each
      concatenation of the engine's tree held in boxes and built in a
      function of their own, out of line, counted in
      `Engine::memory_usage`, so that the recursion that builds the tree
      holds pointers at each level; and in `tessera-capi` the answers of
      a compiled value on the heap. No outcome changes: the gate keeps
      its pins. Then the bound: the crate's documentation at
      [`Regex::new`](../../../crates/pg-regex/src/lib.rs) says the stack
      compiling and each call take in a build that optimizes it and its
      dependencies, and that it promises none for a build that optimizes
      nothing; the README links it; a requirement of its own in the
      delta spec of pg-regex and a new rule of pg-regex's contract, "No
      more of the caller's stack than documented", keep it. Then the
      step: `kernels/regexp.c` calls the core's `check_stack_depth()`
      before it compiles an entry, and nothing else changes: no room
      read, no rows left to the core for it, nothing cached otherwise.
      Tests: `crates/pg-regex/tests/stack.rs`, the deepest shapes a
      search found, not the deepest the limits allow: 32 groups side by
      side before a part nested 16 deep by `?`, by `*`, by `?` over
      `[^a]` and by `*` over `.*`, before 5 levels by `{2}` inside 11 by
      `?`, and before 10 levels by `{2}` over `[^a]` inside 6 by `?`,
      which a limit refuses once the tree is built; 15 groups nested
      around 17 and a starred part; 15 levels not capturing around 32
      groups, alone and before a starred part; 32 groups 16 deep,
      `y?(y?)` 32 times before an `x`, 32 groups of `(.+)` joined by `/`
      and of `(a+)` joined by `-`, 16 groups nested, a pattern of 1 000
      characters; with their groups and as filters, with regard to case
      and without it, and patterns of the classes of Unicode of the
      gate's files, compiled and called, or refused, each on a thread of
      its own named after the shape, 32 KiB below the documented bound
      in a release build, or, where `cfg(debug_assertions)` is on, as in
      the crate tested alone with its dependencies unoptimized, on
      1 MiB, at least one and a half times the most the shapes took with
      nothing optimized, which checks no bound;
      `crates/tessera-capi/tests/regexp_stack.rs`, the same shapes
      through the entry points, with the flag of case and a table of the
      cases of ASCII and without it, 32 KiB below the crate's bound in a
      release build and below 384 KiB where `cfg(debug_assertions)`
      stands for the workspace's dev profile of debug kernels, the
      smaller of 320 and 384 KiB that is at least one and a half times
      the most measured there through the entry points, left out under
      Miri; `tessera_test_kernels_module_regexp_stack()`, a compiling
      with the stack's base put past `max_stack_depth`: the core's
      error, 54001, the entry kept without a value, and with the base
      restored the same call compiling it, with its scenario in the
      delta spec of regexp-functions; the test of the counts back on a
      test's thread. Documents: the crate's rustdoc and README; the
      design of pg-regex, on the boxed walkers; `docs/kernels.md`, the
      check before compiling and the bound each build relies on; the
      roadmap's "Not placed" entry on a debug build that overflowed
      compiling 32 groups `y?(y?)` removed, and the frames of
      `gather_exec` and `merge_rows` added to the entry on Gather's
      frame. Check: `make rust-check`, which runs the bounds in both
      profiles; `cargo test -p pg-regex --test stack` with the
      workspace's optimization of the automata crates taken away by
      `--config`, which passes; `cargo public-api -p pg-regex -sss`,
      unchanged; the tests of allocations of the crate and of
      `tessera-capi`; Miri over `tessera-capi`; `make installcheck` on
      PostgreSQL master with assertions, and the kernels' suite with the
      check deleted, which fails; the release gate;
      `tools/binary-stack-usage` over `tessera_kernels`; the fuzz
      target; the mutants of the diff; `.github/scripts/check-specs.sh`

## 3. The count

- [ ] 3.1 The design's measurement plan on an idle machine, after the
      maintainer's word, on PostgreSQL 19rc2 built for release with ICU
      and pg_pmu: the stand's `datlocprovider`, `datcollate` and
      `datctype` written into the record; `tessera-bench --base <the
      commit of 2.2> --disasm --module kernels`, its loops read against
      the base's before any run with counters; the run that builds both
      sides and measures nothing, which ends with its expected error;
      the six counts against the base of 2.2, cycles then instructions,
      each with `--deadline 300` and none run again; the classes of `C`,
      `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu` written by
      `pg-regex-check classes`, the family's columns and strings by
      `\copy`, and the counts of the crate alone by `count --classes`,
      in cycles run by the maintainer and in steps at the default
      budget, which show no string of the family given up and no batch
      in a second call, their cycles a step over the strings of many
      scripts set beside the budget's 17, and `--compile` with the
      memory of each pattern and each refusal; the probe of one class
      and of the nine by the test module's function under pg_pmu's
      `EXPLAIN (ANALYZE, PMU)`, and the first and the second execution
      in a new session, end to end, with the control of `[:alpha:]`
      outside a bracket expression; then one timed run of the cases
      whose automata grow, read beside the cycles, a contradiction a
      stop for the maintainer. Past a threshold, a stop for the
      maintainer's decision; past the threshold of the probe, the
      second stage of decision 2 put to him, which a pull request of
      contracts and designs would then open. Check: the counts and the
      ids of the runs in the pull request's Performance item

## 4. The close

- [ ] 4.1 First the outcome, in the description of the pull request that
      closes the change, as "Closing a change" of `CONTRIBUTING.md`
      asks, approved by the maintainer; every "Verified by: pending" of
      the change's specs replaced by the tests that show it. Then
      `openspec archive regexp-class-escapes --yes`, the folder it makes
      under `openspec/changes/archive/` deleted; the record of the count
      kept in `docs/benchmarks/<date>-regexp-class-escapes/`, as
      `docs/measuring.md` asks, with the stand's locale; the Purpose of
      `openspec/specs/pg-regex/spec.md` naming the classes given by a
      caller, and of `openspec/specs/regexp-functions/spec.md` the
      classes computed in batches; the change's design written into
      `openspec/specs/regexp-functions/design.md` and, for the classes
      in the parser and the worlds of classes,
      `openspec/specs/pg-regex/design.md`, whose "Files" name only
      tracked paths; the forecasts of both contracts brought up to date;
      the entry `regexp-class-escapes` leaves the roadmap;
      `regexp-constraints` says that its bounds of a word read the class
      `alnum` and `_` that `Classes` gives for a collation's characters
      of a word, and `regexp-brackets-and-escapes` that a `\` inside a
      bracket expression is taken for the class escapes alone, the
      others left to it; the findings the maintainer has not decided go
      to "Not placed": the item of PostgreSQL 18 under ICU widened to
      the classes, the patterns of Unicode's classes of letters the
      crate's bounds and its measure leave to the core, and the
      collating elements, the equivalence
      classes and a `[` as a plain member of a bracket expression, which
      no entry takes; the design of each capability written with no
      date, no task and no entry of the roadmap, as CONTRIBUTING.md asks
      of a capability's documents. Check:
      `.github/scripts/check-specs.sh`, which finds no pending "Verified
      by" once the change is archived
