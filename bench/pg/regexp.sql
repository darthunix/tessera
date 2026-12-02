-- The regexp family: regexp_replace(text, text, text) with a pattern and
-- a replacement that are not columns, over URLs as ClickBench's Referer
-- and short strings; one case of 40 patterns that take turns, given by
-- the outer side of a nested loop; and a guard whose pattern the crate
-- pg-regex refuses, which the core's function computes in every mode. A
-- ratio below one is the win.
\set ON_ERROR_STOP on
\if :{?repetitions}
\else
\set repetitions 31
\endif
\if :{?workers}
\else
\set workers 0
\endif
SET jit = off;
-- Parallel workers per Gather, for both modes; none unless asked for.
SET max_parallel_workers_per_gather = :workers;

-- The family's own table, made once: 200 000 rows, few enough that a
-- run where the core's function computes every row fits in five
-- minutes, of a URL u of 60 to 100 bytes, 73 on average, http or https,
-- with www. or without, a host of 5 003, a path of three words and a
-- hash; and a string x of 8 to 16 characters, digits among letters.
CREATE TABLE IF NOT EXISTS bench_regexp AS
SELECT left(CASE WHEN g % 3 = 0 THEN 'http://' ELSE 'https://' END ||
            CASE WHEN g % 4 = 0 THEN '' ELSE 'www.' END ||
            'site' || g % 5003 || '.ru' ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 13)) % 20] ||
            '/' || w[1 + abs(hashint8(g::bigint * 16 + 14)) % 20] ||
            '-' || w[1 + abs(hashint8(g::bigint * 16 + 15)) % 20] ||
            '/' || md5(g::text) || '.html', 60 + g % 41) AS u,
       left(md5((g * 31)::text), 8 + g % 9) AS x
FROM generate_series(1, 200000) AS g,
     LATERAL (SELECT ARRAY['news', 'search', 'catalog', 'photo', 'video', 'forum',
                           'blog', 'shop', 'cart', 'item', 'user', 'profile',
                           'mail', 'maps', 'music', 'games', 'sport', 'auto',
                           'travel', 'weather'] AS w) AS words;
VACUUM (ANALYZE) bench_regexp;

-- The inner side of the case of patterns that take turns: 128 rows; and
-- its outer side, 40 patterns, each twenty times, in turns.
CREATE TABLE IF NOT EXISTS bench_regexp_turn_rows AS
SELECT u FROM bench_regexp ORDER BY u LIMIT 128;
CREATE TABLE IF NOT EXISTS bench_regexp_turns AS
SELECT turn * 40 + n AS place,
       '^https?://(?:www\.)?site' || n || '([0-9]*)\.ru/' AS pattern
FROM generate_series(0, 19) AS turn, generate_series(1, 40) AS n;
VACUUM (ANALYZE) bench_regexp_turn_rows, bench_regexp_turns;

\ir reading.sql

/*
 * A prepared statement without parameters is planned at its first
 * execution and cached, so the mode set here decides its plan for good:
 * every statement is prepared twice, once per mode.
 */
CREATE FUNCTION pg_temp.measure(test_name text, mode text,
                                statement_name text, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    PERFORM set_config('tessera.enable', mode, false);
    FOR warmup IN 1..5 LOOP
        PERFORM pg_temp.reading(format('EXECUTE %I', statement_name));
    END LOOP;
    FOR sample IN 1..repetitions LOOP
        INSERT INTO timings
        VALUES (test_name, mode, sample,
                pg_temp.reading(format('EXECUTE %I', statement_name)));
    END LOOP;
END
$function$;

CREATE FUNCTION pg_temp.measure_pair(test_name text, sql text,
                                     repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    EXECUTE format('PREPARE on_%I AS %s', test_name, sql);
    EXECUTE format('PREPARE off_%I AS %s', test_name, sql);
    -- run.sh measure with CASES: only the cases it matches are timed.
    IF test_name !~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') THEN
        RETURN;
    END IF;
    PERFORM pg_temp.measure(test_name, 'on', 'on_' || test_name, repetitions);
    PERFORM pg_temp.measure(test_name, 'off', 'off_' || test_name, repetitions);
END
$function$;

-- ClickBench's query 29's key: the host of each URL by \1, grouped.
SELECT pg_temp.measure_pair('regexp_q29',
    $q$SELECT count(*) FROM (SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k,
                                    count(*)
                             FROM bench_regexp GROUP BY 1) AS g$q$, :repetitions);
-- The host and the scheme by \1, without a tail, in an output.
SELECT pg_temp.measure_pair('regexp_host',
    $q$SELECT max(regexp_replace(u, '^https?://([^/]+)', '\1')) FROM bench_regexp$q$, :repetitions);
-- Digits without a literal over the short strings.
SELECT pg_temp.measure_pair('regexp_digits',
    $q$SELECT max(regexp_replace(x, '[0-9]+', '#')) FROM bench_regexp$q$, :repetitions);
-- 40 patterns that take turns, each over the inner side's 128 rows a
-- turn, given by the outer side as a parameter of the inner.
SELECT pg_temp.measure_pair('regexp_turns',
    $q$SELECT sum((SELECT count(*) FROM bench_regexp_turn_rows AS r
                   WHERE regexp_replace(r.u, t.pattern, '\1') <> r.u))
       FROM (SELECT pattern FROM bench_regexp_turns ORDER BY place) AS t$q$, :repetitions);
-- A guard: a class escape, which the crate refuses, over the short
-- strings, so the core's function computes it in every mode.
SELECT pg_temp.measure_pair('guard_refused',
    $q$SELECT max(regexp_replace(x, '\d+', '#')) FROM bench_regexp$q$, :repetitions);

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

-- The cached plans of both modes.
\o plans.txt
SET tessera.enable = on;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE on_%s', name)
FROM unnest(ARRAY['regexp_q29', 'regexp_host', 'regexp_digits', 'regexp_turns', 'guard_refused']) AS name
WHERE name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') \gexec
SET tessera.enable = off;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE off_%s', name)
FROM unnest(ARRAY['regexp_q29', 'regexp_host', 'regexp_digits', 'regexp_turns', 'guard_refused']) AS name
WHERE name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') \gexec
\o
DEALLOCATE ALL;
