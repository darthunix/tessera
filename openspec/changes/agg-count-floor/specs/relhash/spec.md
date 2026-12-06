## ADDED Requirements

### Requirement: Filters of counts
Two filters of counts SHALL be powers of two of blocks of 64 bytes the
caller owns, as [the module
`counts`](../../../crates/relhash/src/table/counts.rs) lays them out.
In a filter of counters, an add of a hash SHALL raise the two byte
counters of one block that the module draws, each stopping at 255,
and the estimate of a hash SHALL never be below the number of its
adds, or 255 where that number passes 255. In a filter of keys met
twice, of two arrays of bits, an add SHALL set a hash's two bits in
the second array where both are set in the first, and in the first
otherwise, so that a hash added twice SHALL always be marked. A probe
SHALL clear from a mask of rows those a filter puts below a floor, a
floor past 255 taken as 255, and keep the others. The calls SHALL take
no memory.

#### Scenario: The counters and the bits of a hash
- **WHEN** one hash is added once and three times to empty filters of
  1, 2 and 1024 blocks
- **THEN** exactly the block, the two counters and the two bits the
  rule gives change; the estimate is the count of adds, and the hash
  is marked after its second add and not after its first
- **Verified by:**
  `crates/relhash/src/table/tests/counts.rs::the_counters_and_the_bits_of_a_hash`

#### Scenario: Never below the adds
- **WHEN** any sequence of adds of any hashes is made to filters of
  any size
- **THEN** each hash's estimate is at least the number of its adds, or
  255 past it, and each hash added twice is marked
- **Verified by:**
  `crates/relhash/src/table/tests/counts.rs::never_below_the_adds`;
  `crates/relhash/src/table/proofs.rs::a_counter_never_falls_below_the_adds`;
  `crates/relhash/src/table/proofs.rs::a_hash_added_twice_is_marked`

#### Scenario: A probe below a floor
- **WHEN** filters hold keys of known counts, some rows of a probe are
  not selected, and floors of 1, 2, a count between theirs and 300 are
  probed
- **THEN** exactly the selected rows a filter puts below the floor are
  cleared, a floor past 255 acting as 255, and the rows not selected
  stay out
- **Verified by:**
  `crates/relhash/src/table/tests/counts.rs::a_probe_below_a_floor`

#### Scenario: A filter of the wrong size is refused
- **WHEN** a filter of 0 bytes, of a size not a power of two of blocks,
  or hashes of another row count than the mask are given to add or to
  probe
- **THEN** the call fails, and the filter and the mask are as they
  were
- **Verified by:**
  `crates/relhash/src/table/tests/counts.rs::a_filter_of_counts_of_the_wrong_size_is_refused`
