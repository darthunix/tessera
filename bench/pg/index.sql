-- The index family: reads through indexes of bench_idx (2 M rows per
-- multiplier): a bitmap of the scattered k, whose pages hold few of the
-- rows each at 1 % and more at 5 and 15 %, BitmapAnd and BitmapOr of k and
-- w, and rows of a bitmap returned to a limit; index scans of the ordered
-- id; index-only scans of k and w; BRIN of the day d. The core reads the
-- pages of the bitmap, or the index, in both modes; with Tessera the rows
-- come in batches, a filter above rechecking every clause. A ratio below
-- one is the win.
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
SET work_mem = '256MB';
SELECT scale FROM bench_scale \gset
SELECT 2000000 * scale AS rows FROM bench_scale \gset
SELECT to_regclass('bench_idx_aoc') IS NOT NULL AND to_regclass('bench_idx_aor') IS NOT NULL AS ao_tables \gset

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
    IF pg_temp.answer(sql, 'on') IS DISTINCT FROM pg_temp.answer(sql, 'off') THEN
        RAISE EXCEPTION 'the case % answers differently with Tessera on and off', test_name;
    END IF;
    PERFORM pg_temp.measure(test_name, 'on', 'on_' || test_name, repetitions);
    PERFORM pg_temp.measure(test_name, 'off', 'off_' || test_name, repetitions);
END
$function$;

-- Bitmaps of k at 1, 5 and 15 % of the rows, of k and w both, of either.
SELECT pg_temp.measure_pair('bm_sparse',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE k < %s', :rows / 100), :repetitions);
SELECT pg_temp.measure_pair('bm_mid',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE k < %s', :rows / 20), :repetitions);
SELECT pg_temp.measure_pair('bm_dense',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE k < %s', :rows * 15 / 100), :repetitions);
SELECT pg_temp.measure_pair('bm_both',
    format('SELECT count(*), sum(id) FROM bench_idx WHERE k < %s AND w = 5', :rows / 5), :repetitions);
SELECT pg_temp.measure_pair('bm_either',
    format('SELECT count(*), sum(id) FROM bench_idx WHERE k < %s OR w = 5', :rows / 100), :repetitions);
-- A bitmap of 30 %, where the full scan is the faster.
SELECT pg_temp.measure_pair('bm_third',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE k < %s', :rows * 3 / 10), :repetitions);
-- The rows of a bitmap of 5 %, skipped by a limit's offset.
SELECT pg_temp.measure_pair('bm_rows',
    format('SELECT id, t FROM bench_idx WHERE k < %s OFFSET %s', :rows / 20, :rows), :repetitions);
-- Index scans of the ordered id, which the core reads a row at a time in
-- both modes: 10 and 3 % of the rows aggregated, 5 % returned to a limit's
-- offset, a range in the index's order, 30 % and half of them, where the
-- full scan is the faster, a range with a clause on another column.
SELECT pg_temp.measure_pair('ix_range',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE id < %s', :rows / 10), :repetitions);
SELECT pg_temp.measure_pair('ix_short',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE id < %s', :rows * 3 / 100), :repetitions);
SELECT pg_temp.measure_pair('ix_rows',
    format('SELECT id, t FROM bench_idx WHERE id < %s OFFSET %s', :rows / 20, :rows), :repetitions);
SELECT pg_temp.measure_pair('ix_order',
    format('SELECT id, t FROM bench_idx WHERE id BETWEEN %s AND %s ORDER BY id OFFSET %s',
           :rows / 4, :rows / 4 + :rows * 3 / 100, :rows), :repetitions);
SELECT pg_temp.measure_pair('ix_third',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE id < %s', :rows * 3 / 10), :repetitions);
SELECT pg_temp.measure_pair('ix_half',
    format('SELECT count(*), sum(w) FROM bench_idx WHERE id < %s', :rows / 2), :repetitions);
SELECT pg_temp.measure_pair('ix_filter',
    format('SELECT count(*), sum(k) FROM bench_idx WHERE id < %s AND w < 50', :rows / 20), :repetitions);
-- Index-only scans, the table all visible after VACUUM: k at 10, 1, 20
-- and 50 % of the rows counted (20 % the share where a parallel index-only
-- scan of the node beats its serial one), summed, returned to a limit's
-- offset and in the index's order to a limit, w grouped.
SELECT pg_temp.measure_pair('ios_count',
    format('SELECT count(*) FROM bench_idx WHERE k < %s', :rows / 10), :repetitions);
SELECT pg_temp.measure_pair('ios_fifth',
    format('SELECT count(*) FROM bench_idx WHERE k < %s', :rows / 5), :repetitions);
SELECT pg_temp.measure_pair('ios_sparse',
    format('SELECT count(*) FROM bench_idx WHERE k < %s', :rows / 100), :repetitions);
SELECT pg_temp.measure_pair('ios_half',
    format('SELECT count(*) FROM bench_idx WHERE k < %s', :rows / 2), :repetitions);
SELECT pg_temp.measure_pair('ios_sum',
    format('SELECT sum(k) FROM bench_idx WHERE k < %s', :rows / 10), :repetitions);
SELECT pg_temp.measure_pair('ios_rows',
    format('SELECT k FROM bench_idx WHERE k < %s OFFSET %s', :rows / 20, :rows), :repetitions);
SELECT pg_temp.measure_pair('ios_order',
    format('SELECT sum(k) FROM (SELECT k FROM bench_idx WHERE k < %s ORDER BY k LIMIT %s) AS s',
           :rows / 10, :rows / 20), :repetitions);
SELECT pg_temp.measure_pair('ios_group',
    'SELECT w, count(*) FROM bench_idx WHERE w < 10 GROUP BY w', :repetitions);
-- BRIN of the day, in the order of the rows: its bitmap names whole pages,
-- every row of which the filter rechecks; a week, a month and five months
-- of days aggregated, and 20 days returned to a limit's offset.
SELECT pg_temp.measure_pair('brin_week',
    $q$SELECT count(*), sum(w) FROM bench_idx WHERE d >= '2000-05-01' AND d < '2000-05-08'$q$, :repetitions);
SELECT pg_temp.measure_pair('brin_month',
    $q$SELECT count(*), sum(w) FROM bench_idx WHERE d BETWEEN '2000-02-01' AND '2000-03-01'$q$, :repetitions);
SELECT pg_temp.measure_pair('brin_months',
    $q$SELECT count(*), sum(w) FROM bench_idx WHERE d BETWEEN '2000-02-01' AND '2000-06-30'$q$, :repetitions);
SELECT pg_temp.measure_pair('brin_rows',
    format($q$SELECT id, t FROM bench_idx WHERE d BETWEEN '2000-05-01' AND '2000-05-20' OFFSET %s$q$, :rows),
    :repetitions);

-- Where setup made them, on Greengage, groupings of bench_idx
-- append-optimized by column (aoc) and by row (aor), whose k keeps 1, 5
-- and 25 rows in a thousand, under PostgreSQL's planner, whose settings
-- GPORCA does not read: as the planner chooses; read by the core's
-- bitmap scan (bm), under a TessPack with Tessera on; and with scans by
-- an index off (scan), read whole, by Tessera's reader of the table and
-- a filter in batches with Tessera on. Where the whole table in batches
-- beats the bitmap at a share the planner reads by a bitmap, a reader
-- of the table fed by a bitmap has room to win.
\if :ao_tables
SET optimizer = off;
SELECT pg_temp.measure_pair(format('ao%s_%s', storage, share),
    format('SELECT w, count(*), sum(id) FROM bench_idx_ao%s WHERE k < %s GROUP BY w',
           storage, :rows::bigint * share / 1000), :repetitions)
FROM unnest(ARRAY['c', 'r']) AS storage, unnest(ARRAY[1, 5, 25]) AS share;
SET enable_seqscan = off;
SELECT pg_temp.measure_pair(format('ao%s_bm_%s', storage, share),
    format('SELECT w, count(*), sum(id) FROM bench_idx_ao%s WHERE k < %s GROUP BY w',
           storage, :rows::bigint * share / 1000), :repetitions)
FROM unnest(ARRAY['c', 'r']) AS storage, unnest(ARRAY[1, 5, 25]) AS share;
RESET enable_seqscan;
SET enable_bitmapscan = off;
SET enable_indexscan = off;
SET enable_indexonlyscan = off;
SELECT pg_temp.measure_pair(format('ao%s_scan_%s', storage, share),
    format('SELECT w, count(*), sum(id) FROM bench_idx_ao%s WHERE k < %s GROUP BY w',
           storage, :rows::bigint * share / 1000), :repetitions)
FROM unnest(ARRAY['c', 'r']) AS storage, unnest(ARRAY[1, 5, 25]) AS share;
RESET enable_bitmapscan;
RESET enable_indexscan;
RESET enable_indexonlyscan;
RESET optimizer;
\endif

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

-- The cached plans of both modes, in the order of the list: the cases
-- the server has, a plan each.
\o plans.txt
SET tessera.enable = on;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE on_%s', name)
FROM unnest(ARRAY['bm_sparse', 'bm_mid', 'bm_dense', 'bm_third', 'bm_both', 'bm_either', 'bm_rows',
                   'ix_range', 'ix_short', 'ix_rows', 'ix_order', 'ix_third', 'ix_half', 'ix_filter',
                   'ios_count', 'ios_sparse', 'ios_fifth', 'ios_half', 'ios_sum', 'ios_rows', 'ios_order', 'ios_group',
                   'brin_week', 'brin_month', 'brin_months', 'brin_rows',
                   'aoc_1', 'aoc_5', 'aoc_25', 'aor_1', 'aor_5', 'aor_25',
                   'aoc_bm_1', 'aoc_bm_5', 'aoc_bm_25', 'aor_bm_1', 'aor_bm_5', 'aor_bm_25',
                   'aoc_scan_1', 'aoc_scan_5', 'aoc_scan_25', 'aor_scan_1', 'aor_scan_5', 'aor_scan_25']) WITH ORDINALITY AS c(name, n)
WHERE c.name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.')
  AND EXISTS (SELECT FROM pg_prepared_statements AS p WHERE p.name = 'on_' || c.name)
ORDER BY c.n \gexec
SET tessera.enable = off;
SELECT format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE off_%s', name)
FROM unnest(ARRAY['bm_sparse', 'bm_mid', 'bm_dense', 'bm_third', 'bm_both', 'bm_either', 'bm_rows',
                   'ix_range', 'ix_short', 'ix_rows', 'ix_order', 'ix_third', 'ix_half', 'ix_filter',
                   'ios_count', 'ios_sparse', 'ios_fifth', 'ios_half', 'ios_sum', 'ios_rows', 'ios_order', 'ios_group',
                   'brin_week', 'brin_month', 'brin_months', 'brin_rows',
                   'aoc_1', 'aoc_5', 'aoc_25', 'aor_1', 'aor_5', 'aor_25',
                   'aoc_bm_1', 'aoc_bm_5', 'aoc_bm_25', 'aor_bm_1', 'aor_bm_5', 'aor_bm_25',
                   'aoc_scan_1', 'aoc_scan_5', 'aoc_scan_25', 'aor_scan_1', 'aor_scan_5', 'aor_scan_25']) WITH ORDINALITY AS c(name, n)
WHERE c.name ~ coalesce(nullif(current_setting('bench.cases', true), ''), '.')
  AND EXISTS (SELECT FROM pg_prepared_statements AS p WHERE p.name = 'off_' || c.name)
ORDER BY c.n \gexec
\o
RESET work_mem;
DEALLOCATE ALL;
