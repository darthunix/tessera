-- The settings of Tessera on the segments, where the nodes read them. A
-- query's first slice on a segment runs in a process every SET reaches;
-- a further slice starts processes that get only the settings marked to
-- be synchronized, as every one of Tessera's must be. With tessera.enable
-- off no node of Tessera is planned.
SET optimizer = off;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- The suites expect a cluster of three primaries.
SELECT count(DISTINCT segment) AS segments FROM tess_segment_settings();

-- The settings of Tessera that some segment does not have at the
-- coordinator's value, read in the first slice: none.
\set disagree 'SELECT c.name FROM pg_settings c LEFT JOIN tess_segment_settings() s ON s.name = c.name AND s.setting = c.setting WHERE c.name LIKE ''tessera.%'' GROUP BY c.name HAVING count(s.segment) <> 3'
:disagree;

-- Every setting off its default, a switch turned over, a number halved
-- or one more (the SETs are not shown), then read by the readers of a
-- further slice, which a grouping puts the function in: the session's
-- first query of more than one slice starts them. None disagrees.
\set ECHO none
SELECT format('SET %s = %s', name, CASE WHEN vartype = 'bool' THEN (NOT boot_val::bool)::text WHEN boot_val::numeric <> 0 AND boot_val::numeric / 2 >= min_val::numeric THEN (CASE vartype WHEN 'integer' THEN (boot_val::bigint / 2)::text ELSE (boot_val::numeric / 2)::text END) ELSE (boot_val::numeric + 1)::text END) FROM pg_settings WHERE name LIKE 'tessera.%' \gexec
\set ECHO all
SELECT count(*) AS settings, count(*) FILTER (WHERE setting <> boot_val) AS changed
FROM pg_settings WHERE name LIKE 'tessera.%';
\set readers 'SELECT segment, name, setting, writer FROM tess_segment_settings() GROUP BY segment, name, setting, writer'
SELECT count(*) AS read, count(*) FILTER (WHERE writer) AS by_a_writer FROM (:readers) r;
SELECT c.name FROM pg_settings c LEFT JOIN (:readers) s ON s.name = c.name AND s.setting = c.setting WHERE c.name LIKE 'tessera.%' GROUP BY c.name HAVING count(s.segment) <> 3;
:disagree;
RESET ALL;
SET optimizer = off;
:disagree;

-- SET LOCAL lasts the transaction, on the segments too.
SET tessera.agg_spill_start = 0.5;
BEGIN;
SET LOCAL tessera.agg_spill_start = 0.25;
SELECT segment, setting FROM tess_segment_settings() WHERE name = 'tessera.agg_spill_start' ORDER BY segment;
COMMIT;
SELECT segment, setting FROM tess_segment_settings() WHERE name = 'tessera.agg_spill_start' ORDER BY segment;
RESET tessera.agg_spill_start;
:disagree;

-- tessera.enable decides the plan.
CREATE TABLE settings_t (k int, g int) DISTRIBUTED BY (k);
INSERT INTO settings_t SELECT i, i % 10 FROM generate_series(1, 1000) i;
ANALYZE settings_t;
SET tessera.enable = off;
EXPLAIN (COSTS off) SELECT g, count(*) FROM settings_t GROUP BY g;
SELECT line FROM tess_plan('SELECT g, count(*) FROM settings_t GROUP BY g') ORDER BY n;
