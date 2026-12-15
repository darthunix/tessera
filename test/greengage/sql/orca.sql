-- GPORCA calls none of the hooks that add Tessera's paths: on Greengage
-- tessera.enable is off by default, and with optimizer on too Tessera
-- puts its nodes into the plan GPORCA finished.
SELECT boot_val FROM pg_settings WHERE name = 'tessera.enable';

CREATE TABLE orca_t (k int, v int) DISTRIBUTED BY (k);
INSERT INTO orca_t SELECT g, g % 7 FROM generate_series(1, 1000) g;
ANALYZE orca_t;
CREATE TABLE orca_ao (k int, v int, w numeric)
	WITH (appendoptimized = true, orientation = column) DISTRIBUTED BY (k);
INSERT INTO orca_ao SELECT g, g % 7, g / 3.0 FROM generate_series(1, 1000) g;
ANALYZE orca_ao;

SET optimizer = on;
SET tessera.enable = on;
SELECT 1;
-- Queries the core keeps from GPORCA are planned.
BEGIN;
DECLARE c PARALLEL RETRIEVE CURSOR FOR SELECT 1;
ROLLBACK;
COPY (SELECT 1) TO STDOUT IGNORE EXTERNAL PARTITIONS;

-- spec: greengage/Both settings on
-- A grouping by the key of distribution, in one stage on each segment:
-- TessAgg in GPORCA's plan under its Gather Motion, over the table read
-- in batches; without Tessera the plan has none of its nodes. GPORCA
-- sums the rows in two stages, a TessAgg each, the final one over the
-- Gather Motion.
\set q 'SELECT k, count(*) AS c, sum(v) AS s FROM orca_t GROUP BY k'
EXPLAIN (VERBOSE, COSTS OFF) :q;
EXPLAIN (VERBOSE, COSTS OFF) SELECT count(*), sum(c), sum(s) FROM (:q) r;
SELECT count(*), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = off;
EXPLAIN (VERBOSE, COSTS OFF) :q;
SELECT count(*), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = on;

-- spec: greengage/A filtered scan under a grouping
-- A filtered scan of a table append-optimized by column: TessFilter
-- over TessPack, which reads the blocks of the core's scan, the scan
-- with no clause; the conditions in their order, the targets' columns
-- the table's in EXPLAIN.
\set q 'SELECT k, count(*) AS c, sum(w) AS s, avg(v) AS a FROM orca_ao WHERE v > 2 AND w < 300 GROUP BY k'
EXPLAIN (VERBOSE, COSTS OFF) :q;
SELECT count(*), sum(c), sum(s), sum(a) FROM (:q) r;
SET tessera.enable = off;
SELECT count(*), sum(c), sum(s), sum(a) FROM (:q) r;
SET tessera.enable = on;

-- Keys the scan of such a table computes, in one stage and in two: the
-- grouping takes them from the core's scan, which TessPack reads below
-- with columns alone.
\set q 'SELECT k, w::int AS u, count(*) AS c FROM orca_ao GROUP BY k, w::int'
EXPLAIN (VERBOSE, COSTS OFF) :q;
SELECT count(*), sum(u), sum(c) FROM (:q) r;
SET tessera.enable = off;
SELECT count(*), sum(u), sum(c) FROM (:q) r;
SET tessera.enable = on;
\set q 'SELECT 1 AS one, v + 1 AS u, count(*) AS c FROM orca_ao GROUP BY 1, v + 1'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- Targets that read no column of the table, sorted: TessFilter computes
-- them over a scan that reads none, of a heap table and of one
-- append-optimized by column.
\set q 'SELECT (random() * 0)::int AS z FROM orca_t ORDER BY 1 LIMIT 3'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT (random() * 0)::int AS z FROM orca_ao ORDER BY 1 LIMIT 3'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- The core's index-only scan under a grouping, read through a TessPack:
-- EXPLAIN prints the columns the index returns. So it does over a
-- partitioned table's dynamic index-only scan, under a grouping and a
-- sort.
CREATE TABLE orca_ix (k int, v int) DISTRIBUTED BY (k);
INSERT INTO orca_ix SELECT g, g % 7 FROM generate_series(1, 1000) g;
CREATE INDEX orca_ix_kv ON orca_ix (k, v);
VACUUM ANALYZE orca_ix;
SET optimizer_enable_tablescan = off;
\set q 'SELECT v, count(*) AS c FROM orca_ix WHERE k < 100 GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
CREATE TABLE orca_dix (k int, v int) DISTRIBUTED BY (k)
	PARTITION BY RANGE (k) (START (0) END (1000) EVERY (250));
INSERT INTO orca_dix SELECT g, g % 37 FROM generate_series(0, 999) g;
CREATE INDEX orca_dix_k ON orca_dix (k) INCLUDE (v);
VACUUM ANALYZE orca_dix;
\set q 'SELECT v, count(*) AS c FROM orca_dix WHERE k < 100 GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT v FROM orca_dix WHERE k < 100 ORDER BY v LIMIT 8'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
RESET optimizer_enable_tablescan;
DROP TABLE orca_ix;
DROP TABLE orca_dix;

-- A heap table's filtered scan: TessFilter over TessHeapScan. GPORCA
-- puts HAVING in a Result above the grouping, which stays the core's,
-- and computes a key's expression and an argument's in the grouping.
\set q 'SELECT k + 1 AS j, count(*) AS c, sum(v * 2) AS s FROM orca_t WHERE v > 2 GROUP BY k HAVING sum(v) > 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
SELECT count(*), sum(j), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = off;
SELECT count(*), sum(j), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = on;

-- spec: greengage/Two stages under GPORCA
-- A grouping by a column other than the key of distribution, in two
-- stages: TessAgg below the Redistribute Motion and above it, the
-- partial values of sum and avg in the node's own format between. The
-- final stage GPORCA sorted for its grouping hashes, under a Gather
-- Motion that merges nothing: no sort.
\set q 'SELECT v, count(*) AS c, sum(w) AS s, avg(w) AS a, sum(k::bigint) AS b, avg(k::bigint) AS ab FROM orca_ao GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
-- Without keys: the final stage over the Gather Motion, on the
-- coordinator, over a filtered scan that returns no column.
\set q 'SELECT count(*), sum(w), avg(v), min(k), max(w) FROM orca_ao WHERE v = 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
-- Partial values that look alike in the tables' columns, where the
-- node knows the final stage's aggregates: two sums of UNION ALL whose
-- first branch sums one column twice, and a constant under the side of
-- a left join that may be NULL beside the same constant above it. Both
-- stages stay the core's. So does a grouping with neither a key nor an
-- aggregate. Two partial values the partial stage computes alike, as
-- count(*) for the targets and for HAVING, are one: both stages
-- TessAgg.
\set q 'SELECT v, sum(a) AS sa, sum(b) AS sb FROM (SELECT v, k AS a, k AS b FROM orca_t UNION ALL SELECT v, k, v FROM orca_ao) u GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT t.v, sum(s.one) AS so, count(s.one) AS co, sum(1) AS s1 FROM orca_t t LEFT JOIN (SELECT k, 1 AS one FROM orca_ao WHERE k < 300) s ON t.k = s.k GROUP BY t.v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT 1 FROM orca_t GROUP BY ()'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT v, count(*) AS c FROM orca_ao GROUP BY v HAVING count(*) > 100'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- spec: greengage/A grouping over sorted input under GPORCA
-- GPORCA's GroupAggregate over its Sort, under a limit whose rows the
-- Gather Motion merges in order: TessSort over TessAgg, in the final
-- stage and in a grouping in one stage, under TessLimit. The queries are
-- written out: the comparison of the results checks the order of the
-- rows only of a query whose ORDER BY it reads.
EXPLAIN (VERBOSE, COSTS OFF)
SELECT v, sum(w) AS s FROM orca_ao GROUP BY v ORDER BY v DESC LIMIT 3;
SELECT v, sum(w) AS s FROM orca_ao GROUP BY v ORDER BY v DESC LIMIT 3;
SET tessera.enable = off;
SELECT v, sum(w) AS s FROM orca_ao GROUP BY v ORDER BY v DESC LIMIT 3;
SET tessera.enable = on;
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k, count(*) FROM orca_t WHERE v > 0 GROUP BY k ORDER BY k DESC LIMIT 4;
SELECT k, count(*) FROM orca_t WHERE v > 0 GROUP BY k ORDER BY k DESC LIMIT 4;
SET tessera.enable = off;
SELECT k, count(*) FROM orca_t WHERE v > 0 GROUP BY k ORDER BY k DESC LIMIT 4;
SET tessera.enable = on;

-- spec: greengage/Sorted and limited under GPORCA
-- A sort by two keys under a limit, on each segment below the Gather
-- Motion that merges their rows: TessLimit over TessSort, which the
-- limit's bound reaches, over the table read in batches.
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k, v, w FROM orca_ao WHERE k > 10 ORDER BY v DESC, w LIMIT 5;
SELECT k, v, w FROM orca_ao WHERE k > 10 ORDER BY v DESC, w LIMIT 5;
SET tessera.enable = off;
SELECT k, v, w FROM orca_ao WHERE k > 10 ORDER BY v DESC, w LIMIT 5;
SET tessera.enable = on;
-- A cursor over a sort, read in parts.
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k, v FROM orca_t WHERE k < 40 ORDER BY v, k DESC;
BEGIN;
DECLARE c CURSOR FOR SELECT k, v FROM orca_t WHERE k < 40 ORDER BY v, k DESC;
FETCH 4 FROM c;
FETCH 4 FROM c;
COMMIT;
SET tessera.enable = off;
BEGIN;
DECLARE c CURSOR FOR SELECT k, v FROM orca_t WHERE k < 40 ORDER BY v, k DESC;
FETCH 4 FROM c;
FETCH 4 FROM c;
COMMIT;
SET tessera.enable = on;
-- Sorts the core keeps: by a first key of float8 under a limit, where
-- the core's bounded heap stays ahead, and under one above the merging
-- Motion, which GPORCA does not split with an offset; over UNION ALL's
-- Append; and the sorts below a merge join, which marks and restores
-- its place in their rows.
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2 DESC, 1 LIMIT 3;
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2 DESC, 1 LIMIT 3;
SET tessera.enable = off;
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2 DESC, 1 LIMIT 3;
SET tessera.enable = on;
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2, 1 LIMIT 3 OFFSET 1;
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2, 1 LIMIT 3 OFFSET 1;
SET tessera.enable = off;
SELECT k, w::float8 AS f FROM orca_ao ORDER BY 2, 1 LIMIT 3 OFFSET 1;
SET tessera.enable = on;
EXPLAIN (VERBOSE, COSTS OFF)
SELECT k FROM orca_t UNION ALL SELECT k::bigint FROM orca_ao ORDER BY 1 LIMIT 5;
SELECT k FROM orca_t UNION ALL SELECT k::bigint FROM orca_ao ORDER BY 1 LIMIT 5;
SET tessera.enable = off;
SELECT k FROM orca_t UNION ALL SELECT k::bigint FROM orca_ao ORDER BY 1 LIMIT 5;
SET tessera.enable = on;
SET optimizer_enable_mergejoin = on;
SET optimizer_enable_hashjoin = off;
\set q 'SELECT count(*), count(a.k), count(b.k) FROM orca_t a FULL JOIN orca_ao b ON a.v = b.k'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
RESET optimizer_enable_mergejoin;
RESET optimizer_enable_hashjoin;

-- spec: greengage/Joins under GPORCA
-- GPORCA's hash joins by a key other than the key of distribution, each
-- a TessHashJoin under GPORCA's Motions: inner with a condition beside
-- its key, by an integer GPORCA widens to compare it with a bigint,
-- a left join's side that may be NULL, computed over the join, the
-- columns GPORCA put into the join, which the join computes: a constant
-- and a function of no column beside a column of that side holding the
-- same, and a grouping's key,
-- semi with a condition, anti, an outer join of either side, full, and
-- NOT IN over columns declared NOT NULL, one widened to a bigint read by
-- an index-only scan among them. NOT IN over a column that may be NULL
-- stays the core's, and so does NOT IN over a column declared NOT NULL
-- on the side of a left join that may be NULL.
CREATE TABLE orca_nn (k int NOT NULL, v int NOT NULL, b bigint) DISTRIBUTED BY (k);
INSERT INTO orca_nn SELECT g, g % 11, g % 13 FROM generate_series(1, 300) g;
ANALYZE orca_nn;
\set q 'SELECT count(*), sum(a.k), sum(b.k) FROM orca_t a JOIN orca_ao b ON a.v = b.v AND a.k < b.k WHERE a.k < 50'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(a.k), sum(n.k) FROM orca_t a JOIN orca_nn n ON a.v = n.b'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(a.k), sum(b.k) FROM orca_nn a LEFT JOIN orca_t b ON a.v = b.v WHERE b.k IS NULL OR b.k > 900'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(a.k) FROM orca_nn a WHERE EXISTS (SELECT 1 FROM orca_t b WHERE b.v = a.v AND b.k > a.k)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(a.k) FROM orca_nn a WHERE NOT EXISTS (SELECT 1 FROM orca_t b WHERE b.v = a.v)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), count(a.k), count(b.k) FROM orca_nn a FULL JOIN orca_t b ON a.v = b.v AND b.k < 500'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), count(a.k), count(b.k) FROM orca_nn a RIGHT JOIN orca_t b ON a.v = b.v AND a.k > 100'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(k) FROM orca_nn WHERE v NOT IN (SELECT v FROM orca_nn WHERE k < 8)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT a.k, coalesce(b.w, -1) AS w, b.k IS NULL AS miss FROM orca_t a LEFT JOIN (SELECT * FROM orca_ao WHERE k % 3 = 0) b ON a.k = b.k WHERE a.k < 15 ORDER BY 1'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT s.one, 1 AS always_one, count(*) FROM orca_t a LEFT JOIN (SELECT k, 1 AS one FROM orca_ao WHERE k < 300) s ON a.k = s.k GROUP BY 1, 2 ORDER BY 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT s.one, (random() >= 0) AS always, count(*) FROM orca_t a LEFT JOIN (SELECT k, random() >= 0 AS one FROM orca_ao WHERE k < 300) s ON a.k = s.k GROUP BY 1, 2 ORDER BY 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT a.v + 1 AS x, sum(b.w) AS s FROM orca_t a JOIN orca_ao b ON a.v = b.v GROUP BY 1'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
CREATE TABLE orca_nn8 (k bigint NOT NULL) DISTRIBUTED BY (k);
INSERT INTO orca_nn8 SELECT g * 3 FROM generate_series(1, 30000) g;
CREATE INDEX orca_nn8_k ON orca_nn8 (k);
VACUUM ANALYZE orca_nn8;
\set q 'SELECT count(*), sum(k) FROM orca_nn WHERE k NOT IN (SELECT k FROM orca_nn8 WHERE k < 400)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
DROP TABLE orca_nn8;
\set q 'SELECT count(*), sum(k) FROM orca_t WHERE v NOT IN (SELECT v FROM orca_ao WHERE k < 4)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(k) FROM orca_nn WHERE v NOT IN (SELECT c.v FROM orca_t t LEFT JOIN orca_nn c ON t.k = c.k)'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
DROP TABLE orca_nn;

-- spec: greengage/Read again under GPORCA
-- A correlated subquery GPORCA leaves a subplan, read again for each
-- outer row with that row's value: its grouping, TessAgg, over the
-- core's limit and sort, over a TessHashJoin; each time the rows of the
-- value. Under a filter on the segments, the subplan's TessLimit and
-- TessSort are read again there, over the core's Materialize of a join.
-- A join of replicated tables runs in the subplan's slice, and the
-- subplan reads its TessHashJoin again for each outer row.
-- A nested loop reads again its inner TessHashJoin, whose outer side,
-- a grouping over a Motion, GPORCA sorted for the loop to read it again:
-- the grouping's rows stay sorted by TessSort, which keeps them.
\set q 'SELECT t.k, (SELECT sum(s.w) FROM (SELECT a.w FROM orca_ao a JOIN orca_t b ON a.k = b.k WHERE a.v = t.v ORDER BY a.w DESC LIMIT 3) s) AS top FROM orca_t t WHERE t.k < 9'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT t.v, count(*) FROM orca_t t WHERE t.k > (SELECT a.k FROM orca_ao a JOIN orca_t b ON a.k = b.v AND b.k > t.k WHERE a.v = t.v ORDER BY a.w DESC LIMIT 1) GROUP BY t.v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
CREATE TABLE orca_rep (k int, v numeric) DISTRIBUTED REPLICATED;
INSERT INTO orca_rep SELECT g, g FROM generate_series(1, 50) g;
ANALYZE orca_rep;
CREATE TABLE orca_rep2 (k int, w int) DISTRIBUTED REPLICATED;
INSERT INTO orca_rep2 SELECT g % 40, g FROM generate_series(1, 400) g;
ANALYZE orca_rep2;
\set q 'SELECT t.k, (SELECT count(*) + coalesce(sum(r2.w), 0) FROM orca_rep r1 JOIN orca_rep2 r2 ON r1.k = r2.k WHERE r1.v > t.k * 3) AS s FROM orca_t t WHERE t.k < 8 ORDER BY 1'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
SET optimizer_enable_hashagg = off;
SET optimizer_enable_indexscan = off;
SET optimizer_enable_indexonlyscan = off;
SET optimizer_enable_bitmapscan = off;
SET optimizer_join_order = query;
\set q 'SELECT count(*), sum(j.c), sum(j.k) FROM orca_t x JOIN (SELECT g.w, g.c, r.k FROM (SELECT w, count(*) c FROM orca_ao GROUP BY w) g LEFT JOIN orca_rep r ON g.w = r.v) j ON x.k < j.c + 5 WHERE x.k < 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
RESET optimizer_enable_hashagg;
RESET optimizer_enable_indexscan;
RESET optimizer_enable_indexonlyscan;
RESET optimizer_enable_bitmapscan;
RESET optimizer_join_order;
DROP TABLE orca_rep, orca_rep2;

-- spec: greengage/Forms left to the core
-- The Sequence and Shared Scan of a common table expression with the
-- grouping below them, a hash join by IS NOT DISTINCT FROM, a DISTINCT
-- aggregate's grouping and UNION ALL's Append with its branches stay
-- the core's; a grouping above them is Tessera's, and so are the sorts
-- below the DISTINCT aggregate's grouping. GPORCA's partitioned tables
-- are orca_partition's.
\set q 'WITH c AS (SELECT v, count(*) AS n FROM orca_t GROUP BY v) SELECT a.v, a.n + b.n FROM c a JOIN c b ON a.v = b.v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*) FROM orca_t a JOIN orca_ao b ON a.v IS NOT DISTINCT FROM b.v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT v, count(DISTINCT k) FROM orca_ao GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT v, count(*) FROM orca_t GROUP BY v UNION ALL SELECT v, count(*) FROM orca_ao GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- spec: greengage/A query GPORCA hands back
-- An aggregate with FILTER, which GPORCA hands back to the PostgreSQL
-- planner: Tessera's nodes from its paths, the rows those without them.
SET optimizer_trace_fallback = on;
\set q 'SELECT v, count(*), sum(k) FILTER (WHERE k > 10) FROM orca_t GROUP BY v'
EXPLAIN (VERBOSE, COSTS OFF) :q;
:q ORDER BY v;
SET tessera.enable = off;
:q ORDER BY v;
RESET optimizer_trace_fallback;

SET optimizer = off;
SET tessera.enable = on;
SELECT 1;

SET optimizer = on;
SET tessera.enable = off;
SELECT 1;

DROP TABLE orca_t;
DROP TABLE orca_ao;
