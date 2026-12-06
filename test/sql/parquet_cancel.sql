-- What a Parquet table's scans do at injection points: a query that
-- reads a group of a million rows is cancelled when it has read the
-- group's first window, and stops within the group; and a file replaced
-- before a worker of a parallel plan opens it. This suite runs only on a
-- build with injection points; on another it ends here.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set parquet_test :libdir '/tessera_parquet_test' :dlsuffix
\set parquet_module :libdir '/tessera_parquet_test'
CREATE FUNCTION parquet_test_injection() RETURNS boolean
    AS :'parquet_test', 'tessera_parquet_test_injection' LANGUAGE C STRICT;
SELECT NOT parquet_test_injection() AS skip \gset
\if :skip
DROP FUNCTION parquet_test_injection();
\quit
\endif

CREATE EXTENSION tessera;
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';
CREATE EXTENSION tessera_parquet;
CREATE FUNCTION parquet_test_write(text, text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_write' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_cancel_after(text, int) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_cancel_after' LANGUAGE C;
CREATE FUNCTION parquet_test_windows() RETURNS int
    AS :'parquet_test', 'tessera_parquet_test_windows' LANGUAGE C STRICT;
\getenv abs_builddir PG_ABS_BUILDDIR
\set million :abs_builddir '/results/parquet_files/million.parquet'
SELECT parquet_test_write(:'million',
    '{"group_rows": 1000000, "columns": [{"name": "i", "type": "int64", "range": 1000000}]}');
CREATE SERVER pq FOREIGN DATA WRAPPER tessera_parquet;
CREATE FOREIGN TABLE t_million (i bigint) SERVER pq OPTIONS (files :'million');

-- spec: parquet-fdw/A cancel within a group of rows
-- The group holds 977 windows of 1024 rows; the query stops, 57014,
-- having read fewer. Once with Tessera off and once with it on.
SET tessera.enable = off;
EXPLAIN (COSTS OFF) SELECT sum(i) FROM t_million;
SELECT parquet_test_cancel_after(:'parquet_module', 1);
\set VERBOSITY sqlstate
SELECT sum(i) FROM t_million;
\set VERBOSITY default
SELECT parquet_test_windows() BETWEEN 1 AND 976 AS stopped_within_the_group;
RESET tessera.enable;
EXPLAIN (COSTS OFF) SELECT sum(i) FROM t_million;
SELECT parquet_test_cancel_after(:'parquet_module', 1);
\set VERBOSITY sqlstate
SELECT sum(i) FROM t_million;
\set VERBOSITY default
SELECT parquet_test_windows() BETWEEN 1 AND 976 AS stopped_within_the_group;
-- Under a clause the source checks whose only row is the last, which the
-- footer cannot rule out, the cancel comes in the pass over the clause's
-- column, before the group is selected.
EXPLAIN (COSTS OFF) SELECT count(*) FROM t_million WHERE i > 999998;
SELECT parquet_test_cancel_after(:'parquet_module', 1);
\set VERBOSITY sqlstate
SELECT count(*) FROM t_million WHERE i > 999998;
\set VERBOSITY default
SELECT parquet_test_windows() BETWEEN 1 AND 976 AS stopped_within_the_pass;
SELECT parquet_test_cancel_after(:'parquet_module', NULL);
-- Under clauses on two columns, the first passing every row, the cancel
-- comes in the pass over the second column's windows, the first's 977
-- read; serial, so that this backend reads them. Without the cancel, the
-- second column read for every row, its last window of 576 rows too.
\set million_two :abs_builddir '/results/parquet_files/million_two.parquet'
SELECT parquet_test_write(:'million_two', '{"group_rows": 1000000, "columns": [
    {"name": "a", "type": "int64", "range": 1000000},
    {"name": "b", "type": "int64", "range": 1000000}]}');
CREATE FOREIGN TABLE t_million_two (a bigint, b bigint) SERVER pq OPTIONS (files :'million_two');
SET max_parallel_workers_per_gather = 0;
EXPLAIN (COSTS OFF) SELECT count(*) FROM t_million_two WHERE a >= 0 AND b > 999998;
SELECT parquet_test_cancel_after(:'parquet_module', 1000);
\set VERBOSITY sqlstate
SELECT count(*) FROM t_million_two WHERE a >= 0 AND b > 999998;
\set VERBOSITY default
SELECT parquet_test_windows() BETWEEN 1000 AND 1953 AS stopped_within_the_second_column;
SELECT parquet_test_cancel_after(:'parquet_module', NULL);
SELECT count(*) AS counted FROM t_million_two WHERE a >= 0 AND b > 999998;
RESET max_parallel_workers_per_gather;
-- Without the cancel, every window.
SELECT sum(i) = 999999::numeric * 1000000 / 2 AS every_row FROM t_million;

-- The windows a scan reads, counted at the same injection point, with a
-- cancel that never comes: a group of three windows whose middle one
-- holds no row TessFilter's clause passes. The node reads a's three
-- windows, and b's first and last, each once, forward: the last is read
-- forward after the gap, not again for each of its batches. Where the
-- source checks the clause itself, its pass reads a's three windows and
-- then b's two.
\set gap :abs_builddir '/results/parquet_files/gap.parquet'
SELECT parquet_test_write(:'gap', '{"group_rows": 3072, "columns": [
    {"name": "a", "type": "int64", "values": ' ||
    (SELECT json_agg(CASE WHEN g / 1024 = 1 THEN 0 ELSE 1 END) FROM generate_series(0, 3071) g) ||
    '}, {"name": "b", "type": "int64", "range": 3072}]}');
CREATE FOREIGN TABLE t_gap (a bigint, b bigint) SERVER pq OPTIONS (files :'gap');
EXPLAIN (COSTS OFF) SELECT sum(b) FROM t_gap WHERE a + 0 <> 0;
SELECT parquet_test_cancel_after(:'parquet_module', 1000000);
SELECT sum(b) = 3071 * 3072 / 2 - (1024 + 2047) * 1024 / 2 AS passed_rows
FROM t_gap WHERE a + 0 <> 0;
SELECT parquet_test_windows() AS windows_read;
SELECT parquet_test_cancel_after(:'parquet_module', 1000000);
SELECT sum(b) = 3071 * 3072 / 2 - (1024 + 2047) * 1024 / 2 AS passed_rows FROM t_gap WHERE a <> 0;
SELECT parquet_test_windows() AS windows_read_under_the_source;
-- Clauses on both columns: the pass reads a's three windows and b's two,
-- not b's middle one, which a leaves no row in.
SELECT parquet_test_cancel_after(:'parquet_module', 1000000);
SELECT count(*) = 2048 AS passed_rows FROM t_gap WHERE a <> 0 AND b >= 0;
SELECT parquet_test_windows() AS windows_read_under_two_clauses;
SELECT parquet_test_cancel_after(:'parquet_module', NULL);

-- spec: parquet-fdw/A file replaced between participants
-- A parallel plan whose leader has begun its scan, the file replaced by
-- a rename with one of its bytes and time before a worker opens it,
-- through an injection point before each file a worker opens: the worker
-- raises 55000. Once with Tessera off and once with it on.
CREATE FUNCTION parquet_test_replace_in_worker(text, bool) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_replace_in_worker' LANGUAGE C STRICT;
\set eight :abs_builddir '/results/parquet_files/eight_cancel.parquet'
SELECT parquet_test_write(:'eight',
    '{"group_rows": 1000, "columns": [{"name": "i", "type": "int64", "range": 8000}]}');
CREATE FOREIGN TABLE t_eight (i bigint) SERVER pq OPTIONS (files :'eight');
SET max_parallel_workers_per_gather = 2;
SET min_parallel_table_scan_size = 0;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET parallel_leader_participation = off;
SELECT parquet_test_replace_in_worker(:'parquet_module', true);
SET tessera.enable = off;
\set VERBOSITY sqlstate
SELECT sum(i) FROM t_eight;
\set VERBOSITY default
RESET tessera.enable;
\set VERBOSITY sqlstate
SELECT sum(i) FROM t_eight;
\set VERBOSITY default
SELECT parquet_test_replace_in_worker(:'parquet_module', false);
SELECT sum(i) FROM t_eight;
RESET max_parallel_workers_per_gather;
RESET min_parallel_table_scan_size;
RESET parallel_setup_cost;
RESET parallel_tuple_cost;
RESET parallel_leader_participation;

-- The loops over a table's files and its groups of rows, each cancelled
-- at its first turn: the query ends, 57014, after that turn. A table of
-- five files, the first with no group, each other of two, of a pattern
-- and a path, through the watch of interrupt_loops; ANALYZE draws its
-- sample's positions where the files hold more rows than it takes, and
-- the rows left out where they are more than half. In a parallel plan
-- the leader lays out the list of files and groups and the workers
-- attach it, and each worker's first group lies past the file without
-- one.
\set interrupt_test :libdir '/tessera_interrupt_test' :dlsuffix
\set loop_module :libdir '/tessera_interrupt_test'
\getenv abs_srcdir PG_ABS_SRCDIR
\set loop_watch :abs_srcdir '/sql/include/loop_watch.sql'
\set ECHO none
\i :loop_watch
\set ECHO all
\set many :abs_builddir '/results/parquet_files/many_'
SELECT parquet_test_write(:'many' || '0.parquet',
    '{"no_group": true, "columns": [{"name": "i", "type": "int64", "values": []}]}');
SELECT parquet_test_write(:'many' || f || '.parquet',
    '{"group_rows": 1500, "columns": [{"name": "i", "type": "int64", "range": 3000}]}')
FROM generate_series(1, 4) AS f;
\set many_files :many '*.parquet,' :many '1.parquet'
CREATE FOREIGN TABLE t_many (i bigint) SERVER pq OPTIONS (files :'many_files');
SELECT count(*), sum(i) FROM t_many;
-- The check of a table's options, as it is made.
SELECT loop_cancelled(:'loop_module', 'options',
    $$CREATE FOREIGN TABLE t_options (i bigint) SERVER pq OPTIONS (files '/nowhere/a.parquet')$$);
SELECT loop, loop_cancelled(:'loop_module', loop, 'SELECT sum(i) FROM t_many')
FROM unnest(ARRAY['files split', 'expand patterns', 'expand paths', 'check files',
    'check groups', 'planned patterns', 'planned paths', 'planned strings',
    'first groups', 'next file', 'scan windows']) AS loop;
-- The pass over the clauses the source checks, a window at a time, and
-- the wrapper's own scan, Tessera off.
SELECT loop_cancelled(:'loop_module', 'pass windows', 'SELECT count(*) FROM t_many WHERE i > 10');
SET tessera.enable = off;
SELECT loop_cancelled(:'loop_module', 'fdw windows', 'SELECT sum(i) FROM t_many');
RESET tessera.enable;
SELECT loop, loop_cancelled(:'loop_module', loop, 'ANALYZE t_many')
FROM unnest(ARRAY['analyze files', 'analyze groups', 'sample groups', 'group bits',
    'sample windows']) AS loop;
SET default_statistics_target = 1;
SELECT loop, loop_cancelled(:'loop_module', loop, 'ANALYZE t_many')
FROM unnest(ARRAY['draw rounds', 'draws', 'draw doubles', 'group marks']) AS loop;
SET default_statistics_target = 30;
SELECT loop_cancelled(:'loop_module', 'complement', 'ANALYZE t_many');
RESET default_statistics_target;
SET max_parallel_workers_per_gather = 2;
SET min_parallel_table_scan_size = 0;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET parallel_leader_participation = off;
SELECT workers_launched('SELECT sum(i) FROM t_many') AS workers;
SELECT loop, loop_cancelled(:'loop_module', loop, 'SELECT sum(i) FROM t_many')
FROM unnest(ARRAY['total groups', 'list size', 'share groups', 'share group rows',
    'share paths']) AS loop;
SELECT loop, loop_cancelled_everywhere(:'loop_module', loop, 'SELECT sum(i) FROM t_many')
FROM unnest(ARRAY['attach groups', 'attach paths', 'take group']) AS loop;
SELECT sum(i) FROM t_many;
RESET max_parallel_workers_per_gather;
RESET min_parallel_table_scan_size;
RESET parallel_setup_cost;
RESET parallel_tuple_cost;
RESET parallel_leader_participation;
DROP FOREIGN TABLE t_many;
DROP FUNCTION workers_launched(text), loop_cancelled_everywhere(text, text, text),
    loop_flagged(text, text, text), loop_cancelled(text, text, text, integer, boolean),
    loop_turns(text, text, text);
DROP FUNCTION interrupt_loop(text, text, integer, boolean, boolean), interrupt_turns();

-- contract: string-bytes/bytes past a batch
-- The references that keep a batch's bytes where they are. With each
-- ask made to read the batch's window again, behind the reader, and the
-- column asked as Datum values before its first ask in the bytes form,
-- so that this ask's window is a read behind too, whose arrays the later
-- asks replace, the test module reads the first ask's bytes again after
-- the later asks, in C, so that ASan sees a buffer freed early, and the
-- reader keeps no other reference to them; every row is its value's, and
-- the two asks of a column through a dictionary name two dictionaries,
-- so that the second gives no indexes. The module fails where no
-- reference lives while the batch does, or one is left after a rescan
-- or the scan's end; an error raised right after a reference is taken
-- leaves none either.
CREATE FUNCTION parquet_test_bytes(text, int, int, bigint, bool, bool, bool DEFAULT false)
    RETURNS TABLE (col text, n int, ask text, bytes bytea, ind int, dict bool)
    AS :'parquet_test', 'tessera_parquet_test_bytes' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_holds() RETURNS bigint
    AS :'parquet_test', 'tessera_parquet_test_holds' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_point(text, text, bool) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_point' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_every_row() RETURNS int
    AS :'parquet_test', 'tessera_parquet_test_every_row' LANGUAGE C STRICT;
\set held :abs_builddir '/results/parquet_files/held_'
SELECT parquet_test_write(:'held' || f || '.parquet', json_build_object(
    'dictionary', f = 'dict', 'columns', json_build_array(
      json_build_object('name', 's', 'type', 'bytes', 'logical', 'string', 'values',
        (SELECT json_agg(CASE WHEN n % 6 = 1 THEN NULL ELSE repeat('é', n % 9) || n % 11 END
                         ORDER BY n)
         FROM generate_series(0, 99) n))))::text)
FROM (VALUES ('plain'), ('dict')) t(f);
\set held_plain :held 'plain.parquet'
\set held_dict :held 'dict.parquet'
CREATE FOREIGN TABLE t_held_plain (s text) SERVER pq OPTIONS (files :'held_plain');
CREATE FOREIGN TABLE t_held_dict (s text) SERVER pq OPTIONS (files :'held_dict');
CREATE TABLE h_held AS
SELECT n, CASE WHEN n % 6 = 1 THEN NULL ELSE repeat('é', n % 9) || n % 11 END AS s
FROM generate_series(0, 99) n;
SELECT parquet_test_point(:'parquet_module', 'tessera-parquet-again', true);
SELECT tbl, max_rows, ask, count(*) AS asked, bool_or(dict) AS dict,
       count(*) FILTER (WHERE bytes IS DISTINCT FROM convert_to(h.s, 'UTF8')) AS differ
FROM (VALUES ('t_held_plain'), ('t_held_dict')) t(tbl),
     (VALUES (64, 0), (10, 6)) b(max_rows, skip),
     parquet_test_bytes(format('SELECT s FROM %s', tbl), max_rows, skip,
                        x'5555555555555555'::bigint, true, true) p
     JOIN h_held h ON h.n = p.n
GROUP BY tbl, max_rows, ask ORDER BY tbl, max_rows, ask;
-- The same in batches of ten, the six before the one checked, and those
-- after the rescan, asked first for every row in the bytes form.
SELECT tbl, ask, count(*) AS asked,
       count(*) FILTER (WHERE bytes IS DISTINCT FROM convert_to(h.s, 'UTF8')) AS differ
FROM (VALUES ('t_held_plain'), ('t_held_dict')) t(tbl),
     parquet_test_bytes(format('SELECT s FROM %s', tbl), 10, 6,
                        x'5555555555555555'::bigint, true, true, true) p
     JOIN h_held h ON h.n = p.n
GROUP BY tbl, ask ORDER BY tbl, ask;
-- spec: string-bytes/A dictionary given again
-- A grouping over windows read again at each ask, over two chunks of 1100
-- rows whose dictionaries give one index to two values: in each chunk the
-- first batch reads the window of 1024 rows forward, every later batch of
-- it reads it behind, decoding the chunk's dictionary anew under a new
-- identity, and the first batch of the rows past it reads forward again.
-- The key's numbers of the indexes are dropped at each new identity; the
-- heap's groups. Kept across the second chunk, the first's numbers would
-- be taken for its values.
SELECT parquet_test_write(:'held' || 'two.parquet', json_build_object(
    'group_rows', 1100, 'dictionary', true, 'columns', json_build_array(
      json_build_object('name', 's', 'type', 'bytes', 'logical', 'string', 'values',
        (SELECT json_agg(CASE WHEN n % 6 = 1 THEN NULL ELSE repeat('é', n % 9) || n % 11 END
                         ORDER BY n)
         FROM generate_series(0, 2199) n))))::text);
\set held_two :held 'two.parquet'
CREATE FOREIGN TABLE t_held_two (s text) SERVER pq OPTIONS (files :'held_two');
CREATE TABLE h_held_two AS
SELECT CASE WHEN n % 6 = 1 THEN NULL ELSE repeat('é', n % 9) || n % 11 END AS s
FROM generate_series(0, 2199) n;
SELECT (SELECT array_agg(x ORDER BY x) FROM
          (SELECT s || ':' || count(*) AS x FROM t_held_two GROUP BY s) a) IS NOT DISTINCT FROM
       (SELECT array_agg(x ORDER BY x) FROM
          (SELECT s || ':' || count(*) AS x FROM h_held_two GROUP BY s) b) AS same_groups;
DROP FOREIGN TABLE t_held_two;
DROP TABLE h_held_two;
SELECT parquet_test_point(:'parquet_module', 'tessera-parquet-again', false);
SELECT parquet_test_holds() AS holds \gset
SELECT parquet_test_point(:'parquet_module', 'tessera-parquet-bytes', true);
SELECT count(*) FROM parquet_test_bytes('SELECT s FROM t_held_dict', 64, 0, 1, false, false);
SELECT parquet_test_point(:'parquet_module', 'tessera-parquet-bytes', false);
SELECT parquet_test_holds() - :holds AS left_after_the_error;

-- Which reader the pass over the clauses takes for a later column,
-- counted at the point where it makes one of every row: three groups of
-- 5 000 rows in windows of 1 024. Under k < 40 the rows left lie in two
-- windows a group, 2 048 rows: s's in 4 runs, b's in 55 and 54 after
-- s <> 'x', under 2 048 / 32, so both take readers for their selections.
-- Under k < 60 b's rows left run 81 and 82 times in the same windows,
-- past 2 048 / 32 though not past the group's 5 000 / 32, so b takes a
-- reader of every row in the two groups its footer keeps, as the rule
-- sets the runs against the windows read. s <> 'x' leaves two rows in
-- three, runs of a row or two, so b takes one in each of those groups;
-- under k < 1000 and s <> 'x', b and t take one in each of the three
-- groups, s not.
-- A name not begun by p: the suite parquet, run again, would take the
-- file by its pattern p*.parquet in the same directory.
\set pass :abs_builddir '/results/parquet_files/readers_pass.parquet'
SELECT parquet_test_write(:'pass', json_build_object(
    'group_rows', 5000, 'page_rows', 300, 'dictionary', true,
    'compression', 'snappy', 'columns', json_build_array(
      json_build_object('name', 'k', 'type', 'int32', 'values',
        (SELECT json_agg(i % 2500 ORDER BY i) FROM generate_series(0, 14999) i)),
      json_build_object('name', 's', 'type', 'bytes', 'logical', 'string', 'values',
        (SELECT json_agg(CASE WHEN i % 3 = 0 THEN 'x' ELSE 'v' || i % 50 END ORDER BY i)
         FROM generate_series(0, 14999) i)),
      json_build_object('name', 'b', 'type', 'int32', 'values',
        (SELECT json_agg(i ORDER BY i) FROM generate_series(0, 14999) i)),
      json_build_object('name', 't', 'type', 'bytes', 'logical', 'string', 'values',
        (SELECT json_agg('row ' || i ORDER BY i) FROM generate_series(0, 14999) i))))::text);
CREATE FOREIGN TABLE t_pass_readers (k integer, s text, b integer, t text)
    SERVER pq OPTIONS (files :'pass');
CREATE FUNCTION readers_of(module text, clauses text, OUT counted bigint, OUT every_row int)
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM parquet_test_point(module, 'tessera-parquet-every-row', true);
    EXECUTE format('SELECT count(*) FROM t_pass_readers WHERE %s', clauses) INTO counted;
    every_row := parquet_test_every_row();
    PERFORM parquet_test_point(module, 'tessera-parquet-every-row', false);
END $$;
SET max_parallel_workers_per_gather = 0;
SELECT c AS clauses, r.counted, r.every_row AS every_row_readers
FROM unnest(ARRAY[
    'k < 40 AND s <> ''x'' AND b < 10000',
    'k < 60 AND s <> ''x'' AND b < 10000',
    's <> ''x'' AND b < 10000',
    'k < 1000 AND s <> ''x'' AND b <> 2501 AND t LIKE ''row%''']) WITH ORDINALITY AS u(c, o),
     LATERAL readers_of(:'parquet_module', c) r
ORDER BY o;
RESET max_parallel_workers_per_gather;
DROP FUNCTION readers_of(text, text);

-- spec: parquet-copy/An error or a cancel leaves the target
-- A COPY to a Parquet file cancelled while it writes, at the top and
-- inside an EXCEPTION block, and one whose backend another session ends
-- by pg_terminate_backend while it writes: each leaves the old file at
-- the target, no temporary file and no writer alive, and the next copy
-- writes its file.
-- The errors that leave the target are parquet_copy's.
\set copy_dir :abs_builddir '/results/parquet_copy_cancel'
\set target :copy_dir '/target.parquet'
CREATE FUNCTION parquet_test_fresh_dir(text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_fresh_dir' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_hold(text, text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_hold' LANGUAGE C;
CREATE FUNCTION parquet_test_writers() RETURNS bigint
    AS :'parquet_test', 'tessera_parquet_test_writers' LANGUAGE C STRICT;
-- The temporary files in a directory: the names that begin with a dot.
CREATE FUNCTION temporaries(dir text) RETURNS bigint LANGUAGE sql AS $$
    SELECT count(*) FROM pg_ls_dir(dir) f WHERE f LIKE '.%'
$$;
-- The backend that holds at a turn of a loop, waited for up to a minute.
CREATE FUNCTION held_backend() RETURNS int LANGUAGE plpgsql AS $$
DECLARE
    found int;
BEGIN
    FOR i IN 1..600 LOOP
        PERFORM pg_stat_clear_snapshot();
        SELECT pid INTO found FROM pg_stat_activity WHERE wait_event = 'ParquetTestHold';
        IF found IS NOT NULL THEN
            RETURN found;
        END IF;
        PERFORM pg_sleep(0.1);
    END LOOP;
    RETURN NULL;
END $$;
-- Whether a backend has exited, waited for up to a minute.
CREATE FUNCTION exited(backend int) RETURNS boolean LANGUAGE plpgsql AS $$
BEGIN
    FOR i IN 1..600 LOOP
        PERFORM pg_stat_clear_snapshot();
        IF NOT EXISTS (SELECT FROM pg_stat_activity WHERE pid = backend) THEN
            RETURN true;
        END IF;
        PERFORM pg_sleep(0.1);
    END LOOP;
    RETURN false;
END $$;
SELECT parquet_test_fresh_dir(:'copy_dir');
COPY (SELECT 1 AS a) TO :'target' (FORMAT parquet);
CREATE FOREIGN TABLE t_target (a int) SERVER pq OPTIONS (files :'target');
\set ECHO none
\i :loop_watch
\set ECHO all
-- A copy of a row writes in two turns: the magic, then the rest.
SELECT loop_turns(:'loop_module', 'parquet copy write',
    format('COPY (SELECT 2 AS a) TO %L (FORMAT parquet)', :'copy_dir' || '/turns.parquet'))
    AS turns;
-- Cancelled at the second turn, at the top.
SELECT interrupt_loop(:'loop_module', 'parquet copy write', 2, false, false);
COPY (SELECT 2 AS a) TO :'target' (FORMAT parquet);
SELECT interrupt_loop(:'loop_module', NULL, 0, false, false);
SELECT a, temporaries(:'copy_dir') AS temporaries, parquet_test_writers() AS writers
FROM t_target;
-- And inside an EXCEPTION block.
SELECT loop_cancelled(:'loop_module', 'parquet copy write',
    format('COPY (SELECT 2 AS a) TO %L (FORMAT parquet)', :'target'), 2) AS cancelled;
SELECT a, temporaries(:'copy_dir') AS temporaries, parquet_test_writers() AS writers
FROM t_target;
-- Ended: a second session, a psql of this server's in the background,
-- holds at the first turn, its temporary file made; this one finds it
-- waiting and ends it.
SELECT setting AS bindir FROM pg_config WHERE name = 'BINDIR' \gset
\setenv COPY_PSQL :bindir/psql
\setenv COPY_DB :DBNAME
\setenv COPY_MODULE :parquet_module
\setenv COPY_TARGET :target
\! "$COPY_PSQL" -X -q -d "$COPY_DB" -c "LOAD 'tessera_parquet'" -c "SELECT parquet_test_hold('$COPY_MODULE', 'parquet copy write')" -c "COPY (SELECT 3 AS a) TO '$COPY_TARGET' (FORMAT parquet)" > /dev/null 2>&1 &
SELECT held_backend() AS held \gset
SELECT :held IS NOT NULL AS found, temporaries(:'copy_dir') AS while_held;
SELECT pg_terminate_backend(:held) AS terminated;
SELECT exited(:held) AS exited;
SELECT parquet_test_hold(:'parquet_module', NULL);
SELECT a, temporaries(:'copy_dir') AS temporaries FROM t_target;
-- The next copy writes its file.
COPY (SELECT 4 AS a) TO :'target' (FORMAT parquet);
SELECT a, temporaries(:'copy_dir') AS temporaries FROM t_target;
-- spec: parquet-copy/The bits given before the rename
-- A file of mode 0640 at the target, and a table copied over it in
-- parallel, the backend not taking part: each worker reads the
-- temporary file's mode at an injection point of its write, 0600 then;
-- after the statement the target's mode is 0640, and the wrapper over
-- it returns the table's rows.
CREATE FUNCTION parquet_test_copy_write(text, text, text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_copy_write' LANGUAGE C;
CREATE FUNCTION parquet_test_mode(text) RETURNS text
    AS :'parquet_test', 'tessera_parquet_test_mode' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_set_mode(text, int) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_set_mode' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_copy(OUT parallel boolean, OUT reason text, OUT workers int,
                                  OUT worker_groups bigint, OUT backend_groups bigint,
                                  OUT pieces bigint)
    AS :'parquet_test', 'tessera_parquet_test_copy' LANGUAGE C STRICT;
CREATE TABLE par (a int);
INSERT INTO par SELECT generate_series(1, 1000);
ANALYZE par;
\set seen :copy_dir '/seen.txt'
SELECT parquet_test_set_mode(:'target', 416);
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET parallel_leader_participation = off;
SET tessera.enable = off;
SELECT parquet_test_copy_write(:'parquet_module', 'mode', :'seen');
COPY par TO :'target' (FORMAT parquet);
SELECT parquet_test_copy_write(:'parquet_module', NULL, NULL);
SELECT parallel, workers FROM parquet_test_copy();
SELECT rtrim(pg_read_file(:'seen'), E'\n') AS while_written,
       parquet_test_mode(:'target') AS after;
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries FROM t_target;

-- spec: parquet-copy/An error or a cancel in a worker
-- A copy in parallel cancelled by an injection point of a worker's
-- write, its range of the file reserved: 57014, at the top and inside an
-- EXCEPTION block that catches it. Then the temporary file replaced at
-- an injection point before each worker opens it, by a rename and by a
-- symbolic link: 55000. Then a second session's copy in parallel, whose
-- workers hold at the loop that writes a group's body, its backend ended
-- by pg_terminate_backend. After each the target as it was, no temporary
-- file and no writer alive; then the next copy writes its file.
SELECT parquet_test_copy_write(:'parquet_module', 'cancel', :'copy_dir' || '/cancel-1');
\set VERBOSITY sqlstate
COPY par TO :'target' (FORMAT parquet);
\set VERBOSITY default
SELECT parquet_test_copy_write(:'parquet_module', NULL, NULL);
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries,
       parquet_test_writers() AS writers
FROM t_target;
SELECT parquet_test_copy_write(:'parquet_module', 'cancel', :'copy_dir' || '/cancel-2');
SELECT set_config('copy.target', :'target', false) IS NOT NULL AS set;
DO $$
BEGIN
    EXECUTE format('COPY par TO %L (FORMAT parquet)', current_setting('copy.target'));
EXCEPTION WHEN query_canceled THEN
    RAISE NOTICE 'caught %', SQLSTATE;
END $$;
SELECT parquet_test_copy_write(:'parquet_module', NULL, NULL);
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries,
       parquet_test_writers() AS writers
FROM t_target;
SELECT parquet_test_copy_write(:'parquet_module', 'replace', NULL);
\set VERBOSITY sqlstate
COPY par TO :'target' (FORMAT parquet);
\set VERBOSITY default
SELECT parquet_test_copy_write(:'parquet_module', 'link', NULL);
\set VERBOSITY sqlstate
COPY par TO :'target' (FORMAT parquet);
\set VERBOSITY default
SELECT parquet_test_copy_write(:'parquet_module', NULL, NULL);
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries,
       parquet_test_writers() AS writers
FROM t_target;
\! "$COPY_PSQL" -X -q -d "$COPY_DB" -c "LOAD 'tessera_parquet'" -c "SET parallel_setup_cost = 0" -c "SET parallel_tuple_cost = 0" -c "SET min_parallel_table_scan_size = 0" -c "SET parallel_leader_participation = off" -c "SET tessera.enable = off" -c "SELECT parquet_test_hold('$COPY_MODULE', 'parquet copy body')" -c "COPY par TO '$COPY_TARGET' (FORMAT parquet)" > /dev/null 2>&1 &
SELECT held_backend() AS held \gset
SELECT leader_pid AS leader FROM pg_stat_activity WHERE pid = :held \gset
SELECT :leader IS NOT NULL AS by_a_worker, temporaries(:'copy_dir') AS while_held;
SELECT pg_terminate_backend(:leader) AS terminated;
SELECT exited(:leader) AS backend_exited, exited(:held) AS worker_exited;
SELECT parquet_test_hold(:'parquet_module', NULL);
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries FROM t_target;
COPY par TO :'target' (FORMAT parquet);
SELECT parallel, workers FROM parquet_test_copy();
SELECT count(*), sum(a), temporaries(:'copy_dir') AS temporaries FROM t_target;
RESET tessera.enable;
RESET parallel_leader_participation;
RESET min_parallel_table_scan_size;
RESET parallel_tuple_cost;
RESET parallel_setup_cost;
DROP TABLE par;
DROP FUNCTION parquet_test_copy_write(text, text, text), parquet_test_mode(text),
    parquet_test_set_mode(text, int), parquet_test_copy();
DROP FOREIGN TABLE t_target;
DROP FUNCTION parquet_test_fresh_dir(text), parquet_test_hold(text, text),
    parquet_test_writers(), temporaries(text), held_backend(), exited(int);
DROP FUNCTION loop_turns(text, text, text), loop_cancelled(text, text, text, integer, boolean),
    loop_flagged(text, text, text), loop_cancelled_everywhere(text, text, text),
    workers_launched(text);
DROP FUNCTION interrupt_loop(text, text, integer, boolean, boolean), interrupt_turns();

DROP FOREIGN TABLE t_million, t_million_two, t_eight, t_gap, t_held_plain, t_held_dict,
    t_pass_readers;
DROP TABLE h_held;
DROP SERVER pq;
DROP FUNCTION parquet_test_injection(), parquet_test_write(text, text),
    parquet_test_cancel_after(text, int), parquet_test_windows(),
    parquet_test_replace_in_worker(text, bool),
    parquet_test_bytes(text, int, int, bigint, bool, bool, bool), parquet_test_holds(),
    parquet_test_point(text, text, bool), parquet_test_every_row();
DROP EXTENSION tessera_parquet;
DROP EXTENSION tessera;
