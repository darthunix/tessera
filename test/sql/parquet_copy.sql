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
SELECT parquet_test_fresh_dir(:'dir');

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

-- A statement the module takes is not written yet.
SELECT copy_state('t', :'dir' || '/t.parquet', 'FORMAT parquet') AS not_yet;
SELECT files(:'dir');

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

DROP TABLE t, t_in;
DROP ROLE parquet_copy_reader;
DROP FUNCTION copy_state(text, text, text), sqlstate_of(text), files(text),
    parquet_test_fresh_dir(text), parquet_test_mode(text),
    parquet_test_set_mode(text, int), parquet_test_symlink(text, text),
    parquet_test_fifo(text);
DROP EXTENSION tessera_parquet;
DROP EXTENSION tessera;
