## Why

ClickBench's query 29 groups the rows of `hits` by
`REGEXP_REPLACE(Referer, '^https?://(?:www\.)?([^/]+)/.*$', '\1')`, the
domain of each referring address. Tessera has no batch form of
`regexp_replace`, so the core's function runs once a row. On
2026-11-30, at `main` 72b0565f, the query took 178.5 s with Tessera
on, about 800 billion cycles, where pg_duckdb takes 156.5 billion. A
profile put 87 per cent of the time in the core's `regexp_replace` and
80 per cent in its engine of regular expressions. The query reads 81
million rows with a `Referer` of 82 bytes on average: the core spends
some 8 600 cycles a row, about 100 a byte. The rest of the query, 9.4
per cent of the profile once the core's function (87.3) and the making
of `Datum` values of `Referer` for it alone (3.3) are left out, takes
about 75 billion cycles; the reading of `Referer` in the bytes form
stays in it. To come level with pg_duckdb the function has about 1 000
cycles a row, 12 a byte.

A faster engine must give the core's answers, and the engines of the
Rust ecosystem follow other rules. PostgreSQL takes the leftmost match
and, for a greedy pattern, its longest end. It then divides the match
among the pattern's parts by a tree it builds of the pattern: at each
concatenation the left part takes the longest piece that lets the right
part match the rest. The `regex` crate follows Perl's rule, which
chooses at each quantifier in turn, and gives other groups for some
patterns: on `abb`, `^a?(?:ab)?(b*)$` gives the group `bb` by Perl's
rule and `b` by PostgreSQL's.

The maintainer decided on 2026-11-30 to give Q29 a batch
`regexp_replace` with the goal of pg_duckdb's speed or better; to build
it on the deterministic automata of the crate `regex-automata`, with the
division of a match by PostgreSQL's rule in code of our own; and to make
that engine a crate of its own, compatible with PostgreSQL and tested in
detail against it before Tessera uses it.

## What Changes

- A new crate of the workspace, `pg-regex`, meant for use outside
  Tessera (`publish = true`), as `relhash`, `relspill` and
  `datum-arrow` are. It depends on `regex-automata` and `regex-syntax`
  alone, on no crate of Tessera and on no code of PostgreSQL, and has
  no unsafe code.
- It compiles a pattern of PostgreSQL's advanced regular expressions,
  read as `regexp_replace` without flags reads it, when the pattern is
  in the set of forms it takes, and refuses every other pattern: its
  caller leaves such a pattern to PostgreSQL. The forms: characters,
  `.`, bracket expressions, escapes of punctuation and `\n`, `\r`, `\t`,
  greedy quantifiers,
  groups that capture and groups that do not, `|` with no capturing
  group below it, `^` first and `$` last where no `|` lies outside a
  group; within limits of length, depth, groups and size.
- Over a batch of strings it finds, for each, the match and the bounds
  of its groups as PostgreSQL's engine finds them, and writes the string
  that `regexp_replace` returns for a replacement with `\1` to `\9`,
  `\&` and `\\`. Once a pattern is compiled, a call takes no memory and
  its time grows with the strings and their bytes, by a constant of the
  pattern. PostgreSQL's own refusal of a pattern as too complex, a
  measure of its automata, is not copied: a caller that must give
  PostgreSQL's errors compiles each pattern in PostgreSQL as well.
- A tool, `tools/pg-regex-check`, built on `tessera-pgtool`: it asks a
  PostgreSQL server for its answers over every pattern and string of a
  small world, writes them as the crate's corpus of answers, compares
  the crate with a running server, and counts the crate's cycles a byte.
- Tests: the corpus of PostgreSQL's answers read by Rust tests; a slow
  model of PostgreSQL's rule in the tests, compared with the crate by
  property tests; a fuzz target; the crate's mutants.
- CI: the crate alone, as `relhash`'s job; the comparison with
  PostgreSQL 18, 19 and master in the jobs that build them; larger
  bounds every night; the fuzz target in the fuzz workflow.
- The roadmap: the entry `pg-regex`, taken out of turn, and after it
  `regexp-replace-batch`, the batch function of Tessera on this crate,
  which takes the "Not placed" item of Q29's grouping key.

## Capabilities

### New Capabilities
- `pg-regex`: the crate of regular expressions with PostgreSQL's
  answers, the forms it takes, its match and groups, its replacement,
  and its calls without memory.

### Modified Capabilities

None.

## Impact

- New directories: `crates/pg-regex` with its rustdoc complete, as a
  crate meant for use outside Tessera must have it;
  `crates/pg-regex/fuzz`; `tools/pg-regex-check`.
- Dependencies: `regex-automata` 0.4 with the features that build and
  search dense automata from a parsed expression, and `regex-syntax`
  0.8 for that parsed form (both MIT or Apache-2.0, of the Rust
  project's regex family). Both are in `Cargo.lock` already, through
  `tracing-subscriber` and `proptest`; this is the first library of the
  workspace that ships them.
- Public headers, settings, SQL suites: none. The crate has no C API
  and no caller in Tessera in this change; `regexp-replace-batch`
  brings both.
- CI: the job "pg-regex alone" with the snapshot of the public API kept
  in the change's folder and moved to `openspec/specs/pg-regex/` at the
  close; the run that counts allocations; the comparison with
  PostgreSQL in the jobs that build it; the fuzz target; `pg-regex`
  among the test packages of `.cargo/mutants.toml`.
- Roadmap: `pg-regex` taken; `regexp-replace-batch` added after it.
