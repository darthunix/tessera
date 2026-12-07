## Why

The class escapes `\d`, `\s` and `\w`, their negations `\D`, `\S` and
`\W`, and the named classes of a bracket expression, as `[[:alpha:]]`,
are computed by the core's function a row at a time, also inside
Tessera's batch nodes: the crate `pg-regex` refuses every pattern that
holds one, so the step of `kernels/regexp.c` leaves its rows to the
core. These are the forms of everyday queries:
`regexp_replace(s, '\s+', ' ', 'g')`, `substring(s FROM '\d+')`,
`[\w.-]+`. The family `regexp` of `bench/pg` keeps two guards on a class
escape. A filter by `x ~ '\d{3}'` over its short strings took 782.7
cycles a row, all of them the core's, where `x !~ '[0-9]{3}'`, which
reads the same characters under `C`, took 205.8 with the crate
(`docs/benchmarks/2026-12-02-regexp-match-batch`). `\d+` replaced by `#`
took some 1 100 cycles a row, where `[0-9]+` took 0.445 of that
(`docs/benchmarks/2026-12-02-regexp-replace-batch`).

The crate cannot take these forms alone. The core builds each class
from the call's collation (`regc_locale.c`, `regc_pg_locale.c`): a
collation of the C character type holds ASCII characters alone, and
any other follows its provider, so `\w` takes letters beyond ASCII under
`pg_c_utf8`, ICU and libc for a language, each by rules of its own. The
crate links no library of collations. The maintainer chose on
2026-12-03 that the crate takes these forms under every deterministic
collation: Tessera builds, by the core's own test of a character's
class, the set of characters of each class under the collation, and
gives the sets to the crate with the pattern.

A first measure, a throwaway test of the crate's engine with classes as
large as Unicode's, found that the crate's bounds of automata take every
class under the C character type, and under the others `\s`, `\d`, their
complements, `[[:upper:]]+`, `[[:lower:]]+`, `[[:punct:]]+` and the
anchored patterns tried, as `^\W*(\w+)`; but refuse `\w+`,
`[[:alpha:]]+`, `[\w.-]+@[\w.-]+` and others it lists, by the bound of
building of an automaton read backward, and the bounded `\w{1,20}` by
that bound under one reading of Unicode and by the bound of the
automaton read forward under the two others. Building backward automata
with `regex-automata`'s option `shrink` takes most of what the backward
bound refused, each of the thirty patterns tried within 59 ms on a quiet
machine, but refuses `\w{1,20}` in 133 ms, past the tenth of a second
the crate promises for a compiling or a refusal. Shrinking only an
automaton that stays small unshrunk, with a refusal before any automaton
of a pattern whose measure, its size with each class weighed by the
automaton it makes, passes a limit, keeps every case of the quiet runs
within the tenth, the slowest at 88 and 92 ms; it leaves to the core
the bounded repetitions of a class of letters past a few, four fields
of `\w+` and the e-mail with its groups.
A third quiet run of the shapes, fields, middle classes and negated
brackets the first two did not hold found none past the tenth either,
the slowest a refusal of 91 ms and a build of 62. The margins are thin,
the classes stand-ins and the machine one, so the measure's weights,
its limit and the bound are calibrated by the gate on PostgreSQL's own
classes, to 90 ms. The maintainer chose this way on 2026-12-06; the
design gives the patterns, the ways weighed and the times. The gate's
timed run set the measure's weights on 2026-12-07 and kept its limit,
5 000, and the bound, 192 KiB, as `Regex::new` documents the measure;
its slowest case, a negated class refused in 89.5 ms, is a residual
risk.

The change takes up the roadmap's entry `regexp-class-escapes`, the
first of the eight entries the maintainer asked for on 2026-12-03 for
regular expressions of everyday queries, after `regexp-match-batch`,
`regexp-replace-forms` and `regexp-case-insensitive`. It is work on
speed, so it comes with a measurement plan.

## What Changes

- `pg-regex` takes `\d`, `\s`, `\w`, `\D`, `\S` and `\W`, alone and
  inside a bracket expression, as `[\w.-]` and `[^\s]`, and the named
  classes inside a bracket expression, `[:name:]` for every name
  PostgreSQL knows: `alnum`, `alpha`, `ascii`, `blank`, `cntrl`,
  `digit`, `graph`, `lower`, `print`, `punct`, `space`, `upper`,
  `xdigit` and `word`. Nine of the classes take their characters from
  the collation; their caller gives them as a type of the crate's own,
  `Classes`, of a set of ranges for each `Class`, through
  `Options::classes`, borrowed while compiling, beside `Cases`. A class
  whose set the caller does not give refuses the pattern, so
  `Regex::new` and `Regex::new_without_groups` still refuse `\d` and
  `[[:alpha:]]`. The four classes PostgreSQL fixes, `ascii`, `blank`,
  `cntrl` and `xdigit`, the crate builds by PostgreSQL's rules, in every
  reading, and `word` as `alnum` with `_`. Read without regard to case,
  `upper` and `lower` read as `alpha`, as the core reads them, and a
  class's members are not folded. A new limit bounds the ranges the
  classes of one pattern hold, so that a compiled pattern stays within
  the memory its documentation names. A gate, the first code task, pins
  which patterns of PostgreSQL's classes of Unicode the crate's bounds
  of automata take; as the maintainer chose, its backward automata are
  then built with `shrink` where they stay small unshrunk, and a second
  new limit refuses, before any automaton, a pattern that names a class
  and whose measure, its size with each class weighed by the automaton
  it makes, passes a limit, as the gate calibrated it and `Regex::new`
  documents it.
- The rule "PostgreSQL's answer or a refusal" of the contract of
  pg-regex promises PostgreSQL's answers under every deterministic
  collation, and, for a pattern read without regard to case, under the
  collation whose cases its caller gave. A pattern with a class answers
  as PostgreSQL only under the collation whose classes its caller gave.
  A pull request of contracts and designs alone changes the rule's words
  so, before the crate's code, and the maintainer decides it by its
  merge.
- `TessRegexCollation` of `tessera/text.h` gains its later fields after
  its size: a table of the ranges of the classes given, each row a
  class, a first and a last character, its count, and a word of the
  classes given. A new bit of the word of flags,
  `TESS_REGEX_CLASSES`, says that the description holds them.
  `tessera-capi` checks them, the count before any row, and turns them
  into the crate's `Classes`.
- The step builds, in the one place of `kernels/regexp.c` that reaches a
  collation's rules of characters, the set of each class the pattern
  names, by the core's test of one character under the entry's
  collation, over every Unicode scalar value: `pg_iswalnum`,
  `pg_iswdigit` and their siblings of `utils/pg_locale.h` on PostgreSQL
  19 and later, the functions the core's engine calls; on 18, which
  keeps its tests static, a copy of its strategies for the C character
  type, the builtin provider and libc, as for the cases. On 18 under ICU
  no set is given, as no case is, so the crate refuses a pattern with a
  class of the collation there and the core computes its rows. An entry
  whose pattern the scan of its bytes finds naming a class compiles in
  two tries: first with no class given, which takes a pattern that names
  none, then, after the probe of its classes, with them; a pattern
  refused for another form, as `(\w)\1`, pays the probe once before its
  refusal. The sets are built for an entry while it compiles and freed
  after, as the table of cases is; sets kept for the collation in the
  cache, which would change the rule "Kept memory within a bound", come
  only if the count asks them, as the maintainer chose. The cache's key
  does not change: its collation decides the sets.
- The corpus of `pg-regex` gains worlds of classes under `C`,
  `pg_c_utf8`, `pg_unicode_fast` and ICU's `und-x-icu`, from
  PostgreSQL's answers with the classes each collation's probe of the
  core derives; the recognizer of the forms, the worlds of refusals,
  the list written by hand, the live comparison, the property tests,
  the test of allocations, the fuzz target and the snapshot of the
  public API follow. `pg-regex-check` gains `classes`, which writes the
  sets of a collation for a count with no server, and `count --classes`.
- `tessera-crosscheck` draws patterns with classes under its
  collations, its strings with characters the classes tell apart; the
  family `regexp` gains its cases of classes, each naming its
  collation, and its two guards a form still refused, the director
  `***:`.
- The default of `tessera.regexp_call_budget`, the units of the crate's
  work and the accepted bound A4 do not change: a pattern with a class
  walks the same automata, a byte a step. The measurement plan counts
  the cycles of a step over strings of many scripts against the
  budget's calibration, each compiling and each refusal against A4's
  tenth of a second, and the probe of the classes against the trigger
  of the second stage.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pg-regex`: patterns compiled with the characters of a collation's
  classes that its caller gives; the classes PostgreSQL fixes, taken by
  every reading; the match, the replacement and every match of such a
  pattern under the collation of its classes.
- `regexp-functions`: the class escapes and the named classes computed
  in batches under every deterministic collation, by the sets Tessera
  builds by the core's test; the compiling entry points' bit of classes
  and the description's table of classes.

## Impact

- `crates/pg-regex`: the gate's test of Unicode's classes, the parser's
  classes, `Class`, `Classes` and `Options::classes`, the limit of a
  pattern's ranges, their documentation and the crate's page, the
  tests, the fuzz target, the corpus, and the snapshot
  `openspec/specs/pg-regex/public-api.txt`; by (b4), the
  building of its backward automata and the limit of the measure of a
  pattern that names a class;
  `openspec/specs/pg-regex/contract.md`: the rule's words, in a pull
  request of their own; `tools/pg-regex-check`: the recognizer, the
  worlds of classes, the list written by hand, the live comparison and
  its gate's patterns, the command `classes` and the count.
- `crates/tessera-capi/src/c/regex.rs` and `include/tessera/text.h`: the
  bit `TESS_REGEX_CLASSES` and the later fields of `TessRegexCollation`,
  with their Rust tests in `crates/tessera-capi/tests/text.rs` and
  `crates/tessera-capi/tests/regexp_alloc.rs`;
  `test/installed/layouts.c`.
- `kernels/regexp.c`: the sets of a collation's classes and their
  builder by release, the classes a pattern names, the turns of a loop
  of their probe. No function is registered or changes its arguments,
  and no code of `runtime/expr.c` changes.
- Public headers: `include/tessera/text.h`. No setting changes. No
  format on disk or in shared memory changes.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` the
  classes under the collations, `test/sql/parquet.sql` the forms among
  the functions of a Parquet column, `test/sql/kernels_module.sql` and
  `test/tessera_kernels_module_test.c` the steps with classes and each
  class against the core's whole class.
- `tools/tessera-crosscheck/src/generate.rs`, `src/schema.rs` and its
  README; `bench/pg/regexp.sql`, `bench/pg/README.md`, with two tables
  of their own; the record of the count in `docs/benchmarks/` at the
  close.
- Documents: `docs/kernels.md`, `docs/limitations.md`,
  `docs/parquet.md`.
- The roadmap: the entry `regexp-class-escapes` names the change and
  leaves at the close; `pg-regex-boundary` records the diagnosis of the
  crate's task; `regexp-constraints` and `regexp-brackets-and-escapes`
  say what this change leaves them.
