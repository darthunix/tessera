## 1. The proposal and the rule

- [x] 1.1 The proposal, the design, the specs and the tasks, approved by
      the maintainer with his answers to the plan's questions, written
      into the design's "Decisions of the maintainer"; the roadmap's
      entry `regexp-replace-forms` names the change and follows its
      design. Check: `openspec validate regexp-replace-forms
      --strict`; `.github/scripts/check-specs.sh`
- [ ] 1.2 A pull request of its own, on a branch of its own, that
      changes nothing but contracts and designs: the rule "The crate
      computes a taken pattern" of
      `openspec/specs/regexp-functions/contract.md` narrowed to every
      row of a taken pattern but those the step leaves to the core's
      function, each named: the strings the crate gives up, past their
      own budget of work or as strings that a whole budget of a call,
      which the setting `tessera.regexp_call_budget` gives, does not
      finish alone; the words whose results pass one allocation, which
      the rule passes over today; and the words with a string longer
      than the core takes, which end in the core's error; with what the
      rule costs, the ways weighed, why the bound of every match cannot
      keep it, and its checks kept: the kernels' test module, which
      tasks 2.9 and 2.11 extend to count the strings given up beside the
      rows the crate computes. The two whole-word fallbacks of today
      call the rows of the core directly and keep no count, and no suite
      reaches them: their check is review only, a reading of the two
      conditions of `kernels/regexp.c` that send a word to the core's
      function, which the rule's "Checked by" names as not counted. The
      reason written into `openspec/specs/regexp-functions/design.md` as
      a decision. The maintainer decides it by the merge, before task
      2.9. Check: `.github/scripts/check-specs.sh` with `SPECS_BASE` the
      base of the pull request, whose check of contracts warns of the
      changed rule as the rules of contracts say

## 2. The forms

- [x] 2.1 `bench/pg/regexp.sql` gains the design's six cases over the
      family's table, and their names join the two lists of cases whose
      plans the family writes to `plans.txt`; `bench/pg/README.md`
      describes them. No code changes: this commit is the base of the
      count. Check: each new case run once on a local cluster with
      `EXPLAIN (VERBOSE)`, its call computed by the projection's row
      expression, the core's interpreter a row, and its plan a batch
      node's, as the count needs; no count
- [x] 2.2 `kernels/regexp.c`: the size of `regexp_match`'s array summed
      before a piece is copied, its pieces with their headers and its
      own, as `construct_md_array` and the allocation sum it, and past
      the gigabyte the error the core raises there, before any piece is
      made: `program_limit_exceeded` and "array size exceeds the maximum
      allowed" for the elements' sum, the allocation's error for the
      header. The same for the subscript `(regexp_match(s, p))[n]`, at
      every `n`, those outside the array among them, before the piece is
      given: the core builds the whole array first and raises that
      error, where the step of a subscript gives the piece or `NULL`
      without it today, a difference from the core in the code since the
      subscript came, which this change found and fixes here, as it
      needs no budget. `substring` keeps its path, as `textregexsubstr`
      builds no array. No row goes to the core for it, so task 1.2's
      list of fallbacks does not change. The kernels' test module lowers
      that limit for the test, by a function of the module as it lowers
      the cache's bound, and shows the error's SQLSTATE raised before a
      piece is made, for the array and for the subscripts 0, 1 and one
      past the pieces. Check: `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points;
      `.github/scripts/check-specs.sh`; no mutants, as the diff holds no
      Rust
- [x] 2.3 `pg-regex`: first the diagnosis the rules of contracts ask of
      a third departure over the boundary of `pg-regex-boundary`: each
      public item of the crate, the new ones the design names among
      them, whether a caller other than Tessera needs it, and whether
      its rules name a caller's use rather than a rule of PostgreSQL or
      a call shaped by Tessera's word of 64 rows, written into the pull
      request's Architecture; if the boundary has worn, a stop for the
      maintainer before anything is added. Then the budget of a call:
      the crate counts its steps in every build, as its tests count them
      today, and checks the budget before each unit of work, a scan of
      literals, a check of a held literal or of the common start, a
      walk, the clearing of a division's words and its look down them, a
      part of a replacement, charging each unit's steps after it, so
      that a call does at most its budget and one unit; the walkers,
      `divide`, `in_order` and `below` carry the check and its error,
      their rules of matching unchanged; `find_batch` takes a budget,
      `&mut u64`, which it lessens, and returns the count of strings
      answered, the rest not finished; `find` takes it and gives the new
      `CallError::BudgetSpent` when it runs out, keeping
      `Result<Captures, CallError>`; `Replacement::length` takes it, a
      step a part and a step a byte of the results it counts, as the
      write will charge for its copies, and gives the length of the
      strings it measured and their count; `write` takes it and the
      length found, in place of the `length` it calls today, checks the
      buffer against that length before a byte and each piece against
      the buffer as it copies it, charges its copies a step a byte, and
      visits each part once; their documentation states the steps, the
      units and the bound of a call, its budget and one unit, a unit the
      larger of a string's bytes and one and the replacement's longest
      literal piece, and for `write` the two cases of a short buffer:
      untouched given the sizing's own length, a part written but never
      past the buffer given another; the rule of errors gains that
      second case. Every caller, `tessera-capi` and `pg-regex-check`,
      passes an unbounded budget, so that no result changes until task
      2.9. Tests: a property test of a batch under budgets from none up
      to its work, each string answered as alone and the rest not
      finished, the work within the budget and one unit, a budget of the
      whole work answering all; budgets that leave nothing, and then one
      step, right before each kind of unit of a first match and of its
      replacement, the string `x` by `^x` and ten `\&` among them, and
      `x` by `^x` and a literal of 4 000 bytes, one unit of 4 000 steps;
      `x` by `^x` and 600 `\&` at a budget of 1 000, whose sizing, its
      parts and its 600 bytes of results charged, does not finish, and
      at the budget its sizing took, where the write fits it; a write
      given the length 1 and a buffer of one byte for `x` by `^x` and
      `a\&`, which fails with part written and nothing past the buffer;
      the count of a call's steps against the tests' count; the test of
      allocations; the snapshot made again. The contract's forecast
      corrected with the diagnosis's evidence, and the roadmap's entry
      `pg-regex-boundary` updated with it. Check: `make rust-check`;
      `cargo public-api -p pg-regex -sss` against
      `openspec/specs/pg-regex/public-api.txt`, as CI runs it; `cargo
      publish --dry-run --locked -p pg-regex`; `RUSTFLAGS="--cfg
      count_allocations" CARGO_TARGET_DIR=target/count-allocations cargo
      test --locked -p pg-regex --test alloc`; `make && make install`
      and `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"`, the
      suites unchanged; `.github/scripts/check-specs.sh`; the mutants of
      the diff
- [x] 2.4 `pg-regex`: the search from a place: `Regex::matches`,
      `Matches` and `Matches::next_match`, the start counted in
      characters, `^` at the string's start, the step past an empty
      match, the marks of the starts kept at and past a division's end,
      the budget of the walks as the design fixes it, the budget of a
      call shared by the strings of a call and checked before each unit,
      the count of the characters before a start among them,
      `CallError::BudgetSpent` for the call's and the new
      `CallError::GaveUp` for a string's own; their documentation, which
      holds the rules, the budgets and the bound, and an example in the
      crate's page; budgets of a call that run out right before the
      count of the characters before a start past the end of every
      string of a batch, and before each other unit of a search from a
      place; the model of every match and a property test of the crate
      against it; the bound of every match in `count.rs` with its tests,
      the strings the budget keeps and gives up that the design's
      "Tests" lists for the walks; unit tests of starts inside
      characters of two to four bytes, at the end and past it; the test
      of allocations and the fuzz target over every match; the snapshot
      of the public API made again. Check: `make rust-check`; `cargo
      public-api -p pg-regex -sss` against
      `openspec/specs/pg-regex/public-api.txt`, as CI runs it; `cargo
      publish --dry-run --locked -p pg-regex`; `RUSTFLAGS="--cfg
      count_allocations" CARGO_TARGET_DIR=target/count-allocations cargo
      test --locked -p pg-regex --test alloc`;
      `.github/scripts/check-specs.sh`; the mutants of the diff
- [x] 2.5 `pg-regex`: `Replacement::replace_every`, the string
      `regexp_replace` returns with every match from a start replaced,
      given a piece at a time, the budget of the replacement, the budget
      of a call checked before each part and charged a step a part, and
      the errors of a string given up and of a budget spent, with a test
      of a budget that leaves nothing, and then one step, before a part
      of a short string with a replacement of many parts; its
      documentation and the crate's page; the model's string of every
      match replaced, compared in the property test of 2.4; the
      replacement in the test of allocations; its work in `count.rs`,
      `(x)(y*)` with `<\2>` kept and with 2 000 `\2` given up; the
      snapshot made again. Check: as for 2.4
- [x] 2.6 `pg-regex-check`: the world of every match, the patterns of
      the world of replacements over every string of up to three
      characters of `a`, `b` and `é` from every start from 1 to two
      past the string's characters, the bounds of every match and of its
      groups asked of `regexp_instr` for each `N` until it gives 0, and
      the strings `regexp_replace` returns with every match replaced
      for `[\&]` and `<\1>` from the starts 1 and 2, in a file of its
      own; the list written by hand gains lines of every match, with
      the starts and strings of the spec's scenario; the live comparison
      searches every match from drawn starts. The corpus made again, and
      the crate's tests read it: `the_world_of_every_match` compares
      the matches of `Regex::matches` and the strings of
      `replace_every`, and `the_list_written_by_hand` the new lines.
      The test of the world of every match named among the checks of
      the contract's rule "PostgreSQL's answer or a refusal" of
      pg-regex, as a check in CI may gain items; the sentence of the
      corpus's size in `openspec/specs/pg-regex/design.md` waits for the
      close. Check: `cargo pg-regex-check corpus` on PostgreSQL master,
      then `git diff --exit-code crates/pg-regex/tests/corpus` once the
      files are kept; `cargo pg-regex-check compare` on master; `cargo
      test --locked -p pg-regex-check`; `make rust-check`;
      `.github/scripts/check-specs.sh`; no mutants, which leave the tool
      and the crate's tests out
- [x] 2.7 `pg-regex-check count` gains `--start` and `--every`: the
      matches of each string from a start, counted with the two passes
      of `replace_every`; `--copy`, the cycles of zeroing and of copying
      a buffer of a given size; and `--budget`, the budget of a call in
      the crate's steps, new for each call over 64 strings and for each
      pass, none without it; it says how many strings were given up and
      how many calls a batch of 64 took. The guide in its `main.rs` says
      so. Then the runs of calibration, with no budget, over a string of
      a million bytes, of the worst cases of the design's "Bounds and
      interrupts": 32 groups `y?(y?)` before an `x` over `x`, with 63
      `\1`, alone and with a tail `(?:x{60}z)?` that fails late; 32
      groups that may be empty over empty matches; `(x)(y*)` with 63 and
      with 2 000 references; `x{67}z|x` over `x`, the costliest walks
      the budget of the walks keeps, and `x{100}z|x`, which it gives up;
      and, at full size over a string as long as the core takes, not
      scaled from a smaller one, one unit, a walk forward and back, a
      scan of literals, a count of characters and a copy of the string;
      and, by the tool's mode `--copy`, the zeroing of a buffer of a
      gigabyte, the stretch before a write. The parts that are not the
      crate's are counted on the bench cluster by pg_pmu, one statement
      each, as the family's cases are: for (c) the real path, a query of
      `regexp_match` with 16 nested groups over a value just below 64
      MiB with Tessera on, the largest array the preflight of task 2.2
      lets pass, its pieces copied, the array zeroed and the pieces
      copied again, whose cycles bound the making of that row from
      above, as they hold the call of the crate too; for (b), a row of
      the core's function over the longest string it takes, a
      `regexp_replace` with a start past the end, and the unpacking of a
      compressed value of a gigabyte, both the core's own work. Each
      pattern is compiled first, and its cost is
      classed only once it is taken; a pattern the crate refuses, as the
      32 groups may be for the memory of building, is replaced by the
      largest of its shape that the crate takes. In steps by the build
      with the feature `steps`, and in cycles by the maintainer, as the
      counters need root. The most cycles a step among them sets the
      default of `tessera.regexp_call_budget`, as the design's
      measurement plan says, half of a second of the M5 Pro's cycles
      divided by it, in thousands, rounded down. Then the runs of
      validation at that default, over the same strings, which give the
      time of a call's budget at the default, scaled to the target with
      the margin, and which task 3.1 repeats over the family's. The
      longest of each part of the design's "The work between two checks"
      is read: (a) a call's budget and one unit, with the zeroing of a
      write's buffer, and (c) the making of one row's result, against
      the gate of about a second on the target with the margin, past
      which a stop for the maintainer; (b) a row of the core's function
      and the unpacking of a compressed value of a gigabyte, recorded as
      the core's own. The runs of both kinds go into the
      pull request's Performance item, kept apart. The default's number
      is a stop for the maintainer, as the design's "Accepted after a
      count" says; once he accepts it, it goes into the delta spec of
      regexp-functions, the design and task 2.9 in place of the
      provisional 1 000 000. Check: `cargo test --locked -p
      pg-regex-check`; `make rust-check`; the counts in the pull
      request; no mutants, which leave the tool out
- [x] 2.8 The compiler of expressions: first the diagnosis the rules of
      contracts ask of a second departure over the boundary of
      `regexp-functions-boundary`: what `runtime/expr.c` knows of batch
      functions, the flags of a description and the count of a call's
      arguments, and whether anything there names regular expressions,
      written into the pull request's Architecture; if the boundary has
      worn, a stop for the maintainer. Then `MAX_ARGS` of 6, so that the
      compiler takes calls of one to six arguments; `docs/expr.md` says
      so, and the sentence of
      `openspec/specs/regexp-functions/design.md` that the compiler
      takes at most three arguments, so that a flagged function of three
      arguments of its own is refused, is corrected: the rule of a
      subscript is now the description's promise alone. The forecast of
      `openspec/specs/regexp-functions/contract.md` corrected with the
      diagnosis's evidence to name the count of arguments the compiler
      takes for a function of more, the rows of the core, and the bound
      of a call's work by a setting, as the maintainer chose on
      2026-12-03; the roadmap's entry `regexp-functions-boundary`
      updated with the three. No registered function takes more than
      three arguments yet, so no result changes: the suites and their
      expected files stay as they are. Check: `make && make install`;
      `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions;
      `.github/scripts/check-specs.sh`; no mutants, as the diff holds no
      Rust
- [x] 2.9 The budget of a call, once the pull request of 1.2 is merged:
      the setting `tessera.regexp_call_budget` in `nodes/module.c`,
      `PGC_USERSET`, beside `tessera.regexp_compile_rows` and before the
      prefix `tessera` is reserved, of the default 125 506 that task 2.7
      fixed, named in the table of settings of `docs/nodes.md`, with the
      formula of the comment below in a sentence; its comment in
      `nodes/module.c` is this one, its numbers those of task 2.7:

      ```c
      /*
       * tessera.regexp_call_budget: the most work one call of pg-regex
       * may do over a word of 64 rows, in thousands of the steps the
       * crate counts (a byte a walk reads, a word of the scratch area a
       * division clears or passes, a part of a replacement, a byte of a
       * replaced string). A call does at most this budget and one unit
       * of work and returns; Tessera checks for interrupts before the
       * next call. A row that a whole budget does not finish alone goes
       * to the core's function. Results never depend on the value: only
       * how soon a cancel takes effect, and which long rows the core
       * computes.
       *
       * The time of the budget:
       *
       *     seconds = budget * 1000 * cycles_a_step / clock_hz
       *
       * A call adds at most one unit of work past it: the larger of a
       * walk of its longest string, a step a byte and one more, and the
       * replacement's longest literal piece, up to 4 000 bytes. A walk
       * costs some 2 cycles a byte, not the cycles a step of the
       * costliest patterns below: on the M5 Pro some 0.12 s for the
       * longest string the core takes, 268 435 454 bytes.
       *
       * cycles_a_step was 17.17 at most on an Apple M5 Pro, over the
       * costliest patterns counted (32 groups that may be empty,
       * matching at every byte); common patterns take 2 to 5. The
       * default is half a second of the M5 Pro at the 4.309 GHz of that
       * count, over its 17.1664 cycles a step:
       *
       *     0.5 * 4.309e9 / 17.1664 / 1000 = 125 506
       *
       * For another machine, take its clock and the time a cancel may
       * wait for the budget of one call, and keep 17.17 until the
       * machine's own cycles a step are counted (pg-regex-check count,
       * in steps and in cycles):
       *
       *     budget = seconds * clock_hz / 17.17 / 1000
       *
       * For example, on a server core of 3.0 GHz:
       *   - at the default, the budget of a call over the costliest
       *     patterns takes 125 506 * 1000 * 17.17 / 3.0e9 = 0.72 s, and
       *     its last unit up to some 0.18 s more;
       *   - for half a second, budget = 0.5 * 3.0e9 / 17.17 / 1000
       *     = 87 361.
       * A larger budget gives fewer rows to the core and keeps a cancel
       * waiting longer; a smaller one does the reverse.
       */
      ```

      Then the entry points
      `tess_text_regexp_find`, `tess_text_regexp_filter` and
      `tess_text_regexp_match` take the budget in steps and give the
      mask `unfinished` of the rows they did not finish, the find's
      length of the results within the same budget, and
      `tess_text_regexp_write` takes a budget and the length found,
      checked against the buffer before a byte, and writes the rows the
      last find answered, which the caller gives as its rows, as
      `tessera/text.h` and `docs/kernels.md` state. The steps of
      `kernels/regexp.c`, of a replacement, a filter and a match, read
      the setting by its name once a call, as they read the other; turn
      the loop "regexp word" before each call of the crate, a write and
      a value unpacked as a column of one row among them; call again
      with a new budget from the first row a call did not finish, over
      that row alone where the call left its own first row unfinished,
      and over a row alone at each later call of the word, so that a
      word ends after a call a string and one more at most, a find and
      its write a pair over the rows of one call and a find that answers
      no row without a write; sum the bytes of a word's results over its
      calls, the rows from the call that would bring them past a
      gigabyte going to the core's function and the rows of the earlier
      calls kept; give to the
      rows of the core a row that a call over it alone leaves
      unfinished, which keep the word's other rows and turn the loop
      "regexp core row" before each row they give to the core's
      function, the first rows of a pattern and the whole-word fallbacks
      among them; turn the loop "regexp unpack" before each compressed
      or external value is unpacked, besides the turn before its call;
      turn the loop "regexp results" before each row's result is made, a
      text value or `regexp_match`'s array; and keep the check of the
      array's size of task 2.2 ahead of every row's array and subscript,
      in a word of one call and of several, which the kernels' test of
      task 2.2 shows again with the setting at a value that takes
      several calls a word. The cache's counts gain the strings given up
      and the calls a word took. The sentence of A4, in
      `openspec/changes/bounded-rust-calls/design.md`, or in
      `openspec/specs/bounded-calls/design.md` if that change is closed
      first, in the design's three parts: between two checks, (a) one
      call of `pg-regex` over a word within the setting's budget and one
      unit, its copies counted, with the zeroing of the write's buffer;
      (b) one row of the core's function, or the unpacking of one
      compressed or external value, as the core does both, their times
      recorded without a gate; or (c) the making of one row's result, a
      gigabyte at most; with the times task 2.7 counted. The sentence is
      a stop for the maintainer, as the design's "Accepted after a
      count" says, and is accepted before the pull request is merged.
      Rust tests of
      the three entry points with a budget that ends inside a word's
      third string, and of a find and its write as pairs over a word in
      two calls, one whose budget runs out in the sizing after the
      batch's searches, as `^x{15}` with ten `\&` over 64 strings of 15
      `x`, its first row then taken alone; the kernels' test module
      gains `tessera_test_kernels_module_regexp_budget()`, which calls
      the step of each function at 1, at a value that takes several
      calls a word and at the default, against the core's functions, and
      reads the strings given up and the calls a word took, and in
      `regexp_word_budget` the calls of a word whose searches spend the
      budget, a call a string and one more, and the rows the core's
      function computes from the call whose results bring a word's past
      a limit lowered by `tess_regexp_test_results_limit`; it is named
      among the checks of the contract's rule "The crate computes a
      taken pattern", as narrowed. `test/sql/types.sql` and
      `test/sql/source_scan.sql` gain the scenarios of the requirement
      "The work of a call of the crate" with their marks;
      `test/sql/interrupt_loops.sql` the loop "regexp word": a cancel
      marked at the turn before a word's find ends the query at the turn
      before its write, which does not run, and the turns a word takes,
      two for a find and its write, one for a filter or a match, as many
      again for a value unpacked; the loop "regexp results", a turn
      before each row's result, a cancel marked at the first of them
      ending the query at the second; the turns of the loop "regexp core
      row", a turn before each row given to the core's function, over
      the first rows of a pattern of `regexp_replace(text, text, text)`
      kept in the cache, counted alone, as the core's function checks
      for interrupts itself there and a cancel could not tell the two;
      and the loop "regexp unpack", a turn before each compressed value
      unpacked, its turns counted apart, and a cancel marked at one
      ending the query at the next turn, the loop "regexp word" before
      that value's call of the crate, which does not run; its expected
      file's diff read before it is copied. Check: `make rust-check`;
      `.github/scripts/check-entry-points.sh`; Miri as for 2.10; `make
      && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points;
      `.github/scripts/check-specs.sh`; the review the contract of
      bounded calls asks of each changed line and of the new turn; the
      mutants of the diff
- [x] 2.10 The entry points `tess_text_regexp_find_from` and
      `tess_text_regexp_write_from` of `tessera-capi`, declared in
      `tessera/text.h`: the find keeps the `n`th match of each string in
      the compiled value's room, or counts the length of every match
      replaced, within the budget of a call, and sets the rows it did
      not finish in the mask `unfinished` and the rows past their own
      budget in the mask `given_up`; the write takes as its rows the
      rows the find answered, and the start, `n`, the budget, the length
      and a scratch area as arguments, checks the length against the
      buffer and the scratch area before it writes a byte, and writes
      from the room or by `replace_every`, each piece checked against
      the buffer as it is copied, so that it never writes past the
      buffer: arguments other than the find's fail with a status where
      their results do not fit it, and otherwise give results of no
      meaning; `TessRegex` gains nothing; the header's comment says what
      the write trusts. Their lines in `.github/entry-points.txt`, class
      `batch` on A4, whose sentence of task 2.9 names every call of the
      crate over a word; `docs/kernels.md`. Rust tests: both forms of a
      column, rows not selected, `NULL` and compressed values, the
      second word of a mask, multibyte strings, starts of 0, 1 and past
      the strings, counts of 0, 1 and 2, a string of 64 `x` given up, a
      scratch area too short at the find and at the write, a buffer too
      short, and a write given a count other than the find's, a budget
      that ends inside a word's third string and a find and its write as
      pairs over a word in two calls, with patterns small enough for
      Miri; a test that the find from a start and its write allocate
      nothing, under `--cfg count_allocations`, named among the checks
      of the rule "No memory in a call over a batch" of
      `openspec/specs/regexp-functions/contract.md`. Check: `make
      rust-check`; `RUSTFLAGS="--cfg count_allocations"
      CARGO_TARGET_DIR=target/count-allocations cargo test --locked -p
      tessera-capi --test regexp_alloc`, as CI runs it;
      `.github/scripts/check-entry-points.sh`; Miri as CI runs it, on
      the toolchain `nightly-2026-09-11` with its components `miri` and
      `rust-src` and `cargo miri setup` done:
      `RUSTUP_TOOLCHAIN=nightly-2026-09-11 PROPTEST_CASES=16
      MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-recursive-validation"
      cargo miri test --locked -p tessera-capi --lib --tests`;
      `.github/scripts/check-specs.sh`; the review the contract of
      bounded calls asks of each new line; the mutants of the diff
- [x] 2.11 `kernels/regexp.c`: `regexp_replace` of OIDs 2285, 6253, 6252
      and 6251 registered as values of `text` over the use "a
      replacement": the step reads the flags, the start and `N` for each
      batch; leaves every row to the core's function for other flags, a
      start below 1 and an `N` below 0; calls the find and the write of
      today for a start of 1 and an `N` of 1, else the find from a start
      and its write, each within a new budget after a turn of the loop
      "regexp word", again from the first row a call did not finish, the
      word's scratch area kept from a find to its write; computes the
      rows past their own budget, and the first row a whole budget does
      not finish, by the rows of the core, which keep the word's other
      rows; the rows of the core take six arguments; the cache's counts
      gain the rows given up; the check of every row the crate computes
      in builds with assertions. The kernels' test module gains
      `tessera_test_kernels_module_regexp_forms()`, which calls the step
      of each form over its column of 200 rows until each pattern passes
      the setting's rows, against the core's functions, with a string of
      64 `x` given up in place and a long one given up compressed, and
      checks by the cache's counts that the core computed those rows
      alone of the taken patterns; it is named among the checks of the
      contract's rule "The crate computes a taken pattern", as narrowed.
      `test/sql/types.sql` and `test/sql/source_scan.sql` gain the
      scenarios of the requirement "regexp_replace with flags, a start
      and a count" with their marks; `test/sql/parquet.sql` the forms
      among the functions of a Parquet column; `test/sql/coverage.sql` a
      call with `g` and a call of six arguments in batches, its expected
      file's diff read before it is copied; the scenario "The same
      results at any budget" gains the forms;
      `test/sql/interrupt_loops.sql` and its expected file gain the loop
      "regexp core row" over the first rows of a pattern kept in the
      cache with a start past every string, `regexp_replace(s, 'x', '-',
      2147483647)`, whose function, OID 6253, this task registers: a
      cancel marked at one row ends the query at the next row's turn,
      which only Tessera's check can do there, as the core's function
      turns the whole string into 4-byte characters and checks nothing
      before it returns the string unchanged. Before the cancel is
      armed, the same statement warms PostgreSQL's own cache of compiled
      patterns in the same backend, with the same pattern, flags and
      collation, as `RE_compile_and_cache` checks for interrupts while
      it compiles on a miss; and the rows tested stay below
      `tessera.regexp_compile_rows`, so that they are the core's.
      `docs/function.md`, `docs/limitations.md` and `docs/parquet.md`
      say so. Check: `make && make install`; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points, where the
      check of builds with assertions and the kernels' module tests
      stand for the mutants, which judge Rust alone;
      `.github/scripts/check-specs.sh`
- [x] 2.12 `tessera-crosscheck` draws `regexp_replace` with empty flags,
      `g` and `gi`, with a start and with a start and `N`, among them a
      start past the strings and an `N` of 0, in outputs and in
      conditions, with the patterns it draws today, in
      `tools/tessera-crosscheck/src/generate.rs`; a part of its sessions
      with Tessera on sets `tessera.regexp_call_budget` to 1 and to a
      value that takes several calls a word, among the settings of a
      session in `tools/tessera-crosscheck/src/ast.rs`, so that strings
      given up and words in several calls meet the core's results in
      the random queries; its README says so. Check: `cargo test --locked -p
      tessera-crosscheck`; `make crosscheck SEED=1 QUERIES=2000`
- [x] 2.13 The cost the budget brought to the old paths, which the
      count of task 3.1 found and its diagnosis split, cut where no
      promise changes: in `kernels/regexp.c` the setting
      `tessera.regexp_call_budget` found by its name once a backend by
      `find_option` of the core's `utils/guc_tables.h`, the address of
      its integer kept and its value read once a call, so that a `SET`
      takes effect at the next call; the default while the name is not
      found as an integer, without the nodes' module or as a
      placeholder, and the name looked up again at the next call; the
      size of `regexp_match`'s array, of a subscript and of the array,
      checked once a word where an array of the word's longest string
      cannot pass the limit, and row by row, as task 2.2 checks it, in
      the same order and with the core's errors, where one could;
      `regexp_replace(text, text, text)` taken past the dispatch of the
      forms; in `tessera-capi` the rows not finished of a call that
      answered every row given at once. The design's step says each in
      a sentence, and `docs/kernels.md` how the setting is read. No
      result changes: the suites and their expected files stay as they
      are. Check: `make && make install` on PostgreSQL master, 19 and
      18; `make installcheck
      EXTRA_REGRESS_OPTS="--temp-instance=$PWD/test/tmp_check"` on
      PostgreSQL master with assertions and injection points,
      `test/results` removed first, and on 19; `make rust-check`;
      `.github/scripts/check-specs.sh`; the review the contract of
      bounded calls asks of each changed line; the mutants of the diff;
      the instructions a row of `regexp_filter_host`, `regexp_q29`,
      `regexp_match_piece` and `regexp_match_host` counted by pg_pmu on
      the bench cluster against the base of 2.1 and task 2.12, the
      median of three, for the pull request's Performance item
- [x] 2.14 `pg-regex`: the budget checked once where it covers the work
      of the units, as the maintainer allowed on 2026-12-04, the crate
      not published yet; the steps charged string by string as before,
      so that the default of task 2.7, `count.rs` and the tests' counts
      of steps hold, and only where the budget is checked changes:
      `find_batch` checks it once before a batch of strings of at most
      4 KiB whose bound of work, which their lengths give, the budget
      left covers, the search of such a batch a copy of its own with no
      check, the checked search of a string out of line;
      `Replacement::length` once before a string, whose most steps it
      knows before it visits a part, and `write` once before the call,
      its most steps a step a string and a part of each and a step a
      byte of its buffer, each where the budget left covers them, the
      bounds counted past `usize`; else a check before each unit as
      before, a string not covered sized once; a write whose piece
      passes the buffer ended there, its steps up to that piece charged,
      its error and budget left a checked write's, with no copy made
      again. No unit could find the budget
      spent where it is skipped, so a call still does at most its budget
      and one unit, a unit within the bound of A4, and the answers do
      not change. The diagnosis's other way first, as a hypothesis
      written before it was tried: the charges of the walks without
      `black_box`, kept for the walk to the end and the walk within a
      count, whose loops keep their lengths, and refused for the walks
      forward and back, whose loops grow by an instruction a byte. The
      walks of `find_batch` and `divide` no longer in machine code than
      at task 2.13, the walk back to the leftmost start out of line for
      it. Tests of a covered batch and of a covered replacement, made
      with no check, and of the same a step short, or over a string past
      4 KiB, checked unit by unit, by a count of the checks in the
      tests; a sizing of a million `\9` at no budget, one check and no
      part visited; the errors and budgets of a write past its buffer;
      the bounds past 32 bits and past `u64`. The crate's documentation
      of the budget and its units, its README, the requirement "The
      budget of a call" of the spec delta of pg-regex with a scenario,
      and the design's units, with the ways refused, say so; the
      design's "Decisions of the maintainer" gains the decision.
      Check: `make rust-check`; `cargo public-api -p pg-regex -sss`
      against `openspec/specs/pg-regex/public-api.txt`, as CI runs it;
      `cargo publish --dry-run --locked --allow-dirty -p pg-regex`; the
      tests of allocations as CI runs them; the corpus tests; the fuzz
      target briefly; the mutants of the diff; `tessera-bench --base
      HEAD~ --disasm --module kernels`;
      `.github/scripts/check-specs.sh`; the instructions a row of the
      four cases of 2.13 counted the same way
- [x] 2.15 The first match from a start past the first character, as the
      maintainer decided on 2026-12-05 after the count of task 3.1 found
      `regexp_start` at the core's cycles: `pg-regex` gains
      `Regex::find_batch_from`, the search of `find_batch` from the byte
      where a start's character begins, the first match that
      `Regex::matches` gives from that start for each string of a batch,
      or none, `^` none from a start past 0, and from 0 `find_batch`
      itself; its units those of `find_batch` and the count of the
      characters before the start, a step a byte, checked before each
      unit and charged after, and checked once where the budget covers
      the bound of `find_batch` grown by a step a byte of the strings;
      no allocation. The place of a search a type of its own, so that
      `find_batch`'s code stays, the search from a character a call a
      string, whose walks are then as short as `find_batch`'s.
      `tessera-capi`'s find from a start for `n` of 1 takes the strings
      in parts of 1, 1, 2, 4 and on, each searched by it and then sized
      by one `Replacement::length`, until a part is not finished, the
      answers in the room as before: a call that does not finish its
      first string spent its whole budget on it, as the step reads it,
      and a call that runs out throws away the searches of one part, no
      more than the strings it finished; every other `n` as before. No
      result changes: a first match gives no string up, the step and the
      C API stay, their comments saying the first string goes first.
      `pg-regex-check count --start` without `--every` counts the first
      match from a start as Tessera calls it. Tests: the crate against
      the model's first match from a start and the first of
      `next_match`, with groups and without, against the corpus of every
      match, by hand over starts of 0, 1, on characters of several
      bytes, at the count and past it, `^` and `$`; budgets from none to
      the whole work, the count as a unit, a budget ending inside the
      second string, the covered and the checked path in the same steps,
      the room too short, no allocation; `tessera-capi`'s find from a
      start for a count of 1 over starts 1, 2 and past the strings, both
      forms, `NULL` and compressed values, a budget ending inside the
      searches of a part after two finished and one of the first
      string's own steps, no allocation; the tool's calls within a
      budget. The crate's documentation and README, the spec delta of
      pg-regex, its public API, the design and `docs/kernels.md` say so.
      Check: `make rust-check`; `cargo public-api -p pg-regex -sss`
      against `openspec/specs/pg-regex/public-api.txt`; `cargo publish
      --dry-run --locked --allow-dirty -p pg-regex`; the tests of
      allocations as CI runs them; the corpus tests; the fuzz target
      briefly; Miri over `tessera-capi`; the mutants of the diff;
      `tessera-bench --base HEAD~ --disasm --module kernels`; the SQL
      suites on PostgreSQL master with assertions and injection points;
      `.github/scripts/check-specs.sh`; the instructions a row of a
      start of 9, of 2 and of 1, and of `regexp_nth` and `regexp_q29`,
      counted on the bench cluster

## 3. The count

- [x] 3.1 The design's measurement plan on an idle machine, after the
      maintainer's word, on PostgreSQL 19rc2 built for release: the run
      that builds both sides and measures nothing, which ends with its
      expected error; the four counts of three cases each against the
      base of 2.1, cycles then instructions, each with `--deadline 300`
      and none run again; the family's columns written to files by
      `\copy`, and the runs of validation of the crate alone by
      `pg-regex-check count --every --budget` at the default of task
      2.7, run by the maintainer, which show no string of the family
      given up and no batch of it in a second call. Past a threshold,
      a stop for the maintainer's decision. Check: the counts and the
      ids of the runs in the pull request's Performance item

## 4. The close

- [ ] 4.1 First the outcome, in the description of the pull request
      that closes the change, as "Closing a change" of `CONTRIBUTING.md`
      asks, approved by the maintainer; every "Verified by: pending" of
      the change's specs replaced by the tests that show it. Then
      `openspec archive regexp-replace-forms --yes`, the folder it makes
      under `openspec/changes/archive/` deleted; the record of the count
      kept in `docs/benchmarks/<date>-regexp-replace-forms/`, as
      `docs/measuring.md` asks, the build of PostgreSQL named there and
      not in the capability's design; the Purpose of
      `openspec/specs/regexp-functions/spec.md` naming the forms; the
      change's design, its gains among them, written into
      `openspec/specs/regexp-functions/design.md` and, for the matches
      one after another, their budgets, the replacement of every match
      and the corpus's size, `openspec/specs/pg-regex/design.md`, whose
      "Files" name only tracked paths; the forecasts of both contracts
      brought up to date; the entry `regexp-replace-forms` leaves the
      roadmap; `regexp-back-references` and `regexp-more-functions` say
      what the change left them, the giving up of a string, the call of
      the matches after the first and the six arguments of the compiler;
      the findings the maintainer has not decided go to "Not placed".
      Check: `.github/scripts/check-specs.sh`, which finds no pending
      "Verified by" once the change is archived
