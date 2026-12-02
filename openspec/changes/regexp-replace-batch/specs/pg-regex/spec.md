## ADDED Requirements

### Requirement: The memory of a compiled pattern
A compiled pattern, [`Regex`](../../../crates/pg-regex/src/lib.rs),
and a replacement,
[`Replacement`](../../../crates/pg-regex/src/replace.rs), SHALL each
say how many bytes of memory they hold beside the value itself, so
that a caller that keeps them can bound the memory they hold together.
A compiled pattern's number SHALL stay under a ceiling that its
documentation names, the bound of its automata and what compiling keeps
beside them; a replacement's SHALL grow with the length of its text.

#### Scenario: Small and large
- **WHEN** a test compiles a pattern of one literal and a pattern near
  the bound of memory of its automata, and reads two replacements, one
  short and one long
- **THEN** each number is above zero, the large pattern's is above the
  small one's and under the documented ceiling, and the long
  replacement's is above the short one's
- **Verified by:**
  `crates/pg-regex/src/tests.rs::the_memory_of_a_compiled_pattern`;
  `crates/pg-regex/src/tests.rs::the_memory_of_a_parsed_pattern`;
  `crates/pg-regex/src/search.rs::the_memory_an_engine_holds`;
  `crates/pg-regex/src/replace.rs::the_memory_of_a_replacement`
