## ADDED Requirements

### Requirement: The C API over the filters of counts
The calls of `tessera/table.h` that size, add to and probe the filter of
counters and the filter of keys met twice, `tess_counts_*`, SHALL do
what the calls of the crate `relhash` do, as the requirement "Filters of
counts" of its spec says, and SHALL return the crate's error as a
status, as "The status of an error" says. `tess_counts_counters_bytes`
SHALL give the bytes of a filter of counters, the most blocks of 64
bytes, a power of two, within a limit, one block where it holds none;
`tess_counts_twice_words` SHALL give the words of a filter of keys met
twice, units of 16 words, a power of two, of 16 bits a key in each
array for a count of keys, halved while past a limit, one unit at
least. The caller SHALL allocate either aligned to 64 bytes and zeroed.
An add and a probe SHALL
take a mask of rows and the rows' hashes; a probe SHALL fill a mask of
results whole with the rows it keeps.

#### Scenario: Sized, filled and probed through C
- **WHEN** both filters are sized within 1 kB, 1 MB and 0 bytes, filled
  with the hashes of a batch whose mask leaves some rows out, and
  probed under floors of 1, 2 and 3
- **THEN** the sizes are those the crate gives, the counts and marks
  added are those of the selected rows, the results hold exactly the
  rows the crate keeps, and a filter of a wrong size is refused with
  its status
- **Verified by:**
  `crates/tessera-capi/tests/counts.rs::the_count_filter_entry_points_size_fill_and_probe`
