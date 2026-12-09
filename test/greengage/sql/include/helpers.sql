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
-- stage of an aggregate, the type of a join, the keys of a Motion or a
-- sort, the head of an InitPlan or a SubPlan, the clauses of a filter or
-- a join's residual ones, row by row or in batches, and the partitions
-- pruned at start. With run, the query runs: a node no segment ran says
-- so, and a node run more than once, as the segment that returned the
-- most rows ran it, says how many times. Called as SELECT line FROM tess_plan(...) ORDER BY n, on one line,
-- so that the comparison keeps the lines' order.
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
			plan_line ~ '^\s+(Partial Mode|Join Type|Hash Key|Merge Key|Sort Key|Filter|Batch Filter|Join Filter|Batch Join Filter|Subplans Removed):' THEN
			n := n + 1;
			line := rtrim(regexp_replace(regexp_replace(plan_line,
				' \(actual rows=\d+ loops=1\)', ''),
				' \(actual rows=\d+ loops=(\d+)\)', ' (loops=\1)'));
			RETURN NEXT;
		END IF;
	END LOOP;
END
$$;

-- Tessera's nodes in the plan of a query, as tess_plan makes it, by
-- name, each once: 'by TessAgg, TessPack', or 'by the core' without any.
-- A comparison of the rows with Tessera on and off names them, so that
-- it shows which nodes it checks.
CREATE OR REPLACE FUNCTION tess_nodes(query text)
RETURNS text
LANGUAGE sql
AS $$
	SELECT coalesce('by ' || string_agg(DISTINCT m[1], ', ' ORDER BY m[1]), 'by the core')
	FROM tess_plan(query) p, regexp_matches(p.line, 'Custom Scan \((Tess\w+)\)', 'g') m
$$;

-- The rows of a query in the order they come, with Tessera on, then
-- off: their count when they are the same, row by row, and Tessera's
-- nodes in its plan (tess_nodes). The query runs as a statement of its
-- own, through a loop, so that the rows come as a client gets them,
-- merged by the Gather Motion; the digest chains them in that order.
-- Whatever the session has, tessera.enable is as before when the
-- function returns.
CREATE OR REPLACE FUNCTION tess_same_order(query text)
RETURNS text
LANGUAGE plpgsql
SET optimizer = off
SET tessera.enable = on
AS $$
DECLARE
	r			record;
	pass		text;
	rows		bigint[] := '{0, 0}';
	digest		text[] := '{"", ""}';
	i			int := 0;
BEGIN
	FOREACH pass IN ARRAY ARRAY['on', 'off'] LOOP
		i := i + 1;
		PERFORM set_config('tessera.enable', pass, true);
		FOR r IN EXECUTE query LOOP
			rows[i] := rows[i] + 1;
			digest[i] := md5(digest[i] || r::text);
		END LOOP;
	END LOOP;
	IF rows[1] = rows[2] AND digest[1] = digest[2] THEN
		RETURN rows[1] || ' rows ' || tess_nodes(query);
	END IF;
	RETURN format('MISMATCH: %s rows with Tessera, %s without', rows[1], rows[2]);
END
$$;

-- The rows of a query in any order, with Tessera on, then off: their
-- count when they are the same rows, each as many times, and Tessera's
-- nodes in its plan. As tess_same_order, for a query whose order is
-- open: the digest sums a hash of each row.
CREATE OR REPLACE FUNCTION tess_same_rows(query text)
RETURNS text
LANGUAGE plpgsql
SET optimizer = off
SET tessera.enable = on
AS $$
DECLARE
	r			record;
	pass		text;
	rows		bigint[] := '{0, 0}';
	digest		numeric[] := '{0, 0}';
	i			int := 0;
BEGIN
	FOREACH pass IN ARRAY ARRAY['on', 'off'] LOOP
		i := i + 1;
		PERFORM set_config('tessera.enable', pass, true);
		FOR r IN EXECUTE query LOOP
			rows[i] := rows[i] + 1;
			digest[i] := digest[i] + hashtextextended(r::text, 0);
		END LOOP;
	END LOOP;
	IF rows[1] = rows[2] AND digest[1] = digest[2] THEN
		RETURN rows[1] || ' rows ' || tess_nodes(query);
	END IF;
	RETURN format('MISMATCH: %s rows with Tessera, %s without', rows[1], rows[2]);
END
$$;

-- The settings of Tessera as every segment has them, and whether the
-- process that read them is its writer, which runs a query's first slice
-- there, or a reader of a further slice.
CREATE OR REPLACE FUNCTION tess_segment_settings()
RETURNS TABLE (segment int, name text, setting text, writer bool, pid int)
LANGUAGE plpgsql VOLATILE EXECUTE ON ALL SEGMENTS
AS $$
BEGIN
	RETURN QUERY SELECT gp_execution_segment(), s.name::text, s.setting,
		current_setting('gp_is_writer')::bool, pg_backend_pid()
		FROM pg_settings s WHERE s.name LIKE 'tessera.%';
END
$$;
