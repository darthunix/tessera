## 1. The proposal

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer, his answers of 2026-12-09 to the design's eight
      questions written into its "Decisions of the maintainer" with
      their date and followed through the artifacts; probes P1, P2 and
      P3 ran on 2026-12-09, their outcomes and his decision after P3
      written into the design; the roadmap's entry `regexp-constraints`
      names the change, and its What and Known follow the design: the
      anchors anywhere and the bounds of a word under every collation,
      the strings past ASCII given up to the core, the calls of the
      first match that say so, the walks given their neighbours. Check:
      `openspec validate regexp-constraints --strict`;
      `.github/scripts/check-specs.sh`
- [ ] 1.2 A pull request of its own, on a branch of its own, that
      changes nothing but contracts and designs, as the maintainer
      decided on 2026-12-09: the words of the rule "The crate computes a
      taken pattern" of `openspec/specs/regexp-functions/contract.md`
      widened as the design's decision 10 quotes them, its check by an
      agent's review naming the step's rows of the filter, the match and
      the find given up; with what the rule costs, the ways weighed and
      why its words of today cannot hold, and the reasons written into
      `openspec/specs/regexp-functions/design.md` as a decision. The
      maintainer decides it by the merge, before task 2.5.
      Check: `.github/scripts/check-specs.sh` with `SPECS_BASE` the base
      of the pull request, whose check of contracts warns of the changed
      rule as the rules of contracts say

## 2. The constraints

- [x] 2.1 `bench/pg/regexp.sql` gains the design's thirteen cases, each
      naming its collation but `regexp_q29_az`, and makes once the table
      `bench_regexp_padded`, `bench_regexp`'s `x` and `u` with none to
      three spaces before and after, with no tab; their names join the
      two lists of cases whose plans the family writes to `plans.txt`;
      `bench/pg/README.md` describes them. No code changes: this commit
      is the base of the count. Check: on a local cluster with ICU, its
      database's `datlocprovider`, `datcollate` and `datctype` read and
      written into the pull request; each new case run once with
      `EXPLAIN (VERBOSE)`, its plan a batch node's, the calls with a
      constraint computed by the step's rows of the core and
      `regexp_trim_twice`, `regexp_trim_url_twice`, `regexp_word_absent`
      and `regexp_slash_www` by the crate; the results of
      `regexp_trim_g` and `regexp_trim_twice`, of `regexp_trim_url_g`
      and `regexp_trim_url_twice`, of `regexp_anchor_branch` and
      `regexp_slash_www`, and of `regexp_q29_az` and `regexp_q29` equal;
      every string of `bench_regexp_scripts` holding a character past
      ASCII, and none holding `photo`, by a query each, their counts
      written into the pull request; no count
- [x] 2.2 The walks given their neighbours, with no new form taken.
      First the diagnosis that the roadmap's entry `pg-regex-boundary`
      asks of a sixth departure, for the whole change, the changes of
      the crate's API of tasks 2.5 and 2.6 among it, written into the
      pull request's Architecture as the design's decision 10 lists it;
      a boundary worn is a stop before anything is added. Then, in
      `crates/pg-regex/src/automata.rs`, from the shape of the code the
      maintainer took after probe P3, the choice of the start state and
      the step on the byte after the piece inline in each walk, each
      walker asks its automaton for the start states of no byte, of a
      byte of a word and of another byte, and looks behind where they
      differ, with no walk of the expression; it looks ahead where its
      expression holds `End` or a bound anywhere,
      `properties().look_set()`, and a walker read backward where it
      holds `Start` or a bound; one that looks behind keeps the three
      states, and each walk starts in the one of the byte before its
      piece; one that looks ahead ends a walk inside the string by the
      byte after its piece, at the string's end by the end of the input;
      the walk back the mirror; a walker that looks at no neighbour
      keeps its one start state and the end of the input; the settled
      states of a walker that looks ahead ask a match after the first
      byte of every character, from every start state kept. Tests in
      `automata.rs` over expressions built by hand with `regex-syntax`'s
      assertions: walks over a piece inside a string, forward and back,
      that see the bytes beside it, `Start` from a place past 0 and
      `End` before the string's end among them; a walk whose constraint
      is followed by a part that may be empty, as `ab\yc?` forward over
      the piece `0..2` of `abx`, which ends no match at 2, as `x` makes
      no bound, and of `ab x`, which ends one there, so that a walker
      taken for one that looks at nothing, which would feed the end of
      the input, fails it; and one where it is preceded by such a part,
      as `x*^a` back to a place past 0; the settled states of
      expressions that end in a bound or in `End`; a walker of an
      expression with no assertion keeping one start state, and one of
      `photo\y` keeping one start state too. The documentation of the
      walks in the code says what each gives its automaton. Check: `make
      rust-check`; `cargo test --locked -p pg-regex`; `cargo test
      --locked -p tessera-capi`; `RUSTFLAGS="--cfg count_allocations"
      CARGO_TARGET_DIR=target/count-allocations cargo test --locked -p
      pg-regex --test alloc`; `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points, whose
      check compares every row the crate computes with the core's
      function, as this commit changes every walk the step runs; the
      mutants of the diff, `mutants.toml`'s exclusions by line moved
      where the diff shifts them; and the first part of the design's
      measurement plan, against the commit of 2.1, on an idle machine
      after the maintainer's word, as this commit changes the walks of
      every pattern: `tessera-bench --base <the commit of 2.1> --disasm
      --module kernels` with `--function` for the walks, `find_apart`
      and `next_match`, read against P3's figures of that shape in the
      design: every loop over the bytes the base's but the walk within
      of `divide::<u64>`, one load from the stack more, and the
      instructions added before and after a walk, each written into the
      pull request; the run that measures nothing; the five counts of
      the controls, cycles in two rounds and instructions in one round a
      side, each with `--deadline 300` and none run again, their ids in
      the pull request's Performance item. Past a threshold of those
      counts, within their spread, at most 2 per cent more instructions,
      the guards within 5 per cent, this task makes, with no new stop,
      the copy of the search for the walkers that look, chosen once a
      call, so that the walks of a pattern that looks at nothing are the
      base's, and counts the controls again; past a threshold of the
      disassembly or of the counts after it, a stop for the maintainer
- [x] 2.3 The anchors, once 2.2 is merged; from this commit the step
      computes their rows, so it brings their checks in SQL too.
      - The crate: in `crates/pg-regex/src/parse.rs`, `^`, `$`, `\A` and
        `\Z` read as nodes of a constraint anywhere a part may stand;
        the flags `start` and `end` taken as the design's decision 2
        says, first `start`, then `end`, each where what is left is not
        empty, so that each pattern the crate takes today parses as
        today, `^$` is `start` and a node `$`, and a pattern with a flag
        keeps its nodes; a quantifier right after a constraint refused,
        with its reason and place, and a quantified part that holds a
        constraint taken where the forms take any group that does not
        capture, so that `(^)+` is refused with its groups, a quantified
        group that captures, and taken read without them, as `(?:^)+`;
        the four reasons of today's anchors gone. `hir` makes `Start`
        and `End`; the literals' runs pass through a constraint
        (`literals.rs`); `tree.rs` gains the new node's arm, a plain
        leaf, and its head comment the plain node a constraint elsewhere
        keeps. The model's node of a constraint for the anchors, its
        relation over the whole string. The documentation of
        `Regex::new`, of the calls over strings and the crate's page,
        with the example of the trim.
      - The tests of the crate: `forms_refused` and `limits` with the
        new reasons; a unit test of the parsed pattern and the flags of
        the anchored patterns of the list written by hand and of `^^a`,
        `a$$`, `^$`, `(^|/)x$`, `^a|b` and `(^a)`; the property tests
        against the model drawing anchors as parts of their own, never
        followed by a quantifier, in groups that may be quantified where
        they capture nothing, both ways, with regard to case and without
        it, for the first match, the first match from a start and every
        match; the gate `the_classes_of_unicode` with the design's
        patterns of anchors under the classes of Unicode, their pins in
        `crates/pg-regex/tests/support/gate.rs`; the test of allocations
        and the fuzz target with anchors.
      - The tool: the recognizer of the forms learns the anchors and the
        refusals; the worlds of refusals made again, as their files hold
        its verdicts; the anchors' part of the world of constraints,
        `constraints.txt`, with quantified groups that hold an anchor,
        and its test `the_world_of_constraints`; the generators of the
        world draw them; the list written by hand moves `^a|b`, `a|b$`,
        `^a|b$`, `a^b` and `a$b` to the patterns taken, with strings
        chosen for each, and gains the trim over padded strings,
        `(^|/)x`, `x(,|$)`, `^$`, `^` and `$` alone with every match
        replaced, `^^a`, `a$$`, `(^|/)x$`, `\A` and `\Z` beside `^` and
        `$`, `^a|b` from a start past the first character, `x*^\w+` from
        the third character over `abab` and `(ab$c?|a)(b*)` over `abx`,
        whose anchor an empty part follows or precedes, the statements
        of the design's decision 5 that hold no bound, `(?:^a)*b` over
        `ab` and `aab` and `(^)+x` without its groups, taken, and the
        refusals `^*`, `\A*`, `[\A]` and `[\Z]` and `(^)+` with its
        groups; `forms_refused` gains `[\A]`, `[\Z]` and `(^)+` with
        their places.
      - Every test that holds a pattern with an anchor inside as a
        refused sample changes in this commit, as its failing check
        shows; the one known is `regexp_patterns_refused` of
        `crates/tessera-capi/tests/text.rs`, whose `^a|b` the crate now
        compiles.
      - The step: `test/tessera_kernels_module_test.c` and
        `test/sql/kernels_module.sql` gain
        `tessera_test_kernels_module_regexp_constraints()` with the
        anchors' patterns, which joins the "Checked by" of the rule "The
        crate computes a taken pattern" of
        `openspec/specs/regexp-functions/contract.md`, as a check in CI
        may gain items; `test/sql/types.sql` and
        `test/sql/source_scan.sql` the marks of the scenarios "Filters,
        matches and replacements with anchors" and "The core's errors of
        a constraint", its invalid patterns given by a subquery but the
        constant pattern of `~` that the planner compiles, each expected
        file's diff read before it is copied; `docs/limitations.md` and
        `docs/kernels.md` say that the crate takes the anchors anywhere.
      - The "Verified by" of every scenario whose test now exists
        written; the others stay pending until their task.
      Check: `cargo pg-regex-check corpus` on PostgreSQL master, 19 and
      18, each changed file's diff read before it is kept, then `git
      diff --exit-code crates/pg-regex/tests/corpus` on the others;
      `cargo test --locked -p pg-regex`; `cargo test --locked -p
      pg-regex-check`; `cargo test --locked -p tessera-capi`; `make
      rust-check`; `cargo public-api -p pg-regex -sss` against
      `openspec/specs/pg-regex/public-api.txt`, unchanged; `cargo
      publish --dry-run --locked -p pg-regex`; `RUSTFLAGS="--cfg
      count_allocations" CARGO_TARGET_DIR=target/count-allocations cargo
      test --locked -p pg-regex --test alloc`; the fuzz target, in
      `crates/pg-regex/fuzz` on the pinned nightly of `fuzz.yml`, `cargo
      fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`
      and `cargo fuzz build`, its run CI's; `cargo test --release
      --locked -p pg-regex the_classes_of_unicode` for its pins, which
      also builds the binary of the unit tests, which holds the gate,
      whose path `cargo test --release --locked -p pg-regex --no-run`
      prints on the line `unittests src/lib.rs`, not one of the three
      binaries of the integration tests; then its times on a quiet
      machine, after the maintainer's word, by three runs of that binary
      itself, one a collation, so that the alarm stops the process that
      runs the tries and the 300 s hold the tries alone:
      `PG_REGEX_GATE_TIMES=1 PG_REGEX_GATE_COLLATION=<pg_c_utf8,
      pg_unicode_fast, und-x-icu> perl -e 'alarm 300; exec @ARGV' <the
      binary> the_classes_of_unicode --nocapture --test-threads=1`, as
      macOS has no `timeout` and an alarm on `cargo` would leave the
      binary running; each outcome kept in the pull request, a run the
      alarm killed among them, and a compiling or a refusal past 90 ms a
      stop for him; `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points;
      `.github/scripts/check-specs.sh`; the mutants of the diff,
      `mutants.toml`'s exclusions moved where the diff shifts them
- [x] 2.4 The bounds of a word under the C character type, once 2.3 is
      merged; from this commit the step computes their rows under such a
      collation, so it brings their checks in SQL and the step's scan
      too. No string is given up yet: a bound is taken where `alnum` is
      given whole and holds the ASCII letters and digits and no other
      character, and refused where it holds more, until task 2.5.
      - The crate: in `parse.rs`, `\y`, `\Y`, `\m`, `\M`, and `[[:<:]]`
        and `[[:>:]]` as a whole bracket expression, read as nodes of a
        constraint; the test of `alnum` compared as characters, so that
        ranges that touch, as `0-4` and `5-9`, are taken; refused at
        their `\` or `[` where it is not given or its characters of
        ASCII are not the letters and digits, and, in this commit, where
        it holds characters past ASCII, with their reasons; `[[:<:]]`
        inside a larger bracket expression refused as today; a
        quantified group that holds a bound taken, as `(?:\y)?`. `hir`
        makes `WordAscii`, `WordAsciiNegate`, `WordStartAscii` and
        `WordEndAscii`; in `search.rs`, an engine whose pattern holds
        `\Y` takes a start of the walk back only where a character
        begins or at the string's end, for the first match and for the
        marks of every match, the others the closure of today. The model
        reads a bound on characters, a character of a word an ASCII
        letter, a digit or `_`. The documentation of
        `Regex::with_options`.
      - The tests of the crate: unit tests of each bound taken and of
        the refusals; the starts of `\Y` inside `é`; the property tests
        by the classes of `C` over strings of letters, digits, `_`,
        spaces and characters of two to four bytes, the bounds drawn as
        the anchors are; the test of allocations with a bound and `\Y`
        over characters of several bytes; the fuzz target's invariant of
        the readings given its exception, a bound refused by drawn
        classes, and the input that shows it, `\y` with an empty
        replacement, kept as the unit test `a_bound_by_other_classes`.
      - The tool: the recognizer learns the bounds, read with the
        classes of `C`; the token `\y` joins the second world of
        refusals, made again; the bounds' part of the world of
        constraints; the list written by hand moves `\y` and `[[:<:]]`
        to the patterns taken, puts `[[:<:]a]` among those refused, and
        gains `\yword\y` over the strings of the specs, `\m\w+\M`,
        `[[:<:]]a`, `a[[:>:]]`, `\Y` beside `é`, every match of `\yab`
        replaced by `X` over `abab` and `ab ab` from the first and the
        second character, `x*\y\w+` from the third character over `abab`
        and `(ab\yc?|a)(b*)` over `abx`, whose bound an empty part
        precedes or follows, `(?:\y)?a`, the same without regard to
        case, the bounds' statements of decision 5, and the refusals of
        the bounds, `[\y]` and `[\m]` among them, which `forms_refused`
        gains with their places too.
      - Every test that holds a pattern with a bound as a refused
        sample, as `\y` in `forms_refused` and `[[:<:]]` among the
        refusals of the classes, changes in this commit, as its failing
        check shows.
      - The step: `regex_classes_named` of `kernels/regexp.c` names
        `alnum` for a bound, the escapes `y`, `Y`, `m` and `M` after an
        odd run of backslashes and `[[:<:]]` and `[[:>:]]`, under a
        collation of the C character type, where it is probed over ASCII
        alone and given whole; elsewhere not yet, so that the crate
        refuses the bound with no probe, the other classes a pattern
        names probed as today; its comment says so.
        `tessera_test_kernels_module_regexp_constraints()` gains the
        bounds' rows under `"C"`; `test/sql/types.sql` and
        `test/sql/source_scan.sql` the marks of the scenario "Filters,
        matches and replacements with bounds of a word" under `"C"`,
        `"POSIX"` and `ucs_basic`, each expected file's diff read before
        it is copied; `docs/limitations.md` and `docs/kernels.md` say
        that the crate takes a bound under those collations.
      - The "Verified by" of every scenario whose test now exists
        written.
      Check: as 2.3, the fuzz target's build among them, but for the
      gate, which the bounds do not reach; and `make installcheck` on 19
      and 18 too, as the step reads the collation's `ctype_is_c`
      (CONTRIBUTING.md)
- [x] 2.5 The strings given up, once 1.2 and 2.4 are merged: the
      interface the maintainer asked extended, the crate's API as he
      decided it, the masks of the C API and their callers, shown by the
      bounds beside `\w` under the collations of Unicode's classes,
      which the step gives `alnum` whole today, as `\y\w+\y` under
      `pg_c_utf8`, so that every part has a row given up to show it. The
      class over ASCII alone waits for 2.6.
      - The crate: the bounds taken where `alnum`'s characters of ASCII
        are the letters and digits, whatever it holds past them; the
        check of a string's bytes for a byte past ASCII, a unit of a
        step a byte, after the steps that read no bound and before the
        first walk, as the design's decision 4 lists them, for a pattern
        whose bounds read an `alnum` that holds characters past ASCII,
        the comment of `Regex::answer_each` saying that a string its
        dropped check would have answered may be given up instead; the
        answer given up of `find_batch` and `find_batch_from`, read by
        `Captures::matched`, which gives `Result<bool, CallError>`, as
        `CallError::GaveUp`, with the documentation and the debug
        assertion of `Captures::get`; `CallError::GaveUp` of `find`,
        `Matches::next_match` and `Replacement::replace_every`, and of
        `Replacement::length` and `write` given an answer given up; the
        documentation and the `Display` of `CallError::GaveUp` with its
        second reason; the bound of `find_batch` grown by a step a byte
        for such a pattern. The documentation of each call, and the
        snapshot `openspec/specs/pg-regex/public-api.txt`, the line of
        `Captures::matched` changed.
      - The tests of the crate: every caller of `matched` in them and in
        the fuzz target; unit tests of each call over strings of ASCII,
        with `é`, `中` and `𝟘`, and with `é` and without the literal, by
        the classes of `pg_c_utf8`, and of the patterns that give none
        up; the property tests by drawn classes whose `alnum` holds
        characters past ASCII, a string given up only where it holds a
        byte past ASCII, one with such a byte answered with no match,
        and every string of ASCII as the model; the budget's tests of
        the check, its bound grown and a step less; the test of
        allocations with strings given up; the fuzz target's comparison
        with the model as the design's decision 8 says; the gate
        `the_classes_of_unicode` with `\y\w+\y`, `\y\w{1,20}\y`,
        `\y\w{1,4}` and `\y\w{1,5}`, their pins in
        `crates/pg-regex/tests/support/gate.rs` under the three
        collations.
      - The tool: the recognizer (`forms.rs`) reads a bound with the
        classes of each collation of the worlds of classes; the list
        written by hand (`hand.rs`) gains `[[:<:]]`, `[[:>:]]` and
        `\y\w+\y` under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`,
        over strings of ASCII and with characters past ASCII, with the
        literal and without it, and the corpus files are made again;
        `crates/pg-regex/tests/corpus.rs` takes an answer given up where
        the string holds a byte past ASCII and the collation's `alnum`
        goes past ASCII, and compares every other answer with the
        core's; `count.rs`: `split` puts the answers given up into a
        part of their own, `first` and `first_from` pack the answers
        kept as the C entry points pack them before they size and write,
        and count the answers given up as given up past ASCII, as a
        first match never passes its own budget, while `every` counts
        its strings given up together, past their own budget or past
        ASCII, as the one error tells them no further, and the line says
        so; its tests `the_split_divides_the_strings_by_the_match`,
        `a_budget_of_the_first_match` and
        `a_budget_of_the_first_match_from_a_start` with a batch whose
        strings given up lie among strings answered; `compare.rs`:
        `compare_one` sizes and writes its replacements over the answers
        kept, the answers given up and their strings left out together,
        each string's place kept for the comparison, and the strings
        given up counted, so that CI's comparison holds from this
        commit, and its reading of `matched`.
      - The C API: `tess_text_regexp_find`, `tess_text_regexp_filter`
        and `tess_text_regexp_match` gain `TessRowMask *given_up` after
        `unfinished`; `tess_text_regexp_find_from` sets there the
        strings given up past ASCII too; the order of the masks and the
        answers packed in `find` and `first_from`, as the design's
        decision 6 says, the writers' comments saying why their zip
        holds; their comments in `include/tessera/text.h` and
        `crates/tessera-capi/src/c/regex.rs`. The masks and the packing
        made by one function of a word's outcomes, with plain unit
        tests, and proven by Kani in
        `crates/tessera-capi/src/c/regex/proofs.rs` within the bounds
        the design's decision 8 states, written in the file's head. In
        `crates/tessera-capi/tests/text.rs`,
        `regexp_calls_within_a_budget` and
        `regexp_from_a_start_given_up_and_not_finished` gain the word of
        rows given up before, between and after rows answered, as the
        design's decision 8 lists it: found and written, filtered, also
        negated, and matched; found from a start for `n` of 0, 1 and 2
        and written; the find and the find from a start with no bound of
        the budget, with one that ends in the sizing of `an photo`, and
        with one that ends in the sizing of `x y`, so that `é photo é`
        is not finished and not given up, the filter and the match,
        which size nothing, with no bound; with no skip under Miri; the
        tests of too little room pass the new masks and read them
        unchanged after a failed call; `regexp_alloc.rs`, with a word
        with rows given up, and `regexp_stack.rs` pass the new
        arguments.
      - The step: the rows of the new masks given to the core's
        function, a row at a time after a turn of "regexp core row",
        counted among the strings given up, for the filters,
        `regexp_match` and its subscript, `substring` and
        `regexp_replace` without `g`; the filter's and the match's calls
        leave the rows given up out of their `done`; its comments and
        the file's head say so.
        `tessera_test_kernels_module_regexp_constraints()` gains the
        rows of `\y\w+\y` under `pg_c_utf8`, those of ASCII by the crate
        and the others given up, counted, by the core's function.
        `test/sql/types.sql` and `test/sql/source_scan.sql` gain the
        rows of `\y\w+\y` under `pg_c_utf8` and `"und-x-icu"` among the
        marks of the bounds, over rows of ASCII and rows with characters
        past ASCII, each expected file's diff read before it is copied;
        `docs/limitations.md` and `docs/kernels.md` say which rows the
        crate gives up.
      - The "Verified by" of every scenario whose test now exists
        written.
      Check: as 2.4, the fuzz target's build among them, but `cargo
      public-api -p pg-regex -sss` against the snapshot as this task
      changes it, not unchanged; `cargo test --release --locked -p
      pg-regex the_classes_of_unicode` for its pins, then its times by
      the three timed runs of 2.3 on a quiet machine, after the
      maintainer's word, a compiling or a refusal past 90 ms a stop for
      him; `cargo kani --harness-timeout 1500 -Z unstable-options -p
      tessera-capi` as CI runs it, on a quiet machine after his word, a
      harness past the timeout a reason to narrow its bounds and say so
      in the file's head; `MIRIFLAGS="-Zmiri-disable-isolation
      -Zmiri-recursive-validation" cargo miri test --locked -p
      tessera-capi --lib --tests`, as CI runs it, on the pinned nightly,
      over the unit tests of the masks' function, `text.rs` and
      `regexp_alloc.rs` among them, its time beside that of the job's
      last run; `cargo test --locked -p pg-regex-check`; `make
      installcheck` on master, 19 and 18; then the second part of the
      design's measurement plan, on an idle machine after his word: the
      disassembly of the shared paths and the five counts of the
      controls against the commit of 2.1, each with `--deadline 300` and
      none run again, their ids in the pull request's Performance item,
      past a threshold a stop for him. The production code of the
      commit, the crate's, the C API's, the step's and the tool's, about
      300 lines by estimate, stays under the 500 of CONTRIBUTING.md;
      past it, the commit says why it is not split
- [x] 2.6 The bounds alone under every collation, once 2.5 is merged:
      the class over ASCII alone, said by the bit alone, as the
      maintainer decided on 2026-12-09.
      - The crate: `Classes::with_ascii`, whose ranges lie within
        U+007F, read by the bounds alone; a form that would read such a
        class past ASCII, as `\w`, `\W` and `[[:alnum:]]`, refused; the
        check of bytes of 2.5 made for a pattern whose bounds read such
        a class too, as for an `alnum` that holds characters past ASCII;
        the documentation of `Regex::with_options`; the snapshot
        `public-api.txt`, a line more. Its tests:
        `classes_ascending_and_apart` with a range past U+007F given
        over ASCII alone, `refusals_with_classes` with `\w`, `\W` and
        `[[:alnum:]]` by an `alnum` given over ASCII alone, unit tests
        of `\yphoto\y` and `\y[0-9]+\y` by such a class over strings of
        ASCII, each answered as by the classes of `C`, with `é` and a
        digit or `photo`, each given up, and with `é` and neither, each
        answered no match or given up; and the property tests by such a
        class.
      - The C API: `TESS_REGEX_CLASSES_ASCII`, `0x4`, beside
        `TESS_REGEX_CLASSES`, `alnum` given over ASCII alone, read by
        `Classes::with_ascii`; the bit without `TESS_REGEX_CLASSES`,
        without `alnum` in `given`, or with a row of `alnum` past
        U+007F, each failing the call; no field of the description;
        their comments in `include/tessera/text.h` and
        `crates/tessera-capi/src/c/regex.rs`; `test/installed/layouts.c`
        checks the bit's value. `classes_refused` gains those three
        errors and `\w+` refused with both bits;
        `regexp_calls_within_a_budget` gains `\y(ph)oto\y` compiled with
        both bits by an `alnum` over ASCII alone, over the same word.
      - The step: `regex_classes_named` names `alnum` over ASCII alone
        for a bound outside the C character type, unless the pattern
        reads `alnum` whole, as `\w` does; `regex_classes` builds a
        class so named over U+0001 to U+007F and sets the call's bit
        `TESS_REGEX_CLASSES_ASCII`; its comments say so.
        `regexp_class_tries` of `test/tessera_kernels_module_test.c`,
        between its attach and detach of "tessera-loop", gains three
        calls of `regexp_class_compiled`: a bound alone under
        `pg_c_utf8`, one turn and taken; a bound alone under `"C"`, one
        turn and taken; `\y\d+` under `pg_c_utf8`, the turns of the
        probe of `digit` and one more, and taken;
        `regexp_class_compiled` gains the count of rows the crate
        computes, `REGEXP_COMPUTED` for its calls of today, the rows of
        ASCII alone of its fixture for a bound under `pg_c_utf8`, and
        asserts apart that the count of strings given up moves by the
        others; tested by
        `tessera_test_kernels_module_regexp_classes(:'kernels_module')`.
        `tessera_test_kernels_module_regexp_constraints()` gains the
        rows of `\y[a-z]+\y` and `\yphoto\y` under `pg_c_utf8`, those of
        ASCII by the crate, the others by the crate as no match or given
        up, counted, and computed by the core's function.
        `test/sql/types.sql` and `test/sql/source_scan.sql` widen the
        marks of the bounds to `pg_c_utf8` and `"und-x-icu"`, and gain
        those of "Constraints under the default and libc"; each expected
        file's diff read before it is copied; `docs/limitations.md` and
        `docs/kernels.md` say so.
      - The tool: `count.rs` gives a pattern whose bounds alone read
        `alnum` the class over ASCII alone, by `Classes::with_ascii`, as
        the step gives it, and says so in its line of the classes; its
        test of the readings.
      - The "Verified by" of every scenario whose test now exists
        written.
      Check: as 2.5, but for the count of the controls, which this
      task's paths of compiling do not reach, for Kani, whose function
      it does not change, and for the gate's timed runs, as it changes
      no pin of the gate; `cargo public-api -p pg-regex -sss` against
      the snapshot as this task changes it; the strict Miri as in 2.5;
      `make installcheck` on master, 19 and 18
- [x] 2.7 The live comparison. The generator of `compare` in
      `tools/pg-regex-check/src/compare.rs` draws the constraints under
      the C locale with the restrictions of the property tests: a
      constraint a part of its own, never followed by a quantifier, and
      a group that holds one quantified only where it captures nothing,
      so that it draws no form the crate refuses for them; `compare`
      compiles a pattern with a bound by the classes it derives under
      each other collation, and expects by the `alnum` it derived, not
      by the collation's name: where its characters of ASCII are the
      letters and digits, the crate's answers compared for every string
      of ASCII alone, and, where the class holds more, as under
      `pg_c_utf8`, ICU and CI's libc locales, every string with a
      character past ASCII either given up, counted as the comparison
      counts the strings given up today, or answered and compared, which
      the design's decision 4 makes no match; a refusal where its
      characters of ASCII differ; else the run fails;
      `the_world_of_constraints` is named among the checks of the
      contract's rule "PostgreSQL's answer or a refusal" of pg-regex, as
      a check in CI may gain items. The "Verified by" of the scenarios
      "Anchors by hand, from a place, and past the corpus" and "Bounds
      by hand, from a place, and past the corpus" finished. Check:
      `cargo pg-regex-check compare` on master, with `--icu-locale
      en-US` and with `--libc-locale` under the machine's libc
      collations; `cargo test --locked -p pg-regex-check`; `make
      rust-check`; `.github/scripts/check-specs.sh`
- [ ] 2.8 `tessera-crosscheck` draws the design's seven patterns of
      constraints in `regexp_replace`, the matches and the filters,
      under `REGEXP_COLLATIONS`, in
      `tools/tessera-crosscheck/src/generate.rs`, with the comment of
      `REGEXP_PATTERNS` and its test of the patterns drawn. The new
      choices change the random stream, so a kept seed draws other
      queries after this task; its README says so and which patterns
      Tessera computes. Check: `cargo test --locked -p
      tessera-crosscheck`; `make crosscheck SEED=1 QUERIES=2000`

## 3. The count

- [ ] 3.1 The third part of the design's measurement plan, the new
      cases, on an idle machine, after the maintainer's word, on
      PostgreSQL 19rc2 built for release with ICU and pg_pmu, against
      the base of 2.1: the stand's locale written into the record; the
      run that builds both sides and measures nothing, which ends with
      its expected error; the five counts of the new cases beside their
      twins, cycles in two rounds, then instructions in one round a
      side, each with `--deadline 300` and none run again; no count of
      2.2 or 2.5 that passed repeated; the classes of `C` and of
      `pg_c_utf8` by `pg-regex-check classes`, the columns `p`, `v`, `u`
      and `s` written and the two files of characters of two to four
      bytes, the one drawn at random with a fixed seed and the one
      repeated, made, and the counts of the crate alone, each case by
      its own collation's classes as the step gives them, `\y[0-9]+\y`
      and `\yphoto\y` over `s` by an `alnum` of `pg_c_utf8` over ASCII
      alone, and `\Y` beside `a{0}` over both files, the threshold read
      on the random one, in two builds of `pg-regex-check` as the last
      record's `crate/crate.sh`: with `--features steps`, `count --steps
      --budget 125506000 --lines --classes <file> ...`, which shows
      200 000 strings given up past ASCII for `\y[0-9]+\y` over `s`,
      every string of it, none for any other pattern, none past its own
      budget or a call's and no batch in a second call, and gives the
      steps and words a byte of all passes; and without it, run by the
      maintainer under `sudo`, the same commands without `--steps` for
      the cycles, and, apart, `count --compile --classes <file>
      --pattern ...` with `--replacement` or `--filter`, and with no
      file, `--lines`, `--budget` or `--every`, as `crate.sh` runs it,
      for the compiling and the memory of each pattern, which also shows
      `\y[0-9]+\y` taken, so that `regexp_word_bound_scripts` at the
      base's cycles reads as rows given up and not as a pattern refused;
      the cycles a step, the cycles a byte over those steps and words a
      byte, beside the budget's 17; then the two timed runs,
      `--repetitions 5 --deadline 300` each, read beside the cycles, a
      run the deadline stops kept as its outcome. Past a threshold,
      A4's among them, a stop for the maintainer's decision. Check: the
      counts, the times and the ids of the runs in the pull request's
      Performance item

## 4. The close

- [ ] 4.1 First the outcome, in the description of the pull request that
      closes the change, as "Closing a change" of `CONTRIBUTING.md`
      asks, approved by the maintainer; every "Verified by: pending" of
      the change's specs replaced by the tests that show it. Then
      `openspec archive regexp-constraints --yes`, the folder it makes
      under `openspec/changes/archive/` deleted; the record of the count
      kept in `docs/benchmarks/<date>-regexp-constraints/`, as
      `docs/measuring.md` asks, with the stand's locale; the Purpose of
      `openspec/specs/pg-regex/spec.md` naming the constraints, and of
      `openspec/specs/regexp-functions/spec.md` the constraints computed
      in batches; the change's design written into
      `openspec/specs/pg-regex/design.md`, its sections on the forms,
      PostgreSQL's tree, the automata, the match, the walks that stop
      where every rest matches and what was decided not to do, and into
      `openspec/specs/regexp-functions/design.md` for the scan of a
      bound, the classes over ASCII alone, the rows given up of every
      call and the answers packed, their "Files" naming only tracked
      paths; the forecast of `openspec/specs/pg-regex/contract.md`
      corrected by the item of constraints that look beside a place, as
      the diagnosis of 2.2 found; the roadmap: the entry
      `regexp-constraints` leaves, and the item of "Not placed" on
      anchors beside a `|` and `^$`; `pg-regex-boundary` records the
      sixth departure and its diagnosis, with the changes of the crate's
      API; `regexp-back-references` loses the part of its "Known" that
      says `find_batch` and the entry points of the find, the filter and
      the match give no string up, which this change made, edited at the
      close, as the roadmap tells the state of the main branch; new
      entries for the flags `n`, `p` and `w`, and for a bound read
      exactly beside a character past ASCII, with the ways (W3) and the
      quit of the walkers, and the check of the held literal made again
      before a string is given up; `regexp-lookaround` says that the
      walkers give each walk the neighbours of its piece; the findings
      the maintainer has not decided go to "Not placed"; the design of
      each capability written with no date, no task and no entry of the
      roadmap, as CONTRIBUTING.md asks of a capability's documents.
      Check: `.github/scripts/check-specs.sh`, which finds no pending
      "Verified by" once the change is archived
