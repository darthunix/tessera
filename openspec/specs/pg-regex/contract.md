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
in a server in UTF-8 under a deterministic collation, or, for a pattern
compiled by the facts of a collation its caller gives, the lower and
upper case of each character the pattern folds and the characters of
each class of the collation it reads, under a deterministic collation
whose facts are those its caller gives, so that a caller that leaves
every refused pattern to PostgreSQL and gives each pattern its
collation's facts gives PostgreSQL's answers everywhere.
- **Checked by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_answers`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_tests`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_every_match`;
  `crates/pg-regex/tests/corpus.rs::the_worlds_of_case`;
  `crates/pg-regex/tests/corpus.rs::the_worlds_of_classes`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_constraints`;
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

### No more of the caller's stack than documented
Compiling a pattern and each call over strings take no more of the
caller's stack than
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) documents, so that
a caller in a process that cannot catch an overflow, as a database's
backend, can bound what it leaves below its own check of the stack.
- **Checked by:**
  `crates/pg-regex/tests/stack.rs::the_deepest_shapes_found_within_the_bound_of_the_stack`

### A reference apart from the engine
The model the property tests compare the crate with shares no code
with the crate's tree, automata or division, only the parsed pattern,
so that a fault of the tree or the division cannot hide in both.
- **Checked by:** agent review — list every item of the crate that the
  model's module uses; any item but the parsed pattern and its parser
  fails the rule

## Forecast

- **Flags such as `n` or `x`, and more facts of a collation a caller
  gives, as the cases of the characters of a range beyond ASCII.** The
  parser, which reads the pattern by the flag, folds it for `i` by the
  cases its caller gives, so that a range beyond ASCII asks the cases
  of each of its characters, and reads its classes by the characters
  its caller gives; the automata it builds where a flag changes what a
  form matches, as `n` changes `.`, `[^...]`, `^` and `$`, not where
  the parser folds the pattern into forms they take; the building of
  the automata read backward and the measure of a pattern, where the
  facts a caller gives make its bracket expressions large, as the
  classes of Unicode make them; and the public API, whose `Options`
  carries the flag and, beside `Cases` and `Classes`, the facts of the
  call's collation, borrowed while compiling. A compiled value keeps
  nothing of them as facts of a collation: it keeps, in its parsed
  pattern and its automata, the ranges of the classes the pattern
  names, as the meaning of the pattern, as it keeps `[aA]` for a folded
  `a`. Not the tree, the division, or the search from a place and the
  replacement of every match, which `g` reads.
- **Constraints that look beside a place**, as the constraints that
  look ahead and behind, or a bound of a word read exactly beside a
  character past ASCII. The parser, which reads them as nodes; the
  automata, where they become assertions, or automata of the crate's
  own where `regex-automata` has no such assertion; the walkers, which
  give each walk the neighbours of its piece, its start state by the
  byte before it and its end by the byte after it, with the settled
  states and the starts of the walk back that depend on them; and the
  model and the corpus that check them. Not the tree's rules of
  division and of preference, as a constraint is a leaf of zero width
  in a plain part. The public API only for a bound read exactly past
  ASCII: the second reason of `CallError::GaveUp`, the strings given up
  past ASCII, and `Classes::with_ascii`, a class known over ASCII
  alone, which such a reading may no longer take; not for the
  constraints that look ahead and behind.
- **A bound of the work of a new kind of call, or of a string's.** The
  units of the budget of a call for each new walk or pass, checked
  before it or once where the budget covers the work, and a budget of a
  string's own where its work can grow faster than its bytes, past
  which a call gives the string up, as a matcher of back references
  would: the search of the match, the interfaces of the walks and of
  the division but not the rules by which they match, the replacement,
  and the errors of a call; not the parser, the building of the
  automata or the tree. `find_batch` and `find_batch_from` already say
  which strings they gave up, by an answer given up that
  `Captures::matched` gives as `CallError::GaveUp`, as the constraints
  need; a string the first match gives up past its own budget takes
  that answer, with no new item of the public API.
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
  takes the pattern compiled the same way, and reads the matches after
  the first by the search from a place that `regexp_replace` with `g`
  reads. A new call, for whether a match exists, or for the matches of
  a batch of strings at once, touches the search of the match; not the
  parser, the automata, the tree or the division.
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
