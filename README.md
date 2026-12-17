# Tessera

[![CI](https://github.com/darthunix/tessera/actions/workflows/ci.yml/badge.svg)](https://github.com/darthunix/tessera/actions/workflows/ci.yml)

Tessera is a batch executor for PostgreSQL, built as extensions. It
runs analytical queries over your heap tables and Parquet files in
batches of 64 rows, inside a stock server.

**Status:** under active development, not ready for production.
PostgreSQL 18, 19 and master, on Linux x86-64 and macOS arm64.

- **Faster, without a fork.** Filters, aggregates and hash joins over
  heap tables run 1.5 to 5 times faster than PostgreSQL's own
  executor, 3 times typically. No patch and no copy of the data: four
  modules load into an unmodified server. Vector kernels, which work
  on several values in one instruction, use NEON on ARM, and AVX2 on
  x86-64 where the processor has it.
- **Partitions pruned as the query runs.** Like PostgreSQL, by the
  query's parameters and subqueries; unlike it, also by the keys a
  hash join has built, so the join reads only the partitions those
  keys can match
  ([partition pruning](openspec/specs/partition-pruning/spec.md)).
- **Cold data in Parquet.** `COPY ... TO ... (FORMAT parquet)` writes a
  table or an old partition to a Parquet file, in parallel. A foreign
  table, PostgreSQL's way to read data kept outside its tables, reads
  the file back in batches, beside the heap, in one plan.
- **A base to build on.** A small module, the bridge, keeps registries
  of plan nodes, batch functions and data sources. Tessera's own nodes
  and its Parquet support are modules over its public C API, and yours
  can be too.
- **Beyond PostgreSQL.** Tessera builds on Greengage 7, experimentally:
  an MPP fork of PostgreSQL, where a cluster of servers runs one query
  together.

## See it

A hash join of 2 M rows with 100 k, counted. With Tessera every node of
the plan works in batches; without it, PostgreSQL's own plan runs:

```
-- tessera.enable = on: 22.6 ms
Custom Scan (TessAgg)
  ->  Custom Scan (TessHashJoin)
        Hash Cond: (f.fk = d.id)
        ->  Custom Scan (TessHeapScan) on bench_fact f
        ->  Custom Scan (TessHeapScan) on bench_dim d

-- tessera.enable = off: 114.4 ms
Aggregate
  ->  Hash Join
        Hash Cond: (f.fk = d.id)
        ->  Seq Scan on bench_fact f
        ->  Hash
              ->  Seq Scan on bench_dim d
```

The times are medians of 31 runs on an Apple M5 Pro
([the run](docs/benchmarks/2026-10-01/README.md), with its
[plans](docs/benchmarks/2026-10-01/cited-plans.md)). Batch nodes are
`CustomScan` nodes. Where Tessera has no node for a part of a plan,
PostgreSQL's node runs it, and `TessPack` turns its rows into batches
for the batch nodes above, so one plan mixes both.

## Quick start

Tessera builds from source against PostgreSQL 18, 19 or master. It
needs the server's headers and `pg_config`, a C compiler, `make`, and
[rustup](https://rustup.rs/), which installs the Rust toolchain the
repository selects.

```sh
export PG_CONFIG=/path/to/postgresql/bin/pg_config
make
make install       # make clean first when switching installations
```

Preload the modules, the bridge first, and restart the server. Leave
out `tessera_parquet` if you need no Parquet files:

```
shared_preload_libraries = 'tessera, tessera_nodes, tessera_kernels, tessera_parquet'
```

Then run a query with Tessera and without it:

```sql
CREATE EXTENSION tessera;
CREATE TABLE demo AS
  SELECT g AS id, g % 1000 AS x FROM generate_series(1, 5000000) AS g;
VACUUM ANALYZE demo;

EXPLAIN ANALYZE SELECT x, count(*), sum(id) FROM demo GROUP BY x;
SET tessera.enable = off;   -- the same query, PostgreSQL's plan
EXPLAIN ANALYZE SELECT x, count(*), sum(id) FROM demo GROUP BY x;
RESET tessera.enable;
```

Queries need no change. The planner takes a batch path where Tessera
has one and its cost model finds it cheaper.

## Keep cold partitions in Parquet

An old partition becomes a Parquet file in one transaction, and the
partitioned table goes on reading it:

```sql
CREATE EXTENSION tessera_parquet;
CREATE SERVER parquet FOREIGN DATA WRAPPER tessera_parquet;

BEGIN;
LOCK TABLE events_2024_01 IN SHARE MODE;
COPY events_2024_01 TO '/cold/events_2024_01.parquet' (FORMAT parquet);
ALTER TABLE events DETACH PARTITION events_2024_01;
CREATE FOREIGN TABLE events_2024_01_pq (LIKE events) SERVER parquet
  OPTIONS (files '/cold/events_2024_01.parquet');
ALTER TABLE events ATTACH PARTITION events_2024_01_pq
  FOR VALUES FROM ('2024-01-01') TO ('2024-02-01');
DROP TABLE events_2024_01;
COMMIT;
```

A query over `events` then reads the heap partitions and the file in
one batch plan, and pruning skips the file when the query does not
need it. Know the limits first:

- The cold partition is read-only: a write that reaches it fails, and
  the parent can have no unique index.
- The file lives outside the cluster: WAL, replicas and
  `pg_basebackup` do not carry it. If the transaction rolls back, the
  file stays and the partition is as it was.
- Local files only, compressed with Snappy or not at all. Columns of
  `numeric`, `uuid`, `jsonb` and arrays cannot be written yet.

The same wrapper reads other local Parquet files in place, of the
codecs and types [docs/parquet.md](docs/parquet.md) lists.

## How it works

- **Batches of 64 rows.** A node passes a batch per call, not a row.
  The heap scan takes from a page only the columns the query needs,
  and kernels run over a column in tight loops, on NEON or AVX2.
- **A hash table made for batches.** A join or a grouping looks up a
  whole batch of keys together: the rows walk their chains in step,
  so their waits for memory overlap. Records hold no addresses, so
  the same bytes serve one process, the workers of a parallel join
  over shared memory, and a file on disk
  ([hash table](openspec/specs/hash-table/spec.md)).
- **A Bloom filter of a join's keys.** Where most rows will find no
  pair, a hash join by integer keys hands a Bloom filter of its keys
  to the filter below it, which drops those rows before its costlier
  conditions run ([key filter](openspec/specs/key-filter/spec.md)).
- **Spilling to disk.** A hash join, a grouping or a sort that outgrows
  its memory limit writes its memory to temporary files, in partitions
  by the hash or in sorted runs, and reads them back a part at a time.
  The format is checked as it is read, so a damaged file is an error
  ([spill](docs/spill.md)).

## Three questions

### Will it crash?

- **It behaves like a PostgreSQL node.** Memory follows `work_mem`,
  with hash tables and sorts spilling to temporary files; cancel and
  `statement_timeout` reach its loops; errors carry PostgreSQL's
  codes, and a damaged temporary file raises one.
- **The kernels are Rust.** Four of Tessera's crates forbid `unsafe`
  code; the others keep it in a few modules: SIMD, the hash table, the
  Snappy decoder, shared memory and the C boundary. Miri, which finds
  undefined behavior as tests run, runs the tests of the hash table,
  the decoder and the C boundary. A panic becomes a PostgreSQL error.
- **Checked in CI:** over a hundred Kani proofs, each of a property for
  every input up to a bound; a loom model, every order of the threads'
  steps, of the shared hash table; property tests; and the SQL suites
  under AddressSanitizer, with PostgreSQL patched so that ASan sees
  every `palloc`'d chunk, and under Valgrind.

### Are the answers right?

- **Your data stays PostgreSQL's.** Tessera never writes to your
  tables: writes and `FOR UPDATE` run in PostgreSQL's nodes. It reads
  the same pages under the same snapshot, and PostgreSQL decides
  which rows are visible, so a query sees what PostgreSQL's plan
  would.
- **Compared with PostgreSQL.** The regression suites run about a
  thousand queries with Tessera on and off and require the same rows.
  The runs under the sanitizers measure how much of the C and Rust
  code the tests reach.
- **Random queries.** Every pull request runs 3,000 generated queries
  with Tessera on and off, and every night 20,000 more with a new seed.
- **Fuzzing**, random inputs, of the regular-expression engine, the
  hash table, the spill format and the Snappy decoder, every night.
- **TPC-H answers** are checked against the published ones.

The same rows do not always print the same: the last digits of a
`double precision` sum depend on the order of its rows, in
PostgreSQL's own parallel plans too. [How Tessera is
tested](docs/testing.md) lists every check.

### How fast is it?

Each figure compares one server, one machine and the same data with
`tessera.enable` on and off, unless it says otherwise. All were taken
on an Apple M5 Pro, with the data in memory; none yet on an x86-64
server.

- **Heap tables**, 190 cases: filters and aggregates 1.5 to 5 times
  faster, 3 typically; hash joins by integer keys 3 to 5, and 15 to
  18 where the join prunes partitions by its keys; sorts by integers 2
  to 4, by text 1.2 to 1.9; reads through indexes 1 to 3.5.
  With two workers the gain is about two thirds of the serial one
  ([run](docs/benchmarks/2026-10-01/README.md)).
- **TPC-H-derived queries**, scale factor 1: the 20 that finish within
  30 s are all faster, 1.1 to 3 times, 1.7 by the geometric mean; two
  run out of time in both modes
  ([run](docs/benchmarks/2026-10-02-tpch/README.md)).
- **ClickBench over a heap table**: all 43 queries over 10 M rows in
  memory, with the parallel plans of ClickBench's settings. 1.5 times
  faster by the geometric mean, half the total time; 2 to 6 times on
  the 7 queries that group into many groups; faster on 40 of 43
  ([run](docs/benchmarks/2026-12-07-clickbench-heap/README.md)).
- **ClickBench over Parquet**: its 17 queries that read no strings,
  over 10 M rows, run 1.2 to 30 times faster than PostgreSQL reading
  the same files row by row, 8 by the geometric mean, serially; with
  eight workers about 4, and one query slower
  ([run](docs/benchmarks/2026-11-22-clickbench-stage2/README.md)).
  Against pg_duckdb over all 43 queries and 100 M rows, one process
  each: 1.19 times DuckDB's CPU cycles by the geometric mean, fewer on
  14 queries
  ([run](docs/benchmarks/2026-12-03-clickbench-equal-memory/README.md)).
- **Greengage 7**, a demo cluster of three segments on the same
  machine, against Greengage's executor under the same planner:
  queries derived from TPC-H 2.1 to 2.7 times faster by the geometric
  mean, by the storage of the tables, and ClickBench's 43 queries 1.6
  to 3.1 times
  ([run](docs/benchmarks/2026-12-10-greengage/README.md)).
- **Slower:** a sort that feeds a window function, about 1.2 times;
  one ClickBench query over the heap, 1.08 times; planning, a few
  hundredths of a millisecond more.

[docs/benchmarks](docs/benchmarks/README.md) lists every run, newest
first, with its commit, machine and method.

## What runs in batches

What Tessera lacks, it leaves to PostgreSQL: a part of a plan to
PostgreSQL's node, an expression to a call a row at a time inside the
batch node. Only a Parquet column of a codec or a type the reader
lacks fails the query that reads it.

**batch**: a batch node computes it over 64 rows at once. **row**:
PostgreSQL's own function computes it a row at a time, inside a batch
node, so the plan stays in batches. **core**: PostgreSQL's own node.

| What                                   | How   | Node                     |
|----------------------------------------|-------|--------------------------|
| Heap scans, by index and bitmap too    | batch | `TessHeapScan`           |
| Parquet files                          | batch | `TessParquetScan`        |
| Comparisons, arithmetic, `IN`, `CASE`  | batch | `TessFilter`             |
| `LIKE`, `~`, `SIMILAR TO`              | batch | `TessFilter`             |
| `regexp_like`, `_match`, `_replace`    | batch | `TessFilter`             |
| `ILIKE`, `upper`, other functions      | row   | `TessFilter`             |
| `count`, `sum`, `avg`, `min`, `max`    | batch | `TessAgg`                |
| Other built-in aggregates              | row   | `TessAgg`                |
| `GROUP BY`, `DISTINCT`                 | batch | `TessAgg`                |
| Hash joins: inner, outer, semi, anti   | batch | `TessHashJoin`           |
| `ORDER BY`, top-N                      | batch | `TessSort`               |
| `LIMIT`                                | batch | `TessLimit`              |
| Partitions, `UNION ALL`                | batch | `TessAppend`             |
| Partitions pruned as the query runs    | batch | `TessAppend`             |
| Partitions pruned by a join's keys     | batch | `TessHashJoin`           |
| `UNION`, `INTERSECT`, `EXCEPT`         | batch | `TessAgg`                |
| Parallel query                         | batch | `TessGather`, `TessSend` |
| Parallel `ORDER BY`                    | batch | `TessGatherMerge`        |
| Window functions, grouping sets        | core  |                          |
| Ordered aggregates, `WITHIN GROUP`     | core  |                          |
| Nested loop, merge and right semi join | core  |                          |
| Top-N by a floating-point first key    | core  |                          |
| `INSERT`, `UPDATE`, `DELETE`           | core  |                          |

Types in batches: `smallint`, `integer`, `bigint`, `boolean`, `real`,
`double precision`, `numeric`, `text`, `varchar`, `char(n)`, `date`,
`timestamp` and `timestamptz`. [What stays with the
core](docs/limitations.md) gives the details, and the suite
`test/sql/coverage.sql` prints how each form runs.

## Build on Tessera

```
  your extension    tessera_parquet    tessera_nodes    tessera_kernels
        |                  |                 |                 |
        +------------------+--------+--------+-----------------+
                                    |
                tessera, the bridge: one C API, registries
                of nodes, batch functions and sources
                                    |
                        PostgreSQL, unpatched
```

`tessera_nodes` holds the base plan nodes, `tessera_kernels` the batch
functions and their vector kernels in Rust, and `tessera_parquet`, an
optional extension of its own, a source and nodes. Each reaches Tessera
only through the bridge's C API, declared in `include/tessera/`, and
`runtime/`, a static library that builds, passes and serves batches.

To write your own, start with the [bridge](docs/bridge.md) and
[writing a node](docs/writing-a-node.md); then the
[node contract](docs/node.md), [functions](docs/function.md),
[expressions](docs/expr.md), [sources](docs/source.md) and the
[runtime](docs/runtime.md). How Tessera's own parts work:
[nodes](docs/nodes.md), [hash table](docs/table.md),
[spill](docs/spill.md), [costs](docs/costs.md).

**Greengage.** Greengage 7 is an MPP fork of PostgreSQL 12, and
Tessera builds against its 7.x branch. The port is experimental:
GPORCA's plans get no Tessera nodes. [Greengage](docs/greengage.md)
shows its plans and its limits, how to build, load and test it, and
how fast it is.

## Contributing

Changes beyond a small fix go through
[OpenSpec](https://github.com/Fission-AI/OpenSpec): `openspec/specs/`
says what each part promises and how it is built.
[CONTRIBUTING.md](CONTRIBUTING.md) holds the setup, the checks to run
and the rules of work, for people and coding agents alike.

## License

The PostgreSQL License: see [LICENSE](LICENSE).
