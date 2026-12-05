## Why

Matching without regard to case, the operators `~*` and `!~*` and the
flag `i` of `regexp_replace`, `regexp_like` and `regexp_match`, is
computed by the core's function a row at a time, also inside Tessera's
batch nodes. `~*` and `!~*` are not registered, so a filter by them runs
through the core's interpreter inside `TessFilter`; `regexp_like` and
`regexp_match` with flags are not registered either; `regexp_replace`
with `i` is registered since its forms with flags came, but its step
leaves every row of such a call to the core's function. The core builds
the states of its automata again at each row and turns each string into
4-byte characters first: the filters of URLs of the family `regexp` of
`bench/pg` took some 1 600 to 2 800 cycles a row for the whole query by
the core's function, and its filter of the host by `~` some 103 with
`pg-regex` against 2 326 (design of regexp-functions, "The problem" and
"What it gained"). Nothing counts the forms without regard to case
yet: the family's first commit of this change gives the base.

The crate `pg-regex` gives PostgreSQL's answers for patterns read with
case. PostgreSQL folds a pattern with `i` by its collation's mapping of
one character to its lower and upper case (`regc_pg_locale.c`): under a
collation whose `LC_CTYPE` is `C` or `POSIX` only the 26 ASCII letters
pair with their capitals; under the builtin provider and ICU, Unicode's
simple mappings pair `é` with `É`, the Kelvin sign with `k`, `ſ` with
`S`; libc follows its locale, a Turkish one mapping `i` to `İ`. A
cluster takes its default collation from the environment of its
`initdb`, as CI's `C.UTF-8` of glibc, which is not of the C character
type. The maintainer chose on 2026-12-05 that the crate follows every
deterministic collation, given the core's cases by Tessera.

The change takes up the roadmap's entry `regexp-case-insensitive`, which
the maintainer placed after `regexp-replace-forms` on 2026-12-02 and
confirmed as the next on 2026-12-05. It is work on speed, so it comes
with a measurement plan.

## What Changes

- `~*` and `!~*` of `text` and of `char(n)` (`texticregexeq`, OID 1238;
  `texticregexne`, 1239; `bpcharicregexeq`, 1656; `bpcharicregexne`,
  1657) become predicates of the batch filter, and
  `regexp_like(text, text, text)` (6264) a predicate with flags;
  `regexp_match(text, text, text)` (3397) a value with flags, and its
  subscript by a constant; `regexp_replace` with flags (2285, 6251)
  takes `i` and `c` beside `g`. A pattern, flags, a start or a count
  that is a column leaves the expression to the core, as today.
- The step reads the flags for each batch as the core reads them: the
  letters `i` and `c`, and `g` for `regexp_replace`, in any order and
  number, the last of `i` and `c` deciding whether case matters. Flags
  with any other letter, and `g` for `regexp_like` and `regexp_match`,
  whose errors the core raises, leave the call's rows to the core's
  function, a row at a time, as they do today.
- When it compiles an entry without regard to case, the step builds a
  table of cases: each code point of the pattern and each of ASCII with
  its lower and upper case by the collation's mapping of one character,
  `pg_towlower` and `pg_towupper` on PostgreSQL 19 and master, the
  functions the core's regex engine calls. It gives the table to the
  crate, which folds the pattern by it as the core does, and frees it
  after compiling. PostgreSQL 18 keeps that mapping static; the step
  copies its strategies for the C character type, the builtin provider
  and libc, and leaves ICU to the core there, as the maintainer chose on
  2026-12-05. A collation that is not deterministic stays the core's,
  which raises its error.
- `pg-regex` gains a way to compile a pattern, with its groups or
  without them, by the lower and upper case of each character its caller
  gives, as PostgreSQL compiles with `REG_ICASE` under the collation the
  cases come from: `Regex::with_options`, `Options` and `Cases`, a table
  of the caller's rows, the two constructors of today kept, as the
  maintainer chose on 2026-12-05. The parser folds as `allcases` and
  `range` do, so the automata, the literals, the tree and the division
  serve the folded pattern unchanged; a character whose cases the caller
  does not give refuses the pattern. Its requirements of the match, the
  replacement and every match promise the answers PostgreSQL gives with
  `i` for a pattern so compiled. The corpus gains worlds of case under
  `C`, `pg_c_utf8` and `und-x-icu`, made by `pg-regex-check` from
  PostgreSQL's answers with the flag `i`; the list written by hand, the
  live comparison under libc's collations where a machine has them, the
  property tests, the test of allocations, the fuzz target and the
  snapshot of the public API follow. The caller's cases are an input the
  crate's forecast does not name, so the crate's task first makes the
  diagnosis of the roadmap's entry `pg-regex-boundary`.
- The rule "PostgreSQL's answer or a refusal" of the contract of
  pg-regex promises PostgreSQL's answers under every deterministic
  collation, which a pattern without regard to case keeps only under the
  collation whose cases its caller gave. A pull request of contracts and
  designs alone changes its words so, and adds to the list of the rule
  "The crate computes a taken pattern" of regexp-functions the rows
  whose cases Tessera does not give the crate: on PostgreSQL 18 for
  their collation's provider, and where a mapping gives a case that is
  not a character of Unicode. The
  maintainer decides both by its merge, before the crate's code.
- `tess_regex_compile` and `tess_regex_compile_filter` take a word of
  flags, its bit `TESS_REGEX_CASE_INSENSITIVE`, and a description of the
  collation's facts, `TessRegexCollation`, whose table of cases the spec
  draws; the classes of `regexp-class-escapes` will join it. The
  cache's key gains whether case matters.
- The flag `TESS_FUNCTION_SUBSCRIPT` promises at most five arguments of
  a function's own, one fewer than the compiler of expressions takes,
  where it promised two, so that `regexp_match` of three arguments
  computes its subscript too.
- The default of `tessera.regexp_call_budget`, the units of the crate's
  work and the accepted bound A4 do not change: a pattern without regard
  to case walks the same automata a byte a step, and the table is built
  once a compiling.
- `tessera-crosscheck` draws the forms under `C`, `pg_c_utf8`, `lc`,
  `und-x-icu` and a Turkish collation where the machine has one;
  `pg-regex-check count` compiles without regard to case and counts a
  filter in steps and its compiling; the family `regexp` gains its
  cases, each naming its collation, a pattern beyond ASCII among them,
  and its guard of flags left to the core takes `gx`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `regexp-functions`: `regexp_like` and `regexp_match` with flags in
  batches; matching without regard to case under every deterministic
  collation, by the core's cases that Tessera gives the crate; the flags
  `i` and `c` of `regexp_replace`; the compiling entry points' word of
  flags and description of a collation's facts; a flagged function's
  subscript with up to five arguments of its own.
- `pg-regex`: patterns compiled without regard to case by the cases its
  caller gives; the match, the replacement and every match of such a
  pattern.
- `string-bytes`: `~*`, `!~*`, and `regexp_like` and `regexp_match` with
  flags, join the string functions over the bytes form.

## Impact

- `crates/pg-regex`: the parser's folding by the caller's cases,
  `Regex::with_options` and `Options`, their documentation and the
  crate's page, the tests, the fuzz target, the corpus, and the snapshot
  `openspec/specs/pg-regex/public-api.txt`;
  `openspec/specs/pg-regex/contract.md` and
  `openspec/specs/regexp-functions/contract.md`: the rules' words, in a
  pull request of their own; `tools/pg-regex-check`: the worlds of case,
  the list written by hand, the live comparison and the count.
- `crates/tessera-capi/src/c/regex.rs` and `include/tessera/text.h`: the
  word of flags and `TessRegexCollation` of the two compiling entry
  points, with their Rust tests in `crates/tessera-capi/tests/text.rs`
  and `crates/tessera-capi/tests/regexp_alloc.rs`.
- `include/tessera/function.h` and `docs/function.md`: the promise of
  `TESS_FUNCTION_SUBSCRIPT`; no code of `runtime/expr.c` changes.
- `kernels/regexp.c`: the six functions registered, the flags read for
  each batch, the key's case, the table of cases and its builder by
  release, the rows of the core of the forms with flags.
- Public headers: `include/tessera/text.h`, the comment of
  `include/tessera/function.h`. No setting changes. No format changes.
- SQL suites: `test/sql/types.sql` and `test/sql/source_scan.sql` the
  cases, `test/sql/parquet.sql` the forms among the functions of a
  Parquet column, `test/sql/coverage.sql` and its expected file the
  forms in batches, `test/sql/kernels_module.sql` and
  `test/tessera_kernels_module_test.c` the step without regard to case
  and the table of cases.
- `tools/tessera-crosscheck/src/generate.rs`, `src/schema.rs` and its
  README; `bench/pg/regexp.sql`, `bench/pg/README.md`; the record of the
  count in `docs/benchmarks/` at the close.
- Documents: `docs/kernels.md`, `docs/function.md`,
  `docs/limitations.md`, `docs/parquet.md`.
- The roadmap: the entry `regexp-case-insensitive` names the change and
  leaves at the close; `pg-regex-boundary` and
  `regexp-functions-boundary` record the diagnoses;
  `regexp-class-escapes` says what it builds on, and
  `regexp-brackets-and-escapes` that its ranges widen the table of
  cases.
