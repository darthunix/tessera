-- GPORCA calls none of the hooks that add Tessera's paths: on Greengage
-- tessera.enable is off by default, and with optimizer on too a query
-- runs the plan GPORCA made.
SELECT boot_val FROM pg_settings WHERE name = 'tessera.enable';

CREATE TABLE orca_t (k int, v int) DISTRIBUTED BY (k);
INSERT INTO orca_t SELECT g, g % 7 FROM generate_series(1, 1000) g;
ANALYZE orca_t;

SET optimizer = on;
SET tessera.enable = on;
SELECT 1;
EXPLAIN (COSTS OFF) SELECT v, count(*) FROM orca_t GROUP BY v;
SELECT v, count(*) FROM orca_t GROUP BY v ORDER BY v;
-- Queries the core keeps from GPORCA are planned.
BEGIN;
DECLARE c PARALLEL RETRIEVE CURSOR FOR SELECT 1;
ROLLBACK;
COPY (SELECT 1) TO STDOUT IGNORE EXTERNAL PARTITIONS;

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
