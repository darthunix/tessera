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
SELECT count(*) = count(*) FILTER (WHERE setting <> boot_val) AS all_changed
FROM pg_settings WHERE name LIKE 'tessera.%';
\set readers 'SELECT segment, name, setting, writer FROM tess_segment_settings() GROUP BY segment, name, setting, writer'
SELECT count(*) = 3 * (SELECT count(*) FROM pg_settings WHERE name LIKE 'tessera.%') AS read_on_each,
	count(*) FILTER (WHERE writer) AS by_a_writer FROM (:readers) r;
SELECT c.name FROM pg_settings c LEFT JOIN (:readers) s ON s.name = c.name AND s.setting = c.setting WHERE c.name LIKE 'tessera.%' GROUP BY c.name HAVING count(s.segment) <> 3;
:disagree;
RESET ALL;
SET optimizer = off;
:disagree;

-- SET LOCAL lasts the transaction, on the segments too, in the writers
-- and in the readers the session started before, which take a setting
-- with each query: those that read it inside and after are among the
-- session's processes on the segments before.
CREATE FUNCTION settings_session_pids() RETURNS SETOF int
LANGUAGE plpgsql VOLATILE EXECUTE ON ALL SEGMENTS
AS $$
BEGIN
	RETURN QUERY SELECT a.pid FROM pg_stat_activity a
		WHERE a.sess_id = current_setting('gp_session_id')::int;
END
$$;
\set readers_pid 'SELECT segment, setting, writer, pid FROM tess_segment_settings() GROUP BY segment, name, setting, writer, pid HAVING name = ''tessera.agg_spill_start'''
SET tessera.agg_spill_start = 0.5;
SELECT segment, setting, writer FROM (:readers_pid) r ORDER BY segment;
SELECT string_agg(p::text, ' ') AS session_pids FROM settings_session_pids() p \gset
BEGIN;
SET LOCAL tessera.agg_spill_start = 0.25;
SELECT segment, setting FROM tess_segment_settings() WHERE name = 'tessera.agg_spill_start' ORDER BY segment;
SELECT segment, setting, writer FROM (:readers_pid) r ORDER BY segment;
SELECT string_agg(pid::text, ' ') AS pids_inside FROM (:readers_pid) r \gset
COMMIT;
SELECT segment, setting FROM tess_segment_settings() WHERE name = 'tessera.agg_spill_start' ORDER BY segment;
SELECT segment, setting, writer FROM (:readers_pid) r ORDER BY segment;
SELECT string_agg(pid::text, ' ') AS pids_after FROM (:readers_pid) r \gset
SELECT string_to_array(:'pids_inside', ' ') <@ string_to_array(:'session_pids', ' ') AS inside_started_before,
	string_to_array(:'pids_after', ' ') <@ string_to_array(:'session_pids', ' ') AS after_started_before;
RESET tessera.agg_spill_start;
:disagree;

-- tessera.enable decides the plan.
CREATE TABLE settings_t (k int, g int) DISTRIBUTED BY (k);
INSERT INTO settings_t SELECT i, i % 10 FROM generate_series(1, 1000) i;
ANALYZE settings_t;
SET tessera.enable = off;
EXPLAIN (COSTS off) SELECT g, count(*) FROM settings_t GROUP BY g;
SELECT line FROM tess_plan('SELECT g, count(*) FROM settings_t GROUP BY g') ORDER BY n;
