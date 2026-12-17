# relkernels Specification

## Purpose
`relkernels` holds the inner loops of an SQL engine that runs a query a
batch at a time, where a **batch** is a group of rows kept by columns.
Its functions, called **kernels**, filter, compute, add up, hash and
look up integers, compute with decimals of at most 18 digits, and
compare, match and cut strings. The crate is meant for use outside
Tessera: the caller brings its own columns, and no format of an engine
lives in it.

## Requirements

### Requirement: A crate of its own
The kernels that another SQL engine can use SHALL be the Rust crate
`relkernels`, which outside its tests depends on no crate of Tessera but
`relhash`, the crate of the hash table, whose masks of rows it takes,
and SHALL build from its packed files with those of `relhash`. Its
documentation SHALL be complete by itself: every public item SHALL say
what it is for, what it takes and gives, its limits, and the errors it
returns, and an item whose result follows PostgreSQL where engines
differ SHALL say so.

#### Scenario: The crate packs without Tessera
- **WHEN** the crate is packed with `relhash`, as for publishing
- **THEN** it builds from the packed files, and no other crate of
  Tessera is among its dependencies
- **Verified by:** `.github/workflows/ci.yml::cargo publish --dry-run
  --locked -p relhash -p relkernels`; `.github/workflows/ci.yml::echo
  relhash | diff -u - target/relkernels-deps.txt`

#### Scenario: The crate's tests run alone
- **WHEN** the tests of the crate run as the only package
- **THEN** they pass
- **Verified by:** `.github/workflows/ci.yml::cargo test --locked -p
  relkernels`

#### Scenario: Documentation built with warnings as errors
- **WHEN** the documentation of the crate is built with every warning an
  error, and with a lint that refuses a public item without a text
- **THEN** it builds, and every example in it passes as a test
- **Verified by:** `.github/workflows/ci.yml::RUSTDOCFLAGS="-D warnings"
  cargo doc --locked -p relkernels --no-deps`;
  `.github/workflows/ci.yml::cargo test --locked -p relkernels --doc`;
  `crates/relkernels/src/lib.rs::#![deny(missing_docs)]`

### Requirement: Columns of the caller's form
A kernel of integers, a set, a count and a cast SHALL read a column
through the trait
[`ColumnReader`](../../../crates/relkernels/src/reader.rs), which the
caller implements over its own storage. They SHALL give the same result
whether the storage hands over whole words of 64 rows or one row at a
time, and the value that lies in the place of a NULL SHALL change
nothing.

#### Scenario: Whole words and single rows
- **WHEN** the same rows come from a column that hands over whole words
  and from one that hands over none
- **THEN** each kernel gives the same selected rows, the same mask of
  NULLs and the same value in every row that is not NULL, or the same
  error
- **Verified by:**
  `crates/relkernels/tests/filter.rs::filters_match_the_model_and_the_row_path_int4`;
  `crates/relkernels/tests/filter.rs::filters_match_the_model_and_the_row_path_int8`;
  `crates/relkernels/tests/compare.rs::comparisons_match_the_model_and_the_row_path_int4`;
  `crates/relkernels/tests/compare.rs::comparisons_match_the_model_and_the_row_path_int8`;
  `crates/relkernels/tests/arith.rs::every_shape_matches_the_model_on_both_paths_int4`;
  `crates/relkernels/tests/arith.rs::every_shape_matches_the_model_on_both_paths_int8`;
  `crates/relkernels/tests/smallint.rs::every_shape_matches_postgresql_on_both_paths`;
  `crates/relkernels/tests/aggregate.rs::aggregates_match_the_model_and_the_row_path_int4`;
  `crates/relkernels/tests/aggregate.rs::aggregates_match_the_model_and_the_row_path_int8`;
  `crates/relkernels/tests/hash.rs::chains_match_the_model_and_the_row_path_int4`;
  `crates/relkernels/tests/hash.rs::chains_match_the_model_and_the_row_path_int8`;
  `crates/relkernels/tests/cast.rs::widening_keeps_the_sign_and_the_nulls_on_every_shape_of_word`;
  `crates/relkernels/tests/cast.rs::narrowing_matches_the_model`;
  `crates/relkernels/src/set.rs::a_batch_writes_found_and_present`

#### Scenario: A value under a NULL
- **WHEN** a row of an addition is NULL and its place holds the greatest
  value, and no other row fails
- **THEN** the result of the row is NULL, and no overflow is reported
- **Verified by:**
  `crates/relkernels/tests/arith.rs::overflow_in_null_or_unselected_lanes_is_not_an_error_int4`;
  `crates/relkernels/tests/arith.rs::overflow_in_null_or_unselected_lanes_is_not_an_error_int8`

### Requirement: Calls refused
A kernel SHALL refuse masks and outputs of other row counts than the
selection's, and a column read through `ColumnReader` of another count,
before it changes anything. An operation of integers without a result in
a selected row, by a zero divisor or past the range of its type, SHALL
give an error of a type of its own, so that a caller tells it from a
refused call.

#### Scenario: Another count of rows
- **WHEN** a filter is given a selection of 64 rows for a column of 65
- **THEN** the call fails, and the selection is as it was
- **Verified by:**
  `crates/relkernels/tests/filter.rs::dimension_errors_never_read_or_mutate_int4`;
  `crates/relkernels/tests/filter.rs::dimension_errors_never_read_or_mutate_int8`

#### Scenario: A zero divisor
- **WHEN** a selected row of a division of integers has the divisor 0
  and a dividend that is not NULL, and no other row fails
- **THEN** the error is the one of a division by zero
- **Verified by:**
  `crates/relkernels/tests/arith.rs::semantics_follow_postgresql_int4`;
  `crates/relkernels/tests/arith.rs::semantics_follow_postgresql_int8`

#### Scenario: A zero divisor in a row left out
- **WHEN** the divisor 0 lies only in rows that are not selected or have
  a NULL dividend, and no other row fails
- **THEN** the call succeeds
- **Verified by:**
  `crates/relkernels/tests/arith.rs::nulls_propagate_and_unselected_rows_stay_unmarked_int4`;
  `crates/relkernels/tests/arith.rs::nulls_propagate_and_unselected_rows_stay_unmarked_int8`;
  `crates/relkernels/tests/arith.rs::overflow_in_null_or_unselected_lanes_is_not_an_error_int4`;
  `crates/relkernels/tests/arith.rs::overflow_in_null_or_unselected_lanes_is_not_an_error_int8`
