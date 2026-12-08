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
CREATE FUNCTION parquet_test_schema(text) RETURNS text
    AS :'parquet_test', 'tessera_parquet_test_schema' LANGUAGE C STRICT;
CREATE FUNCTION parquet_test_writers() RETURNS bigint
    AS :'parquet_test', 'tessera_parquet_test_writers' LANGUAGE C STRICT;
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
-- The value of PostgreSQL 19 and later, or of 18.
CREATE FUNCTION by_version(since_19 text, on_18 text) RETURNS text LANGUAGE sql AS $$
    SELECT CASE WHEN current_setting('server_version_num')::int >= 190000
                THEN since_19 ELSE on_18 END
$$;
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
-- relative path shows their messages; each refusal is followed by its
-- SQLSTATE.
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION zstd);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION fast);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT parquet, HEADER);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT parquet, fill 1);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT parquet, COMPRESSION snappy, COMPRESSION snappy);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT csv, FORMAT parquet);
\echo :SQLSTATE
COPY t TO 'x.parquet' (FORMAT bogus, FORMAT parquet);
\echo :SQLSTATE
COPY t FROM 'x.parquet' (FORMAT parquet);
\echo :SQLSTATE
COPY t TO STDOUT (FORMAT parquet);
\echo :SQLSTATE
COPY t TO PROGRAM 'cat' (FORMAT parquet);
\echo :SQLSTATE
-- A role without the right to write files is refused before its
-- options, as the core refuses it.
SET ROLE parquet_copy_reader;
SELECT copy_state('t', :'dir' || '/r.parquet', 'FORMAT parquet, fill 1') AS parquet,
       copy_state('t', :'dir' || '/r.csv', 'FORMAT csv, fill 1') AS csv;
RESET ROLE;
SELECT files(:'dir') AS no_file;

-- spec: parquet-copy/Rights and paths refused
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
-- A directory that does not exist.
SELECT copy_state('t', :'dir' || '/none/r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('t', :'dir' || '/none/r.csv', 'FORMAT csv') AS csv;
SELECT files(:'dir') AS no_file_but_the_locked;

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

-- spec: parquet-copy/A table and a query to a file
-- A table and a query to files, without COMPRESSION and with each of its
-- values: each reports its count of rows, each file has its codec, the
-- wrapper over each returns the rows with Tessera off and on, and each new
-- file is readable by others.
\set t_default :dir '/t_default.parquet'
\set t_snappy :dir '/t_snappy.parquet'
\set t_plain :dir '/t_plain.parquet'
COPY t TO :'t_default' (FORMAT parquet);
SELECT :ROW_COUNT AS t_default;
COPY t TO :'t_snappy' (FORMAT parquet, COMPRESSION snappy);
SELECT :ROW_COUNT AS t_snappy;
COPY t TO :'t_plain' (FORMAT parquet, COMPRESSION uncompressed);
SELECT :ROW_COUNT AS t_plain;
CREATE FOREIGN TABLE t_default (a int, b text) SERVER pq OPTIONS (files :'t_default');
CREATE FOREIGN TABLE t_snappy (a int, b text) SERVER pq OPTIONS (files :'t_snappy');
CREATE FOREIGN TABLE t_plain (a int, b text) SERVER pq OPTIONS (files :'t_plain');
SELECT differ_off_on('TABLE t_default', 'TABLE t') AS t_default,
       differ_off_on('TABLE t_snappy', 'TABLE t') AS t_snappy,
       differ_off_on('TABLE t_plain', 'TABLE t') AS t_plain;
SELECT parquet_test_schema(:'t_default') AS t_default;
SELECT parquet_test_schema(:'t_plain') AS t_plain;
SELECT parquet_test_mode(:'t_default') AS t_default, parquet_test_mode(:'t_snappy') AS t_snappy,
       parquet_test_mode(:'t_plain') AS t_plain;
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
SELECT parquet_test_schema(:'q_snappy') AS q_snappy;
SELECT parquet_test_schema(:'q_plain') AS q_plain;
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

-- spec: parquet-copy/A member of pg_write_server_files
-- spec: parquet-copy/Privileges and row security
-- A member of pg_write_server_files, not a superuser: a table it may
-- read, a table of which it may read one column, and a table with a
-- generated column whose policy shows it half of the rows.
CREATE ROLE parquet_copy_writer IN ROLE pg_write_server_files;
GRANT SELECT ON t TO parquet_copy_writer;
CREATE TABLE secret (a int, hidden text);
INSERT INTO secret VALUES (1, 'x'), (2, 'y');
GRANT SELECT (a) ON secret TO parquet_copy_writer;
CREATE TABLE policed (a int, g int GENERATED ALWAYS AS (a * 2) STORED);
INSERT INTO policed (a) SELECT generate_series(1, 4);
ALTER TABLE policed ENABLE ROW LEVEL SECURITY;
CREATE POLICY policed_even ON policed FOR SELECT USING (a % 2 = 0);
GRANT SELECT ON policed TO parquet_copy_writer;
CREATE TABLE policed_parts (a int) PARTITION BY RANGE (a);
CREATE TABLE policed_parts_1 PARTITION OF policed_parts FOR VALUES FROM (0) TO (10);
CREATE TABLE policed_parts_2 PARTITION OF policed_parts FOR VALUES FROM (10) TO (20);
INSERT INTO policed_parts SELECT generate_series(1, 18);
ALTER TABLE policed_parts ENABLE ROW LEVEL SECURITY;
CREATE POLICY policed_parts_even ON policed_parts FOR SELECT USING (a % 2 = 0);
GRANT SELECT ON policed_parts TO parquet_copy_writer;
\set member :dir '/member.parquet'
\set secret_a :dir '/secret_a.parquet'
\set secret_a_csv :dir '/secret_a.csv'
\set policed :dir '/policed.parquet'
\set policed_csv :dir '/policed.csv'
\set parts :dir '/policed_parts.parquet'
\set parts_csv :dir '/policed_parts.csv'
SET ROLE parquet_copy_writer;
COPY t TO :'member' (FORMAT parquet);
COPY secret (a) TO :'secret_a' (FORMAT parquet);
COPY secret (a) TO :'secret_a_csv' (FORMAT csv);
SELECT copy_state('secret', :'dir' || '/secret.parquet', 'FORMAT parquet') AS parquet,
       copy_state('secret', :'dir' || '/secret.csv', 'FORMAT csv') AS csv;
COPY policed TO :'policed' (FORMAT parquet);
COPY policed TO :'policed_csv' (FORMAT csv);
COPY policed_parts TO :'parts' (FORMAT parquet);
COPY policed_parts TO :'parts_csv' (FORMAT csv);
RESET ROLE;
CREATE FOREIGN TABLE member (a int, b text) SERVER pq OPTIONS (files :'member');
CREATE FOREIGN TABLE secret_a (a int) SERVER pq OPTIONS (files :'secret_a');
CREATE FOREIGN TABLE policed_back (a int, g int) SERVER pq OPTIONS (files :'policed');
CREATE TABLE secret_a_csv (a int);
COPY secret_a_csv FROM :'secret_a_csv' (FORMAT csv);
CREATE TABLE policed_csv (a int, g int);
COPY policed_csv FROM :'policed_csv' (FORMAT csv);
SELECT differ_off_on('TABLE member', 'TABLE t') AS member,
       differ_off_on('TABLE secret_a', 'TABLE secret_a_csv') AS secret_a,
       differ_off_on('TABLE policed_back', 'TABLE policed_csv') AS policed;
SELECT parquet_test_schema(:'policed') AS policed, (SELECT count(*) FROM policed_csv) AS shown;
-- A partitioned table under a policy: the rows of its partitions the
-- policy shows on PostgreSQL 19 and later, none on 18, as the core's.
CREATE FOREIGN TABLE parts_back (a int) SERVER pq OPTIONS (files :'parts');
CREATE TABLE parts_csv (a int);
COPY parts_csv FROM :'parts_csv' (FORMAT csv);
SELECT differ_off_on('TABLE parts_back', 'TABLE parts_csv') AS parts,
       (SELECT count(*) FROM parts_csv) = by_version('9', '0')::bigint AS shown_by_version;

-- spec: parquet-copy/A table, its columns and its children
-- A table with a generated column, a dropped column and a child, copied
-- whole and by a list in another order: the rows and the columns, in
-- their order, of the same statement in the format csv.
CREATE TABLE family (a int, gone int, g int GENERATED ALWAYS AS (a * 2) STORED, b text);
ALTER TABLE family DROP COLUMN gone;
CREATE TABLE family_child (c int) INHERITS (family);
INSERT INTO family (a, b) VALUES (1, 'one'), (2, NULL);
INSERT INTO family_child (a, b, c) VALUES (3, 'child', 9);
\set family :dir '/family.parquet'
\set family_list :dir '/family_list.parquet'
COPY family TO :'family' (FORMAT parquet);
COPY family (b, a) TO :'family_list' (FORMAT parquet);
SELECT parquet_test_schema(:'family') AS family;
SELECT parquet_test_schema(:'family_list') AS family_list;
COPY family TO STDOUT (FORMAT csv);
COPY family (b, a) TO STDOUT (FORMAT csv);
CREATE FOREIGN TABLE family_back (a int, b text) SERVER pq OPTIONS (files :'family');
CREATE FOREIGN TABLE family_list_back (b text, a int) SERVER pq OPTIONS (files :'family_list');
SELECT differ_off_on('TABLE family_back', 'SELECT a, b FROM ONLY family') AS family,
       differ_off_on('TABLE family_list_back', 'SELECT b, a FROM ONLY family') AS family_list;

-- spec: parquet-copy/A partitioned table
-- A partitioned table of two partitions: on 19 and later the rows of
-- both, as the format csv gives them; on 18 refused, 42809, as csv is.
-- One with a foreign partition is refused, 42809, on both.
CREATE TABLE parted (a int, b text) PARTITION BY RANGE (a);
CREATE TABLE parted_1 PARTITION OF parted FOR VALUES FROM (0) TO (10);
CREATE TABLE parted_2 PARTITION OF parted FOR VALUES FROM (10) TO (20);
INSERT INTO parted VALUES (1, 'one'), (11, 'eleven');
CREATE TABLE parted_far (a int, b text) PARTITION BY RANGE (a);
CREATE TABLE parted_far_1 PARTITION OF parted_far FOR VALUES FROM (0) TO (10);
CREATE FOREIGN TABLE parted_far_2 PARTITION OF parted_far FOR VALUES FROM (10) TO (20)
    SERVER pq OPTIONS (files :'q_default');
\set parted :dir '/parted.parquet'
SELECT parquet = csv AS same_state, parquet = by_version('ok', '42809') AS as_its_version
FROM (SELECT copy_state('parted', :'parted', 'FORMAT parquet') AS parquet,
             copy_state('parted', :'dir' || '/parted.csv', 'FORMAT csv') AS csv) s;
CREATE TABLE parted_csv (a int, b text);
DO $$
BEGIN
    IF by_version('t', 'f')::bool THEN
        EXECUTE format('COPY parted_csv FROM %L (FORMAT csv)',
                       current_setting('copy.dir') || '/parted.csv');
    END IF;
END $$;
CREATE FOREIGN TABLE parted_back (a int, b text) SERVER pq OPTIONS (files :'parted');
SELECT (SELECT count(*) FROM parted_csv) = by_version('2', '0')::int AS csv_rows,
       CASE WHEN by_version('t', 'f')::bool
            THEN differ('TABLE parted_back', 'TABLE parted_csv') ELSE 0 END AS rows_differ;
SELECT copy_state('parted_far', :'dir' || '/far.parquet', 'FORMAT parquet') AS parquet,
       copy_state('parted_far', :'dir' || '/far.csv', 'FORMAT csv') AS csv;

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

-- spec: parquet-copy/Every type read back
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
COPY types TO :'types' (FORMAT parquet);
CREATE FOREIGN TABLE types_back (bo boolean, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, v varchar,
    vn varchar(5), by bytea, di integer, dt varchar(10))
    SERVER pq OPTIONS (files :'types');
SELECT differ_off_on('TABLE types_back', 'TABLE types') AS rows_differ;

-- spec: parquet-copy/Values at the edges of their types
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
COPY edges TO :'edges' (FORMAT parquet);
CREATE FOREIGN TABLE edges_back (n int, i2 smallint, i4 integer, i8 bigint, f4 real,
    f8 double precision, d date, ts timestamp, tz timestamptz, s text, by bytea)
    SERVER pq OPTIONS (files :'edges');
SELECT differ_off_on(
    'SELECT n, i2, i4, i8, float4send(f4), float8send(f8), d, ts, tz, s, by FROM edges_back',
    'SELECT n, i2, i4, i8, float4send(f4), float8send(f8), d, ts, tz, s, by FROM edges')
    AS rows_differ;

-- spec: parquet-copy/Values refused
-- Values refused, each naming its column, and no file left.
SELECT parquet_test_fresh_dir(:'dir' || '/refused');
\set refused :dir '/refused/r.parquet'
CREATE TABLE r_date (n int, d date);
INSERT INTO r_date VALUES (1, '2000-01-01'), (2, 'infinity');
CREATE TABLE r_tz AS SELECT '-infinity'::timestamptz AS tz;
CREATE TABLE r_ts AS SELECT '294247-01-10 04:00:54.775808'::timestamp AS ts;
CREATE TABLE r_bytes AS SELECT parquet_test_raw_text('\x61ff'::bytea) AS s;
CREATE TABLE r_zero AS SELECT parquet_test_raw_text('\x610062'::bytea) AS s;
COPY r_date TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY r_tz TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY r_ts TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY r_bytes TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY r_zero TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
SELECT files(:'dir' || '/refused') AS no_file;

-- spec: parquet-copy/Columns refused
-- Columns refused before a row is read, each naming its column; the
-- encoding LATIN1 comes below, in a database of its own.
CREATE TABLE refused_types (n numeric, u uuid, j json, a int[], t0 timestamp(0));
COPY refused_types (n) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY refused_types (u) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY refused_types (j) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY refused_types (a) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY refused_types (t0) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY (SELECT 1 AS a, 2 AS a) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
COPY (SELECT) TO :'refused' (FORMAT parquet);
\echo :SQLSTATE
SELECT files(:'dir' || '/refused') AS no_file;

-- spec: parquet-copy/Relations and queries refused
-- Relations and queries refused as the core refuses them.
CREATE TABLE t_nothing (a int);
CREATE RULE t_nothing_insert AS ON INSERT TO t_nothing DO INSTEAD NOTHING;
CREATE VIEW t_view AS SELECT a, b FROM t;
CREATE SEQUENCE t_seq;
CREATE MATERIALIZED VIEW t_mat AS SELECT a, b FROM t WITH NO DATA;
CREATE TABLE t_gen (a int, g int GENERATED ALWAYS AS (a + 1) STORED);
SELECT source || options AS statement,
       copy_state(source, :'refused', 'FORMAT parquet' || options) AS parquet,
       copy_state(source, :'dir' || '/refused/r.csv', 'FORMAT csv' || options) AS csv
FROM (VALUES ('t_view', ''), ('q_default', ''), ('t_seq', ''), ('t_mat', ''),
             ('t_view', ', fill 1'), ('t_gen (a, g)', ''),
             ('(SELECT a INTO t_into FROM t)', ''), ('(INSERT INTO t_changed VALUES (9))', ''),
             ('(INSERT INTO t_nothing VALUES (1) RETURNING a)', ''), ('t (a, a)', ''),
             ('t (zz)', '')) v(source, options);
SELECT files(:'dir' || '/refused') AS no_file;
-- A relative path, checked after the query is planned, as the core does.
SELECT copy_state('(SELECT a INTO t_into FROM t)', 'r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('(SELECT a INTO t_into FROM t)', 'r.csv', 'FORMAT csv') AS csv;
SELECT copy_state('(TABLE t)', 'r.parquet', 'FORMAT parquet') AS parquet,
       copy_state('(TABLE t)', 'r.csv', 'FORMAT csv') AS csv;

-- spec: parquet-copy/Changes with RETURNING and a materialized view
-- A populated materialized view, and UPDATE, DELETE and MERGE with
-- RETURNING, each rolled back: each file the rows its statement gives.
REFRESH MATERIALIZED VIEW t_mat;
\set mat :dir '/mat.parquet'
\set upd :dir '/upd.parquet'
\set del :dir '/del.parquet'
\set mrg :dir '/mrg.parquet'
COPY t_mat TO :'mat' (FORMAT parquet);
BEGIN;
COPY (UPDATE t SET a = a + 100 RETURNING a, b) TO :'upd' (FORMAT parquet);
ROLLBACK;
BEGIN;
COPY (DELETE FROM t WHERE a > 1 RETURNING a, b) TO :'del' (FORMAT parquet);
ROLLBACK;
BEGIN;
COPY (MERGE INTO t USING (VALUES (1), (4)) v(k) ON t.a = v.k
      WHEN MATCHED THEN UPDATE SET b = 'merged'
      WHEN NOT MATCHED THEN INSERT VALUES (v.k, 'new')
      RETURNING t.a, t.b) TO :'mrg' (FORMAT parquet);
ROLLBACK;
CREATE FOREIGN TABLE mat_back (a int, b text) SERVER pq OPTIONS (files :'mat');
CREATE FOREIGN TABLE upd_back (a int, b text) SERVER pq OPTIONS (files :'upd');
CREATE FOREIGN TABLE del_back (a int, b text) SERVER pq OPTIONS (files :'del');
CREATE FOREIGN TABLE mrg_back (a int, b text) SERVER pq OPTIONS (files :'mrg');
SELECT differ_off_on('TABLE mat_back', 'TABLE t') AS mat,
       differ_off_on('TABLE upd_back', 'SELECT a + 100, b FROM t') AS upd,
       differ_off_on('TABLE del_back', 'SELECT a, b FROM t WHERE a > 1') AS del,
       differ_off_on('TABLE mrg_back', $$VALUES (1, 'merged'), (4, 'new')$$) AS mrg;

-- spec: parquet-copy/Groups of rows
-- A table of 2,100,000 rows: three groups of rows, the rows read back
-- with Tessera off and on. The backend copies it alone: each process
-- that writes closes its own last group, so the groups of a copy in
-- parallel depend on the workers it got.
CREATE TABLE big_rows AS SELECT g AS k FROM generate_series(1, 2100000) g;
\set big_table :dir '/big_table.parquet'
SET max_parallel_workers_per_gather = 0;
COPY big_rows TO :'big_table' (FORMAT parquet);
SELECT :ROW_COUNT AS big_table;
RESET max_parallel_workers_per_gather;
CREATE FOREIGN TABLE big_table (k int) SERVER pq OPTIONS (files :'big_table');
SELECT explain_lines('ANALYZE false', 'SELECT * FROM big_table', 'Row Groups');
SET tessera.enable = off;
SELECT count(*), sum(k), min(k), max(k) FROM big_table;
RESET tessera.enable;
SELECT count(*), sum(k), min(k), max(k) FROM big_table;

-- spec: parquet-copy/Groups skipped by their statistics
-- The same rows by a query ordered by their key: a range inside the last
-- group skips the other two by their statistics.
\set big :dir '/big.parquet'
COPY (SELECT k FROM big_rows ORDER BY k) TO :'big' (FORMAT parquet);
CREATE FOREIGN TABLE big (k int) SERVER pq OPTIONS (files :'big');
SELECT explain_lines('ANALYZE',
    'SELECT count(*) FROM big WHERE k BETWEEN 2097200 AND 2097300',
    'Row Groups (Read|Skipped)');
SELECT count(*) FROM big WHERE k BETWEEN 2097200 AND 2097300;

-- spec: parquet-copy/An empty table
-- An empty table: a file of the columns and no group.
\set empty :dir '/empty.parquet'
CREATE TABLE t_empty (a int, b text);
COPY t_empty TO :'empty' (FORMAT parquet);
SELECT :ROW_COUNT AS empty;
CREATE FOREIGN TABLE empty_back (a int, b text) SERVER pq OPTIONS (files :'empty');
SELECT count(*) FROM empty_back;
SELECT parquet_test_schema(:'empty') AS empty;

-- spec: parquet-copy/A file replaced
-- A file replaced: the new rows, the old file's permission bits but its
-- setuid bit, 04600, and no temporary file left.
\set replaced :dir '/replaced.parquet'
CREATE TABLE t_ten AS SELECT a * 10 AS a, b FROM t;
COPY t TO :'replaced' (FORMAT parquet);
SELECT parquet_test_set_mode(:'replaced', 2432);
COPY t_ten TO :'replaced' (FORMAT parquet);
CREATE FOREIGN TABLE replaced (a int, b text) SERVER pq OPTIONS (files :'replaced');
SELECT differ_off_on('TABLE replaced', 'TABLE t_ten') AS rows_differ,
       parquet_test_mode(:'replaced') AS mode, temporaries(:'dir') AS temporaries;

-- spec: parquet-copy/A rolled back transaction
-- A transaction that copied a file and rolled back leaves the file.
\set rolled :dir '/rolled.parquet'
BEGIN;
COPY t TO :'rolled' (FORMAT parquet);
ROLLBACK;
CREATE FOREIGN TABLE rolled (a int, b text) SERVER pq OPTIONS (files :'rolled');
SELECT differ_off_on('TABLE rolled', 'TABLE t') AS rows_differ;

-- spec: parquet-copy/An error or a cancel leaves the target
-- An error leaves the target as it was: a value refused after the first
-- group of rows was written, at the top and inside an EXCEPTION block,
-- and a temporary file the server may not create, inside such a block,
-- and no writer is left alive; the cancels and the end of a backend are
-- parquet_cancel's.
\set kept :dir '/kept.parquet'
COPY (SELECT a, b FROM t) TO :'kept' (FORMAT parquet);
CREATE FOREIGN TABLE kept (a int, b text) SERVER pq OPTIONS (files :'kept');
COPY (SELECT CASE WHEN g < 1100000 THEN date '2000-01-01' ELSE 'infinity' END AS d
      FROM generate_series(1, 1100000) g) TO :'kept' (FORMAT parquet);
SELECT differ_off_on('TABLE kept', 'TABLE t') AS rows_differ, temporaries(:'dir') AS temporaries,
       parquet_test_writers() AS writers;
DO $$
BEGIN
    EXECUTE format($c$COPY (SELECT CASE WHEN g < 1100000 THEN date '2000-01-01'
                                    ELSE 'infinity' END AS d
                         FROM generate_series(1, 1100000) g) TO %L (FORMAT parquet)$c$,
                   current_setting('copy.dir') || '/kept.parquet');
EXCEPTION WHEN OTHERS THEN
    RAISE NOTICE 'caught %', SQLSTATE;
END $$;
SELECT differ_off_on('TABLE kept', 'TABLE t') AS rows_differ, temporaries(:'dir') AS temporaries,
       parquet_test_writers() AS writers;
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
SELECT files(:'dir' || '/closed') AS nothing_left, parquet_test_writers() AS writers;
-- The session's next copy writes its file.
COPY (SELECT a * 2 AS a, b FROM t) TO :'kept' (FORMAT parquet);
SELECT differ_off_on('TABLE kept', 'SELECT a * 2, b FROM t') AS rows_differ,
       temporaries(:'dir') AS temporaries;

-- spec: parquet-copy/A temporary name taken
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
COPY t TO :'taken' (FORMAT parquet);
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
SELECT copy_state('t', :'taken', 'FORMAT parquet') AS eleventh;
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

-- spec: parquet-copy/Plans written by the backend alone
-- Copies of one table whose plans the backend writes alone, each with
-- its reason: an ORDER BY, with and without a LIMIT; a query with a WITH
-- clause, a subquery and a condition, whose plan has no Gather; a column
-- of pg_backend_pid(), which the Gather computes, under costs that make
-- the plan parallel, with Tessera off, whose scan of a small table costs
-- less than any parallel plan; and the table under debug_parallel_query with
-- parallel plans made costly, a Gather of one worker. The rows of each
-- file against those of the same copy in the format csv, and the
-- ordered copies' rows in their order.
CREATE FUNCTION parquet_test_copy(OUT parallel boolean, OUT reason text, OUT workers int,
                                  OUT worker_groups bigint, OUT backend_groups bigint,
                                  OUT pieces bigint)
    AS :'parquet_test', 'tessera_parquet_test_copy' LANGUAGE C STRICT;
CREATE TABLE par (a int, b text);
INSERT INTO par SELECT i, 'row ' || i FROM generate_series(1, 1000) i;
ANALYZE par;
CREATE TABLE copied_csv (a int, b text);
\set copied :dir '/copied.parquet'
CREATE FOREIGN TABLE copied_back (a int, b text) SERVER pq OPTIONS (files :'copied');
-- How a source was copied to Parquet, the rows its file and the same
-- copy in the format csv differ by, Tessera off then on, and for an
-- ordered source whether both hold the rows in the same order.
CREATE FUNCTION copied(source text, ordered boolean) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    dir text := current_setting('copy.dir');
    way record;
    same boolean;
BEGIN
    EXECUTE format('COPY %s TO %L (FORMAT parquet)', source, dir || '/copied.parquet');
    SELECT * INTO way FROM parquet_test_copy();
    EXECUTE format('COPY %s TO %L (FORMAT csv)', source, dir || '/copied.csv');
    TRUNCATE copied_csv;
    EXECUTE format('COPY copied_csv FROM %L (FORMAT csv)', dir || '/copied.csv');
    IF ordered THEN
        same := (SELECT string_agg(a || ' ' || b, ',') FROM copied_back) =
                (SELECT string_agg(a || ' ' || b, ',') FROM copied_csv);
    END IF;
    RETURN concat_ws(', ',
                     CASE WHEN way.parallel THEN 'parallel' ELSE 'backend: ' || way.reason END,
                     'differ ' || differ_off_on('TABLE copied_back', 'TABLE copied_csv'),
                     CASE WHEN ordered THEN 'in order ' || same END);
END $$;
SELECT copied('(SELECT * FROM par ORDER BY a DESC)', true) AS ordered;
SELECT copied('(SELECT * FROM par ORDER BY b LIMIT 100)', true) AS limited;
SELECT copied('(WITH w AS (SELECT * FROM par WHERE a > 10) '
              'SELECT * FROM (SELECT * FROM w) s WHERE a % 3 = 0)', false) AS nested;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.enable = off;
SELECT copied('(SELECT a + 0 * pg_backend_pid() AS a, b FROM par)', false) AS computed;
RESET tessera.enable;
RESET parallel_tuple_cost;
RESET min_parallel_table_scan_size;
SET parallel_setup_cost = 1000000000;
SET debug_parallel_query = on;
SELECT copied('par', false) AS one_worker;
RESET debug_parallel_query;
RESET parallel_setup_cost;

-- spec: parquet-copy/A table written by workers, its query by the backend
-- A table of 300,000 rows, which the core scans with two workers once a
-- table of a page may be scanned in parallel, copied under the core's
-- default costs, with Tessera off, whose own scan the core's model
-- prefers serial at this size: written in parallel, with groups written
-- by workers; the same table as a query in parentheses, at the session's
-- cost of a row through a Gather, by the backend alone.
CREATE TABLE wide (a int, b text);
INSERT INTO wide SELECT i, 'row ' || i FROM generate_series(1, 300000) i;
ANALYZE wide;
\set wide_file :dir '/wide.parquet'
CREATE FOREIGN TABLE wide_back (a int, b text) SERVER pq OPTIONS (files :'wide_file');
SET min_parallel_table_scan_size = '8kB';
SET tessera.enable = off;
COPY wide TO :'wide_file' (FORMAT parquet);
SELECT parallel, workers, worker_groups > 0 AS by_workers FROM parquet_test_copy();
SELECT differ_off_on('TABLE wide_back', 'TABLE wide') AS rows_differ;
COPY (SELECT * FROM wide) TO :'wide_file' (FORMAT parquet);
SELECT parallel, reason FROM parquet_test_copy();
SELECT differ_off_on('TABLE wide_back', 'TABLE wide') AS rows_differ;

-- spec: parquet-copy/No worker started
-- The same table with no worker to start: written in parallel by the
-- backend alone.
SET max_parallel_workers = 0;
COPY wide TO :'wide_file' (FORMAT parquet);
SELECT parallel, workers, worker_groups, backend_groups > 0 AS by_backend
FROM parquet_test_copy();
RESET max_parallel_workers;
SELECT differ_off_on('TABLE wide_back', 'TABLE wide') AS rows_differ;
RESET min_parallel_table_scan_size;
RESET tessera.enable;

-- spec: parquet-copy/A table, a partitioned table and row security
-- Under costs that make small plans parallel: a table, a query of a
-- partitioned table, a query whose Gather carries a subquery the backend
-- runs once, and a table whose policy shows half of its rows,
-- each with the backend taking part and not, and the query with Tessera
-- on, its Append then over Tessera's scans, whose model keeps the scan
-- of a small table serial; each statement's count of rows and
-- the rows of its file against the same statement in the format csv,
-- and with the backend not taking part, two workers and every group
-- written by a worker. Then a table of bytea values of 100,000 bytes
-- all 0xFF, which the descriptions of its groups keep whole: a
-- description joined from more than one piece.
CREATE TABLE ppar (a int, b text) PARTITION BY RANGE (a);
CREATE TABLE ppar_1 PARTITION OF ppar FOR VALUES FROM (0) TO (500);
CREATE TABLE ppar_2 PARTITION OF ppar FOR VALUES FROM (500) TO (2000);
INSERT INTO ppar SELECT a, b FROM par;
CREATE TABLE rpar (a int, b text);
INSERT INTO rpar SELECT a, b FROM par;
ALTER TABLE rpar ENABLE ROW LEVEL SECURITY;
CREATE POLICY rpar_even ON rpar FOR SELECT USING (a % 2 = 0);
GRANT SELECT ON rpar TO parquet_copy_writer;
GRANT SELECT ON copied_csv TO parquet_copy_writer;
GRANT TRUNCATE, INSERT ON copied_csv TO parquet_copy_writer;
GRANT pg_read_server_files TO parquet_copy_writer;
GRANT SELECT ON copied_back TO parquet_copy_writer;
ANALYZE ppar, rpar;
-- A source copied to Parquet and to csv in parallel: the workers, the
-- backend's part when it takes none, whether the two report the same
-- count of rows, and the rows the files differ by, Tessera off then on,
-- which leaves Tessera on until the statement ends: one a statement.
CREATE FUNCTION written(source text) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    dir text := current_setting('copy.dir');
    way record;
    parquet_rows bigint;
    csv_rows bigint;
BEGIN
    EXECUTE format('COPY %s TO %L (FORMAT parquet)', source, dir || '/copied.parquet');
    GET DIAGNOSTICS parquet_rows = ROW_COUNT;
    SELECT * INTO way FROM parquet_test_copy();
    EXECUTE format('COPY %s TO %L (FORMAT csv)', source, dir || '/copied.csv');
    GET DIAGNOSTICS csv_rows = ROW_COUNT;
    TRUNCATE copied_csv;
    EXECUTE format('COPY copied_csv FROM %L (FORMAT csv)', dir || '/copied.csv');
    RETURN concat_ws(', ',
                     CASE WHEN way.parallel THEN 'parallel' ELSE 'backend: ' || way.reason END,
                     CASE WHEN NOT current_setting('parallel_leader_participation')::boolean
                          THEN 'workers ' || way.workers || ', groups by the backend '
                               || way.backend_groups END,
                     'rows ' || CASE WHEN parquet_rows = csv_rows THEN 'as csv'
                                     ELSE parquet_rows || ' against ' || csv_rows END,
                     'differ ' || differ_off_on('TABLE copied_back', 'TABLE copied_csv'));
END $$;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET tessera.enable = off;
SET parallel_leader_participation = off;
SELECT written('par') AS par_alone;
SELECT written('(SELECT * FROM ppar)') AS ppar_alone;
SELECT written('(SELECT * FROM par WHERE a > (SELECT avg(a) FROM par))') AS initplan_alone;
SET ROLE parquet_copy_writer;
SELECT written('rpar') AS rpar_alone;
SELECT count(*) AS shown FROM copied_csv;
RESET ROLE;
SET parallel_leader_participation = on;
SELECT written('par') AS par_with_backend;
SELECT written('(SELECT * FROM ppar)') AS ppar_with_backend;
SET ROLE parquet_copy_writer;
SELECT written('rpar') AS rpar_with_backend;
RESET ROLE;
RESET tessera.enable;
SET parallel_leader_participation = off;
SELECT written('(SELECT * FROM ppar)') AS ppar_tessera;
RESET parallel_leader_participation;
REVOKE pg_read_server_files FROM parquet_copy_writer;
CREATE TABLE blobs (a int, v bytea) WITH (parallel_workers = 2);
INSERT INTO blobs SELECT i, decode(repeat('ff', 100000), 'hex') FROM generate_series(1, 20) i;
ANALYZE blobs;
\set blobs_file :dir '/blobs.parquet'
SET tessera.enable = off;
COPY blobs TO :'blobs_file' (FORMAT parquet);
SELECT parallel, pieces > worker_groups + backend_groups AS joined FROM parquet_test_copy();
RESET tessera.enable;
CREATE FOREIGN TABLE blobs_back (a int, v bytea) SERVER pq OPTIONS (files :'blobs_file');
SELECT count(*) AS blobs, bool_and(v = decode(repeat('ff', 100000), 'hex')) AS whole,
       sum(a) AS sum FROM blobs_back;

-- spec: parquet-copy/An empty result in parallel
-- A table whose rows were all deleted, its pages and its statistics
-- still there: written in parallel, no row and no group.
CREATE TABLE gone (a int, b text) WITH (autovacuum_enabled = off);
INSERT INTO gone SELECT a, b FROM par;
ANALYZE gone;
DELETE FROM gone;
\set gone_file :dir '/gone.parquet'
SET tessera.enable = off;
COPY gone TO :'gone_file' (FORMAT parquet);
SELECT :ROW_COUNT AS gone_rows;
SELECT parallel, worker_groups + backend_groups AS groups FROM parquet_test_copy();
RESET tessera.enable;
CREATE FOREIGN TABLE gone_back (a int, b text) SERVER pq OPTIONS (files :'gone_file');
SELECT count(*) AS gone FROM gone_back;

-- spec: parquet-copy/An error or a cancel in a worker
-- A value a worker refuses, the backend not taking part: 22008, the
-- column named and no row; then the same caught by a block of PL/pgSQL.
-- After both the target as it was, no temporary file and no writer
-- alive. The cancel and the file replaced are parquet_cancel's.
CREATE TABLE late (d date);
INSERT INTO late SELECT date '2000-01-01' + i FROM generate_series(1, 999) i;
INSERT INTO late VALUES ('infinity');
ANALYZE late;
\set late_file :dir '/late.parquet'
COPY (SELECT 1 AS a) TO :'late_file' (FORMAT parquet);
CREATE FOREIGN TABLE late_back (a int) SERVER pq OPTIONS (files :'late_file');
SET tessera.enable = off;
SET parallel_leader_participation = off;
COPY late TO :'late_file' (FORMAT parquet);
\echo :SQLSTATE
DO $$
BEGIN
    EXECUTE format('COPY late TO %L (FORMAT parquet)',
                   current_setting('copy.dir') || '/late.parquet');
EXCEPTION WHEN datetime_field_overflow THEN
    RAISE NOTICE 'caught %', SQLSTATE;
END $$;
RESET parallel_leader_participation;
RESET tessera.enable;
SELECT parallel FROM parquet_test_copy();
SELECT a, temporaries(:'dir') AS temporaries, parquet_test_writers() AS writers FROM late_back;
RESET parallel_setup_cost;
RESET parallel_tuple_cost;
RESET min_parallel_table_scan_size;

-- A database of the encoding LATIN1: a text column is refused; a column
-- of a name that is not ASCII is written under its name in UTF-8.
\set main_db :DBNAME
\set latin_text :dir '/latin_text.parquet'
\set latin_name :dir '/latin_name.parquet'
CREATE DATABASE parquet_copy_latin1 ENCODING 'LATIN1' LC_COLLATE 'C' LC_CTYPE 'C'
    TEMPLATE template0;
\c parquet_copy_latin1
LOAD 'tessera_parquet';
CREATE TABLE latin_text (s text);
COPY latin_text TO :'latin_text' (FORMAT parquet);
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

-- spec: aggregate/Keys of several kinds
-- A top-N by count over a Parquet table (agg-count-floor): the source
-- read twice, the rows below the floor dropped, the core's rows; under
-- the source's clause over a text column, one pass.
\set floor_file :dir '/floor.parquet'
CREATE TABLE floor_rows WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 20 = 0 THEN (g / 20) % 10 ELSE g END AS k, (g % 7)::smallint AS v,
       g::text AS t
FROM generate_series(1, 200000) AS g;
COPY floor_rows TO :'floor_file' (FORMAT parquet);
CREATE FOREIGN TABLE floor_pq (k int, v smallint, t text) SERVER pq OPTIONS (files :'floor_file');
SET work_mem = '4MB';
SELECT regexp_replace(line, '\d+', 'N') AS line
FROM explain_lines('ANALYZE', $$SELECT k, count(*), sum(v) FROM floor_pq
    GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$, 'Count Floor|Rows Below Floor') AS line;
SELECT differ_off_on($$(SELECT k, count(*), sum(v) FROM floor_pq
    GROUP BY k ORDER BY count(*) DESC, k LIMIT 10)$$,
    $$(SELECT k, count(*), sum(v) FROM floor_rows GROUP BY k ORDER BY count(*) DESC, k LIMIT 10)$$);
SELECT regexp_replace(line, '\d+', 'N') AS line
FROM explain_lines('ANALYZE', $$SELECT k, count(*) FROM floor_pq WHERE t <> ''
    GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$, 'Count Floor|Source Exact') AS line;
RESET work_mem;
DROP FOREIGN TABLE floor_pq;
DROP TABLE floor_rows;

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
\echo :SQLSTATE

SET client_min_messages = warning;
DROP SERVER pq CASCADE;
RESET client_min_messages;
DROP VIEW t_view;
DROP MATERIALIZED VIEW t_mat;
DROP SEQUENCE t_seq;
DROP TABLE t, t_in, t_changed, t_nothing, types, edges, secret, policed, secret_a_csv,
    policed_csv, family, family_child, parted, parted_far, parted_csv, r_date, r_tz, r_ts,
    r_bytes, r_zero, refused_types, t_gen, big_rows, t_empty, t_ten, policed_parts,
    parts_csv, par, copied_csv, wide, ppar, rpar, blobs, gone, late;
DROP DOMAIN small_int, short_text;
DROP ROLE parquet_copy_reader, parquet_copy_writer;
DROP FUNCTION copy_state(text, text, text), sqlstate_of(text), files(text),
    temporaries(text), differ(text, text), differ_off_on(text, text),
    explain_lines(text, text, text), copy_twice(), by_version(text, text),
    parquet_test_schema(text), parquet_test_writers(),
    parquet_test_fresh_dir(text), parquet_test_mode(text),
    parquet_test_set_mode(text, int), parquet_test_symlink(text, text),
    parquet_test_fifo(text), parquet_test_raw_text(bytea), parquet_test_copy(),
    copied(text, boolean), written(text);
DROP EXTENSION tessera_parquet;
DROP EXTENSION tessera;
