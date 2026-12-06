## Why

Many analytic queries ask for the largest groups: `GROUP BY k ORDER BY
count(*) DESC LIMIT 10`. 20 of ClickBench's 43 queries take this form,
and in 15 of them `TessAgg` groups the rows; in the other five the
core's `GroupAggregate` does. `TessAgg` makes a group for every key of
its input and `TessSort` keeps the ten largest, so the table holds
every key, though nearly all of them are far below the tenth group's
count.

In the slowest of these queries the table is the cost. In the count at
equal memory (record `2026-12-03-clickbench-equal-memory`) Q33, grouped
by `WatchID` and `ClientIP`, takes 1.86 times pg_duckdb's cycles, Q15
1.92, Q19 1.48, and Q34 and Q35, by `URL`, 1.55 and 1.52. The record
of 2026-11-29 shows the tables at the same setting: Q33 holds 3.50 GB
and writes 1.14 GB, 12.92 GB without a spill; Q19 holds 2.50 GB and
writes 1.20 GB; Q34 and Q35 write 2.12 GB each. The spill is not the
main cost: without one Q33 takes 13.2 s against 13.4, beside DuckDB's
7.1. DuckDB groups every key as well.

deltax, an extension of PostgreSQL for time series, reads such an
input twice. A first pass counts each key in a filter of small
counters and counts a sample of the keys exactly. The sample proves a
floor that every group of the answer reaches, and the second pass
groups only the keys whose count can reach it. deltax reports its Q32
(our Q33) at 4.63 s before and 2.73 s after, its Q18 (our Q19) at 2.72
and 1.90, and its Q16 (our Q17) at 1.33 and 0.98, on 16 threads. The
maintainer took the roadmap's entry `agg-count-floor` out of turn on
2026-12-06.

## What Changes

- `TessSort` whose first key is `count(*)` of its child `TessAgg`,
  descending, hands the node its bound each time it reads the node,
  and says whether the count is its only key.
- The node takes the two passes only where they keep the core's
  answer: `GROUP BY` without grouping sets, no `HAVING`, a serial
  plan, an input of `TessHeapScan` or `TessParquetScan`, no volatile
  function, keys of integers, dates, times or booleans alone, outputs
  that are its keys, aggregates and constants, a
  sort's `count(*)` without `FILTER`, and aggregates whose arguments,
  `FILTER` and transitions cannot fail: `count`, `min` and `max`,
  `sum` and `avg` of integers and of `numeric` of a declared
  precision.
- Such a node, given a bound, groups as today until its table takes a
  share of `hash_mem` while its groups pass a share of the rows it has
  read. It then drops its table
  and reads its input twice:
  - **The first pass** computes the keys alone. Each row's hash of its
    keys' values goes to a filter of counters of a byte, and, where
    the groups so far foretell a floor of 1 or 2, to one that marks
    the keys met twice. The rows of a sample, one key
    in 128 by that hash, are grouped in the node's table, counting
    their rows. The n-th greatest count of the sample is the floor.
    Where it is 1 and the count is the sort's only key, the floor is
    2, and the first n rows below it are kept as groups of one row.
  - **The second pass** is today's grouping, but a row that the
    filters put below the floor is dropped before its keys enter a
    dictionary and before its arguments are computed.
- The two filters are structures of `relhash`, beside its Bloom
  filter, over words the caller owns. A hash's count is never below
  the times it was added, up to 255, and a hash added twice is always
  marked; Kani proofs show both. C calls in `tessera/table.h` size
  them, add a batch of hashes and clear from a mask the rows below a
  floor.
- `EXPLAIN (ANALYZE)` of `TessAgg` shows `Count Floor` and the rows it
  dropped; `Memory Usage` counts the filters.
- The random queries draw groupings ordered by their count first,
  descending, under `LIMIT`, the other outputs after it.
- A measurement first bounds the gain from the cost of reading the
  keys and of the filters, and then counts the change on ClickBench's
  queries of this form and on others.

Not in this change: a floor for `COUNT(DISTINCT)`, for a parallel plan
or under `HAVING`; a grouping under `LIMIT` with no sort,
`agg-limit-groups`; the random queries' comparison of ties at the
bound, `crosscheck-limit-ties`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `aggregate`: a requirement of the groups of a top-N by count, and of
  what `EXPLAIN` shows of them.
- `relhash`: a requirement of the two filters, new items of the
  crate's public API.
- `hash-table`: a requirement of the C calls over them.

## Impact

- Code: `crates/relhash/src/table/` (the filters, their tests and
  proofs), `crates/tessera-capi` and `include/tessera/table.h` with
  `kernel_ops_list.h` (their calls), `nodes/agg.c`, `agg_group.c`,
  `agg_keydict.c` and `agg_planner.c` (the passes, the hashes of
  values, the conditions), `nodes/sort.c` (the bound handed down),
  `tools/tessera-crosscheck` (the draw).
- Public API: `relhash` grows by the filters; its snapshot
  `openspec/specs/relhash/public-api.txt` changes. The C API grows by
  its calls. No setting is added, and no format on disk changes.
- Architecture: the contract of `relhash` keeps its rules; the filters
  take no memory and are a new item its forecast did not name. The
  sort and the grouping, both of `tessera_nodes`, gain a call between
  them that no other node makes.
- Tests: `test/sql/agg.sql`, Rust tests and Kani harnesses of
  `relhash`, tests of `tessera-capi`, the random queries.
