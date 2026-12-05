-- The copy family: COPY ... TO a file, in mode on to a Parquet file by
-- tessera_parquet, in mode off by the core's COPY in the format
-- core_format, csv by default or binary, of the same rows. Tessera is on
-- in both modes, so that a pair differs only in the format. Each table is
-- copied by its name and as COPY (SELECT * FROM t): the core reads a
-- table without its executor and the module through a query, so the pair
-- of a table's two cases tells the executor's cost from the writer's. A
-- statement runs through bench_exec, so that a count of pg_pmu, which
-- takes no utility statement under EXPLAIN, counts the call that runs it.
-- With -v writer=duckdb, pg_duckdb writes mode on's files instead, on a
-- server that preloads it (run.sh's EXTRA_PRELOAD), so that its counts
-- stand beside the module's. A ratio below one is the win.
\set ON_ERROR_STOP on
\if :{?repetitions}
\else
\set repetitions 5
\endif
\if :{?warmups}
\else
\set warmups 1
\endif
\if :{?core_format}
\else
\set core_format csv
\endif
\if :{?writer}
\else
\set writer tessera
\endif
SET jit = off;
SET max_parallel_workers_per_gather = 0;
SET tessera.enable = on;
SELECT set_config('bench.core_format', :'core_format', false);
SELECT set_config('bench.writer', :'writer', false);
DO $$
BEGIN
    IF current_setting('bench.core_format') NOT IN ('csv', 'binary') THEN
        RAISE EXCEPTION 'core_format is csv or binary, not %',
            current_setting('bench.core_format');
    END IF;
    IF current_setting('bench.writer') NOT IN ('tessera', 'duckdb') THEN
        RAISE EXCEPTION 'writer is tessera or duckdb, not %',
            current_setting('bench.writer');
    END IF;
END
$$;
SELECT :'writer' = 'duckdb' AS by_duckdb \gset
\if :by_duckdb
-- pg_duckdb's hook takes a COPY to a Parquet file. It runs serially, as
-- the core does: one thread of DuckDB, set before its first query in the
-- session, no workers under its scan of a table, and its execution
-- inside bench_exec allowed.
SET duckdb.threads = 1;
SET duckdb.threads_for_postgres_scan = 1;
SET duckdb.max_workers_per_postgres_scan = 0;
SET duckdb.unsafe_allow_execution_inside_functions = on;
CREATE EXTENSION IF NOT EXISTS pg_duckdb;
\else
-- run.sh preloads the other modules; this one's hook takes the session's
-- COPY once it is loaded.
LOAD 'tessera_parquet';
\endif

-- The family's own table of URLs, made once, as the regexp family's
-- bench_regexp: 200 000 rows of a URL of 60 to 100 bytes, 73 on average.
CREATE TABLE IF NOT EXISTS bench_copy_urls AS
SELECT left(CASE WHEN g % 3 = 0 THEN 'http://' ELSE 'https://' END ||
            CASE WHEN g % 4 = 0 THEN '' ELSE 'www.' END ||
            'site' || g % 5003 || '.ru' ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 13)) % 20] ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 14)) % 20] ||
            '-' || w[1 + abs(hashint8(g::bigint * 16 + 15)) % 20] ||
            '/' || md5(g::text) || '.html', 60 + g % 41) AS u
FROM generate_series(1, 200000) AS g,
     LATERAL (SELECT ARRAY['news', 'search', 'catalog', 'photo', 'video', 'forum',
                           'blog', 'shop', 'cart', 'item', 'user', 'profile',
                           'mail', 'maps', 'music', 'games', 'sport', 'auto',
                           'travel', 'weather'] AS w) AS words;
VACUUM (ANALYZE) bench_copy_urls;
-- The family's table of codes, made once: a million rows whose columns
-- repeat, 10, 1 000 and 100 000 integers in turn and 1 000 strings, so
-- that the dictionaries that pay are seen kept. The column of 100 000
-- values in turn repeats only past the first rows the writer takes.
CREATE TABLE IF NOT EXISTS bench_copy_codes AS
SELECT g % 10 AS c10, g % 1000 AS c1000, g % 100000 AS c100k,
       'code-' || g % 1000 AS s1000
FROM generate_series(1, 1000000) AS g;
VACUUM (ANALYZE) bench_copy_codes;

\ir reading.sql

-- The statement of a COPY, as the counts take it: in the function, whose
-- call EXPLAIN takes; it gives the rows copied.
CREATE FUNCTION pg_temp.bench_exec(q text) RETURNS bigint
LANGUAGE plpgsql AS $f$
DECLARE
    n bigint;
BEGIN
    EXECUTE q;
    GET DIAGNOSTICS n = ROW_COUNT;
    RETURN n;
END
$f$;

-- The cases timed, and the file and the source of each case in each mode.
CREATE TEMP TABLE cases (test text, mode text, file text, source text);

-- The file of a case in a mode, in the data directory, where the server
-- may write: each run writes over the last.
CREATE FUNCTION pg_temp.file_of(test_name text, mode text)
RETURNS text
LANGUAGE sql
AS $function$
SELECT current_setting('data_directory') || '/bench_copy_' || test_name || '.' ||
       CASE mode WHEN 'on' THEN 'parquet' ELSE current_setting('bench.core_format') END
$function$;

CREATE FUNCTION pg_temp.measure(test_name text, mode text, statement text,
                                warmups integer, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
DECLARE
    command text := format('SELECT pg_temp.bench_exec(%L)', statement);
BEGIN
    FOR warmup IN 1..warmups LOOP
        PERFORM pg_temp.reading(command);
    END LOOP;
    FOR sample IN 1..repetitions LOOP
        INSERT INTO timings VALUES (test_name, mode, sample, pg_temp.reading(command));
    END LOOP;
END
$function$;

-- A case: the rows of source, a table's name or a query in parentheses,
-- copied to Parquet with options, such as ', COMPRESSION uncompressed',
-- in mode on, and by the core's COPY in core_format in mode off.
CREATE FUNCTION pg_temp.measure_pair(test_name text, source text, options text,
                                     warmups integer, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
DECLARE
    core_format text := current_setting('bench.core_format');
BEGIN
    -- run.sh measure with CASES: only the cases it matches are timed.
    IF test_name !~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') THEN
        RETURN;
    END IF;
    INSERT INTO cases VALUES (test_name, 'on', pg_temp.file_of(test_name, 'on'), source),
                             (test_name, 'off', pg_temp.file_of(test_name, 'off'), source);
    PERFORM pg_temp.measure(test_name, 'on',
        format('COPY %s TO %L (FORMAT parquet%s)', source,
               pg_temp.file_of(test_name, 'on'), options),
        warmups, repetitions);
    PERFORM pg_temp.measure(test_name, 'off',
        format('COPY %s TO %L (FORMAT %s)', source,
               pg_temp.file_of(test_name, 'off'), core_format),
        warmups, repetitions);
END
$function$;

-- Eight integer columns of 2 M rows, with Snappy and uncompressed.
SELECT pg_temp.measure_pair('narrow_table', 'bench_narrow', '', :warmups, :repetitions);
SELECT pg_temp.measure_pair('narrow_query', '(SELECT * FROM bench_narrow)', '',
    :warmups, :repetitions);
SELECT pg_temp.measure_pair('narrow_plain_table', 'bench_narrow',
    ', COMPRESSION uncompressed', :warmups, :repetitions);
SELECT pg_temp.measure_pair('narrow_plain_query', '(SELECT * FROM bench_narrow)',
    ', COMPRESSION uncompressed', :warmups, :repetitions);
-- Half of the rows of bench_narrow by a filter, which Tessera's nodes
-- run; plans.txt shows the query's plan.
SELECT pg_temp.measure_pair('narrow_half',
    '(SELECT * FROM bench_narrow WHERE c1 % 2 = 0)', '', :warmups, :repetitions);
-- 60 integer columns of 250 000 rows.
SELECT pg_temp.measure_pair('wide_table', 'bench_wide', '', :warmups, :repetitions);
SELECT pg_temp.measure_pair('wide_query', '(SELECT * FROM bench_wide)', '',
    :warmups, :repetitions);
-- Strings and integers with NULLs, 500 000 rows.
SELECT pg_temp.measure_pair('mixed_table', 'bench_mixed', '', :warmups, :repetitions);
SELECT pg_temp.measure_pair('mixed_query', '(SELECT * FROM bench_mixed)', '',
    :warmups, :repetitions);
-- URLs of 60 to 100 bytes, 200 000 rows, with Snappy and uncompressed.
SELECT pg_temp.measure_pair('urls_table', 'bench_copy_urls', '', :warmups, :repetitions);
SELECT pg_temp.measure_pair('urls_query', '(SELECT * FROM bench_copy_urls)', '',
    :warmups, :repetitions);
SELECT pg_temp.measure_pair('urls_plain_table', 'bench_copy_urls',
    ', COMPRESSION uncompressed', :warmups, :repetitions);
SELECT pg_temp.measure_pair('urls_plain_query', '(SELECT * FROM bench_copy_urls)',
    ', COMPRESSION uncompressed', :warmups, :repetitions);
-- Columns that repeat, a million rows.
SELECT pg_temp.measure_pair('codes_table', 'bench_copy_codes', '', :warmups, :repetitions);

\copy timings TO 'timings.csv' CSV HEADER

\o summary.txt
SELECT test, mode, count(*) AS runs,
       round(min(reading), 3) AS min,
       round(percentile_disc(0.5) WITHIN GROUP (ORDER BY reading), 3) AS median,
       round(percentile_disc(0.1) WITHIN GROUP (ORDER BY reading), 3) AS p10,
       round(percentile_disc(0.9) WITHIN GROUP (ORDER BY reading), 3) AS p90
FROM timings
GROUP BY test, mode
ORDER BY test, mode DESC;
\o

-- The size of each case's file in each mode, the last written.
\o sizes.txt
SELECT test, mode, (pg_stat_file(file)).size AS bytes
FROM cases
ORDER BY test, mode DESC;
\o

-- The plans of the queries the cases copy, Tessera on as in both modes.
\o plans.txt
SELECT DISTINCT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, '
                       'BUFFERS OFF) %s', substr(source, 2, length(source) - 2))
FROM cases
WHERE source LIKE '(%' \gexec
\o
