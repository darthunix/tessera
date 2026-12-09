## Why

A **constraint** of a regular expression matches no character. It
looks at the place between two characters: `^` and `$` tie a match to
the start and the end of the string, and `\y` to a bound of a word. The
crate `pg-regex` takes `^` only as the first character of a pattern
with no `|` outside a group, and `$` only as its last. It refuses every
other constraint, so the step of `kernels/regexp.c` leaves the rows of
such a pattern to the core's function, a row at a time, also inside
Tessera's batch nodes. The maintainer's two uses are refused today:

- the trim `regexp_replace(s, '^\s+|\s+$', '', 'g')`, at its `|`, byte
  4: "^ with a | outside a group";
- the word `s ~ '\yword\y'`, at its `\`, byte 0: "an escape the forms
  leave out".

So are `(^|/)x` and `x(,|$)`, at their anchor: "an anchor inside the
pattern"; `\A` and `\Z`, the anchors of the string whatever the flags;
`^a|b`, `a|b$` and `^$`; and the other bounds of a word, `\Y`, `\m`,
`\M`, `[[:<:]]` and `[[:>:]]`.

Where the crate takes a pattern, its walks cost far fewer cycles than
the core's function. The last count of the family `regexp`
(`docs/benchmarks/2026-12-08-regexp-class-escapes`) gives, by the
median, cycles a row of the core against the crate's: every run of
white space replaced with `g`, `\s+`, 5 496 against 2 580; a filter by
`[[:digit:]]{3}`, 779.7 against 212.0; a piece of `regexp_match` by
`\w`, 9 411 against 616. The patterns of this change have no count of
their own yet: the base commit of the measurement plan adds their cases
and counts them as the core computes them today.

The change takes up the roadmap's entry `regexp-constraints`, the
second of the eight entries the maintainer asked for on 2026-12-03 for
regular expressions of everyday queries, after `regexp-class-escapes`,
on the track of `regexp-match-batch`, `regexp-replace-forms` and
`regexp-case-insensitive`. It also takes the finding "Anchors beside a
`|` outside a group, and `^$`, refused by `pg-regex`" of the roadmap's
list "Not placed". It changes how every walk of the crate starts and
ends, the hot loops of every pattern, so it comes with a measurement
plan.

## What Changes

- `pg-regex` takes `^`, `$`, `\A` and `\Z` anywhere in a pattern: beside
  a `|` outside every group, as `^ +| +$`; inside a group, as `(^|/)x`
  and `x(,|$)`; alone and around nothing, as `^`, `$` and `^$`; and
  twice, as `^^a`. They tie a match to the start and the end of the
  string, whatever the place a search begins: from a start past the
  first character, `^` matches nowhere, as in PostgreSQL. Without the
  flags `n`, `p` and `w`, which the crate does not take, `\A` is `^` and
  `\Z` is `$`. Every reading takes them, `Regex::new` among them: they
  read no fact of a collation.
- `pg-regex` takes the bounds of a word, `\y`, `\Y`, `\m`, `\M`,
  `[[:<:]]` and `[[:>:]]`, under every collation, as the maintainer
  chose on 2026-12-09. PostgreSQL reads a character of a word as one of
  the class `alnum` of the call's collation, or `_`; the crate reads
  `alnum` from the `Classes` its caller gives and takes a bound where
  the class's characters of ASCII are the letters and digits. Its
  automata read a bound on bytes, exactly where every character beside
  it is of ASCII, so where `alnum` holds or may hold characters past
  ASCII, a string that holds a byte past ASCII is given up, and the
  core's function computes it, where the crate's search would walk it. A
  string the search answers before any walk, as one in which the search
  of `photo` of `\yphoto\y` finds nothing, gets the core's answer, no
  match; the crate does not promise which strings it answers so. Under
  the C character type no string is given up.
- So the calls of the first match say which strings they gave up, an
  extension of the interface made in this change, tested by Kani and by
  Miri: in the crate an answer given up, which `Captures::matched` gives
  as the error of a string given up that the matches one after another
  give today, so that no caller of `matched` reads it as no match, as
  the maintainer decided on 2026-12-09; and a mask of the rows given up
  in the C entry points of the find, the filter and the match, as the
  find from a start has, the answers they keep packed so that each
  result goes to its row. The step gives those rows to the core's
  function, counted.
- A quantified part that holds a constraint, as `(?:^a)*` or `(?:\y)?`,
  and `(^)+` read without its groups, are taken as any group that does
  not capture, as the maintainer chose; a quantifier right after a
  constraint, as `^*`, and `(^)+` with its groups stay refused, as
  PostgreSQL rejects the first and the crate's tree cannot divide the
  second.
- The crate's public API gains `Classes::with_ascii`, a class given
  over ASCII alone for the bounds, and `Captures::matched` gives a
  `Result`; `openspec/specs/pg-regex/public-api.txt` changes a line and
  gains one, and `CallError::GaveUp` says its second reason; the forms,
  their rules and the reasons of the refusals change in the
  documentation of `Regex::new` and `Regex::with_options`, and the
  documentation of the calls over strings says that a constraint looks
  at the characters beside its place in the whole string and which
  strings are given up. The cache's key does not change.
- Inside the crate, each walk of an automaton over a piece of a string
  is given the byte before the piece and the byte after it, or the start
  and the end of the string, so that a constraint at an end of the
  piece sees its true neighbours, as PostgreSQL's engine reads them. An
  automaton with no constraint keeps the walks of today, and a pattern
  the crate takes today keeps its automata.
- The step of `kernels/regexp.c` gives the crate `alnum` for a bound of
  a word over the 127 characters of ASCII alone, one turn of its probe,
  and no probe over Unicode outside the C character type, as the
  maintainer chose; a new bit of the C API's flags of compiling says
  that `alnum` is given over ASCII alone, with no field added to
  `TessRegexCollation`, as the maintainer decided on 2026-12-09. The
  crate's check of `alnum`, not the scan, scopes the bounds;
  the other classes a pattern names probe as today.
- The corpus of `pg-regex` gains a world of constraints under `C`, with
  PostgreSQL's answers for the match, the groups, every match from two
  starts and the replacements; the worlds of refusals and the list
  written by hand follow, as do the recognizer of the forms, the model,
  the property tests, the live comparison of `pg-regex-check`, the fuzz
  target and `tessera-crosscheck`'s patterns.
- A walk with a constraint is a walk, a step a byte, and the byte after
  a piece is the one step of its end. The budget gains one kind of
  unit, the check of a string's bytes for a byte past ASCII, a step a
  byte; the setting and the accepted bound A4 do not change.
- The rule "The crate computes a taken pattern" of regexp-functions
  names the strings given up past ASCII among the kinds of rows the
  step leaves to the core, by a pull request of contracts and designs
  alone before the code that gives them up, widened as the maintainer
  decided on 2026-12-09.
- The flags `n`, `p` and `w`, which change `^`, `$`, `.` and bracket
  expressions with `^` around a newline, stay with the core, as their
  rows are today; the close gives them an entry of the roadmap, and a
  bound read exactly beside a character past ASCII another.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pg-regex`: the forms of a pattern it takes gain the anchors
  anywhere, `\A` and `\Z`, the quantified parts that hold one, and the
  bounds of a word read from the class `alnum` its caller gives, whole
  or over ASCII alone; every call over strings gives PostgreSQL's
  answers for them, or gives up a string it cannot read exactly.
- `regexp-functions`: the patterns with these constraints computed in
  batches under every deterministic collation, the rows given up
  computed by the core's function; the entry points of the find, the
  filter and the match gain a mask of the rows given up, and the
  flags of compiling a bit, `alnum` given over ASCII alone.

## Impact

- `crates/pg-regex`: the parser's constraints and their refusals; the
  expressions of the automata with `regex-syntax`'s assertions; the
  walkers' start states by the byte before a piece and the byte after
  it; the settled states of an automaton that looks ahead; the walk
  back's starts at a bound of characters; the new node's arm in the
  tree's code, whose rules do not change; the documentation of the
  forms and of the calls, and the crate's page; the model, the unit and
  property tests, the gate of the classes of Unicode, the test of
  allocations and the fuzz target, whose invariant of the readings
  gains the exception of a bound; the corpus files; the strings given
  up, the answer given up and `Classes::with_ascii`;
  `openspec/specs/pg-regex/public-api.txt`, a line changed and one
  more.
- `tools/pg-regex-check`: the recognizer, the world of constraints, the
  worlds of refusals, the list written by hand, the live comparison,
  and the count's record of the strings given up.
- `include/tessera/text.h` and `crates/tessera-capi/src/c/regex.rs`:
  the masks of the rows given up of `tess_text_regexp_find`,
  `tess_text_regexp_filter` and `tess_text_regexp_match`, the answers
  packed, and the bit `TESS_REGEX_CLASSES_ASCII`;
  Kani's proofs of the masks in
  `crates/tessera-capi/src/c/regex/proofs.rs`; the tests of
  `crates/tessera-capi/tests/text.rs`, whose `^a|b` is a sample of a
  refused pattern today, under Miri too; `test/installed/layouts.c`.
- `kernels/regexp.c`: the scan of the classes a pattern names, `alnum`
  over ASCII alone for a bound of a word, and the rows given up of every
  call given to the core's function. No function is registered or
  changes its arguments; `runtime/expr.c` does not change.
- Public headers: `include/tessera/text.h`. No setting changes. No
  format on disk or in shared memory changes.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` the
  constraints under the collations, `test/sql/kernels_module.sql` and
  `test/tessera_kernels_module_test.c` the rows the crate computes with
  constraints and those it leaves to the core.
- `tools/tessera-crosscheck/src/generate.rs` and its README;
  `bench/pg/regexp.sql` and `bench/pg/README.md`, with one table of
  their own; the record of the count in `docs/benchmarks/` at the
  close.
- Documents: `docs/limitations.md`, `docs/kernels.md` where it lists
  the forms.
- Contracts: `pg-regex`'s forecast names no constraint, so the change
  departs from it; the roadmap's entry `pg-regex-boundary` records the
  departure, its sixth, and the crate's first task makes the diagnosis
  it asks before any code (see the design, "The forecasts and the rules
  of the contracts"). regexp-functions' forecast names the strings given
  up by the calls of the first match and a bit of the flags of a
  collation's facts; its rule "The crate computes a taken pattern"
  changes its words, by a pull request of its own, as the maintainer
  decides.
- The roadmap: the entry `regexp-constraints` names the change and
  leaves at the close; the item of "Not placed" on anchors beside a `|`
  leaves too; `regexp-back-references` loses, at the close, the part
  of its "Known" that says the calls of the first match give no string
  up; new entries for the newline-sensitive flags and for a bound read
  exactly beside a character past ASCII.
