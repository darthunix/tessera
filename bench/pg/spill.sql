-- The spill family: joins and groupings whose table outgrows hash_mem at
-- the data set's multiplier 10, measured at a work_mem of 4, 16 and 64 MB
-- (hash_mem twice that), Tessera on against the core. A ratio below one is
-- the win. Each case runs for seconds, so it is warmed up twice and timed
-- 11 times unless asked otherwise; the plans record the disk each wrote.
\set ON_ERROR_STOP on
\if :{?repetitions}
\else
\set repetitions 11
\endif
\if :{?warmups}
\else
\set warmups 2
\endif
\if :{?workers}
\else
\set workers 0
\endif
SET jit = off;
SET max_parallel_workers_per_gather = :workers;
-- hash_mem is twice work_mem in every case, whatever the session says.
SET hash_mem_multiplier = 2;
SELECT scale FROM bench_scale \gset

\ir reading.sql
CREATE TEMP TABLE cases
(
    test text,
    work_mem text
);

CREATE FUNCTION pg_temp.measure(test_name text, mode text, statement_name text,
                                warmups integer, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    PERFORM set_config('tessera.enable', mode, false);
    FOR warmup IN 1..warmups LOOP
        PERFORM pg_temp.reading(format('EXECUTE %I', statement_name));
    END LOOP;
    FOR sample IN 1..repetitions LOOP
        INSERT INTO timings
        VALUES (test_name, mode, sample,
                pg_temp.reading(format('EXECUTE %I', statement_name)));
    END LOOP;
END
$function$;

/*
 * A case at a work_mem: set while each mode plans it (at its first
 * execution, which the warm-up does) and runs it.
 */
CREATE FUNCTION pg_temp.measure_pair(test_name text, sql text, memory text,
                                     warmups integer, repetitions integer)
RETURNS void
LANGUAGE plpgsql
AS $function$
BEGIN
    PERFORM set_config('work_mem', memory, false);
    EXECUTE format('PREPARE on_%I AS %s', test_name, sql);
    EXECUTE format('PREPARE off_%I AS %s', test_name, sql);
    -- run.sh measure with CASES: only the cases it matches are timed and
    -- have their plans written.
    IF test_name !~ coalesce(nullif(current_setting('bench.cases', true), ''), '.') THEN
        RETURN;
    END IF;
    INSERT INTO cases VALUES (test_name, memory);
    PERFORM pg_temp.measure(test_name, 'on', 'on_' || test_name, warmups, repetitions);
    PERFORM pg_temp.measure(test_name, 'off', 'off_' || test_name, warmups, repetitions);
END
$function$;

/*
 * The cases, at each work_mem:
 * - dim: the fact table's foreign key into the dimension (1 M rows per
 *   multiplier 10), a column of the inner side;
 * - dim_left and dim_anti: the same as a left join and NOT EXISTS;
 * - mixed_text: the dimension's keys against bench_mixed (5 M rows), whose
 *   text column the inner side carries;
 * - outer_text: bench_mixed joined to itself by its unique key, its text
 *   column carried by the outer side;
 * - group_fk: the fact table grouped by its foreign key, 1 M groups;
 * - group_mixed: bench_mixed grouped by its unique key, 5 M groups.
 */
SELECT pg_temp.measure_pair(format('%s_%s', name, lower(memory)), sql, memory,
                            :warmups, :repetitions)
FROM unnest(ARRAY['4MB', '16MB', '64MB']) WITH ORDINALITY AS m(memory, m_order),
     unnest(ARRAY['dim', 'dim_left', 'dim_anti', 'mixed_text', 'outer_text', 'group_fk', 'group_mixed'],
            ARRAY['SELECT sum(d.d1) FROM bench_fact f JOIN bench_dim d ON f.fk = d.id',
                  'SELECT count(*), count(d.d1) FROM bench_fact f LEFT JOIN bench_dim d ON f.fk = d.id',
                  'SELECT count(*) FROM bench_fact f WHERE NOT EXISTS (SELECT 1 FROM bench_dim d WHERE d.id = f.fk)',
                  'SELECT count(m.e) FROM bench_fact f JOIN bench_mixed m ON f.fk = m.a',
                  'SELECT count(m.e) FROM bench_mixed m JOIN bench_mixed n ON m.a = n.a',
                  'SELECT count(*), sum(s) FROM (SELECT fk, sum(f1) AS s FROM bench_fact GROUP BY fk) AS g',
                  'SELECT count(*), sum(s) FROM (SELECT a, sum(d) AS s FROM bench_mixed GROUP BY a) AS g'])
         WITH ORDINALITY AS c(name, sql, c_order)
ORDER BY m_order, c_order;
/*
 * How a table in memory grows, each at the hash_mem (twice work_mem) it
 * is about:
 * - build_250k, build_300k, build_420k: the fact table's foreign key
 *   against a serial build of 250 000, 300 000 and 420 000 integer keys
 *   at 16 MiB, whose chunks and index fit, fit only without the room for
 *   two more chunks, and pass the limit;
 * - group_fk_1536kb: group_fk at 3 MiB, a limit that is no power of two,
 *   its estimate above the cap of the first index, read back and merged;
 * - distinct_128kb: count(DISTINCT) at 256 kB over 2 M rows of 3000
 *   pairs in 10 groups, its set past its first chunk;
 * - regrow_128kb: 300 000 groups at 256 kB in 1 M rows, each partition
 *   read back with more groups than its estimate, so that its index
 *   grows in the middle of a merge.
 * The tables are made here, whatever the data multiplier.
 */
CREATE TEMP TABLE build_250k AS SELECT g AS k FROM generate_series(1, 250000) AS g;
CREATE TEMP TABLE build_300k AS SELECT g AS k FROM generate_series(1, 300000) AS g;
CREATE TEMP TABLE build_420k AS SELECT g AS k FROM generate_series(1, 420000) AS g;
-- 3000 pairs of 10 groups in 2 M rows, whose statistics give the
-- planner's gate of DISTINCT the 3000 pairs, not the product of the two.
CREATE TEMP TABLE distinct_pairs AS
SELECT i % 3000 AS v, i % 3000 % 10 AS g FROM generate_series(1, 2000000) AS i;
CREATE STATISTICS distinct_pairs_nd (ndistinct) ON g, v FROM distinct_pairs;
CREATE TEMP TABLE regrow_groups AS SELECT g % 300000 AS k, g AS v FROM generate_series(1, 1000000) AS g;
ANALYZE build_250k, build_300k, build_420k, distinct_pairs, regrow_groups;
SELECT pg_temp.measure_pair(name, sql, memory, :warmups, :repetitions)
FROM unnest(ARRAY['build_250k', 'build_300k', 'build_420k', 'group_fk_1536kb', 'distinct_128kb',
                  'regrow_128kb'],
            ARRAY['SELECT count(*) FROM bench_fact f JOIN build_250k b ON f.fk = b.k',
                  'SELECT count(*) FROM bench_fact f JOIN build_300k b ON f.fk = b.k',
                  'SELECT count(*) FROM bench_fact f JOIN build_420k b ON f.fk = b.k',
                  'SELECT count(*), sum(s) FROM (SELECT fk, sum(f1) AS s FROM bench_fact GROUP BY fk) AS g',
                  'SELECT sum(n) FROM (SELECT g, count(DISTINCT v) AS n FROM distinct_pairs GROUP BY g) AS q',
                  'SELECT count(*), sum(s) FROM (SELECT k, sum(v) AS s FROM regrow_groups GROUP BY k) AS g'],
            ARRAY['8MB', '8MB', '8MB', '1536kB', '128kB', '128kB'])
         WITH ORDINALITY AS c(name, sql, memory, c_order)
ORDER BY c_order;
/*
 * Spills whose partitions' lists of blocks run past a page of 256
 * entries, which a reader reads a page at a time, and past a portion of
 * 4096, which the finish of a set writes a portion at a time, at 1 MB
 * (hash_mem 2 MB), over tables made here, whatever the data multiplier:
 * - lists_group_1mb: 4 M rows grouped by 2 M keys, whose lists take
 *   some 4,000 pages past their first, some 250 portions;
 * - lists_join_1mb: the same rows joined to 1 M keys, the lists of its
 *   inner side some 30 pages past their first, each within a portion.
 */
CREATE TEMP TABLE lists_rows AS SELECT g % 2000000 AS k, g AS v FROM generate_series(1, 4000000) AS g;
CREATE TEMP TABLE lists_dim AS SELECT g AS k, g AS v FROM generate_series(1, 1000000) AS g;
ANALYZE lists_rows, lists_dim;
SELECT pg_temp.measure_pair(name, sql, '1MB', :warmups, :repetitions)
FROM unnest(ARRAY['lists_group_1mb', 'lists_join_1mb'],
            ARRAY['SELECT count(*), sum(s) FROM (SELECT k, sum(v) AS s FROM lists_rows GROUP BY k) AS g',
                  'SELECT count(*), sum(b.v) FROM lists_rows a JOIN lists_dim b ON a.k = b.k'])
         WITH ORDINALITY AS c(name, sql, c_order)
ORDER BY c_order;
/*
 * Groupings with DISTINCT whose pairs of group and value pass hash_mem,
 * over tables made here, at each work_mem:
 * - distinct_big: count(DISTINCT) of a bigint by an integer of 1000
 *   groups, 2 M pairs in 4 M rows, past hash_mem by the estimate at 4
 *   and 16 MB and within it at 64 MB;
 * - distinct_generic: the same with sum and avg of a smallint beside it;
 * - distinct_two: the same with a second DISTINCT set of 500 000 pairs,
 *   the two freezing together;
 * - distinct_keys: the first by two keys of 1000 groups together, whose
 *   pairs shrink most when a set is keyed by its group's record;
 * - distinct_half: 300 000 groups of ten values each in 3 M rows, near
 *   half of hash_mem at 16 MB, the least room the planner leaves the
 *   sets, its rows in the order of the key, so that most groups come
 *   after the sets froze;
 * - distinct_thought: 550 groups by two keys equal to each other, which
 *   the planner thinks 250 000, a tenth of the rows, 12 MB, and 500 000
 *   pairs that fit, at 16 and 64 MB alone, since at 4 MB its groups pass
 *   hash_mem by the estimate.
 * The statistics of the first table hold its pairs, not the product of
 * its columns' values.
 */
CREATE TEMP TABLE distinct_big AS
SELECT p % 1000 AS g, p::bigint * 1000003 AS v, (p % 500000)::bigint AS w,
       (i % 1000)::int2 AS s, p % 1000 / 40 AS k1, p % 40 AS k2
FROM generate_series(0, 3999999) AS i, LATERAL (SELECT i % 2000000 AS p) AS q;
CREATE STATISTICS distinct_big_nd (ndistinct) ON g, v, w, k1, k2 FROM distinct_big;
CREATE TEMP TABLE distinct_half AS
SELECT i / 10 AS k, i::bigint AS v FROM generate_series(0, 2999999) AS i;
CREATE TEMP TABLE distinct_thought AS
SELECT p % 550 AS a, p % 550 AS b, p::bigint AS v
FROM generate_series(0, 2499999) AS i, LATERAL (SELECT i % 500000 AS p) AS q;
ANALYZE distinct_big, distinct_half, distinct_thought;
SELECT pg_temp.measure_pair(format('%s_%s', name, lower(memory)), sql, memory,
                            :warmups, :repetitions)
FROM unnest(ARRAY['4MB', '16MB', '64MB']) WITH ORDINALITY AS m(memory, m_order),
     unnest(ARRAY['distinct_big', 'distinct_generic', 'distinct_two', 'distinct_keys',
                  'distinct_half', 'distinct_thought'],
            ARRAY['SELECT sum(n) FROM (SELECT g, count(DISTINCT v) AS n FROM distinct_big GROUP BY g) AS q',
                  'SELECT sum(n), sum(t), sum(a) FROM (SELECT g, count(DISTINCT v) AS n, sum(s) AS t, avg(s) AS a FROM distinct_big GROUP BY g) AS q',
                  'SELECT sum(n), sum(m) FROM (SELECT g, count(DISTINCT v) AS n, count(DISTINCT w) AS m FROM distinct_big GROUP BY g) AS q',
                  'SELECT sum(n) FROM (SELECT k1, k2, count(DISTINCT v) AS n FROM distinct_big GROUP BY k1, k2) AS q',
                  'SELECT sum(n) FROM (SELECT k, count(DISTINCT v) AS n FROM distinct_half GROUP BY k) AS q',
                  'SELECT sum(n) FROM (SELECT a, b, count(DISTINCT v) AS n FROM distinct_thought GROUP BY a, b) AS q'])
         WITH ORDINALITY AS c(name, sql, c_order)
WHERE name <> 'distinct_thought' OR memory <> '4MB'
ORDER BY m_order, c_order;
RESET work_mem;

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

-- The cached plans of both modes at their work_mem, with the disk each wrote.
\o plans.txt
SELECT format('SET work_mem = %L', work_mem),
       'SET tessera.enable = on',
       format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE on_%s', test),
       'SET tessera.enable = off',
       format('EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) EXECUTE off_%s', test)
FROM cases \gexec
\o
RESET work_mem;
DEALLOCATE ALL;
