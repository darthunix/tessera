-- Helpers of the suites of test/greengage, which each suite includes:
--   \set ECHO none
--   \i sql/include/helpers.sql
--   \set ECHO all
-- (a path from test/greengage, where pg_regress runs psql).
--
-- gpdiff compares a result's rows in their order only when ORDER BY
-- stands on the line of the statement's last "select" (atmsort): other
-- results it sorts first. A suite writes a query whose order it checks
-- so, on one line where it must.

-- The plan Tessera makes for a query, planned with optimizer off and
-- tessera.enable on, whatever the session has: its nodes and Motions in
-- their places, and the lines that say how a node stands among them, the
-- stage of an aggregate, the type of a join, the keys of a Motion, the
-- head of an InitPlan or a SubPlan, the clauses of a filter or a join's
-- residual ones, row by row or in batches, and the partitions pruned at
-- start. With run, the
-- query runs: a node no segment ran says so. Called as SELECT line FROM
-- tess_plan(...) ORDER BY n, on one line, so that the comparison keeps
-- the lines' order.
CREATE OR REPLACE FUNCTION tess_plan(query text, run bool DEFAULT false)
RETURNS TABLE (n int, line text)
LANGUAGE plpgsql
SET optimizer = off
SET tessera.enable = on
AS $$
DECLARE
	plan_line text;
BEGIN
	n := 0;
	FOR plan_line IN EXECUTE
		CASE WHEN run THEN 'EXPLAIN (ANALYZE, COSTS off, TIMING off, SUMMARY off) '
			ELSE 'EXPLAIN (COSTS off) ' END || query LOOP
		IF n = 0 OR plan_line ~ '^\s*->  ' OR plan_line ~ '^\s*(InitPlan|SubPlan) ' OR
			plan_line ~ '^\s+(Partial Mode|Join Type|Hash Key|Merge Key|Filter|Batch Filter|Join Filter|Batch Join Filter|Subplans Removed):' THEN
			n := n + 1;
			line := rtrim(regexp_replace(plan_line, ' \(actual rows=\d+ loops=\d+\)', ''));
			RETURN NEXT;
		END IF;
	END LOOP;
END
$$;

-- The settings of Tessera as every segment has them, and whether the
-- process that read them is its writer, which runs a query's first slice
-- there, or a reader of a further slice.
CREATE OR REPLACE FUNCTION tess_segment_settings()
RETURNS TABLE (segment int, name text, setting text, writer bool)
LANGUAGE plpgsql VOLATILE EXECUTE ON ALL SEGMENTS
AS $$
BEGIN
	RETURN QUERY SELECT gp_execution_segment(), s.name::text, s.setting,
		current_setting('gp_is_writer')::bool
		FROM pg_settings s WHERE s.name LIKE 'tessera.%';
END
$$;
