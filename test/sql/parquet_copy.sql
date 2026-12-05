-- COPY ... TO ... (FORMAT parquet) of the module tessera_parquet: the
-- statements it takes and those it leaves to the core, and what it
-- refuses before it reads a row, each compared with the core's COPY in
-- the format csv where the core has the rule.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set parquet_test :libdir '/tessera_parquet_test' :dlsuffix
\getenv abs_builddir PG_ABS_BUILDDIR
\set dir :abs_builddir '/results/parquet_copy'
CREATE EXTENSION tessera;
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';
CREATE EXTENSION tessera_parquet;
CREATE FUNCTION parquet_test_fresh_dir(text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_fresh_dir' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_mode(text) RETURNS text
    AS :'parquet_test', 'tessera_parquet_test_mode' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_set_mode(text, int) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_set_mode' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_symlink(text, text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_symlink' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_fifo(text) RETURNS void
    AS :'parquet_test', 'tessera_parquet_test_fifo' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_raw_text(bytea) RETURNS text
    AS :'parquet_test', 'tessera_parquet_test_raw_text' LANGUAGE C STRICT;
CREATE SERVER pq FOREIGN DATA WRAPPER tessera_parquet;

-- The SQLSTATE a statement raises, or ok: the paths of the files, which
-- the messages name, differ from one machine to another.
CREATE FUNCTION sqlstate_of(statement text) RETURNS text LANGUAGE plpgsql AS $$
BEGIN
    EXECUTE statement;
    RETURN 'ok';
EXCEPTION WHEN OTHERS THEN
    RETURN SQLSTATE;
END $$;
-- The SQLSTATE of a COPY of a source to a path with options.
CREATE FUNCTION copy_state(source text, path text, options text) RETURNS text
    LANGUAGE sql AS $$
    SELECT sqlstate_of(format('COPY %s TO %L (%s)', source, path, options))
$$;
-- The names in a directory, in order.
CREATE FUNCTION files(dir text) RETURNS text LANGUAGE sql AS $$
    SELECT coalesce(string_agg(f, ' ' ORDER BY f), '') FROM pg_ls_dir(dir) f
$$;
-- The temporary files in a directory: the names that begin with a dot.
CREATE FUNCTION temporaries(dir text) RETURNS bigint LANGUAGE sql AS $$
    SELECT count(*) FROM pg_ls_dir(dir) f WHERE f LIKE '.%'
$$;
-- The rows two queries differ by, counted both ways.
CREATE FUNCTION differ(a text, b text) RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE
    n bigint;
BEGIN
    EXECUTE format('SELECT count(*) FROM ((%s EXCEPT ALL %s) UNION ALL (%s EXCEPT ALL %s)) d',
                   a, b, b, a) INTO n;
    RETURN n;
END $$;
-- The same with Tessera off, then on.
CREATE FUNCTION differ_off_on(a text, b text) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    off bigint;
    on_ bigint;
BEGIN
    PERFORM set_config('tessera.enable', 'off', true);
    off := differ(a, b);
    PERFORM set_config('tessera.enable', 'on', true);
    on_ := differ(a, b);
    RETURN off || ' ' || on_;
END $$;
-- The lines of a statement's EXPLAIN that match a pattern.
CREATE FUNCTION explain_lines(options text, statement text, pattern text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE format('EXPLAIN (%s, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) %s',
                               options, statement) LOOP
        IF line ~ pattern THEN
            RETURN NEXT trim(line);
        END IF;
    END LOOP;
END $$;
SELECT parquet_test_fresh_dir(:'dir');
SELECT set_config('copy.dir', :'dir', false) IS NOT NULL AS dir_set;

CREATE TABLE t (a int, b text);
INSERT INTO t VALUES (1, 'one'), (2, NULL), (3, 'three');
CREATE ROLE parquet_copy_reader;
GRANT SELECT ON t TO parquet_copy_reader;

-- spec: parquet-copy/Options and forms refused
-- The options are checked after the rights and before the path, so a
-- relative path shows their messages.
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION zstd);
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION fast);
COPY t TO 'x.parquet' (FORMAT parquet, HEADER);
COPY t TO 'x.parquet' (FORMAT parquet, fill 1);
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION snappy, COMPRESSION snappy);
COPY t TO 'x.parquet' (FORMAT csv, FORMAT parquet);
COPY t FROM 'x.parquet' (FORMAT parquet);
COPY t TO STDOUT (FORMAT parquet);
COPY t TO PROGRAM 'cat' (FORMAT parquet);
-- A role without the right to write files is refused before its
-- options, as the core refuses it.
SET ROLE parquet_copy_reader;
SELECT copy_state('t', :'dir' || '/r.parquet', 'FORMAT parquet, fill 1') AS parquet,
       copy_state('t', :'dir' || '/r.csv', 'FORMAT csv, fill 1') AS csv;
RESET ROLE;
SELECT files(:'dir') AS no_file;

-- The rights and the paths, against the core's.
SET ROLE parquet_copy_reader;
SELECT copy_state('t', :'dir' || '/r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('t', :'dir' || '/r.csv', 'FORMAT csv') AS csv;
RESET ROLE;
SELECT copy_state('t', 'r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('t', 'r.csv', 'FORMAT csv') AS csv;
SELECT copy_state('t', :'dir', 'FORMAT parquet') AS parquet,
       copy_state('t', :'dir', 'FORMAT csv') AS csv;
\set locked :dir '/locked.csv'
COPY t TO :'locked' (FORMAT csv);
SELECT parquet_test_set_mode(:'locked', 256);
SELECT copy_state('t', :'locked', 'FORMAT parquet') AS parquet,
       copy_state('t', :'locked', 'FORMAT csv') AS csv;
SELECT parquet_test_mode(:'locked') AS mode, pg_read_file(:'locked') AS left_as_it_was;

-- spec: parquet-copy/Targets that are not regular files
\set linked :dir '/linked.csv'
\set link :dir '/link.parquet'
\set pipe :dir '/pipe.parquet'
COPY t TO :'linked' (FORMAT csv);
SELECT parquet_test_symlink(:'linked', :'link');
SELECT parquet_test_fifo(:'pipe');
SELECT copy_state('t', :'link', 'FORMAT parquet') AS link,
       copy_state('t', :'pipe', 'FORMAT parquet') AS pipe;
SELECT parquet_test_mode(:'link') IS NOT NULL AS link_left,
       pg_read_file(:'linked') AS its_file, parquet_test_mode(:'pipe') AS pipe_mode;

-- A query to a file, without COMPRESSION and with each of its values:
-- each reports its count of rows, the wrapper over each file returns the
-- rows with Tessera off and on, and each new file is readable by others.
\set q_default :dir '/q_default.parquet'
\set q_snappy :dir '/q_snappy.parquet'
\set q_plain :dir '/q_plain.parquet'
COPY (SELECT a, b FROM t ORDER BY a) TO :'q_default' (FORMAT parquet);
SELECT :ROW_COUNT AS q_default;
COPY (SELECT a, b FROM t ORDER BY a) TO :'q_snappy' (FORMAT parquet, COMPRESSION snappy);
SELECT :ROW_COUNT AS q_snappy;
COPY (SELECT a, b FROM t ORDER BY a) TO :'q_plain' (FORMAT 'parquet', COMPRESSION 'uncompressed');
SELECT :ROW_COUNT AS q_plain;
CREATE FOREIGN TABLE q_default (a int, b text) SERVER pq OPTIONS (files :'q_default');
CREATE FOREIGN TABLE q_snappy (a int, b text) SERVER pq OPTIONS (files :'q_snappy');
CREATE FOREIGN TABLE q_plain (a int, b text) SERVER pq OPTIONS (files :'q_plain');
SELECT differ_off_on('TABLE q_default', 'TABLE t') AS q_default,
       differ_off_on('TABLE q_snappy', 'TABLE t') AS q_snappy,
       differ_off_on('TABLE q_plain', 'TABLE t') AS q_plain;
SELECT parquet_test_mode(:'q_default') AS q_default, parquet_test_mode(:'q_snappy') AS q_snappy,
       parquet_test_mode(:'q_plain') AS q_plain;
-- The queries the core takes: VALUES, TABLE, and a change with RETURNING,
-- whose rows are written in the order the query returns them.
\set q_values :dir '/q_values.parquet'
COPY (VALUES (2, 'b'), (1, 'a')) TO :'q_values' (FORMAT parquet);
CREATE FOREIGN TABLE q_values (column1 int, column2 text) SERVER pq OPTIONS (files :'q_values');
SELECT * FROM q_values;
\set q_returning :dir '/q_returning.parquet'
CREATE TABLE t_changed (a int, b text);
COPY (INSERT INTO t_changed SELECT a, b FROM t RETURNING a, b) TO :'q_returning' (FORMAT parquet);
CREATE FOREIGN TABLE q_returning (a int, b text) SERVER pq OPTIONS (files :'q_returning');
SELECT differ('TABLE q_returning', 'TABLE t') AS returning_differ,
       differ('TABLE t_changed', 'TABLE t') AS inserted_differ;

-- spec: parquet-copy/A statement run twice from a function
-- A function whose COPY is planned once and run twice: the module works
-- on a copy of the cached statement, and GET DIAGNOSTICS reads its count.
DO $do$
BEGIN
    EXECUTE format($f$CREATE FUNCTION copy_twice() RETURNS bigint LANGUAGE plpgsql AS $b$
DECLARE
    n bigint;
BEGIN
    COPY (SELECT a, b FROM t ORDER BY a) TO %L (FORMAT parquet);
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END $b$$f$, current_setting('copy.dir') || '/twice.parquet');
END $do$;
SELECT copy_twice() AS first;
SELECT copy_twice() AS second;
\set twice :dir '/twice.parquet'
CREATE FOREIGN TABLE twice (a int, b text) SERVER pq OPTIONS (files :'twice');
SELECT differ_off_on('TABLE twice', 'TABLE t') AS rows_differ;

-- Every type of the list, and domains over integer and varchar(10), with
-- NULL values in each column, read back by a foreign table that declares
-- each column of the same type, a domain's of its base type.
CREATE DOMAIN small_int AS integer CHECK (VALUE < 1000);
CREATE DOMAIN short_text AS varchar(10);
CREATE TABLE types (bo boolean, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, v varchar,
    vn varchar(5), by bytea, di small_int, dt short_text);
INSERT INTO types VALUES
    (true, 1, 2, 3, 1.5, 2.5, '2024-02-29', '2024-02-29 12:34:56.789012',
     '2024-02-29 12:34:56.789012+03', 'text', 'varchar', 'five', '\x0102', 7, 'domain'),
    (false, -1, -2, -3, -1.5, -2.5, '1969-12-31', '1969-12-31 23:59:59.999999',
     '1969-12-31 23:59:59.999999+00', 'é', '', 'x', '\x', 999, ''),
    (NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
     NULL, NULL);
\set types :dir '/types.parquet'
COPY (TABLE types) TO :'types' (FORMAT parquet);
CREATE FOREIGN TABLE types_back (bo boolean, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, v varchar,
    vn varchar(5), by bytea, di integer, dt varchar(10))
    SERVER pq OPTIONS (files :'types');
SELECT differ_off_on('TABLE types_back', 'TABLE types') AS rows_differ;

-- Values at the edges of their types: the least and greatest integers,
-- floating point zeros, NaN and infinities compared bit for bit,
-- PostgreSQL's first date and time, its last date, the last time a file
-- holds, empty strings, characters of two, three and four bytes, a bytea
-- with zero bytes and values of a megabyte.
CREATE TABLE edges (n int, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, by bytea);
INSERT INTO edges VALUES
    (1, '-32768', '-2147483648', '-9223372036854775808', '0', '0', '4713-11-24 BC',
     '4713-11-24 00:00:00 BC', '4713-11-24 00:00:00+00 BC', '', '\x'),
    (2, '32767', '2147483647', '9223372036854775807', '-0', '-0', '5874897-12-31',
     '294247-01-10 04:00:54.775807', '294247-01-10 04:00:54.775807+00',
     U&'\00e9 \20ac \+01f600', '\x00ff00'),
    (3, NULL, NULL, NULL, 'NaN', 'NaN', NULL, NULL, NULL, repeat(U&'\0436', 524288),
     decode(repeat('00ff', 524288), 'hex')),
    (4, NULL, NULL, NULL, 'Infinity', 'Infinity', NULL, NULL, NULL, NULL, NULL),
    (5, NULL, NULL, NULL, '-Infinity', '-Infinity', NULL, NULL, NULL, NULL, NULL);
\set edges :dir '/edges.parquet'
COPY (TABLE edges) TO :'edges' (FORMAT parquet);
CREATE FOREIGN TABLE edges_back (n int, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, by bytea)
    SERVER pq OPTIONS (files :'edges');
SELECT differ_off_on(
    'SELECT n, i2, i4, i8, float4send(f4), float8send(f8), d, ts, tz, s, by FROM edges_back',
    'SELECT n, i2, i4, i8, float4send(f4), float8send(f8), d, ts, tz, s, by FROM edges')
    AS rows_differ;

-- Values refused, each naming its column, and no file left.
SELECT parquet_test_fresh_dir(:'dir' || '/refused');
\set refused :dir '/refused/r.parquet'
COPY (SELECT n, d FROM (VALUES (1, date '2000-01-01'), (2, 'infinity')) v(n, d) ORDER BY n)
    TO :'refused' (FORMAT parquet);
COPY (SELECT '-infinity'::timestamptz AS tz) TO :'refused' (FORMAT parquet);
COPY (SELECT '294247-01-10 04:00:54.775808'::timestamp AS ts) TO :'refused' (FORMAT parquet);
COPY (SELECT parquet_test_raw_text('\x61ff'::bytea) AS s) TO :'refused' (FORMAT parquet);
COPY (SELECT parquet_test_raw_text('\x610062'::bytea) AS s) TO :'refused' (FORMAT parquet);
-- Columns refused before a row is read, each naming its column.
COPY (SELECT 1::numeric AS n) TO :'refused' (FORMAT parquet);
COPY (SELECT '00000000-0000-0000-0000-000000000000'::uuid AS u) TO :'refused' (FORMAT parquet);
COPY (SELECT '{}'::json AS j) TO :'refused' (FORMAT parquet);
COPY (SELECT ARRAY[1] AS a) TO :'refused' (FORMAT parquet);
COPY (SELECT now()::timestamp(0) AS t0) TO :'refused' (FORMAT parquet);
COPY (SELECT 1 AS a, 2 AS a) TO :'refused' (FORMAT parquet);
COPY (SELECT) TO :'refused' (FORMAT parquet);
SELECT files(:'dir' || '/refused') AS no_file;

-- Queries refused as the core refuses them.
CREATE TABLE t_nothing (a int);
CREATE RULE t_nothing_insert AS ON INSERT TO t_nothing DO INSTEAD NOTHING;
SELECT copy_state('(SELECT a INTO t_into FROM t)', :'refused', 'FORMAT parquet') AS parquet,
       copy_state('(SELECT a INTO t_into FROM t)', :'refused', 'FORMAT csv') AS csv;
SELECT copy_state('(INSERT INTO t_changed VALUES (9))', :'refused', 'FORMAT parquet') AS parquet,
       copy_state('(INSERT INTO t_changed VALUES (9))', :'refused', 'FORMAT csv') AS csv;
SELECT copy_state('(INSERT INTO t_nothing VALUES (1) RETURNING a)', :'refused', 'FORMAT parquet')
       AS parquet,
       copy_state('(INSERT INTO t_nothing VALUES (1) RETURNING a)', :'refused', 'FORMAT csv')
       AS csv;
SELECT files(:'dir' || '/refused') AS no_file;
-- A relative path, checked after the query is planned, as the core does.
SELECT copy_state('(SELECT a INTO t_into FROM t)', 'r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('(SELECT a INTO t_into FROM t)', 'r.csv', 'FORMAT csv') AS csv;
SELECT copy_state('(TABLE t)', 'r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('(TABLE t)', 'r.csv', 'FORMAT csv') AS csv;
-- A directory that does not exist.
SELECT copy_state('(TABLE t)', :'dir' || '/none/r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('(TABLE t)', :'dir' || '/none/r.csv', 'FORMAT csv') AS csv;

-- spec: parquet-copy/Groups skipped by their statistics
-- One file of 2,100,000 rows ordered by a key: three groups of rows, the
-- rows read back with Tessera off and on, and a range inside the last
-- group skips the other two by their statistics.
\set big :dir '/big.parquet'
COPY (SELECT g AS k FROM generate_series(1, 2100000) g ORDER BY g) TO :'big' (FORMAT parquet);
SELECT :ROW_COUNT AS big;
CREATE FOREIGN TABLE big (k int) SERVER pq OPTIONS (files :'big');
SELECT explain_lines('ANALYZE false', 'SELECT * FROM big', 'Row Groups');
SET tessera.enable = off;
SELECT count(*), sum(k), min(k), max(k) FROM big;
RESET tessera.enable;
SELECT count(*), sum(k), min(k), max(k) FROM big;
SELECT explain_lines('ANALYZE',
    'SELECT count(*) FROM big WHERE k BETWEEN 2097200 AND 2097300',
    'Row Groups (Read|Skipped)');
SELECT count(*) FROM big WHERE k BETWEEN 2097200 AND 2097300;

-- An empty result: a file of the columns and no group.
\set empty :dir '/empty.parquet'
COPY (SELECT a, b FROM t WHERE false) TO :'empty' (FORMAT parquet);
SELECT :ROW_COUNT AS empty;
CREATE FOREIGN TABLE empty_back (a int, b text) SERVER pq OPTIONS (files :'empty');
SELECT count(*) FROM empty_back;

-- A file replaced: the new rows, the old file's permission bits, and no
-- temporary file left.
\set replaced :dir '/replaced.parquet'
COPY (SELECT a, b FROM t) TO :'replaced' (FORMAT parquet);
SELECT parquet_test_set_mode(:'replaced', 384);
COPY (SELECT a * 10 AS a, b FROM t) TO :'replaced' (FORMAT parquet);
CREATE FOREIGN TABLE replaced (a int, b text) SERVER pq OPTIONS (files :'replaced');
SELECT differ_off_on('TABLE replaced', 'SELECT a * 10, b FROM t') AS rows_differ,
       parquet_test_mode(:'replaced') AS mode, temporaries(:'dir') AS temporaries;

-- A transaction that copied a file and rolled back leaves the file.
\set rolled :dir '/rolled.parquet'
BEGIN;
COPY (SELECT a, b FROM t) TO :'rolled' (FORMAT parquet);
ROLLBACK;
CREATE FOREIGN TABLE rolled (a int, b text) SERVER pq OPTIONS (files :'rolled');
SELECT differ_off_on('TABLE rolled', 'TABLE t') AS rows_differ;

-- An error leaves the target as it was: a value refused after the first
-- group of rows was written, at the top and inside an EXCEPTION block,
-- and a temporary file the server may not create, inside such a block.
\set kept :dir '/kept.parquet'
COPY (SELECT a, b FROM t) TO :'kept' (FORMAT parquet);
CREATE FOREIGN TABLE kept (a int, b text) SERVER pq OPTIONS (files :'kept');
COPY (SELECT CASE WHEN g < 1100000 THEN date '2000-01-01' ELSE 'infinity' END AS d
      FROM generate_series(1, 1100000) g) TO :'kept' (FORMAT parquet);
SELECT differ_off_on('TABLE kept', 'TABLE t') AS rows_differ, temporaries(:'dir') AS temporaries;
DO $$
BEGIN
    EXECUTE format($c$COPY (SELECT CASE WHEN g < 1100000 THEN date '2000-01-01'
                                    ELSE 'infinity' END AS d
                         FROM generate_series(1, 1100000) g) TO %L (FORMAT parquet)$c$,
                   current_setting('copy.dir') || '/kept.parquet');
EXCEPTION WHEN OTHERS THEN
    RAISE NOTICE 'caught %', SQLSTATE;
END $$;
SELECT differ_off_on('TABLE kept', 'TABLE t') AS rows_differ, temporaries(:'dir') AS temporaries;
SELECT parquet_test_fresh_dir(:'dir' || '/closed');
SELECT parquet_test_set_mode(:'dir' || '/closed', 320);
DO $$
BEGIN
    EXECUTE format('COPY (SELECT 1 AS a) TO %L (FORMAT parquet)',
                   current_setting('copy.dir') || '/closed/c.parquet');
EXCEPTION WHEN OTHERS THEN
    RAISE NOTICE 'caught %', SQLSTATE;
END $$;
SELECT parquet_test_set_mode(:'dir' || '/closed', 448);
SELECT files(:'dir' || '/closed') AS nothing_left;
-- The session's next copy writes its file.
COPY (SELECT a * 2 AS a, b FROM t) TO :'kept' (FORMAT parquet);
SELECT differ_off_on('TABLE kept', 'SELECT a * 2, b FROM t') AS rows_differ,
       temporaries(:'dir') AS temporaries;

-- A temporary name taken: a new session's first two names hold a file
-- and a symbolic link, which the copy steps past; then its next ten
-- names hold files, and the copy is refused. Each is left as it was.
\c
LOAD 'tessera';
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';
LOAD 'tessera_parquet';
\set taken_dir :dir '/taken'
SELECT parquet_test_fresh_dir(:'taken_dir');
SELECT set_config('copy.dir', :'taken_dir', false) IS NOT NULL AS dir_set;
SELECT pg_backend_pid() AS pid \gset
\set taken :taken_dir '/taken.parquet'
\set taken0 :taken_dir '/.taken.parquet.tmp.' :pid '.0'
\set taken1 :taken_dir '/.taken.parquet.tmp.' :pid '.1'
COPY (SELECT 'zero' AS z) TO :'taken0' (FORMAT csv);
SELECT parquet_test_symlink(:'linked', :'taken1');
COPY (SELECT a, b FROM t) TO :'taken' (FORMAT parquet);
CREATE FOREIGN TABLE taken (a int, b text) SERVER pq OPTIONS (files :'taken');
SELECT differ_off_on('TABLE taken', 'TABLE t') AS rows_differ;
DO $$
BEGIN
    FOR i IN 3..12 LOOP
        EXECUTE format('COPY (SELECT %s AS n) TO %L (FORMAT csv)', i,
                       format('%s/.taken.parquet.tmp.%s.%s', current_setting('copy.dir'),
                              pg_backend_pid(), i));
    END LOOP;
END $$;
SELECT copy_state('(SELECT 1 AS a)', :'taken', 'FORMAT parquet') AS eleventh;
SELECT differ_off_on('TABLE taken', 'TABLE t') AS rows_differ,
       temporaries(:'taken_dir') AS temporaries,
       rtrim(pg_read_file(:'taken0'), E'\n') AS first,
       parquet_test_mode(:'taken1') IS NOT NULL AS link_left,
       replace(pg_read_file(:'linked'), E'\n', ' ') AS its_file,
       (SELECT string_agg(rtrim(pg_read_file(format('%s/.taken.parquet.tmp.%s.%s',
                                                    :'taken_dir', pg_backend_pid(), i)),
                                E'\n'), ' ' ORDER BY i)
        FROM generate_series(3, 12) i) AS the_ten;
SELECT set_config('copy.dir', :'dir', false) IS NOT NULL AS dir_set_again;

-- A database of the encoding LATIN1: a text column is refused; a column
-- of a name that is not ASCII is written under its name in UTF-8.
\set main_db :DBNAME
\set latin_text :dir '/latin_text.parquet'
\set latin_name :dir '/latin_name.parquet'
CREATE DATABASE parquet_copy_latin1 ENCODING 'LATIN1' LC_COLLATE 'C' LC_CTYPE 'C'
    TEMPLATE template0;
\c parquet_copy_latin1
LOAD 'tessera_parquet';
COPY (SELECT 'x'::text AS s) TO :'latin_text' (FORMAT parquet);
COPY (SELECT 1 AS "é") TO :'latin_name' (FORMAT parquet);
\c :main_db
DROP DATABASE parquet_copy_latin1;
LOAD 'tessera';
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';
LOAD 'tessera_parquet';
CREATE FOREIGN TABLE latin_name ("é" int) SERVER pq OPTIONS (files :'latin_name');
SELECT * FROM latin_name;
SELECT parquet_test_mode(:'latin_text') AS latin_text;

-- spec: parquet-copy/Every other COPY is the core's
COPY t TO STDOUT;
COPY t TO STDOUT (FORMAT csv);
\set loaded :dir '/loaded.bin'
\set core :dir '/core.bin'
COPY t TO STDOUT (FORMAT binary) \g :loaded
CREATE TABLE t_in (a int, b text);
COPY t_in FROM STDIN;
4	four
5	\N
\.
COPY t_in FROM STDIN (FORMAT csv);
6,six
\.
TABLE t_in;
-- A session that has not loaded the module: the core's binary output is
-- the same, and the format is not one it knows.
\c
COPY t TO STDOUT (FORMAT binary) \g :core
SELECT pg_read_binary_file(:'loaded') = pg_read_binary_file(:'core') AS same_binary;
COPY t TO 'x.parquet' (FORMAT parquet);

SET client_min_messages = warning;
DROP SERVER pq CASCADE;
RESET client_min_messages;
DROP TABLE t, t_in, t_changed, t_nothing, types, edges;
DROP DOMAIN small_int, short_text;
DROP ROLE parquet_copy_reader;
DROP FUNCTION copy_state(text, text, text), sqlstate_of(text), files(text),
    temporaries(text), differ(text, text), differ_off_on(text, text),
    explain_lines(text, text, text), copy_twice(),
    parquet_test_fresh_dir(text), parquet_test_mode(text),
    parquet_test_set_mode(text, int), parquet_test_symlink(text, text),
    parquet_test_fifo(text), parquet_test_raw_text(bytea);
DROP EXTENSION tessera_parquet;
DROP EXTENSION tessera;
