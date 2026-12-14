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
-- sums the rows in two stages, the core's until Tessera takes them,
-- whose partial stage reads TessAgg's rows.
\set q 'SELECT k, count(*) AS c, sum(v) AS s FROM orca_t GROUP BY k'
EXPLAIN (COSTS OFF) :q;
EXPLAIN (COSTS OFF) SELECT count(*), sum(c), sum(s) FROM (:q) r;
SELECT count(*), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = off;
EXPLAIN (COSTS OFF) :q;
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

-- A heap table's filtered scan: TessFilter over TessHeapScan. GPORCA
-- puts HAVING in a Result above the grouping, which stays the core's,
-- and computes a key's expression and an argument's in the grouping.
\set q 'SELECT k + 1 AS j, count(*) AS c, sum(v * 2) AS s FROM orca_t WHERE v > 2 GROUP BY k HAVING sum(v) > 3'
EXPLAIN (VERBOSE, COSTS OFF) :q;
SELECT count(*), sum(j), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = off;
SELECT count(*), sum(j), sum(c), sum(s) FROM (:q) r;
SET tessera.enable = on;

-- spec: greengage/A query GPORCA hands back
-- An aggregate with FILTER, which GPORCA hands back to the PostgreSQL
-- planner: Tessera's nodes from its paths, the rows those without them.
SET optimizer_trace_fallback = on;
\set q 'SELECT v, count(*), sum(k) FILTER (WHERE k > 10) FROM orca_t GROUP BY v'
EXPLAIN (COSTS OFF) :q;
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
