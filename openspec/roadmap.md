# Roadmap

The queue of work: what is not built yet, in the order it is taken. An
entry is one piece of future work. When it is taken up it becomes a
change (`openspec new change <name>`, the entry's name), and when the
change is closed the entry leaves this file; what the change leaves
undone comes back here as a new entry. A discussion of what a feature
would take ends in an edit of this file or of a change.

Most entries were carried over from the working plan when it was frozen
on 2026-10-04; "plan", "the log" and "lines" refer to
[docs/plan/plan-migration.txt](../docs/plan/plan-migration.txt), where
the reasons are recorded at length. Nothing here is a promise of the
product: what Tessera does is in `openspec/specs/`.

## The queue

In this order. The maintainer placed `counters-on-x86-and-linux`, the
AVX2 kernels, `linux-x86-support` and `oltp-guard-bench` on 2026-10-05,
in the review of pull request 45; the first two are closed, and the next
stage of the first, `bench-in-four-cells`, keeps its place. The
maintainer placed `explain-rows-per-loop` first on 2026-10-08, after
pull requests 49 and 50, and `join-pruning-cost` after it the same day;
the other entries keep the order of the decisions of 2026-09-30 to
2026-10-02 (plan lines 2810–2836, 6596–6603, 7378–7390). The maintainer
placed `spill-crate` first on 2026-10-28, after the close of
`table-crate`, and the float kernels second on 2026-11-01, after the
review of what more can move from C to Rust; both are closed. The
maintainer took the six findings of the AVX2 kernels on
2026-11-01, in three changes, which come after `spill-crate` in this
order; the first, of the benchmarks' inputs, is closed. The maintainer
took six entries out of turn on 2026-11-02, after an analysis of TPC-H
with Tessera on, in the order
`deform-without-restarts` (done), `bpchar-constant-compare` (done),
`right-anti-join` (done), `agg-dependent-columns`, `early-key-filter`
(done), `batch-index-join` (done); on the same day he moved
`agg-dependent-columns` after `batch-index-join`, once a measurement of
Q10 showed its aggregate's input row-wise. The maintainer took seven
entries out of turn on 2026-11-03, after an analysis of TPC-H with
`batch-index-join`, in the order `deform-past-varlena` (done),
`gather-sparse-batches` (done), `semi-anti-lookups` (done),
`numeric-reading`, `like-substring-search` (done), `agg-table-presize`,
`tpch-q9-plan`, the last with the foreign keys of the schema left
undeclared for now; the same day he moved `agg-dependent-columns`
between `agg-table-presize` and `tpch-q9-plan`, and on 2026-11-04
widened `lookup-outer-compaction`
into `gather-sparse-batches`. The maintainer took `source-scan` (done)
and then `parquet-fdw` (done) out of turn on 2026-11-20, for Tessera's
entry into ClickBench over the benchmark's Parquet files, and made the
Parquet wrapper the first source of the planning contract, so that
`parquet-fdw` no longer waits for `compressed-table-source`. On
2026-11-21 he put the boundary of types between PostgreSQL and Arrow,
`types-crate`, before `parquet-fdw`, as a crate of its own (done, the
crate `datum-arrow`), had `parquet-fdw` built on `source-scan`'s branch
before it is merged, and set the order of what follows them: grouping by
strings on the files' bytes, `text-keys-by-bytes` (done), then the
ClickBench entry, `clickbench-entry`. On 2026-11-22 the maintainer took
the sums of `bigint` values of 19 digits out of turn (done), after a
profile of ClickBench's query 4 on the branch of `parquet-fdw`, and the
same day `agg-distinct-spill` (done) after them, a finding of stage 2 of
ClickBench on that branch. On 2026-11-24 he took the views of strings in
the Parquet reader out of turn, `parquet-string-views` (done), and a
faster decompression of Snappy after them, `parquet-snappy` (done),
after a profile of ClickBench's Q26 at the end of the sort by bytes.
The same day, after profiles of ClickBench's queries furthest behind
pg_duckdb, he placed five entries after it in this order:
`parquet-page-headers` (done), `agg-date-min-max` (done),
`parquet-batch-arrays` (done), `parquet-integer-columns` (done),
`agg-sum-plus-constant` (done). On 2026-11-28 he took
`like-substring-search` (done) out of turn, named `tpch-q9-plan` the
next, and placed after it the page index and the Bloom filters of
Parquet files, `parquet-page-index` and `parquet-bloom-filters`, which
the files of other writers carry; and he set the ClickBench entry's
goal: Tessera no slower than pg_duckdb, faster at best. On 2026-11-29,
after profiles of the eight ClickBench queries furthest behind
pg_duckdb, he placed their findings after them, in this order:
`parquet-dictionary-clauses`, `agg-derived-keys`,
`agg-int-sums-in-words`, `string-key-hash`, `utf8-check-simd`,
`numeric-keys-by-digits` and `parquet-typed-columns`; the time of
Snappy's decompression went into `parquet-page-index` as a note. The
same day, after a full count of ClickBench at equal memory, he placed
`agg-q23-grouping` and `agg-dictionary-memory` after them, and took
the first out of turn; its cause was the Parquet reader, not the
grouping, and it was done as `parquet-forward-gaps`; and he took that
change's finding of the clause pass next, done as
`parquet-clause-pass`. On 2026-11-30, after a profile of ClickBench's
Q29, he took `pg-regex` out of turn, an engine of regular expressions
with PostgreSQL's answers as a crate of its own, and placed
`regexp-replace-batch`, Tessera's batch function on it, after it; the
first was done as the capability pg-regex, and the second as the
capability regexp-functions. On 2026-12-02 he placed
`regexp-match-batch` (done), `regexp-replace-forms` (done) and
`regexp-case-insensitive` (done) after `regexp-replace-batch`, in this
order. On 2026-12-03 he asked for eight entries of regular expressions
of everyday queries, under "Not ordered" below; the first,
`regexp-class-escapes` (done), was taken after
`regexp-case-insensitive`, and the second, `regexp-constraints`
(done), after it.
On 2026-12-05 he took `sanitizer-reach` out of turn, first, after ASan
came to see palloc's chunks; it was done in CI's and the nightly runs of
the sanitizers and of the random queries. On 2026-12-06 he took
`unwritten-bytes` after it, once its comparison chose Valgrind's
Memcheck; it was done as CI's job of Memcheck over the suites but the
longest, and left `randomized-allocations`. On 2026-12-06, after a
reading of deltax, an extension of PostgreSQL for time series that
keeps old partitions by columns, he took `agg-count-floor` (done) out
of turn, first, and placed after it, in this order, `agg-derived-keys`,
`parquet-min-max-statistics`, `agg-limit-groups` and
`crosscheck-limit-ties`. On 2026-12-07 he placed
`parquet-dynamic-filters` after them. On 2026-12-13, after a review of
what Greengage's plans leave to the core, he took three entries out of
turn and first, in this order: `greengage-not-in`,
`greengage-two-stage-aggregates` and `greengage-setop-columns` (done,
by the change greengage-core-shapes). The queue:

1. `whole-word-decisions`: When and where a driver takes a word whole,
   on both machines
2. `relhash-prefetch-by-size`: The prefetch hint of `relhash` by the
   size of the table
3. `explain-rows-per-loop`: The rows a node removed, per loop as the
   core shows them
4. `join-pruning-cost`: The cost of a pruning join over the partitions
   left
5. `bench-in-four-cells`: `tessera-bench` in the four cells of the
   counters
6. `linux-x86-support`: Linux on x86-64 checked as the target platform
7. `oltp-guard-bench`: OLTP guard family of benchmarks
8. `runs-left-from-section-9`: Runs left to the maintainer from
   section 9
9. `tpch-short-set`: TPC-H step 7: the short query set for A/B
10. `tpch-parallel-and-jit`: TPC-H step 8: parallel series and the
    `jit = on` control run
11. `tpch-indexed-schema`: TPC-H step 9: schema with indexes on foreign
    keys and dates
12. `tpch-sf10`: TPC-H step 10: SF10
13. `backward-scan-mark-restore`: Backward scan and mark/restore
14. `pg-duckdb-comparison`: Comparison with pg_duckdb

## By measurement

Taken when a measurement of the TPC-H runs shows the loss (plan lines
2810–2814):

- `spill-sum-states`: Spill of sum states instead of rows

## Later

After the queue, by decisions of 2026-09-20 to 2026-09-22 (plan lines
210, 2788–2799), which are older than the queue and put it after AVX2;
the AVX2 kernels are done, so these wait for the queue alone:

- `prosupport-batch-functions`: Extension batch functions through prosupport
- `table-key-types`: Keys of more types in the hash table itself; the
  maintainer moved it here from the head of the queue on 2026-10-07
- `join-pruning-other-keys`: Pruning by a join's keys of other ordered
  types; the maintainer placed it here on 2026-10-09

## Not ordered

These have no place in the queue. The maintainer places an entry when it
is wanted; several wait for a measured case.

- `projection-whole-row`: a whole row and `tableoid` computed by the
  runtime's projection, so that a batch node serves them
- `parquet-reader-boundary`: the boundaries of the Parquet reader,
  which the bytes form and the views of strings crossed beside the
  forecast
- `parquet-copy-plan-boundary`: the boundary between the module
  `tessera_parquet` and Tessera's nodes, which the plan of a copy
  written in parallel crossed beside the forecast
- `parquet-copy-parallel-gain`, `parquet-copy-ordered-parallel`: what
  the change `parquet-copy-parallel` left undone
- `copy-to-stdout-parquet`, `parquet-codecs`, `parquet-copy-types`,
  `parquet-copy-progress`, `parquet-copy-batches`,
  `parquet-uncut-bounds-option`: what the change `parquet-copy` left
  undone
- `parquet-copy-past-the-line`: the URLs with Snappy past the core's
  CSV and the wide table past pg_duckdb, after `parquet-copy`
- `datum-arrow-input`: the input of a column of `datum-arrow`, which
  the views of strings changed beside the forecast
- `pg-regex-boundary`: the boundary of `pg-regex`, which the memory of
  a compiled pattern, a second way to compile, the budget of a call,
  the cases a caller gives, the building of the automata of a class and
  the walks given their neighbours crossed beside the forecast
- `regexp-functions-boundary`: the boundary between the batch functions
  of regular expressions and the compiler of expressions, which the
  subscript of `regexp_match`, calls of six arguments, the rows of the
  core and the setting of a call's budget crossed beside the forecast
- `parquet-scan-readers`: the boundary between the Parquet node's pass
  over its clauses and the scan's making of readers, which the pass a
  column at a time crossed beside the forecast
- `snappy-on-x86`: the decoder of Snappy counted on Linux x86-64, and
  the shuffle of SSSE3 chosen while running
- `parquet-pages-cost`: what the reader's own pages cost a query of
  numbers, 2 per cent of Q8's instructions not explained
- `parquet-wrapper-rows`: the wrapper's rows, which set every
  attribute of a row before its columns, and Q3's cycles with Tessera
  off after `parquet-reader-boundary`
- `spill-rows-writer`: the rows a node writes by partition through
  the one writer of chunks of columns, once it costs no more; the
  maintainer took it out of `spill-crate` on 2026-11-14
- `spill-runs-host`: the host of a sort's runs apart from the sort
  node, for a second user of the machine of the runs
- `spill-file-set-owner`: the spill host's set of files a type of its
  own, behind `runtime/spill.c` alone
- `spill-block-kinds`: one map of a block's codes in the C API, and an
  enum of kinds that grows
- `lookup-key-splitting`: A batch's keys split where their rows outgrow
  hash_mem
- `lookup-heap-pages`: The heap's pages in the index lookup's cost
- `lookup-first-row`: A lookup that reads a key's first passing row
- `window-functions`: Batch window functions
- `merge-join`: TessMergeJoin
- `minimal-tuples-for-storing-parents`: Minimal tuples for a parent that
  stores rows
- `mixed-inputs`: Mixed inputs
- `compressed-table-source`: Compressed test table AM
- `direct-arrow-batches`: Direct Arrow batches
- `bytes-form-consumers`: The bytes form of strings through TessAppend,
  in `min` and `max` of a string and in joins by a string
- `datum-fallback-native-forms`: Datum fallback for date, timestamp and
  text representations
- `greengage-gporca`, `greengage-segment-counters`,
  `greengage-index-paths`, `greengage-cluster-shapes`: what the change
  `greengage-port` left undone
- `greengage-parquet-shared-files`, `greengage-parquet-set-switch`: what
  the change greengage-parquet left undone
- `greengage-core-forms`: what the change greengage-core-shapes left to
  the core
- `gporca-and-nulls`, `gporca-scan-under-motion`,
  `gporca-grouping-before-motion`: where Tessera under GPORCA is slower
  than under PostgreSQL's planner, as the change greengage-gporca
  measured
- `gporca-index-loop-lookup`: what the change greengage-index-paths
  left, its lookup slower than the core's loop on PostgreSQL 12 where
  a batch's keys do not repeat
- `greengage-ao-bitmap-reader`: the room the change
  greengage-index-paths measured for a reader of a table by column fed
  by a bitmap
- `string-bytes-boundary`: the rule of a key's bytes, which a core
  older than 18 crossed beside the forecast
- `source-scan-boundary`: the walk of the registry of sources, which a
  core older than 18 crossed beside the forecast
- `heap-scan-bitmap-boundary`: the bitmap mode's walk of pages, which
  a core older than 18 crossed beside the forecast
- `types-outside-tpch`: Types outside TPC-H
- `remaining-expression-forms`: Expression and aggregate forms still on
  the row path or with the core
- `parallel-worker-page-faults`: Parallel workers: page faults and their
  diagnostics
- `parallel-final-grouping`: Parallel final stage of grouping for many groups
- `agg-distinct-dictionary-spill`: The DISTINCT sets of values a
  dictionary numbers, and the set without `GROUP BY`, past `hash_mem`
- `agg-distinct-groups-spill`: The groups of a grouping with DISTINCT
  to disk, and its partial form for parallel plans
- `agg-wide-record-spill`: The spill of wide records of cold groups by
  the input's columns
- `agg-fold-more-forms`: Aggregates folded over dates and times,
  `numeric` without a precision and parameters of a generic plan
- `agg-fold-parallel`: Aggregates folded in the partial and final
  stages of a parallel plan
- `merge-append`: Batch MergeAppend
- `one-sum-state-shape`: "One sum state" record form
- `hot-code-alignment`: Alignment of hot code
- `avx-512`: AVX-512 as a third SIMD group, if AVX2 proves not enough
- `small-c-leftovers`: Small C leftovers of section 9
- `projected-batch-pins`: Pins of the last projected batch
- `documents-after-the-move`: The documents once every part has its folder
- `aggregate-states-and-sort-items`: The aggregate states and the items
  of a sort, out of the table's guide
- `core-regression-corpus`: PostgreSQL's regression suite as a corpus of
  Tessera's checks
- `force-mode`: A mode that plans Tessera's nodes wherever they are
  possible
- `explain-alternatives`: EXPLAIN shows the alternatives Tessera weighed
- `kernel-errors-on-demand`: A kernel's error only for the rows a plan
  needs
- `top-n-bound-in-scan`: The bound of a top-N sort in the scan below it
- `debug-checks`: A plan check, random column forms and a corpus of
  types in the debug build
- `sturdy-bulk-loops`: Loops over whole words that keep their values
  across the call of a vector kernel
- `pmu-on-x86-linux`: The counters on x86-64 Linux and on two kinds of
  cores, on hardware
- `pmu-on-crates-io`: The crate `pmu` published on crates.io
- `mutants-of-other-crates`: The mutants that survive in the crates
  beside `relhash`
- `relhash-on-crates-io`: The crate `relhash` published on crates.io
- `rust-memory-quota`: A quota of the memory Rust holds in a process, by
  a setting
- `parquet-pattern-clauses`: LIKE and regular expressions checked by
  the Parquet source through one mechanism
- `pg-regex-test-call`: A call of `pg-regex` that answers only whether
  a string holds a match
- `regexp-class-sets-cache`: The characters of a collation's classes
  kept in the cache, each class probed once a collation in a process
- `regexp-newline-flags`: The flags `n`, `p` and `w` in batches
- `regexp-bounds-past-ascii`: A bound of a word read exactly beside a
  character past ASCII
- `regexp-every-match-once`: The replacement of every match keeping
  the matches its sizing finds for its write
- `regexp-given-up-cost`: The cost of a string given up past ASCII
- `regexp-shortest-quantifiers`: The quantifiers that prefer the
  shortest, as `*?`
- `regexp-group-repetition`: A quantified group that captures, and `|`
  over one, in the values of a match
- `regexp-back-references`: Back references inside a pattern, as
  `(.)\1`
- `regexp-lookaround`: The constraints that look ahead and behind
- `regexp-brackets-and-escapes`: Ranges beyond ASCII letters and
  digits, `\` inside brackets, and characters by their codes
- `regexp-more-functions`: `regexp_count`, `regexp_instr`,
  `regexp_substr`, the splits and `regexp_matches`

From the review of 2026-11-01 of what more can move from C to Rust and
what else would make Tessera more reliable, in the order the review
proposes. The gain of a move is one owner of a rule and a place where a
model test or a proof reaches it; most C calls PostgreSQL and stays.

- `weekly-mutants`: Every mutant of the workspace, every week
- `capi-fuzz`: A fuzz target of the arguments of `tessera-capi`'s
  entry points
- `golden-corpus`: The answers of PostgreSQL's functions as the
  kernels' oracle
- `zone-rules-in-rust`: The rules of local time of a zone in Rust, as
  fast as the C code
- `contracts-of-the-c-path`: Contracts of `tessera-capi` and
  `tessera-kernels`, with no memory taken
- `bounded-rust-calls`: Rust calls bounded in time
- `agg-count-floor-wide-counters`, `agg-count-floor-string-keys`,
  `agg-count-floor-clauses-once`, `agg-count-floor-distinct`,
  `agg-count-floor-parallel`: what the change `agg-count-floor` left
  undone
- `relhash-counts-boundary`: the boundary of `relhash` past its
  tables, which the filters of counts crossed beside the forecast
- `relkernels-for-tarantool`: what the crate `relkernels` lacks for the
  SQL of Tarantool, once its prototype says what it wants
- `crosscheck-draws`: What the random queries never draw
- `condition-logic-test`: A random test of the logic of conditions
- `join-output-machine`: The join's rounds and tails as a Rust machine
- `randomized-allocations`: palloc's chunks filled with changing bytes
  in CI's assert build
- `linux-arm64-ci`: PostgreSQL on Linux AArch64 in CI
- `grouping-phases-machine`: The grouping's phases as a Rust machine
- `float-aggregate-transitions`: The float transitions of the generic
  aggregates in Rust

From a reading on 2026-11-25 of how two other projects check their
code: pgrust, PostgreSQL rewritten in Rust, and S3R, the object store
of Picodata, in a talk of its author. Both try their checks on known
faults, and S3R makes each race a case with a name.

- `kernel-proofs-against-c`: Kani proofs of the kernels against
  PostgreSQL's own C
- `checks-with-teeth`: The random queries and the suites tried on
  planted faults
- `phase-injection-points`: Injection points at the boundaries of the
  parallel phases, held by tests
- `shared-state-in-designs`: The four answers of a design that changes
  state shared by processes
- `invariant-holders-review`: A review that names the code keeping
  each requirement

From the second comparison with pg_vexec, on 2026-12-06. The maintainer
took both: the first for when the Greengage port reads append-only
blocks, the second after `crosscheck-limit-ties`.

- `ao-reader-clauses-and-runs`: The reader of append-only blocks under
  a scan's clauses and over blocks with NULLs, RLE or delta
- `parquet-dynamic-filters`: Groups of rows of a Parquet file skipped
  by a hash join's keys and a top-N's bound

## Entries

### regexp-class-sets-cache

The characters of a collation's classes kept in the cache of compiled
patterns of `kernels/regexp.c`, so that each class is probed once a
collation in a process. A finding of the count of the change
`regexp-class-escapes`.

- **What:** The second stage of the sets of `regexp-class-escapes`:
  the ranges of each class that the step builds by the core's test of
  one character, kept for the collation as entries of a second kind of
  the one cache, keyed by the collation and the class and counted in its
  bound. An entry whose pattern names a class then pays no probe where
  its collation's class is kept, and each class is probed once a
  collation in each process; a worker of a parallel query, whose cache
  starts empty, still pays it once.
- **Why:** The count of `regexp-class-escapes`
  (`docs/benchmarks/2026-12-08-regexp-class-escapes`): in the first
  execution of a new session, the probe of `alnum` took 0.23 of the
  compiling and the core's first rows of `regexp_class_word_utf8`,
  28.2 M of 124.5 M cycles under `pg_c_utf8`, past the tenth that the
  change's design set as the mark to ask this stage; no probe of one
  class passed the other mark, 20 ms, the most `alnum` under libc at
  18.0 to 18.7 ms, and the nine classes together took 68.2 to 69.4,
  76.5 to 84.5, 24.5 to 30.5 and 158.9 to 161.3 ms under `pg_c_utf8`,
  `pg_unicode_fast`, ICU and libc. On 2026-12-08 the maintainer kept
  the first stage, the classes built for an entry while it compiles and
  freed after, and sent this stage here with these numbers.
- **Known:** It changes first, in a pull request of contracts and
  designs alone, the words of regexp-functions' rule "Kept memory within
  a bound", which name the compiled patterns alone; the design of
  `regexp-class-escapes` proposed: "The memory this part keeps past a
  call is only the entries of one cache, within a bound of memory that
  counts their keys and their values, the compiled patterns and the
  characters of a collation's classes, so that what it keeps outside
  the memory contexts has a bound that no query can raise." The rule's
  check, `tessera_test_kernels_module_regexp_bound()`, then gains a
  bound that holds a pattern's entry and not its sets. It touches the
  cache, which the forecast's item of more facts of a collation does
  not name: a departure, which opens an entry for the boundary of the
  cache, `regexp-cache-boundary`. The entry being compiled must stay in
  the cache while its sets are inserted and while the step uses it
  after: the sets enter behind it in the order of use, or it moves to
  the head again after them, and the eviction keeps it, so that no
  bound, also one lowered for a test that holds the pattern alone,
  frees it. The sets count in a count of their own, so that the count
  of entries the suites read stays the patterns'; their keys, the
  collation and the class, have a use of their own that no step looks
  up for a pattern. The probe of one class stays a loop that turns
  "regexp class" every 65 536 code points.
- **Depends on:** nothing.
- **Capabilities:** regexp-functions
- **Size:** an OpenSpec change.

### regexp-newline-flags

The flags `n`, `p` and `w` of the functions of regular expressions in
batches. Left undone by the change `regexp-constraints`.

- **What:** The crate reads a pattern under the flags `n`, `p` and `w`,
  and the steps of `kernels/regexp.c` give it their rows: under `n` and
  `p`, `.` and a bracket expression with `^` no longer match a newline;
  under `n` and `w`, `^` and `$` also match beside a newline, where `\A`
  and `\Z` never do.
- **Why:** The step's one reading of the flags takes `g`, `i` and `c`
  alone and leaves every other letter's rows to the core's function, a
  row at a time. `regexp-constraints` took `^` and `$` anywhere in a
  pattern, but only as the start and the end of the string, which is
  their reading without these flags.
- **Known:** `regex-syntax` has the line anchors `StartLF` and `EndLF`,
  which could give `^` and `$` beside a newline. But the flags `start`
  and `end` of the crate's parsed pattern would no longer tie a match to
  the string under `n` or `w`, so their fast paths need a condition;
  the step's reading of the flags and the cache's key gain a letter
  each; and the corpus needs answers under the flags, over strings that
  hold a newline, as the strings of its world of answers do. The
  contract's forecast of pg-regex names flags such as `n` in the parser
  and the automata, and that of regexp-functions the other flags in the
  steps, the entry points by a bit, and the cache's key.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-bounds-past-ascii

A bound of a word read exactly beside a character past ASCII, under a
collation whose words go past ASCII. Left undone by the change
`regexp-constraints`.

- **What:** The crate answers, rather than gives up, more of the
  strings with a byte past ASCII under a pattern whose bounds read an
  `alnum` that holds or may hold characters past ASCII, so that the
  core's function computes fewer such rows. The ways, from the most
  complete:
  - (W3) every collation read exactly, by an automaton of the crate's
    own that removes each bound into the classes beside it, as
    PostgreSQL's compiler does (`pullback` and `pushfwd` of
    `regc_nfa.c`), by the whole `alnum` the step would then probe;
  - the quit of the walkers: they quit on a byte past ASCII, as
    `regex-automata`'s quit bytes do for its bound of Unicode, so that a
    string is given up only where a walk reads such a byte;
  - the check of the held literal made again before a string is given
    up, so that a string without the literal every match holds is
    answered "no match" in every batch, not only where the batch makes
    that check, which also fixes which strings are given up.
- **Why:** Under `pg_c_utf8`, ICU and libc for a language,
  `regexp-constraints` gives up a string with a byte past ASCII where
  its search would walk it, also far from any bound, as `фото photo`
  for `\yphoto\y`, and every such string of a pattern with no literal
  the crate searches, as `\y[0-9]+\y`. On 2026-12-09 the maintainer
  chose the strings given up, (W2), over (W3), and asked for this entry
  with the quit of the walkers and the check made again, to be taken if
  a count of given-up rows asks for it. Its count: `\y[0-9]+\y` over
  strings of many scripts, every row given up, took 1.053 of the base's
  cycles, where the core's function computed every row too
  (`regexp_word_bound_scripts`,
  `docs/benchmarks/2026-12-10-regexp-constraints`).
- **Known:** (W3) needs automata of the crate's own in place of
  `regex-automata`'s for every pattern with a bound, and the step's
  probe of `alnum` over Unicode for a bound, some 2 to 19 ms once an
  entry in a backend, which the change refused. The quit of the walkers
  changes every walk: each must take a quit state as a string given up,
  the settled states meet moves that quit, a start state cannot be had
  for a byte past ASCII before a piece, and a pattern with a character
  past ASCII beside a bound, as `é\y`, would quit on its own match; and
  as the walk back for the leftmost start reads the whole string, a
  pattern with no literal gives up as many strings. The check made again
  costs a scan of each string bound for the core and a branch in the
  search's path; the crate promises no set of strings given up, so it
  changes no promise. The contract's forecast of pg-regex names the
  constraints that look beside a place, a bound read exactly past ASCII
  among them.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-every-match-once

The replacement of every match keeping the matches its sizing finds
for its write. A finding of the count of the change
`regexp-constraints`.

- **What:** `regexp_replace` with `g` searches each string twice: the
  step's find sizes each replaced string by
  `Replacement::replace_every`, and its write searches every match
  again to copy it, as a room for the matches of a word would grow with
  its bytes. The write takes the matches the sizing found, kept within a
  bounded room, and searches again only past it.
- **Why:** The count of `regexp-constraints`
  (`docs/benchmarks/2026-12-10-regexp-constraints`) passed two
  thresholds that the maintainer accepted on 2026-12-10 as this
  finding, with no try then: the trim `regexp_trim_g` took 2.527 of the
  cycles of its twin of two calls, `regexp_trim_twice`, past 2, and
  `regexp_trim_url_g` 4.548 of `regexp_trim_url_twice`, past 4. The
  crate's count over the short strings: every match's sizing took 346.7
  and its write 364.1 cycles a string, each searching the whole string
  some 2.3 steps a byte, where the twin's two first matches take 81.1
  and 86.4; over the URLs 658.6 and 678.5 against 69.2 and 73.2. And
  `\Y` took 19.97 cycles a step over strings of characters of two to
  four bytes, past the 17 of the budget's default, where `a{0}`, with no
  constraint, took 19.48: the cost of the path of every match, some 350
  cycles an empty match, not of the constraint; accepted the same day as
  the same finding.
- **Known:** Regexp-functions' design takes the two searches as the
  price of a room that does not grow with the bytes; a bound of the
  matches kept, a word's or a string's, keeps that. The item of "Not
  placed" "Every match costs some 270 cycles a match beyond its bytes"
  is the same path: a profile of a search from a place comes first, and
  may find the cost of a match before the second search. The answers of
  the find from a start are kept in the compiled value's room for `n`
  of 1 and more, not for every match. The forecast of pg-regex names
  the replacement among the parts a bound of the work of a new kind of
  call touches; that of regexp-functions, the entry points.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-given-up-cost

The cost of a string given up past ASCII. A finding of the count of
the change `regexp-constraints`.

- **What:** A row given up past ASCII costs the core's own cycles and
  little more: the crate's check and call before the core computes the
  row, and the step's handling of it.
- **Why:** The count of `regexp-constraints`
  (`docs/benchmarks/2026-12-10-regexp-constraints`) passed two
  thresholds that the maintainer accepted on 2026-12-10 as this
  finding, with no try then: `regexp_word_bound_scripts`, `\y[0-9]+\y`
  over strings of many scripts under `pg_c_utf8`, every row given up,
  took 1.053 of the base's cycles by the least counts, 1.054 by the
  median and 1.053 by instructions, past 5 per cent, some 77 cycles a
  row more. The crate gives each string up at 59.3 cycles and 213.3
  instructions, its first byte past ASCII near its start, and the step
  adds some 18 cycles. Charged some 1.5 steps, such a string reads 39.08
  cycles a step, past the 17 of the budget's default.
- **Known:** Where the 59 cycles go is not counted: the call's setup
  for a word, the check of the bytes and the answer given up written.
  A profile of the crate's call over such a word comes first. A string
  given up is charged fewer steps than its cycles would buy, which the
  budget's unit of the check, a step a byte, may need to say.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** small.

### regexp-shortest-quantifiers

The quantifiers that prefer the shortest: `*?`, `+?`, `??`, `{m}?`,
`{m,}?` and `{m,n}?`.

- **What:** The crate takes these quantifiers, alone and mixed with
  the greedy ones, as `"(.*?)"` and `<.+?>`.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: a quoted piece by `substring(s FROM
  '"(.*?)"')`, a tag removed by `regexp_replace(s, '<.+?>', '', 'g')`,
  whose flag `g` Tessera computes in batches since
  `regexp-replace-forms`.
- **Known:** The core's rules of preference are not Perl's. A branch
  prefers the shortest match as a whole when the first of its
  quantified parts that has a preference prefers the shortest; `{m}`
  and `{m}?` take the preference of their part, and a pattern with a
  `|` at the top prefers the longest. So on `aaab`, `substring` gives
  an empty string by `a*?` and `aaa` by `a*?|b`. On `abc01234xyz`,
  `regexp_match` with `(.*?)([0-9]+)(.*)` gives
  `{abc,0,""}` in the core, where Perl's rule gives the groups `abc`,
  `01234` and `xyz`. The contract's forecast names what the change
  touches: the tree's rule of mixed preferences, a division that gives
  the left part its shortest piece (`crevcondissect` in `regexec.c`),
  and the search of the match.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-group-repetition

A quantified group that captures, and `|` over a group that captures,
in the values of `regexp_replace`, `regexp_match` and `substring`.

- **What:** `Regex::new` takes a group that captures under a
  quantifier, as `([0-9]{1,3}\.){3}[0-9]{1,3}` or `(ab)+`, and a `|`
  over branches that hold such groups, as `(a)|(b)` or
  `(?:([0-9]+)px|([0-9]+)em)`. Filters take them already, as
  `Regex::new_without_groups` reads every group as one that does not
  capture.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: a part of an address or of a list taken by
  `substring` or `regexp_match`.
- **Known:** A repeated group gives the piece of its last repetition:
  on `ip 10.0.0.1 x`, the group of the first pattern is `0.`. A group
  in a branch that takes no part in the match is `NULL`: on `cb`,
  `regexp_match` with `(a)|(b)` gives `{NULL,b}`. The core divides
  them by nodes of iteration and of alternation in its tree
  (`citerdissect` and `caltdissect` in `regexec.c`), which the
  contract's forecast names. The iteration tries ways to cut its piece
  into repetitions, so the change shows a division within the bound of
  work that `Regex::find_batch` documents, or brings the bound to the
  maintainer.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-back-references

Back references inside a pattern, as `(.)\1`.

- **What:** The crate takes a back reference, as `\1` or `\10`, a
  piece that must equal the piece an earlier group took, as `(.)\1+`,
  a run of one character, or `(['"])(.*?)\1`, a quoted piece.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: a run of a character collapsed by
  `regexp_replace(s, '(.)\1+', '\1', 'g')`, whose flag `g` Tessera
  computes in batches since `regexp-replace-forms`.
- **Known:** In general, patterns with back references are not
  regular: no automaton with a fixed number of states remembers the
  text a group took. The core matches a back reference apart from its
  automata (`cbrdissect` in `regexec.c`), trying the pieces of the
  group, and its work can grow faster than the bytes. So the bound of
  work that `Regex::find_batch` documents, a part of the crate's public
  API, would not hold for every such pattern. Some keep it: a group of
  a few fixed pieces, as `(['"])`, can be written as a `|` of one
  branch a piece, and `(.)\1+` is a run of one character that a scan
  finds in linear work. The maintainer chose on 2026-12-03 the general
  form with a budget of work for each string: past the budget the
  crate gives the string up, the core's function computes it, and a
  cancel can stop that, so a call of the crate keeps its bound.
  `regexp-replace-forms` made the giving up of a string first, for
  every match: past a string's own budget of work the crate gives
  `CallError::GaveUp` from `Matches::next_match` and
  `Replacement::replace_every`; `tess_text_regexp_find_from` sets such
  a row in its mask `given_up`, and the step of `kernels/regexp.c`
  gives it to the core's function, a row at a time after a turn of the
  loop "regexp core row", the word's other rows kept, and counts it.
  Every call of the crate already works within the budget of a call,
  `tessera.regexp_call_budget`, which a matcher of back references
  charges as any unit. `find_batch` says which strings it gave up too,
  by an answer that `Captures::matched` gives as `CallError::GaveUp`,
  and the entry points of the find, the filter and the match set a
  mask of rows given up, which the step gives to the core's function,
  since `regexp-constraints` gave up strings past ASCII; a matcher of
  back references gives a string up past its own budget there as well.
  The contract's forecast of
  pg-regex names a budget of a string's own for such a matcher, and
  that of regexp-functions the strings given up by the calls of the
  first match. The second example needs
  `regexp-shortest-quantifiers`.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-lookaround

The constraints that look ahead and behind: `(?=...)`, `(?!...)`,
`(?<=...)` and `(?<!...)`.

- **What:** The crate takes them, as `foo(?!bar)` or `(?<=\$)[0-9]+`.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: a number after a currency sign, a word not
  followed by another.
- **Known:** `regex-syntax` does not parse them, and `regex-automata`
  has no such constraint, so the crate needs a way of its own. The
  core compiles a constraint into an automaton of its own and runs it
  where the constraint stands (`getladfa` in `regexec.c`), but for a
  constraint of one character or one bracket expression, as
  `(?<=\$)`, which it turns into a look at the next or the previous
  character (`regcomp.c`). A constraint
  holds no group that captures and no back reference. The contract's
  forecast of pg-regex names the constraints that look beside a place:
  the parser, the automata, and the walkers, which give each walk the
  neighbours of its piece, the bytes before and after it, since
  `regexp-constraints`; a look ahead or behind reads more than one
  neighbour.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-brackets-and-escapes

Ranges beyond ASCII letters and digits, `\` inside a bracket
expression, and characters written by their codes.

- **What:** The crate takes a range of any two characters, as
  `[а-яё]`, `[À-ÿ]`, `[A-z]` and `[^ -~]`; a `\` inside a bracket
  expression, as `[\[\]]`, `[a\-z]` and `[^\x00-\x7F]`; and the
  escapes of a character by its code, as `\x41` and `\u00e9`.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: the characters beyond ASCII removed by
  `regexp_replace(s, '[^\x00-\x7F]', '', 'g')`, whose flag `g`
  Tessera computes in batches since `regexp-replace-forms`, and a word
  of Cyrillic letters found by `[а-яё]+`.
- **Known:** Without the flag `i`, a range holds every character whose
  code lies between its ends, under any collation (`range` in
  `regc_locale.c`), so ranges need no test of the collation. With `i`,
  `range` adds the lower and upper case of each character of a range,
  so a range beyond ASCII needs the cases of each of its characters:
  the table of cases that `regexp-case-insensitive` builds holds the
  pattern's characters and ASCII alone, at most 4 128 rows
  (`TESS_REGEX_CASES_MAX`), and the crate refuses a pattern with a
  character the rows lack. This change widens the table to the
  characters of its ranges, within a bound of rows, or leaves a range
  too long to fold to the core. The list written by hand keeps
  PostgreSQL's answer for `[ǅ-ǅ]`, which the crate refuses today. These
  forms change the parser, its recognizer and the corpus, whose
  alphabet then needs characters beyond ASCII; not the tree or the
  automata. The contract's forecast of pg-regex names a range beyond
  ASCII that asks the cases of each of its characters, not the forms.
  Since `regexp-class-escapes` a `\` inside a bracket expression is
  taken for the class escapes alone, as `[\w.-]` and `[^\s]`, lexed as
  the escape outside one; the other escapes inside one, as `[\]]`,
  `[\n]` and `[\x41]`, and the ranges beyond ASCII are left to this
  change, as are collating elements and equivalence classes if it
  takes them.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### regexp-more-functions

`regexp_count`, `regexp_instr`, `regexp_substr`,
`regexp_split_to_array`, `regexp_split_to_table` and `regexp_matches`
in batches.

- **What:** These functions in batches on `pg-regex`, with a pattern
  that is not a column: the count and the places of the matches, the
  match of a given number, and the pieces between the matches.
- **Why:** Asked by the maintainer on 2026-12-03 with
  `regexp-class-escapes`: a string split into words by
  `regexp_split_to_table(s, '\s+')`, whose `\s` the crate takes since
  `regexp-class-escapes`, and every number of a string by
  `regexp_matches(s, '[0-9]+', 'g')`.
- **Known:** Each reads the matches after the first, as the flag `g`
  does. `regexp-replace-forms` left the call of them in `pg-regex`:
  `Regex::matches` and `Matches::next_match`, from a start counted in
  characters, with the step past an empty match and the budgets of a
  string, and `Regex::find_batch_from` for the first match of a batch
  from a start; and in `tessera-capi` the `N`th match of each string of
  a word, `tess_text_regexp_find_from`, its answers kept in the
  compiled value's room. The crate's corpus holds PostgreSQL's matches
  from every start, asked of `regexp_instr`. `regexp_instr` takes seven
  arguments, and the compiler of expressions takes six (`MAX_ARGS` in
  `runtime/expr.c`), as do the rows of the core of `kernels/regexp.c`
  (`REGEXP_CORE_ARGS`): the change raises both, which the forecast of
  regexp-functions names. The core compiles the
  pattern without its groups for `regexp_count`, for `regexp_instr`
  and `regexp_substr` without a subexpression, and for the two splits,
  as `Regex::new_without_groups` reads it. The contract's forecast of
  pg-regex names such functions, and a call the crate lacks changes its
  API after the diagnosis of `pg-regex-boundary`, as for
  `pg-regex-test-call`. `regexp_matches` and
  `regexp_split_to_table` return sets of rows, which the core's
  ProjectSet makes above Tessera's nodes; no batch function of Tessera
  returns a set, so these two need a way of their own or stay with the
  core.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change.

### parquet-pattern-clauses

LIKE and regular expressions checked by the Parquet source through one
mechanism. Asked by the maintainer on 2026-12-02.

- **What:** The Parquet source checks a clause of a regular expression
  on a string column, `~`, `!~` or `regexp_like`, as it checks LIKE:
  over the values of a chunk's dictionary once, which also skips a
  group whose dictionary holds no value that passes, and in the clause
  pass, before the query's other columns are read. Both kinds of
  pattern go through one mechanism of the reader: a pattern compiled
  once a scan and checked over a dictionary or over a window of
  values, so that a third kind would add only its matcher.
- **Why:** A clause of a regular expression is checked today by
  `TessFilter` after the scan has decoded every column the query reads
  for every row. The source's way saves that work for the rows that
  fail: checking the clauses first cut ClickBench's Q23 by 64 per cent
  of its cycles (`parquet-clause-pass`), and a dictionary's value is
  checked once for all its rows.
- **Known:** The reader takes `Like` from `relkernels`, a crate meant
  for use outside Tessera, as `TessFilter` does; a mechanism shared with
  regular expressions would live in such a crate too. The
  reader depending on `pg-regex` crosses the rule "The automata in one
  library" of the contract of regexp-functions, which this entry would
  change, by a pull request of contracts and designs alone. The reader
  compiles a pattern once a scan and frees it with the scan, as its
  other objects, so that its rule "The reader's memory is the query's"
  holds. ClickBench and TPC-H filter by no regular expression, so the
  count needs a family of its own.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw, regexp-functions
- **Size:** an OpenSpec change, with a measurement plan.

### parquet-reader-boundary

The boundary between the Parquet node and its reader. Opened by the
change `text-keys-by-bytes`, whose bytes form crossed it beside the
forecast of `parquet-fdw`'s contract.

- **What:** Find whether the boundary between `parquet/node.c` and the
  reader's C entries has worn: the node now asks the reader for the
  places of a window's bytes and holds references to its arrays for a
  batch (`tess_parquet_bytes`, `tess_parquet_hold_free`), beside the
  values it made before. Simplify it where it has, before the next
  change of the node adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed; a second departure over the same
  boundary calls for a diagnosis.
- **Known:** The forecast said "not the reader"; the pointers into the
  reader's arrays can only be taken in the reader's crate. The forecast
  was updated with the departure. A second departure, of the change
  `parquet-string-views`, crossed the boundary between the clauses and
  the reader's arrays: the forecast said "not the clauses", but the
  clauses read the strings of the reader's arrays, so a new type of
  array reaches them. The forecast now names them.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw
- **Size:** small.

### parquet-copy-plan-boundary

The boundary between the module `tessera_parquet` and Tessera's nodes.
Opened by the change `parquet-copy-parallel`, whose plan of a copy
crossed it beside the forecast of `parquet-copy`'s contract.

- **What:** Find whether the module should keep turning Tessera's
  setting `tessera.batch_gather` off by name to get the core's `Gather`
  at the top of a copy's plan, or ask Tessera's planner for it through
  the public C API, before the next change of the plan adds to it.
- **Why:** The rules of contracts: a change that adds a dependency
  between parts opens an entry for simplifying that part, naming the
  boundary it crossed.
- **Known:** The module looks the setting up by name, sets it in a
  nested level of settings for its planning, and leaves it alone where
  Tessera's nodes do not define it; the forecast now names it. No other
  part of the module reads a setting of Tessera.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** small.

### parquet-copy-parallel-gain

What keeps a copy written in parallel from its share of the work. Left
by the change `parquet-copy-parallel`.

- **What:** Profile the backend and the workers of a copy of
  `bench_narrow` with four workers, and count apart the backend's last
  steps, the merger, the footer and the sync of the whole file; then
  weigh the costs that keep a table of under about a million rows of
  Tessera's scan out of a `Gather`, which the core with Tessera off
  plans in parallel from 280,000 rows of eight integers.
- **Why:** In `docs/benchmarks/2026-12-06-parquet-copy-parallel` the
  time falls to 0.30 of the backend's alone with four workers and the
  backend, not to a fifth, while the instructions grow by 0 to 3 per
  cent and the cycles by 4 to 13; with Tessera on, a table of 60 MB is
  copied by the backend alone, where the core's plan of a 17 MB table
  took 0.70 of the time.
- **Known:** The cycles of an instruction grow when several processes
  encode at once; the backend writes the footer and syncs the file
  alone; a participant's last group is smaller. None of these was
  counted apart.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** a measurement, then a change if it finds one.

### parquet-copy-ordered-parallel

`COPY` of a query with `ORDER BY` to a Parquet file written in parallel.
Left by the change `parquet-copy-parallel`, which writes such a query by
the backend alone.

- **What:** Workers that only encode: the backend reads the rows in
  their order and hands portions to workers, each group numbered; the
  merger places the groups by their numbers.
- **Why:** An ordered copy keeps the backend's one process for the
  conversion and the encoders, 44 to 57 per cent of a profile of
  integers.
- **Known:** The gain is bounded by the backend's scan and sort, which
  stay in one process: some two times at most on integers. The forecast
  of `parquet-copy`'s contract names the parts it would touch. No case
  asks for it yet.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** an OpenSpec change, with a measurement plan.

### copy-to-stdout-parquet

`COPY ... TO STDOUT (FORMAT parquet)` and psql's `\copy`. Left by the
change `parquet-copy`, which writes a file on the server only.

- **What:** Send the file's bytes through the protocol of `COPY`, as
  the core's binary format does, so that a client writes the file on
  its side.
- **Why:** A user without the right to write the server's files, or
  with the file wanted on the client, has no way now but a file on the
  server.
- **Known:** The module would speak the protocol itself, and bytes
  sent before an error cannot be taken back: a client gets half a file
  and an error, where the target on the server is replaced whole or
  not at all. pg_duckdb refuses `TO STDOUT` too.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** one pull request.

### parquet-codecs

Codecs of Parquet beyond Snappy, such as zstd, in the reader and the
writer together. Left by the change `parquet-copy`, whose writer
takes only the codecs the reader decodes.

- **What:** A codec read by the reader and written by `COPY`'s option
  `COMPRESSION`, so that every file Tessera writes reads back.
- **Why:** zstd is the codec many writers use by default, and its
  files are smaller than Snappy's; the reader refuses such a file now.
- **Known:** zstd needs a crate with a library in C, which the policy
  of external crates weighs; the reader's own decoder of Snappy is
  proved by Kani, a second decoder would want the same.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw, parquet-copy
- **Size:** one pull request a codec.

### parquet-copy-types

More types written by `COPY` to Parquet: `numeric` into decimals,
`uuid`, `time`, arrays. Left by the change `parquet-copy`, which writes
the types `datum-arrow` converts.

- **What:** Write plans of `datum-arrow` for these types, read back
  by the wrapper, and their marks in the footer.
- **Why:** A user casts such a column today, as the error says, and
  `numeric` is common in the tables people export.
- **Known:** `datum-arrow`'s forecast names `numeric` and `Decimal128`
  as a change of its own; the reader needs the same types to read the
  files back.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy, parquet-fdw
- **Size:** one pull request a type.

### parquet-copy-progress

The progress of a `COPY` to Parquet in `pg_stat_progress_copy`. Left by
the change `parquet-copy`.

- **What:** Report the rows and bytes written as the core's `COPY TO`
  reports them.
- **Why:** A long `COPY` shows nothing in the view now, where the
  core's does.
- **Known:** Its test needs a second session that reads the view while
  a copy is held at a point.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** small.

### parquet-copy-batches

Tessera's batches straight from a batch node into the writer of
`COPY` to Parquet. Left by the change `parquet-copy`.

- **What:** Where the top node of a `COPY`'s query is Tessera's, give
  its batches to the writer by column, past the core's receiver of
  rows.
- **Why:** The receiver's copies of the rows into portions took 13 to
  17 per cent of a profile in `docs/benchmarks/2026-12-05-parquet-copy`.
- **Known:** The core gives `COPY` rows, and a query's top node is
  often the core's; a table read through Tessera's scan is the case
  that gains.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** one pull request.

### parquet-uncut-bounds-option

An option of the `parquet` crate that drops the bounds of a chunk
whose greatest value cannot be cut to 64 bytes and keeps its count of
`NULL`s, as DuckDB writes. Left by the change `parquet-copy`.

- **What:** Propose the option to the `parquet` crate, and set it in
  the writer of `COPY`.
- **Why:** The crate keeps such a value whole, a string or `bytea` of
  bytes all `0xFF` among them, one a group and a column, so the footer
  grows by their size; past 4 GiB the writer refuses the file.
- **Known:** Dropping the statistics of strings would drop their
  counts of `NULL`s, which the wrapper reads.
- **Depends on:** the `parquet` crate.
- **Capabilities:** parquet-copy
- **Size:** small here, beside the crate's review.

### parquet-copy-past-the-line

The two cases of `COPY` to Parquet that stay past a line after the
change `parquet-copy`: the URLs with Snappy past the core's CSV, and
the wide table past pg_duckdb.

- **What:** Profile `wide` beside pg_duckdb's `COPY` by the same
  method, and weigh whether Snappy's cost on strings can fall.
- **Why:** In `docs/benchmarks/2026-12-05-parquet-copy` `urls` with
  Snappy takes 1.13 to 1.15 of CSV's cycles, Snappy 58 per cent of its
  profile, some five cycles a byte; `wide`, 60 columns of distinct
  integers, 1.07 to 1.10 of pg_duckdb's, with fewer instructions in
  both.
- **Known:** CSV compresses nothing, and uncompressed the URLs take
  0.47 to 0.48 of its cycles. Of `wide`'s profile the scan takes 35
  per cent and the encoders 30.
- **Depends on:** nothing.
- **Capabilities:** parquet-copy
- **Size:** a measurement, then small.

### pg-regex-boundary

The boundary between the crate `pg-regex` and Tessera. Opened by the
change `regexp-replace-batch`, which added to the crate beside the
forecast of its contract.

- **What:** Find whether the boundary between `pg-regex` and its
  callers in Tessera has worn: the crate now says the memory a compiled
  pattern and a replacement hold (`Regex::memory_usage`,
  `Replacement::memory_usage`), and its engine keeps what its building
  charged, for the cache of regexp-functions; it compiles a pattern a
  second way, without its groups (`Regex::new_without_groups`), for the
  filters of regexp-functions; each call over strings works within a
  budget of steps, for the setting of regexp-functions that keeps a
  cancel within seconds; and it compiles a pattern without regard to
  case by the lower and upper case of characters its caller gives
  (`Regex::with_options`, `Options`, `Cases`), for `~*` and the flag
  `i` of regexp-functions under the call's collation. Simplify it where
  it has, before the next change of the batch functions adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed; a second departure over the same
  boundary calls for a diagnosis.
- **Known:** The forecast said "not this crate"; only the crate can
  tell the memory its compiled values hold, which a cache bounded by
  memory needs. The forecast now names what a caller that keeps
  compiled values needs. A second departure over the same boundary
  came with the change `regexp-match-batch`: a second way to compile,
  `Regex::new_without_groups`, for a filter, which touches the parser,
  its forms and the corpus, where the forecast named new calls over the
  same compiled pattern. Its task of the crate made this entry's
  diagnosis first: the boundary has not worn. Each public item of the
  crate, called by `tessera-capi`, the tool `pg-regex-check` and the
  crate's tests, serves a database in Rust that wants PostgreSQL's
  answers, and none names a concept of Tessera: a word of 64 rows, a
  mask, a memory context, the cache or a use of a pattern, which stay
  in `tessera-capi` and the kernels. `memory_usage` serves any cache
  bounded by memory, as PostgreSQL keeps one of its own. What the
  engine keeps of its building is one private number, the bytes the
  building charged to the pattern's budget of memory: only
  `memory_usage` reads it, in its sum, and it names nothing of
  Tessera, as the cache's bound and entries are added in
  `tessera-capi`. `new_without_groups` gives an ordinary `Regex`
  compiled as PostgreSQL compiles a pattern with `REG_NOSUB`: for `~`
  and `regexp_like`, for `regexp_count`, for `regexp_instr` and
  `regexp_substr` without a subexpression, and for
  `regexp_split_to_table` and `regexp_split_to_array`. The two
  departures came from two items of the forecast that put a need in
  the wrong place: the C API's "nothing of this crate", and the other
  functions' "new calls over the same compiled pattern", where
  PostgreSQL decides the reading without groups when it compiles. The
  forecast now names that reading in the parser, its forms, the
  recognizer and the corpus, and the other functions' new calls in the
  search of the match. A third departure came with the change
  `regexp-replace-forms`: a budget of steps that every call over
  strings takes and lessens, checked before each unit of its work, the
  error `CallError::BudgetSpent`, the count of the strings
  `find_batch` answered and `Replacement::length` measured, `write`
  given the length found, and the walks and the division carrying the
  check; and, in its later tasks, the matches one after another, a
  budget of a string's own with `CallError::GaveUp`, the replacement of
  every match, and `Regex::find_batch_from`, the search of `find_batch`
  from the byte of a start for the first match of a batch, which the
  family's count showed needed where a start of 9 went through the
  search of every match at the core's cycles. Its task of the crate
  made the diagnosis again first: the boundary has not worn. No new
  item names a caller's use: the budgets, the counts and their errors
  are the crate's own bound of work, which any engine inside a database
  needs to stay cancellable, as PostgreSQL's own engine checks for
  interrupts inside a search (`miss` in `rege_dfa.c`, `cdissect` in
  `regexec.c`); the
  start counted in characters, the next place and `N` are PostgreSQL's
  rules. No call is shaped by the word of 64 rows: a count answered is
  a prefix of a slice of any length, and the matches take one string.
  The setting of the budget and its thousands, the masks of the rows
  not finished and given up, the turn of the step's loop and the pairs
  of a find and its write stay in `tessera-capi` and the kernels. The
  forecast missed as no item named a bound of a call's work, which the
  crate promised only in its tests; it now names a budget of a call and
  of a string in the search of the match, the interfaces of the walks
  and of the division, the replacement and the errors of a call. The
  same change, by the maintainer's decision of 2026-12-04 that the
  units of the budget may change while the crate is not published,
  moved where the budget is checked, once where it covers the work of
  the units, with no change of the public API or of the steps charged.
  At the close the forecast's item of flags no longer names `g`, which
  the search from a place serves; its item of a bound names the units
  of a new kind of call and a string's own budget where its work grows
  faster than its bytes, past which `find_batch` would give strings up,
  as back references need; and its item of other functions reads the
  matches after the first by the search from a place. A fourth
  departure, or a budget given in a caller's units, a mask or a
  fixed batch in the crate, or a call into a caller's loop of
  interrupts, calls for the diagnosis again. `pg-regex-test-call`, a
  call that answers only whether a string holds a match, which the
  forecast of other functions names in the search of the match, comes
  after it as the next change of the API that Tessera's needs bring.
  A fourth departure came with the change `regexp-case-insensitive`: a
  pattern compiled without regard to case by the lower and upper case
  of characters its caller gives, `Cases`, rows of a character and its
  two cases checked ascending when they are made; `Options`, which reads
  a pattern with its groups or without them and with regard to case or
  without it; and `Regex::with_options`. The parser folds the pattern by
  the rows as PostgreSQL's `allcases` and `range` fold it by the
  collation's mapping of one character. The forecast's item of flags
  named the parser and the automata, not an input of a collation's
  rules that a caller gives. Its task of the crate made the diagnosis
  again first: the boundary has not worn. Each new item serves any
  caller that wants PostgreSQL's answers for `~*` or the flag `i`, as a
  database in Rust that keeps collations of its own: the crate links no
  library of collations, so the cases of the call's collation can come
  only from its caller. Their rules are PostgreSQL's: a row is the
  mapping of one character, `tolower` and `toupper`, that the core's
  compiler reads under `REG_ICASE`, and the two options are the
  readings of the core's flags of compiling, `REG_NOSUB` and
  `REG_ICASE`. None names a caller's use: no word of 64 rows, mask,
  cache, use of a pattern, bound of the rows or shape of the C API; the
  description of a collation of the entry points, its size and its most
  rows, stays in `tessera-capi`, and the choice of the rows, the
  pattern's characters and ASCII, in the kernels. The rows are a type,
  not a function of the caller, so no code of the caller runs while
  compiling, and are borrowed while compiling alone: a compiled pattern
  keeps nothing of them. The forecast missed as its item of flags named
  what a flag changes in the reading, not what the reading needs from
  its caller; it now names the facts of a collation a caller gives, the
  cases of characters and, for the classes, their characters, in the
  parser and the public API, and the automata only where a flag changes
  what a form matches. The rest of the change stayed within the
  corrected forecast: the parser folds, the public API carries the
  rows, the corpus and `pg-regex-check` gained the worlds of case, the
  derived cases and the command `cases`, and the tree, the building of
  the automata, the division and the search did not change. At the close
  the item of flags names the flags left, as `n` and `x`, and more
  facts of a collation in `Options` beside `Cases`, as the characters
  of each class, and a range beyond ASCII, which asks the cases of each
  of its characters. A fifth departure, or a function of a caller
  called while compiling, a fact of a collation kept in a compiled
  value, or a bound of a caller's in the crate's types, calls for the
  diagnosis again. The change `regexp-class-escapes` brought the
  classes of a collation a caller gives: `Class`, the nine classes
  whose characters PostgreSQL takes from the collation; `Classes`, the
  ranges of characters of each class given, checked ascending and apart
  when they are made; and `Options::classes`. The parser reads `\d`,
  `\s`, `\w`, their complements and `[:name:]` by them, and builds
  `ascii`, `blank`, `cntrl`, `xdigit` and `word` itself. So the
  constructors of before change too: `Regex::new` and
  `Regex::new_without_groups`, which give no class, take PostgreSQL's
  four fixed classes, `[[:ascii:]]`, `[[:blank:]]`, `[[:cntrl:]]` and
  `[[:xdigit:]]`, which hold the same characters under every
  collation, and still refuse `[[:word:]]`, which reads `alnum`: new
  forms of every reading, which any caller can use. Its task of the
  crate made the diagnosis first: the boundary has not worn. The
  change touches what the forecast's item of flags names, the parser
  and `Options`, which carries the characters of each class; but a
  compiled value keeps the ranges of the classes its pattern names,
  where the item's words said it would keep nothing of them. Each new
  item serves any caller that wants PostgreSQL's
  answers for a class under a collation, as a database in Rust with
  collations of its own: the crate links no library of collations, so
  the characters of a class can come only from its caller, as its
  cases do. Their rules are PostgreSQL's: the nine are the classes its
  `cclasscvec` builds by the collation's test of one character,
  `word` is `alnum` and `_`, `upper` and `lower` read as `alpha` under
  `REG_ICASE`, the other four classes are fixed, a class is not folded,
  and a complemented class inside a bracket expression adds the
  characters outside it. None names a caller's use: no word of 64
  rows, cache, use of a pattern, most ranges of a class or shape of the
  C API, which stay in `tessera-capi` and the kernels. None of the
  three signs shows. No function of a caller is called while
  compiling: `Classes` holds slices of ranges. No bound of a caller's
  is in the crate's types: `Classes` takes a class of any number of
  ranges, and the limit of 16 384 ranges in a pattern is the crate's
  own, from the memory `Regex::memory_usage` documents. And a compiled
  pattern keeps nothing of `Classes`, as `Regex` borrows nothing: in
  its bracket expressions it keeps only the ranges of the classes its
  pattern names, joined with its other members, the meaning of the
  pattern under the collation, as a pattern folded by `Cases` keeps
  `[aA]` for `a`; a class it does not name, and which class a range
  came from, are not kept. Read as a fact of a collation kept, those
  ranges would be the third sign, a stop for the maintainer before the
  code. So the forecast is corrected, as the rules of contracts ask of
  a forecast a change shows wrong, on the evidence above: the item's
  words now say that a compiled value keeps the ranges of the classes
  its pattern names as its meaning, and nothing of them as facts of a
  collation. The maintainer read the third sign as the pattern's
  meaning, not as a fact of a collation kept, so that the boundary has
  not worn by it, and confirmed the correction, on 2026-12-06. The same
  change departs from the forecast later, in how the crate builds its
  backward automata: the fifth departure, which calls for the diagnosis,
  as said above; its task of the measure made it first. The boundary has
  not worn. The nondeterministic automaton of each walk backward is
  built first without `shrink`, and built again with it where it stays
  within a bound of 192 KiB, so that a class of Unicode's size read
  backward fits its share of building, where a larger one is built as
  before, as shrinking it costs more than the refusal it mostly ends in;
  and a pattern that names a class is refused as past a limit, at 0,
  before any automaton is built, where its measure, its size with each
  class weighed by the automaton it makes, passes the limit `Regex::new`
  documents, which the gate of the change set on PostgreSQL's classes.
  The parser keeps the measure, as it keeps the size. The item of flags
  names the building of the automata only where a flag changes what a
  form matches, so the building is a departure; the measure, in the
  parser, is not. No public item is added or changed: the refusal is a
  `RefusalKind::Limit` at 0, as those of size and of memory are, and the
  limit joins those `Regex::new` lists. Neither names a caller's use:
  the bound and the limit are the crate's own, set by its own bound of
  time, about a tenth of a second for a compiling or a refusal, which
  `Regex::new` documents, over the classes PostgreSQL gives, which any
  caller that wants PostgreSQL's answers gives too; they name no word of
  64 rows, cache, use of a pattern or shape of the C API. Their bounds
  of memory hold for any caller's ranges; the time was set on
  PostgreSQL's three sets of classes alone, and a caller's class of
  characters of four bytes scattered apart makes up to some four states
  a sequence of UTF-8, against some 1.7 for `\w`, so it may compile
  slower within the same bounds, as `Regex::new` says. The measure
  weighs the characters a pattern's classes hold, whatever gave them,
  and applies to every pattern that names a class, the four fixed ones
  among them. None of the three signs shows: no function of a caller is
  called while compiling; no bound of a caller's is in the crate's
  types, as the bound and the limit are private constants and `Classes`
  still takes a class of any number of ranges; and a compiled pattern
  keeps what it kept, its parsed pattern and automata of the same
  language, smaller where shrunk, and nothing of `Classes`. The forecast
  missed as its item of facts of a collation took the forms those facts
  make to leave the automata as they are, as the folded `[aA]` of the
  cases did. The classes make the same form, a bracket expression, but
  of hundreds of ranges of Unicode, and the crate's bounds of building,
  which keep a compiling within its tenth of a second, bite on that
  size, not on the form. So the change in the building answers the size
  of what a caller gives, inside the crate and within its own bounds,
  and crosses nothing between the crate and its callers. At the close
  the item of facts of a collation names the building of the automata
  backward and the measure of a pattern, where the classes a caller
  gives make its bracket expressions large. A sixth departure, or a
  bound or a limit of the building set by a caller's use rather than by
  the crate's tenth of a second, calls for the diagnosis again. The
  sixth came with the change `regexp-constraints`: the anchors anywhere
  and the bounds of a word. The forecast named no constraint, and its
  item of flags named the automata only where a flag changes what a
  form matches; the change reads forms with no flag that look beside
  their place, so it touched parts no item named: the parser's nodes of
  a constraint, the assertions in the building of the automata, the
  walkers' start states and last step, the settled states, the walk
  back's marks for `\Y`, the model and the corpus. It changed the
  crate's API: `Captures::matched` gives `Result<bool, CallError>`;
  `CallError::GaveUp` gains its second reason, a byte past ASCII that a
  bound of a word cannot read, in its documentation and `Display`, with
  no new variant; and `Classes::with_ascii` gives a class over ASCII
  alone. The budget gains a unit of the crate's own, the check of a
  string's bytes, a step a byte. Its first task of the crate made the
  diagnosis first, for the whole change, these changes of the API among
  it: the boundary has not worn. No change names a caller's use: the
  forms and refusals are PostgreSQL's; a string given up is a state of
  its answer, not a mask, given by the error callers already handle
  from `find`, `next_match` and `replace_every`; `find_batch` keeps its
  slices of any length; the masks of rows given up and the answers kept
  packed stay in `tessera-capi`; the cache's key does not change, and
  no call is added for one use. None of the signs shows. No caller's
  function runs while compiling: `Classes::with_ascii` takes slices of
  ranges, as `Classes::with` does. No fact of a collation is kept past
  the pattern's meaning: the automata of a bound read ASCII's bytes of
  a word under every collation, and of `alnum` a compiled pattern keeps
  one bit, whether its bounds read words it cannot see past ASCII, its
  rule of strings given up, not the ranges, their class or the
  collation; that bit is the one place to watch. No caller's bound is in
  the crate's types: U+007F of `with_ascii` is ASCII's. No bound of
  building is set by a caller's use: the bounds of memory and the tenth
  of a second of `Regex::new` do not change. The changes of the API fall
  under two items: "A bound of the work of a new kind of call, or of a
  string's", which names `find_batch` saying which strings it gave up
  and the errors of a call, though for a byte the bounds cannot read,
  not a budget; and "Flags such as `n` or `x`, and more facts of a
  collation", whose `Options` carries the facts of the call's
  collation. The forecast missed as it named the automata where a flag
  changes a form, never a form that reads beside its place, which needs
  the neighbours in every walk. At the close it gains an item of the
  constraints that look beside a place: the parser, the automata, and
  the walkers, which give each walk the neighbours of its piece; not
  the tree's rules of division and of preference or the public API. A
  seventh departure, or a fact of a collation kept past that one bit,
  calls for the diagnosis again.
- **Depends on:** nothing.
- **Capabilities:** pg-regex
- **Size:** small.

### regexp-functions-boundary

The boundary between the batch functions of regular expressions and
the compiler of expressions. Opened by the change `regexp-match-batch`,
which crossed it beside the forecast of the contract of
regexp-functions.

- **What:** Find whether the boundary between regexp-functions and the
  compiler of expressions has worn: the C API of batch functions gained
  the flag `TESS_FUNCTION_SUBSCRIPT`, and `runtime/expr.c` takes a
  subscript by a constant of a flagged function's call as a call with
  one more argument, so that `(regexp_match(s, p))[n]` makes no array.
  Simplify it where it has, before the next change of the batch
  functions or of the expressions adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed; a second departure over the same
  boundary calls for a diagnosis.
- **Known:** The forecast of regexp-functions named `tessera/function.h`
  and the expressions' steps only for a handle kept in a batch
  function's call. The flag keeps the compiler free of regular
  expressions: it reads a flag of the description, as it reads the
  others, and any function whose result is an array can take it. The
  forecast now names a subscript or another form of a call's result: the
  flag in `tessera/function.h`, the lookup of a call in
  `runtime/expr.c`, and the steps; not the cache or the entry points.
  The rest of the forecast held for the change: the crate's API and
  corpus, the steps, the entry points and the cache's key by the use of
  a pattern, not the bound of its memory. A second departure over this
  boundary came with the change `regexp-replace-forms`: the compiler
  takes calls of up to six arguments, `MAX_ARGS` in `runtime/expr.c`,
  where it took three, for the forms of `regexp_replace` with flags, a
  start and a count. Its task of the compiler made this entry's
  diagnosis first: the boundary has not worn. The compiler finds an
  implementation by the OID of a call's function and reads its kind, an
  equivalent's casts and the flags of the C API; it knows a few built-in
  functions by their OIDs, as `abs`, the comparisons of `IN` and the
  scale of a numeric result, none of them of regular expressions, and
  neither departure added such knowledge. The count of arguments is one
  number, which bounds the length of a call's list in the plan; no flag
  or function changes it, and the C API, a call's `nargs` and a pointer
  to its arguments, does not bound it. It followed the registered
  functions before, from two to three for `substring(t, a, b)`. Both
  departures widened a part that every batch function shares, a form of
  a call's result and then the count of its arguments, and the
  dependency still runs one way, from the steps to `tessera/function.h`.
  The limit of three also kept the rule that a flagged function takes at
  most two arguments of its own; the rule is now the description's
  promise alone, which `regexp_match` keeps and its step checks. As the
  maintainer chose on 2026-12-03, this entry records two more departures
  of the change, which its later tasks made: the rows of the core, whose
  call frame takes six arguments (`REGEXP_CORE_ARGS`) and which compute
  the strings the crate gives up, past their own budget or as strings a
  whole budget of a call does not finish alone, where the forecast said
  the flags do not touch them; and a bound of a call's work by the
  setting `tessera.regexp_call_budget` in `nodes/module.c`, which the
  step finds once a backend by `find_option` of the core's
  `utils/guc_tables.h` and reads once a call, with the turns of four
  loops of interrupts in the step, before each call of the crate, each
  row's result, each row of the core and each value unpacked, which no
  item named. The forecast missed as its item of the flags and the
  other functions took each new form for a new step over the same call.
  It named, through the change, the count of arguments the compiler
  takes for a function of more, such as `regexp_instr` of seven, the
  rows of the core, and the bound of a call's work by a setting; at the
  close it names, for the other functions, the steps that read the
  flags as the forms of `regexp_replace` read them and each call within
  the budget, not the setting or the turns, which every call now
  shares; and, as a new item, the strings given up by the calls of the
  first match, as back references would give them up. A third departure
  over this boundary, or a name of a function of regular expressions in
  the compiler, calls for the diagnosis again. The change
  `regexp-case-insensitive` widened the promise of the flag to five
  arguments of a function's own, one fewer than the calls the compiler
  takes, for `regexp_match(text, text, text)`, and its task of the forms
  with flags made this entry's diagnosis first: the boundary has not
  worn. The compiler reads no count of a flagged function's own
  arguments: `call_of` adds the subscript after the call's arguments,
  and `analyze_args` bounds the list by `MAX_ARGS`, six, the same for
  every function, so a call of three arguments of its own and the
  subscript needs no change of `runtime/expr.c`. Neither the compiler
  nor any other file of the runtime names a function of regular
  expressions; the step of a function tells the subscript by its count
  of arguments, and the dependency still runs from the steps to
  `tessera/function.h`. The change touched the comment of the flag in
  `tessera/function.h`, a promise of the C API that the forecast's item
  of a subscript names, and the steps, by its item of the flags. The
  diagnosis found one fact no document named: the filter of the
  compiler took a predicate of exactly two arguments, so
  `regexp_like(text, text, text)` registered as a predicate stayed a
  row at a time. As the maintainer chose on 2026-12-05, the same task
  widened the filter in `runtime/expr.c` to a predicate of one value
  and scalars after it, up to the six arguments of any call, its rules
  for two arguments kept and no function of regular expressions named:
  a departure from the change's design, which had said `runtime/expr.c`
  does not change, but within the forecast's words, "the count of
  arguments the compiler of expressions takes, for a function of more".
  The way refused: `regexp_like` with flags left to the core. The rest
  of the change touched what the forecast's item of the flags named:
  the steps, which read the flags in one function, `read_flags`, and
  build the table of cases of an entry without regard to case in one
  place, `regex_cases`, the only code of the part that reaches a
  collation's rules of characters, by `pg_towlower` and `pg_towupper`
  on PostgreSQL 19 and later and by a copy of the core's strategies on
  18; the entry points, by a word of flags and `TessRegexCollation`;
  the cache's key, by a field of the case beside the use, where the
  forecast had said a use for each set of flags; and the rows of the
  core, whose scratch context a predicate resets after a word's rows,
  not after each row, once the count found the guard of flags `ix` 7
  per cent past its base's cycles. No part gained a dependency, and no
  module links a library of collations. At the close the forecast's
  item of the flags names the flags left, as `n` and `x`, by a bit of
  the word and a field of the key; and two new items name more facts of
  a collation, as the characters of the classes, in the one builder,
  `TessRegexCollation` and the crate's `Options`, and a supported
  release dropped, which takes the copy of 18's strategies with it.
  The change `greengage-port` departed from the forecast over another
  boundary, between the step's builders of a collation's facts and the
  core's release: on Greengage 7, PostgreSQL 12, `kernels/regexp.c`
  reads the classes and the cases of a collation through what that
  core has, under `TESS_PG_MAJOR` (7f926ca2), where the forecast named
  a supported release dropped, not an older core added. Nothing crossed
  into the compiler, so the diagnosis above is not due. The forecast now
  names a core older than 18: the builders and the generated list of
  the core's functions under `include/compat`; not the crate, the
  cache, the entry points or the compiler.
- **Depends on:** nothing.
- **Capabilities:** regexp-functions
- **Size:** small.

### string-bytes-boundary

The rule of a key's bytes and the core's locale. Opened by the change
`greengage-port`, which crossed it beside the forecast of the contract
of string-bytes.

- **What:** Find whether the rule that tells a key compared by its
  bytes, `nodes/key_kind.h`, should read whether a collation is
  deterministic through one call of `include/tessera/compat.h`, and
  simplify it if so, before the next change of the rule adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** Before 18 the core's locale of the default collation is
  NULL, so the rule asks the catalog, `get_collation_isdeterministic`,
  in place of the locale (87dfe217). The forecast now names a core
  older than 18: the rule of a key's bytes; not the producers, the
  form or its consumers.
- **Depends on:** nothing.
- **Capabilities:** string-bytes
- **Size:** small.

### source-scan-boundary

The walk of the registry of sources across cores. Opened by the change
`greengage-port`, which crossed it beside the forecast of the contract
of source-scan.

- **What:** Find whether the registry of sources, `bridge/source.c`,
  should walk its list through `include/tessera/compat.h` rather than
  by a loop of its own, and simplify it if so, before the next change
  of the registry adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** The walk finds the source after a given one without
  `lnext`, whose arguments differ in PostgreSQL 12 (5d575beb). The
  forecast of tables of another access method expected a source; the
  port read Greengage's append-optimized tables through `TessPack`
  instead and touched no other file of the part. The forecast now
  names both.
- **Depends on:** nothing.
- **Capabilities:** source-scan
- **Size:** small.

### heap-scan-bitmap-boundary

The bitmap mode's walk of pages across cores. Opened by the change
`greengage-index-paths`, which crossed it beside the forecast of the
contract of greengage.

- **What:** Find whether `TessHeapScan`'s walk of a bitmap's pages
  should go through `include/tessera/compat.h`, one walk for every
  core, rather than the two paths of `nodes/heapscan.c` side by side,
  and simplify it if so, before the next change of the bitmap mode
  adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** The forecast "Index paths" expected the port of the
  index modes to PostgreSQL 12 through `compat.h`. The index and
  index-only modes kept to it, `compat.h` gaining only
  `ScanDirectionCombine`. The bitmap mode could not: PostgreSQL 18
  walks a bitmap inside the table's access method, which returns the
  first row of each page it reads; before 18 the node iterates the
  bitmap itself and hands the table one page at a time
  (`HEAP_BITMAP_IN_AM` in `nodes/heapscan.c`). The two walks share
  the batch and its pins, not the loop over pages.
- **Depends on:** nothing.
- **Capabilities:** greengage, scan-heap
- **Size:** small.

### pg-regex-test-call

A call of `pg-regex` that answers only whether a string holds a match.
A finding of the count of the change `regexp-match-batch`.

- **What:** A call over a batch, such as `Regex::is_match_batch`, that
  answers for each string whether it holds a match and stops at the
  first proof of one: the first start found walking back from the
  string's end, or the first end walking forward from a start. The
  filters of regexp-functions, `~`, `!~` and `regexp_like`, would call
  it in place of `Regex::find_batch`, whose answer they read only for
  whether each string matched.
- **Why:** On a string that matches, the find goes on past what a test
  needs: to the leftmost start, where the literals a match begins with
  give none; and to the longest end of the match. A filter's pattern is
  compiled without its groups, so there is no division to save. On a
  string without a match it saves nothing. The count bounded that saving
  from above over the family `regexp`'s filters: the find's cycles over
  the strings that match, spread over all the strings, against the end's
  cycles a row of each case
  (`docs/benchmarks/2026-12-02-regexp-match-batch`):
  - `regexp_filter_host`, 4 000 of 200 000 strings matching: 2.2 of
    102.6 cycles a row, 2 per cent;
  - `regexp_filter_capture`, the same with `(www\.)?`: 2.3 of 101.5,
    2 per cent;
  - `regexp_filter_path`, 19 873 matching: 11.7 of 119.2, 10 per cent;
  - `regexp_like_q29`, every string matching: 97.8 of 159.6, 61 per
    cent;
  - `regexp_filter_not_digits`, 159 610 matching: 142.3 of 205.8, 69
    per cent.

  Three pass the line of 5 per cent of a filter case's cycles that the
  maintainer set on 2026-12-02, so the call is an entry with these
  numbers.
- **Known:** The bound is from above: it counts all of the find's work
  on a string that matches, the walk a test needs too, and it counts it
  in batches of matching strings alone. Only the call's own count shows
  the saving, which may be far below the bound. The call changes the
  crate's public API: a requirement of its spec, its documentation, the
  snapshot of its API, and tests against its model and its corpus,
  whose world of tests already holds PostgreSQL's answers of a test.
  The contract's forecast of other functions names a call for whether a
  match exists, in the search of the match; as the sixth change of the
  API that Tessera's needs bring, after the classes of
  `regexp-class-escapes`, it waits for the diagnosis of
  `pg-regex-boundary` again. `pg-regex-check count` already splits a
  count by the match, so the call's count needs only a mode of its own.
- **Depends on:** nothing.
- **Capabilities:** pg-regex, regexp-functions
- **Size:** an OpenSpec change, with a measurement plan.

### parquet-scan-readers

The boundary between the Parquet node's pass over its clauses and the
scan's making of readers. Opened by the change `parquet-clause-pass`,
which changed it beside the forecast of `parquet-fdw`'s contract.

- **What:** Find whether the boundary between `parquet/node.c` and the
  scan's readers in `parquet/scan.c` has worn: the scan made the node's
  readers for the group's selection or for every row, and now makes the
  pass's reader of a column for any selection the node gives, in a
  context the node gives (`parquet_scan_pass_reader`). Simplify it
  where it has, before the next change of the pass adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** The forecast named the reader's windows and the node's
  pass over the clauses, "not ... the wrapper", and `parquet/scan.c`
  serves the wrapper's rows too. The new entry takes the place of the
  reader of every row, so the pass keeps one entry into the scan. The
  forecast now names the scan's making of a reader for a selection.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw
- **Size:** small.

### datum-arrow-input

The input of a column of `datum-arrow`, `Values`. Opened by the change
`parquet-string-views`, whose views of strings changed it beside the
forecast of `datum-arrow`'s contract.

- **What:** Find whether the input of a column has worn: each layout of
  Arrow's strings is a variant of its own, offsets of two widths, fixed
  sizes and now views with their buffers, which the caller lends as a
  slice of slices it must keep for the call. Simplify it where it has,
  before the next layout or type adds to it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** The forecast named "the sets of types and the plans'
  rules; not the representations" for views of strings; it now names
  the input of a column for a new layout.
- **Depends on:** none.
- **Capabilities:** datum-arrow
- **Size:** small.

### parquet-pages-cost

What the reader's own pages cost ClickBench's Q8. From the count of the
reviews' fixes of `parquet-snappy`, 2026-11-25.

- **What:** Find, by profiles of Q8 at `main` and at the end of
  `parquet-snappy` and a count of user and kernel instructions apart,
  why the reader's pages cost Q8 2 per cent of its instructions in
  every variant counted; take the cost of keeping a page's header, 0.8
  per cent, down with it.
- **Why:** Q8 runs 3 per cent more instructions than at `main`, its
  cycles about as many, past the change's threshold of 2 in one clean
  pair of four. The code before the reviews' fixes ran it at `main`'s.
- **Known:** The trailing skip that makes the crate read by selectors
  costs Q8 0.4 per cent and Q25 5, with no more cycles; pg_pmu counts
  the kernel on macOS.
- **Depends on:** none.
- **Capabilities:** parquet-fdw
- **Size:** a profile and a few lines.

### parquet-wrapper-rows

The rows the Parquet wrapper gives the core, where Tessera's nodes do
not read the table. From the count of stage 1 of
`parquet-reader-boundary`, 2026-12-10.

- **What:** The wrapper's row, `parquet_scan_next` in
  `parquet/scan.c`, sets every attribute of the slot to `NULL` before
  it writes the columns read: the 105 attributes of `hits` a row, where
  Q3 reads two. Set the attributes not read once a scan, and write a
  row's columns read alone. With it, find why Q3 with Tessera off takes
  4 per cent more cycles since `parquet-reader-boundary`, at the same
  instructions.
- **Why:** The loop takes some 945 instructions a row, 60 per cent of
  Q3's instructions with Tessera off, at `main` as on the branch.
- **Known:** Stage 1 of `parquet-reader-boundary` makes a window's
  values in the reader's array and the wrapper copies them out. After
  its way A8, Q3 with Tessera off runs the base's instructions, 151.6
  G, in 29.4 to 29.5 G cycles against the base's 28.1 to 28.3, in
  three pairs of four, on Apple M5 Pro; Q21 with Tessera off stays
  within 2 per cent. The loop's head lies across a line of 64 bytes on
  both sides. The maintainer took the excess on 2026-12-10, its cause
  not found.
- **Depends on:** none.
- **Capabilities:** parquet-fdw
- **Size:** a few lines, and a count.

### snappy-on-x86

The reader's decoder of Snappy counted on Linux x86-64, the target, and
the shuffle of SSSE3 chosen while running. From the close of
`parquet-snappy`, 2026-11-25.

- **What:** Count the decoder against `snap`'s on x86-64 by `cargo
  clickbench decoders`, and every query of ClickBench against the
  commit before `parquet-snappy`; on a build of x86-64 that does not
  target SSSE3, as Linux's default build does not, choose the shuffle of
  a short pattern while running, as the kernels' module of AVX2
  chooses, and count it.
- **Why:** The decoder was counted on the M5 Pro alone: at 0.45 to 0.59
  of `snap`'s cycles on the pages of strings, with about DuckDB's
  branch misses. The cost of a misprediction differs on x86-64, and a
  build without SSSE3 copies a short pattern by plain code. The count
  of the queries covered eight of them, at the maintainer's word.
- **Known:** The machine code of the fast loop on
  `x86_64-unknown-linux-gnu` has no branch on an element's kind.
- **Depends on:** `bench-in-four-cells` for counts on Linux.
- **Capabilities:** parquet-fdw
- **Size:** a count and a few dozen lines.

### parquet-page-index

Pages of a Parquet file skipped by its page index.

- **What:** Where a file carries a page index, read it: the column
  index, a lower and an upper bound of each page's values, which need
  not be values of the page, and, where the writer gave them, its count
  of `NULL` rows; and the offset index, each page's place and first row.
  The source then skips, inside a group of rows it reads, the pages that
  the clauses it checks rule out, as it skips groups by the footer's
  statistics today, and reads a window's pages straight from their
  places. `EXPLAIN (ANALYZE)` counts the pages skipped.
- **Why:** The maintainer placed it in the near order on 2026-11-28:
  the files of other writers carry the index, and a group of rows is
  coarse. On a file sorted or clustered by a column, a clause on it
  rules out most pages of the groups whose range it overlaps.
- **Known:** The `parquet` crate reads both indexes; the reader's own
  windows and selections must take them. ClickBench's `hits.parquet`
  has no page index: the measurement needs a file that has one, such as
  `hits` sorted by `CounterID` and written with it, for the queries
  that filter on `CounterID` (Q37 to Q43). The profiles of 2026-11-29
  put 10 to 16 per cent of Q11 to Q15 in the decompression of Snappy,
  as fast as DuckDB's; Q11 and Q12 read `UserID` for 5.5 per cent of
  the rows. The reader already passes a page none of whose rows is
  selected without decompressing it, so a page index can save that
  time only where the rows that pass a clause cluster in pages.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw
- **Size:** an OpenSpec change: behavior seen in `EXPLAIN`, and a
  measurement plan.

### parquet-bloom-filters

Groups of rows of a Parquet file skipped by its Bloom filters.

- **What:** Where a file carries a Bloom filter of a column chunk, the
  source tests it for each `=` and `IN` clause on that column it checks,
  and skips the group of rows when no value of the clause can be in the
  chunk. `EXPLAIN (ANALYZE)` counts the groups skipped so.
- **Why:** The maintainer placed it in the near order on 2026-11-28.
  The least and the greatest value of a column of many distinct values,
  such as `UserID` or `URL`, seldom rule a group out; its Bloom filter
  can.
- **Known:** Parquet's filter is a split block Bloom filter over
  xxHash64 of the value's plain encoding, a string's bytes without the
  four bytes of its length, so a clause's constant is hashed in the
  column's physical form; a false positive only reads a group. The
  `parquet` crate reads the filters. Writers write them for the columns
  they are told to; `hits.parquet` has none, so the measurement needs a
  file that has them.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw
- **Size:** an OpenSpec change, smaller than `parquet-page-index`.

### parquet-dictionary-clauses

A clause on a Parquet column read through its dictionary, checked once
a value of the dictionary.

- **What:** The source checks a clause it takes on a number column
  read through its dictionary on each value of the dictionary once, as
  it already does for a string column, and, for either, makes a
  window's selection from the runs of the encoded indexes, a run of an
  index that fails skipped whole, without decoding an index a row. It
  makes the selection its reader skips by in a form of its own, without
  the `parquet` crate's `RowSelection` of a selector a run.
- **Why:** The profiles of ClickBench of 2026-11-29: Q8, `AdvEngineID
  <> 0`, spends 20 per cent in the test of each value
  (`datum_arrow::bounds::fold`), 15 in the selectors and some 15 in
  decoding and skipping the runs; Q11 and Q12, `MobilePhoneModel <>
  ''`, some 35 per cent in the same steps. Q8 runs in 3.6 times
  pg_duckdb's time, Q11 and Q12 in 4.1 and 4.2.
- **Known:** The skipping of groups already checks a clause on a
  chunk's dictionary, and the selection of a window's rows checks the
  values of a string column's dictionary once and keeps the answers
  across its windows (`crates/tessera-parquet/src/clause.rs`); a number
  column's values are checked one by one, and every column's indexes
  are decoded a row. A chunk that falls back to plain pages keeps the
  check by value.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw
- **Size:** an OpenSpec change, with a measurement plan.

### agg-count-floor-wide-counters

A floor of a top-N by count past 255.

- **What:** The filter of counters of `relhash::counts` counts in
  bytes and takes a floor past 255 as 255. Counters of 16 bits, or a
  byte that counts by steps past a bound, would answer floors of
  thousands, and the second pass would drop the rows of the keys
  between 255 and the floor.
- **Why:** Q16's floor is 1635 and Q36's would be 2250: under 255, 6.3
  M of Q16's 100 M rows still go to the table, and 27.3 M of Q36's, so
  that Q36 loses in two passes and takes one. Q16 takes 0.74 of one
  pass's cycles, 1.23 of pg_duckdb's.
- **Known:** A counter of 16 bits doubles the bytes a row's block
  holds or halves the counters a block; the counters' add and probe
  are three tenths of Q16's time already, waiting on memory. The load of
  a counter must stay below a quarter of the floor. The filter of keys
  met twice is not touched.
- **Depends on:** nothing.
- **Capabilities:** relhash, aggregate
- **Size:** a change of the module of the filters and the node.

### agg-count-floor-string-keys

The two passes of a top-N by count over keys of strings.

- **What:** The passes take keys of words alone. A key of a string
  would need a hash of its bytes the first pass can make without the
  dictionary, the same as the second pass's, and a read of the string
  that costs less than its group.
- **Why:** Q19, grouped by `UserID`, a minute and `SearchPhrase`, would
  gain some 35 per cent by a count of its keys' reads; Q34 and Q35, by
  `URL`, Q13, Q15 and Q17 less or nothing, as two reads of their
  strings cost 0.85 to 1.34 of the query in one pass.
- **Known:** The hash of a dictionary's value is the dictionary's own;
  the filters take any 64-bit hash, so the passes may hash the bytes
  their own way if both passes agree. The source's bytes form reads a
  string without making a value.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** an OpenSpec change with a measurement plan.

### agg-count-floor-clauses-once

The clauses below a top-N by count read once for both passes.

- **What:** The passes take no clause that reads a column of variable
  length, as each pass would read it again. The first pass could keep
  which rows passed the clauses, a bit a row of the input, and the
  second read only the keys of those rows.
- **Why:** Q31 and Q32 group by integers under `SearchPhrase <> ''`;
  the floor left 2.9 and 0.6 per cent of their 13.2 M filtered rows,
  but the two passes took 1.32 and 1.18 of one, the reads of
  `SearchPhrase` first. They take 1.48 and 1.56 of pg_duckdb's cycles.
- **Known:** A bit a row of 100 M rows is 12.5 MB. The heap source and
  the Parquet source give rows in the same order on a rescan, which the
  passes already need; a source would have to take a mask of rows to
  skip, as the Parquet reader's selection does.
- **Depends on:** nothing.
- **Capabilities:** aggregate, source-scan
- **Size:** an OpenSpec change with a measurement plan.

### agg-count-floor-distinct

A floor for a top-N by a distinct count.

- **What:** Under `ORDER BY count(DISTINCT x) DESC LIMIT n` a group's
  rows bound its distinct values from above, so a group whose rows are
  below the n-th distinct count of the sample cannot be returned. The
  sample counts the distinct values of its groups exactly; the filters
  count rows as for `count(*)`.
- **Why:** Q9, Q11 and Q14 sort by a distinct count and take 1.68 to
  1.85 of pg_duckdb's cycles; their pairs of group and value are what
  spills.
- **Known:** The floor is weaker than for `count(*)`: a key of many
  rows and few values passes it. The sample must count distinct pairs
  exactly, which the node's sets of `DISTINCT` do.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** an OpenSpec change with a measurement plan.

### agg-count-floor-parallel

The two passes of a top-N by count in a parallel plan.

- **What:** A partial `TessAgg` under a `Gather` reads its rows in
  another order each time, and the passes take none. Workers that add
  to one shared filter in the first pass, by atomic adds, and a floor
  from a sample they count together, would let each worker's second
  pass drop rows below it.
- **Why:** ClickBench runs its queries with workers; the count of the
  passes was serial.
- **Known:** The rows of one key may go to several workers. A worker's
  own sample still gives a floor, a weaker one, as the table before the
  switch does: its groups have at least their counts in all. But a
  worker's own filter counts only its rows of a key, fewer than the
  key's, so the filter the second pass asks must be shared. The shared
  table already builds a shared Bloom filter by atomic ORs.
- **Depends on:** nothing.
- **Capabilities:** aggregate, relhash, hash-table
- **Size:** an OpenSpec change with a measurement plan.

### relhash-counts-boundary

The boundary of `relhash` past its tables. Opened by the change
`agg-count-floor`, whose filters of counts crossed it beside the
forecast of `relhash`'s contract.

- **What:** Find whether the crate still holds one part: its tables,
  their Bloom filter and marks are keyed by the records of a table;
  the filters of counts take any caller's hashes and no table. Split
  them where they share nothing but the crate's masks of rows, its
  errors and its prefetch, before the next change of either adds to
  it.
- **Why:** The rules of contracts: a change that touches a part its
  forecast did not name opens an entry for simplifying that part,
  naming the boundary it crossed.
- **Known:** The forecast named a hint, keys of more kinds and the
  removal of records; the filters of counts are a module of their own,
  `table::counts`, whose public API grew by six calls, three constants
  and a rule of its errors. They share with the table the masks of
  rows, the asks of memory and the crate's errors, and with the Bloom
  filter the idea and the proofs. The forecast now names wider counters.
- **Depends on:** nothing.
- **Capabilities:** relhash
- **Size:** small.

### agg-derived-keys

Grouping keys that are functions of other keys, computed once a group.

- **What:** Where a grouping key is an immutable function of the other
  keys alone, such as `ClientIP - 1` beside `ClientIP`, TessAgg leaves
  it out of the table's keys and computes it for each group it gives,
  from the group's other keys.
- **Why:** ClickBench's Q36 groups by `ClientIP` and three keys made of
  it, and takes 3.0 times pg_duckdb's time; DuckDB's plan groups by
  `ClientIP` alone. The profile of 2026-11-29 puts 24 per cent in the
  table's insertion of four keys, 16 in packing and unpacking the
  groups that spill and 9 in merging them. deltax leaves out keys of
  the form `column ± constant` and constant keys, and measured its Q35
  (our Q36) at 23.1 s before and 1.4 s after (read on 2026-12-06).
- **Known:** The function's result must be the core's for each group,
  `NULL` among them. A key that can fail, as `ClientIP - 1` of an
  `integer` can, fails for a group's value exactly where it fails for
  each of the group's rows: computed once a group, it raises the
  core's error at the end of the input rather than at the row, as the
  check of errors of folded arguments does, unless the planner proves
  from the types that it cannot fail. deltax computes such a key in 64
  bits and raises no error.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** an OpenSpec change of the planner and the node.

### parquet-min-max-statistics

`min` and `max` of a Parquet column taken from its footers.

- **What:** A plain aggregation of `min` and `max` of the columns of a
  Parquet table, with no clause and no `GROUP BY`, takes each column's
  extremes from the statistics of its groups of rows in the footers,
  as `count(*)` already takes the rows the footers count, and reads no
  data page.
- **Why:** ClickBench's Q7, `min` and `max` of `EventDate` over 100 M
  rows, takes 1.63 times pg_duckdb's cycles; DuckDB reads the column.
  deltax answers such queries from metadata of its own.
- **Known:** Only where every group of rows gives both bounds, the
  bounds are exact, and their order is the order of the column's
  PostgreSQL type. Integers and dates keep exact bounds; a writer may
  cut a string's. An unsigned logical type orders by the fields
  `min_value` and `max_value`, not by the deprecated `min` and `max`.
  A group of `NULL`s alone gives no bound. Any other column is read as
  today. The reader already trusts the footers' bounds to skip groups
  (`crates/tessera-parquet/src/stats.rs`); the rule of a bound outside
  a mark's width is in "Not placed".
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw, aggregate, source-scan
- **Size:** an OpenSpec change: behavior seen in `EXPLAIN`.

### agg-limit-groups

A grouping under `LIMIT` without `ORDER BY` that groups only the keys
it returns.

- **What:** Under a bound and no sort, as in `GROUP BY k LIMIT n`,
  TessAgg makes groups for the first n keys it meets, then reads the
  rest of its input for those keys alone: a row of another key makes
  no group and enters no dictionary. Each group it returns has the
  aggregates of the whole input.
- **Why:** ClickBench's Q18 groups 100 M rows by `UserID` and
  `SearchPhrase`, some 17 M groups by deltax's count, to return 10,
  and takes 1.27 times pg_duckdb's cycles. deltax measured the same
  query, its Q17, at 1.69 s before and 0.92 s after.
- **Known:** Any n groups are an answer of the core, but each with its
  aggregates whole: a group cut short is not. `HAVING` can drop a key
  taken and leave fewer than n, so it keeps today's grouping, as do a
  volatile function and an aggregate's argument that can fail, which
  is no longer computed for every row. TessLimit already hands TessAgg
  the bound, an offset included. The lookup without an insert is the
  one the right side of `INTERSECT` makes.
- **Depends on:** nothing; it shares the skip of a row with
  `agg-count-floor`.
- **Capabilities:** aggregate
- **Size:** a change smaller than `agg-count-floor`.

### crosscheck-limit-ties

Random queries ordered by a part of their outputs under `LIMIT`.

- **What:** The generator of `tessera-crosscheck` also draws a `LIMIT`
  under an `ORDER BY` of some of the outputs, a grouping's count among
  them, first and descending. The comparison accepts either mode's
  rows at the bound where they tie in that order: the rows before the
  last value of the order match as a multiset, and the rows of that
  value are as many in both modes.
- **Why:** Today a `LIMIT` comes with an order of every output column,
  so the rows kept are one multiset in both modes, and the form people
  write, `ORDER BY c DESC LIMIT 10`, is never drawn. `agg-count-floor`
  and `top-n-bound-in-scan` keep rows by the sort's first key. deltax's
  harness keeps such a comparison, `limit_ties`.
- **Known:** Values equal but written differently tie, as the generator
  already knows for its orders of every column. The change
  `agg-count-floor` made the generator draw a grouping's count first and
  descending, and the record of what ran name a TessAgg "past a floor";
  but the random queries reach the two passes only with a key of a bare
  column over a table of some 10^5 rows: none of 3000 queries at 2000
  rows did, nor of 1000 at 200 000 (2026-12-06). Keys and arguments of
  bare columns now and then, over a larger table, would reach it.
- **Depends on:** nothing.
- **Capabilities:** tools
- **Size:** one pull request.

### agg-int-sums-in-words

Sums and averages of `smallint` and `integer` in 64-bit words.

- **What:** TessAgg keeps the sum of `sum` of `smallint`, and of `avg`
  of `smallint` and `integer`, as a word of the group's record beside
  its count, as the states folded from shared expressions keep
  `sum(e)` and `count(e)` and as `sum` of `integer` already keeps its
  sum, and makes the `bigint` or `numeric` result once a group, in
  place of the 128-bit sum state of decimals.
- **Why:** ClickBench's Q3, `SUM(AdvEngineID)` and
  `AVG(ResolutionWidth)` of two `smallint` columns, takes 3.9 times
  pg_duckdb's time; the profile of 2026-11-29 puts 18 per cent in the
  decimal sum (`sum_terms`). The sum state is five words a group: Q33,
  grouped by `WatchID` and `ClientIP` over 100 M rows with
  `AVG(ResolutionWidth)` among its aggregates, needs 12.9 GB of memory
  without a spill.
- **Known:** Below 2^32 rows a 64-bit sum holds every sum of `integer`
  values; the folded states of `agg-folded-arguments` keep such words
  and promise their results for groups of fewer rows, with no other
  sum past them.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** an OpenSpec change, smaller than one of a new form.

### string-key-hash

String keys hashed by a faster function over a batch.

- **What:** The key dictionary of TessAgg, which hashes a string by the
  core's `hash_bytes`, and the join's string keys, hashed by
  `hash_bytes_extended` with a seed of 0 or by their type's own
  function, hash a batch of strings' bytes in the Rust kernels by a
  faster function, in place of a call a row from C.
- **Why:** The profiles of 2026-11-29 put some 17 per cent of
  ClickBench's Q13, Q15 and Q19 in `hash_bytes` and the dictionary's
  lookups (`keydict_numbers`); they take 2.1 to 2.5 times pg_duckdb's
  time.
- **Known:** Candidates: `FxHasher` of the crate `rustc-hash`,
  `foldhash` and xxh3, by the measurement and by the balance of the
  hashes over a table's buckets and a spill's partitions, whose bits a
  split takes in turn; a fixed seed, as every process of a parallel
  plan and every level of a spill must agree. The bytes form and the
  `Datum` form of a key must keep one hash.
- **Depends on:** nothing.
- **Capabilities:** aggregate, hash-table
- **Size:** an OpenSpec change, with a measurement plan.

### utf8-check-simd

The check of UTF-8 of a Parquet string column by vector instructions.

- **What:** The source checks the UTF-8 of a string's bytes, where its
  column's rule asks, by a vector check such as the crate `simdutf8`'s,
  in place of `core::str::from_utf8` for the values with a byte at or
  above 0x80.
- **Why:** The profiles of 2026-11-29 put 12 to 14 per cent of
  ClickBench's Q13 and Q15 in `from_utf8`, over `SearchPhrase`, rich in
  Cyrillic.
- **Known:** The maintainer's decision of 2026-11-29: the crate is
  taken if the measurement shows the gain. The check keeps its one
  owner, the column's read plan, and its errors, `22021`.
- **Depends on:** nothing.
- **Capabilities:** parquet-fdw, string-bytes
- **Size:** small.

### parquet-typed-columns

Number columns of the Parquet source in a typed form beside `Datum`
values.

- **What:** A batch offers a number column in a form of its own, an
  array of the column's machine values and its `NULL` flags, beside its
  `Datum` values, as the bytes form offers a string; the Parquet source
  gives it from its windows without a value made a row, and the kernels
  of aggregates, comparisons and arithmetic read it.
- **Why:** ClickBench's Q3 spends 21 per cent in making the `Datum`
  values of two `smallint` columns (`batch_column`, 200 million values)
  and 7 in reading them (profile of 2026-11-29); every query that reads
  numbers pays the same.
- **Known:** The bytes form, the capability `string-bytes`, is the
  pattern: an optional operation of the batch, a consumer that asks it
  first. A change of the C API.
- **Depends on:** nothing.
- **Capabilities:** a new one, beside string-bytes; parquet-fdw
- **Size:** large.

### agg-dictionary-memory

The memory of TessAgg's key dictionaries shown, and weighed.

- **What:** `EXPLAIN (ANALYZE)` of TessAgg shows in `Memory Usage` the
  whole of the memory its decision to spill counts, the keys'
  dictionaries with the table and the states. Then find whether
  ClickBench's Q19, Q34 and Q35, each with a string key, spill at a
  `hash_mem` of 4 GB for their dictionaries, and if so, keep a
  dictionary's strings in less memory, or spill them with their groups.
- **Why:** The full count of 2026-11-29 at equal memory: Q34 and Q35,
  grouped by `URL`, write 2.12 GB each with 0.59 GB shown, and take
  1.54 and 1.53 times pg_duckdb's cycles; without a spill they show
  1.00 GB, and Q34 takes 11.2 s against 12.4, Q35 11.4 against 12.6.
  Q19, by `UserID`, a minute and `SearchPhrase`, writes 1.20 GB with
  2.50 GB shown, 3.44 GB without a spill, 10.1 s against 12.4. What the
  dictionaries take is not shown, so whether the spills are right is
  not known.
- **Known:** The peak `Memory Usage` reports leaves the dictionaries
  out (`note_memory_alive` in `nodes/agg_group.c`), and the spill
  counts them (`groups_memory` there). Q33 shows 12.9 GB without a
  spill, past its 4 GB; its record narrows with
  `agg-int-sums-in-words`. The sizes are in PostgreSQL's units of 1024.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** small to show; the rest depends on what it shows.

### clickbench-entry

Tessera's entry of ClickBench over its Parquet files.

- **What:** ClickBench's scripts for Tessera: building PostgreSQL's
  headers and Tessera from source on the benchmark's machine, a foreign
  table over `hits.parquet`, the queries, the timing as ClickBench runs
  it, and the results submitted, marked `stateless` as pg_duckdb's
  Parquet entry is, in the category Challenger.
- **Why:** The maintainer's goal of 2026-11-20: Tessera beside
  pg_duckdb, pg_mooncake, pg_ducklake and pgpro_tam in ClickBench.
- **Known:** Tessera has no packages of PostgreSQL's distributions, so
  the scripts build it. The decision of `parquet-fdw`'s measurement
  plan was a Parquet entry when the 43 queries' hot geometric mean is
  within twice pg_duckdb's on the same machine, otherwise the Parquet
  times only beside the heap result on a machine that holds the table in
  memory. On 2026-11-28 the maintainer set a higher goal: the geometric
  mean no slower than pg_duckdb's on the same machine, below it at best.
  A full count of 2026-11-29, Tessera given the 4 GB of hash tables
  pg_duckdb's DuckDB has, one process each
  (`docs/benchmarks/2026-11-29-clickbench-equal-memory`): 1.41 times
  pg_duckdb's cycles over 42 queries; past 2 times Q23, Q12, Q11, Q3,
  Q30, Q8, Q36, Q15, Q6, Q26 and Q27; Q29 past the timeout of 60 s.
  The same count of 2026-12-03, at `main` 38d89d42
  (`docs/benchmarks/2026-12-03-clickbench-equal-memory`): 1.19 times
  pg_duckdb's cycles over 43 queries, 1.20 over those 42; past 2 times
  Q3 3.40, Q30 2.55, Q36 2.28 and Q6 2.13; Q23 0.88, Q22 0.83, Q24 0.53
  and Q29 0.66. The machine, c6a.4xlarge, and who runs it are open.
  Two stages of that plan were left to this entry when the change
  closed: the times of the 18 queries that filter on a string and of
  the 15 that group by one, Tessera on against Tessera off and
  pg_duckdb; every query has been counted by instructions since
  (`docs/benchmarks/2026-11-23-text-keys-by-bytes-form`,
  `docs/benchmarks/2026-11-24-text-keys-by-bytes-keys`), none timed.
- **Depends on:** nothing.
- **Capabilities:** none: scripts outside the extension
- **Size:** medium.

### agg-dependent-columns

TessAgg with columns its keys determine.

- **What:** TessAgg takes a grouping whose target has columns that the
  grouping's primary key makes functionally dependent, which the core
  drops from the keys: it carries their values once a group, through
  the partial and final stages and the spill.
- **Why:** TPC-H Q10 groups by `c_custkey` and outputs five other
  customer columns: TessAgg refuses it (`not_from_groups`), and the
  core's HashAggregate takes 46 ms serial and 34 with workers.
- **Known:** Not a "first value" aggregate: only columns the planner
  proved dependent. Measured on 2026-11-02: the aggregate takes 35 to
  45 of Q10's 290 ms, its input comes row by row from an index nested
  loop with `nation`, and Q10 with the five columns as `any_value`,
  which TessAgg takes, ran no faster than the core's (303 ms against
  289). `batch-index-join` takes no lookup in TPC-H at scale 1, so the
  input stays row-wise; the entry is measured again before its
  proposal.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** medium: one pull request.

### agg-table-presize

The grouping table sized for the groups it will hold.

- **What:** TessAgg's table starts from the planner's estimate of the
  groups, or grows in larger steps where the groups come many, so that
  a grouping of 1.5 million groups does not regrow many times.
- **Why:** In TPC-H Q18 (`GROUP BY l_orderkey`, 1.5 million groups) the
  table's growth takes 9 % of the query and its inserts 21 % (profile of
  2026-11-03); the estimate of the groups is four times low, a sample's
  count of distinct `l_orderkey`.
- **Known:** A table sized from an estimate too high takes memory it
  does not use and may spill early. `relhash-prefetch-by-size` deals
  with the misses of the inserts.
- **Depends on:** nothing.
- **Capabilities:** aggregate, relhash
- **Size:** small.

### tpch-q9-plan

TPC-H Q9's plan with Tessera on.

- **What:** A way for Tessera's plan of Q9 to stop joining `lineitem`
  with `partsupp` first on the core's estimate of 2392 rows, where 6
  million come. Three ways: the foreign keys of TPC-H declared in the
  benchmark's schema; a guard in the node's join planner that gives no
  discount to a join whose estimate multiplies two equalities or more
  and lies thousands of times below both sides; or, first and as a
  quick gain, `tessera.join_cost_unit` lowered from 17.9 to 14 or 15, a
  margin for the core's estimates as the index lookup's 0.8, taken by
  measurement: all of TPC-H serial and with two workers and the family
  `join` against 17.9, the expected outputs whose plans change read
  through.
- **Why:** Q9 takes 6.2 times the core's time with Tessera on (4.7 s
  against 0.75): the node's hash join of `lineitem` and `partsupp`
  costs less than the core's, which tips the join order into a nested
  loop of 6 million loops over `part`. With a foreign key
  `lineitem (l_partkey, l_suppkey)` to `partsupp` the core estimates
  the join right, and Q9 took 0.32 s against the core's 0.54 (a test in
  a transaction rolled back, 2026-11-03).
- **Known:** The maintainer decided on 2026-11-03 not to declare the
  keys for now and put the entry last; declaring them changes every
  TPC-H baseline. Larger statistics do not help: with a statistics
  target of 10 000 on the four key columns, and with extended
  statistics on both pairs, the core still estimates 2397 rows, for it
  multiplies the two equalities as independent and uses extended
  statistics for one table's clauses only; for a join only a foreign
  key corrects it (`get_foreign_key_join_selectivity`). The cost unit,
  by EXPLAIN on 2026-11-04: Q9's plan flips between 17.0 and 17.5, good
  below; at 14 it took about 600 ms against the core's 890, and no
  other serial plan changed; with two workers Q7 and Q10 changed, 105
  to 102 ms and 128 to 123. The margin between the good plan and the
  bad is 3 to 5 % of the cost, on an estimate 2 500 times too low, so
  another scale or data may flip it again: the guard is the lasting
  way.
- **Depends on:** nothing.
- **Capabilities:** costs, bench/tpch
- **Size:** small to medium.

### lookup-key-splitting

A batch's keys split where their rows outgrow hash_mem.

- **What:** An index lookup whose keys find more rows than `hash_mem`
  holds looks them up in parts that fit, each part a table of its own.
- **Why:** The planner offers the lookup only where a batch's table
  fits a quarter of `hash_mem` by the statistics; a key with more rows
  than they say builds its table whole past `hash_mem` and is counted
  as an overrun.
- **Known:** The parts must not split a key's rows, or a key must be
  joined in rounds.
- **Depends on:** nothing.
- **Capabilities:** a node's change (hash join), table-memory
- **Size:** medium: one pull request.

### lookup-first-row

A lookup that reads a key's first passing row.

- **What:** For a semi or anti join that depends on its one key alone,
  the lookup's scan returns a key's first row that passes the inner
  relation's clauses and skips the key's other index entries unread.
- **Why:** A lookup reads every row of a key, where the core's nested
  loop stops at the first match: forced to a lookup, TPC-H Q04's semi
  join read 229 690 rows of `lineitem`, four a key, against about two
  by the loop, and ran even with it, 0.94 to 1.06 (the close of
  `semi-anti-lookups`, 2026-11-05).
- **Known:**
  - PostgreSQL master has neither `index_getnext_tid` nor
    `index_fetch_heap`: the table access method returns rows
    (`table_index_getnext_slot`), its call for a TID alone
    (`tableam_index_getnext_tid`) leaves the row's fetch to the heap,
    and asking for index tuples (`xs_want_itup`) makes the scan
    index-only, with a virtual slot. The scan would own the heap's
    visibility, HOT chains, pins and the killed-tuple protocol.
  - It holds for one join key and no other condition of the join at
    all but the key's own recheck: an anti join made of a LEFT join can
    keep a volatile clause over no column, which a key's first row
    fails and its second passes.
  - The key answered last must be an owned copy, reset at each lookup
    and rescan; clauses evaluated row by row need a cost of their own;
    the scan's counters go through the join for workers.
  - Q21 cannot take it: its semi and anti joins have a clause over both
    sides. As a plain lookup its anti join ran 8 ms slower in its own
    place, reading all of an order's lines.
- **Depends on:** nothing.
- **Capabilities:** a node's change (hash join), scan-heap
- **Size:** large: a scan mode of its own beside the table access
  method.

### lookup-heap-pages

The heap's pages in the index lookup's cost.

- **What:** The cost model of the index lookup and of the core's nested
  loop counts the heap pages a batch's rows lie on, from the index's
  correlation with the table, beside the btree's descents.
- **Why:** Keys whose rows lie on pages apart cost both joins more than
  the model counts: on the calibration's samples it predicted their
  times two fifths low, and the margin of 0.8 is what keeps such a
  lookup out (`docs/costs.md`, the index join).
- **Known:** The nested loop's time moves with the nearness of its keys
  in the processor's caches too, which the descents stand for now.
- **Depends on:** nothing.
- **Capabilities:** costs
- **Size:** small.

### numeric-keys-by-digits

numeric keys hashed and compared by their digits, in the grouping's
dictionary and in the join.

- **What:** The dictionary and the join hash and compare a numeric
  value from its own representation, as `hash_numeric` and `numeric_eq`
  do: the base-10000 digits without the leading and trailing zero
  groups, the weight, the scale left out of the hash, NaN equal to NaN,
  the infinities apart; the existing decimal kernels where both values
  fit them, the core's functions for the rest.
- **Why:** A profile of `any_numeric` (500 000 rows by 1000 numeric
  values, serial, 2026-11-02) puts 1710 of 5074 samples in the
  dictionary: `hash_numeric`, `cmp_numerics`, `cmp_var_common`, the
  unpacking and their fmgr frames. ClickBench's Q19 groups by
  `EXTRACT(minute FROM EventTime)`, a `numeric` since PostgreSQL 14:
  some 7 per cent of its profile of 2026-11-29 is the same functions.
- **Known:** `1.0` and `1.00` must stay one number and keep their own
  forms in the output. A hash of the value as a coefficient and a scale
  would split them; one through float would be wrong.
- **Depends on:** nothing; it extends the rule of a key's bytes,
  `tess_key_bytes` in `nodes/key_kind.h`.
- **Capabilities:** aggregate, hash-table
- **Size:** medium: one pull request.

### whole-word-decisions

When and where a driver takes a word whole, on both machines. Four
findings of the close of the AVX2 kernels and the entry
`x86-row-paths`, taken by the maintainer on 2026-11-01; it is the
change `whole-word-decisions`.

- **What:** A model of the cost of a word, whole and by rows, for each
  family on both machines, and from it a bound of rows for each family
  and a bound of keys of the sets that grows with the rows; the sets
  counting present rows; the place of the decision on x86-64, so that
  the row paths lose what AVX2 cost them; one shape of the loops of
  `count` and the aggregates if one serves both machines; `as_chunks`
  in `word_slots`; a form of the reader's fold of a full word on
  x86-64.
- **Why:** One bound of 12 rows fits no family on Intel: words of 8
  rows gain 15 to 62 % on some and lose up to 2.5 times on others. The
  sets compare whole words of NULL rows, 90 to 151 % dearer than their
  rows, and use one bound of keys for every word. The row paths of
  x86-64 lost up to 224 cycles a call when AVX2 came. The call of a
  full word in the reader's fold costs its other words 5 to 27 %.
- **Known:** The design of the change. The maintainer accepted the
  losses of the row paths for the pilot of the AVX2 kernels on
  2026-10-27, to be settled here once for every driver.
- **Depends on:** nothing. It measures with the cases drawn at random,
  which now take a ring of inputs that the predictor cannot learn.
- **Capabilities:** kernel-abi
- **Size:** large: three pull requests.

### relhash-prefetch-by-size

The prefetch hint of `relhash` by the size of the table. A finding of
the close of the AVX2 kernels, taken by the maintainer on 2026-11-01;
it is the change `relhash-prefetch-by-size`.

- **What:** The probe, the find or insert and the gathers of a batch
  give the hint only on a table larger than a bound of bytes for each
  architecture, chosen once a call; x86-64 gets `prefetcht0` on tables
  above that bound.
- **Why:** On x86-64 the hint gains 10 to 26 % of cycles on a table of
  160 MiB and costs up to 14 % on one in L1, so x86-64 gives none
  today. On AArch64 it is given to every table, and its cost on a
  table in the cache was never measured.
- **Known:** The design of the change. The hint fails the rule of 1 % of
  instructions and the contract's rule "No cost to Tessera" on every
  table where it is given; the maintainer chose on 2026-11-01 to propose
  narrowing both, the contract's rule in a pull request of contracts and
  designs alone. The forecast of the contract names `table/lanes.rs`
  alone for the hint of x86-64; a choice by size touches the loops that
  give it too.
- **Depends on:** the maintainer's decision on the narrowing of the
  rules.
- **Capabilities:** hash-table
- **Size:** small to medium: one pull request.

### explain-rows-per-loop

The rows a node removed, per loop as the core shows them. Found when
the key filter was described; the maintainer decided on 2026-10-08 to
follow the core.

- **What:** Every line "Rows Removed by …" of a Tessera node shows the
  rows per loop, as the core shows its own: the total over every loop
  and every participant, divided by the node's loops, which in a
  parallel plan add up over the participants. TessFilter does so
  already. TessHashJoin shows three such lines as totals, "Rows
  Removed by Join Filter", "Rows Removed by Filter" and "Rows Removed
  by Bloom Filter"; they become per loop. The other counters of
  Tessera stay as the core keeps its own of their kind: the work done
  (batches, rows read, chunks, partitions) as totals, the memory as a
  peak. TessAppend's `Subplans Removed by Join` becomes a mean too,
  per table built: the children the join's keys removed, summed over
  every build and every participant, divided by the prunings, shown as
  the core shows `rows`; the node's two counters of it add up over the
  builds instead of taking the last one's. The maintainer chose this
  on 2026-10-08 over Greengage's average and maximum and over the
  core's way, which prints no count of run-time pruning and leaves it
  to each child's loops. The specs of `key-filter` and
  `partition-pruning`, their designs, `docs/nodes.md` and the expected
  outputs follow.
- **Why:** A line named as the core's must mean what the core's means.
  The core's hash join shows "Rows Removed by Join Filter" per loop, and
  TessHashJoin in its place shows a total. The join suite has a join
  under a parameter that rebuilds its table ten times: it shows
  `rows=159.50` a loop beside "Rows Removed by Bloom Filter: 154713",
  the sum of the ten loops. By the code, in a parallel plan of three
  processes the TessFilter below a join shows a third of the join's
  line; no test shows it yet. `Subplans Removed by Join` shows the
  count of the last table built: a join rebuilt for two loops that
  removes three partitions and then two shows 2, where it removed 2.5 a
  build.
- **Known:** The core's rules, in `commands/explain.c`: per loop the
  rows, the time and every "Rows Removed by"; totals for buffers, index
  searches, heap fetches, the heap blocks of a bitmap, the hits and
  misses of Memoize and the batches of a hash aggregate; a peak, over
  loops and workers, for the memory of a hash and of a hash aggregate; a
  sort shows its last run. Tessera's memory is a peak in each process,
  summed over the participants: with a shared table the sum is the
  table, as the core shows it; without one every participant builds the
  whole table, and the sum counts it once a participant where the core
  shows one. Decide in the change whether that line follows the core
  too. `cargo tpch` already multiplies TessFilter's lines by the loops
  and reads no line of the join.
- **Depends on:** the capability `key-filter` and the second part of
  `hash-table` in `main`.
- **Capabilities:** key-filter, partition-pruning
- **Size:** small: one pull request.

### join-pruning-cost

The cost of a join that prunes its outer side, counted over the
partitions left. Found when the capability `partition-pruning` was
written; the maintainer decided on 2026-10-08 that it is to be fixed.

- **What:** In the cost of a hash join that expects to prune its outer
  side, count the probe side by the rows of the partitions expected to
  be left, as the outer child's cost already is: the outer keys hashed,
  the probe or the Bloom filter's test, the batches published, and the
  spilling of the probe side. The rows matched, the pairs and the join's
  output stay as they are: the partitions pruned hold no row with a
  pair. With fewer probe rows the share of rows with a pair grows, and a
  Bloom filter is expected less often. Count the pruning's own work as
  well: a comparison and a store an inner row, and a run of the pruning
  steps, about the logarithm of the partitions, a distinct key of the
  list.
- **Why:** Today the join's own terms count the rows of every outer
  partition, so a pruning join looks dearer than it is, and the planner
  may keep a plan that does not prune where one that does is faster.
- **Known:** Greengage's planner adds its partition selector after the
  plan is chosen and costs nothing. Its ORCA lowers the probe side's
  rows by a semi-join estimate of the rows that match the build keys,
  and costs both the scan and the hash join's probe by them; the join's
  output stays the same. Spark, Trino, DuckDB and Oracle add their
  run-time filters after the join order is chosen and estimate nothing;
  PostgreSQL costs no run-time pruning, and the costing proposed with a
  hash join's pruning there was not committed. Tessera expects whole
  partitions, which is what pruning removes, so it does not overstate
  the pruning as ORCA's row estimate does for coarse partitions.
  Measurement plan: the plans of the join suite's planner cases and of
  the join family of `bench/pg` before and after, and the time of every
  case whose plan changes, on an idle machine; a slower case stops the
  change.
- **Depends on:** nothing.
- **Capabilities:** partition-pruning
- **Size:** small: one pull request.

### bench-in-four-cells

`tessera-bench` in the four cells of the counters. Left by the close of
`counters-on-x86-and-linux`, 2026-10-25.

- **What:** Run `tessera-bench` in every cell the crate `pmu` counts
  in: on Linux without `sudo` where `kernel.perf_event_paranoid`
  allows the user, and with the cell (kperf or perf, NEON or AVX2) in
  its report, so that a verdict is never compared across cells. Then
  correct the texts that say its runs on Linux are planned: "Accepted
  limits" in `CONTRIBUTING.md`, `docs/measuring.md` and
  `crates/tessera-capi/benches/README.md`.
- **Why:** `pmu` counts in the four cells, but `tessera-bench` still
  runs its programs with `sudo` and reports no cell, so its verdicts on
  Linux, the target platform, cannot be taken.
- **Known:** The first stage changed only the crate, by the
  maintainer's decision of 2026-10-24. `pmu` counts on an M5 Pro and on
  an Intel Core i5-1038NG7 as root, and on GitHub's Arm runner at every
  push; on Linux it needs no root at `kernel.perf_event_paranoid` 2.
  The benchmark runner of `tessera-capi` repeats a block that reads
  zero. `tessera-bench` already runs on the Intel Mac as root: after a
  run of every program against itself there, the maintainer kept the
  limits of its verdicts on 2026-10-27, and the AVX2 kernels were
  accepted by its counts.
- **Depends on:** nothing.
- **Capabilities:** tools, bench
- **Size:** not estimated.

### linux-x86-support

Linux on x86-64 checked as the target platform. From the review of pull
request 45, 2026-10-05.

- **What:** Say what Tessera supports on Linux on x86-64 and check it
  beyond what CI does: build, run the suites, the families of `bench/pg`
  and `cargo tpch` on a Linux x86-64 machine, record the runs in
  `docs/benchmarks`, and fix what they show or enter it here. The list
  of checks is not decided; the proposal of the change sets it.
- **Why:** The target platform is Linux on x86-64; that the maintainer's
  machine is macOS on arm64 does not change it (the maintainer,
  2026-10-05). All of the project's timings were taken on that machine.
  On x86-64 the vector kernels run on AVX2, measured by counters on an
  Intel Mac alone.
- **Known:** The maintainer's words: Linux is covered by CI in some
  form, and it needs more than that. Checked in the code: on
  `ubuntu-24.04`, which is x86-64, CI runs the Rust checks and tests,
  Miri, the loom model, the sanitizers, the suites against PostgreSQL
  master with the release and the debug kernels, and the random queries
  against the core; it checks correctness, not speed. Every run in
  `docs/benchmarks` is from an Apple M5 Pro, and the defaults of the
  planner's cost parameters are the values measured there
  (`docs/costs.md`, "The reference machine"). The thresholds of the
  kernels that were tuned by time there were measured again on an Intel
  Core i5, and x86-64 kept them all (`relkernels/src/lib.rs`, "Code
  shape"). The tools ask macOS
  only for the description of the machine and of its power (`sysctl`,
  `pmset`) and choose the suffix of a module by platform. The counters,
  `tools/pmu`, count on Linux, but on x86-64 no machine with a PMU has
  checked them (`pmu-on-x86-linux`); huge pages are
  `parallel-worker-page-faults`. The default of
  `tessera.regexp_call_budget`, 125 506 thousand steps, is half a second
  of the M5 Pro over the most cycles a step of the crate `pg-regex`
  counted there, the other half a margin for the target until it is
  counted (the maintainer, 2026-12-03): `pg-regex-check count`, in
  steps and in cycles, over the worst cases of
  `docs/benchmarks/2026-12-05-regexp-replace-forms` on x86-64 checks
  it.
- **Depends on:** a Linux x86-64 machine; nothing in code.
- **Capabilities:** ci, bench, tools, cost-model
- **Size:** not estimated.

### oltp-guard-bench

OLTP guard family of benchmarks. From plan 4.16, lines 597–598.

- **What:** The third family planned for `bench/pg`: "foreign queries" —
  `pgbench -S` with prepared statements, to show that the
  `set_rel_pathlist` hooks and the loaded modules do not slow OLTP down.
- **Why:** The tax and win families exist; this one was planned with
  them and never built.
- **Known:** The maintainer's decision 2026-10-05: in the queue, after
  the AVX2 kernels, which are done, so now after `linux-x86-support`.
  Checked in the code: `bench/pg` has no such
  family. The closest numbers are the start-up tax cases (`limit_1`: 3
  µs against 1–2) and `plan_exprs`/`plan_time`. The log does not record
  a decision to drop it.
- **Depends on:** nothing.
- **Capabilities:** bench
- **Size:** small.

### runs-left-from-section-9

Runs left to the maintainer from section 9. From plan 9.14, 9.20, 9.21;
lines 6998–6999, 7285–7286, 7352–7353.

- **What:** Three runs that the "done" paragraphs leave open: the
  processor-counter run for the bit-iterator change of 9.20
  (`tessera-bench --base`, needs sudo); the full manual cargo-mutants
  run on the new Linux arm64 runners of 9.21; the `plan_time` case of
  the join family for the planner helpers of 9.14. No code is expected
  unless a run finds something.
- **Why:** 9.20 was accepted by disassembly only (line 7284–7286). The
  full mutants run "was not started" after the move to `ubuntu-24.04-arm`
  (line 7352–7353). The 9.14 paragraph defers `plan_time` to "the
  measurement session of stage 3", and no later paragraph reports it
  (line 6998–6999).
- **Known:** Estimate for the full mutants run: about an hour per shard
  at 20 s per mutant (line 7353). `tessera-bench --base` refuses to
  compare across the commit that added the `mutants` profile, because
  `Cargo.toml` defines the build (line 7351–7352). The duplicates inside
  the Rust crates (plan 9.18) need no PMU run: the machine code of the
  13 benchmark programs stayed the same on each of their commits.
- **Depends on:** nothing.
- **Capabilities:** tools, ci, bench
- **Size:** small (runs, no code).

### tpch-short-set

TPC-H step 7: the short query set for A/B. From plan 8.1, lines 6246,
6265, 6361.

- **What:** Establish the short set Q1, Q3, Q6, Q9, Q18 as the A/B check
  for changes to the nodes: a run of at most five minutes that compares
  two builds.
- **Why:** The methodology of 2026-09-30 asks for it (line 6246: "a
  short set Q1, Q3, Q6, Q9, Q18 (after Kersten et al. 2018) for the A/B
  of the items of sections 4–5, five minutes at most").
- **Known:** Checked in the code: `cargo tpch` already accepts
  `--queries core` and has `compare <A> <B>`. The log does not say what
  step 7 must produce beyond that (a recorded baseline, a make target, a
  link from `cargo ab`).
- **Depends on:** nothing; section 9 went first (line 6602–6603).
- **Capabilities:** bench, tools
- **Size:** small.

### tpch-parallel-and-jit

TPC-H step 8: parallel series and the `jit = on` control run. From plan
8.1, lines 6243, 6249, 6266.

- **What:** Run the 22 queries with 2 workers (check, participation,
  timing) and one control run with `jit = on`; store the golden
  participation file for the 2-worker run.
- **Why:** The methodology asks for both (lines 6243, 6249). The log
  notes that parallel plans scale worse than the core's (4.19) and that
  TPC-H at SF1 passes the core's JIT thresholds.
- **Known:** Step 5 already checked answers with 2 workers and
  `work_mem` 4 MB: 20 of 20 same (line 6351). Checked in the code: the
  tool has `--workers` and `--jit`; `bench/tpch/` holds only
  `participation-sf1.txt`, no `-w2` file. Q17 and Q20 time out at 30 s
  on the primary-key schema in both modes (line 6346–6348).
- **Also carries:** the tax family was never measured with workers, so
  LIMIT in parallel plans is unmeasured (plan 6.4б, line 5265).
- **Depends on:** `tpch-short-set` by the order of the steps.
- **Capabilities:** bench, parallel-gather, cost-model
- **Size:** small unless the run finds losses.

### tpch-indexed-schema

TPC-H step 9: schema with indexes on foreign keys and dates. From plan
8.1, lines 6247–6248, 6267; list A item 5, line 6383.

- **What:** Run the check, participation and timing on the second schema
  variant (indexes on foreign keys and dates) and store its golden
  participation file. This is the first TPC-H run that uses the index
  modes of TessHeapScan (6.4а).
- **Why:** It changes the plans of Q17 and Q20, which time out without
  the indexes, and it shows whether merge joins over index scans get a
  core `Material` (8.9). Line 6474–6475: step 9 "will show whether
  mark/restore is needed".
- **Known:** Indexes on one key column or date of one table are allowed
  by the specification (line 6247–6248). Checked in the code:
  `bench/tpch/indexes.sql` and `--schema indexed` exist; no
  `participation-sf1-indexed.txt`. On the primary-key schema no plan has
  a Materialize above a Tessera node (line 6349–6350).
- **Depends on:** `tpch-parallel-and-jit` by the order of the steps.
- **Capabilities:** bench, scan-index, cost-model
- **Size:** small unless the run finds losses.

### tpch-sf10

TPC-H step 10: SF10. From plan 8.1, lines 6223, 6228, 6268; 4.16 tail,
lines 659–660, 5273–5275.

- **What:** Load and run SF10: `shared_buffers` 16 GB, `pg_prewarm`, Q11
  with fraction 0.00001, answers checked against DuckDB's SF10 answers
  after its SF1 answers are checked. Profile the serial path at this
  volume.
- **Why:** 8.8 waits for "stable SF1 and SF10" (line 6596). An older
  finding is open: on ten-times tables the serial on/off ratios are
  0.02–0.10 worse than at scale 1 (our path grows 30–70 % per row, the
  core's 10–20 %), "a separate profile" (lines 659–660, 5273–5275).
- **Known:** Q17 and Q20 hit a ten-minute limit at SF10 without indexes
  in pg_duckdb's own runs (line 6225–6227). The tool sets 16 GB at SF10
  (line 6288). The setop family was never measured at scale 10 (line
  4293).
- **Depends on:** `tpch-indexed-schema` by the order of the steps.
- **Capabilities:** bench, scan-heap
- **Size:** medium (a long run plus a profile).

### backward-scan-mark-restore

Backward scan and mark/restore. From plan 8.9, lines 6457–6475.

- **What:** Where the runs show a core `Material` above a Tessera node,
  add the missing ability, one step at a time and each measured against
  `Material`: mark/restore in TessSort (the position is a batch and row
  number in the sorted result); backward scan and mark/restore in the
  index modes of TessHeapScan; backward scan in TessHeapScan (pages and
  rows in reverse order, the same filter). The ERROR guard of the other
  nodes stays.
- **Why:** The core supports backward scan in SeqScan, mark/restore in
  Sort and both in Index Scan; Tessera's nodes do not, so a SCROLL
  cursor or the inner side of a merge join gets a `Material` that copies
  rows (lines 6464–6468).
- **Known:** The maintainer's decision 2026-09-30 to put it in the plan.
  No error can occur by construction; the cost is the copy. The tool of
  8.1 counts Materialize above Tessera nodes: zero on the primary-key
  schema at SF1 ("nothing to fix on the pk schema", line 6349–6350).
  Checked in the code: only TessSort sets
  `CUSTOMPATH_SUPPORT_BACKWARD_SCAN`; no node sets mark/restore.
- **Depends on:** `tpch-indexed-schema` (its facts decide whether
  anything is done).
- **Capabilities:** sort, scan-index, scan-heap, node-contract
- **Size:** medium — up to three separate steps, each optional.

### pg-duckdb-comparison

Comparison with pg_duckdb. From plan 8.8, lines 6434–6456; step 11 of 8.1.

- **What:** Run the 22 queries in three modes on one PostgreSQL build
  and the same heap tables: the core, Tessera, and pg_duckdb with
  `tessera.enable = off`. Equal cores and declared memory limits, data
  in memory after `pg_prewarm`, two schemas, answers checked as in 8.1,
  separate statuses for pg_duckdb's fallback to the core and for
  TIMEOUT; result per query and the geometric mean.
- **Why:** pg_duckdb is the only rival on the same heap tables (line
  6434–6435). Its own numbers come from one run without a check of
  answers.
- **Known:** Research of 2026-09-30. pg_duckdb does not execute queries
  inside functions without
  `duckdb.unsafe_allow_execution_inside_functions`, so time is taken on
  the client (the tool already does). In the tool pg_duckdb is a third
  mode, set by commands at connection (line 6324–6325). Open question in
  the log: whether Tessera's hooks fire inside the heap scan pg_duckdb
  builds (line 6452–6453). Other extensions (pg_mooncake, Hydra and
  Citus columnar, ParadeDB, pgpro_tam, pg_deltax) read their own
  columnar copy and belong in a separate "after conversion" table (line
  6453–6456).
- **Depends on:** `tpch-sf10` (stable SF1 and SF10). Tessera builds on
  PostgreSQL 18, which pg_duckdb supports, and on 19, which it builds
  with.
- **Capabilities:** bench, tools
- **Size:** medium.

### spill-sum-states

Spill of sum states instead of rows. From plan 4.23 item 4б, lines 1574,
1634–1635, 1642–1643, 1738–1739.

- **What:** Groupings whose aggregates keep a sum state in the record
  (sum and avg over numeric and bigint, avg over integer and smallint)
  spill rows to disk today, and in the partial mode do not spill states
  at all. Write the states themselves and merge them on disk.
- **Why:** The log sets it aside until a measurement on many groups with
  sums shows a loss, naming TPC-H Q18, `GROUP BY l_orderkey` (line
  1642–1643).
- **Known:** Named again in the order of 2026-09-30 as "by measurement"
  (line 2813). In the partial mode merging on disk is "a word per
  aggregate" today (line 1634–1635). The log gives no design.
- **Depends on:** the TPC-H runs (`tpch-parallel-and-jit`,
  `tpch-indexed-schema`, `tpch-sf10`) for the measurement.
- **Capabilities:** aggregate, spill-format, hash-table
- **Size:** the log does not say.

### agg-fold-more-forms

Aggregates of one expression folded where the change
`agg-folded-arguments` left them apart: what its design names as not
done.

- **What:** `TessAgg` folds `sum`, `avg`, `count`, `min` and `max` of
  forms `a·e + b` of an integer or of a `numeric` column of a declared
  precision into states of `e` they share. Three kinds of argument stay
  apart: dates and times under an interval or a number of days;
  `numeric` without a precision; and forms whose constant is a
  parameter of a generic plan or a stable function.
- **Why:** each keeps an argument and a state of its own an aggregate,
  where the fold keeps one of the expression.
- **Known:** `timestamp` plus a month clamps the day and keeps the time,
  so its order is not `e`'s; `timestamptz` plus a day goes through the
  local time; an infinite date stays infinite where the last finite one
  fails, so the extremes of `e` do not tell whether a row fails.
  `numeric` without a precision can pass the format's range in a sum
  where the forms' sums would not, two rows of `6e131071` minus that
  constant. A parameter's value, sign or `NULL` is known only when the
  query runs, so a form would be chosen at the node's start. No query
  of ClickBench or TPC-H needs them.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** a change for each kind, by a measured case.

### agg-fold-parallel

Aggregates folded in the partial and final stages of a parallel plan.

- **What:** a partial `TessAgg` and its final one fold nothing today:
  their partial states of `bigint` and `numeric` are the core's
  serialized ones or the node's own. Build the partial states of the
  states a fold shares, and derive the outputs in the final stage.
- **Why:** a parallel plan of many aggregates of one expression
  computes each argument and keeps each state in every worker; a serial
  plan that folds took 0.34 of the time of such a parallel one in the
  family `aggfold`, so the planner now prefers it.
- **Known:** the final stage's input is the partial states the workers
  send up, one row a group; the check of errors needs the extremes of
  every worker.
- **Depends on:** nothing.
- **Capabilities:** aggregate
- **Size:** a change.

### agg-wide-record-spill

The spill of a grouping whose records are wide and whose groups are
cold, by the input's columns. A finding of the second stage of the
change `agg-folded-arguments`; the maintainer put it here on
2026-11-28 and decided against calibrating the costs instead.

- **What:** `TessAgg` spills a partition's records whole, each a
  group's keys, its words of flags and every state, and a partition
  that went to disk makes new records of its next rows. With many
  states and groups whose rows lie far apart, nearly every input row
  becomes a record on disk. The node's spill of rows does not help: it
  writes the computed keys and arguments, as wide as the record. Spill
  instead the child's columns the node's projection reads, and compute
  the keys, the arguments and the `FILTER` conditions again when the
  rows are read back, as the core's hashed aggregation does. The node
  would choose it by bytes: the groups estimated past `hash_mem`, and a
  record much wider than the input row.
- **Why:** 65 sums of `i / k` in 100 000 groups of 20 rows past a
  `work_mem` of 4 MB take 1.85 times the core's time: `TessAgg` writes
  1 045 541 kB, the core 103 432 kB of its rows. 64 sums, which the
  node took before the cap was lifted, take 1.70 times; 16 sums win,
  0.79. The runs are in
  `docs/benchmarks/2026-11-28-agg-folded-arguments-stage-2`.
- **Known:** The planner's costs count the bytes written and weigh
  them too lightly against the core's. The case is the family
  `aggfold`'s `many_65_spill`.
- **Depends on:** nothing.
- **Capabilities:** aggregate, spill-format
- **Size:** an OpenSpec change: a mode of the spill, the columns it
  writes and how it reads them back, and how it meets dictionary keys,
  generic states and `DISTINCT`.

### projection-whole-row

A whole row and a system column in the targets of a batch node. From
the review of the change `parquet-fdw`, task 4.1, and the maintainer's
decision there.

- **What:** The runtime's projection computes a target that reads a
  whole row of the scan's relation, the relation as one value of its row
  type (`SELECT t FROM t`, `row_to_json(t)`, `t IS NOT NULL`, `f(t)`), by
  filling every column of the scan tuple for the rows asked, and a
  target that reads `tableoid`, from the batch's table. The heap scan
  node and the Parquet source then serve such queries instead of leaving
  them to the core's scan and the wrapper's.
- **Why:** Such a query reads its table row by row today, outside the
  batch nodes, with Tessera on.
- **Known:** The projection resolves a Var of an attribute above zero
  alone and raises `XX000` for another at the node's begin; the heap scan
  node and the Parquet source decline such a relation for that reason.
  No query of TPC-H or ClickBench reads one.
- **Depends on:** nothing.
- **Capabilities:** source-scan, parquet-fdw, the runtime's projection
- **Size:** small: the projection's two kinds of target and the two
  declines lifted, with tests.

### spill-rows-writer

The rows a node writes by partition through the one writer of chunks of
columns. Out of the change `spill-crate`, where it was a task until
2026-11-14.

- **What:** A grouping writes the rows of its generic aggregates, and a
  join the rows of its outer side, to the chunks of each partition by
  loops of their own, which lay the chunks out by the crate's layout
  through its C headers. The sort's runs and the gather write theirs
  through the one writer of chunks of columns (`TessColumnsWriter` and
  the kernels' append). Move the two loops to that writer once it
  costs no more than they do.
- **Why:** One writer of the chunks of columns, whose checks and tests
  cover every node that writes them.
- **Known:** Four tries, measured against the loops on `rows_text` and
  `rows_generic`: a partition at a time, a batch of about 55 rows in
  as many calls as the grouping's 32 partitions, was 21 to 28 % slower;
  every partition in one call of the crate 8 to 16 % slower, and 7 to
  15 % with the shapes checked once a call and the header helpers
  inline. The profile gave the writer 16 % of the time, the loop 11 %;
  the rest lay in the work for each row of the call and in a pass that
  flattens the values first. The tries are kept on the branch
  `spill-columns-tries`, which is not pushed.
- **Depends on:** a writer as fast as the loops.
- **Capabilities:** spill-format
- **Size:** a pull request, once the writer is fast enough.

### spill-runs-host

The host of a sort's runs apart from the sort node. From the probe of
"A merge join over sorted runs" of the forecast of `relspill`'s
contract (`spill-crate`, task 6.8).

- **What:** `nodes/sort_external.c` writes, merges and reads a sort's
  runs; 28 of its 31 functions depend on the sort node's state,
  `TessSortState`. Give the host of the runs a state of its own, which
  the sort node holds, so that another node that steps the machine of
  the runs, such as a merge join of Tessera's own, uses it too.
- **Why:** The contract forecasts a merge join as the second user of
  the machine of the runs, touching the node that steps it; the probe
  found the host of the runs inside the sort node. The boundary
  crossed: the host of the runs and the sort node.
- **Depends on:** `merge-join`, which would be its second user.
- **Capabilities:** relspill
- **Size:** a pull request.

### spill-file-set-owner

The spill host's set of files a type of its own. From the probe of "A
host with another manager of temporary files" of the forecast of
`relspill`'s contract (`spill-crate`, task 6.8).

- **What:** `include/tessera/runtime_spill.h` names PostgreSQL's
  `SharedFileSet` in its config and three calls, and the join's node
  keeps one by value in its shared state and lays it out in its shared
  memory (`nodes/hashjoin.h`, `nodes/hashjoin_begin.c`,
  `nodes/hashjoin_shared.c`). Give the spill's host a type of its own
  for the set, with its size and the calls that lay it out and attach
  to it, which a node keeps without knowing what it holds.
- **Why:** The contract says another manager of temporary files, such
  as one of a fork with its own manager of work files, touches only the
  host's file calls in `runtime/spill.c`; the probe found the set's
  type in the host's interface and in the join's node. The boundary
  crossed: `runtime/spill.c` and the nodes.
- **Depends on:** nothing.
- **Capabilities:** relspill
- **Size:** a pull request.

### spill-block-kinds

One map of a block's codes in the C API. From the probe of "A new
kind of block" of the forecast of `relspill`'s contract (`spill-crate`,
task 6.8).

- **What:** `tessera-capi` maps a block's code to its kind in two
  places, `c/spill.rs` and `c/spill_set.rs`, beside the enum of
  `include/tessera/spill.h`: one map of codes in the C API. The other
  half of the probe's finding is done: the maintainer chose on
  2026-11-20 to mark `relspill::BlockKind` `#[non_exhaustive]`, so a
  caller outside the crate keeps an arm for kinds to come.
- **Why:** The probe of a new kind of block touched the C API's codes,
  which the contract's forecast did not name. The boundary crossed: the
  C API.
- **Depends on:** nothing.
- **Capabilities:** relspill
- **Size:** a pull request.

### numeric-reading

Faster reading of numeric. From plan 4.23 analysis of 2026-09-30, lines
1740–1752.

- **What:** Two hypotheses to test: a fast path of numeric parsing for
  the short header and the scale of the sum; and parsing numeric while
  the tuple is deformed, so that the value's bytes are not read twice.
- **Why:** `sum(n)` without grouping is only ×0.40–0.435 of the core,
  where integer sums reach ×0.2. Three quarters of Tessera's time there
  is reading numeric (46 %) and deforming the varlena column (28 %).
  The analysis of 2026-11-03: in TPC-H Q01 the decimal sums, reading
  and expressions take about 37 % of the query (sum 12 %, reading 9 %),
  in Q18 the sums 17 %; the deform of the numerics before them was
  cut by `deform-past-varlena` (Q01 0.80 of its time).
- **Known:** Estimate for the first hypothesis: −3…4 ms of 19.4 (×0.40 →
  about ×0.33); the gain of the second is unknown. The division of the
  first was counted on 2026-12-06: a multiply in its place did not pay
  on an Apple M5 Pro, see [docs/hypotheses.md](../docs/hypotheses.md);
  the rest of its fast path was not counted. The estimates are not
  measured; the rule is to count instructions per row with objdump
  first (line 1750–1752).
  Named in the order of 2026-09-30 as "by measurement" (line
  2813–2814).
- **Depends on:** nothing.
- **Capabilities:** type-support, aggregate, scan-heap
- **Size:** the log does not say.

### prosupport-batch-functions

Extension batch functions through prosupport. From plan 4.15, lines 578–582.

- **What:** After its table, the function registry's `find` asks the
  support function of a function (`pg_proc.prosupport`) with a request
  `ExtensibleNode{extnodename = "tessera.batch_function"}` carrying
  `abi_version`, `struct_size`, `funcid`, `inputcollid`. The answer is a
  `const TessFunction *` under the same contract as registered
  functions, or NULL. A cache by `funcid` is invalidated by PROCOID.
- **Why:** Another extension can then give a batch implementation of its
  own SQL function without registering it in Tessera's registry. The log
  gives no measurement.
- **Known:** Support functions must return NULL for a request they do
  not know. Built-in functions get no prosupport (the catalog is not
  edited) and stay in the registry. The test is an external function
  with a support function in a separate test module and
  `CREATE FUNCTION … SUPPORT`. Checked in the code: `bridge/function.c`
  says prosupport "is not asked". Since 4.27 the registry is a dynahash
  by OID (line 2144).
- **Depends on:** nothing; the old decisions ordered it after the AVX2
  kernels, which are done, so it waits for the queue alone.
- **Capabilities:** batch-functions, bridge-api
- **Size:** small.

### table-key-types

Keys of more types in the hash table itself. From the review of pull
request 48, 2026-10-07: asked for as early as possible, then moved to
"Later" the same day, once it was clear that the other types already
reach the table through a stand-in.

- **What:** Let the table keep and compare keys of more types itself,
  so that a join and a grouping stop paying for a stand-in. The table
  has two kinds of key, `int4` and `int8`. `int2`, `bool` and `date` go
  in as `int4`, and `timestamp`, `timestamptz`, `time` and `money` as
  `int8`. A key of
  any other type whose equality hashes goes in as a number of 64 bits:
  a grouping numbers its values in a dictionary of its own, in C; a
  join puts in the value's hash from the type's function, called
  through fmgr for every row, and then decides the match by the
  equality as a residual clause. Candidates, each measured before it is
  built:
  - more word kinds: `xid8` and `pg_lsn`, 8 bytes passed by value and
    equal exactly when their bits are, as `int8` at once; `macaddr8`,
    8 bytes passed by
    reference; `oid` and `"char"`, left out of the word keys on purpose
    (`types-outside-tpch`);
  - `float4` and `float8`, once -0 and every NaN have one form, since
    their equality is not an equality of bits;
  - keys of 16 bytes, such as `uuid`, in two slots;
  - `text`, `varchar` and `bytea` under a deterministic collation,
    where equal values are equal bytes: compared byte for byte by the
    kernels, through a reference to the value's copy, as a payload
    keeps such values.
- **Why:** The join's cost model, measured on the developer's machine,
  gives a hashed key 18.6 ns a row on top of 1.9 ns for a probe
  (`docs/nodes.md`), and keys of text are common outside TPC-H.
- **Known:** A record has one size and a slot of 8 bytes a key, so a
  key of variable length stays outside the record, in the node's chunks
  of values, or is compared through its hash and then its bytes.
  `interval` cannot be a word key: '1 month' and '30 days' are equal
  with different bits. A join of two different types other than
  integers stays the core's.
- **Depends on:** nothing. A new kind of key changes the table's
  format and its C API, so the work is an OpenSpec change of
  `hash-table`, and of the join and the grouping; in the nodes it adds
  its cases to `nodes/key_kind.h`, which owns the kinds of their keys.
- **Capabilities:** hash-table, join-hash, aggregate, type-support
- **Size:** several pull requests: the word kinds first, then keys of
  16 bytes, then strings.

### join-pruning-other-keys

Pruning by a join's keys of other ordered types, text first. Found when
the capability `partition-pruning` was written; the maintainer placed
it in "Later" on 2026-10-09, in the review of pull request 51.

- **What:** A hash join whose key the table keeps only by its hash, a
  `text`, `varchar`, `numeric` or another ordered type, notes the key's
  values for pruning as it notes a word's: a copy of each value while
  at most 1024 inner rows have a key, and the lowest and the highest by
  the column's order (the collation for text) always. TessAppend then
  prunes by them as it does by words, with parameters of the key's
  type.
- **Why:** Today such a join reads every partition of its outer side: a
  fact table partitioned by a code of text or numeric and joined with a
  few rows of a dimension is read whole. Trino, DuckDB and Spark
  prune by keys of any ordered type: Trino and DuckDB by the values
  while few and their ends past that, Spark by a list.
- **Known:** The join puts only a hash of such a key into its table
  (`table-key-types`), so the values come from the inner batches while
  the table is built. The price is a copy of a value an inner row while
  the list lasts, and a comparison through the type's function for the
  ends. The core's pruning compares by the partition key's collation,
  which must be the join's for a key of text; a key of another
  collation does not prune. A participant of a shared table must hand
  its values to the others through shared memory, in place of the
  words of 8 bytes the list holds now.
  On Greengage such a join stays the core's whole where the core's
  Partition Selector prunes the same side (`core_selects_partitions`):
  the node, which would read every partition, must not win the join from
  it. The review of 2026-12-13 weighed this entry for that case: Codex
  would build it, as PostgreSQL gains too; Fable would first count the
  core's pruned join against Tessera's join that reads every partition,
  on a real key type, since the design refused keys of other types. The
  maintainer kept it here: a measurement first.
- **Depends on:** nothing.
- **Capabilities:** partition-pruning, join-hash
- **Size:** medium.

### window-functions

Batch window functions. From plan 5.13 step 5, lines 4649–4650,
4867–4868, 4977; 4.21, lines 969, 1012.

- **What:** A batch node for window functions. Today the core's
  `WindowAgg` runs them, and a query with window functions keeps the
  core's aggregation as well.
- **Why:** The batch tree breaks at nodes that do not exist (line
  4632–4633). Under a core `WindowAgg` TessSort is slower than the
  core's Sort: `out_sort` ×1.20–1.24 after 4.28 (line 2201–2202),
  because the window's tuplestore forms a minimal tuple from each
  virtual-slot row.
- **Known:** No design in the log. 5.13 step 5 is "missing nodes by the
  facts of measurements"; of its list INTERSECT/EXCEPT and the index
  scans are done, window functions and merge join remain, and the choice
  between them was left open (line 4977). The decision of 2026-10-01 on
  4.29 expects this node to remove the `out_sort` loss (line 2209).
- **Depends on:** nothing stated.
- **Capabilities:** planner-coverage, node-contract, sort
- **Size:** the log does not say; a new node.

### merge-join

TessMergeJoin. From plan 5.10, lines 4063–4092; 8.7, line 6432–6433.

- **What:** A merge join node over two sorted batch children (TessSort
  or an ordered source): keys are normalized words, batches are merged
  by a kernel that intersects sorted arrays (SIMD for I32/I64, galloping
  for very different densities), a run of equal inner keys is buffered
  in the node itself so the child needs no mark/restore, and a large run
  spills in the same format. Kinds: inner, left, right, full, semi,
  anti.
- **Why:** The core takes a merge join for inputs that are already
  ordered, for inputs larger than memory, and for FULL JOIN with
  conditions that do not hash.
- **Known:** Step 0 (2026-09-27) measured that there was nothing to win
  while index scans were not batch: in `merge_sorted` (both sides
  ordered by indexes) the core's Merge Join ran in both modes (59 / 68
  ms), and TessHashJoin with merge forbidden took 63–76 ms, that is, not
  faster (line 4078–4080). The node was "deferred until 6.4а" (line
  4092); RIGHT and FULL went into the hash join instead. 6.4а is done
  since 2026-09-28. The decision of 2026-09-27 says merge join is wanted
  for its own sake, not only by TPC-H facts (line 6433). Join pruning
  (5.14) and `backward-scan-mark-restore` mention it as absent.
- **Depends on:** `tpch-indexed-schema` would show merge joins over
  index scans in TPC-H; `backward-scan-mark-restore` is the alternative
  for the inner side.
- **Capabilities:** planner-coverage, node-contract, sort, spill-format,
  kernel-abi
- **Size:** large (a node, a kernel, spill).

### minimal-tuples-for-storing-parents

Minimal tuples for a parent that stores rows. From plan 4.29, lines
2205–2211, 2819–2823.

- **What:** When the parent is a core node that stores rows (WindowAgg,
  Material, Sort, Hash, CTE), find that out (an `ExecutorStart` hook or
  a walk of the plan after planning) and hand it minimal tuples formed
  by the batch instead of virtual-slot rows.
- **Why:** The rest of the `out_sort` loss, about 50 ms: forming a
  minimal tuple from a virtual slot in the window's tuplestore (35 ms
  against a memcpy of the core Sort's ready tuple) and TessSort's
  row-by-row output (about 26 ms).
- **Known:** The maintainer's decision 2026-10-01: not now; return to it
  if the loss under WindowAgg remains after batch window functions, or
  shows under Material, Sort, Hash or a CTE of the core. A side note in
  the same place: TessPack over a Subquery Scan with reordered columns
  makes it project (24 ms in `out_sort`); physical columns of the
  subquery under the pack would remove that, "separately, by
  measurement" (line 2209–2211).
- **Depends on:** `window-functions`.
- **Capabilities:** runtime-helpers, sort, pack
- **Size:** the log does not say.

### mixed-inputs

Mixed inputs. From plan 5.4, lines 3197–3198.

- **What:** Either side of a join and the child of a grouping may be a
  row plan of the core read through TessPack; that already works. The
  item is the rest: tests, cost, and a limit on pack over wide rows.
- **Why:** Point 8 of the "what blocks TPC-H" list (line 6167–6168):
  TessAgg over a join reads rows through TessPack with a copy of every
  column, a loss on wide rows that the 0.9× heuristic did not see.
- **Known:** The item has no "done" paragraph. Later items changed the
  ground: 4.28 gave TessPack a cost per copied value
  (`tessera.pack_value_share`) and TessAgg its own share over a copying
  pack; 8.10 replaced the join's multiplier with a time model. The log
  does not say whether that closes 5.4.
- **Depends on:** nothing.
- **Capabilities:** pack, cost-model, join-hash, aggregate
- **Size:** small, if anything is left.

### compressed-table-source

Compressed test table AM. From plan 6.5 and 2.8, lines 6002–6003,
108–109; also 5222–5223, 2790–2791, 335.

- **What:** Port the compressed test table access method from pg_batch,
  as a source of `source-scan`, which then offers a source the
  sequential scan of a table of another access method, as well as a
  foreign table's scan: first native batches, then pruning of groups
  and exact filtering, through the answers per condition of
  `source-scan`. The same item carries what
  was postponed "to the first columnar source": lookup and caching of
  optional, named, versioned interfaces of physical columns, and typed
  int32/int64 columns passed to the kernels through FFI without widening
  to Datum.
- **Why:** It is the first source that produces native batches; only the
  heap source exists. The typed columns were valued as architectural (at
  most 1 ms on the `expr` case after the word-wise widening, line 2791).
- **Known:** 2.8 was deliberately deferred to this item (line 108–109,
  114–115). New source callbacks enter the ABI only with the first real
  consumer (line 6011). `get_datum_column` stays the mandatory common
  path (line 5203). pg_batch's nanoarrow submodule is not carried over
  (line 7478). Checked in the code: no PRUNE_ONLY classification exists.
- **Depends on:** `source-scan`, which took the planning contract on
  2026-11-20, when the maintainer made the Parquet wrapper its first
  source.
- **Capabilities:** source-scan, batch-format, bridge-api,
  node-contract, kernel-abi, filter, planner-coverage
- **Size:** large.

### sturdy-bulk-loops

Loops over whole words that keep their values across the call of a
vector kernel. From the review of pull request 68 on 2026-10-14.

- **What:** The loops that read a column a word of 64 rows at a time
  call a vector kernel for each word. Whether the compiler saves and
  restores the loop's values around that call depends on the rest of
  the function, so an unrelated change can make every word dearer. Give
  these loops a form that keeps their values without such saves: a
  kernel inlined into its loop, or fewer values alive across a call.
  Look by itself at the path of a word whose rows are not all prepared
  and at the division of a Datum column.
- **Why:** The masks of `relhash` lost a form of a window of bytes that
  nothing built; the kernels' loops then compiled otherwise. On 1024
  rows, aggregates over whole words took up to 12 % more instructions
  and a count over a Datum column 19 % more cycles, arithmetic up to
  2.5 % more instructions, while batches of 65 rows and counts over
  dense columns got faster. The maintainer kept the masks without the
  form and took the cost.
- **Known:** A try that marked `#[inline]` the `*_lanes` kernels of
  `simd/aggregate.rs`, `simd/aggregate64.rs`, `simd/arith.rs` and
  `simd/arith64.rs` took back most of it: against the masks with the
  form, the failing cases of `aggregate_int32` fell from 43 to 9 and of
  `arith_int32` from 31 to 22, and dense sums of columns and products
  ran 6 to 14 % faster. Left after it: aggregates of a Datum column over
  words not all prepared, 6 to 8.5 % more cycles; division of a Datum
  column, 5 %; Datum batches of 63 rows, 4 % more instructions; empty
  batches, five instructions a call.
- **Depends on:** nothing.
- **Capabilities:** kernel-abi
- **Size:** small to medium.

### direct-arrow-batches

Direct Arrow batches. From plan 6.7, lines 6005–6006.

- **What:** Hand Arrow batches to the nodes directly, with column
  selection and filter pushdown. The Arrow interface reports physical
  properties — time units, epoch, encoding, dictionary representation;
  the nodes do not derive them from the PostgreSQL type OID.
- **Why:** Follows the rule that a logical type and a physical
  representation are independent (lines 73–85).
- **Known:** Runtime picks a native kernel only when type, operation,
  collation and physical representation all match; otherwise the Datum
  path is mandatory (line 80–82). The masks of rows take words alone:
  their form over a window of bytes from a bit offset, the form of
  Arrow's bitmaps, went when nothing built it, so a batch of Arrow
  brings it back or copies its bitmaps into words (see
  `sturdy-bulk-loops` for what the form's absence cost).
- **Depends on:** `parquet-fdw`.
- **Capabilities:** batch-format, kernel-abi, type-support
- **Size:** the log does not say.

### bytes-form-consumers

The bytes form of a string column read where it is not yet. What the
change `text-keys-by-bytes` decided against, for no query of ClickBench
needed it.

- **What:** TessAppend passes on the form of its children's batches, so
  that a partitioned Parquet table or a `UNION ALL` of Parquet tables is
  read by its consumers as bytes; `min` and `max` of a string read their
  argument as bytes, under a collation that orders by bytes; a hash join
  by a string key hashes and compares its bytes, as TessAgg's keys do.
- **Why:** each is a consumer that reads a value made for every row
  where its bytes would do, the cost the form removed from groupings,
  the string functions and the sorts: a quarter to a third of the time
  of those queries in ClickBench.
- **Known:** the spec of `string-bytes` names the batches that give no
  form, TessAppend's among them. In ClickBench `min` and `max` of a
  string appear over the rows a `LIKE` passes, whose grouping the core
  runs, and in a query that spends its time in `regexp_replace`; no
  query joins. A case measured is needed before any of them.
- **Depends on:** a measured case.
- **Capabilities:** string-bytes
- **Size:** a change for each.

### datum-fallback-native-forms

Datum fallback for date, timestamp and text representations. From plan
6.8 remainder, lines 6007–6009.

- **What:** Check the contract on date, timestamp and text coming from a
  source in a native form: unsupported time units, collations and string
  representations must fall back to Datum.
- **Why:** The second half of 6.8 (comparisons of date and timestamp,
  min/max of date, text equality and LIKE under a deterministic
  collation) went to 8.2 and is done; this check is what is left, and it
  has a subject only once a source gives native representations.
- **Known:** The log does not say more.
- **Depends on:** `compressed-table-source` or `direct-arrow-batches`.
- **Capabilities:** type-support, batch-format
- **Size:** small.

### greengage-gporca

GPORCA's plans on Greengage. Left by the change `greengage-port`.

- **What:** Take the plans of GPORCA, Greengage's default planner, by a
  rewrite of a finished plan: replace its scans, joins, aggregates and
  sorts by Tessera's nodes where the rules of the PostgreSQL planner's
  paths would, then let `tessera.enable` and `optimizer` be on
  together.
- **Why:** A Greengage cluster plans with GPORCA by default, and GPORCA
  calls none of Tessera's hooks of paths, so today a session turns
  `optimizer` off to use Tessera, and a query with both on fails.
- **Known:** The maintainer put it last on 2026-12-08. The run of
  2026-12-10 compares both modes with `optimizer` off; GPORCA's plans
  as a base are not measured.
- **Depends on:** nothing.
- **Capabilities:** greengage
- **Size:** an OpenSpec change.

### greengage-parquet-shared-files

One list of Parquet files read by all the segments of Greengage. Left
by the change greengage-parquet.

- **What:** A foreign table whose files are not a segment's own, such
  as a directory of files on shared storage, read in parallel by the
  segments, each file by one of them.
- **Why:** On Greengage a table of the wrapper is read on the
  coordinator, by one process, or on every segment, each item naming
  one file of each segment. Files that no segment owns are read by the
  coordinator alone.
- **Known:** Each segment cannot expand the patterns by itself: a file
  added meanwhile could be read twice or never. The list must be made
  once on the coordinator and shipped with the plan, and each file
  given whole to one segment, which the wrapper's design refuses for
  its parallel scan on PostgreSQL. The table's locus would be that of a
  table spread at random.
- **Depends on:** nothing.
- **Capabilities:** greengage, parquet-fdw
- **Size:** an OpenSpec change.

### greengage-parquet-set-switch

One replacement of the whole set of files a `COPY` writes on the
segments. Left by the change greengage-parquet.

- **What:** `COPY ... (FORMAT parquet, on_segment)` that leaves either
  every segment's new file or every old one.
- **Why:** Each segment renames its own file when it ends, so a segment
  that fails after another renamed its file leaves a new file beside an
  old one, and a table over the set reads both. `docs/greengage.md`
  shows the way round: a copy to a new directory, then `ALTER FOREIGN
  TABLE ... OPTIONS (SET files ...)`.
- **Known:** A rename of the set once every segment wrote needs a
  second dispatch, temporary names without the process's number, and
  the cleanup of a failed copy's files across processes.
- **Depends on:** nothing.
- **Capabilities:** greengage, parquet-copy
- **Size:** medium.

### greengage-segment-counters

Tessera's counters of the segments' nodes in `EXPLAIN ANALYZE`. Left by
the change `greengage-port`.

- **What:** Send the counters of Tessera's nodes on the segments, such
  as the rows rebuilt or spilled, to the coordinator, as the core sends
  its own nodes' statistics, and print them.
- **Why:** On Greengage a node's own counters on a segment read zero in
  `EXPLAIN ANALYZE`; only the core's counts of rows and times come
  back.
- **Known:** It was step 7.10 of the port's plan.
- **Depends on:** nothing.
- **Capabilities:** greengage, explain
- **Size:** medium.

### gporca-and-nulls

A scan's conditions under GPORCA checked as fast as under PostgreSQL's
planner. Found by the change greengage-gporca.

- **What:** Check GPORCA's single AND of a scan's conditions without
  counting the NULLs of a condition that cannot be NULL, such as a
  comparison of a column declared NOT NULL with a constant.
- **Why:** GPORCA gives a scan its conditions as one AND, where
  PostgreSQL's planner gives a list. The core, and TessFilter after it,
  check each condition after the first also on the rows where an
  earlier one is NULL, and so count the NULLs of every condition but
  the last. In TPC-H's Q06 over tables partitioned by month that count
  takes a fifth of a segment's time, and the query runs 14.2 ms under
  GPORCA where it runs 10.9 ms under PostgreSQL's planner, planning
  aside.
- **Known:** Splitting the AND into a list, as PostgreSQL's planner
  does, is faster still, but a condition that fails with an error on a
  row where an earlier one is NULL, such as a division by zero, is then
  not checked there: the core fails where Tessera returns rows. The
  count could also be made cheaper for every column, a word of rows at
  a time.
- **Depends on:** nothing.
- **Capabilities:** greengage, expressions
- **Size:** small.

### gporca-scan-under-motion

Tessera's scans where GPORCA puts a scan right under a Motion. Found by
the change greengage-gporca.

- **What:** Where GPORCA's plan puts a sequential or dynamic scan right
  under a Motion, read the table by Tessera's scan and its conditions
  by TessFilter, and give the Motion their rows one at a time.
- **Why:** The rewrite of GPORCA's finished plan replaces only what a
  node of Tessera reads, so such a scan stays the core's and filters
  row by row. In ClickBench over `hits` partitioned by day, about half
  of the 43 queries plan so. Q37 and Q39 to Q43, whose conditions keep
  few rows, take 0.34 to 0.76 of GPORCA's time with Tessera under
  PostgreSQL's planner and 0.99 to 1.13 under GPORCA (runs
  clickbench-WCpkH1, clickbench-GqstND, clickbench-QrAtZs).
- **Known:** The gain is in the scan and its conditions: the rows that
  pass still go to the Motion one at a time. A table not partitioned
  plans the same under GPORCA.
- **Depends on:** nothing.
- **Capabilities:** greengage
- **Size:** medium.

### gporca-grouping-before-motion

Tessera's first stage of a grouping below GPORCA's Motion. Found by the
change greengage-gporca.

- **What:** Where GPORCA spreads the raw rows between the segments by
  the grouping key and groups them only after, group them first on each
  segment by a partial TessAgg under the Motion and finish above it, as
  PostgreSQL's planner plans with Tessera.
- **Why:** Such a plan sends every row between the segments and leaves
  the scan to the core. In ClickBench over `hits` partitioned by day,
  Q5 and Q6, counts of distinct values, take 0.97 and 1.00 of GPORCA's
  time with Tessera under GPORCA and 0.54 and 0.49 under PostgreSQL's
  planner.
- **Known:** It changes the shape of GPORCA's plan, not only its
  nodes, so the rewrite must judge when a first stage pays, as the cost
  of grouping does for PostgreSQL's planner. A count of distinct values
  needs a first stage by the key and the value.
- **Depends on:** nothing.
- **Capabilities:** greengage, aggregate
- **Size:** an OpenSpec change.

### gporca-index-loop-lookup

GPORCA's index nested loop as a join's lookup. Left by the change
greengage-index-paths.

- **What:** Where GPORCA plans an index nested loop, inner or left,
  over a heap table's btree index by a column of the outer side, and
  no node above reads the loop's rows in order, join by `TessHashJoin`
  looking a batch's outer keys up in that index, under GPORCA's own
  Motions.
- **Why:** The loop stays the core's whole, its inner index scan run
  once for each outer row. In TPC-H with indexes under GPORCA, 13
  index scans are the inner side of such loops (run tpch-sf1-ujqisT,
  `docs/benchmarks/2026-12-16-greengage-index-paths`).
- **Known:**
  - On PostgreSQL 12 a btree descends once for each distinct key of a
    lookup, as the loop descends once for each outer row. The probe
    of the change greengage-index-paths found the lookup slower than
    the core's loop by 3 to 32 % in 14 of 17 cases of distinct keys,
    and faster by 16 % where a batch holds each key four times
    (`docs/benchmarks/2026-12-16-greengage-lookup-probe`). GPORCA was
    not run there.
  - TPC-H's 13 loops join 1 to 25 regions or nations a segment, each
    key once, so the lookup saves no descent there. They read 135 to
    2005 rows a key, which the probe did not try: its cases read at
    most four.
  - It may pay on a core whose btree walks a batch's keys along the
    leaves, PostgreSQL 17 or later, or on loops whose keys repeat
    within a batch. No cost decides under GPORCA, so the rewrite needs
    a rule that tells such loops apart.
  - It is correct because GPORCA never moves an index nested loop's
    inner side: a Motion over a side that reads the outer row's values
    is forbidden (`CEnfdDistribution`), and the loop takes its outer
    side moved to the inner's distribution, sent to every segment for
    an inner join, or on one segment (`CPhysicalInnerIndexNLJoin`,
    `CPhysicalLeftOuterIndexNLJoin`). A lookup in its place reads on
    each segment the part of the index the loop reads there.
  - The design the change greengage-index-paths had for it, in git's
    history of `openspec/changes/greengage-index-paths/design.md`
    before the change left it out: the loop's parameters replaced by
    the outer columns, the conditions that decide a match apart from
    those that filter the join's rows, the key's rows bounded by the
    table's statistics, and only a loop no node above reads in order.
- **Depends on:** a measured case of loops whose keys repeat within a
  batch, or a Greengage on PostgreSQL 17 or later.
- **Capabilities:** greengage, join-hash
- **Size:** medium.

### greengage-ao-bitmap-reader

A batch reader of a table append-optimized by column, fed by a bitmap.
Left by the change greengage-index-paths.

- **What:** Where the core reads a table append-optimized by column by
  a bitmap of an index, read in batches only the rows the bitmap
  names, as Tessera's reader reads the whole table, in place of the
  core's bitmap scan under a `TessPack`.
- **Why:** At one row in a thousand, Tessera's reader of the whole
  table took 0.46 to 0.72 of the time of the core's bitmap scan under
  a `TessPack`, in three runs of the family `index` on Greengage 7; at
  five rows 0.88 and 1.05 of it, at 25 rows 1.23 and 1.07
  (`docs/benchmarks/2026-12-16-greengage-index-modes`). Reading the
  named rows alone, in batches, has room to beat both where the share
  is small.
- **Known:**
  - By row, the core's bitmap scan always wins: the whole table in
    batches took 1.73 to 1.85 of its time.
  - Such a table names a row by its segment file and its number in it,
    in the shape of a heap's row id (`AOTupleId`); the core reaches the
    row's block of each column through the table's block directory
    (`aocs_fetch_init` in `src/backend/access/aocs/aocsam.c` of the
    fork, which calls `AppendOnlyBlockDirectory_GetEntry`).
  - The core's bitmap scan of such a table already gives its rows to
    Tessera's nodes through a `TessPack`; the reader would save the
    rows' passage through a slot and the pack.
- **Depends on:** nothing.
- **Capabilities:** greengage, source-scan
- **Size:** an OpenSpec change.

### greengage-index-paths

Tessera's index paths on Greengage. Left by the change
`greengage-port`.

- **What:** The heap scan's modes by index and by bitmap, and the
  join's lookups by index, on Greengage.
- **Why:** The scan's modes are built on PostgreSQL 18's interfaces of
  index scans, and the join's lookups do not check on which segment an
  index's rows are, so both are off on the family.
- **Known:** The maintainer put them to wait on 2026-12-08.
- **Depends on:** nothing.
- **Capabilities:** greengage, scan-heap, scan-index, join-hash
- **Size:** medium.

### greengage-core-forms

What Greengage's plans still leave to the core in grouping and joins.
Left by the change greengage-core-shapes.

- **What:** `TessAgg` in the stages of `DISTINCT` aggregates of
  different arguments without groups and beside ordinary aggregates;
  `TessHashJoin` for `NOT IN` of several columns.
- **Why:** These plans stay the core's whole: their grouping, or the
  join with its rules for NULLs.
- **Known:**
  - Without groups, Greengage's partial stage over TupleSplit keeps
    `DISTINCT` and no grouping drops the duplicates after the Motion;
    beside ordinary aggregates their states pass through an extra
    stage (`cdbgroupingpaths.c`). The node takes neither shape yet.
  - `NOT IN` of several columns: Greengage plans one over keys that can
    be NULL without a hash join, and one over keys that cannot as a
    hash join whose rules look at all its keys at once
    (`isJoinExprNull`, `nodeHashjoin.c`).
  - Rare forms; no query of TPC-H or ClickBench has them.
- **Depends on:** nothing.
- **Capabilities:** greengage, aggregate, join-hash
- **Size:** medium.

### greengage-cluster-shapes

Suites on other shapes of a Greengage cluster. Left by the change
`greengage-port`.

- **What:** Run Greengage's suites on a cluster with mirrors, through a
  standby's failover, with resource groups, and on several hosts.
- **Why:** The suites run on one shape, three primaries on one machine;
  plans that depend on the number of segments are checked for three
  alone.
- **Known:** No measurement covers several hosts either.
- **Depends on:** nothing.
- **Capabilities:** greengage
- **Size:** medium.

### types-outside-tpch

Types outside TPC-H. From plan section 8, lines 6413–6415; 5.13 step 1,
lines 4678–4679.

- **What:** Batch support for the maintainer's wider set of types. The
  note listed bool, "char", int2, float4/8, tid, time, timestamptz
  "later, as a separate section". Most of it is done since: bool, int2,
  float4/8 and timestamptz have kernels (4.21) and bool, int2, date,
  timestamp, timestamptz are word keys (5.13 step 1), and time, with
  the kernels of int8, since. Left of the list: "char" and oid (as
  int4), tid (only for scanning).
- **Why:** The note of 2026-09-26 records the set as the maintainer's
  general one.
- **Known:** oid and "char" were left out of the word keys on purpose:
  an oid key would come out sign-extended, unlike the core's Datum (line
  4678–4679). 4.20 puts oid in lane class I32 and time and money in I64
  (line 931–932). Checked in the code: the kernels register nothing for
  oid, "char", uuid or interval; an interval comparison is row by row in
  the coverage suite. The keys of this list, `"char"` and `oid`, go
  with `table-key-types`.
- **Depends on:** nothing.
- **Capabilities:** type-support, batch-functions, batch-expressions
- **Size:** small per type.

### remaining-expression-forms

Expression and aggregate forms still on the row path or with the core.
From plan 4.21 and 4.23, lines 989, 1165, 1241–1242, 1313–1314,
1520–1521, 1643.

- **What:** A bundle of forms the "done" paragraphs name as left:
  comparison of timestamptz with a date
  (`date_trunc('month', d) = date '…'`); intervals; an IN list of more
  than 32 texts; an integer IN list longer than 64 int4 or 16 int8 keys
  goes by search (a bitmap of keys for a dense range "if needed");
  `ORDER BY` inside an aggregate and ordered-set aggregates ("later, by
  a case"); float aggregates and min/max of numeric in the parallel
  grouping with GROUP BY.
- **Why:** These lines still read `row` or `core` in the coverage suite;
  the log gives no measured case for any of them.
- **Known:** Checked in the code (`test/expected/coverage.out`): row by
  row are `round(n)`, text `>` under "C", `t || 'x'`,
  `date_trunc('month', d) = date`, `iv > interval`; with the core are
  `sum(DISTINCT numeric)`, `string_agg(… ORDER BY …)`,
  `percentile_cont`, ROLLUP, and `ORDER BY f8 LIMIT`. The log's "what we
  do not do" keeps ILIKE, upper/lower outside ASCII, md5, JSON,
  GROUPING SETS with the core or the row path (lines 982, 1012–1013),
  so those are not part of this entry; regular expressions left that
  list on 2026-11-30 and 2026-12-02, for `regexp-replace-batch` and the
  entries after it.
- **Depends on:** nothing.
- **Capabilities:** batch-expressions, batch-functions, aggregate, type-support
- **Size:** small per form; the log does not say which are wanted.

### parallel-worker-page-faults

Parallel workers: page faults and their diagnostics. From plan 4.19,
lines 794–842; 6.4а step 8, line 5690; 6.4б, lines 5265–5269.

- **What:** What is left of the page-fault item: check `huge_pages = on`
  and the density of faults on a Linux stand and write it down as an
  installation requirement; optionally a "Page Faults" line (getrusage,
  summed over participants) in `EXPLAIN (ANALYZE, VERBOSE)` of
  TessHeapScan, about 20 lines; a paragraph in `docs/nodes.md`. The old
  6.4б notes ask in the same area for counters per worker under VERBOSE
  and the I/O counters of the streaming read (`SO_SCAN_INSTRUMENT`).
- **Why:** A fresh worker pays about 1 µs per 8 kB page of shared
  buffers it touches first; the cost is equal for the core, but
  Tessera's scan does several times less work per page, so its workers
  are 2.7 times slower than the leader against 1.5 for the core, and the
  speed-up on the test machine is capped at ×1.7 with two workers (lines
  816–825).
- **Known:** Recorded 2026-09-21 as deferred, refined 2026-09-29. Parts
  (a) and (b) of the proposal are done as step 8 of 6.4а:
  `shared_preload_libraries` is the recommended setting, and the
  partial-path model has a start-up cost and a per-page cost of a
  worker. Nothing in Tessera cures the faults themselves;
  `MADV_POPULATE_READ` and `madvise` on macOS were not tried (line
  840–842). Step 8 leaves "huge pages on Linux" for after it (line
  5690). Checked in the code: no `getrusage`, no `SO_SCAN_INSTRUMENT`;
  `docs/costs.md` mentions huge pages in one line.
- **Depends on:** a Linux stand (`linux-x86-support`). The plan's
  accepted limits said that measurements on Linux were not planned (line
  7485); since 2026-10-04 they are, and the counters, `tools/pmu`,
  count on Linux.
- **Capabilities:** scan-heap, parallel-gather, cost-model
- **Size:** small.

### parallel-final-grouping

Parallel final stage of grouping for many groups. From plan 5.11 item
10, lines 4386–4401; 4.23, line 1644.

- **What:** When the groups are about as many as the rows, the parallel
  stack groups every row twice and cannot win. The one variant with a
  gain is a parallel final stage: the groups are divided among the
  participants by the hash of the key and each finishes its part.
- **Why:** GROUP BY over a UNION ALL subquery, 2.5 million rows and 2
  million groups, 2 workers: the stack takes 244 ms, the serial path 220
  ms (the core 422–480). The planner picks the stack on an estimate of
  200 groups, the default for a column of an append relation.
- **Known:** "the decision comes later, with a case in the measurements"
  (line 4401). Variants weighed: (a) an own estimate of the groups of an
  append relation — the core's paths would stay estimated at 200; (b)
  partial grouping stops grouping when it does not fold — at best a tie;
  (c) the parallel final stage — "closer to the shared table of section
  5 than to 5.11". Simply not building the stack does not help: the
  core's parallel plan (480 ms) would win on the same estimate.
  pg_vexec (compared on 2026-10-09) builds variant (c) as a node of its
  own between the partial and the final grouping in every participant:
  the partial groups go by the hash of the key into shared tuple
  stores of one shared file set, and past a barrier each participant
  claims partitions by an atomic counter and finishes their groups.
- **Depends on:** nothing.
- **Capabilities:** aggregate, parallel-gather, hash-table, cost-model
- **Size:** large.

### agg-distinct-dictionary-spill

The DISTINCT sets of values a dictionary numbers, and the set without
`GROUP BY`, past `hash_mem`. Left by the change `agg-distinct-spill`,
which sent to disk the sets of words by group alone.

- **What:** A set of `text`, `numeric` or `float8` values, which the
  node keeps by their numbers in a dictionary of the aggregate's own,
  freezes with its dictionary: a value is looked up without insert,
  and a pair the set lacks goes to disk with its value, not a number.
  The set without `GROUP BY`, whose pairs are values with no group,
  goes to disk on the same machine of `relspill` with another host.
- **Why:** Such groupings keep the gate of their pairs and go to the
  core's sort once the pairs pass `hash_mem` by the estimate.
  ClickBench's Q5 and Q6 count DISTINCT without `GROUP BY`, the second
  of a text; whether they reach the core over `hits.parquet` was not
  measured.
- **Known:** The dictionary grows with every new value, also of a pair
  that would be written, so a frozen set needs a frozen dictionary.
- **Depends on:** nothing.
- **Capabilities:** table-memory, aggregate
- **Size:** medium.

### agg-distinct-groups-spill

The groups of a grouping with DISTINCT to disk, and its partial form
for parallel plans. Left by the change `agg-distinct-spill`.

- **What:** The groups of such a grouping go to disk past `hash_mem`,
  and a partial form, or a parallel final stage, runs it in a parallel
  plan; each needs the sets to follow their groups, to disk or across
  the participants.
- **Why:** A grouping whose groups pass `hash_mem` by the estimate
  goes to the core, and past it in fact holds them in memory. At 8
  workers ClickBench's Q9 over `hits.parquet` runs in one process of
  TessAgg, 18.1 billion cycles, while pg_duckdb spreads 7.9 billion
  over nine threads; the core's parallel sort takes 152.
- **Known:** The node has no partial form of a grouping with DISTINCT,
  and its groups do not spill, as its sets keep the references of their
  records. `parallel-final-grouping` weighs a parallel final stage for
  the groups of the node's own aggregates.
- **Depends on:** nothing; it meets `parallel-final-grouping`.
- **Capabilities:** aggregate, parallel-gather, table-memory
- **Size:** large.

### merge-append

Batch MergeAppend. From plan 5.11 е item 6, lines 4303–4305, 4527–4565.

- **What:** A node TessMergeAppend in `append.c` beside TessAppend:
  children give batches, the merge is done by the kernel
  `tess_sort_merge` over key words (as TessGatherMerge does), keys of
  other types by comparisons in C, the output is copied into the node's
  own batch. The merge code moves out of `gather.c` into a shared file.
- **Why:** Under a batch parent the core's Merge Append gives rows that
  TessPack copies.
- **Known:** Analysed 2026-09-29, recommendation: not now. Expected gain
  2–8 %, and only for ordered reads by indexes under a batch parent;
  without indexes TessSort over TessAppend is already faster than any
  merge. Return if a case appears: batch Index Only Scan (done since),
  correlated indexes in partitions, TPC-H with partitions. No parallel
  mode (the core's MergeAppend is never partial).
- **Depends on:** a measured case.
- **Capabilities:** append, sort, planner-coverage
- **Size:** medium — three commits planned (line 4527–4531).

### one-sum-state-shape

"One sum state" record form. From plan section 9, finding 13, lines
7428–7432; 9.16, lines 7110–7114.

- **What:** The group lookup `resolve_rows` is specialized by the
  record's shape (one or two keys, one or two words after the keys); a
  group with a sum state (flags and five words) always takes the general
  path. Add a specialized shape for "one sum state" (six words) — after
  an A/B measurement says it pays.
- **Why:** In 9.16 `sum(int2)` over 100 groups became 2–3 % slower with
  a cheaper addition (profile: `resolve_rows` 611 samples against 533).
  The same general path already serves every grouping with one sum or
  average of numeric or bigint.
- **Known:** "to be checked by an A/B measurement before a decision: an
  item of its own, not in section 9" (line 7432). The 2–3 % was accepted
  in 9.16.
- **Depends on:** nothing.
- **Capabilities:** hash-table, aggregate, kernel-abi
- **Size:** small.

### hot-code-alignment

Alignment of hot code. From plan 9.2 and 9.12, lines 6717–6721, 6962–6966.

- **What:** Decide whether and how to align hot loops (Rust) and
  functions (C), so that a neutral edit elsewhere does not move a loop
  head across a 64-byte line.
- **Why:** Twice an unchanged loop got slower only by its address: after
  9.2 division and remainder of int64 by a scalar are 16–50 % slower in
  cycles, the target of the backward jump lying in the last 4 bytes of a
  64-byte line; after the cut of `agg.c` `g_sum_int8` is +5 %, and with
  `-falign-functions=64` on both sides it is 1.01.
- **Known:** Both were accepted as they are; "the alignment of code (C
  functions, Rust loops, see the acceptance of 9.2) is a separate
  question" (line 6965–6966). `tessera-bench --disasm` reports the
  offset of loop heads within the 64-byte line, and `tessera-ab` takes
  `--copt` to test with alignment (9.19).
- **Depends on:** nothing.
- **Capabilities:** kernel-abi, tools
- **Size:** the log does not say.

### avx-512

AVX-512 as a third SIMD group, if AVX2 proves not enough. From plan 3.9,
line 214; the review of pull request 45, 2026-10-05.

- **What:** AVX-512 (VL/BW, masks in registers) as a third vector set:
  a third implementation of the primitives of `simd` and a token of its
  own, the kernels unchanged.
- **Why:** The log gives no gain; it only reserves the place.
- **Known:** The maintainer's decision 2026-10-05: only if AVX2 proves
  not good enough. Before it: "later, and only for a particular machine
  where it can be measured". AVX-512 exists on part of the Xeons and on
  Zen 4+, and lowers the frequency on old Xeons (line 212–213). What
  AVX2 showed on an Intel Core i5-1038NG7, an Ice Lake that has
  AVX-512 too: every family opened on it, and on full words of 1024
  rows its kernels take 79 to 93 % fewer cycles than the row path in
  the filters, the comparisons, the cast and the hashes, and those of
  the least and greatest of int8 62 to 83 % fewer on full, half and
  random words. Its limits, which AVX-512
  lifts: 16 registers, so the int8 kernel of the sets spills two masks
  a quarter of a word; no least or greatest of int8 lanes, which the
  kernels make of a compare and a select; the bits of a comparison
  taken by `movemask` rather than written to a mask register. No case
  was found that AVX2 does not serve.
- **Depends on:** a case that AVX2 does not serve.
- **Capabilities:** kernel-abi
- **Size:** the log does not say.

### small-c-leftovers

Small C leftovers of section 9. From plan 9.12, 9.17 and the survey;
lines 6936–6937, 6943, 6661–6662, 7220–7221, 1535–1536.

- **What:** Two small things: `nodes/internal.h` is still an umbrella
  that every `.c` includes, kept "for one release"; the comment of
  `join_many` in the join suite says memory goes over `hash_mem` while
  the output stays within it. The change `spill-crate` merged the three
  copies of `store_value`, as its fix of an expanded value needed one
  copy; the row spill of aggregation and its `RowWriter` are the entry
  `spill-rows-writer`.
- **Why:** One place per pattern; the survey counted these among the
  duplicates (lines 6661–6662).
- **Known:** Checked in the code: 21 files of `nodes/` include
  `internal.h`; the comment still says "the memory goes over it".
- **Also carries:** `generic_fits` has an unreachable INTERNALOID branch
  and counts an internal state as 8 bytes, "a separate trifle, not
  fixed" (plan 4.23, lines 1665–1667).
- **Depends on:** nothing.
- **Capabilities:** spill-format, aggregate, join-hash, runtime-helpers
- **Size:** small.

### projected-batch-pins

Pins of the last projected batch. From plan 4.24 item 17, lines 1778–1779, 1812.

- **What:** `projection_release` does not pass the release on, so the
  page pins of the last batch are held until the end of the scan; and
  add a ceiling of pages per batch by `GetAdditionalPinLimit`.
- **Why:** Verdict of the correctness review: pins do not pile up (a
  batch is 64 rows), so it was marked "later".
- **Known:** "17: later, as written above" (line 1812). Checked in the
  code: `GetAdditionalPinLimit` is not used anywhere.
- **Depends on:** nothing.
- **Capabilities:** scan-heap, batch-format
- **Size:** small.

### documents-after-the-move

The documents once every part has its folder. From the review of pull
request 44, 2026-10-04.

- **What:** When the last part of the system has its folder under
  `openspec/specs/`, rewrite "Where the knowledge is" of
  `CONTRIBUTING.md`, which says that a part without a folder is still
  described in `docs/` and that `docs/` holds the design of the nodes,
  the hash table, the spill and the costs; and turn the links of the
  README and of the guides in `docs/` to the capabilities.
- **Why:** That text describes the move while it lasts and becomes false
  when it ends.
- **Known:** `docs/` keeps the guides for authors of extensions. Each
  capability's pull request moves its own text and leaves a pointer
  behind.
- **Depends on:** the capabilities of every part.
- **Capabilities:** -
- **Size:** small.

### aggregate-states-and-sort-items

The aggregate states and the items of a sort, out of the table's guide.
Left by the change that described the shared build in `hash-table`,
2026-10-09.

- **What:** Describe what `docs/table.md` still holds in the
  capabilities it belongs to: the aggregate states a grouping keeps in a
  payload (`tess_table_accumulate`, `tess_table_accumulate_sums`,
  `tess_table_accumulate_extremes`) in the grouping's, and the items a
  sort makes of records (`tessera/sort.h`) in the sort's. Then delete
  the guide and turn its links (the README, `docs/bridge.md`,
  `docs/node.md`, `docs/nodes.md`, `tessera/table.h`, `tessera/sort.h`)
  to the capabilities.
- **Why:** These calls are C API too, and nothing ties their promises
  to tests; the guide is the last text of the table outside its
  capability.
- **Known:** The design of `hash-table` lists them under "What is not on
  this page".
- **Depends on:** the capabilities of the grouping and of the sort.
- **Capabilities:** aggregate, sort
- **Size:** a part of each of those capabilities' pull requests.

### core-regression-corpus

PostgreSQL's regression suite as a corpus of Tessera's checks. From the
comparison with pg_vexec on 2026-10-09.

- **What:** Two runs of PostgreSQL's own `parallel_schedule`. First,
  the suite passes with its expected files unchanged, with Tessera
  installed, preloaded and off (`tessera.enable = off`), and preloaded
  and on where its plans print nothing of Tessera. Second, a
  differential run: every query of the suite with Tessera on, and in
  `force-mode`, against Tessera off; rows compared as multisets unless
  the query orders them, plans masked, errors and their SQLSTATE
  compared from the server's log. Each known difference is kept as a
  file that must match byte for byte, with its reason beside it; the
  run fails on any other. A CI job runs both.
- **Why:** Tessera's suites and `tessera-crosscheck` test the queries
  their authors thought of. The core's suite holds thousands of queries
  over every type, NULL, collation and error the core promises, with
  their answers. pg_vexec runs it this way and keeps 16 differences a
  session.
- **Known:** pg_vexec reads the SQLSTATEs from the log by
  `log_line_prefix = '%a|%e|'`, masks volatile output by regular
  expressions kept with the differences, and stores no reasons; Tessera
  should. The suite needs its `regress` module built against the same
  server.
- **Depends on:** nothing; `force-mode` widens it.
- **Capabilities:** ci
- **Size:** medium: a runner, a CI job and the review of the first
  differences.

### force-mode

A mode that plans Tessera's nodes wherever they are possible. From the
comparison with pg_vexec on 2026-10-09.

- **What:** A setting under which every planner hook of Tessera keeps
  its path and drops or disables the core's alternatives, so that a
  node of Tessera stands wherever one can; and a debug setting that
  raises an error when a node could have stood and the plan has none.
- **Why:** The suites, `tessera-crosscheck` and `core-regression-corpus`
  check only the nodes the costs chose; with this, every query goes
  through Tessera's nodes where they apply. pg_vexec's `vexec.mode =
  force` and `vexec.debug_require_vector` do so.
- **Known:** A path that only the core has (an index scan for a nearest
  neighbour, say) stays. The setting changes the plans visible from SQL,
  so it is a change with its spec.
- **Depends on:** nothing.
- **Capabilities:** planner-coverage
- **Size:** medium.

### explain-alternatives

EXPLAIN shows the alternatives Tessera weighed. From the comparison
with pg_vexec on 2026-10-09.

- **What:** An option of EXPLAIN, `TESSERA`, that lists for each place
  where Tessera offered a node the cost of its path beside the core's
  it lost or won against, and for each place it could not offer one the
  reason: a join type, a key type, a setting. The planner records them
  through `planner_setup_hook` and `planner_shutdown_hook` into the
  plan's extension state, and `explain_per_plan_hook` prints them only
  with the option.
- **Why:** Today a plan without Tessera's node says nothing of why;
  each such case of the cost models (TPC-H Q5, a pruning join) was found
  by reading code. pg_vexec's `EXPLAIN (VEXEC)` prints "not chosen",
  the two costs and the reason.
- **Known:** pg_vexec caps the records at 256 a query and keeps one a
  join relation, cheapest first; EXPLAIN without the option prints
  nothing, so the expected outputs of every suite stay.
- **Depends on:** nothing.
- **Capabilities:** planner-coverage, cost-model
- **Size:** medium.

### kernel-errors-on-demand

A kernel's error only for the rows a plan needs. From the comparison
with pg_vexec on 2026-10-09.

- **What:** A kernel raises no error: it marks the rows on which the
  function would fail, and goes on. A node raises the error of a marked
  row only when the plan needs that row, by computing it again with the
  core's evaluator, in the order of the rows, so that the SQLSTATE and
  the message are the core's.
- **Why:** `docs/limitations.md` accepts that a data error in a row the
  core's plan never reaches, past a LIMIT or in a row an earlier clause
  removes, can stop a query under Tessera. pg_vexec keeps the core's
  behaviour this way.
- **Known:** It changes the kernels' entry points (a mask of failed rows
  beside the status) and every node that evaluates expressions: a
  change of the C API and of the architecture, the maintainer's call.
- **Depends on:** nothing.
- **Capabilities:** kernel-abi, batch-expressions
- **Size:** large.

### top-n-bound-in-scan

The bound of a top-N sort in the scan below it. From the comparison
with pg_vexec on 2026-10-09.

- **What:** TessSort with a bound hands the scan below it the worst key
  it keeps, and the scan drops a row whose first key is past it before
  it deforms the row's other columns, and before the clauses where
  they cannot fail. For a small bound, the sort may carry only the keys
  and the tuple's id, and fetch the other columns of the rows it
  returns.
- **Why:** `ORDER BY ... LIMIT` over a large table reads and filters
  every row today, though the top-N keeps only the rows past the bound.
  pg_vexec does both.
- **Known:** Ties stay: only a key strictly past the bound drops.
  Measure first, on ClickBench-like `ORDER BY ... LIMIT` queries.
- **Depends on:** nothing.
- **Capabilities:** sort, scan-heap
- **Size:** medium.

### debug-checks

A plan check, random column forms and a corpus of types in the debug
build. From the comparison with pg_vexec on 2026-10-09.

- **What:** Three checks of the assert build. After planning: every
  plan node's id unique, no node of Tessera when Tessera is off. A
  setting with a seed that draws, for each column of each batch, the
  native form or the Datum form, so that one run of the suites goes
  through both paths. And a corpus of a table of every class of type
  Tessera reads, with NULLs at the edges of a mask's word and of a
  batch, over several batches.
- **Why:** Tessera compares the native path with the Datum path only
  where a test of a type does it by hand. pg_vexec checks its plans so
  in its debug build and runs its differential suite with random
  layouts as one of its sessions.
- **Known:** The seed must be printed so that a failure repeats.
- **Depends on:** nothing.
- **Capabilities:** batch-format, planner-coverage
- **Size:** small to medium.

### pmu-on-x86-linux

The counters on x86-64 Linux and on two kinds of cores, on hardware.
Left by the close of `counters-on-x86-and-linux`, 2026-10-25.

- **What:** Run the tests of `tools/pmu` with `PMU_REQUIRE=hardware` on
  an x86-64 Linux machine with a PMU, Intel and AMD, and on a processor
  with two kinds of cores, an Intel of the 12th generation or later or
  an Arm board with big and little cores, bound and not bound to one
  kind. Correct what they show.
- **Why:** The cell perf × AVX2 is not sure to count on hardware: most
  of GitHub's x86-64 runners give no PMU, and a job cannot ask for one
  that does. The choice of the core PMU on two kinds of cores is tested
  only over written sysfs trees.
- **Known:** CI runs the same code of the group on software events on
  x86-64, and real counts on GitHub's Arm runner. An x86-64 runner with
  a PMU, of the image 20261018.96.1, came in 2 of 25 runs read on
  2026-11-04, and the tests that count passed on it. A Google Cloud C4
  machine gives a guest a PMU with `--performance-monitoring-unit`;
  Hyper-V gives one only on Intel and only when asked. The README of
  the crate asks the first user with such a machine to run the tests.
- **Depends on:** such a machine; nothing in code.
- **Capabilities:** tools
- **Size:** small, unless the machine shows a fault.

### pmu-on-crates-io

The crate `pmu` published on crates.io. Left by the close of
`counters-on-x86-and-linux`, 2026-10-25.

- **What:** Publish `tools/pmu` at version 0.1.0, once the maintainer
  decides it: its repository and documentation links, a tag, and the
  first `cargo publish`.
- **Why:** No crate on crates.io counts in the four cells with the same
  meaning in each; the crate was made to stand alone for that.
- **Known:** CI already packs the crate alone (`cargo publish
  --dry-run`), watches its public API on five targets, and builds its
  documentation without warnings. Its license is BSD-2-Clause, its
  least Rust version the workspace's.
- **Depends on:** the maintainer's decision.
- **Capabilities:** tools
- **Size:** small.

### mutants-of-other-crates

The mutants that survive in the crates beside `relhash`. Found by a
run of every mutant of the workspace, at the maintainer's request,
2026-10-27.

- **What:** Run 40518206966 of `.github/workflows/mutants.yml` made
  5389 mutants of every line of the workspace. The 1201 of `relhash`
  were all caught. Elsewhere 353 survived: 297 in `tessera-kernels`
  (the calendar 64, the comparisons and arithmetic of integers 86,
  decimals 23, hashing 19, the sort 19, filters 16), 34 in
  `tessera-capi` (decimals 18, the calendar 14), 21 in `relspill`
  (the packing of a record 15) and 1 in `tessera-core`. The 21 of
  `relspill` are done: the change `spill-crate` caught or listed every
  mutant of the crate (run 43736172864, none missed). Give each a
  Rust test that catches it, or list it in `.cargo/mutants.toml` with
  the reason it is equivalent.
- **Why:** Only Rust tests judge a mutant. Code that only the SQL
  suites reach has no judge, so a fault there shows only through
  PostgreSQL, if at all. A pull request's mutants of its changed lines
  find new gaps, not these old ones.
- **Known:** The run's shards took two and a half to three and a half
  hours. A run by hand for one crate takes the workflow's input
  `package`. Many survivors are likely entry points that only C calls,
  and some will be equivalent.
- **Known, from the review of 2026-11-01:** A reading of every
  survivor at the run's commit 50168777 found 151 equivalent, 85
  compiled out on the Arm runner (the stubs of the bulk paths off
  AArch64, which the x86-64 job of `.cargo/mutants-avx2.toml` should
  judge), 116 missing a test and 1 unsure; 22 of the 91 timeouts were
  survivors whose doctests ran past the limit. The gaps that change
  results: the lanes of the int8 IN list that no test hits; the NULL
  bit of a second column appended by partition; the calendar (leap
  years, quarters, the units Day and Week, `negate`, `extract`);
  `Decimal::round` at scales 2 to 4 and the plain numeric sums; the
  flags of the spill's words. One test closes the first for every
  kernel: for each lane i of a word, a word whose only hit is lane i
  gives bit i alone. Exclusions that name lines drift with edits:
  `cast\.rs:7[34]` covers two of the seven lines of the guard it
  means; the choice of the first word as one function, excluded by
  name, would hold.
- **Depends on:** nothing.
- **Capabilities:** none; tests only.
- **Size:** about three pull requests: `tessera-core` and
  `tessera-capi` in one, `tessera-kernels` by its parts.

### relhash-on-crates-io

The crate `relhash` published on crates.io. Left by the close of
`table-crate`, 2026-10-28.

- **What:** Publish `crates/relhash` at version 0.1.0, once the
  maintainer decides it: a public repository for the links of its
  documentation, a tag, and the first `cargo publish`.
- **Why:** The crate was made to stand alone, free of Tessera, so that
  another engine can take its hash table as it is.
- **Known:** CI packs the crate alone (`cargo publish --dry-run`),
  checks its public API against a snapshot, builds its documentation
  without warnings, and refuses a 32-bit target. Its README is the
  crate's page; its links to the design need the repository public.
  Fuzzing of one to two hours goes before each release
  (`.github/workflows/fuzz.yml`, by hand). `relspill`, which depends on
  `relhash` and is checked the same way, can be published after it;
  the change `spill-crate` left that out, as it left out `relhash`'s.
  So can `relkernels`, which the change `kernels-crate` left out.
- **Depends on:** the maintainer's decision.
- **Capabilities:** relhash
- **Size:** small.

### relkernels-for-tarantool

What the crate `relkernels` lacks for another engine. Left by the close
of `kernels-crate`, 2026-12-17.

- **What:** Four additions, of which the prototype of batch execution in
  the SQL of Tarantool, a database in C, says which it wants:
  - An error in one word without memory, as `relhash`'s, in place of
    `anyhow`.
  - A public loop for a function of one row whose errors are not
    `anyhow`'s, and one that keeps the rows a function accepts.
  - The first among equal decimals as an extreme. Tarantool keeps the
    first, PostgreSQL the last.
  - A sum of int8 over a column of integers; a caller goes through
    `decimal::sum_terms` today.
- **Why:** Each is a gain for another engine alone, so none was made
  before one asked.
- **Known:** The error reaches the signatures of `ColumnReader`, both
  readers of `tessera-capi`, and the classes of errors in
  `tessera-kernels`, some of which meet `ArithmeticError` directly. The
  counters refuse two revisions whose manifests differ, so `anyhow`
  leaves the manifest in a commit of its own. `source::map_rows` is
  public and returns an `anyhow` error; with an error of the crate it
  needs two types, the function's and the call's, since with one the
  functions of `float` and `calendar` do not compile. The loop that
  keeps rows is private in `float` and turns its arguments into `f64`.
  The rule "No cost to Tessera" of the crate's contract holds for each.
- **Depends on:** the prototype in Tarantool, outside this repository.
- **Capabilities:** relkernels
- **Size:** small each; the error is the largest.

### weekly-mutants

Every mutant of the workspace, every week. From the review of
2026-11-01; the checks of every night it named run since 2026-11-25
(`.github/workflows/nightly.yml`).

- **What:** A run on a schedule, every week, of every mutant of the
  workspace, failing on a survivor that `.cargo/mutants.toml` does not
  list.
- **Why:** The full mutant run starts only by hand, so code that no
  pull request changes is never judged again.
- **Known:** `relhash` keeps its zero survivors by a list that decides
  (2c8ec60c). A shard of the full mutant run took two and a half to
  three and a half hours. Taken now, the run would fail every week on
  the 353 survivors outside `relhash`; on 2026-11-25 the maintainer put
  it after them.
- **Depends on:** `mutants-of-other-crates`.
- **Capabilities:** ci
- **Size:** small.

### capi-fuzz

A fuzz target of the arguments of `tessera-capi`'s entry points. From
the review of 2026-11-01, the half of its entry `capi-miri-and-fuzz`
that Miri left.

- **What:** A fuzz target, like `relhash`'s `arguments`, calls every
  entry point with any arguments over real buffers the fuzzer sizes: a
  wrong `struct_size`, row counts that disagree between a column and
  its masks, null pointers, codes out of range. Each call returns a
  code, never a panic, and leaves its outputs as its documentation
  says.
- **Why:** The entry points hold most of the crate's unsafe code:
  `c/decimal.rs`, `c/spill.rs`, `c/calendar.rs`, `c/int.rs`,
  `c/text.rs`, `c/sort.rs`, `c/table.rs`. Miri judges the arguments
  their tests give; a wrong size or count no test thought of reaches a
  slice made from a C pointer only through such a target.
- **Known:** Miri runs every test target of the crate with recursive
  validation in CI's job `miri-capi`, and a result returned through a
  plain pointer is written whole through it. No Rust test calls
  `tess_table_split`, `tess_sort_top_candidates` or
  `tess_sort_key_lanes`, and `tess_table_combine` gets its results set:
  the target is the first to hand them unset. Random pointers are not
  fuzzed: a false length is the caller's undefined behavior, not a
  fault of a kernel. A Datum of a type passed by reference is a
  pointer, so the target builds real varlenas for numeric and text.
  The entries of the spill's machines are fuzzed in `relspill`'s own
  targets, over the crate's API.
- **Depends on:** nothing.
- **Capabilities:** kernel-abi
- **Size:** medium.

### golden-corpus

The answers of PostgreSQL's functions as the kernels' oracle. From the
review of 2026-11-01.

- **What:** A tool on `tools/tessera-pgtool`, which already starts a
  cluster, runs PostgreSQL's own functions over values drawn at the
  edges and writes lines of function, arguments, and result or
  SQLSTATE into test files of `tessera-kernels`. Rust tests read them
  and run the kernels on the same values. The files are made again
  when `.github/postgres.env` moves. First families: the calendar
  (`date_trunc` of every unit, `extract` of every field, months across
  month ends and leap years, dates BC, infinities), decimals (`round`
  and casts to integers at every scale 0 to 18, sums near 10^18),
  integer arithmetic at the limits of each type, text (`bpchar`
  comparison, `substr` with zero and negative lengths), floats.
- **Why:** Only Rust tests judge a mutant, and the kernels' semantics
  are the core's. Today the oracle is an SQL suite, which judges no
  mutant, or a reference in Rust that repeats the code it checks: the
  calendar's property test of intervals calls the same `days_in_month`
  and `is_leap` it checks. A corpus puts the core in the loop with no
  PostgreSQL in the test.
- **Known:** A reading of the survivors found 54 of the calendar's 64
  missing a test. A file stays small, a few thousand lines a family.
  `timestamptz` needs a zone, so it stays with the SQL suites and
  `crosscheck-draws`. The "Not placed" item of one test over every
  entry of the function registry is the same idea on the C side; it
  kills no Rust mutant.
- **Depends on:** nothing.
- **Capabilities:** batch-functions, tools
- **Size:** medium: the tool, then a pull request a family.

### zone-rules-in-rust

The rules of local time of a zone in Rust, as fast as the C code. From
the change `int2-and-date-bounds-in-rust`, which tried them and left
them out.

- **What:** The rules of `kernels/date.c` that read a `timestamptz` in
  the session's zone move to `tessera-kernels`: the cache of 32 spans
  of the zone's offset and 1024 local midnights, an instant's local
  time, a day's local midnight, how `date_trunc` turns a truncated
  local time back into an instant, and the casts between `date` and
  `timestamptz`. Property tests over random model zones hold them to a
  reference, as the attempt's tests did.
- **Why:** These rules decide the answers around the changes of summer
  time, and only hand-written SQL suites judge them
  (`crosscheck-draws`); in Rust a model test reaches every rule, and a
  mutant of it meets a Rust test.
- **Known:** The attempt is on the branch `zone-rules-in-rust-rounds`.
  Rust never called PostgreSQL there: a call answered what the cache
  knew and returned the rest as questions, sorted; C asked the time
  zone library and called again with the answers. Against the C code
  (docs/benchmarks/2026-11-02-int2-and-date-bounds) the cases of the
  family `win` ran 1.68 (`tstz_cast`), 1.78 (`tstz_trunc`) and 2.47
  (`tstz_spans`) times as long by the median, and `tstz_spans` longer
  than PostgreSQL without Tessera. The profiles put the time in the
  work around each row, not in PostgreSQL: a row the cache lacks goes
  through Rust twice and through C once, where the C code takes it
  once; a binary search of the answers changed nothing. The way left
  is one pass: C gives Rust a function that answers a question, and
  Rust calls it at a miss. An error of PostgreSQL must not unwind
  through Rust's frames, so the function either runs the library
  under `PG_TRY`, at a cost at each miss, or relies on
  `pg_next_dst_boundary`, `DetermineTimeZoneOffset` and `pg_localtime`
  raising none. The maintainer decides which; the cases `tstz_*` of
  `win` decide whether it is fast enough.
- **Depends on:** nothing.
- **Capabilities:** batch-functions, kernel-abi
- **Size:** one or two pull requests.

### contracts-of-the-c-path

Contracts of `tessera-capi` and `tessera-kernels`, with no memory
taken. From the review of 2026-11-01.

- **What:** A `contract.md` for each crate, as `relhash` has, with rules
  checked in CI: Rust never calls PostgreSQL (no `extern "C" {` import
  and no `extern "C-unwind"` under `crates/`); every entry point runs
  under the guard that catches a panic, but a listed few that only
  give a layout; every slice made from a C pointer is made in one
  module, with a `// trust:` mark; no call over C memory takes memory,
  also when it fails; an error is a closed enum with a static text,
  written into the status without an allocation, and its SQLSTATE
  comes from a `match` the compiler checks.
- **Why:** When Rust's allocator fails the process aborts, and
  PostgreSQL restarts every backend of the cluster; PostgreSQL's own
  allocator raises an ERROR. Today an error is an `anyhow` value made
  with `format!` at the moment memory may be short, and `classify`
  finds its kind by downcasting, so a type it forgets becomes XX000
  without a warning. Slices from C pointers are made in many files:
  `c/spill.rs` 15, `c/table.rs` 5, `c/decimal.rs` 4, besides the
  readers of arguments.
- **Known:** Two documents disagree. The guard says an entry point
  writes its outputs at its end, so nothing is written on failure
  (`c/status.rs`); the kernels say an error does not roll back the
  words already done (`relkernels/src/lib.rs`). Each entry point
  must say which holds. `loom`, `phases` and `shared_spill`, which
  allowed unsafe code beside the two modules the kernels' root names,
  moved to `relspill`, which forbids it; `relspill` has these rules in
  its contract already.
- **Depends on:** nothing.
- **Capabilities:** kernel-abi, batch-functions
- **Size:** medium: mechanical over many files.

### rust-memory-quota

A quota of the memory Rust holds in a process, by a setting. Asked by
the maintainer on 2026-12-02, when `regexp-replace-batch` kept compiled
patterns in Rust's memory.

- **What:** A global allocator in each library of Rust that Tessera
  links, `libtessera_capi` and `libtessera_parquet`, that wraps the
  system's allocator and counts the bytes Rust holds in the process; a
  setting of the quota, which a reload of the configuration changes
  through its hook; the parts that keep memory past a call check the
  count against the quota before they allocate: the cache of compiled
  regular expressions, bounded by a constant of 64 MiB until then,
  leaves a new pattern to the core's function, and
  the Parquet reader's cache of footers drops its oldest; the count
  shown for the process.
- **Why:** Rust's memory is outside PostgreSQL's memory contexts:
  `pg_backend_memory_contexts` does not show it, and no setting bounds
  it. The cache of regexp-functions holds up to 64 MiB a process, the
  footers' cache up to 1 000 files, and the writer of `COPY` to
  Parquet about 200 MiB a statement, where a failed allocation aborts
  the backend and restarts the cluster's backends.
- **Known:** The allocator only counts: a null from it aborts the
  process, by Rust's rule for its collections, so the quota is checked
  by the parts before the work that allocates. The count is atomic, as
  Rust's allocator must serve any thread. PostgreSQL's `palloc` is not
  used under it: it serves one thread, and an object of Rust could
  outlive the context it came from. Each library has an allocator of
  its own.
- **Depends on:** nothing; it bounds the cache of regexp-functions,
  and meets `contracts-of-the-c-path`.
- **Capabilities:** parquet-fdw, parquet-copy, regexp-functions
- **Size:** one pull request.

### bounded-rust-calls

Rust calls bounded in time. From the review of 2026-11-01.

- **What:** List each entry point whose work is not bounded by its
  batch or its chunk, and give it a budget of steps, as
  `tess_table_probe` has, or measure its worst time at the largest
  `work_mem`. Found so far: `tess_sort`, which sorts every item held in
  memory in one call, and `tess_table_regrow`, which rebuilds the
  whole index.
- **Why:** C checks for interrupts between Rust calls, so a cancel
  waits for a long call to end.
- **Known:** The wait has not been measured. Each new machine
  (`join-output-machine`, `grouping-phases-machine`) states the most
  work it does before it returns.
- **Depends on:** nothing.
- **Capabilities:** sort, hash-table
- **Size:** small to medium.

### crosscheck-draws

What the random queries never draw. From the review of 2026-11-01; it
takes the "Not placed" item on subqueries in FROM (plan 9.8, lines
6823–6824).

- **What:** The generator of `tessera-crosscheck` draws, in this order:
  `timestamptz` columns under `SET TimeZone` to a zone with summer
  time, `date_trunc` and `extract` of every unit and field, intervals
  of months and days, `float4`; a correlated subquery whose inner side
  is a Tessera node, so that it rescans; subqueries in FROM; a scroll
  cursor fetched backward; a query run as `PREPARE` and several
  `EXECUTE`s under `plan_cache_mode = force_generic_plan`, its
  constants turned into parameters with new values at each `EXECUTE`,
  with a count of the queries in which a node of Tessera took a
  parameter. A strict mode for kernels fixes the order of
  evaluation, compares the SQLSTATE, and compares the order of rows
  where it is total. The runner keeps the SQL of a finding, not only
  its seed. Its record of which node ran and how, and the failure of a
  night that never ran one of its list, `sanitizer-reach` made; a
  rescan is not in the list, since 3000 queries rescan a node of
  Tessera two to six times at most, and the correlated subquery above
  would put it there.
- **Why:** It draws none of these today. The calendar holds the most
  surviving mutants, and the time-zone caches of `kernels/date.c` are
  judged only by hand-written suites. Faults of rescans (f26ce59d) and
  of the direction of a scan (2f3c00f3, 8948fbfc) were found by other
  means. A run that reached no spill says nothing of spills, yet passes:
  the runner counts only the queries whose plan has a node of Tessera.
  S3R counts a run in which no operation met a fault as failed, and
  pgrust makes the parts of the grammar a run never drew visible
  (both read on 2026-11-25). A parameter reaches the clauses a source
  checks and the aggregate's refusal to fold an argument that holds
  one, and only hand-written suites draw one; pg_cpjit describes a
  random test that runs each query as `PREPARE` and six `EXECUTE`s and
  fails a run that never took the cached path (read on 2026-12-06).
- **Known:** The broad mode accepts two different errors on purpose;
  `kernel-errors-on-demand` is why.
- **Depends on:** nothing.
- **Capabilities:** tools
- **Size:** two pull requests.

### condition-logic-test

A random test of the logic of conditions. From the review of
2026-11-01.

- **What:** A test of the C test module draws trees of AND, OR, NOT,
  IS [NOT] NULL, IS [NOT] TRUE, FALSE or UNKNOWN, ANY and ALL, four to
  six levels deep, over columns with NULLs at the edges of a word. It
  evaluates each tree with the batch evaluator and with a three-valued
  evaluator a row at a time, compares the masks of true and of
  unknown, and checks that no leaf ran on a row its left side had
  already decided.
- **Why:** The logic of conditions stays in C (see "Decided against"):
  it is lazy, and its leaves may raise. `test/tessera_expr_test.c`
  draws no random trees, and the random queries nest two levels.
- **Depends on:** nothing.
- **Capabilities:** batch-expressions
- **Size:** one pull request.

### join-output-machine

The join's rounds and tails as a Rust machine. From the review of
2026-11-01.

- **What:** The decisions of `TessHashJoin` once a batch is probed, in
  `nodes/hashjoin_pairs.c`: the next record of each row, the LEFT
  join's NULL round, compact batches, SEMI and ANTI over rounds of
  residual clauses, the tails of RIGHT and FULL. They become a state
  machine in Rust that C steps once a round or a batch of a tail. C
  keeps the residual clauses, the child node, the copies of values
  and the interrupts, as actions the machine asks for.
- **Why:** The join's semantics for every join type in one place, which
  a property test compares with a nested-loop join without
  PostgreSQL. Faults of this logic: an ANTI join published rows with
  other rows' inner values, `count(b.v)` 600 instead of 0, found by the
  crosscheck (f8c24e52); in a shared RIGHT or FULL join a participant
  that stopped while it probed left pairs unmarked, and the last one
  returned their inner rows as rows without a pair (501119a7).
- **Known:** About 450 lines decide; the rest copies values and calls
  PostgreSQL. The machine of the join's spill, `relspill::join`, is
  built; whether it can take the rounds in memory as a level with no
  partitions on disk, so that the tails are decided in one place, is
  the first thing to check. One call a
  round of up to 64 rows; check by the disassembly and the join
  family. It changes the C API of the nodes.
- **Depends on:** nothing: the machine of the join's spill is done
  (`spill-crate`, closed).
- **Capabilities:** join-hash
- **Size:** medium: three pull requests, the model, the machine and the
  node.

### randomized-allocations

palloc's chunks filled with changing bytes in CI's assert build. What
`unwritten-bytes` left undone, from the review of 2026-11-01.

- **What:** PostgreSQL built with `RANDOMIZE_ALLOCATED_MEMORY` in the
  jobs that run the suites with assertions: palloc fills each chunk it
  hands out with bytes that change from one chunk to the next.
- **Why:** Memcheck reports a byte nothing wrote only in the suites its
  job runs, and only where a branch or a system call takes it. A result
  made of such a byte, a key hashed or words compared, then differs
  from run to run, in every suite and on every core.
- **Known:** the fill writes every chunk palloc hands out, as the
  assert build already writes every chunk it frees.
- **Depends on:** nothing.
- **Capabilities:** ci
- **Size:** one pull request.

### linux-arm64-ci

PostgreSQL on Linux AArch64 in CI. From the review of 2026-11-01.

- **What:** The PostgreSQL jobs, the suites against PostgreSQL 18, 19
  and master with the release and the debug kernels, also on Linux
  AArch64, beside Linux x86-64 and macOS arm64.
- **Why:** In CI the NEON paths meet PostgreSQL on Linux only in the
  first run of the sanitizers, against the pinned master with the
  release kernels; the other versions and the debug kernels meet them
  only on macOS. The mutants job runs on Linux Arm but loads no
  PostgreSQL.
- **Known:** GitHub's `ubuntu-24.04-arm` runner, which the mutants job
  uses, serves.
- **Depends on:** nothing.
- **Capabilities:** ci
- **Size:** small.

### grouping-phases-machine

The grouping's phases as a Rust machine. From the review of
2026-11-01.

- **What:** The decisions of the grouping become a Rust machine, as in
  `join-output-machine`: which path a row takes (numbers of the
  dictionary, a probe only for the right side of INTERSECT or EXCEPT,
  a frozen table, the replay of spilled rows), when the table regrows,
  when the groups are drained. The key dictionary and the generic
  aggregates stay in C.
- **Why:** The phases checked against a plain grouping in memory, the
  model `spill-crate` wrote for its grouping. Faults: the mask of new
  groups filled whole by each call, so a generic aggregate read a
  float8 as an array (b742ebb7); groups given out twice when an index
  regrew in the middle of a merged chunk (ca8792b8).
- **Known:** Less gain than the join's machine: fewer faults here.
- **Depends on:** nothing: the machine of the grouping's spill is done
  (`spill-crate`, closed).
- **Capabilities:** aggregate
- **Size:** medium: two or three pull requests.

### float-aggregate-transitions

The float transitions of the generic aggregates in Rust. Left by the
close of `float-kernels-in-rust`, 2026-11-01.

- **What:** `fast_float_advance` in `nodes/agg_generic.c` computes the
  states of the float aggregates (sums, averages, extremes and the
  Youngs-Cramer variances of float4 and float8) a row at a time, in C,
  with the core's checks. It moves to Rust over the rules of
  `tessera_kernels::float`, a call over a batch of rows and of states
  rather than a call a row.
- **Why:** It is the last float arithmetic in C; only the SQL suites
  judge it, as they judged the float kernels before they moved.
- **Known:** The core's order of additions stays (see "Decided
  against"), and so do its rounding of a float4 sum after each step and
  the checks inside the variance's steps. The state is allocated in C;
  a grouped aggregate needs the states of a batch's groups by
  reference.
- **Depends on:** nothing.
- **Capabilities:** aggregate, batch-functions
- **Size:** medium: two or three pull requests.

### kernel-proofs-against-c

Kani proofs of the kernels against PostgreSQL's own C. From a reading
of pgrust on 2026-11-25.

- **What:** A proof gives the same symbolic inputs to a function of a
  kernel and to the function of PostgreSQL it ports, and proves their
  outputs equal for every input within its bounds. The C is copied
  from the commit `.github/postgres.env` pins, its logic unchanged, and
  Kani links it with `-Z c-ffi --c-lib <file>`. The proofs live in the
  crate beside its other proofs and reach the functions of one value,
  below the entries of a column. First: the hashes (`murmurhash32`,
  `hash_combine`, the fold of `hashint8`), the integer arithmetic of
  each width with its errors, the digits of decimals, the arithmetic of
  dates. Each family keeps a proof that must fail
  (`#[kani::should_panic]`), so that a rig which links no C cannot
  pass. A list names each ported function as proved, with its bounds,
  tested, or neither.
- **Why:** The kernels' proofs compare them with a reference in Rust
  written by hand, which repeats the reading of the core it checks.
  pgrust proved 1,086 of PostgreSQL's functions so and found eight
  faults of its port and four of PostgreSQL.
- **Known:** A probe on 2026-11-25, with Kani 0.68 on Apple silicon,
  proved `murmurhash32` and `hash_combine` equal to the C of
  `common/hashfn.h`, in 23 s and 0.03 s. With one constant of the C
  changed the proof failed, and the control that must fail did. A
  proof of `int4div` through `int32::arith_scalar` did not compile: a
  path that builds an `anyhow` error panics Kani 0.68
  (`docs/kernels.md`), hence the functions of one value. The C needs
  shims of `ereport` and of the arguments of fmgr; a shim replaces
  plumbing, never logic. A proof finds an error of the port, not a
  fault the port copied. Divisors prepared by a multiplier time out at
  every width. A proof of Kani kills no mutant, so `golden-corpus`
  stays the oracle of the Rust tests.
- **Depends on:** nothing.
- **Capabilities:** kernel-abi, ci
- **Size:** one pull request for the rig and the hashes, then one a
  family.

### checks-with-teeth

The random queries and the suites tried on planted faults. From a
reading of pgrust and of S3R on 2026-11-25.

- **What:** A setting of the assert build plants one fault of a list:
  a NULL row taken as false by a filter, the last row of a word left
  out of a sum, a batch lost in a round of a spill, a chunk read twice
  by a participant that attached late. A CI job runs, for each fault,
  `tessera-crosscheck` and the suite of its part with the fault
  planted, and fails when nothing finds it.
- **Why:** Only Rust tests judge a mutant. Nothing judges the random
  queries and the SQL suites, and a check that always passes proves
  nothing. pgrust tries its oracles on a planted wrong server that
  must be caught (`--test-null-bug`). S3R plants known faults, and in
  each layer of its tests turns off the mechanism that layer watches.
- **Known:** The faults stay out of a release build. Kani's covers
  already fail a proof whose case no value reaches.
- **Depends on:** nothing.
- **Capabilities:** tools, ci
- **Size:** one pull request for the setting and two faults, then a
  fault a pull request.

### phase-injection-points

Injection points at the boundaries of the parallel phases, held by
tests. From a reading of S3R on 2026-11-25.

- **What:** An injection point at each boundary between the phases of
  the shared hash table (a participant's attach and detach, the build,
  each round of its spill, the probe), of the shared spill, and of the
  children of a set operation that workers share. A test holds a
  participant at a boundary with the action `wait` of the module
  `injection_points` and lets it go with `injection_points_wakeup`, so
  that a race is a case with a name. The order that `pg_sleep` sets in
  `test/sql/union.sql` becomes such a case. The part's contract gains
  a rule: each boundary of a phase has its point, checked by a script
  that lists the phases and the points.
- **Why:** The late participant that cleared the chunks of values
  (pull request 3) was found by four suites run at once under load. A
  test that orders processes by sleeping measures the sleep: on a slow
  build, under the sanitizers, the order changes, and the test passes
  having checked another order. S3R keeps 160 named points, and its CI
  refuses a boundary between the steps of an operation without one.
- **Known:** Seven points exist: two in `runtime/spill.c`, one at the
  turn of a spill's loop, where a test marks a cancel pending, and four
  in the Parquet reader. None stands at a boundary of a parallel
  phase. PostgreSQL compiles them only with
  `--enable-injection-points`, which the build of CI has. A
  `statement_timeout` that turns a hang into a failure is a guard, not
  a wait, and stays.
- **Depends on:** nothing.
- **Capabilities:** hash-table, relspill, ci
- **Size:** two pull requests: the hash table, then the rest.

### shared-state-in-designs

The four answers of a design that changes state shared by processes.
From a reading of S3R on 2026-11-25.

- **What:** A rule in `openspec/config.yaml`, which every agent reads
  with the instructions of a design: a change that touches state the
  processes of a plan share (its dynamic shared memory, the shared
  spill's files), or state kept on disk, answers four questions in its
  design. What lies in shared memory and on disk after each phase. Who
  finishes or undoes the work of a participant that stopped, and by
  which record. What happens on an error, a cancel or the death of a
  worker at each boundary. In what state everything is once all
  participants are done: files freed, segments detached, nobody
  waiting.
- **Why:** Faults of this kind were found late and by other means: the
  late participant (pull request 3), the loops a cancel did not end
  (e4586795). S3R puts the same four questions, asked of state in
  several shards, into every agent's context.
- **Depends on:** nothing.
- **Capabilities:** -
- **Size:** small.

### invariant-holders-review

A review that names the code keeping each requirement. From a reading
of S3R on 2026-11-25.

- **What:** A procedure of `agent review` for the contracts. A reviewer
  that may not edit lists, for each requirement of a spec the change
  touches and each rule of a contract it touches, the function that
  keeps it and the test that shows it. A requirement without a holder
  is a finding.
- **Why:** A promise whose holder a change removed passes a review
  that reads only the diff. S3R's reviewer works so, and may not
  change the code it reads.
- **Depends on:** nothing.
- **Capabilities:** -
- **Size:** small.

### ao-reader-clauses-and-runs

The reader of append-only blocks under a scan's clauses and over blocks
with NULLs, RLE or delta. From the comparison with pg_vexec on
2026-12-06.

- **What:** Two steps of the reader of append-only blocks that the
  Greengage port built (`nodes/ao_reader.c`).
  First, the reader reads its blocks when the scan has clauses:
  Tessera's filter runs over the reader's batches, in place of the
  core's scan with the clauses under TessPack. Second, a block of
  `ao_column` with NULLs, RLE or delta encoding is decoded a batch at a
  time, as a block of fixed-width values without them is today.
- **Why:** The reader stands aside
  whenever the scan has a clause: `nodes/pack.c` refuses a path with
  `baserestrictinfo` and a plan with a `qual`. A query with a `WHERE`
  over an append-only table then reads its rows one at a time through
  the core's scan, and TessPack copies them into batches; the probe of
  the port in pull request 110 measured such a filter at 1.10 to 1.28
  of the core's time. A block with NULLs, RLE or delta goes through two
  calls of the core for each value, `datumstreamread_advance` and
  `datumstreamread_get` (`nodes/ao_reader.c`). pg_vexec reads blocks
  of `ao_column` of up to 16 384 rows, a fixed-width column without
  NULLs as a slice of the decompressed buffer, and passes its scan's
  clauses to its sources.
- **Known:** pg_vexec's reader of `ao_column` lives in its port of
  Cloudberry, not in the pg_vexec repository, and was not read. The
  runs of RLE need primitives of the fork, as the port's later step
  "RLE runs as input to kernels" says. A column of 8 bytes without
  NULLs could be handed as a pointer into the block, as
  `get_datum_column` already returns one; it saves a copy of 512 bytes
  a batch, too little to come first.
- **Depends on:** nothing.
- **Capabilities:** greengage, pack, batch-expressions
- **Size:** medium: a pull request for each step.

### parquet-dynamic-filters

Groups of rows of a Parquet file skipped by a hash join's keys and a
top-N's bound. From the comparison with pg_vexec on 2026-12-06.

- **What:** Two filters a parent hands the Parquet source while the
  query runs, which the source checks against the footer's statistics
  of each group of rows, as it checks its clauses today, and against
  each page's bounds once `parquet-page-index` reads them:
  - A hash join, once its table is built, hands the scan of its outer
    side the least and the greatest of its keys, and the keys
    themselves where they are few. A group none of whose rows can meet
    a key is skipped.
  - A TessSort with a bound hands the scan below it the first key of
    the worst row it keeps, again each time that row changes. A group
    whose least first key is past it is skipped.
    - The scan reads the groups in the order of their bounds, the best
      first, so that the sort's bound tightens early and more of the
      groups left are skipped.
    - In a group it reads, the scan checks the first key of each row,
      and drops a row past the bound before it decodes the columns it
      reads for its output alone.

  `EXPLAIN (ANALYZE)` counts the groups each filter skipped.
- **Why:** A hash join's key filter today is a Bloom filter of `int4`
  and `int8` keys checked row by row (capability `key-filter`), and
  the Parquet source takes no key filter at all.
  `top-n-bound-in-scan` brings the bound to the heap scan only; this
  is its Parquet side, where a whole group can go unread. pg_vexec
  hands its sources both (`set_keys` and `set_join_keys` of
  `vexec_source.h`), and DuckDB and DataFusion call them dynamic
  filters. The ClickBench entry's goal is Tessera no slower than
  pg_duckdb.
- **Known:** The top-N's side was counted on 2026-12-17 on ClickBench,
  ten of its hundred files, 10 M rows in 28 groups, in one process. The
  last bound, written into the query as a clause, skips in each of three
  queries 20 groups by the footers, and the rows past it in the other 8:

  - Q24, `SELECT *` by `EventTime`: 2.66 G cycles before, 0.51 after;
  - Q25, by `EventTime`: 0.79 before, 0.15 after;
  - Q27, by `EventTime` and `SearchPhrase`: 1.28 before, 0.15 after.

  This is the most the two checks can give without the page index, for a
  sort finds its bound as it reads, and has none until it holds as many
  rows as it returns. With the bound as it tightens, a model over the
  same groups reads 10 of them in the file's order and 8 with the best
  first; for Q24 ordered descending, 23 and 7. Q26, ordered by
  `SearchPhrase`, gained nothing: the source takes no `<=` of `text`, so
  the bound was checked above it, and no group was skipped. The join's
  side is not measured. A row whose key is NULL, and a group that has
  one, stays where NULLs sort first. A join's range helps where the file
  is clustered by the outer key. A key equal to the bound stays: later
  keys decide it. pg_vexec sets the bound only once the sort holds 2N+1
  rows, when tuplesort turns to its bounded heap. The change
  `agg-count-floor` adds a way for TessSort's bound to reach its child,
  handed before every read of the child, after a rescan too; this entry
  takes that way, not a second one. A key that is an expression, or
  whose type the footer does not order as the join compares it, gets no
  range.
- **Depends on:** `agg-count-floor`, for the bound's way to the child;
  `parquet-page-index`, for the pages.
- **Capabilities:** parquet-fdw, key-filter, join-hash, sort
- **Size:** an OpenSpec change: behavior seen in `EXPLAIN`, the C API
  of the key filter, and a measurement plan.

## Not placed: the maintainer decides

Remarks of finished plan items that the plan neither closes nor
schedules, and findings of closed changes without a decision. Each
becomes an entry, joins one, or is dropped.

- **The gate's refusals by the measure pass 90 ms**
  (`regexp-constraints`). A timed run of the gate
  `the_classes_of_unicode` on 2026-12-09 found 38, 37 and 36 cases past
  90 ms under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, none with
  a constraint; under `pg_c_utf8` the code before the change's anchors
  had the same 38, the branch taking 0.975 to 0.991 of their times; a
  later run, with the bounds, found 37, 39 and 38
  (`docs/benchmarks/2026-12-10-regexp-constraints/gate/`). They are
  the refusals by the measure of `\w{1,10}$` to
  `\w{1,12}$` and their kin, up to 162 ms, and the refusals of
  `[^[:alpha:]]{1,4}` and `[^[:alnum:]]{1,4}` once shrunk, 90 to 97 ms.
  The calibration of `regexp-class-escapes` left no case past 90 ms on
  a quiet machine; this run's load was about 5, and it may have run on
  the slower cores. A refusal by the measure comes before any
  automaton, so 150 ms for one is a question of its own. Suggested:
  time the gate again on a quiet machine on the fastest cores, and if
  the cases stay past 90 ms, find where such a refusal spends its time.
- **The lowered limit of one allocation tested by one function**
  (`regexp-constraints`). The review of regexp-functions' rule "The
  crate computes a taken pattern" found every condition that sends a
  taken pattern's rows to the core named, and one gap that does not
  fail the rule: the rows of a word's results past one allocation,
  which the core's function computes from the call that brings them
  past it, are reached only for `regexp_replace(text, text, text)` over
  strings in place, by `regexp_word_budget` of
  `tessera_test_kernels_module_regexp_budget()`, which lowers the limit;
  not for the find from a start, nor for a value unpacked as a column of
  one row. Suggested: the same lowered limit for a form with a start and
  for a compressed value, in that test.

- **The filter of keys met twice asks memory for one line of its two**
  (`agg-count-floor`). A unit is two blocks of 64 bytes; the asks of a
  batch fetch the line of the first block. An add of a hash already
  met reads the first and writes the second, and a probe reads the
  second first, which was not asked for, on a machine whose lines are
  64 bytes. On the M5 Pro, whose lines are 128 bytes, the two blocks of
  a unit share a line where the filter is aligned to 128. The probe is
  a fifth of Q33's time. Suggested: count the probe with both lines
  asked, or the filter aligned to 128, on the Intel Mac and the M5 Pro.

- **The crosscheck compares few calls of classes with the crate's**
  (`regexp-class-escapes`). Of the calls of classes the crosscheck
  draws, about one in eight reaches the crate in the comparison: a
  count of the crate's rows a call, over two seeds of 2000 queries,
  found 2 and 4 filters, 12 and 12 matches and 12 and 13 replacements
  compared, and most pairs of a use and a collation none. The others
  go to the core. The planner folds some as constants or refuses them;
  some are arguments of the core's nodes, as an aggregate's; some are
  in a node of Tessera but not the crate's: over `tiny`, whose few
  rows the core's function computes before the crate compiles, under a
  parent that is no batch function, as `(t0.t || 'a%b') ~ '\D'`, over
  no rows, or with the flags `gx`. And a query compared without its
  order runs as `SELECT array_agg(q::text ORDER BY q::text) FROM
  (query) q`, whose subquery the planner pulls up, so that every match
  and replacement of its select list is part of `q::text`, the core's;
  `OFFSET 0` in the subquery raised the crate's calls a little. The
  report of what ran counts the nodes of the query without the
  wrapper, so it does not show what the comparison ran. Suggested: a
  count of the crate's rows a run compared, in the tool's report, and
  a wrapper that keeps the select list in Tessera's step, weighed
  against what it changes in every drawn plan.
- **Patterns of Unicode's classes of letters left to the core by the
  crate's bounds and its measure** (`regexp-class-escapes`). Under the
  classes of the builtin provider and of ICU, the crate refuses the
  e-mail `(\w+)@(\w+)\.(\w+)` and four fields of `\w+` with their
  groups, by the bounds of their automata, and bounded repetitions of a
  class of letters past a few, as `\w{1,5}` and `[^[:alnum:]]{1,4}` by
  their automata and `\w{1,6}$` before any automaton by the measure of
  a pattern that names a class, whose setting keeps every compiling and
  refusal within some 90 ms (the gate of the crate's tests,
  `crates/pg-regex/tests/support/gate.rs`, pins each).
  Their rows are the core's function's, a row at a time; under the C
  character type the crate takes them all. Shrinking every backward
  automaton took most of them, but refused others past the tenth of a
  second, up to 165 ms. Suggested: count how often queries meet them
  before a way is sought, such as automata built in parts or a larger
  bound of building for a pattern of one class.
- **Collating elements, equivalence classes and a `[` as a plain
  member of a bracket expression** (`regexp-class-escapes`). `[[.a.]]`,
  `[[=a=]]` and a `[` that opens nothing inside a bracket expression,
  as `[a[b]`, are refused by the crate, so the core's function computes
  their rows, and no entry takes them; `regexp-brackets-and-escapes`
  takes the other escapes inside a bracket expression. Suggested: join
  them to that entry if a query meets them, or drop them.
- **A pattern of Unicode's classes compiles for some ten times the
  core's rows it waits for** (`regexp-class-escapes`). The crate
  compiles a pattern after the core's function has computed 1 024 of
  its rows, the default of `tessera.regexp_compile_rows`, so that a
  compiling is paid only by a pattern that has already cost the core
  about as much. The piece `^(\w+)://(?:www\.)?[^/]+/(\w+)` under
  `pg_c_utf8` took some 100.1 M cycles to compile and 28.2 M to probe
  `alnum` first, where its first 1 024 rows cost the core's function
  some 9.6 M; under `C` it compiles in 0.60 M. So a pattern of a class
  of letters under Unicode's classes, used on a few thousand rows, pays
  more than the core would, some 30 ms at most, once each time it
  enters the cache (`docs/benchmarks/2026-12-08-regexp-class-escapes`).
  Suggested: a count of queries of a few thousand rows with such a
  pattern, then a way such as a count of rows that grows with a
  pattern's classes, or `regexp-class-sets-cache` for the probe's part.
- **Matching without regard to case, and the classes of a collation,
  under ICU on PostgreSQL 18 left to the core**
  (`regexp-case-insensitive`, `regexp-class-escapes`). PostgreSQL 18
  keeps its mapping of one character and its test of one character's
  class static in `regc_pg_locale.c`. Tessera copies its strategies for
  the C character type, the builtin provider and libc, but ICU's,
  `u_tolower` and `u_toupper`, `u_isdigit` and their siblings, need ICU
  linked into the kernels' module, which string-bytes' rule "No
  collation library of Tessera's own" forbids. So on 18 every row of
  `~*`, `!~*` and the flag `i` under a collation of ICU is the core's
  function's, a row at a time, through the step's call frame, as the
  maintainer chose on 2026-12-05, and so is every row of a pattern that
  names a class of the collation, as `\d` or `[[:alpha:]]`, as he
  confirmed for the classes on 2026-12-06: the step gives no class
  there, and the crate refuses the pattern; since `regexp-constraints`
  so is every row of a pattern with a bound of a word, as `\yword\y`,
  which reads `alnum`. 19 and later give the crate
  ICU's cases by `pg_towlower` and its classes by `pg_iswalnum` and its
  siblings. The local build of 18 has no ICU, so only CI runs that
  path. Suggested: leave it until 18 leaves the supported cores, unless
  a way to ICU's mapping and tests on 18 that needs no link of ICU is
  found.
- **The Turkish `i` is exercised only on glibc**
  (`regexp-case-insensitive`). macOS's `tr_TR.UTF-8` maps the letters
  of ASCII as `C`, so on a Mac the kernels' test of the table of cases,
  the suite's database whose locale is Turkish and the crosscheck's
  collation `tr` compare the same answers as under `C`. Only CI's
  runners of Ubuntu, whose glibc maps `i` to `İ` and `I` to `ı`, test
  the Turkish cases of libc, and there a missing locale fails the run.
  Suggested: nothing while CI runs on glibc; a check under another libc
  if one becomes a target.
- **A search of many literals without regard to case**
  (`regexp-case-insensitive`). Folded, a word's literals are those of
  every case, which `pg-regex` searches as many literals, Teddy of
  `aho-corasick`, in place of one or two. Over the family `regexp`'s
  URLs the crate alone took for `/(?:PHOTO|VIDEO)/` without regard to
  case 1.54 times the cycles a byte of its twin with case, 1.57 against
  1.02: 3.44 against 1.63 on the strings that match and 1.28 against
  0.91 on the others, in the same steps; in SQL the case
  `regexp_ci_filter_path` took 1.32 times its twin's cycles a row. For
  `PHOTO` the crate took 1.35 times, 1.07 against 0.79, and SQL 1.17.
  Both are within the measurement plan's threshold of one and a half
  and past its hypothesis of a tenth, and both cases still take about a
  tenth of the core's cycles, 0.104 and 0.117
  (`docs/benchmarks/2026-12-06-regexp-case-insensitive`). Suggested: a
  profile of the search over the strings that match, where the cost
  doubles, before a way is chosen.
- **Compiling a pattern without regard to case costs 1.1 to 3.2 times
  its twin's** (`regexp-case-insensitive`). `pg-regex-check count
  --compile` counted `/(?:PHOTO|VIDEO)/` without its groups in 428
  thousand cycles without regard to case against 179 thousand with it,
  `PHOTO` 198 against 62, query 29's pattern 258 against 242, and the
  pattern of `regexp_match`'s piece with its groups 672 against 572: at
  most some 0.16 ms, once a pattern each time it enters the cache,
  after 1 024 rows of the core's function by default. Not counted where
  it goes; the literals of every case and their search are built then.
  Suggested: a profile of compiling `PHOTO` both ways, if a workload of
  many patterns in turns shows the cost.
- **Entry points of the spill that no node calls**
  (`sanitizer-reach`). `tess_spill_pack`, `tess_spill_unpack`,
  `tess_spill_columns_pack` and `tess_spill_columns_unpack` are
  required in the runtime's table of kernels by `tess_spill_create`,
  yet no C calls them: the spill set packs its chunks inside
  `relspill`. `tess_table_spill_evict` only the test module of tables
  calls, with no records; the nodes evict through
  `tess_table_spill_evictions`. No run of the sanitizers reaches them,
  and `.github/sanitizer-sites.txt` lists them for that. Suggested:
  drop them and the requirement, or the tests' calls with them, unless
  a caller is meant to come.

- **PostgreSQL 19rc2 from a tarball fails two suites**
  (`regexp-replace-forms`). On the bench cluster's build of
  PostgreSQL 19rc2 from a tarball, the suite `union_parallel` crashed in
  `make_agg_path`, `join` differed in two counts, and `unary` failed
  after that crash; a build of `main` failed the same way there, and
  CI's `REL_19_STABLE` at its pinned revision is green. The crash is
  likely the read of a freed path that the commit "nodes: make the
  node's grouping paths before add_path frees the core's" fixed: a
  build without assertions read the freed template unless a later
  palloc had taken its memory. Suggested: run the suites again on that
  build; if `join` still differs, find whether the tarball differs from
  the pinned revision there, or the local build does.
- **Every match costs some 270 cycles a match beyond its bytes**
  (`regexp-replace-forms`). `pg-regex`'s search of every match, by
  `Regex::matches` and `next_match`, sized and then written, costs over
  the family `regexp`'s URLs some 44 cycles a byte a pass for
  `[^a-z]+` (`regexp_g_path`), and some 67 over its short strings for
  `[0-9]+`, against the 1 to 3 the design expected; the cases are still
  about twice as fast as the core, at 0.48 and 0.54 of its cycles
  (`docs/benchmarks/2026-12-05-regexp-replace-forms`). Suggested: a
  profile of a search from a place over those strings, the setup of
  each search, the division of each match and the check of the budget a
  unit, before a way is chosen.
- **Miri over the text tests of `tessera-capi` takes some 345 s**
  (`regexp-replace-forms`). `crates/tessera-capi/tests/text.rs` took
  some 147 s under Miri before the find from a start and its write, and
  some 345 s after. `regexp-case-insensitive` added some three minutes
  more: the tests of a word without regard to case and of the tables
  refused, most of it compiling by a Turkish table under Miri.
  Suggested: fewer cases under `cfg(miri)` where the native run already
  covers them, if CI's job of Miri grows too long.
- **The old paths' instructions not explained**
  (`regexp-replace-forms`). After the budget of a call, the paths that
  were batch functions before it run more instructions a row than
  before it: the filter of the host 36, three digits by `!~` 59, query
  29's key 73, `[0-9]+` over the short strings 59, `regexp_match` with
  two groups 124 and its piece 125. Most
  is the steps charged string by string, the turn before each row's
  result and the check of the stack's depth; some 9 to 21 a row are not
  explained. The maintainer accepted the cycles on 2026-12-05.
  Suggested: variants of the step and of the entry points, as the
  diagnosis in the record split the rest, if a later change needs the
  instructions.
- **A held literal checked on up to 48 strings of a word from a start**
  (`regexp-replace-forms`). From a start past 1, the find from a start
  searches the first matches of a word in parts of 1, 1, 2, 4 and on
  strings, each part a search of its own, so a pattern with a literal
  every match holds checks it on up to 48 strings of a word before the
  check is dropped, not 16. Not counted: the family has no such case.
  Suggested: carry the drop of the check from one part to the next,
  once a case shows the cost.
- **The crate's first match of `[a-z]+` near the core's**
  (`regexp-replace-forms`). The first match of `[a-z]+` over the family
  `regexp`'s URLs takes the crate some 900 cycles a row against the
  core's 1 200, counted on the bench cluster with the scan's own cycles
  taken off, so `regexp_start` takes 0.854 of the base's cycles where
  the other forms take 0.33 to 0.56. Suggested: a profile of that
  search before any change.
- **`index_join` failed once in CI on an estimate**
  (`regexp-replace-forms`). In CI of pull request 217, the job
  "PostgreSQL MASTER (ubuntu-24.04, debug kernels)", run 47480252872,
  `index_join` failed once: the planner's "Lookup Estimate" of `EXPLAIN
  (VERBOSE)` without `ANALYZE` gave `batches=12 keys=563` in place of
  `batches=21 keys=1000` serially, and `batches=10` in place of 9 for
  each participant. The rerun passed, and the change touched no node or
  planner code. An estimate that varies between runs; cause not found.
  Suggested: find what the estimate reads that can change between runs,
  as statistics an autovacuum may take, and pin it in the suite.
- **A replacement that names no group compiled without its groups**
  (`regexp-replace-forms`). The core compiles the pattern of
  `regexp_replace` without its groups where the replacement names none,
  so it takes `(ab)+` in `regexp_replace(s, '(ab)+', '', 'g')`, which
  `Regex::new` refuses and the core's function then computes. Taking
  it changes the forms every `regexp_replace` takes, `g` or not, and
  the cache's use of a replacement. The maintainer placed it here on
  2026-12-03. Suggested: compile such a pattern with
  `Regex::new_without_groups` for a replacement that names no group,
  once a case shows it, with the corpus's answers of such replacements.
- **The rows of the core through the step's own call frame, accepted**
  (`regexp-match-batch`). The rows the core's function computes inside
  a step of a regular expression go through a call frame of the step's
  own, in a scratch context reset after each row, and a value's result
  is copied into the call's memory, so that `regexp_match` and
  `substring` may return `NULL` and a row's work is freed at once. The
  family `regexp` counted the cost on `guard_refused`, a pattern the
  crate refuses, every row the core's: 1.028 to 1.038 of the base's
  cycles and 1.039 of its instructions, against a control of 0.999,
  some 42 cycles and 229 instructions a row, 3 to 4 per cent of a row
  over strings of some 12 bytes and under 1 per cent of a row of URLs
  (`docs/benchmarks/2026-12-02-regexp-match-batch`); a filter's rows of
  the core kept their cycles and took some 67 instructions a row more.
  The maintainer accepted the cost on 2026-12-02. Since
  `regexp-case-insensitive` (2026-12-06), a predicate's rows reset the
  context after the rows of a word computed together, up to 64, and
  after a row that leaves it holding more than 1 MiB. Through the
  frame, `regexp_like` with the flags `ix` had taken 8.7 per cent more
  instructions a row than through the core's interpreter, most of it in
  the reset. A value's rows still
  reset the context each row. The way not taken for them: count where
  the 42 cycles go, the copy of the result or the reset. If the reset,
  reset once a word, with a bound on what a word keeps:
  `regexp_match_no_flags` leaves some eight times the string a row.
  The maintainer may still place it.
- **A filter's pattern refused without its groups near a limit**
  (`regexp-match-batch`). `Regex::new_without_groups` may refuse for its
  bound of memory a pattern that `Regex::new` takes, as
  `^(.*)a(?:a|b){20}$`, whose automaton of the whole pattern is far
  larger than the sides of its first division. A filter with such a
  pattern stays with the core's function, though the crate could answer
  it from the pattern compiled with its groups, as the match does not
  depend on them. Suggested: a filter whose pattern the second way
  refuses for a limit alone compiles it with `Regex::new`, once a case
  shows such a pattern in a filter.
- **The rows before a pattern is compiled, 1 024 by default**
  (`regexp-replace-batch`). The default of
  `tessera.regexp_compile_rows` was set before compiling was counted.
  `pg-regex-check count --compile` then put a compiling at 0.05 to 1.03
  million cycles for the patterns counted, 0.51 million for Q29's, some
  6 to 120 rows of the core's function at 8 600 cycles a row, against
  the 8.8 million cycles of 1 024 rows. A lower default would let the
  crate take a pattern sooner, for a compiling of a pattern used on few
  rows now and then. Suggested: the maintainer chooses a default, say
  128.
- **A finding of the random queries may not replay**
  (`regexp-replace-batch`). Compiled patterns stay cached in a backend
  across queries, so in a run of `tessera-crosscheck` a pattern that an
  earlier query compiled is computed by the crate from its first batch,
  while the finding replayed in a fresh session sends that batch to the
  core's function. Suggested: the replay computes each pattern of the
  finding over one row first, so that the crate computes the rows it
  computed in the run.
- **One result near `MaxAllocSize` fails where its value is made**
  (`regexp-replace-batch`). A word whose results pass 1 GB together
  goes to the core's function, but a single result within a few bytes
  of `MaxAllocSize` passes that test and fails in the arena of text
  values, with the error of an allocation past the limit instead of
  the core's, as the pieces of strings do. Suggested: send such a word
  to the core's function too, by the length with its header, for both
  functions.
- **Q29 checked row by row over 10 of its 100 partitioned files**
  (`regexp-replace-batch`). The check of a build with assertions, which
  compares every row the crate computes with the core's function, ran
  over the 10 of ClickBench's 100 partitioned files that are on the
  machine (`clickbench-CYzIuz`); all 100 were not checked so. The whole
  of `hits.parquet` was checked by its answer alone, with Tessera on and
  off and with pg_duckdb, on PostgreSQL 19 built for release
  (`clickbench-TKVoye`). Suggested: the other 90 files, ten a run, on
  master with assertions, once they are on the machine.
- **pg-regex refuses patterns by the bound of a step of building**
  (`pg-regex`). Each of the crate's automata is built from a
  nondeterministic automaton, which the crate bounds apart, each at the
  pattern's whole 4 MiB, outside its budget. That bound alone refuses
  `(?:.{100}){100}$`, which compiles in some 60 ms without it; the
  crate's documentation lists it among its limits. Suggested: take
  that memory from the share of the building, or leave such patterns
  to the core's function.
- **A full join past the time of the random queries under the
  sanitizers** (the nightly run by hand on the branch of `pg-regex`,
  46777634545, seed 20261202). With two parallel workers and
  `work_mem` of 64 kB, `SELECT count(*) FROM dim AS t0 FULL JOIN dim AS
  t1 ON t1.id = t0.a AND t1.c = t0.c WHERE abs(t1.m) IS NULL AND NOT
  EXISTS (SELECT 1 FROM tiny AS t2 WHERE t2.id = t1.id)` ran past the
  time a query is allowed with Tessera off, the core alone, and gave
  its answer, a count of 212, with Tessera on. Suggested: its plan and
  time with Tessera off, with the sanitizers and without them, before
  deciding whether the core is slow there or the limit is short.
- **pg-regex's tests in every mutant's run** (`pg-regex`). They run
  second, by the packages' names, and add 4 to 5 s to a mutant of each
  crate after them, though they catch none of its mutants
  (`.cargo/mutants.toml`). Suggested: a list of test packages of its
  own for the crate, which needs a run of its own in each shard of the
  mutants' job.
- **TessAgg loses a tie of costs on a small estimate**
  (`parquet-forward-gaps`). Where the input's cost is most of a
  grouping's, as a scan whose clauses the planner estimates to pass 867
  rows, TessAgg's path costs within the planner's fuzz of 1 per cent of
  the core's sorted one and loses by the core's sort order of its
  groups; with a `COUNT(DISTINCT)` and such an estimate it is not
  chosen even with the core's sort disabled, where its path may carry
  the disabled sort of the path it stands in for. ClickBench's Q23 so
  groups in the core, in about 6 ms. Suggested: a test that shows
  whether the path is made with `COUNT(DISTINCT)` and with how many
  disabled nodes, then leave it or fix it by what it shows.
- **A later column of short runs rebuilds its reader after each gap**
  (`parquet-clause-pass`). The pass reads a later clause column whose
  windows with a row left hold fewer than 32 rows for each run of its
  selection through a reader of every row, as the window-major pass
  read every column, so a selection gathered in some windows and in
  short runs inside them builds that reader anew after each gap of
  empty windows, no better than before the change. No query counted has
  that shape. Suggested: count one before changing it.
- **A gap with selected rows still drops what was read ahead**
  (`parquet-forward-gaps`). Where a consumer above the source passes
  over windows that hold selected rows, as a clause the core checks,
  the forward reader is built anew past them and reads again the rows
  it read ahead, up to 1024 selected rows. Suggested: count it on a
  query with a selective clause the source does not take before
  changing it.

- **LIKE's searchers made anew each call** (a finding of the change
  `like-substring-search`, task 4.1). `tess_text_like` parses its
  pattern and makes the `memmem` searchers of its inner pieces once a
  call, a batch of up to 64 rows, some 3 500 instructions: over strings
  of 8 to 16 bytes the case `like_short` of the family `like` runs 12
  per cent more instructions than the search it replaced, for 25 per
  cent fewer cycles. Suggested: a parsed pattern kept from one call of
  a node to the next, a handle in the kernels' entry point, a change of
  the C API, once a case shows the making dear in cycles.
- **LIKE's searchers not counted on x86-64** (a finding of the change
  `like-substring-search`, task 4.1). `memchr`'s searchers take other
  vector instructions on x86-64 than on AArch64, and the change counted
  the M5 Pro alone. Suggested: the family `like` counted on Linux
  x86-64 when `bench-in-four-cells` counts there.
- **A batch's text past one allocation** (a finding of the review of
  the change `text-keys-by-bytes`, task 3.3). The Parquet node makes the
  text of a batch's rows in one arena of its memory, allocated as one
  piece, which PostgreSQL limits to a gigabyte less a byte. A batch of
  64 rows whose values together pass that, each within the limit of a
  value, fails with "invalid memory alloc request size" where the core
  reads each value apart. An allocation of the huge kind lifts the
  limit; whether a batch should hold that much, or be cut, is open.
- **A forward reader rebuilt after a window of no selected row** (a
  finding of the review of the change `parquet-fdw`, task 5.1). Under a
  clause the source checks, a window whose rows the clause rejects is
  not asked, and the next window asked is a gap for the column's reader,
  which builds its forward reader anew: the dictionary decoded again and
  the page headers walked from the chunk's start, once a column and such
  a window. Within the selection there is no gap: the reader already
  stands at the next selected row. Suggested: keep the forward reader
  where the selection holds no row between its end and the window, once
  counts show the rebuilds cost, as a sparse clause over many columns
  would.
- **The selection of a window's rows untried both ways** (a finding of
  the close of the change `parquet-fdw`). The reader hands the `parquet`
  crate a group's selection as runs of rows selected and skipped, in
  windows of 1024 rows; the change's design meant to count that against
  a mask of rows, and to weigh the window's size under a top-N sort of
  `SELECT *`, and neither was counted. Suggested: count both where a
  sparse clause selects few rows of many columns.
- **Bounds outside a mark's width** (a finding of the close of the
  change `parquet-fdw`, for the maintainer to decide). The reader takes
  no least or greatest value of a chunk when it lies outside its mark's
  width, as 300 in a column marked 8-bit, since it narrows such a row,
  and so skips no group by it (`crates/tessera-parquet/src/stats.rs`).
  The spec's requirement of the groups skipped says only "where the
  format lets a reader trust them": a sentence there would name the
  rule. Bounds narrowed to the mark would not do: 1, 127 and 257 in a
  column marked 8-bit narrow to 1, 127 and 1, while the narrowed bounds
  1 and 1 would skip the group under `= 127`.
- **An entry of the reader the module does not call** (a finding of the
  close of the change `parquet-fdw`). `tess_parquet_check`, declared in
  `parquet/tessera_parquet_reader.h`, is called by the reader's Rust
  tests alone: the check of a file after each read is inside
  `tess_parquet_read`. Dropped, or kept for a caller that checks a file
  without reading it.
- **A distinct aggregate chosen serially over the core's parallel plan**
  (a finding of the change `parquet-fdw`, its stage 1 measured).
  `TessAgg`'s `COUNT(DISTINCT)` has no parallel form, and the costs
  choose it over a Parquet scan before the core's parallel plan, workers
  sorting their share under a Gather Merge. ClickBench's Q6 over
  `hits.parquet` at 8 workers took 9.35 s with Tessera on and 8.42 s
  off; Q5 and Q6 do not scale with workers with Tessera on. In stage 2,
  Q10 over the ten files at 8 workers, a grouped distinct count that
  `TessAgg` did not take (the next entry), ran under the core's sort
  over a serial `TessParquetScan`: 2.03 s on and 1.17 s off, the
  stage's only query Tessera off won; and Q33, 100 M groups, planned a
  serial `TessAgg` at 8 workers, 17.6 s against DuckDB's 1.2 s.
  Suggested: cost the serial plans against the partial paths' workers,
  or parallel forms of these aggregates.
- **A grouped `COUNT(DISTINCT)` left to the core** (a finding of the
  change `parquet-fdw`, its stage 2 measured). `TessAgg` groups
  `COUNT(DISTINCT)`, as ClickBench's Q9 over ten of its files shows,
  but two gates of its planner give such a query to the core.
  - The table of the pairs of group and value does not spill, so the
    node takes the query only when the planner's estimate of the pairs
    fits `hash_mem`. Over `hits.parquet`, 100 M rows, the pairs of
    region and user do not: Q9 and Q10 sort every row in the core and
    aggregate in its `GroupAggregate`, 469 and 532 billion
    instructions, 9 to 33 times DuckDB's time.
  - Beside a DISTINCT aggregate, the gate of the generic aggregates'
    states (`generic_fits` in `nodes/agg_planner.c`) counts the groups
    by the core's hashed plans, and the core builds none when an
    aggregate has DISTINCT, so it never passes: Q10, whose sum and avg
    of `smallint` are generic, goes to the core over the ten files too.

  Both causes are read from the code and the plans, not traced in the
  planner. Suggested: count the groups of that gate by the planner's estimate,
  as the distinct gate does, and a table of pairs that spills.
- **The workers of a Parquet scan bounded by its groups** (a finding of
  the review of the change `parquet-fdw`, task 4.3). A partial path
  takes the workers the core gives a scan of the files' size, as the
  spec says, but its participants take whole groups, so a large file of
  one or two groups gets a path costed at a share of the participants
  while one or two of them read it all. Suggested: no more participants
  than groups, in the spec and the code.
- **Batch nodes lose the workers' counters of a rescan** (a finding of
  the review of the change `parquet-fdw`, task 4.2). The nodes that sum
  their counters over the participants through `TessSharedStats` zero
  every row when a parallel plan is rescanned, after the workers of the
  scan that ended stored theirs, so `EXPLAIN` shows the leader's counts
  of every scan and the workers' of the last alone; the Parquet scan adds
  them to the leader's first. Suggested: a call of the runtime that
  carries the rows over a rescan, which the nodes then use.
- **The counters of a Parquet scan replicated in workers** (a finding
  of the review of the change `parquet-fdw`, task 4.2). A scan that is
  not parallel-aware, as the inner side of a join each worker builds
  whole, runs in every worker without the callbacks of shared memory, so
  `EXPLAIN` shows the leader's groups read and values made alone, where
  the spec says they are summed over the participants. Suggested: share
  the counters apart from the groups, or say in the spec that a
  replicated scan shows the leader's.
- **A group of rows larger than a selection holds** (a finding of the
  review of the change `parquet-fdw`, task 3.2). A scan selects a
  group's rows by one mask of a bit a row, allocated by `palloc` and
  copied by the reader, so a group of more than about 8.6 billion rows
  raises `54000`, where the spec promises every row. No writer known
  makes such a group. Suggested: accept the limit in the spec, or
  allocate the mask as a huge allocation and copy it fallibly in the
  reader.

- **A source's path taken as stored by the join planner** (a finding
  of the review of the change `parquet-fdw`). The batch planner takes a
  leaf batch path whose targets are columns as one whose values are
  stored, and costs a lookup join over it as if the runtime gathered
  its sparse batches; the runtime gathers only batches whose
  `values_stored` is set, which a Parquet source's are not. The cost of
  such a join is then wrong, not its rows. Suggested: the source's path
  says whether its batches are stored, and the planner reads it.
- **Two rules of the bits a grouping's level below takes** (the close
  of `spill-crate`, asked in its task 3.18 and merged without an
  answer). `group::Group` splits a partition into a level below only
  when the plan's `deeper` says a level of the shape's least partitions
  fits in the bits left and `shared_spill::splits` finds two bits left.
  At a least of 4 partitions, the node's, the two agree; at 8 the plan's
  is the stricter. Suggested: one rule, the plan's, with the split's check of
  bits kept for a join, which plans no shape; a change of the crate.
- **A block of records damaged into the kind of values** (the close of
  `spill-crate`, a residual risk of its task 2.3). A node's read was
  said to drop such a block without an error before the crate's
  readers and pair checks took the reads; not rechecked since.
- **The overrun of a shared partition joined alone** (the close of
  `spill-crate`, a residual risk of its task 2.10). The partition
  passes its share by 91 to 165 kB, after the fix that cut 867 kB to
  165 kB; the rest was not traced.
- **The key filter's order under correlated clauses** (the close of
  `early-key-filter`, a finding of its review). A TessFilter of batch
  clauses alone compares the filter's share of all its rows with the
  clauses' share of the rows the filter kept; where both keep the same
  rows it may hold the costlier order for the whole scan, by under half
  a check a row. Suggested: a window of each side measured first now
  and then, once a query shows the cost.
- **Two costs of a case over a ring on the M5 Pro** (the close of the
  change of the benchmarks' inputs, 2026-11-03). Over a ring of inputs
  a process of the M5 Pro runs an operation at one of two costs about
  10 % apart, or steps from one to the other within the run, Datum
  operations most. A ring of 4 inputs inside L1 spreads its processes
  as a ring of 64 does; one input did not, in one run. The minimum of
  identical sides moved by 7.2 % in `arith_int32`, the median with it,
  and by 21 % on one block of `compare_int32`. Until the cause is
  known, a `FAIL cycles` on a case drawn at random counts there when a
  second run confirms it. Suggested: record the time of a block beside
  its cycles, to read its clock; then rings of 1 and 2 inputs over
  several runs, to see whether taking the inputs in turn brings the
  second cost.
- **TessHeapScan under a row-wise hash join** (the TPC-H analysis of
  2026-11-02). In Q22 the scan of orders feeding the core's hash join
  takes 56 ms against 36 for the core's Seq Scan, where
  `scan_planner.c` says the native scan is faster under any parent.
  Suggested: a slot into the pinned page, as
  `minimal-tuples-for-storing-parents` weighs; `right-anti-join`
  removed the case of Q22.
- **A build in every participant** (the same analysis). Q14 with two
  workers builds `part` in each participant, 200 000 rows three times,
  where the core's Parallel Hash shares the build. Suggested: read the
  rule that chooses the shared table.
- **TessAgg over a join's output** (the same analysis). In Q14 TessAgg
  takes 24.7 ms over 76 000 rows where the core's Aggregate takes 7.8.
  Suggested: a profile of Q14 after `deform-without-restarts`.
- **The weak queries on Greengage** (the same analysis). Q5, Q8, Q9,
  Q11, Q16, Q19 and Q22 gain least there, and only totals were taken.
  Suggested: EXPLAIN ANALYZE of them on Greengage, Tessera on and off.
- **C regions given to Rust as initialized bytes** (the review of
  `spill-crate` task 3.6, 2026-11-02). An entry point that takes a
  region C allocated makes a `&mut [u8]` over it, which Rust allows only
  over initialized bytes. The set's writer gets its buffer, scratch and
  lists zeroed, and `tess_decimal_write` writes its space through the
  pointer, though it still borrows its values and scales, which
  `kernels/numeric.c` hands over from `tess_decimal_compute` with the
  rows it did not select unspecified; `tess_spill_columns_init` still
  gets the sort's chunks as `palloc` leaves them
  (`nodes/sort_external.c`), as the packing's entry points did. Arrays
  of results are taken the same way by the hash table's and the sorts'
  entry points (`slots` in `crates/tessera-capi/src/c/table.rs`), and
  some of them come from `MemoryContextAlloc` unzeroed: the references
  and hashes of `nodes/agg_keydict.c`, the hashes of `nodes/filter.c`,
  the references of `nodes/sort.c`. No compiler is known to miscompile
  it.
  Suggested: zero such regions where they are made, or take them as
  `MaybeUninit` in `tessera-capi`.
- **The cost of a hashed join key** (the close of `native-key-hashes`,
  2026-11-02). `tessera.join_hashed_key_cost` was measured when every
  key a word does not hold went through its type's hash function. A
  text, char(n) or bytea key now is hashed by its bytes without the
  call, which was about half of such a key's hashing in a profile, so
  the model overstates those keys. Suggested: measure the joins of `anykey` on
  mains power and set the cost per kind of key, if they differ.
- **The cost of a partial grouping that folds little** (the close of
  `partial-dictionary-keys`, 2026-11-01). The cost of `TessAgg`'s
  partial stage counts a dictionary's lookups but not its memory per
  group, so the point where the planner expects the groups to pass
  `hash_mem` comes late for keys through a dictionary. And nothing
  counts a partial table that goes up whole each time it fills, as
  tables of sum states and of such keys do: past that point the final
  stage meets almost every row. Suggested: a case of many groups under
  a `Gather` in a family first, then a cost by the share the partial
  stage folds.
- **`Memory Usage` leaves the dictionaries out** (the same close).
  `EXPLAIN` shows the memory of `TessAgg`'s table and `DISTINCT` sets,
  not of the keys' dictionaries, which count when the node decides the
  table is full. Suggested: a small fix with a test.
- **Aggregate transitions through the core's functions** (profiles of
  2026-11-02, before `native-key-hashes`). `bit_or`, `bit_and`,
  `bool_and` and the text extremes call their transition function for
  every row. `max(text)` over 500 000 rows (`g_max_text`) spends 2345
  of 4400 samples in `text_larger`, most of it the locale's `strcoll`;
  the call itself, the collation's lookup and the unpacking are about
  7 %. A native form helps the bit and boolean aggregates and the
  extremes under the C collation only. Suggested: measure `g_bit_or`
  first.
- **Comparisons computed as values** (an outside review, 2026-11-02).
  A comparison that a WHERE clause runs in batches runs row by row in a
  target list (`SELECT a > b`): it is registered as a condition, not as
  a value, so the projection evaluates it through the core. UNKNOWN
  must become NULL. No case measures it. Suggested: a case in a family
  first.
- **The integer entry points borrow a whole column struct** (the close
  of `float-kernels-in-rust`, 2026-11-01). `DatumColumn::ints`, behind
  every int4 and int8 entry point of `tessera-capi`, makes a reference
  to the whole `TessDatumColumn` before it checks `struct_size`. A
  caller that allocates only the required fields
  (`TESS_DATUM_COLUMN_MIN_SIZE`) gets undefined behavior, as the reader
  of the calendar and float entry points did until that change read
  the fields one by one. Suggested: the same, with a Miri test, alone
  or in `capi-fuzz`.
- **A grouping inside a subquery** (plan 5.11 and 5.13, lines 4328–4330,
  4913–4914): no partial (parallel) stack for it, and GROUP BY without
  aggregates in a subquery stays the core's. Suggested: check the
  coverage suite first.
- **One table-driven test over every entry of the function registry**
  (plan 4.20, lines 938–939). Suggested: a small entry, or drop.
- **The costs of join pruning** (plan 5.14, lines 5139–5142): a worker's
  start-up once per Append, star-schema conditions, the Bloom filter's
  cost through TessAppend, hash partitioning. Suggested: an entry when a
  measured case appears.
- **The index tuple parsed through a slot** (plan 6.4а step 4, line
  5420): about 14 % of that profile. Suggested: an entry if
  `tpch-indexed-schema` shows it.
- **The first VACUUM after COPY on master** (plan 8.1, lines 6334–6337)
  freezes rows but marks no page all-visible: possibly a bug of the
  core, not analysed. Suggested: report upstream, or drop.
- **`pmu`: findings without a decision** (the close of
  `counters-on-x86-and-linux`, 2026-10-25).
  - XNU's `cpc_task_set_owner` (xnu-12377.121.6) finds that another
    task holds the counters, sets `EACCES` and returns 0, so kpc never
    refuses a second process. Suggested: report it to Apple, or drop.
  - OpenSpec 1.14.3 fails `check-specs.sh` on every spec, on its
    warning that a requirement runs past 500 characters; CI pins
    1.13.2. Suggested: shorten the requirements before CI moves on, or
    stay on 1.13.2.
  - The mutants workflow takes the diff of `crates/` and leaves `tools/`
    out, so no mutant of `pmu` runs. Its hardware tests would skip on
    the workflow's Arm runner anyway, at `kernel.perf_event_paranoid`
    4. Suggested: mutants of `core_pmu.rs` and of the decoding of a
    read, which need no PMU, or drop.

- **The append of rows by partition reads each row's chunk again** (the
  change `spill-crate`, the counters of task 2.6).
  `append_partitioned` reads the header of a row's chunk, checks its
  magic and its width, for every row: at 4 words a row takes 249
  instructions against 170 of a plain loop of the same lanes, and some
  140 of them do not depend on the words. Suggested: keep the shape of
  each partition's chunk for a batch, or drop.

- **A grouping's split notes no moment of its copies** (the close of
  `table-growth-one-owner`, 2026-11-01). When a grouping starts to
  spill, it copies each chunk of its table into the partitions' chunks
  and frees the original without a note of memory; a split of a
  partition read back resets its source and flushes the chunks of the
  level below before it notes. The copies live beside the originals and
  the index, so Memory Usage misses that moment: an underestimated
  `count(*)` by one key at a `hash_mem` of 256 kB holds three chunks of
  64 kB when it spills. Suggested: a note before each free, which needs
  the old chunks counted outside the spill's contexts, in
  `grouping-phases-machine` or alone.
- **A grouping that spills passes `hash_mem` far** (the same close).
  The bench case `regrow_128kb`, 300 000 groups at a `hash_mem` of
  256 kB, shows a Memory Usage of 2403 kB with 8 partitions, 129
  regrows and 71 partitions split. Not analysed: this case spills
  records, and Memory Usage of such a spill counts its memory contexts,
  the allocator's share and its files' buffers included. Suggested:
  find where the bytes go, then decide.
- **A serial build near its limit spills for the room of two chunks**
  (the same close). Before each batch the serial join counts its chunks
  and values, room for two more chunks and its index; a build whose
  table and index fit but leave less than that room spills. The bench
  case `mixed_text_16mb`, 500 000 rows with a text column at a
  `hash_mem` of 32 MiB, fitted in 31881 kB and now spills, 1.33 times
  as slow by the median; `build_300k`, 300 000 keys at 16 MiB, 1.64.
  Suggested: count what the next batch can allocate in place of the
  room, with task 3.23 of `spill-crate`, or accept.
- **The planner's gate of DISTINCT leaves out the set's index** (the
  same close, and the close of `agg-distinct-spill`). The estimate of
  the pairs of group and value counts their records and leaves out each
  set's index and the room left in its last chunk. Where the pairs fit
  by it but not in fact, a set of words goes to disk freezing by the
  memory held, as `spill`'s distinct_half at 64 MB does, and a set a
  dictionary numbers passes `hash_mem`. The estimate of the groups
  beside it counts their index. Suggested: count the pairs' index the
  same way, with a case near the limit.

- **The smallint multiply checks the int32 overflow too** (the counts
  of `int2-and-date-bounds-in-rust`, 2026-11-02). The vector smallint
  multiply checks that the int32 product did not overflow and that it
  fits a smallint; the product of two smallints cannot overflow an
  int32, so the first check is spent. In the program `arith_int32` a row
  of a dense column times a constant takes 9.8 instructions as smallint
  against 5.0 as int4. The case `int2_arith` of `win` shows no loss
  against the C code. Suggested: drop the check where both operands are
  smallints, which the entry points promise, or leave it.
- **What Kani does not reach** (the close of `kani-beyond-relhash`,
  2026-11-03). On Kani 0.68 and CBMC 6.11 `Decimal::round` at scales 3
  and 9 did not finish in 300 s, nor, during the date bound's proof, a
  64-bit division by the microseconds of a day in 600 s; the tests keep
  them. The walk of `tessera-capi` is proven over two words only after
  a first that is empty or full. Suggested: try them again on a later
  Kani or with a bit-vector solver such as bitwuzla.
- **The frame of Gather's row path** (a reading of the stack frames
  with `tools/binary-stack-usage`, 2026-11-04). `gather_exec` runs once
  a row under row output. The compiler inlines `merge_next` into it,
  and the arrays of that function, which only Gather Merge needs, are
  36.35 KB of the frame's 36.75 KB, so a plain Gather reserves them too.
  On arm64 macOS each call then saves every callee-saved register,
  calls `___chkstk_darwin` and checks the stack guard: about 33
  instructions around the work, some of which would stay without the
  arrays. Not timed, and not read on Linux x86-64, where the probe may
  be absent. A second reading, of a build of main of 2026-12-06 for
  `regexp-class-escapes`, finds `gather_exec`'s frame at 36 656 bytes
  and `merge_rows`'s at 36 672: the stack under a Gather whose leader
  runs the plan, and under a Gather Merge, holds some 37 KB more than
  its row path needs, of the 512 KiB of daylight that the calls below
  the executor's last check of the stack, such as a regexp step's
  compiling of a pattern, count on. Suggested: `pg_noinline` on
  `merge_next`, judged by an A/B of a plain Gather with row output, and
  the arrays of a Gather Merge on the heap or in its state.
- **8 KB zeroed for each batch of sort keys** (the same reading).
  `lanes_as` and `candidates_as` in
  `crates/tessera-kernels/src/sort.rs`, behind `sort_key_lanes` and
  `sort_top_candidates`, start with `[[0i64; 64]; MAX_KEYS]`: a
  `memset` of 8 KB at each call, whatever the number of keys. `WordKeys`
  of `relhash` writes 512 bytes a key instead. A few cycles a row by an
  estimate of the speed of `memset`; not timed. Suggested: zero only the
  keys in use, judged by the `sort` family.

- **A pack's forwarded batches in the lookup's count** (the close of
  `gather-sparse-batches`). The index lookup's model counts the batches
  of a TessPack that hands on its subquery's batch node's batches as
  full ones, gathered or not, since it does not look under the
  subquery; a filter there gives sparse ones. Suggested: the shape of
  the subquery's path, once a query shows the lookup misjudged so.
- **The copy's price in the lookup's calibration** (the close of
  `gather-sparse-batches`). `bench/pg/lookupcost` takes a lookup's time
  as the query's less its outer side's alone, whose aggregate now
  gathers the same sparse rows; fitted together, the seven prices came
  out as a batch of 23 and a key below nothing, and
  `tessera.join_lookup_copy_cost` stays at its first estimate, 0.015.
  Suggested: an outer query that gathers nothing (a count over the
  scan's batches as they come), or the copy measured alone.
- **Full batches copied into sparse ones** (the close of
  `gather-sparse-batches`). An input that copies a full batch into the
  gathered rows when it fits would gather a page of 83 rows at 55 to
  70 % kept into a third fewer batches, by a simulation of the rules;
  the change refused it, since it copies whole batches, wide rows too.
  Suggested: measured on a table of narrow rows, more than 64 a page.
- **Q15 slower with the base's plan** (the close of
  `semi-anti-lookups`). Q15, which has no semi or anti join and runs
  the base's code, came 5 to 7 % slower beyond its control in both
  serial pairs, 3 to 6 % measured alone, and 1 to 2.5 % with both
  sides' functions aligned at 64 bytes; a system process of macOS took
  a core through the runs. Suggested: the runs repeated on an idle
  machine, then the placement of the hash join's and the aggregate's
  hot loops by `tessera-bench --disasm`.
- **A semi or anti lookup's time counted high** (the same close).
  `bench/pg/lookupcost` counts a semi or anti lookup's time 4 to 53 %
  high and the loop's 8 to 75 % high; at the default prices
  `indexjoin`'s `semi_all`, whose lookup ran in 0.58 of the loop's
  time, is left to the loop at 0.84. Suggested: the probe of a semi or
  anti batch, which stops at a row's first match, priced apart and
  fitted from the semi and anti samples.
- **The join and exec families pass five minutes** (the same close).
  A whole A/B of `join` or `exec` passed the deadline of five minutes
  at the data's scale of 1; the change left them untimed, their plans
  the base's. Suggested: their cases split into groups that fit.
- **The scan under the core's sort of a DISTINCT grouping** (the close
  of `agg-distinct-spill`). Where a grouping with DISTINCT goes to the
  core, its groups past half of `hash_mem` by the estimate, the planner
  still gives the core's sort TessHeapScan, which costs 5 % more
  cycles than the core's Seq Scan there (`spill`, distinct_half at
  4 MB: 1.053), as under a row-wise hash join above. Suggested: the
  remedy of that item.
- **The partitions of a level of pairs** (the open question of
  `agg-distinct-spill`). A level of pairs has 32 partitions, as a level
  of rows, and a pair is three words; whether pairs want more was not
  measured. Suggested: a case of `spill` at a small `hash_mem` with
  levels below, counted with 32 and 64 partitions.
- **The sanitizers of one compiler** (two reports of clang's UBSan on
  macOS, 2026-11-23, both fixed). CI's sanitizers job builds
  PostgreSQL and Tessera with gcc, whose UBSan reported neither an
  offset added to a null pointer (`pointer-overflow`) nor a member read
  through a pointer to a smaller object (`object-size`); clang's
  aborted the suites `agg` and `join` on them. Suggested: the job built
  with clang, or a second job with it.
- **An integer's overflow raised with Tessera alone** (a finding of
  `make crosscheck` in task 5.3 of `text-keys-by-bytes`; the same on
  `main` before it). Seed 1795503868174610000 of `tessera-crosscheck`
  shrinks to `SELECT avg(t2.s) FROM dim t0 JOIN dim t1 ON t1.c = t0.id
  AND t1.t = t0.t JOIN fact t2 ON t2.id = t1.c WHERE (t0.id + t2.a) IN
  (0)`, at `max_parallel_workers_per_gather` 0 and `work_mem` 256kB:
  with Tessera on it fails with 22003, "integer out of range"; the
  core, and the core with the relaxed settings, return a row. The tool
  takes it as an error with Tessera only, not as the error of a row one
  plan skips. Suggested: the two plans read for the row whose sum
  overflows, and the evaluation of the join's filter placed as the
  core places it, or the class of the finding corrected.
- **The word types written twice** (a finding of the change
  `agg-date-min-max`, task 3.2). Which types the node holds as words is
  written in two places: `tess_word_key_kind` in `nodes/key_kind.h`,
  for the keys and the extremes, and `set_key_kind` in
  `runtime/expr.c`, for the sets of `IN`. The equalities of words are
  written twice too: `word_equality` in `nodes/join_planner.c` and
  `set_function` in `runtime/expr.c`. `time` and `money` had to be
  added to both copies. A type added to one copy only stays correct,
  but takes the slower path in the other. Suggested: one list that
  both read.
- **A build against another core left in the tree** (a finding of the
  count of `agg-date-min-max`). `make` in a tree built last with
  another `PG_CONFIG` compiles only the sources that changed, so the
  libraries it installs can link objects compiled with another core's
  headers. `cargo clickbench`, `cargo tpch` and `make crosscheck`
  install from the tree this way, through `tessera-pgtool`, which runs
  no `make clean`; `cargo ab` builds in snapshots of its own. Before
  the count, a `make` for PostgreSQL 19 in a tree built for master
  compiled 29 of its 110 objects. Suggested: the installer keeps the
  `pg_config` of the last build and cleans the tree when it changes.
- **The reset of a batch's empty memory** (a finding of the count of
  `parquet-batch-arrays`). The Parquet node resets its memory of a
  batch before each batch, through a call into PostgreSQL that returns
  at once when nothing was allocated in it since the last reset, as
  for a query that reads no column or only integers. In a profile of
  ClickBench's Q1, `COUNT(*)`, after the change, those calls are 203 of
  3 374 samples, 6 per cent of the query. Suggested: the node resets
  the context only when the batch allocated in it, by a flag it keeps
  or by the context's own mark of a reset.
- **The node's copy of a batch's values** (a finding of the count of
  `parquet-integer-columns`). For each batch the Parquet node asks the
  reader for a column's rows into its window's array of words, then
  copies each row's value and `NULL` flag into the batch's arrays in
  `batch_column`. In a profile of ClickBench's Q3 after the change that
  copy is on top of 644 of 3 239 samples, 20 per cent, the most of any
  function; the conversion is 6. A batch whose rows follow each other
  among the rows the window holds could point at the window's words
  without a copy, if the window's array outlives the batch's asks, as
  the node's reads of a window behind would have to keep. A form of
  integers in their own width would spare the 6 per cent, not the
  copy. Suggested: an entry for the batch pointing at the window's
  values, measured on Q3, Q4 and Q7.
- **The cost of a filter's clause** (a finding of the count of range
  fusion, [docs/hypotheses.md](../docs/hypotheses.md)). In
  `TessFilter`, one clause on a date over batches whose every row
  reaches it costs 31 instructions and 3.5 to 3.7 cycles a row on an
  Apple M5 Pro, whether its bound is a date or a `timestamp`; a compare
  of a batch's values in vectors would take a few instructions a row.
  TPC-H's Q6 checks five clauses. Suggested: read the machine code of
  a clause's pass with `tessera-bench --disasm` before any change.
- **Greengage's estimate of an anti join** (the review of what
  Greengage's plans leave to the core, 2026-12-13). In TPC-H's Q16, at
  scale 1 on the heap, on the demo cluster of three segments, `partsupp`
  anti-joined with the few rows of `supplier` is estimated at 7 rows a
  segment, and EXPLAIN ANALYZE counts 266 736 on the busiest one, for
  `NOT IN` and `NOT EXISTS` alike, with Tessera off too. Over the 6
  groups expected above it, the core's one-stage grouping with
  `count(DISTINCT)` costs 5444.726, and the stages Tessera builds for it
  5444.735, so the grouping stays the core's. The cause is in the core:
  for an ANTI or a LASJ join `clauselist_selectivity` returns one less
  the product of its clauses (`clausesel.c`), so for the join's empty
  list of pushed-down clauses it gives 0, not 1;
  `calc_joinrel_size_estimate` multiplies by it and then raises the zero
  to the log2 of the larger side (`costsize.c`), about 20 rows, 7 a
  segment. The arithmetic matches; it was not traced in a debugger.
  Since the change greengage-core-shapes, whose `TessHashJoin` takes
  `NOT IN` at a lower cost than the core's join, the estimate also puts
  the anti join below the join with `part`, whose table is then built of
  266 736 rows instead of 9 994: on ao-column Q16 with Tessera took 34.5
  ms before the change and 38.4 after, against 62 without Tessera
  (tpch-sf1-o26AnX, -BAAb8v, -84L3lE, -NvDavc). The maintainer accepted
  it on 2026-12-13. Suggested: confirm it on a minimal query and report
  it to Greengage.
- **Greengage's `HAVING` over the rows a `DISTINCT` aggregate left**
  (the change greengage-core-shapes, 2026-12-13). Where every aggregate
  of the targets is `DISTINCT` and `HAVING` names an ordinary one, as in
  `SELECT s, count(DISTINCT g) FROM t GROUP BY s HAVING count(*) > 50000`,
  Greengage 7 at the commit CI builds returns no row for a group of 80
  000 rows with 400 values of `g`; with `gp_enable_agg_distinct` off it
  returns the group. The cause is in the core: `recognize_dqa_type`
  (`cdbgroupingpaths.c`) looks for ordinary aggregates in the targets
  alone, takes the query for one of `DISTINCT` aggregates only, and its
  top stage computes `count(*)` over the rows left once the duplicates
  of the argument are dropped. Tessera takes no such stages, so the rows
  are the core's with Tessera on and off; `test/greengage/sql/agg.sql`
  holds the query. Suggested: report it to Greengage. Tessera could
  answer right there by the stages it builds where the core kept only
  its one-stage grouping, at the price of rows that differ from the
  core's.
- **Greengage's `NOT IN` over a column its filter lets be NULL**
  (the change greengage-core-shapes, 2026-12-13). In
  `SELECT k FROM o WHERE k NOT IN (SELECT k FROM i WHERE k IS NULL OR
  k > 0)`, both tables distributed by `k` and `i` holding a NULL,
  Greengage 7 at the commit CI builds returns 22 rows where SQL
  returns none. Its test of whether the inner column can be NULL
  (`cdb_find_nonnullable_vars_walker`, `cdbsubselect.c`) walks the
  children of each argument of `OR`, not the argument itself, so `k IS
  NULL` counts as a proof that `k` is not NULL. The comparison then
  stays unwrapped, the join runs on each segment by `k`, and only the
  segment that holds the NULL sees it. `TessHashJoin` takes the
  unwrapped comparison with the core's rules on each segment, so the
  rows are the core's with Tessera on and off. Suggested: report it to
  Greengage; Tessera could ask for the whole inner side on a segment
  only where the column is declared `NOT NULL`, at the price of
  colocated joins whose column the core proved by a filter.
- **Greengage's `FILTER` of a `DISTINCT` aggregate after the
  duplicates are dropped** (the change greengage-core-shapes,
  2026-12-13). For one `DISTINCT` argument the core drops the
  duplicates by the keys and the argument first, and its top stage
  applies the `FILTER` to the row it kept of each value. Values equal
  under the grouping but not under the filter then count wrong: in
  `SELECT g, count(DISTINCT n) FILTER (WHERE scale(n) = 2) FROM t GROUP
  BY g` over `1.0` and `1.00` of one group Greengage 7 returns 0 where
  SQL returns 1. Tessera's stages read the same rows, so the answers
  are the core's with Tessera on and off, under `HAVING` too.
  Suggested: report it to Greengage; Tessera could leave to the core a
  `FILTER` that reads more than the argument's equality shows, such as
  a numeric's scale or a text under another collation.
- **Greengage's `COPY (query) ... ON SEGMENT` in utility mode** (the
  change greengage-parquet, 2026-12-13). On the demo cluster built from
  7.x at 912e4628570, a session of the coordinator with
  `gp_role=utility` that runs `COPY (SELECT 1 AS one) TO
  '/dir/u_<SEGID>.csv' (FORMAT csv, on_segment)` dies by SIGSEGV in
  `copy_dest_receive`, a PANIC that restarts the cluster. The same copy
  with `FORMAT parquet` writes `u_-1.parquet`, as
  `test/greengage/input/parquet.source` shows. Suggested: confirm it on
  the commit CI builds and report it to Greengage.
- **Greengage's `COPY` of a change on every segment** (the change
  greengage-parquet, 2026-12-13). On the same cluster, with `optimizer`
  off, `COPY (DELETE FROM src WHERE id = 8 RETURNING id) TO
  '/dir/del_<SEGID>.csv' (FORMAT csv, on_segment)` over a distributed
  table crashes the coordinator's backend, and the cluster restarts.
  The module refuses such a copy with `FORMAT parquet`, `0A000`.
  Suggested: confirm it on the commit CI builds and report it to
  Greengage.
- **TessPack read again over an append-only table keeps memory**
  (the change greengage-gporca, 2026-12-15). A review found that the
  reader's rescan of a table append-optimized by row or by column keeps
  what the core's scan allocated for the previous pass: the core frees
  only the outer binding of a row on a rescan of a table by row, and
  keeps the allocations of the choice of its anchor column on one by
  column. A TessPack read many times, on a nested loop's inner side,
  over a wide table, then holds that memory until the query ends.
  `TessDynamicScan` ends each partition's scan and frees its memory, so
  it does not. Not reproduced. Suggested: a query that reads such a
  table again a thousand times, its memory before and after; if it
  grows, end the scan and begin it anew on a rescan, in memory of its
  own.
- **TessAgg's cost drops Greengage's penalty of a disabled hash
  grouping** (the change greengage-index-paths, 2026-12-16). Before
  PostgreSQL 18 the core disables a path by adding `disable_cost` to its
  cost. A review found that the node's grouping, which takes the core's
  hashed path as its template, costs itself anew from its input
  (`group_cost` in `nodes/agg_planner.c`), so that with `enable_hashagg`
  off on Greengage 7 a hashed grouping the core kept, having no other,
  loses the penalty and may look cheaper to the plan above it. The scan's
  ranking had the same loss and keeps the penalty now. Not reproduced.
  Suggested: a query whose only grouping is hashed under
  `enable_hashagg = off`, its cost with Tessera on and off; if the
  penalty is gone, carry it over as the ranking does.
- **Greengage keeps a lossy bitmap page's entry till the query's end**
  (the change greengage-index-paths, 2026-12-16). A review of the
  bitmap mode on PostgreSQL 12 found that Greengage's `tbm_iterate`
  takes each lossy page from `tbm_next_page`, which allocates a
  `PagetableEntry` for it (`src/backend/nodes/tidbitmap.c` of the
  fork), copies it into the iterator's result and never frees it. The
  core's `Bitmap Heap Scan` and `TessHeapScan`, which iterate the same
  way, keep one entry a lossy page, some kilobytes, until the query's
  memory goes: a bitmap of 100 000 lossy pages, read again in a loop,
  holds that many times over. A defect of the fork, not of Tessera;
  suggested: free the entry in `tbm_iterate`, in a patch of the fork.
- **An index scan in its order past the threshold on Greengage** (the
  change greengage-index-paths, 2026-12-16). In the family `index` on
  Greengage 7, `ix_order` reads 3 % of the rows by an index in its
  order, to an ordered Motion and a limit's offset, at 1.077 of the
  core's time, where the change's design allows 1.05; on PostgreSQL
  master it runs at 0.88. On a segment the rows of a range lie on a
  few pages in turns, written by three senders at once; the batch now
  pins a page once while fewer than eight others come between (it ran
  1.13 before). In a profile of the segment, the backend's count of a
  buffer's pins still takes three times the core's samples, which the
  profile does not explain, and the filter checks again the index's
  condition the core's scan checked. The statistics of the order,
  gathered over the segments together, show a correlation of 0.99 in
  `pg_stats` and do not tell the turns
  (`docs/benchmarks/2026-12-16-greengage-index-modes`). Suggested:
  leave out of the filter the conditions an exact index checked, which
  changes plans on every core; or leave such a scan to the core on
  Greengage; or accept it.
- **Two scans by an index alone past the threshold on Greengage** (the
  change greengage-index-paths, 2026-12-16). In the family `index`,
  `ios_sparse`, a count of 1 % of the rows in 0.45 ms, runs at 1.08 to
  1.20 of the core's time with the scan's mode by an index alone; in
  the base, with the core's scan under a `TessPack`, it ran at 1.109.
  `ios_fifth`, a count of 20 %, keeps the base's plan, Tessera's read
  of the whole table against the core's scan by an index alone, and
  runs at 1.13 to 1.42 (the base 1.188; PostgreSQL master 0.71). There
  Tessera's whole table takes 11.4 ms, the core's scan by an index
  alone 7.0 and Tessera's own mode by an index alone, with
  `enable_seqscan` off, 4.4: the ranking chooses the whole table, whose
  plan above the scan costs 4,808 against the core's 5,630, though the
  scan alone costs 9,540 against 5,304. In `ios_sparse` the nodes take
  as long as the core's, and the filter checks again the index's
  condition. Suggested: find why the ranking prefers the whole table
  there, on master too; for `ios_sparse`, leave out of the filter the
  conditions an exact index checked, as for `ix_order`.

## Decided against

Not future work: each was weighed and refused, or left to the core, with
the reason at the plan lines given. Proposing one again needs a new
fact. An idea that was measured and closed is in
[docs/hypotheses.md](../docs/hypotheses.md) instead.

- A guard of Tessera's join cost against the core's underestimate of a
  join on several keys (TPC-H Q9: lineitem with partsupp estimated at
  2392 rows, 6 M actual, then a nested loop of 6 M index probes). The
  estimate is the core's, and with workers the core alone takes the
  same plan: left to the core's planner (the maintainer, 2026-11-02).
- MemorySanitizer for the reads of bytes nothing wrote: it needs every
  library a backend runs built with it, ICU and Rust's standard library
  among them, a nightly Rust, and a patch of PostgreSQL's memory
  contexts of its own, while Memcheck needs only PostgreSQL's own
  annotations and runs the suites but the longest in CI in under half
  an hour (the maintainer, 2026-12-06).
- A patch of PostgreSQL for the 6 bytes of padding of a row's header,
  which a tuplestore leaves unwritten when it reads the row back from
  its file and a hash join or a hash aggregate then writes to its own:
  nothing reads them back, and the job of Memcheck suppresses its
  report (the maintainer, 2026-12-06).
- On Greengage, a `FILTER` of a `DISTINCT` aggregate, which the stage
  that counts the argument after its duplicates are dropped would apply,
  as no combining stage does: a rare form, whose general case needs the
  filter's result carried through the stage that drops duplicates. It
  comes back if the stages over TupleSplit take it as they are, since
  the core moves such a filter into TupleSplit where it splits several
  `DISTINCT` aggregates (the maintainer, 2026-12-13).
- On Greengage, a set operation in a correlated subquery, whose rows
  stay where the outer query runs: the subquery runs again for each
  outer row, where batches gain little, and its plan must keep the
  parameters and the `Material` above a Motion (the maintainer,
  2026-12-13).
- On Greengage, `TessLimit` over `INTERSECT` or `EXCEPT` of PostgreSQL
  12, whose rows carry their side's flag past the operation's columns:
  the set operation below can be Tessera's already, and only the limit's
  own row node stays the core's (the maintainer, 2026-12-13).
- Batches longer than 64 rows; parallel RIGHT and FULL joins without the
  shared table (4.27, line 2127).
- An own radix sort; an external crate only when clearly better and
  widely used (5.7, lines 3909–3913).
- Compression of spill files (5.6, lines 3746–3750); a skew table for
  the join's spill (4.27, lines 2162–2163).
- Sorted DISTINCT and DISTINCT ON (5.9, line 4051); MergeAppend with
  Unique for UNION (5.11, lines 4169–4170).
- TID scans, and skipping the recheck on exact pages (6.4а, lines 5306,
  5319–5320); a Gather with one copy (6.4в, line 5981).
- A hash join payload wider than 64 inner columns (4.27, lines
  2105–2106; line 6001).
- GROUPING SETS, ILIKE, upper and lower outside ASCII, md5, JSON (4.21,
  lines 982, 1012–1013). Regular expressions left this list on
  2026-11-30 and 2026-12-02, when the maintainer took `pg-regex` and
  queued the batch functions on it; what they leave to the core is
  written in their entries.
- Float sums in another order of addition than the core's (4.21, lines
  1306–1308).
- A general rule that narrows a constant against a widened column (4.20,
  lines 892–893); a NEON kernel for blending by a mask (4.20, line 927).
- Row layouts and condition logic moved to Rust (4.23, lines 1522–1523);
  the key dictionary moved to Rust unless the crosscheck finds errors
  there (9.17, lines 7135–7137).
- A filter in the hash table's bucket: done and rolled back, the Bloom
  filter took its place (5.1, lines 2967–2980).
- The heap deform cursor rewritten in Rust or vectorized (6.1, line 5187).
- The refresh functions and the throughput part of TPC-H (8.1, lines
  6242, 6325); tuning constants by TPC-H (8.10, lines 6581–6582).
- cbindgen, Rust under ASan, a mutation tool for C, the parallel
  build's automata in Rust, overflow checks in the release profile,
  `-Werror` by default (section 9, lines 7367–7376). Kani, refused
  there too, came back: docs/kernels.md, "Proofs by Kani".
- Kani proofs of the prepared divisors by a multiplier: on Kani 0.68
  and CBMC 6.11 none finished in 300 s, as a 16-bit copy or at 32 or
  64 bits, any divisor or a fixed one, with z3 too; their tests stay
  (the maintainer, 2026-11-03).
- An Instruments template to count a backend's instructions (4.16, line 602).
- A late worker of a shared build that spilled joining the rounds,
  whether by going round the partitions on disk after the build's last
  phase or by keeping every participant on the build's barrier as the
  core does: a rare path no test reaches, or a move of the RIGHT and
  FULL joins' tail, for help a worker of a parallel append mostly gives
  to the next child anyway (pull request 52).
