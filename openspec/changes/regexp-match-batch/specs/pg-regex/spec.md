## ADDED Requirements

### Requirement: Patterns compiled for a test of a match
The crate SHALL compile a pattern for a test of a match, a
[`Regex`](../../../crates/pg-regex/src/lib.rs) made by its constructor
`new_without_groups`, whose documentation holds its rules, its groups
read as groups that do not capture, as PostgreSQL compiles a pattern
whose caller asks for no piece of the match. Within its limits it
SHALL take every pattern of a form `Regex::new` takes, and the patterns
`Regex::new` refuses only for the division of a match among groups, a
quantified group that captures and `|` over a group that captures; it
SHALL refuse every other. Its limits are those of `Regex::new` but that
of the groups; as they bound other automata, a pattern near a limit may
be taken one way and refused the other. The
value SHALL be an ordinary `Regex` with no group: its `groups` SHALL be
0, and its answer for a string of valid UTF-8 without U+0000 SHALL be
whether the string holds a match and, in `get(0)`, the bounds of the
match, as PostgreSQL gives them for the pattern compiled without its
groups in a server in UTF-8 under a deterministic collation, with no
bounds for a group.

#### Scenario: PostgreSQL's tests over a small world
- **WHEN** every pattern of a world of tests, made by the generator of
  the world of answers with its groups that capture quantified or
  under `|`, is compiled for a test and matched against every string of
  up to three characters of `a`, `b`, `é` and a newline
- **THEN** whether each string holds a match, and the bounds of the
  match, are what PostgreSQL gives, read from its corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_tests`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Every pattern of Regex::new
- **WHEN** every pattern of the world of answers and of the list
  written by hand that `Regex::new` takes is compiled for a test too
  and matched against the same strings
- **THEN** it is taken, unless it passes a limit of the second way
  alone, its answers have no group, and whether each string holds a
  match and the bounds of the match are those of the corpus of answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_answers`;
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: The forms of a test over the worlds of refusals
- **WHEN** every pattern of the two worlds of refusals is compiled for
  a test
- **THEN** each one PostgreSQL rejects for its syntax is refused, each
  one that the recognizer of the forms, reading its groups as groups
  that do not capture, calls a form is taken unless it passes a limit,
  and each one taken is one it calls a form
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_characters`;
  `crates/pg-regex/tests/corpus.rs::the_world_of_refusals_by_tokens`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: Patterns taken for a test alone
- **WHEN** the patterns `^https?://(www\.)?([^/]+)/`, `(a|b)+c`,
  `(a)|b` and 40 groups that capture side by side, and a back
  reference, `(a)\1`, are compiled by `Regex::new` and for a test, and
  the ones taken are matched against strings chosen for each
- **THEN** `Regex::new` refuses all of them, the test takes all but the
  back reference, and whether each string holds a match and the bounds
  of the match are what PostgreSQL gives, read from its corpus of
  answers
- **Verified by:**
  `crates/pg-regex/tests/corpus.rs::the_list_written_by_hand`;
  `.github/workflows/ci.yml::diff -ru crates/pg-regex/tests/corpus`

#### Scenario: A test as the model
- **WHEN** patterns of the forms of a test, drawn at random past the
  small world, are compiled for a test and matched against strings
  drawn at random, ASCII and multibyte UTF-8
- **THEN** whether each string holds a match, and the bounds of the
  match, are what the reference apart from the engine says
- **Verified by:**
  `crates/pg-regex/src/properties.rs::a_test_answers_as_the_model`
