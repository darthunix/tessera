# Benchmark runs

Summaries of full runs of the PostgreSQL-level benchmarks of
[`bench/pg`](../../bench/pg/README.md), of the queries derived from
TPC-H of [`bench/tpch`](../../bench/tpch/README.md) and of the counts
of the kernels' benchmarks of
[`crates/tessera-capi/benches`](../../crates/tessera-capi/benches/README.md),
with the plans of the cases the README cites, newest first:

- [2026-12-10, constraints in batches,
  `regexp-constraints`](2026-12-10-regexp-constraints/README.md): the
  family `regexp`'s thirteen cases of anchors anywhere, `\A` and `\Z`
  and the bounds of a word under `"C"` and `pg_c_utf8`, beside their
  twins, against their base, cycles and instructions, and two timed
  runs; the counts of the controls before them, as the walks and then
  the shared paths of the first match changed; and `pg-regex-check
  count` of the crate alone, in steps at the default budget and in
  cycles; 0.037 to 0.604 of the base's cycles for the cases the crate
  computes, and 1.053 for every row given up past ASCII; Apple M5 Pro,
  PostgreSQL 19rc2.
- [2026-12-10, Tessera on Greengage 7](2026-12-10-greengage/README.md):
  the queries derived from TPC-H at scale factor 1 and ClickBench's 43
  over 10 M rows, on a demo cluster of three primaries, over heap
  tables and append-optimized ones by row and by column, against
  Greengage's executor under the same planner; by the geometric mean
  0.476, 0.426 and 0.366 of its time in TPC-H, 0.631, 0.322 and 0.348
  in ClickBench, every answer the same; Apple M5 Pro, Greengage 7.x.
- [2026-12-08, classes of characters in batches,
  `regexp-class-escapes`](2026-12-08-regexp-class-escapes/README.md):
  the family `regexp`'s twelve cases of `\d`, `\s`, `\w` and named
  classes under `"C"`, `pg_c_utf8` and `"und-x-icu"`, their twins
  without a class, the controls and the guards against their base,
  cycles and instructions, and one timed run; the machine code of the
  kernels; the probe of the classes by the core's test and the first
  execution of a query in a new session; and `pg-regex-check count` of
  the crate alone, in steps at the default budget and in cycles; 0.065
  to 0.503 of the base's cycles, 0.630 to 1.013 of a twin's; Apple M5
  Pro, PostgreSQL 19rc2.
- [2026-12-07, ClickBench over a heap table against the
  core](2026-12-07-clickbench-heap/README.md): the 43 queries over 10 M
  rows of `hits` in a heap in memory, ClickBench's parallel settings
  for PostgreSQL, `tessera.enable` on against off, the medians of five
  readings; 0.668 of the core's time by the geometric mean, 21.1 s
  against 42.8 s in all, faster on 40 queries, 2.1 to 6.3 times on
  seven, Q10 1.08 slower; Apple M5 Pro, PostgreSQL 19rc2.
- [2026-12-06, `COPY ... TO` a Parquet file in parallel,
  `parquet-copy-parallel`](2026-12-06-parquet-copy-parallel/README.md):
  the family `copy` with workers, four tables of 285 to 920 MB and one
  at the floor of a copy in parallel, 17 MB, to Parquet with two and
  four workers against the backend alone, cycles of all processes,
  instructions, times, groups and sizes; 1.04 to 1.13 of the cycles,
  0.38 to 0.43 of the time with two workers and 0.27 to 0.35 with four,
  the floor 1.14 of the cycles and 0.70 of the time; Apple M5 Pro,
  PostgreSQL 19rc2.
- [2026-12-06, range fusion and shared arguments of
  aggregates](2026-12-06-range-fusion-and-shared-arguments/README.md):
  two hypotheses of [hypotheses.md](../hypotheses.md) bounded from
  above by pairs of queries over TPC-H's `lineitem` at scale factor 1,
  cycles and instructions by pg_pmu, one process, in two counts; range
  fusion about 2.7 % of Q6's cycles by the median, a shared product at
  most 8.6 % of Q1's; Apple M5 Pro, PostgreSQL 19rc2.
- [2026-12-06, reading a numeric without a
  division](2026-12-06-numeric-reading-division/README.md): two
  candidates that replace `Decimal::read`'s division by a power of ten
  with a multiply by its reciprocal, an idea of pg_genexec, counted
  against their base in the cases of `aggfold` and `anyagg` that read
  a numeric, cycles and instructions, with the machine code on ARM
  and x86-64: a table for 10^1 to 10^18, 1.017 to 1.053 of the base's
  cycles where a numeric is read almost alone; a multiply for 10, 100
  and 1000 alone, 0.996 in ten rounds, within the moves of its
  controls; neither confirmed; Apple M5 Pro, PostgreSQL 19rc2.
- [2026-12-06, a top-N by count past a floor,
  `agg-count-floor`](2026-12-06-agg-count-floor/README.md): ClickBench's
  queries of the form and those sorted by a distinct count, the base
  against the branch with pg_duckdb beside, four tries of the switch
  and the filters with their profiles, and the build kept again in one
  session: Q33 0.39 and Q16 0.74 of the base's cycles, the others
  0.99 to 1.02; `bench/pg`'s families of grouping by cycles and
  instructions, the same instructions; the machine code of the
  benchmark programs, the kernels and the nodes; Apple M5 Pro,
  PostgreSQL 19rc2.
- [2026-12-06, matching without regard to case in batches,
  `regexp-case-insensitive`](2026-12-06-regexp-case-insensitive/README.md):
  the family `regexp`'s ten cases of `~*`, `regexp_like`, `regexp_match`
  and `regexp_replace` with `i` under named collations, their twins with
  regard to case, the controls and the guards against their base,
  cycles and instructions, in a first count and a recount after a
  guard's fix, and one timed run; the machine code of the kernels; and
  `pg-regex-check count` of the crate alone, in steps at the default
  budget and in cycles, with regard to case and without it; 0.045 to
  0.475 of the base's cycles, at most 1.32 of a twin's; Apple M5 Pro,
  PostgreSQL 19rc2.
- [2026-12-05, `COPY ... TO` a Parquet file,
  `parquet-copy`](2026-12-05-parquet-copy/README.md): the family
  `copy`, thirteen cases of eight to 60 columns, to Parquet against the
  core's CSV and binary `COPY` of the same rows and against pg_duckdb's
  `COPY` to Parquet, cycles, instructions, times and sizes, with
  profiles of three cases; 0.49 to 0.97 of CSV's cycles but for the
  wide table, 1.40 to 1.50, and the URLs with Snappy, 1.15 to 1.18;
  then recounted by `cargo ab` after the writer chose its dictionaries
  from the first rows, with a fourteenth case: the wide table 0.37 to
  0.39 of its cycles before, 0.53 to 0.58 of CSV's, every case at most
  CSV's but the URLs with Snappy; Apple M5 Pro, PostgreSQL 19rc2.
- [2026-12-05, the forms of `regexp_replace` with the flag `g`, a
  start and a count in batches,
  `regexp-replace-forms`](2026-12-05-regexp-replace-forms/README.md):
  the family `regexp`'s cases of `g`, of a start and of `N`, its
  guards, and its cases of `regexp_replace`, of the filters and of the
  matches against their base, cycles and instructions, in a first count,
  a recount after the old paths' costs were cut and a count of a start
  after its first match was searched by a batch; and `pg-regex-check
  count`, the calibration of the default of `tessera.regexp_call_budget`
  and its validation over the worst cases and the family's strings;
  Apple M5 Pro, PostgreSQL 19rc2.
- [2026-12-03, ClickBench against pg_duckdb at equal
  memory](2026-12-03-clickbench-equal-memory/README.md): every query of
  ClickBench over `hits.parquet`, Tessera at `main` 38d89d42 against
  pg_duckdb, Tessera with 4 GB for its hash tables and pg_duckdb with
  4 GB, cycles by pg_pmu;
  Tessera at 1.19 times pg_duckdb's cycles by the geometric mean of 43
  queries, 1.20 over the 42 counted on 2026-11-29, then 1.41; Apple M5
  Pro, PostgreSQL 19rc2.
- [2026-12-02, filters and matches by a pattern in batches,
  `regexp-match-batch`](2026-12-02-regexp-match-batch/README.md):
  the family `regexp`'s filters by `~`, `!~` and `regexp_like`, its
  `regexp_match`, piece and `substring`, and its cases of
  `regexp_replace` against their base, cycles and instructions, and the
  bound of a call of `pg-regex` that answers only "matches"; Apple M5
  Pro, PostgreSQL 19rc2.
- [2026-12-02, `regexp_replace` in batches,
  `regexp-replace-batch`](2026-12-02-regexp-replace-batch/README.md):
  ClickBench's Q29 over `hits.parquet` with Tessera and pg_duckdb, the
  family `regexp` against its base, and the count of compiling; Apple
  M5 Pro, PostgreSQL 19rc2. The runs of 2026-11-28 and 2026-11-29 are
  not listed here yet.
- [2026-11-27, integers of a window converted for the rows asked,
  `parquet-integer-columns`](2026-11-27-parquet-integer-columns/README.md):
  ClickBench's Q3, Q4, Q7 and Q28 over `hits.parquet` at 0 workers, Q3
  with Tessera off as a guard and Q1 off as the control, the base and
  the end in turns, against `119e8c93`, cycles deciding, pg_duckdb's
  beside them, with times and profiles of Q3; Q3 20 per cent fewer
  cycles, Q4 18, Q7 35 to 36, Q28 0.2 to 1.2, the control within 0.6;
  Q3 with Tessera off unsettled by the plan's spread, its instructions
  unchanged.
- [2026-11-27, the Parquet node's batch arrays kept for the scan,
  `parquet-batch-arrays`](2026-11-27-parquet-batch-arrays/README.md):
  ClickBench's Q1, Q3, Q7 and Q28 over `hits.parquet` at 0 workers and
  Q1 with Tessera off as the control, the base and the end in turns,
  against `201f2bee`, cycles deciding, pg_duckdb's beside them, with
  profiles of Q1 and Q3; Q1 54 to 58 per cent fewer cycles, unsettled
  by the plan's spread, Q3 6 to 7, Q7 10 to 11, Q28 1.5 to 1.8, the
  control within 0.2.
- [2026-11-26, extremes and keys of the word types,
  `agg-date-min-max`](2026-11-26-agg-date-min-max/README.md): the
  cases of `anyagg` and `wordkey` the change adds and their twins, and
  ClickBench's Q7, Q3 and Q1 over `hits.parquet` at 0 workers, the base
  and the end in turns, against `f708ef0d`, cycles deciding,
  pg_duckdb's beside them; the extremes 44 to 54 per cent fewer cycles
  without groups and 25 with them, `DISTINCT` in them 81 to 91, the
  comparisons, sorts and keys of `time` and `money` 52 to 83, Q7 43 to
  44, the twins and controls within 2; `key_time_distinct`
  unsettled by the plan's spread; `g_group_minmax_dates` 10.5 per cent
  above the twin of one column the plan named, 0.4 above a twin of the
  same layout.
- [2026-11-25, page headers through a buffer,
  `parquet-page-headers`](2026-11-25-parquet-page-headers/README.md):
  seven of ClickBench's queries over `hits.parquet` counted at 0
  workers, the base and the end in turns, against `fc6b0208`, cycles
  deciding, pg_duckdb's beside them; Q8 19 to 24 per cent fewer cycles
  in three pairs, unsettled by the plan's spread, Q11 7 to 8, Q2 3 to
  7, the rest within 2 or below their spread; buffers of 256 bytes and
  8 KiB no better than 1 KiB.
- [2026-11-25, the reader's decoder of Snappy,
  `parquet-snappy`](2026-11-25-parquet-snappy/README.md): eight of
  ClickBench's queries over `hits.parquet` counted at 0 workers, the
  base and the end in turns, pg_duckdb's cycles beside them, against
  `d16e43c8`, cycles deciding; Q28 25 per cent fewer cycles, Q26 12 to
  15, Q22 28 to 34, Q8 3 per cent more instructions and up to 2.4 more
  cycles in a clean pair; and the decoder against `snap`'s and DuckDB's
  on the file's pages, Apple M5 Pro, PostgreSQL 19.

- [2026-11-24, strings read by views,
  `parquet-string-views`](2026-11-24-parquet-string-views/README.md):
  ClickBench's queries over `hits.parquet` counted at 0 workers, Q34
  and Q35 in pairs, pg_duckdb's cycles beside them, against
  `2f08e7db`; Q28 11.8 per cent fewer instructions, Q26 10.1, Q21 18.2,
  no query more, Apple M5 Pro, PostgreSQL 19.

- [2026-11-24, the sort by bytes, stage 4 of
  `text-keys-by-bytes`](2026-11-24-text-keys-by-bytes-sort/README.md):
  ClickBench's queries over `hits.parquet` counted at 0 workers, Q34
  and Q35 in pairs, pg_duckdb's cycles beside them, and the heap's
  families `sort` and `anykey`, against `9c76fd3e`; Q26 12.4 per cent
  fewer, short of the plan's 15, and its profile, Apple M5 Pro,
  PostgreSQL 19.

- [2026-11-24, the string functions by bytes, stage 3 of
  `text-keys-by-bytes`](2026-11-24-text-keys-by-bytes-functions/README.md):
  ClickBench's queries over `hits.parquet` counted at 0 workers, Q34
  and Q35 in a pair, pg_duckdb's cycles beside them, and the heap's
  families `sort`, `anykey` and `rowwise`, against `f8ee89ef`; Q28 28
  per cent fewer, the four tries of the way there, the heap's `LIKE`
  1.1 per cent more, Apple M5 Pro, PostgreSQL 19.

- [2026-11-24, the Parquet reader's bytes form written in
  place](2026-11-24-parquet-reader-allocs/README.md): the strings'
  queries of ClickBench over `hits.parquet` counted at 0 workers, the
  others as controls, Q34 and Q35 in a pair, against `a3420684`; a
  first try whose loop over rows called out of line, Apple M5 Pro,
  PostgreSQL 19.

- [2026-11-24, TessAgg's keys by bytes, stage 2 of
  `text-keys-by-bytes`](2026-11-24-text-keys-by-bytes-keys/README.md):
  ClickBench's queries over `hits.parquet` counted at 0 workers, Q34
  and Q35 in pairs, and the heap's families `sort` and `anykey`,
  against `76d43940`; Q13's miss of the plan's 15 per cent, the first
  count's two excesses and their fixes, Apple M5 Pro, PostgreSQL 19.

- [2026-11-23, the bytes form, stage 1 of
  `text-keys-by-bytes`](2026-11-23-text-keys-by-bytes-form/README.md):
  ClickBench's 43 queries over `hits.parquet` counted at 0 workers, and
  the heap's families `sort` and `anykey`, against `531b5d7d`; the
  first count's excess and its two fixes, Apple M5 Pro, PostgreSQL 19.

- [2026-11-23, DISTINCT sets past the
  limit](2026-11-23-agg-distinct-spill/README.md): the cycles of the
  new cases of `spill`, of the path that fits against `main` and of
  ClickBench's Q9 and Q10, Apple M5 Pro, PostgreSQL 20devel and 19rc2,
  the change `agg-distinct-spill` against 75fb4ba4.
- [2026-11-22, the sums of `bigint` values of 19
  digits](2026-11-22-agg-int128/README.md): the counts of the family
  `anyagg` with its cases of 19 digits and their twins of 18, the
  times of Tessera on and off, and the machine code of the kernels,
  Apple M5 Pro, PostgreSQL 20devel, the change `agg-int128` against
  `624937e9`.
- [2026-11-22, ClickBench over Parquet, stage
  2](2026-11-22-clickbench-stage2/README.md): the 17 queries that read
  no string, over ten of its files and over `hits.parquet`, Tessera on
  and pg_duckdb at 0 and 8 workers, Tessera off over the ten files, and
  the cycles and instructions of Tessera and DuckDB, Apple M5 Pro,
  PostgreSQL 19, the change `parquet-fdw` at `7d3fdf4c`.
- [2026-11-22, ClickBench over Parquet, stage
  1](2026-11-22-clickbench-stage1/README.md): Q1 to Q7 over ten of its
  files and over `hits.parquet`, Tessera on and off and pg_duckdb at 0
  to 8 workers, and the cycles and instructions of Tessera and DuckDB,
  Apple M5 Pro, PostgreSQL 19, the change `parquet-fdw` at `256e0df5`.
- [2026-11-20, row counts checked on whole words of the
  aggregates](2026-11-20-row-counts/README.md): the counts of
  `aggregate_int32` and `aggregate_int64` of two places of the check,
  and of the second with every function aligned, the Intel Mac and
  Apple M5 Pro, against `106740d6`.
- [2026-11-03, a walk that keeps the columns read behind
  it](2026-11-03-deform-past-varlena/README.md): TPC-H serial and with
  two workers, the probes of the rule and of the step for a one-byte
  header, the families tax and win, Apple M5 Pro, PostgreSQL master,
  the change `deform-past-varlena` against `06297a9f`.
- [2026-11-03, index lookups by batch in the hash
  join](2026-11-03-batch-index-join/README.md): the family indexjoin,
  the calibration lookupcost, TPC-H serial and with two workers, Apple
  M5 Pro, PostgreSQL master, the change `batch-index-join` against
  `b6ddc7ea`.
- [2026-11-03, inputs the predictor cannot
  learn](2026-11-03-bench-unlearned-inputs/README.md): the pilot of
  the forms and the runs of identical sides of every program whose
  cases drawn at random took a ring of inputs, the Intel Mac and Apple
  M5 Pro, the change `bench-unlearned-inputs`.
- [2026-11-02, the join's key filter first, and for small
  tables](2026-11-02-early-key-filter/README.md): TPC-H Q19 and Q21
  serial and with two workers, the join family, Apple M5 Pro,
  PostgreSQL master, the change `early-key-filter` against `16128ec2`.
- [2026-11-02, a right anti join in
  TessHashJoin](2026-11-02-right-anti-join/README.md): TPC-H Q22 serial
  and with two workers, the join family, Apple M5 Pro, PostgreSQL
  master, the change `right-anti-join` against `4b905b62`.
- [2026-11-02, smallint arithmetic, the date bound and the
  zone](2026-11-02-int2-and-date-bounds/README.md): six cases of the
  family `win` and the counts of `arith_int32`, Apple M5 Pro,
  PostgreSQL master 0497318e442, the change
  `int2-and-date-bounds-in-rust` against c14180a5, and the attempt of
  the zone in rounds it left out.
- [2026-11-02, a char(n) scalar trimmed
  once](2026-11-02-bpchar-constant-compare/README.md): TPC-H Q19, Q12
  and Q10, Apple M5 Pro, PostgreSQL master, the change
  `bpchar-constant-compare` against `12e35e04`.
- [2026-11-02, a row's columns without walking it
  again](2026-11-02-deform-without-restarts/README.md): restarts of the
  deform and times of TPC-H and the family `win`, Apple M5 Pro,
  PostgreSQL master, the change `deform-without-restarts` against
  `74d7e398`.
- [2026-11-02, keys hashed by their
  bytes](2026-11-02-native-key-hashes/README.md): profiles and times on
  battery of TPC-H Q1 and the family `anykey`, Apple M5 Pro,
  PostgreSQL master, the change `native-key-hashes` against `7978d70a`.
- [2026-11-01, partial grouping by dictionary
  keys](2026-11-01-partial-keys/README.md): TPC-H Q1 with two workers
  and the family `anykey`, Apple M5 Pro, PostgreSQL master, the change
  `partial-dictionary-keys` against `ee33f2e4`.
- [2026-11-01, table growth](2026-11-01-table-growth/README.md): the
  times and the memory of how a table in memory grows, the change
  `table-growth-one-owner` against the commit of its cases, Apple M5
  Pro, PostgreSQL master 0497318e442, Tessera a0953475.
- [2026-11-01, spill](2026-11-01-spill/README.md): the counters of the
  spill's kernels and times of its reads of text, the base of later
  comparisons of the spill, Apple M5 Pro, PostgreSQL master
  0497318e442, Tessera at the commit of task 2.12 of `spill-crate`.
- [2026-10-02, TPC-H](2026-10-02-tpch/README.md): the 22 queries derived
  from TPC-H at scale factor 1 (`bench/tpch`), Apple M5 Pro, PostgreSQL
  master 311df1dc, Tessera 1f6a7e7.
- [2026-10-01](2026-10-01/README.md): every family, Apple M5 Pro,
  PostgreSQL master 311df1dc, Tessera 0e27e8e.
