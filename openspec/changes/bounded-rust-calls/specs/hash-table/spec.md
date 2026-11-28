# Spec Delta

## ADDED Requirements

### Requirement: The passes over a whole table in pieces
`tess_table_regrow`, `tess_table_clear_key`, `tess_table_bloom` and
`tess_table_try_build_bloom` SHALL be calls in pieces, as the
requirement "A call in pieces" of the spec of `bounded-calls` says, each
over the resumable form of its pass that the spec of `relhash` names. A
piece SHALL be a check of chunks' headers, the zeroing of an index or a
filter in one go, at most a fixed count of records within one chunk,
or the publication of a shared filter; the checks of every chunk SHALL
come before the pass's first change. A
regrowth, a cleared key and a filter of one join SHALL be the work of
the table's one writer: until the call that ends the pass, no other
call SHALL use the table, and a pass left half done, by an error or a
cancel, SHALL leave a table that no call may use, released with the
query. The shared build SHALL be the work of the one
participant that claims the filter: it changes no byte of the table,
the others MAY read the table between its pieces, and SHALL find the
filter not ready until the call that ends the build publishes it; a
build left half done SHALL leave the table as it was and a filter that
no participant finds ready.

#### Scenario: A regrowth stopped at every piece
- **WHEN** a grouping regrows its table through calls that each stop
  after one piece
- **THEN** the new index finds the same records for every key as an
  index grown in one call, and the grouping's results do not change
- **Verified by:** pending

#### Scenario: A shared filter built in pieces
- **WHEN** one participant of a parallel join builds the shared Bloom
  filter in pieces while the others go on without it
- **THEN** no participant probes the filter before the last piece is
  in, and every probe after it passes every key of the table
- **Verified by:** pending

#### Scenario: A wrong last chunk given to a pass in pieces
- **WHEN** a regrowth or a cleared key in pieces is given chunks of
  which the last cannot be a chunk
- **THEN** the pass fails with an invalid argument before it changes
  anything, and the index, the chunks and the keys are as they were
- **Verified by:** pending

## MODIFIED Requirements

### Requirement: The C API over the crate
Each call of `tessera/table.h` over a table SHALL do what the calls of
the crate `relhash` do, as the requirement of the spec of `relhash`
named here says, and SHALL return the crate's error as a status, as
"The status of an error" says:

- `tess_table_format_version`, `tess_table_size`, `tess_table_create`
  and `tess_table_stats`: "The index of a table";
- `tess_table_chunk_init`, `tess_table_ref`, `tess_table_ref_chunk`
  and `tess_table_ref_byte`, which make a reference and split it:
  "Chunks and references";
- `tess_table_record_size`, `tess_table_record_bytes` and
  `tess_table_record`: "A record";
- `tess_table_append` and `tess_table_append_columns`, which take the
  index or none and without one append as a chunk writer does:
  "Appending rows";
- `tess_table_link`, which counts duplicates when asked: "Linking
  records";
- `tess_table_probe`, `tess_table_next_match`, `tess_table_gather`,
  `tess_table_gather_scattered`, `tess_table_gather_words`,
  `tess_table_gather_key` and `tess_table_payloads`: "Looking rows up";
- `tess_table_link_grouped` and `tess_table_next_in_group`: "Linking
  records";
- `tess_table_find_or_insert` and `tess_table_scan`: "Calls of one
  writer";
- `tess_table_regrow` and `tess_table_clear_key`, in pieces: "Calls of
  one writer" and "The passes over a whole table in pieces";
- `tess_table_partition`, which gives the partition of a hash:
  "Partitions of a table";
- `tess_table_append_partitioned_columns`, which takes the index or
  none and appends as a chunk writer does: "Appending rows by
  partition";
- `tess_table_split`: "Partitions of a table";
- `tess_table_find_or_insert_partitioned`: "Groups by partition";
- `tess_bloom_add` and `tess_bloom_probe`: "A Bloom filter of the
  keys";
- `tess_table_bloom`, in pieces: "A Bloom filter of the keys" and "The
  passes over a whole table in pieces";
- `tess_table_bloom_words` and `tess_table_bloom_words_within`: "A
  Bloom filter of the keys";
- `tess_bloom_shared_words`, `tess_bloom_shared_init`,
  `tess_bloom_shared_ready` and `tess_bloom_shared_probe`: "A shared
  Bloom filter";
- `tess_table_try_build_bloom`, in pieces: "A shared Bloom filter" and
  "The passes over a whole table in pieces";
- `tess_bloom_add_atomic`: "A shared Bloom filter";
- `tess_table_mark_words`, `tess_table_mark` and
  `tess_table_next_unmarked`, which take the index or none, and whose
  cursor starts at 0: "The marks of RIGHT and FULL joins".

Beside them the C API SHALL do what the crate leaves to its caller:

- the key columns of a call SHALL put each value into its word, an
  `int4` widened with its sign and an `int8` as it is, so that an
  `int4` key and an `int8` key of the same value match;
  `tess_table_gather_key` SHALL give a key's word as a Datum with its
  NULL flag;
- a lookup and a check against a Bloom filter SHALL take a mask of rows
  and a mask of results, and SHALL fill the mask of results whole with
  the rows the crate's call keeps;
- a call over chunks that is given the index SHALL check it before it
  changes anything: an append by partition SHALL refuse keys or a
  payload other than the index's, and a mark or a walk of marks a
  record size other than the index's;
- a debug build of the entry points SHALL check every chunk it is
  given;
- `TESS_TABLE_CHUNK_HEADER`, `TESS_TABLE_RECORD_HASH_OFFSET`,
  `TESS_TABLE_RECORD_NEXT_OFFSET`, `TESS_TABLE_RECORD_NULL_BITS_OFFSET`,
  `TESS_TABLE_RECORD_SIZE_OFFSET`, `TESS_TABLE_RECORD_HEADER` and
  `TESS_TABLE_KEY_SLOT` SHALL hold the crate's constants of a chunk and
  of a record, which `tess_table_layout` gives, and the kernels' module
  SHALL refuse a library whose constants differ;
- `tess_table_memory_limit` SHALL return a limit of memory as it is up
  to `TESS_TABLE_MEMORY_MAX`, 16 GiB, half of what the most chunks of
  the longest length hold, and that maximum for a larger limit;
- over a shared table the counters of a build, the words of a spill
  and the marks SHALL change by atomic operations too, and a barrier
  SHALL order what one participant did before the next phase of the
  others.

#### Scenario: Keys of int4 and int8 through C
- **WHEN** a record is read through `tess_table_record`, and rows with
  `int4` keys probe the records of `int8` keys and the other way round
- **THEN** the record has its `int4` key widened with its sign, and each
  row finds the record of its value
- **Verified by:**
  `crates/tessera-capi/tests/table.rs::the_entry_points_round_trip`;
  `crates/tessera-capi/tests/table.rs::int4_keys_find_the_records_of_int8_keys`;
  `crates/tessera-capi/tests/table.rs::int8_keys_find_the_records_of_int4_keys`

#### Scenario: The index a call over chunks checks
- **WHEN** rows are appended by partition to a table with an index of
  another count of keys, and then to that table with its own; and a
  mark or a walk is given a record size other than the index's
- **THEN** the wrong ones fail and change nothing, and the table's own
  rows go in
- **Verified by:**
  `crates/tessera-capi/tests/table.rs::an_append_by_partition_checks_what_it_is_given`;
  `crates/tessera-capi/tests/table.rs::marks_and_walks_that_cannot_be_done_are_refused`

#### Scenario: A debug build checks every chunk
- **WHEN** a probe that reads no chunk is given a chunk longer than
  1 MiB
- **THEN** in a debug build of the entry points it fails, and in a
  release build it goes on
- **Verified by:**
  `crates/tessera-capi/tests/table.rs::a_debug_build_checks_every_chunk`

#### Scenario: The most memory of a table
- **WHEN** limits of 0, 8 MiB and one byte under 16 GiB are given, and
  of 16 GiB, one byte over it, 64 GiB and the largest size
- **THEN** the first three come back as they are and the others as
  16 GiB, which fills half of the 32768 chunks of 1 MiB
- **Verified by:** `test/sql/table.sql::tessera_test_table_memory_limit`

#### Scenario: Sizes and partitions through C
- **WHEN** the size of a record is asked through the C API for 1 to 16
  keys and payloads of 0 to 1024 bytes, and for 0 and 17 keys; a chunk
  of records is split into partitions through the C API; and the
  kernels are asked the bytes of a chunk's used mark and the offsets
  of a record's fields
- **THEN** each size is the one `tess_table_record_bytes` gives, 0 and
  17 keys are refused, every record goes to the chunk of the partition
  `tess_table_partition` gives for its hash, and the kernels give the
  crate's constants
- **Verified by:**
  `test/sql/table.sql::tessera_test_table_record_size`;
  `test/sql/table.sql::tessera_test_table_partitions`;
  `crates/tessera-capi/tests/table.rs::the_layout_probes_match_the_types`;
  `test/sql/table.sql::tessera_test_table_layout`
