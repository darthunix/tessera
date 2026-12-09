-- Tessera's temporary files on Greengage. A node that spills writes
-- base/pgsql_tmp/pgsql_tmpTessera<pid>.<n>, a workfile of the family's
-- manager: the limits of workfiles per query count it, and it goes with
-- the resources of the query, the cursor or the subtransaction that made
-- it. Files are counted on every segment, and on the coordinator, while
-- an open cursor holds them and after each way a query ends: completed,
-- an ERROR, a workfile limit, a cancel, a rollback to a savepoint, a
-- closed cursor, the end of a transaction, an exception block. Each
-- limit of workfiles per query fails the same way with Tessera off: the
-- core's nodes write workfiles too.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- The temporary files of every segment: Tessera's, and all.
CREATE FUNCTION m_files() RETURNS TABLE (segment int, tessera bigint, total bigint)
LANGUAGE plpgsql VOLATILE EXECUTE ON ALL SEGMENTS AS $$
BEGIN
	RETURN QUERY SELECT gp_execution_segment(),
		count(*) FILTER (WHERE name LIKE 'pgsql_tmpTessera%'), count(*)
	FROM pg_ls_tmpdir();
END
$$;

-- m_big: 300000 rows by k, of 200 bytes of text under C; a of two rows
-- each. At a statement_mem of 3 MB a sort of it spills on every segment,
-- and so does a join of it with itself on a.
CREATE TABLE m_big AS
SELECT i AS k, i % 150000 AS a,
	(repeat(md5((i::bigint * 7919 % 300000)::text), 6) || i) COLLATE "C" AS t
FROM generate_series(1, 300000) i DISTRIBUTED BY (k);
ANALYZE m_big;
SET statement_mem = '3MB';
SET tessera.enable = on;

-- An open cursor over a sort that spilled holds Tessera's file on every
-- segment; closed, it leaves none.
SELECT line FROM tess_plan('SELECT k FROM m_big ORDER BY t, k') ORDER BY n;
BEGIN;
DECLARE m_c CURSOR FOR SELECT k FROM m_big ORDER BY t, k;
FETCH 1 FROM m_c;
SELECT count(*) FILTER (WHERE tessera > 0) AS segments_with_tessera_files FROM m_files();
CLOSE m_c;
SELECT sum(total) AS files_left FROM m_files();
-- A cursor open at the end of the transaction closes with it.
DECLARE m_c CURSOR FOR SELECT k FROM m_big ORDER BY t, k;
FETCH 1 FROM m_c;
SELECT count(*) FILTER (WHERE tessera > 0) AS segments_with_tessera_files FROM m_files();
COMMIT;
SELECT sum(total) AS files_left FROM m_files();
-- A cursor opened in a savepoint goes with it when the transaction rolls
-- back to it, without an error.
BEGIN;
SAVEPOINT m_s;
DECLARE m_c CURSOR FOR SELECT k FROM m_big ORDER BY t, k;
FETCH 1 FROM m_c;
SELECT count(*) FILTER (WHERE tessera > 0) AS segments_with_tessera_files FROM m_files();
ROLLBACK TO SAVEPOINT m_s;
SELECT sum(total) AS files_left FROM m_files();
COMMIT;
-- A cursor kept past its transaction: its rows are kept on the
-- coordinator at the commit, and the segments' files go.
BEGIN;
DECLARE m_h CURSOR WITH HOLD FOR SELECT k FROM m_big ORDER BY t, k LIMIT 200000;
FETCH 1 FROM m_h;
SELECT count(*) FILTER (WHERE tessera > 0) AS segments_with_tessera_files FROM m_files();
COMMIT;
SELECT sum(total) AS files_left FROM m_files();
FETCH 1 FROM m_h;
CLOSE m_h;

-- A cancel: a cursor whose rows come slowly, a volatile column computed
-- above the sort for each; the sort has spilled when the first row
-- comes, and the timeout cancels the rest.
SELECT line FROM tess_plan('SELECT k, pg_sleep(0.001) FROM m_big ORDER BY t, k') ORDER BY n;
BEGIN;
DECLARE m_c CURSOR FOR SELECT k, pg_sleep(0.001) FROM m_big ORDER BY t, k;
FETCH 1 FROM m_c;
SELECT count(*) FILTER (WHERE tessera > 0) AS segments_with_tessera_files FROM m_files();
SET LOCAL statement_timeout = '1s';
FETCH ALL FROM m_c;
ROLLBACK;
SELECT sum(total) AS files_left FROM m_files();

-- An exception block: a loop over the rows of a sort that spilled raises
-- at its first row, its files still there; the block catches it, and the
-- files are gone in the handler, before the statement ends.
DO $$
DECLARE
	r			record;
	segments	bigint;
	files_left	bigint;
BEGIN
	FOR r IN SELECT k FROM m_big ORDER BY t, k LOOP
		SELECT count(*) FILTER (WHERE tessera > 0) INTO segments FROM m_files();
		RAISE EXCEPTION 'segments with Tessera''s files: %', segments;
	END LOOP;
EXCEPTION WHEN raise_exception THEN
	SELECT sum(total) INTO files_left FROM m_files();
	RAISE NOTICE '%; files left in the handler: %', SQLERRM, files_left;
END
$$;

-- The limits of workfiles per query count Tessera's files, with Tessera
-- on and off: the size of a sort's file and of a grouped aggregation's,
-- then the number of a join's, one file for each side. Nothing is left
-- after each.
SELECT line FROM tess_plan('SELECT count(*) FROM (SELECT k FROM m_big ORDER BY t, k OFFSET 0) s') ORDER BY n;
SELECT line FROM tess_plan('SELECT count(*), sum(c) FROM (SELECT t, count(*) AS c FROM m_big GROUP BY t) g') ORDER BY n;
SET gp_workfile_limit_per_query = '1MB';
SELECT count(*) FROM (SELECT k FROM m_big ORDER BY t, k OFFSET 0) s;
SELECT count(*), sum(c) FROM (SELECT t, count(*) AS c FROM m_big GROUP BY t) g;
SET tessera.enable = off;
SELECT count(*) FROM (SELECT k FROM m_big ORDER BY t, k OFFSET 0) s;
SELECT count(*), sum(c) FROM (SELECT t, count(*) AS c FROM m_big GROUP BY t) g;
SET tessera.enable = on;
RESET gp_workfile_limit_per_query;
SELECT sum(total) AS files_left FROM m_files();
SELECT line FROM tess_plan('SELECT count(*), sum(length(x.t) + y.k) FROM m_big x JOIN m_big y ON x.a = y.a') ORDER BY n;
SET gp_workfile_limit_files_per_query = 1;
SELECT count(*), sum(length(x.t) + y.k) FROM m_big x JOIN m_big y ON x.a = y.a;
SET tessera.enable = off;
SELECT count(*), sum(length(x.t) + y.k) FROM m_big x JOIN m_big y ON x.a = y.a;
SET tessera.enable = on;
RESET gp_workfile_limit_files_per_query;
SELECT sum(total) AS files_left FROM m_files();
-- The same in a cursor, which reader processes run: the limit reaches
-- them.
BEGIN;
SET LOCAL gp_workfile_limit_per_query = '1MB';
DECLARE m_c CURSOR FOR SELECT k FROM m_big ORDER BY t, k;
FETCH 1 FROM m_c;
ROLLBACK;
SELECT sum(total) AS files_left FROM m_files();
-- temp_file_limit, and queries that complete: a sort, a join, a grouped
-- aggregation, each spilled.
SET temp_file_limit = 0;
SELECT count(*) FROM (SELECT k FROM m_big ORDER BY t, k OFFSET 0) s;
RESET temp_file_limit;
SELECT sum(total) AS files_left FROM m_files();
SELECT count(*), sum(hashtext(t)::bigint) FROM (SELECT t FROM m_big ORDER BY t, k OFFSET 0) s;
SELECT count(*), sum(length(x.t) + y.k) FROM m_big x JOIN m_big y ON x.a = y.a;
SELECT count(*), sum(c) FROM (SELECT t, count(*) AS c FROM m_big GROUP BY t) g;
SELECT sum(total) AS files_left FROM m_files();

-- A sort on the coordinator, of rows a limit gathered there: its file is
-- the coordinator's while a cursor holds it, and goes when it closes.
SELECT line FROM tess_plan('SELECT k FROM (SELECT k, t FROM m_big ORDER BY k LIMIT 300000) s ORDER BY t, k') ORDER BY n;
BEGIN;
DECLARE m_c CURSOR FOR SELECT k FROM (SELECT k, t FROM m_big ORDER BY k LIMIT 300000) s ORDER BY t, k;
FETCH 1 FROM m_c;
SELECT count(*) > 0 AS coordinator_has_tessera_files FROM pg_ls_tmpdir()
WHERE name LIKE 'pgsql_tmpTessera%';
CLOSE m_c;
SELECT count(*) AS coordinator_files_left FROM pg_ls_tmpdir();
COMMIT;
RESET statement_mem;
