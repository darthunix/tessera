# pg-regex: the architecture contract

`pg-regex` is an engine of regular expressions that gives PostgreSQL's
answers, a crate meant for use outside Tessera. These rules keep it
free of the code around it, keep its answers PostgreSQL's or none, and
keep its calls safe to make from a hot loop. Each rule says what must
not happen and why; how the code is laid out is left to the work.

## Rules

### Free of Tessera and of PostgreSQL
The crate's library depends on no crate of Tessera and on no code of
PostgreSQL, and directly on `regex-automata` and `regex-syntax` alone,
with the crates they bring, its tests on the workspace's `alloc-count`
only under `cfg(count_allocations)`, so that it builds and ships by
itself and its answers are checked with no code of Tessera between it
and PostgreSQL.
- **Checked by:**
  `.github/workflows/ci.yml::printf '%s\n' regex-automata regex-syntax`;
  `.github/workflows/ci.yml::'dev cfg(count_allocations)'`;
  `.github/workflows/ci.yml::--no-verify -p pg-regex`

### No unsafe code
The crate has no unsafe code, so that a fault in its parser or its
walks is a wrong answer or an error, never a fault of memory in the
process that calls it.
- **Checked by:** `crates/pg-regex/src/lib.rs::#![forbid(unsafe_code)]`

### PostgreSQL's answer or a refusal
No pattern the crate takes that PostgreSQL compiles has, for a string of
valid UTF-8 without U+0000, a match or a group other than PostgreSQL's
in a server in UTF-8 under a deterministic collation, so that a caller
that leaves every refused pattern to PostgreSQL gives PostgreSQL's
answers everywhere.
- **Checked by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_answers`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_tests`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_every_match`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`;
  `.github/workflows/ci.yml::-p pg-regex-check -- compare`

### No memory in a call
Once a pattern and its replacement are compiled, no call over strings
takes memory, also when it fails, so that a caller can make it inside
a loop over rows, or over memory it owns, without a cost a row and
without the abort of Rust's allocator when memory runs out.
- **Checked by:**
  `crates/pg-regex/tests/alloc.rs::a_call_takes_no_memory`;
  `.github/workflows/ci.yml::-p pg-regex --test alloc`

### A reference apart from the engine
The model the property tests compare the crate with shares no code
with the crate's tree, automata or division, only the parsed pattern,
so that a fault of the tree or the division cannot hide in both.
- **Checked by:** agent review — list every item of the crate that the
  model's module uses; any item but the parsed pattern and its parser
  fails the rule

## Forecast

- **Flags such as `i`, `g` or `n`.** The parser, the automata it
  builds, and for `g` the call over a string; not the tree or the
  division.
- **A bound of the work of a call, or of a string's.** A budget of
  steps that a call over strings lessens, checked before each unit of
  its work, and a budget of a string's own, past which a call gives the
  string up: the search of the match, the interfaces of the walks and
  of the division but not the rules by which they match, the
  replacement, and the errors of a call; not the parser, the building
  of the automata or the tree.
- **Quantifiers that prefer the shortest.** The tree's rule of mixed
  preferences, a division that gives the left part its shortest piece,
  the search of the match; not the automata or the replacement.
- **A quantified group that captures, or `|` over one, compiled with
  its groups.** Nodes of iteration and alternation in the tree and
  their divisions; not the parser's forms of characters or the
  automata.
- **Other functions by a pattern, as `regexp_count`, `regexp_instr`,
  `regexp_substr` or `regexp_split_to_table`.** PostgreSQL compiles a
  pattern without its groups for each call that asks for none, as for
  `~` and `regexp_like`, and with them for the others; such a function
  takes the pattern compiled the same way. Its new call, for the
  matches after the first or for whether a match exists, touches the
  search of the match; not the parser, the automata, the tree or the
  division.
- **What a pattern compiled without its groups takes.** The parser and
  its forms, the recognizer of the forms and the corpus of answers;
  not the automata, the tree or the division, as a pattern without
  groups is one plain part.
- **A C API.** Entry points in the C API of Tessera over this crate's
  calls; of this crate, only what a caller that keeps compiled values
  needs to bound them, as the memory they hold.
- **A new major version of `regex-automata`.** The building and the
  walks of the automata and the snapshot of the public API; not the
  parser, the tree or the division.
- **A release of PostgreSQL that changes its answers.** The corpus of
  answers and the forms taken; a form whose answers differ between the
  supported releases is refused.
