CREATE EXTENSION tessera;
-- EXPLAIN in the same words on every core: see the file.
\getenv abs_srcdir PG_ABS_SRCDIR
\set core_neutral :abs_srcdir '/sql/include/core_neutral.sql'
\set ECHO none
\i :core_neutral
\set ECHO all
LOAD 'tessera_nodes';

-- The same result with Tessera on and off, as text.
CREATE FUNCTION agg_same(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    with_tessera text[];
    without_tessera text[];
    wrapped text := format('SELECT array_agg(q::text ORDER BY q::text) FROM (%s) AS q', query);
BEGIN
    PERFORM set_config('tessera.enable', 'on', true);
    EXECUTE wrapped INTO with_tessera;
    PERFORM set_config('tessera.enable', 'off', true);
    EXECUTE wrapped INTO without_tessera;
    IF with_tessera IS DISTINCT FROM without_tessera THEN
        RETURN format('MISMATCH on %s off %s', with_tessera, without_tessera);
    END IF;
    RETURN with_tessera::text;
END $$;

-- Several batches; a is NULL in every seventh row.
CREATE TABLE agg_t (a int, b int, c text);
INSERT INTO agg_t
SELECT CASE WHEN i % 7 = 0 THEN NULL ELSE i END, i % 10, 'r' || i
FROM generate_series(1, 300) AS i;

-- Without the kernels module no aggregate is registered: the core aggregates.
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t;
-- Nor does anything fold, whose states are the kernels' aggregates.
SELECT agg_same($$SELECT sum(a), sum(a + 1), sum(1) FROM agg_t$$);
LOAD 'tessera_kernels';

-- The node above the native scan, above the filter with a batch clause and
-- with a row-wise one.
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t;
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t WHERE a > 100;
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t WHERE upper(c) <> 'R5';
SELECT agg_same($$SELECT count(*) FROM agg_t$$);
SELECT agg_same($$SELECT count(*) FROM agg_t WHERE a > 100$$);
SELECT agg_same($$SELECT count(*) FROM agg_t WHERE upper(c) <> 'R5'$$);
-- The same aggregate twice is one column of the scan tuple; expressions
-- above the aggregates are the plan's projection over that tuple.
SELECT agg_same($$SELECT count(*), count(*) FROM agg_t WHERE a > 290$$);
EXPLAIN (COSTS OFF, VERBOSE) SELECT count(*) + 1 AS above, count(*)::int AS narrow FROM agg_t;
SELECT agg_same($$SELECT count(*) + 1 AS above, count(*)::int AS narrow, count(*) > 100 AS many FROM agg_t$$);
-- Equal arguments of two aggregates are one computed column, computed once;
-- a volatile one is computed for each, as the core computes it: two calls of
-- nextval a row.
SELECT agg_same($$SELECT count(a), sum(a), max(a + 1), min(a + 1) FROM agg_t$$);
CREATE SEQUENCE agg_seq;
EXPLAIN (COSTS OFF) SELECT sum(nextval('agg_seq')), max(nextval('agg_seq')) FROM agg_t;
SELECT sum(nextval('agg_seq')) > 0 AS summed, max(nextval('agg_seq')) > 0 AS greatest FROM agg_t;
SELECT currval('agg_seq') AS calls;
DROP SEQUENCE agg_seq;
-- HAVING is the plan's qual over the aggregates: a true and a false one.
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t WHERE a > 100 HAVING count(*) > 100;
SELECT agg_same($$SELECT count(*) FROM agg_t WHERE a > 100 HAVING count(*) > 100$$);
SELECT agg_same($$SELECT count(*) FROM agg_t WHERE a > 100 HAVING count(*) > 1000$$);
SELECT count(*) FROM agg_t WHERE a > 100 HAVING count(*) > 1000;
-- Nothing survives the filter.
SELECT agg_same($$SELECT count(*) FROM agg_t WHERE a > 1000000$$);

-- Aggregates of a column: count skips its NULLs, sum, min and max are
-- NULL without a value; the argument may be a chain over the column.
EXPLAIN (COSTS OFF, VERBOSE)
SELECT count(a), sum(a), min(a), max(a), count(*) FROM agg_t WHERE b > 5;
SELECT agg_same($$SELECT count(a), sum(a), min(a), max(a), count(*) FROM agg_t WHERE b > 5$$);
SELECT agg_same($$SELECT count(a), sum(a), min(a), max(a), count(*) FROM agg_t$$);
SELECT agg_same($$SELECT count(a), sum(a), min(a), max(a), count(*) FROM agg_t WHERE a > 1000000$$);
SELECT agg_same($$SELECT sum(a), min(a) FROM agg_t WHERE a IS NULL$$);
-- Survivors too few to fill a gathered column are evaluated at the end.
SELECT agg_same($$SELECT count(a), sum(a), min(a), max(a), count(*) FROM agg_t WHERE a % 50 = 0$$);
SELECT agg_same($$SELECT sum(a + 1), min(-a), max(a % 7), count(a * 2), sum(100 - a) FROM agg_t WHERE a > 200$$);
SELECT agg_same($$SELECT sum(a) / count(*) AS mean, sum(a)::numeric / 2 AS half FROM agg_t WHERE a > 200$$);
SELECT agg_same($$SELECT sum(x.a), max(y.b) FROM agg_t AS x JOIN agg_t AS y ON x.b = y.b WHERE x.a > 295$$);
-- A parameter in the argument, and a rescan with a changed one.
PREPARE shifted(int) AS SELECT sum(a + $1), count(a) FROM agg_t WHERE a > 290;
SET plan_cache_mode = force_generic_plan;
EXPLAIN (COSTS OFF, VERBOSE) EXECUTE shifted(1);
EXECUTE shifted(1);
EXECUTE shifted(1000);
RESET plan_cache_mode;
DEALLOCATE shifted;
SELECT o.b, (SELECT max(i.a + o.b) FROM agg_t AS i WHERE i.a < 50) AS shifted
FROM agg_t AS o WHERE o.a < 3 ORDER BY 1;
-- A hash aggregate under pack in a rescanned subquery must see the changed
-- parameter, or it reuses its table: the batch nodes pass it on themselves.
SELECT o.a, (SELECT count(*) FROM (SELECT b FROM agg_t AS i WHERE i.a < o.a GROUP BY b) AS s) AS groups
FROM agg_t AS o WHERE o.a < 5 ORDER BY 1;
-- The argument's column is deformed for the surviving rows only.
EXPLAIN (VERBOSE, ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF)
SELECT sum(b) FROM agg_t WHERE a > 290;
-- An error in the argument is the chain's.
SELECT sum(a + 2147483647) FROM agg_t;
-- Any int4 expression is an argument: a chain over one column as before,
-- anything else row by row, both through the projection provider.
EXPLAIN (VERBOSE, ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF)
SELECT sum(a + b), max(a * b), min(CASE WHEN a > 295 THEN b ELSE a END), sum(a + 1)
FROM agg_t WHERE a > 290;
SELECT agg_same($$SELECT sum(a + b), max(a * b), min(CASE WHEN a > 295 THEN b ELSE a END), sum(a + 1), count(length(c)) FROM agg_t WHERE a > 290$$);
SELECT agg_same($$SELECT sum(a + b), count(a * b), max(b - a) FROM agg_t$$);
SELECT agg_same($$SELECT sum(a + b), min(a * b) FROM agg_t WHERE a % 50 = 0$$);
SELECT agg_same($$SELECT sum(a + b) FROM agg_t WHERE a > 100 HAVING sum(a + b) > 1000$$);
SELECT agg_same($$SELECT sum(a + b) FROM agg_t WHERE a > 100 HAVING sum(a + b) > 100000$$);
-- The rows are computed once per batch and the error is the executor's.
SELECT sum(a / (b - 5)) FROM agg_t WHERE a > 290;
SELECT sum(a * b + 2147483647) FROM agg_t WHERE a > 290;
-- A sort above the node in a correlated subquery rescans it only when it
-- sees the parameter as the node's: the arguments' parameters are shown.
SELECT o.b,
       (SELECT s FROM (SELECT sum(i.a + i.b * o.b) AS s FROM agg_t AS i WHERE i.a < 50) AS x
        ORDER BY s) AS shifted
FROM (VALUES (1), (2), (3)) AS o(b);
SELECT agg_same($$SELECT o.b, (SELECT s FROM (SELECT sum(i.a + i.b * o.b) AS s FROM agg_t AS i WHERE i.a < 50) AS x ORDER BY s) FROM (VALUES (1), (2), (3)) AS o(b)$$);
-- Two computed columns of the subquery's filter, added by the node above
-- the forwarded batches of its limit.
EXPLAIN (VERBOSE, COSTS OFF)
SELECT sum(x + y) FROM (SELECT a + 1 AS x, b * 2 AS y FROM agg_t WHERE a > 100 LIMIT 50) AS s;
SELECT agg_same($$SELECT sum(x + y), max(x) FROM (SELECT a + 1 AS x, b * 2 AS y FROM agg_t WHERE a > 100 LIMIT 50) AS s$$);
-- count reads no value: any argument type, text included.
EXPLAIN (COSTS OFF) SELECT count(c) FROM agg_t;
SELECT agg_same($$SELECT count(c), count(a), count(*) FROM agg_t WHERE b > 5$$);
-- Through the core's functions, over the batches: sum over bigint
-- (a numeric state), avg.
EXPLAIN (COSTS OFF) SELECT sum(a::bigint) FROM agg_t;
EXPLAIN (COSTS OFF) SELECT avg(a) FROM agg_t;

-- A bigint column: min and max over int8, the filter and the argument
-- chains through the mixed operators of bigint with an integer constant,
-- and the cast of an int4 column as an argument.
CREATE TABLE agg8_t (a bigint, b int, c text);
INSERT INTO agg8_t
SELECT CASE WHEN i % 7 = 0 THEN NULL ELSE i * 4294967296 + i END, i % 10, 'r' || i
FROM generate_series(1, 300) AS i;
EXPLAIN (COSTS OFF, VERBOSE)
SELECT min(a), max(a), count(a), count(*) FROM agg8_t WHERE a > 100;
SELECT agg_same($$SELECT min(a), max(a), count(a), count(*) FROM agg8_t WHERE a > 100$$);
SELECT agg_same($$SELECT min(a), max(a), count(a) FROM agg8_t$$);
SELECT agg_same($$SELECT min(a), max(a) FROM agg8_t WHERE a > 4294967296 * 400$$);
SELECT agg_same($$SELECT min(a + 1), max(a * 2), min(-a), max(a % 7), min(b::bigint * 3) FROM agg8_t WHERE a > 4294967296 * 290$$);
SELECT agg_same($$SELECT min(a), max(a) FROM agg8_t WHERE a % 50 = 0$$);
-- The bigint extremes in the partial mode of a parallel plan.
SET debug_parallel_query = on;
EXPLAIN (COSTS OFF) SELECT min(a), max(a), count(c) FROM agg8_t WHERE a > 100;
SELECT min(a), max(a), count(c) FROM agg8_t WHERE a > 100;
RESET debug_parallel_query;
-- An overflow in the argument chain is the chain's.
SELECT max(a * 4294967296) FROM agg8_t;
-- Through the core's functions: sum over bigint.
EXPLAIN (COSTS OFF) SELECT sum(a) FROM agg8_t WHERE a > 100;
DROP TABLE agg8_t;
-- Pages and batches: wide rows make the scan pin many pages.
CREATE TABLE agg_wide AS
SELECT i AS a, repeat('x', 500) AS pad FROM generate_series(1, 1000) AS i;
SELECT agg_same($$SELECT count(*) FROM agg_wide WHERE a % 3 = 0$$);
EXPLAIN (VERBOSE, ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF)
SELECT count(*) FROM agg_wide WHERE a % 3 = 0;
-- Few survivors per batch are gathered into one call per 64: 333 rows over
-- 67 batches make six calls of the sum, the last over the 13 left.
SELECT agg_same($$SELECT sum(a), min(a), max(a), count(a) FROM agg_wide WHERE a % 3 = 0$$);
EXPLAIN (VERBOSE, ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF)
SELECT sum(a) FROM agg_wide WHERE a % 3 = 0;
DROP TABLE agg_wide;

-- A join below: the hash join publishes batches, no pack between.
EXPLAIN (COSTS OFF)
SELECT count(*) FROM agg_t AS x JOIN agg_t AS y ON x.b = y.b WHERE x.a > 295;
SELECT agg_same($$SELECT count(*) FROM agg_t AS x JOIN agg_t AS y ON x.b = y.b WHERE x.a > 295$$);

-- A limit above reads the node's batch.
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t LIMIT 1;
SELECT count(*) FROM agg_t LIMIT 1;

-- Rescans: a correlated subquery, then a prepared statement with a generic plan.
SELECT o.a, (SELECT count(*) FROM agg_t AS i WHERE i.a > o.a) AS above
FROM agg_t AS o WHERE o.a > 296 ORDER BY 1;
PREPARE above(int) AS SELECT count(*) FROM agg_t WHERE a > $1;
SET plan_cache_mode = force_generic_plan;
EXPLAIN (COSTS OFF) EXECUTE above(150);
EXECUTE above(150);
EXECUTE above(299);
RESET plan_cache_mode;
DEALLOCATE above;

-- A scrollable cursor gets a Material above the node.
BEGIN;
DECLARE agg_cursor SCROLL CURSOR FOR SELECT count(*) FROM agg_t WHERE a > 100;
FETCH ALL FROM agg_cursor;
FETCH BACKWARD ALL FROM agg_cursor;
COMMIT;

-- GROUP BY: each row finds the record of its keys in a table, whose
-- payload holds the group's states; NULL keys form one group; the groups
-- go out in batches, to a row-wise parent one by one.
CREATE FUNCTION agg_explain(query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    limit_kb bigint := (SELECT setting::bigint FROM pg_settings WHERE name = 'work_mem') *
                       current_setting('hash_mem_multiplier')::float8;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        -- VERBOSE adds the output lists and each worker's rows: not checked here.
        CONTINUE WHEN line ~ '^\s*(Output|Worker \d+):';
        -- Overrun repeats what the memory line says.
        CONTINUE WHEN line ~ 'Overrun: \d+ kB';
        IF line ~ 'Memory Usage: \d+ kB' THEN
            line := regexp_replace(line, 'Memory Usage: \d+ kB',
                CASE WHEN substring(line FROM 'Memory Usage: (\d+) kB')::bigint <= limit_kb
                     THEN 'Memory Usage: within hash_mem' ELSE 'Memory Usage: over hash_mem' END);
        END IF;
        RETURN NEXT line;
    END LOOP;
END $$;
EXPLAIN (COSTS OFF) SELECT b, count(*), sum(a), min(a), max(a) FROM agg_t GROUP BY b;
SELECT agg_explain($$SELECT b, count(*), sum(a) FROM agg_t WHERE a > 100 GROUP BY b$$);
SELECT agg_same($$SELECT b, count(*), count(a), sum(a), min(a), max(a) FROM agg_t GROUP BY b$$);
EXPLAIN (VERBOSE, COSTS OFF) SELECT a % 10, count(*), sum(b) FROM agg_t GROUP BY a % 10;
SELECT agg_same($$SELECT a % 10, count(*), sum(b) FROM agg_t GROUP BY a % 10$$);
SELECT agg_same($$SELECT a % 10 + 1, sum(b) * 2, max(a) - min(a) FROM agg_t GROUP BY a % 10$$);
SELECT agg_same($$SELECT b, a % 3, count(*), min(a) FROM agg_t GROUP BY b, a % 3$$);
SELECT agg_same($$SELECT b, count(*) FROM agg_t WHERE a > 100 GROUP BY b HAVING sum(a) > 3000$$);
SELECT agg_same($$SELECT b FROM agg_t GROUP BY b$$);
SELECT agg_same($$SELECT 1 AS one, count(*) FROM agg_t GROUP BY b$$);
SELECT agg_same($$SELECT b, count(*) FROM agg_t WHERE a < 0 GROUP BY b$$);
SELECT agg_same($$SELECT count(*), sum(a) FROM agg_t GROUP BY b / 100$$);
-- int8 keys and int8 extremes.
SELECT agg_same($$SELECT a::bigint * 4294967296 AS k, max(a::bigint * 3), min(b::bigint) FROM agg_t GROUP BY 1$$);
-- Over a join, and in a rescanned subquery with a parameter.
SELECT agg_same($$SELECT x.b, count(*), sum(y.a) FROM agg_t AS x JOIN agg_t AS y ON x.a = y.a GROUP BY x.b$$);
SELECT o.b, (SELECT max(s) FROM (SELECT i.b, sum(i.a) AS s FROM agg_t AS i WHERE i.a < o.a * 10 GROUP BY i.b) AS q) AS most
FROM agg_t AS o WHERE o.a < 4 ORDER BY 1;
-- Many groups: the planner expects few, the table grows; a sort above
-- reads the groups row by row.
-- No autovacuum: its analyze would correct the planner's estimate.
CREATE TABLE agg_many (k int, v int) WITH (autovacuum_enabled = off);
ANALYZE agg_many;
INSERT INTO agg_many SELECT g, g % 7 FROM generate_series(1, 200000) AS g;
SELECT agg_explain($$SELECT k % 100000, sum(v) FROM agg_many GROUP BY k % 100000$$);
SELECT agg_same($$SELECT count(*), sum(s), min(s), max(s) FROM (SELECT k % 100000 AS g, sum(v) AS s FROM agg_many GROUP BY k % 100000) AS q$$);
SELECT k, sum(v) FROM agg_many GROUP BY k ORDER BY sum(v) DESC, k LIMIT 3;
DROP TABLE agg_many;
-- Spilling, at a hash_mem of 2 MB: 200000 groups of three rows, with NULL
-- keys and NULL values, go past it; the groups go into partitions, the
-- largest to disk while the input is read, and each partition's groups
-- on disk merge with those in memory. Every group is compared by an md5
-- of them all.
CREATE TABLE agg_spill (k int, k8 bigint, v int);
INSERT INTO agg_spill
SELECT CASE WHEN g % 97 = 0 THEN NULL ELSE g % 200000 END, g % 7,
       CASE WHEN g % 11 = 0 THEN NULL ELSE g END
FROM generate_series(1, 600000) AS g;
ANALYZE agg_spill;
SET work_mem = '1MB';
-- The partitions follow the planner's estimate of the groups, a sample's:
-- the counts of spilling are masked, and whether a partition split.
SELECT regexp_replace(line, '(Table Grows|Batches|Evictions|Spilled Chunks|Disk Usage): \d+', '\1: N')
FROM agg_explain($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$) AS line
WHERE line !~ 'Split Partitions';
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), count(v), sum(v), min(v), max(v) FROM agg_spill GROUP BY k) AS q$$);
-- The weights of the rule that sends partitions to disk (docs/spill.md,
-- "The weights"): from ten times hash_mem on, no partition goes to disk
-- and the table grows past it; a check that empties the table sends more
-- partitions than one that stops at seven eighths (368 and 236 here);
-- with the partitions on disk left out of the choice, others go. The
-- groups stay the same.
CREATE FUNCTION agg_evictions(query text) RETURNS bigint LANGUAGE sql
AS $f$SELECT coalesce(sum(substring(line FROM 'Evictions: (\d+)')::bigint), 0) FROM agg_explain(query) AS line$f$;
SET tessera.agg_spill_start = 10;
SELECT agg_evictions($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$) AS evictions;
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), count(v), sum(v), min(v), max(v) FROM agg_spill GROUP BY k) AS q$$);
RESET tessera.agg_spill_start;
CREATE TEMP TABLE agg_targets (target float8, evictions bigint);
SET tessera.agg_spill_target = 0;
INSERT INTO agg_targets SELECT 0, agg_evictions($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$);
SET tessera.agg_spill_target = 0.875;
INSERT INTO agg_targets SELECT 0.875, agg_evictions($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), count(v), sum(v), min(v), max(v) FROM agg_spill GROUP BY k) AS q$$);
RESET tessera.agg_spill_target;
SELECT (SELECT evictions FROM agg_targets WHERE target = 0) >
       (SELECT evictions FROM agg_targets WHERE target = 0.875) AS emptied_sends_more;
DROP TABLE agg_targets;
DROP FUNCTION agg_evictions(text);
SET tessera.agg_spill_spilled_weight = 0;
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), count(v), sum(v), min(v), max(v) FROM agg_spill GROUP BY k) AS q$$);
RESET tessera.agg_spill_spilled_weight;
-- A partition's groups went to disk many times, its file larger than
-- hash_mem, but they fit: the estimate of its groups merges it, no split.
SELECT count(*) AS splits
FROM agg_explain($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$) AS line
WHERE line ~ 'Split Partitions';
-- With no room in the weights of a split (docs/spill.md, "The weights"),
-- a partition read back splits.
SET tessera.agg_spill_split_room = 0;
SELECT count(*) AS splits
FROM agg_explain($$SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k$$) AS line
WHERE line ~ 'Split Partitions';
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), count(v), sum(v), min(v), max(v) FROM agg_spill GROUP BY k) AS q$$);
RESET tessera.agg_spill_split_room;
-- Two keys, int4 and int8; HAVING over the merged states.
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, k8, count(v), sum(v), max(k8) FROM agg_spill GROUP BY k, k8) AS q$$);
SELECT agg_same($$SELECT count(*), sum(c) FROM (SELECT k, count(*) AS c FROM agg_spill GROUP BY k HAVING count(*) > 2 AND min(v) > 1000) AS q$$);
-- Ten hot groups among the rare ones: their rows keep folding in memory.
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT CASE WHEN v % 3 = 0 THEN v % 10 ELSE k END AS g, count(*), sum(v), min(v) FROM agg_spill GROUP BY 1) AS q$$);
-- 200000 groups the planner expects 10 of: partitions split into a level below.
CREATE FUNCTION agg_rows() RETURNS TABLE (k int, v int) LANGUAGE sql ROWS 10
AS 'SELECT g % 200000, g FROM generate_series(1, 600000) AS g';
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, count(*), sum(v), min(v), max(v) FROM agg_rows() GROUP BY k) AS q$$);
SELECT count(*) AS splits
FROM agg_explain($$SELECT k, count(*), sum(v) FROM agg_rows() GROUP BY k$$) AS line
WHERE line ~ 'Split Partitions';
-- Row by row to a sort above, and a rescan with a parameter.
SELECT k, count(*), sum(v) FROM agg_spill GROUP BY k ORDER BY sum(v) DESC NULLS LAST, k LIMIT 3;
SELECT agg_same($$SELECT x, (SELECT count(*) FROM (SELECT k FROM agg_spill WHERE k8 < x GROUP BY k) AS q) FROM (VALUES (1), (4)) AS v(x)$$);
-- A partition merging more groups than its estimate: its index grows in
-- the middle of a chunk read back, which is no group of the table and
-- must stay out of the new index (a group found in it was never merged,
-- and went out twice: 117 of 300000 groups at a hash_mem of 256 kB).
CREATE TABLE agg_regrow AS SELECT g % 300000 AS k, g AS v FROM generate_series(1, 1000000) AS g;
ANALYZE agg_regrow;
SET work_mem = '128kB';
SET enable_sort = off;
-- In a build with assertions every note of the node's memory checks its
-- count of the table against the chunks it owns and its index.
-- spec: table-memory/Groups read back and merged
SELECT agg_same($$SELECT k, count(*), sum(v) FROM agg_regrow GROUP BY k$$) NOT LIKE 'MISMATCH%' AS same;
RESET enable_sort;
DROP TABLE agg_regrow;
RESET work_mem;
DROP FUNCTION agg_rows();
DROP TABLE agg_spill;
-- Left to the core: grouping sets, a column the primary key makes
-- functionally dependent, and hash aggregation disabled. A text key goes
-- through a dictionary of its values (see the types suite).
EXPLAIN (COSTS OFF) SELECT b, count(*) FROM agg_t GROUP BY GROUPING SETS ((b), ());
EXPLAIN (COSTS OFF) SELECT c, count(*) FROM agg_t GROUP BY c;
CREATE TABLE agg_pk (id int PRIMARY KEY, label text);
EXPLAIN (COSTS OFF) SELECT id, label, count(*) FROM agg_pk GROUP BY id;
DROP TABLE agg_pk;
SET enable_hashagg = off;
EXPLAIN (COSTS OFF) SELECT b, count(*) FROM agg_t GROUP BY b;
RESET enable_hashagg;

-- The extremes of the types the node holds as integers go to the kernels
-- of the integers' extremes: min and max of smallint, date, timestamp and
-- timestamptz, bool_and and every the least boolean, bool_or the
-- greatest. NULL in every seventh row; the infinities and the edges of
-- the ranges in a few.
CREATE TABLE agg_ext WITH (autovacuum_enabled = off) AS
SELECT i, i % 37 AS g,
       CASE WHEN i % 7 = 0 THEN NULL WHEN i = 500 THEN -32768 WHEN i = 600 THEN 32767
            ELSE i * 7919 % 60000 - 30000 END::int2 AS s,
       CASE WHEN i % 7 = 0 THEN NULL WHEN i = 100 THEN date '-infinity'
            WHEN i = 200 THEN date 'infinity' WHEN i = 300 THEN date '4714-11-24 BC'
            WHEN i = 400 THEN date '5874897-12-31'
            ELSE date '2000-01-01' + (i * 7907 % 20000 - 10000) END AS d,
       CASE WHEN i % 7 = 0 THEN NULL WHEN i = 100 THEN timestamp '-infinity'
            WHEN i = 200 THEN timestamp 'infinity'
            WHEN i = 300 THEN timestamp '4714-11-24 00:00:00 BC'
            WHEN i = 400 THEN timestamp '294276-12-31 23:59:59.999999'
            ELSE timestamp '2000-01-01' + (i * 7901 % 100000 - 50000) * interval '1 minute' END AS ts,
       CASE WHEN i % 7 = 0 THEN NULL WHEN i = 100 THEN timestamptz '-infinity'
            WHEN i = 200 THEN timestamptz 'infinity'
            WHEN i = 300 THEN timestamptz '4714-11-24 00:00:00+00 BC'
            WHEN i = 400 THEN timestamptz '294276-12-31 23:59:59.999999+00'
            ELSE timestamptz '2000-01-01 00:00+00' + (i * 7901 % 100000 - 50000) * interval '1 minute' END AS tz,
       CASE WHEN i % 7 = 0 THEN NULL ELSE i % 5 <> 0 END AS b
FROM generate_series(1, 3000) AS i;
ANALYZE agg_ext;
-- One kernel call an aggregate a batch, which the generic path makes none.
SELECT line FROM agg_explain($$SELECT min(s), max(s), min(d), max(d), min(ts), max(ts), min(tz), max(tz), bool_and(b), bool_or(b), every(b) FROM agg_ext$$) AS line
WHERE line ~ 'TessAgg|Kernel Calls';
SELECT agg_same($$SELECT min(s), max(s), min(d), max(d), min(ts), max(ts), min(tz), max(tz), bool_and(b), bool_or(b), every(b) FROM agg_ext$$);
-- Without the infinities, the edges of the ranges; a value inside them.
SELECT agg_same($$SELECT min(s), max(s), min(d), max(d), min(ts), max(ts), min(tz), max(tz) FROM agg_ext WHERE i NOT IN (100, 200)$$);
SELECT agg_same($$SELECT min(s), max(s), min(d), max(d), min(ts), max(ts), min(tz), max(tz), bool_and(b), bool_or(b) FROM agg_ext WHERE i > 1000$$);
-- Every value NULL, no row, and booleans of one value.
SELECT agg_same($$SELECT min(s), max(d), min(ts), max(tz), bool_and(b), bool_or(b), every(b) FROM agg_ext WHERE i % 7 = 0$$);
SELECT agg_same($$SELECT min(s), max(d), min(ts), max(tz), bool_and(b), bool_or(b), every(b) FROM agg_ext WHERE i < 0$$);
SELECT agg_same($$SELECT bool_and(b), bool_or(b), every(b) FROM agg_ext WHERE i % 5 = 0$$);
SELECT agg_same($$SELECT bool_and(b), bool_or(b), every(b) FROM agg_ext WHERE i % 5 = 1$$);
-- Expressions as arguments, and FILTER.
SELECT agg_same($$SELECT min(d + 1), max(ts + interval '1 hour'), bool_and(s > 0), bool_or(d > date '2000-01-01') FROM agg_ext WHERE i > 1000$$);
SELECT agg_same($$SELECT min(d) FILTER (WHERE b), max(tz) FILTER (WHERE s < 0), bool_or(b) FILTER (WHERE g = 3) FROM agg_ext$$);
-- With groups: 37, and 1000 that the outer query reads.
EXPLAIN (COSTS OFF) SELECT g, min(d), max(ts), bool_and(b) FROM agg_ext GROUP BY g;
SELECT agg_same($$SELECT g, min(s), max(s), min(d), max(d), min(ts), max(ts), min(tz), max(tz), bool_and(b), bool_or(b), every(b) FROM agg_ext GROUP BY g$$);
SELECT agg_same($$SELECT count(*), min(a), max(z), min(t), max(u) FROM (SELECT i % 1000, min(d) AS a, max(s) AS z, min(ts) AS t, max(tz) AS u FROM agg_ext GROUP BY 1) AS q$$);
SELECT agg_same($$SELECT count(*), sum(CASE WHEN o THEN 1 END), sum(CASE WHEN a THEN 1 END) FROM (SELECT i % 1000, bool_or(b) AS o, bool_and(b) AS a FROM agg_ext GROUP BY 1) AS q$$);
-- Past hash_mem the groups go to disk and come back, their extremes
-- merged as integers.
CREATE TABLE agg_ext_spill WITH (autovacuum_enabled = off) AS
SELECT g % 100000 AS k, (g % 30000)::int2 AS s, date '2000-01-01' + g % 5000 AS d,
       timestamptz '2000-01-01 00:00+00' + g * interval '1 second' AS tz, g % 3 = 0 AS b
FROM generate_series(1, 300000) AS g;
ANALYZE agg_ext_spill;
SET work_mem = '128kB';
SET enable_sort = off;
SELECT count(*) > 0 AS spilled
FROM agg_explain($$SELECT k, min(s), max(d), min(tz), bool_and(b), bool_or(b) FROM agg_ext_spill GROUP BY k$$) AS line
WHERE line ~ 'Spilled Chunks';
SELECT agg_same($$SELECT count(*), sum(s), max(d), min(tz), sum(CASE WHEN a THEN 1 END), sum(CASE WHEN o THEN 1 END) FROM (SELECT k, min(s) AS s, max(d) AS d, min(tz) AS tz, bool_and(b) AS a, bool_or(b) AS o FROM agg_ext_spill GROUP BY k) AS q$$);
RESET enable_sort;
RESET work_mem;
DROP TABLE agg_ext, agg_ext_spill;

-- DISTINCT in an extreme the node computes as its own changes no answer:
-- two equal values are one word. The node keeps no pairs for it, so
-- their memory no longer limits the grouping, and FILTER still applies.
-- DISTINCT in min of text stays the core's: equal values may differ in
-- their bytes.
CREATE TABLE agg_dext WITH (autovacuum_enabled = off) AS
SELECT i, i % 50 AS g, CASE WHEN i % 9 = 0 THEN NULL ELSE i % 1000 - 500 END AS v,
       date '2000-01-01' + i % 3000 AS d, i % 3 = 0 AS b, 'w' || i % 100 AS t
FROM generate_series(1, 20000) AS i;
ANALYZE agg_dext;
EXPLAIN (COSTS OFF) SELECT min(DISTINCT v), max(DISTINCT d), bool_or(DISTINCT b) FROM agg_dext;
SELECT agg_same($$SELECT min(DISTINCT v), max(DISTINCT v), min(DISTINCT d), max(DISTINCT d), bool_and(DISTINCT b), bool_or(DISTINCT b), every(DISTINCT b) FROM agg_dext$$);
SELECT agg_same($$SELECT min(DISTINCT v), count(DISTINCT v), max(DISTINCT d) FILTER (WHERE b) FROM agg_dext$$);
EXPLAIN (COSTS OFF) SELECT g, min(DISTINCT v), max(DISTINCT d) FROM agg_dext GROUP BY g;
SELECT agg_same($$SELECT count(*), md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT g, min(DISTINCT v), max(DISTINCT v), min(DISTINCT d) FILTER (WHERE v > 0), bool_and(DISTINCT b) FROM agg_dext GROUP BY g) AS q$$);
-- 20 000 pairs would pass a hash_mem of 128 kB: with groups they went to
-- disk, without them the grouping was the core's; now none is kept.
SET work_mem = '64kB';
EXPLAIN (COSTS OFF) SELECT min(DISTINCT i), max(DISTINCT d) FROM agg_dext;
SELECT agg_same($$SELECT min(DISTINCT i), max(DISTINCT d) FROM agg_dext$$);
SELECT count(*) AS pairs_spilled
FROM agg_explain($$SELECT g, min(DISTINCT i), max(DISTINCT d) FROM agg_dext GROUP BY g$$) AS line
WHERE line ~ 'Spilled Pairs';
SELECT agg_same($$SELECT count(*), md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT g, min(DISTINCT i), max(DISTINCT d) FROM agg_dext GROUP BY g) AS q$$);
RESET work_mem;
EXPLAIN (COSTS OFF) SELECT min(DISTINCT t) FROM agg_dext;
DROP TABLE agg_dext;
DROP FUNCTION agg_explain(text);

-- SELECT DISTINCT groups without aggregates: NULL a value of its own, two
-- keys, an int8 and an expression; over a filter; above it a count.
EXPLAIN (COSTS OFF) SELECT DISTINCT b FROM agg_t;
SELECT agg_same($$SELECT DISTINCT b FROM agg_t$$);
SELECT agg_same($$SELECT DISTINCT a % 13 FROM agg_t$$);
SELECT agg_same($$SELECT count(*), sum(b), sum(r) FROM (SELECT DISTINCT b, a % 3 AS r FROM agg_t) AS s$$);
EXPLAIN (VERBOSE, COSTS OFF) SELECT count(*), sum(b), sum(r) FROM (SELECT DISTINCT b, a % 3 AS r FROM agg_t) AS s;
SELECT agg_same($$SELECT count(*), sum(x) FROM (SELECT DISTINCT a::bigint * 1000000000 AS x FROM agg_t WHERE a > 250) AS s$$);
SELECT agg_same($$SELECT count(*) FROM (SELECT DISTINCT a FROM agg_t) AS s$$);
SELECT agg_same($$SELECT DISTINCT b FROM agg_t WHERE false$$);
-- Over a grouping with HAVING of an aggregate it does not return: HAVING is
-- the grouping's, the DISTINCT above has no such aggregate.
SET enable_sort = off;
EXPLAIN (COSTS OFF)
SELECT DISTINCT b, count(*) FROM agg_t WHERE a > 10 GROUP BY b HAVING sum(a) % 3 <> 0;
SELECT agg_same($$SELECT DISTINCT b, count(*) FROM agg_t WHERE a > 10 GROUP BY b HAVING sum(a) % 3 <> 0$$);
RESET enable_sort;
-- Left to the core: DISTINCT ON. A DISTINCT of text goes through the
-- dictionary, which costs less than the core's hashing.
EXPLAIN (COSTS OFF) SELECT DISTINCT ON (b) b, a FROM agg_t ORDER BY b, a;
EXPLAIN (COSTS OFF) SELECT DISTINCT c FROM agg_t;
SELECT agg_same($$SELECT count(*), min(c), max(c) FROM (SELECT DISTINCT c FROM agg_t) AS q$$);

-- Under a single-copy Gather.
SET debug_parallel_query = on;
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t WHERE a > 100;
SELECT count(*) FROM agg_t WHERE a > 100;
RESET debug_parallel_query;

-- DISTINCT in an aggregate: a table of pairs per aggregate, a row going
-- in only when its pair is new; NULL arguments skipped; without and with
-- GROUP BY, where the core sorts and the node hashes instead.
EXPLAIN (COSTS OFF) SELECT count(DISTINCT b) FROM agg_t;
EXPLAIN (COSTS OFF) SELECT b, count(DISTINCT a % 7) FROM agg_t GROUP BY b;
SELECT agg_same($$SELECT count(DISTINCT b) FROM agg_t$$);
SELECT agg_same($$SELECT count(DISTINCT a % 13), sum(DISTINCT a % 13), min(DISTINCT a), max(DISTINCT a) FROM agg_t$$);
SELECT agg_same($$SELECT count(DISTINCT a % 5), count(DISTINCT b), count(*), sum(a) FROM agg_t$$);
SELECT agg_same($$SELECT b, count(DISTINCT a % 7), sum(DISTINCT a % 7), count(*) FROM agg_t GROUP BY b$$);
SELECT agg_same($$SELECT a % 3, count(DISTINCT b), count(DISTINCT a::bigint * 1000000000) FROM agg_t GROUP BY a % 3$$);
SELECT agg_same($$SELECT count(DISTINCT a) FROM agg_t WHERE a > 280$$);
SELECT agg_same($$SELECT count(DISTINCT a) FROM agg_t WHERE false$$);
SELECT agg_same($$SELECT b, count(DISTINCT a) FROM agg_t WHERE a > 280 GROUP BY b HAVING count(DISTINCT a) > 1$$);
-- Many groups and pairs: the tables grow.
CREATE TABLE agg_dm AS SELECT g AS k, g * 7919 % 100003 AS v FROM generate_series(1, 200000) AS g;
ANALYZE agg_dm;
SELECT agg_same($$SELECT count(*), sum(n) FROM (SELECT k % 1000 AS g, count(DISTINCT v % 97) AS n FROM agg_dm GROUP BY k % 1000) AS s$$);
SELECT agg_same($$SELECT count(DISTINCT v) FROM agg_dm$$);
DROP TABLE agg_dm;
-- Beside a DISTINCT aggregate the groups do not spill: the node takes
-- the grouping when the planner's estimate of its groups, with their
-- states, fits hash_mem, here 100 groups of sum and avg of a smallint,
-- which the kernels fold, and max of a text, through the core's functions.
CREATE TABLE agg_beside AS SELECT i % 100 AS g, (i % 1000)::int2 AS s, i::bigint * 1000000007 % 50000 AS v FROM generate_series(1, 20000) AS i;
ANALYZE agg_beside;
-- spec: table-memory/A generic aggregate beside DISTINCT
EXPLAIN (COSTS OFF) SELECT g, sum(s), avg(s), count(*), count(DISTINCT v) FROM agg_beside GROUP BY g;
SELECT agg_same($$SELECT g, sum(s), avg(s), count(*), count(DISTINCT v) FROM agg_beside GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
EXPLAIN (COSTS OFF) SELECT g, max(s::text), count(DISTINCT v) FROM agg_beside GROUP BY g;
SELECT agg_same($$SELECT g, max(s::text), count(DISTINCT v) FROM agg_beside GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
DROP TABLE agg_beside;
-- What a DISTINCT set's table takes, in the node's peak: its first
-- index, its chunks, and while an index is rebuilt larger, the old one
-- and the new. Integer keys and arguments keep no dictionary, so Memory
-- Usage is the node's own count of chunk and index lengths, exact in kB.
CREATE FUNCTION agg_memory(query text) RETURNS integer
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        IF line ~ 'Memory Usage: \d+ kB' THEN
            RETURN substring(line FROM 'Memory Usage: (\d+) kB')::integer;
        END IF;
    END LOOP;
    RETURN NULL;
END $$;
CREATE TABLE agg_dset AS SELECT 0 AS g, i AS v, i % 100 AS w FROM generate_series(1, 3000) AS i;
ANALYZE agg_dset;
-- At 384 kB, whose seven eighths these sets stay within, so that none
-- goes to disk.
SET work_mem = '384kB';
SET hash_mem_multiplier = 1;
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT w), count(DISTINCT v) FROM agg_dset GROUP BY g;
-- One set of 3000 values in the group's table: its last regrow, both of
-- its indexes alive, is the highest moment; its chunks past the first are
-- an eighth of hash_mem, no less than 64 kB.
-- spec: table-memory/A DISTINCT set under a small limit
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dset GROUP BY g$$);
-- spec: table-memory/A regrow is counted with both indexes
SELECT agg_memory($$SELECT g, count(DISTINCT w), count(DISTINCT v) FROM agg_dset GROUP BY g$$);
-- spec: table-memory/DISTINCT over no rows
SELECT agg_memory($$SELECT g, count(DISTINCT w), count(DISTINCT v) FROM agg_dset WHERE v + 0 < 0 GROUP BY g$$);
SELECT agg_same($$SELECT g, count(DISTINCT w), count(DISTINCT v) FROM agg_dset GROUP BY g$$);
-- 2048 values: the set's second chunk comes with the last value, and no
-- regrow after it; its note alone counts it.
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dset WHERE v <= 2048 GROUP BY g$$);
-- At 1 MiB the chunks past the first are 128 kB, above the least.
SET work_mem = '1MB';
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dset GROUP BY g$$);
-- 3000 groups the planner guesses at 200 (no statistics for a function's
-- rows), and a set of 100 pairs, its argument NULL in the other rows: the
-- groups' last regrow, both of its indexes alive beside the set, is the
-- highest moment.
SET work_mem = '384kB';
SELECT agg_memory($$SELECT v, count(DISTINCT CASE WHEN v <= 100 THEN v % 100 END) FROM generate_series(1, 3000) AS t(v) GROUP BY v$$);
SELECT agg_same($$SELECT v, count(DISTINCT CASE WHEN v <= 100 THEN v % 100 END) FROM generate_series(1, 3000) AS t(v) GROUP BY v$$) NOT LIKE 'MISMATCH%' AS same;
RESET work_mem;
RESET hash_mem_multiplier;
DROP TABLE agg_dset;
-- A grouping's first index is sized for the planner's estimate of its
-- groups, at most for as many as fill a quarter of hash_mem with buckets
-- of 4 bytes, rounded up to a power of two, and at least for 256. Over no
-- rows its Memory Usage is that index alone: at 2, 3 and 4 MiB an
-- estimate of 200 000 groups gives 524 384, 524 384 and 1 048 672 bytes.
CREATE TABLE agg_cap AS SELECT g AS k FROM generate_series(1, 600000) AS g;
ANALYZE agg_cap;
SET hash_mem_multiplier = 1;
SET work_mem = '2MB';
SELECT agg_memory($$SELECT k, count(*) FROM agg_cap WHERE k + 0 < 0 GROUP BY k$$);
-- spec: table-memory/A limit that is not a power of two
SET work_mem = '3MB';
SELECT agg_memory($$SELECT k, count(*) FROM agg_cap WHERE k + 0 < 0 GROUP BY k$$);
-- An estimate of about 3000 groups: 32 864 bytes; one of 200: the least, 4192.
SELECT agg_memory($$SELECT k, count(*) FROM agg_cap WHERE k + 0 < 0 AND k <= 9000 GROUP BY k$$);
SELECT agg_memory($$SELECT v, count(*) FROM generate_series(1, 3000) AS t(v) WHERE v + 0 < 0 GROUP BY v$$);
SET work_mem = '4MB';
SELECT agg_memory($$SELECT k, count(*) FROM agg_cap WHERE k + 0 < 0 GROUP BY k$$);
RESET work_mem;
RESET hash_mem_multiplier;
DROP TABLE agg_cap;
-- A text argument through a dictionary of its values.
EXPLAIN (COSTS OFF) SELECT count(DISTINCT c) FROM agg_t;
SELECT agg_same($$SELECT count(DISTINCT c), count(DISTINCT c || 'x') FROM agg_t$$);

-- Left to the core: a window function, an empty relation, and the switch.
EXPLAIN (COSTS OFF) SELECT count(*) OVER () FROM agg_t LIMIT 1;
SELECT explain_neutral($$SELECT count(*) FROM agg_t WHERE false$$);
SET tessera.enable = off;
EXPLAIN (COSTS OFF) SELECT count(*) FROM agg_t;
RESET tessera.enable;

-- Any other aggregate without GROUP BY: the core's transition function
-- over the arguments' columns of each batch, then its final function.
CREATE TABLE agg_any (a int, n numeric, f float8, t text, d date, b bool, j int8);
INSERT INTO agg_any
SELECT CASE WHEN i % 7 = 0 THEN NULL ELSE i - 150 END, (i * 1.5)::numeric,
       CASE WHEN i % 11 = 0 THEN NULL ELSE i / 3.0 END,
       CASE WHEN i % 5 = 0 THEN NULL ELSE 't' || i END,
       date '2000-01-01' + i, i % 3 = 0, i::int8 * 100000000000
FROM generate_series(1, 300) AS i;
EXPLAIN (COSTS OFF) SELECT max(t), sum(n), avg(f) FROM agg_any;
EXPLAIN (VERBOSE, COSTS OFF) SELECT max(t), string_agg(t, ',') FROM agg_any WHERE a > 0;
-- stddev's last digit is the platform's (AArch64 fuses a multiply and an
-- add the core's float8 accumulation does in two on x86-64): checks with
-- it compare with the core exactly and show no rows.
SELECT agg_same($$SELECT max(t), min(t), sum(n), avg(n), avg(f), stddev(f), sum(j), avg(j), avg(a) FROM agg_any$$) !~ '^MISMATCH' AS same;
-- More aggregates than the node takes (64) stay with the core, without
-- groups too: the planner built such a plain aggregate, which the node
-- then refused at the start of execution.
SELECT agg_same((SELECT 'SELECT ' || string_agg(format('sum(a + %s)', g), ', ') || ' FROM agg_any'
                 FROM generate_series(1, 65) AS g)) !~ '^MISMATCH' AS same;
-- Arguments of several kinds and polymorphic ones: a delimiter, two
-- columns, arrays and JSON of any element, booleans, dates.
SELECT agg_same($$SELECT string_agg(t, '|'), corr(a, f), array_agg(a), array_agg(t), json_agg(d), bool_and(b), bool_or(b), max(d), bit_or(a), every(a > -200) FROM agg_any$$);
-- Mixed with the node's own aggregates, over a filter, with NULL only.
SELECT agg_same($$SELECT count(*), sum(a), max(t), avg(f) FROM agg_any WHERE a > 100$$);
SELECT agg_same($$SELECT max(t), sum(n), array_agg(a) FROM agg_any WHERE t IS NULL$$);
SELECT agg_same($$SELECT max(t), sum(n), array_agg(a), string_agg(t, ',') FROM agg_any WHERE a > 1000$$);
-- An expression argument, computed over the batch or row by row.
SELECT agg_same($$SELECT max(t || '!'), sum(a * 2.5), string_agg(upper(t), ',') FROM agg_any$$);
-- HAVING and an expression above the aggregates.
SELECT agg_same($$SELECT max(t) || '?', sum(n) / 2 FROM agg_any HAVING avg(f) > 10$$);
SELECT agg_same($$SELECT max(t) FROM agg_any HAVING avg(f) > 1000$$);
-- Rescan: a correlated subquery computes the aggregates anew.
SELECT agg_same($$SELECT g, (SELECT string_agg(t, ',') FROM agg_any WHERE a > g * 50) FROM generate_series(1, 4) AS g$$);
-- An error in a transition function is the core's.
\set VERBOSITY terse
SELECT sum(1 / (a - 100)::numeric) FROM agg_any;
\set VERBOSITY default
-- DISTINCT of any type whose equality hashes: count through a dictionary
-- of the values a word does not hold, the pairs of group and number;
-- words (dates, booleans, int2) as they are; sum and avg over integers
-- through the core's functions; NULL never counted; with FILTER and
-- GROUP BY; under a case-insensitive collation equal values count once.
EXPLAIN (COSTS OFF) SELECT count(DISTINCT t) FROM agg_any;
SELECT agg_same($$SELECT count(DISTINCT t), count(DISTINCT a), count(DISTINCT d) FROM agg_any$$);
SELECT agg_same($$SELECT count(DISTINCT n), count(DISTINCT f), count(DISTINCT b), count(DISTINCT (a % 9)::int2), count(DISTINCT t || n) FROM agg_any$$);
SELECT agg_same($$SELECT sum(DISTINCT abs(a) % 20), avg(DISTINCT abs(a) % 20), sum(DISTINCT j % 7), avg(DISTINCT j % 11), sum(DISTINCT (abs(a) % 9)::int2), avg(DISTINCT (abs(a) % 9)::int2) FROM agg_any$$);
SELECT agg_same($$SELECT b, count(DISTINCT t), count(DISTINCT n) FILTER (WHERE a > 0), sum(DISTINCT abs(a) % 10), avg(DISTINCT j % 11) FROM agg_any GROUP BY b$$);
SELECT agg_same($$SELECT g, (SELECT count(DISTINCT t) FROM agg_any WHERE a > g * 50) FROM generate_series(1, 4) AS g$$);
SELECT agg_same($$SELECT a % 5, count(DISTINCT t), count(DISTINCT d), count(DISTINCT f) FROM agg_any GROUP BY 1$$);
-- A set is keyed by the reference of its group's record, whatever the
-- group's keys: a text key through its dictionary beside a date and a
-- boolean, and sixteen keys, as many as a table takes, which left the
-- set no room for its argument while it held the keys themselves.
SELECT agg_same($$SELECT t, d, b, count(DISTINCT a % 3), sum(DISTINCT a % 4), count(DISTINCT n) FROM agg_any GROUP BY t, d, b$$) NOT LIKE 'MISMATCH%' AS same;
SELECT agg_same($$SELECT b, t IS NULL, count(DISTINCT a % 7), max(DISTINCT j % 5), min(DISTINCT a) FROM agg_any GROUP BY b, t IS NULL$$);
EXPLAIN (COSTS OFF) SELECT count(DISTINCT j) FROM agg_any GROUP BY a % 2, a % 3, a % 4, a % 5, a % 6, a % 7, a % 8, a % 9, a % 10, a % 11, a % 12, a % 13, a % 14, a % 15, a % 16, a % 17;
SELECT agg_same($$SELECT a % 2, a % 3, a % 4, a % 5, a % 6, a % 7, a % 8, a % 9, a % 10, a % 11, a % 12, a % 13, a % 14, a % 15, a % 16, a % 17, count(DISTINCT j % 4), count(DISTINCT t) FROM agg_any GROUP BY 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16$$) NOT LIKE 'MISMATCH%' AS same;
CREATE COLLATION agg_ci (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
SELECT agg_same($$SELECT count(DISTINCT t COLLATE agg_ci), count(DISTINCT (CASE WHEN a % 2 = 0 THEN upper(t) ELSE t END) COLLATE agg_ci) FROM agg_any$$);
DROP COLLATION agg_ci;
-- Left to the core: DISTINCT whose value the order or the form of the
-- values changes (string_agg, a numeric sum's scale, 1.0 and 1.00),
-- ORDER BY in an aggregate, an ordered-set aggregate.
EXPLAIN (COSTS OFF) SELECT string_agg(DISTINCT t, ',') FROM agg_any;
EXPLAIN (COSTS OFF) SELECT sum(DISTINCT n) FROM agg_any;
EXPLAIN (COSTS OFF) SELECT string_agg(t, ',' ORDER BY t) FROM agg_any;
EXPLAIN (COSTS OFF) SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY f) FROM agg_any;
-- With GROUP BY: each group's state a word of its record, a by-reference
-- one the address of its copy; rows of one group follow one another in a
-- batch, groups start from the initial value.
EXPLAIN (COSTS OFF) SELECT b, max(t) FROM agg_any GROUP BY b;
SELECT agg_same($$SELECT b, max(t), min(t), sum(n), avg(f), string_agg(t, ','), array_agg(a) FROM agg_any GROUP BY b$$);
SELECT agg_same($$SELECT a % 7, max(t), sum(n), stddev(f), bool_and(b), json_agg(d) FROM agg_any GROUP BY a % 7$$) !~ '^MISMATCH' AS same;
-- A group whose arguments are all NULL, a NULL key, groups with the
-- node's own aggregates and a DISTINCT one, HAVING over a generic one.
SELECT agg_same($$SELECT a > 0, max(t), count(*), sum(a), count(DISTINCT a), avg(n) FROM agg_any WHERE t IS NULL GROUP BY a > 0$$);
SELECT agg_same($$SELECT b, max(t) || '!', sum(n) FROM agg_any GROUP BY b HAVING max(t) > 't5'$$);
-- FILTER (WHERE ...): the condition a computed column of its own, true or
-- NULL, over the batch where the compiler takes it, else row by row. An
-- aggregate reads the rows it keeps, its arguments computed over those
-- alone, as the executor evaluates them, so a row it drops raises no
-- error; a group all of whose rows it drops has the value of no row.
-- Without GROUP BY and with it, by words and through a dictionary, the
-- node's own aggregates, generic ones and DISTINCT ones, under HAVING.
EXPLAIN (COSTS OFF) SELECT count(*) FILTER (WHERE a > 100), sum(a) FILTER (WHERE b) FROM agg_any;
SELECT agg_same($$SELECT count(*) FILTER (WHERE a > 100), sum(a) FILTER (WHERE b), max(a) FILTER (WHERE t LIKE 't1%'), count(a) FILTER (WHERE a IS NULL), sum(a) FILTER (WHERE a > 10000), count(*) FILTER (WHERE false) FROM agg_any$$);
SELECT agg_same($$SELECT max(t) FILTER (WHERE b), sum(n) FILTER (WHERE a < 0), md5(string_agg(t, ',') FILTER (WHERE a % 2 = 0)), avg(f) FILTER (WHERE t IS NOT NULL) FROM agg_any$$);
SELECT agg_same($$SELECT sum(1000 / a) FILTER (WHERE a <> 0), sum(1000 / (a - 1)::numeric) FILTER (WHERE a <> 1) FROM agg_any$$);
SELECT agg_same($$SELECT count(DISTINCT a) FILTER (WHERE b), count(DISTINCT a % 10) FILTER (WHERE a > 0) FROM agg_any$$);
EXPLAIN (COSTS OFF) SELECT b, count(*) FILTER (WHERE a > 0) FROM agg_any GROUP BY b;
SELECT agg_same($$SELECT b, count(*) FILTER (WHERE a > 0), sum(a) FILTER (WHERE a % 3 = 0), max(t) FILTER (WHERE a > 100), sum(1000 / a) FILTER (WHERE a <> 0), count(DISTINCT a) FILTER (WHERE a < 0) FROM agg_any GROUP BY b$$);
SELECT agg_same($$SELECT t IS NULL, max(a) FILTER (WHERE a > 1000), string_agg(t, ',') FILTER (WHERE false), count(*) FILTER (WHERE b) FROM agg_any GROUP BY 1$$);
-- Aggregates that keep NULL arguments read the kept rows alone too.
SELECT agg_same($$SELECT b, md5((array_agg(a) FILTER (WHERE a % 4 = 0))::text), md5((json_agg(t) FILTER (WHERE a < -100))::text) FROM agg_any GROUP BY b$$);
SELECT agg_same($$SELECT array_agg(a) FILTER (WHERE a % 40 = 0), md5((json_agg(d) FILTER (WHERE a > 140))::text) FROM agg_any$$);
SELECT agg_same($$SELECT count(*), sum(c), sum(s), count(s) FROM (SELECT t, count(*) FILTER (WHERE a > 0) AS c, sum(n) FILTER (WHERE b) AS s FROM agg_any GROUP BY t) AS q$$);
SELECT agg_same($$SELECT b, count(*) FILTER (WHERE a > 0) FROM agg_any GROUP BY b HAVING sum(a) FILTER (WHERE a < 0) < -100$$);
-- Many groups: the table grows and adds chunks, which never move.
CREATE TABLE agg_groups AS
SELECT i % 20000 AS g, 'v' || i AS t, (i * 0.5)::numeric AS n FROM generate_series(1, 80000) AS i;
ANALYZE agg_groups;
SELECT agg_same($$SELECT count(*), max(m), sum(s), max(l) FROM (SELECT g, max(t) AS m, sum(n) AS s, length(string_agg(t, ',')) AS l FROM agg_groups GROUP BY g) AS q$$);
-- The groups a batch makes before its chunk runs out start from the
-- initial value too: a float8 avg's is {0,0,0}, its transition strict.
SELECT agg_same($$SELECT count(*), sum(round(a::numeric, 6)), sum(round(v::numeric, 6)) FROM (SELECT g, avg(n::float8) AS a, var_pop(n::float8) AS v FROM agg_groups GROUP BY g) AS q$$);
-- Rescan builds the groups anew.
SELECT agg_same($$SELECT x, (SELECT max(m) FROM (SELECT g, max(t) AS m FROM agg_groups WHERE g < x GROUP BY g) AS q) FROM generate_series(1, 3) AS x$$);
-- Past hash_mem the table freezes, as the core's does: the rows of the
-- groups it has go on into them, the others to partitions on disk, read
-- back one by one into tables of their own, and split again when one
-- still does not fit; a group's rows stay in their order.
CREATE FUNCTION agg_spill(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    rows boolean := false;
    last int := 0;
    parts int := 0;
BEGIN
    -- TessAgg's partitions: its Batches line comes right before Evictions.
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        rows := rows OR line ~ 'Spilled Rows: [1-9]';
        IF line ~ '^ *Batches: \d+$' THEN
            last := substring(line FROM 'Batches: (\d+)')::int;
        ELSIF line ~ 'Evictions:' THEN
            parts := last;
        END IF;
    END LOOP;
    RETURN format('rows spilled: %s, levels: %s', rows,
                  CASE WHEN parts = 0 THEN 'none' WHEN parts > 32 THEN 'several' ELSE 'one' END);
END
$$;
SET work_mem = '64kB';
SET enable_sort = off;
EXPLAIN (COSTS OFF) SELECT g, max(t) FROM agg_groups GROUP BY g;
SELECT agg_spill($$SELECT g, max(t) FROM agg_groups GROUP BY g$$);
SET work_mem = '1MB';
SELECT agg_spill($$SELECT g, max(t) FROM agg_groups GROUP BY g$$);
SELECT agg_same($$SELECT count(*), max(m), sum(s), max(l), sum(c) FROM (SELECT g, max(t) AS m, sum(n) AS s, length(string_agg(t, ',')) AS l, count(*) AS c FROM agg_groups GROUP BY g) AS q$$);
SET work_mem = '64kB';
SELECT agg_same($$SELECT count(*), max(m), sum(s), max(l), sum(c) FROM (SELECT g, max(t) AS m, sum(n) AS s, length(string_agg(t, ',')) AS l, count(*) AS c FROM agg_groups GROUP BY g) AS q$$);
SELECT agg_same($$SELECT g, string_agg(t, ','), array_agg(n) FROM agg_groups WHERE g % 997 = 0 GROUP BY g$$);
-- An expanded array as a generic aggregate's argument: the rows on disk
-- hold its bytes, flattened, never the pointer of an object freed before
-- they are read back.
SELECT split_part(agg_spill($$SELECT g, max(array_append(ARRAY[n], 0)) FROM agg_groups GROUP BY g$$), ',', 1) AS spill;
SELECT agg_same($$SELECT count(*), md5(string_agg(m::text, ',' ORDER BY g)) FROM (SELECT g, max(array_append(ARRAY[n], 0)) AS m FROM agg_groups GROUP BY g) AS q$$);
-- A NULL key, and the node's own aggregates alongside.
SELECT agg_same($$SELECT count(*), sum(c), max(m), sum(x) FROM (SELECT CASE WHEN g % 100 = 0 THEN NULL ELSE g END AS k, count(*) AS c, max(t) AS m, sum(g) AS x FROM agg_groups GROUP BY 1) AS q$$);
-- Rescan: the partitions of the last scan go.
SELECT agg_same($$SELECT x, (SELECT count(*) FROM (SELECT g, max(t) FROM agg_groups WHERE g % 3 = x GROUP BY g) AS q) FROM generate_series(0, 2) AS x$$);
-- FILTER over rows on disk: a dropped row's arguments go as NULL, never
-- computed. The levels are left out: this grouping's partitions sit near
-- the bound between one level and several, and a server built with
-- assertions, whose memory chunks are larger, crosses it.
SELECT split_part(agg_spill($$SELECT g, count(*) FILTER (WHERE n > 100), max(t) FILTER (WHERE g % 2 = 0), sum(1000 / (g % 5)) FILTER (WHERE g % 5 <> 0) FROM agg_groups GROUP BY g$$), ',', 1) AS spill;
SELECT agg_same($$SELECT count(*), sum(c), max(m), sum(x) FROM (SELECT g, count(*) FILTER (WHERE n > 100) AS c, max(t) FILTER (WHERE g % 2 = 0) AS m, sum(1000 / (g % 5)) FILTER (WHERE g % 5 <> 0) AS x FROM agg_groups GROUP BY g) AS q$$);
RESET enable_sort;
RESET work_mem;
-- With a DISTINCT aggregate the groups keep no partitions: past hash_mem
-- by the planner's estimate the grouping stays with the core.
SET work_mem = '64kB';
EXPLAIN (COSTS OFF) SELECT g, max(t), count(DISTINCT g) FROM agg_groups GROUP BY g;
-- So with pairs that fit: 20 000 pairs of 32 bytes fit hash_mem, 1 MB,
-- but not 20 000 states of array_agg of 8 kB each by the estimate, nor
-- 20 000 states of a float's sum that the node keeps apart.
SET work_mem = '1MB';
SET hash_mem_multiplier = 1;
-- spec: table-memory/Groups past the limit by the estimate
EXPLAIN (COSTS OFF) SELECT g, array_agg(n), count(DISTINCT g) FROM agg_groups GROUP BY g;
SELECT agg_same($$SELECT count(*), sum(c), sum(d) FROM (SELECT g, array_length(array_agg(n), 1) AS c, count(DISTINCT g) AS d FROM agg_groups GROUP BY g) AS q$$);
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT g), sum(g::float8) FROM agg_groups GROUP BY g;
-- The node's own aggregates alone, 64 bytes a group, and HAVING, which
-- lowers the rows the planner expects out but not the groups held: past
-- 1 MB with the core, at 4 MB the node's.
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT g), sum(g), min(g), max(g) FROM agg_groups GROUP BY g HAVING count(DISTINCT g) > 0;
SET work_mem = '4MB';
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT g), sum(g), min(g), max(g) FROM agg_groups GROUP BY g HAVING count(DISTINCT g) > 0;
SELECT agg_same($$SELECT count(*), sum(d), sum(s), min(l), max(h) FROM (SELECT g, count(DISTINCT g) AS d, sum(g) AS s, min(g) AS l, max(g) AS h FROM agg_groups GROUP BY g HAVING count(DISTINCT g) > 0) AS q$$);
RESET hash_mem_multiplier;
RESET work_mem;
DROP TABLE agg_groups;
-- A DISTINCT set of a word past seven eighths of hash_mem takes no new
-- pair: a row whose pair it lacks goes to disk, and each partition is
-- read back into its group once the input is read. The statistics were
-- taken over the first thousand rows, ten values of v, so that the
-- planner thinks the pairs fit; 100 groups, 400 000 pairs in 500 000
-- rows, a set several times hash_mem.
CREATE TABLE agg_dspill (g int, v bigint, w int, s int2, t text) WITH (autovacuum_enabled = off);
-- Whether TessAgg wrote to disk, and pairs among what it wrote.
CREATE FUNCTION agg_pairs(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    disk boolean := false;
    pairs boolean := false;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        disk := disk OR line ~ 'Disk Usage: [1-9]';
        pairs := pairs OR line ~ 'Spilled Pairs: [1-9]';
    END LOOP;
    RETURN format('disk: %s, pairs spilled: %s', disk, pairs);
END $$;
INSERT INTO agg_dspill SELECT i % 100, i % 10, i % 7, i % 9, 't' || i % 3 FROM generate_series(1, 1000) AS i;
ANALYZE agg_dspill;
INSERT INTO agg_dspill
SELECT i % 100, CASE WHEN i % 13 = 0 THEN NULL ELSE (i % 400000)::bigint * 7919 END, i % 50000, i % 1000, 't' || i % 77
FROM generate_series(1, 500000) AS i;
SET work_mem = '4MB';
SET hash_mem_multiplier = 1;
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g;
-- Its partitions, the disk they took and the pairs they hold, and its
-- memory within hash_mem and the 512 kB its level's tail chunks and
-- write buffer take.
-- spec: table-memory/Pairs past the limit
SELECT agg_spill($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$);
SELECT agg_pairs($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$);
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$) <= 4096 + 512 AS within;
SELECT agg_same($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
-- Every aggregate the node takes with DISTINCT, two sets and a FILTER,
-- NULL arguments, a generic aggregate and a sum state beside them, and
-- the extremes, which ignore their DISTINCT and keep no set; at 256 kB a
-- partition read back passes the limit and splits into a level below.
-- spec: table-memory/Aggregates through the spill
SELECT agg_same($$SELECT g, count(DISTINCT v), sum(DISTINCT w), avg(DISTINCT w), min(DISTINCT v), max(DISTINCT v), count(DISTINCT w) FILTER (WHERE s > 500), max(t), sum(s) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
-- The pairs of a money and of a time, words of eight bytes, go to disk
-- as those of a bigint do.
-- spec: table-memory/Pairs of time and money past the limit
SELECT agg_pairs($$SELECT g, count(DISTINCT v::money), count(DISTINCT time '00:00' + v * interval '1 microsecond') FROM agg_dspill GROUP BY g$$);
SELECT agg_same($$SELECT g, count(DISTINCT v::money), count(DISTINCT time '00:00' + v * interval '1 microsecond') FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
SET work_mem = '256kB';
-- A partition of one set past the limit: its first level's 32
-- partitions, and a level below.
-- spec: table-memory/A partition read back past the limit
SELECT agg_spill($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$);
SELECT agg_same($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
SELECT agg_spill($$SELECT g, count(DISTINCT v), sum(DISTINCT w) FROM agg_dspill GROUP BY g$$);
SELECT agg_same($$SELECT g, count(DISTINCT v), sum(DISTINCT w) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
-- A text set, which does not spill, emptied with the others once the
-- input is read.
SELECT agg_same($$SELECT g, count(DISTINCT v), count(DISTINCT t) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
SET work_mem = '4MB';
-- A grouping rescanned, its sets and their machines made anew each
-- time, and a cursor that reads a few groups: every level is read back
-- before the first group goes out.
SELECT agg_same($$SELECT x, (SELECT n FROM (SELECT g, count(DISTINCT v) AS n FROM agg_dspill WHERE g % 3 = x GROUP BY g) AS q ORDER BY n LIMIT 1) FROM generate_series(0, 2) AS x$$);
BEGIN;
DECLARE agg_cursor CURSOR FOR SELECT count(DISTINCT v) > 3000 FROM agg_dspill GROUP BY g;
FETCH 2 FROM agg_cursor;
CLOSE agg_cursor;
COMMIT;
-- Groups that come after the sets froze, their rows in the order of the
-- key: they go on into the table, their pairs to disk.
CREATE TABLE agg_dlate (g int, v bigint) WITH (autovacuum_enabled = off);
INSERT INTO agg_dlate SELECT i % 100, i % 10 FROM generate_series(1, 1000) AS i;
ANALYZE agg_dlate;
INSERT INTO agg_dlate SELECT i / 5000, i FROM generate_series(1, 500000) AS i;
SELECT agg_spill($$SELECT g, count(DISTINCT v), sum(v) FROM agg_dlate GROUP BY g$$);
SELECT agg_same($$SELECT g, count(DISTINCT v), sum(v) FROM agg_dlate GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
-- Groups that alone pass seven eighths of hash_mem, 50 000 of them where
-- the statistics say 100: the sets read back grow rather than freeze
-- again, level after level.
TRUNCATE agg_dlate;
INSERT INTO agg_dlate SELECT i % 100, i % 10 FROM generate_series(1, 1000) AS i;
ANALYZE agg_dlate;
INSERT INTO agg_dlate SELECT i % 50000, i % 300000 FROM generate_series(1, 600000) AS i;
SET work_mem = '1MB';
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT v) FROM agg_dlate GROUP BY g;
SELECT agg_spill($$SELECT g, count(DISTINCT v) FROM agg_dlate GROUP BY g$$);
SELECT agg_same($$SELECT count(*), sum(n), max(n) FROM (SELECT g, count(DISTINCT v) AS n FROM agg_dlate GROUP BY g) AS q$$);
-- The planner gives the node a grouping whose pairs do not fit by its
-- estimate, with GROUP BY, words for arguments and groups within half of
-- hash_mem: agg_dspill's statistics taken anew hold its 400 000 pairs.
ANALYZE agg_dspill;
SET work_mem = '4MB';
-- spec: table-memory/Pairs past the limit by the estimate
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g;
SELECT agg_pairs($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$);
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$) <= 4096 + 512 AS within;
SELECT agg_same($$SELECT g, count(DISTINCT v) FROM agg_dspill GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
-- 40 000 groups by the estimate, 2.1 MB with their index, within half
-- of 5 MB, in the order of the key, so that most come after the set
-- froze: the set keeps their room and the node stays within 5 MB and
-- the 512 kB of its level, while the same rows under statistics that
-- keep no room for them, the planner thinking the pairs fit, take more.
SET work_mem = '5MB';
CREATE TABLE agg_dorder AS SELECT i / 10 AS g, i::bigint AS v FROM generate_series(0, 399999) AS i;
ANALYZE agg_dorder;
CREATE TABLE agg_dorder_stale (g int, v bigint) WITH (autovacuum_enabled = off);
INSERT INTO agg_dorder_stale SELECT i % 100, i % 10 FROM generate_series(1, 1000) AS i;
ANALYZE agg_dorder_stale;
INSERT INTO agg_dorder_stale SELECT i / 10, i FROM generate_series(0, 399999) AS i;
SELECT agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dorder GROUP BY g$$) <= 5120 + 512 AS within,
       agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dorder_stale GROUP BY g$$) >
       agg_memory($$SELECT g, count(DISTINCT v) FROM agg_dorder GROUP BY g$$) AS without_room_more;
SELECT agg_same($$SELECT g, count(DISTINCT v) FROM agg_dorder GROUP BY g$$) NOT LIKE 'MISMATCH%' AS same;
DROP TABLE agg_dorder, agg_dorder_stale;
-- 60 000 groups, 2.9 MB with their index, past half of hash_mem by the
-- estimate: the core.
CREATE TABLE agg_dhalf AS SELECT i % 60000 AS g, i::bigint AS v FROM generate_series(1, 500000) AS i;
ANALYZE agg_dhalf;
-- spec: table-memory/Groups past half the limit
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT v) FROM agg_dhalf GROUP BY g;
-- At 6 MB their 2.9 MB are within half of it: the node's.
SET work_mem = '6MB';
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT v) FROM agg_dhalf GROUP BY g;
-- 6000^5 groups by the estimate, twice them past any power of two a
-- word holds: the planner counts their index in floating point and
-- refuses them; only planned.
CREATE TABLE agg_dhuge AS SELECT i AS k FROM generate_series(1, 6000) AS i;
ANALYZE agg_dhuge;
DO $$ BEGIN EXECUTE 'EXPLAIN SELECT a.k, b.k, c.k, d.k, e.k, count(DISTINCT a.k) FROM agg_dhuge a, agg_dhuge b, agg_dhuge c, agg_dhuge d, agg_dhuge e GROUP BY 1, 2, 3, 4, 5'; END $$;
DROP TABLE agg_dhuge;
-- Two sets of text, each within hash_mem by the estimate and past it
-- together: the core, since such a set does not spill.
CREATE TABLE agg_dtext AS SELECT i % 100 AS g, 't' || i % 10000 AS t, 'u' || i % 10000 AS u FROM generate_series(1, 100000) AS i;
ANALYZE agg_dtext;
SET work_mem = '1536kB';
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT t) FROM agg_dtext GROUP BY g;
-- spec: table-memory/Text sets past the limit together
EXPLAIN (COSTS OFF) SELECT g, count(DISTINCT t), count(DISTINCT u) FROM agg_dtext GROUP BY g;
-- Groups the planner thinks 13 000 by two keys equal to each other, a
-- tenth of the rows, 752 kB with their index, three quarters of
-- hash_mem, while they are 550, and pairs that fit: no estimate of the
-- groups weighs on the set, which stays in memory.
CREATE TABLE agg_dthought AS
SELECT p % 550 AS a, p % 550 AS b, p::bigint AS v
FROM generate_series(0, 129999) AS i, LATERAL (SELECT i % 10000 AS p) AS q;
ANALYZE agg_dthought;
SET work_mem = '1MB';
-- spec: table-memory/Groups thought more than they are
EXPLAIN (COSTS OFF) SELECT a, b, count(DISTINCT v) FROM agg_dthought GROUP BY a, b;
SELECT agg_spill($$SELECT a, b, count(DISTINCT v) FROM agg_dthought GROUP BY a, b$$);
SELECT agg_same($$SELECT a, b, count(DISTINCT v) FROM agg_dthought GROUP BY a, b$$) NOT LIKE 'MISMATCH%' AS same;
DROP TABLE agg_dhalf, agg_dtext, agg_dthought;
RESET work_mem;
RESET hash_mem_multiplier;
DROP TABLE agg_dspill, agg_dlate;
DROP FUNCTION agg_pairs(text);
-- In a parallel plan: each participant's partial state, the core's
-- serialized where the state is internal and the node does not fold it
-- (the node's own format for numeric sums), for the node's final
-- aggregation.
CREATE TABLE agg_any_big AS
SELECT i AS a, (i * 1.5)::numeric AS n, 't' || i AS t FROM generate_series(1, 200000) AS i;
ANALYZE agg_any_big;
SET max_parallel_workers_per_gather = 2;
SET parallel_setup_cost = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SET parallel_tuple_cost = 0;
EXPLAIN (COSTS OFF) SELECT max(t), sum(n), avg(n), string_agg(t, ',') IS NOT NULL FROM agg_any_big;
SELECT agg_same($$SELECT max(t), sum(n), avg(n), length(string_agg(t, ',')), array_length(array_agg(a), 1) FROM agg_any_big$$);
EXPLAIN (COSTS OFF) SELECT count(*) FILTER (WHERE a % 3 = 0), sum(n) FILTER (WHERE a > 1000) FROM agg_any_big;
SELECT agg_same($$SELECT count(*) FILTER (WHERE a % 3 = 0), sum(n) FILTER (WHERE a > 1000), max(t) FILTER (WHERE a < 500), sum(a) FILTER (WHERE t LIKE '%7') FROM agg_any_big$$);
RESET max_parallel_workers_per_gather;
RESET parallel_setup_cost;
RESET tessera.scan_parallel_setup_cost;
RESET tessera.scan_worker_page_cost;
RESET parallel_tuple_cost;
DROP TABLE agg_any, agg_any_big;


-- sum and avg of numeric, bigint, integer and smallint, min and max of
-- numeric, folded by the node itself: the decimals' sum (numeric values of
-- at most 18 digits read from their stored form, integers of any size) in
-- int128 at the largest scale met, the rest (NaN, infinities, longer
-- values, sums past 10^36) in a numeric sum; the value as the core's
-- final functions make it, the scale of a sum the largest of its values';
-- min and max keep the last of equal extremes, as the core's do (1.0 or
-- 1.00). With and without GROUP BY, FILTER, DISTINCT, rows past hash_mem,
-- workers.
CREATE TABLE agg_fast (id int, g int, n numeric(15, 2), u numeric, b bigint, i4 int, s int2);
INSERT INTO agg_fast
SELECT i, i % 5,
       CASE WHEN i % 41 = 0 THEN NULL WHEN i % 97 = 0 THEN 'NaN'
            ELSE ((i * 7919) % 2000000 - 1000000) / 100.0 END,
       CASE WHEN i % 43 = 0 THEN NULL WHEN i % 89 = 0 THEN 'Infinity' WHEN i % 83 = 0 THEN '-Infinity'
            WHEN i % 7 = 0 THEN (i / 7.0)::numeric WHEN i % 11 = 0 THEN i::numeric * 12345678901234567890
            WHEN i % 13 = 0 THEN 1.0 WHEN i % 17 = 0 THEN 1.00 ELSE (i % 1000) / 10.0 END,
       CASE WHEN i % 37 = 0 THEN NULL ELSE 9223372036854775807 - i * 1000 END,
       CASE WHEN i % 31 = 0 THEN NULL ELSE i * 7919 % 100000 - 50000 END,
       CASE WHEN i % 29 = 0 THEN NULL ELSE (i % 60000 - 30000)::int2 END
FROM generate_series(1, 5000) AS i;
ANALYZE agg_fast;
EXPLAIN (COSTS OFF) SELECT g, sum(n), avg(n), min(n), max(n), sum(b), avg(i4), avg(s), sum(s) FROM agg_fast GROUP BY g;
SELECT agg_same($$SELECT g, sum(n), avg(n), min(n), max(n) FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT g, sum(u), avg(u), min(u), max(u) FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT g, sum(b), avg(b), avg(i4), avg(s), sum(s) FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT sum(n), avg(n), min(n), max(n), sum(u), avg(u), min(u), max(u), sum(b), avg(b), avg(i4), avg(s), sum(s) FROM agg_fast$$);
SELECT agg_same($$SELECT g, max(u) FILTER (WHERE u < 2), min(u) FILTER (WHERE u > 0.5 AND u < 2), sum(n) FILTER (WHERE n <> 'NaN'), avg(u) FILTER (WHERE u < 'Infinity' AND u > '-Infinity') FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT g, sum(DISTINCT b), avg(DISTINCT i4 % 100), sum(DISTINCT s % 10) FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT id % 1000, sum(n), avg(u), max(u), sum(b) FROM agg_fast WHERE id % 1000 IN (0, 13, 17, 26, 34) GROUP BY 1$$);
-- One aggregate a column: the aggregate reads its decimals itself, a
-- batch's sum by the kernels and a batch's extreme in one pass without
-- groups (a batch with NaN or a longer value row by row), each decimal
-- straight into its group's state with them; equal extremes of 1.0 and
-- 1.00 keep the last, across batches too.
SELECT agg_same($$SELECT sum(n) FROM agg_fast WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT sum(n) FROM agg_fast$$);
SELECT agg_same($$SELECT avg(u) FROM agg_fast WHERE u < 'Infinity' AND u > '-Infinity'$$);
SELECT agg_same($$SELECT max(n) FROM agg_fast$$);
SELECT agg_same($$SELECT min(n) FROM agg_fast$$);
SELECT agg_same($$SELECT max(u) FROM agg_fast WHERE u <= 1$$);
SELECT agg_same($$SELECT min(u) FROM agg_fast WHERE u >= 1$$);
SELECT agg_same($$SELECT g, sum(u) FROM agg_fast GROUP BY g$$);
SELECT agg_same($$SELECT g, avg(n) FROM agg_fast WHERE n <> 'NaN' GROUP BY g$$);
SELECT agg_same($$SELECT g, max(u) FROM agg_fast WHERE u <= 1 GROUP BY g$$);
SELECT agg_same($$SELECT g, min(n) FROM agg_fast GROUP BY g$$);
-- A sum at scale 0 of 2 * 10^20 that a value of scale 18 would take past
-- int128: to the numeric rest first; NaN and infinities in a group.
CREATE TABLE agg_bound (k int, v numeric);
INSERT INTO agg_bound SELECT 1, 999999999999999999 FROM generate_series(1, 200);
INSERT INTO agg_bound VALUES (1, 0.000000000000000001), (1, 999999999999999999), (2, 0.5), (2, 'NaN'),
    (3, 'Infinity'), (3, '-Infinity'), (4, 'Infinity'), (4, 2.25);
-- A sum at scale 18 whose next values of scale 0 would pass 10^36: each
-- to the numeric rest, the batch's sum by the kernels too; equal extremes
-- of two scales in one batch, the last kept.
INSERT INTO agg_bound VALUES (5, 0.000000000000000001);
INSERT INTO agg_bound SELECT 5, 999999999999999999 FROM generate_series(1, 200);
INSERT INTO agg_bound VALUES (6, 1.0), (6, 1.00), (6, 0.5), (6, -1.00), (6, -1.0);
SELECT agg_same($$SELECT k, sum(v), avg(v), min(v), max(v) FROM agg_bound GROUP BY k$$);
SELECT agg_same($$SELECT sum(v), avg(v) FROM agg_bound WHERE k = 1$$);
SELECT agg_same($$SELECT sum(v) FROM agg_bound WHERE k = 5$$);
SELECT agg_same($$SELECT max(v) FROM agg_bound WHERE k = 6$$);
SELECT agg_same($$SELECT min(v) FROM agg_bound WHERE k = 6$$);
-- A decimal and a longer form of its value (a scale past 18, which the
-- kernels do not read), in both orders, with and without groups: the
-- last of equal extremes kept, whichever form it has.
INSERT INTO agg_bound VALUES (9, 1.0), (9, 1.0000000000000000000), (9, 0.5),
    (10, 1.0000000000000000000), (10, 1.0), (10, 2.0000000000000000000), (10, 2.00);
SELECT agg_same($$SELECT k, min(v), max(v) FROM agg_bound WHERE k IN (9, 10) GROUP BY k$$);
SELECT agg_same($$SELECT max(v) FROM agg_bound WHERE k = 9$$);
SELECT agg_same($$SELECT max(v) FROM agg_bound WHERE k = 10 AND v < 1.5$$);
SELECT agg_same($$SELECT max(v), min(v) FROM agg_bound WHERE k = 10$$);
SELECT agg_same($$SELECT min(v) FROM agg_bound WHERE k = 9 AND v > 0.75$$);
-- A value not read in place, stored compressed: to the rest, its scale
-- the sum's too.
ALTER TABLE agg_bound ALTER COLUMN v SET STORAGE MAIN;
INSERT INTO agg_bound VALUES (7, 10::numeric ^ 12000 + 0.125), (7, 1.5), (7, -(10::numeric ^ 12000)),
    (8, 2.5), (8, 10::numeric ^ 12000 + 0.125);
SELECT k, pg_column_compression(v) IS NOT NULL AS compressed FROM agg_bound WHERE k = 7 ORDER BY v;
SELECT agg_same($$SELECT k, sum(v), avg(v) FROM agg_bound WHERE k = 7 GROUP BY k$$);
SELECT agg_same($$SELECT k, sum(v) - 10::numeric ^ 12000, avg(v) * 2 - 10::numeric ^ 12000 FROM agg_bound WHERE k = 8 GROUP BY k$$);
DROP TABLE agg_bound;
SELECT agg_same($$SELECT g, sum(v), avg(v) FROM (SELECT g, u * 1000000000000000000 AS v FROM agg_fast WHERE u < 1e6) AS t GROUP BY g$$);
-- bigint values at the edges of int8, of 19 digits and of 18, which the
-- integer sums take: without groups, by three groups whose rows a word
-- adds up by group, and by 100 groups whose keys follow one another, so
-- that most of a word's rows go to their records one by one.
CREATE TABLE agg_edges (id int, g int, b bigint);
INSERT INTO agg_edges
SELECT i, i % 3,
       CASE i % 5 WHEN 0 THEN -9223372036854775808 WHEN 1 THEN 9223372036854775807
                  WHEN 2 THEN -1000000000000000000 WHEN 3 THEN 999999999999999999 END
FROM generate_series(1, 3000) AS i;
ANALYZE agg_edges;
EXPLAIN (COSTS OFF) SELECT g, sum(b), avg(b) FROM agg_edges GROUP BY g;
SELECT agg_same($$SELECT sum(b), avg(b), count(b) FROM agg_edges$$);
SELECT agg_same($$SELECT g, sum(b), avg(b) FROM agg_edges GROUP BY g$$);
SELECT agg_same($$SELECT count(*), sum(s), min(s), max(v) FROM (SELECT id % 100 AS k, sum(b) AS s, avg(b) AS v FROM agg_edges GROUP BY 1) AS t$$);
-- Past hash_mem: the rows of new groups to disk and back.
SET work_mem = '64kB';
SELECT agg_same($$SELECT count(*), sum(x), sum(y) FROM (SELECT id, sum(n) AS x, max(u) AS y FROM agg_fast GROUP BY id) AS t$$);
-- Groups whose states hold a rest (longer values), NaN and infinities,
-- and bigint sums of 19 digits, their rows to disk and back.
SELECT agg_same($$SELECT count(*), sum(x), sum(y), sum(z) FROM (SELECT id % 2000 AS k, sum(u) AS x, avg(u) AS y, avg(b) AS z FROM agg_fast GROUP BY id % 2000) AS t WHERE x NOT IN ('NaN', 'Infinity', '-Infinity')$$);
SELECT agg_same($$SELECT x, count(*) FROM (SELECT id % 2000 AS k, sum(u) AS x FROM agg_fast GROUP BY id % 2000) AS t WHERE x IN ('NaN', 'Infinity', '-Infinity') GROUP BY x$$);
-- bigint sums at the edges of int8 by 3000 groups, their rows to disk
-- and back.
SELECT agg_spill($$SELECT id, sum(b), avg(b) FROM agg_edges GROUP BY id$$);
SELECT agg_same($$SELECT count(*), sum(s), min(s), max(v) FROM (SELECT id AS k, sum(b) AS s, avg(b) AS v FROM agg_edges GROUP BY 1) AS t$$);
RESET work_mem;
-- With workers, a partial aggregate the node folds itself too: numeric and
-- bigint sums in the node's own format, extremes as the core's values.
SET max_parallel_workers_per_gather = 2;
SET parallel_setup_cost = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
EXPLAIN (COSTS OFF) SELECT sum(n), avg(b), max(u) FROM agg_fast;
SELECT agg_same($$SELECT sum(n), avg(b), max(u), min(n) FROM agg_fast$$);
-- Partial states with a rest of longer values, not NaN, which the final
-- aggregation merges by the core's means.
SELECT agg_same($$SELECT sum(u), avg(u) FROM agg_fast WHERE u > '-Infinity' AND u < 'Infinity'$$);
-- sum and avg of smallint, with and without groups.
SELECT agg_same($$SELECT sum(s), avg(s) FROM agg_fast$$);
SELECT agg_same($$SELECT g, sum(s), avg(s), sum(b) FROM agg_fast GROUP BY g$$);
-- Partial sums of bigint at the edges of int8, merged in the words.
EXPLAIN (COSTS OFF) SELECT sum(b), avg(b) FROM agg_edges;
SELECT agg_same($$SELECT sum(b), avg(b) FROM agg_edges$$);
RESET max_parallel_workers_per_gather;
RESET parallel_setup_cost;
RESET tessera.scan_parallel_setup_cost;
RESET tessera.scan_worker_page_cost;
RESET parallel_tuple_cost;
RESET min_parallel_table_scan_size;
DROP TABLE agg_fast, agg_edges;
-- Sum states cost as the node's own aggregates do, a quarter of the
-- core's transition cost and five words of a record: with two workers at
-- the default costs and without TessGather (whose absence leaves sum
-- states no parallel stack of the node's), the node's grouping of a
-- million rows costs less than the core's parallel plan, which took it
-- while they cost as the core's own. With TessGather the node's parallel
-- stack takes it (see the parallel suite).
CREATE TABLE agg_sums AS
SELECT i % 5 AS g, (((i::bigint * 7919) % 2000000 - 1000000) / 100.0)::numeric(15, 2) AS n,
       i::bigint * 1000 AS b, i AS i4
FROM generate_series(1, 1000000) AS i;
ANALYZE agg_sums;
SET max_parallel_workers_per_gather = 2;
SET tessera.batch_gather = off;
EXPLAIN (COSTS OFF) SELECT g, sum(n), avg(n), sum(b), avg(i4) FROM agg_sums GROUP BY g;
RESET tessera.batch_gather;
EXPLAIN (COSTS OFF) SELECT g, sum(n), avg(n), sum(b), avg(i4) FROM agg_sums GROUP BY g;
SELECT agg_same($$SELECT g, sum(n), avg(n), sum(b), avg(i4) FROM agg_sums GROUP BY g$$);
RESET max_parallel_workers_per_gather;
DROP TABLE agg_sums;
-- sum, avg, min and max of float8 and float4, in the rows' order as the
-- core's functions: the sum from the first value (-0 stays), float4's
-- in float4, avg by float8_accum's sums, whose overflow fails as the
-- core's; NaN, infinities, ties of 0 and -0 kept as the core keeps them.
CREATE TABLE agg_float (id int, g int, f8 float8, f4 float4);
INSERT INTO agg_float
SELECT i, i % 5,
       CASE WHEN i % 41 = 0 THEN NULL WHEN i % 97 = 0 THEN 'NaN' WHEN i % 89 = 0 THEN 'Infinity'
            WHEN i % 83 = 0 THEN '-Infinity' WHEN i % 13 = 0 THEN '-0' WHEN i % 17 = 0 THEN '0'
            ELSE ((i * 7919) % 2000000 - 1000000) / 7.0 END,
       CASE WHEN i % 43 = 0 THEN NULL WHEN i % 101 = 0 THEN 'NaN' WHEN i % 19 = 0 THEN '-0'
            ELSE ((i * 104729) % 200000 - 100000) / 3.0 END
FROM generate_series(1, 5000) AS i;
INSERT INTO agg_float VALUES (6001, 10, '-0', '-0'), (6002, 11, 1e308, 3e38), (6003, 11, 1e308, 3e38),
    (6004, 12, 1e200, 1), (6005, 12, -1e200, 2), (6006, 13, 0, 0), (6007, 13, '-0', '-0');
ANALYZE agg_float;
EXPLAIN (COSTS OFF) SELECT g, sum(f8), avg(f8), min(f8), max(f8), sum(f4), avg(f4), min(f4), max(f4) FROM agg_float GROUP BY g;
SELECT agg_same($$SELECT g, sum(f8), avg(f8), min(f8), max(f8), sum(f4), avg(f4), min(f4), max(f4) FROM agg_float WHERE id < 6002 OR id > 6005 GROUP BY g$$);
SELECT agg_same($$SELECT sum(f8), avg(f8), min(f8), max(f8), sum(f4), avg(f4), min(f4), max(f4) FROM agg_float WHERE id < 6000$$);
SELECT agg_same($$SELECT g, sum(f8) FILTER (WHERE f8 < 'Infinity' AND f8 > '-Infinity'), avg(f4) FILTER (WHERE f4 <> 'NaN'), max(f8) FILTER (WHERE f8 < 1000) FROM agg_float WHERE id < 6000 GROUP BY g$$);
SELECT agg_same($$SELECT g, sum(f4), max(f8), min(f4) FROM agg_float WHERE id IN (6001, 6006, 6007) GROUP BY g$$);
\set VERBOSITY terse
SELECT sum(f8) FROM agg_float WHERE g = 11;
SELECT avg(f8) FROM agg_float WHERE g = 12;
SELECT sum(f4) FROM agg_float WHERE g = 11;
SET tessera.enable = off;
SELECT sum(f8) FROM agg_float WHERE g = 11;
SELECT avg(f8) FROM agg_float WHERE g = 12;
SELECT sum(f4) FROM agg_float WHERE g = 11;
RESET tessera.enable;
\set VERBOSITY default
DROP TABLE agg_float;

-- An aggregate whose transition is a C function of a loadable library may
-- ask its call context for its Aggref, which the node's stand-in has not:
-- the core's aggregate computes it. One of a function in SQL is the node's.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set function_test :libdir '/tessera_function_test' :dlsuffix
CREATE FUNCTION agg_c_add(bigint, integer) RETURNS bigint
AS :'function_test', 'tessera_test_int8_add_int4'
LANGUAGE C STRICT;
CREATE AGGREGATE agg_c_sum(integer) (SFUNC = agg_c_add, STYPE = bigint, INITCOND = '0');
CREATE FUNCTION agg_sql_add(bigint, integer) RETURNS bigint
LANGUAGE SQL STRICT AS 'SELECT $1 + $2';
CREATE AGGREGATE agg_sql_sum(integer) (SFUNC = agg_sql_add, STYPE = bigint, INITCOND = '0');
EXPLAIN (COSTS OFF) SELECT agg_c_sum(a) FROM agg_t;
EXPLAIN (COSTS OFF) SELECT b, agg_c_sum(a) FROM agg_t GROUP BY b;
EXPLAIN (COSTS OFF) SELECT agg_sql_sum(a) FROM agg_t;
SELECT agg_same($$SELECT agg_c_sum(a), agg_sql_sum(a), sum(a) FROM agg_t$$);
DROP AGGREGATE agg_c_sum(integer);
DROP AGGREGATE agg_sql_sum(integer);
DROP FUNCTION agg_c_add(bigint, integer);
DROP FUNCTION agg_sql_add(bigint, integer);

-- A path's start costs no more than its whole: the share of the core's
-- cost takes both alike (an aggregate without GROUP BY starts with nearly
-- all of its cost), in every node of the plan.
CREATE FUNCTION agg_costs_ordered(query text) RETURNS boolean
LANGUAGE plpgsql AS $$
DECLARE
    plan jsonb;
BEGIN
    EXECUTE 'EXPLAIN (FORMAT JSON) ' || query INTO plan;
    RETURN NOT EXISTS (
        SELECT 1 FROM jsonb_path_query(plan, 'strict $.**') AS node
        WHERE jsonb_typeof(node) = 'object' AND node ? 'Startup Cost'
          AND (node ->> 'Startup Cost')::numeric > (node ->> 'Total Cost')::numeric);
END $$;
SELECT agg_costs_ordered($$SELECT count(*), sum(a), max(c) FROM agg_t$$) AS plain,
       agg_costs_ordered($$SELECT b, count(*), sum(a) FROM agg_t GROUP BY b$$) AS grouped,
       agg_costs_ordered($$SELECT count(*) FROM agg_t WHERE a > 10$$) AS filtered;
DROP FUNCTION agg_costs_ordered(text);

-- Past the caches, of more than 43 690 values, a key dictionary asks each
-- row's bucket of memory first and keeps the hash it computed there for
-- the lookup: of 70 000 values of text, each two or three times, NULL in
-- every seventh row, the rows a filter leaves, a sparse mask, hold some
-- 60 000, the dictionary grown from the size of an estimate without
-- statistics; grouped, and their distinct count with no grouping: the
-- core's.
SET work_mem = '64MB';
CREATE TABLE agg_past WITH (autovacuum_enabled = off) AS
SELECT i, CASE WHEN i % 7 = 0 THEN NULL ELSE 'w' || (i % 70000) END AS s
FROM generate_series(1, 150000) AS i;
EXPLAIN (COSTS OFF) SELECT s, count(*) FROM agg_past WHERE i % 3 <> 0 GROUP BY s;
SELECT agg_same($$SELECT count(*), sum(c), md5(string_agg(s || ':' || c, ',' ORDER BY s))
                  FROM (SELECT s, count(*) AS c FROM agg_past WHERE i % 3 <> 0 GROUP BY s) AS q$$);
SELECT agg_same($$SELECT count(DISTINCT s) FROM agg_past WHERE i % 3 <> 0$$);
DROP TABLE agg_past;
RESET work_mem;

-- Aggregates folded from shared states: the aggregates of one expression e
-- under constants keep the sum and the count of e, from which each is
-- derived. Whether TessAgg computes a query, how many aggregates it
-- derives, and whether its groups, its rows or its DISTINCT pairs went
-- past hash_mem.
CREATE FUNCTION agg_folded(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    node text := 'core';
    folded int := 0;
    spilled bool := false;
    rows_spilled bool := false;
    pairs_spilled bool := false;
    inside bool := false;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        -- The node's own lines, up to its child's.
        inside := line ~ 'Custom Scan \(TessAgg\)' OR (inside AND line !~ '->');
        IF inside THEN
            node := 'TessAgg';
        END IF;
        folded := coalesce(substring(line FROM 'Folded Aggregates: (\d+)')::int, folded);
        spilled := spilled OR (inside AND line ~ '^\s*Batches: ');
        rows_spilled := rows_spilled OR (inside AND line ~ 'Spilled Rows: ');
        pairs_spilled := pairs_spilled OR (inside AND line ~ 'Spilled Pairs: ');
    END LOOP;
    RETURN format('%s, %s folded%s%s%s', node, folded, CASE WHEN spilled THEN ', spilled' ELSE '' END,
                  CASE WHEN rows_spilled THEN ' rows' ELSE '' END,
                  CASE WHEN pairs_spilled THEN ', pairs spilled' ELSE '' END);
END $$;
-- An error with Tessera and with the core's hashed aggregation, which reads
-- every row before a group goes out, and the aggregates the node folds.
CREATE FUNCTION agg_error(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    folded int := 0;
    with_tessera text := 'no error';
    without_tessera text := 'no error';
BEGIN
    PERFORM set_config('tessera.enable', 'on', true);
    FOR line IN EXECUTE 'EXPLAIN (VERBOSE, COSTS OFF) ' || query LOOP
        folded := coalesce(substring(line FROM 'Folded Aggregates: (\d+)')::int, folded);
    END LOOP;
    BEGIN
        EXECUTE query;
    EXCEPTION WHEN OTHERS THEN
        with_tessera := SQLSTATE || ' ' || SQLERRM;
    END;
    PERFORM set_config('tessera.enable', 'off', true);
    PERFORM set_config('enable_sort', 'off', true);
    BEGIN
        EXECUTE query;
    EXCEPTION WHEN OTHERS THEN
        without_tessera := SQLSTATE || ' ' || SQLERRM;
    END;
    RETURN format('%s folded; on: %s; off: %s', folded, with_tessera, without_tessera);
END $$;
-- A smallint, an integer and a bigint with their extremes, a numeric of a
-- declared precision with NaN, a numeric of none, NULLs among them all,
-- seven groups.
CREATE TABLE agg_fold WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 11 = 0 THEN NULL WHEN g = 1 THEN 32767 WHEN g = 2 THEN -32768
            ELSE g * 7919 % 65536 - 32768 END::smallint AS s,
       CASE WHEN g % 13 = 0 THEN NULL WHEN g = 3 THEN 2147483647 WHEN g = 4 THEN -2147483648
            ELSE g * 104729 % 2000000 - 1000000 END AS i,
       CASE WHEN g % 17 = 0 THEN NULL WHEN g = 5 THEN 9223372036854775807
            WHEN g = 6 THEN -9223372036854775808
            ELSE (g * 104729 % 2000000 - 1000000)::bigint * 3037000493 END AS b,
       CASE WHEN g % 19 = 0 THEN NULL WHEN g % 23 = 0 THEN 'NaN'
            ELSE (g * 7919 % 2000003 - 1000001) / 100.0 END::numeric(12,2) AS n,
       CASE WHEN g % 19 = 0 THEN NULL ELSE g / 8.0 END::numeric AS u,
       CASE WHEN g % 31 = 0 THEN NULL ELSE g % 50 - 20 END::smallint AS r,
       g % 7 AS k
FROM generate_series(1, 3000) AS g;
-- spec: aggregate/Ninety sums of one column
SELECT format('SELECT %s FROM agg_fold',
              string_agg(CASE k WHEN 0 THEN 'sum(s)' ELSE format('sum(s + %s)', k) END, ', '
                         ORDER BY k)) AS ninety
FROM generate_series(0, 89) AS k \gset
SELECT agg_folded(:'ninety');
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'ninety'));
SELECT agg_same(format('SELECT md5(q::text) FROM (%s GROUP BY k) AS q', :'ninety'));
-- spec: aggregate/The count shown
EXPLAIN (VERBOSE, COSTS OFF) SELECT sum(i), sum(i + 1), avg(i * 2), count(i - 3), sum(s) FROM agg_fold;
-- spec: aggregate/Every aggregate, type and step
-- The steps of a smallint: a constant on either side, products, nested
-- forms and a cast to bigint; sum and avg of each, count of some, with
-- their types, as the core gives them; then those of an integer, a
-- bigint and a numeric, min and max, groups, FILTER, no rows and groups
-- past hash_mem.
SELECT agg_folded($$SELECT sum(s), sum(s + 1), sum(1 + s), sum(s - 7), sum(7 - s), sum(s * 3), sum(-3 * s),
                    sum((s + 1) * 2 - 7), sum(s::bigint * 100000 + 1), avg(s), avg(s + 1), avg(7 - s * 2),
                    avg(s::bigint * -3), count(s + 1), count(s) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(s), sum(s + 1), sum(1 + s), sum(s - 7), sum(7 - s), sum(s * 3), sum(-3 * s),
                  sum((s + 1) * 2 - 7), sum(s::bigint * 100000 + 1), avg(s), avg(s + 1), avg(7 - s * 2),
                  avg(s::bigint * -3), count(s + 1), count(s),
                  pg_typeof(sum(s + 1)), pg_typeof(sum(s::bigint * 100000 + 1)), pg_typeof(avg(s + 1)),
                  pg_typeof(avg(s::bigint * -3)), pg_typeof(count(s + 1)) FROM agg_fold$$);
-- Steps of smallint, integer and bigint that can pass their types, over
-- the rows whose values they hold: the node checks the extremes.
SELECT agg_folded($$SELECT sum(s), sum(s + 1::smallint), sum(-s), avg(s * 2::smallint) FROM agg_fold WHERE s BETWEEN -16000 AND 16000$$);
SELECT agg_same($$SELECT sum(s), sum(s + 1::smallint), sum(-s), avg(s * 2::smallint),
                  pg_typeof(sum(s + 1::smallint)) FROM agg_fold WHERE s BETWEEN -16000 AND 16000$$);
SELECT agg_folded($$SELECT sum(i), sum(i + 1), sum(1 - i), sum(i * 2), avg(-i), avg(i * 3 - 7), count(i - 1),
                    sum((i + 1)::bigint * 2) FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_same($$SELECT sum(i), sum(i + 1), sum(1 - i), sum(i * 2), avg(-i), avg(i * 3 - 7), count(i - 1),
                  sum((i + 1)::bigint * 2), pg_typeof(sum(i + 1)), pg_typeof(avg(-i))
                  FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_folded($$SELECT sum(b), sum(b + 1), sum(1 - b), sum(b * 3), avg(b), avg(-b), avg(b * 2 + 5), count(b - 1)
                    FROM agg_fold WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000$$);
SELECT agg_same($$SELECT sum(b), sum(b + 1), sum(1 - b), sum(b * 3), avg(b), avg(-b), avg(b * 2 + 5), count(b - 1),
                  pg_typeof(sum(b + 1)), pg_typeof(avg(-b)), pg_typeof(count(b - 1))
                  FROM agg_fold WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000$$);
-- An integer cast to bigint, whose steps cannot pass a bigint.
SELECT agg_folded($$SELECT sum(i), avg(i), count(i), sum(i::bigint + 5), sum(i::bigint * 1000003),
                    sum(5 - i::bigint), sum(-(i::bigint)), avg(i::bigint - 1), avg(i::bigint * -7),
                    count(i::bigint) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(i), avg(i), count(i), sum(i::bigint + 5), sum(i::bigint * 1000003),
                  sum(5 - i::bigint), sum(-(i::bigint)), avg(i::bigint - 1), avg(i::bigint * -7),
                  count(i::bigint) FROM agg_fold$$);
-- min and max: the form at the least e, or at the greatest where its
-- factor is negative, a constant where it is 0, beside sums of the same e.
SELECT agg_folded($$SELECT min(s), max(s), min(s + 1), max(s + 1), min(-3 * s), max(-3 * s), min(7 - s),
                    max(s::bigint * 100000), min(s * 0 + 5), max(s + 1::smallint), sum(s + 2)
                    FROM agg_fold WHERE s BETWEEN -32000 AND 32000$$);
SELECT agg_same($$SELECT min(s), max(s), min(s + 1), max(s + 1), min(-3 * s), max(-3 * s), min(7 - s),
                  max(s::bigint * 100000), min(s * 0 + 5), max(s + 1::smallint), sum(s + 2),
                  pg_typeof(min(s + 1)), pg_typeof(max(s + 1::smallint)), pg_typeof(max(s::bigint * 100000))
                  FROM agg_fold WHERE s BETWEEN -32000 AND 32000$$);
SELECT agg_folded($$SELECT max(i), max(i + 1), min(i * -3), max(1 - i), min(i::bigint * 5) FROM agg_fold
                    WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_same($$SELECT max(i), max(i + 1), min(i * -3), max(1 - i), min(i::bigint * 5) FROM agg_fold
                  WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_folded($$SELECT min(b), max(b - 1), min(-b), max(b * 2), avg(b + 1) FROM agg_fold
                    WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000$$);
SELECT agg_same($$SELECT min(b), max(b - 1), min(-b), max(b * 2), avg(b + 1), pg_typeof(max(b * 2)) FROM agg_fold
                  WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000$$);
SELECT agg_same($$SELECT k, min(s), max(s + 1), min(-s * 2), max(i::bigint - 1), min(i::bigint + 1),
                  max(s + 1) FILTER (WHERE k = 3), min(s) FILTER (WHERE k = 3) FROM agg_fold
                  WHERE s BETWEEN -32000 AND 32000 GROUP BY k$$);
SELECT agg_same($$SELECT min(s), max(s + 1), min(b + 1), max(-b) FROM agg_fold WHERE k > 100$$);
SELECT agg_error($$SELECT max(i), max(i + 1) FROM agg_fold$$);
SELECT agg_error($$SELECT k, min(b), min(b - 1) FROM agg_fold GROUP BY k$$);
-- A numeric(12,2): its steps keep their scales, NaN makes a sum or an
-- average NaN, and the greatest value; min and max with a positive factor.
SELECT agg_folded($$SELECT sum(n), sum(n + 1), sum(n * 1.5), sum(2.5 - n), sum(-n), avg(n), avg(n * 3 + 0.25),
                    count(n + 1), min(n), max(n + 1), min(n * 1.5), max(n - 0.001) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(n), sum(n + 1), sum(n * 1.5), sum(2.5 - n), sum(-n), avg(n), avg(n * 3 + 0.25),
                  count(n + 1), min(n), max(n + 1), min(n * 1.5), max(n - 0.001),
                  pg_typeof(sum(n * 1.5)), pg_typeof(max(n + 1)) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(n), sum(n + 1), sum(n * 1.5), sum(2.5 - n), sum(-n), avg(n), avg(n * 3 + 0.25),
                  count(n + 1), min(n), max(n + 1), min(n * 1.5), max(n - 0.001), min(-n), max(n * -2)
                  FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT k, sum(n), sum(n * 1.5 + 0.125), avg(n - 1), count(n + 1), min(n + 1), max(n * 2)
                  FROM agg_fold GROUP BY k$$);
-- A group of NaN alone, one of numbers alone and one of NULL alone.
SELECT agg_folded($$SELECT n = 'NaN', sum(n), sum(n + 1), avg(n * 2), count(n - 1), min(n), max(n + 1)
                    FROM agg_fold GROUP BY n = 'NaN'$$);
SELECT agg_same($$SELECT n = 'NaN', sum(n), sum(n + 1), avg(n * 2), count(n - 1), min(n), max(n + 1)
                  FROM agg_fold GROUP BY n = 'NaN'$$);
-- Integers made numeric, before and after integer steps.
SELECT agg_folded($$SELECT sum(i), sum(i::numeric * 1.5 + 0.25), avg((i + 1)::numeric * 2), min(i::numeric * -0.5),
                    max(i::numeric - 0.5), sum(s::numeric / 1 * 2), sum(s), count(b::numeric + 1), sum(b)
                    FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_same($$SELECT sum(i), sum(i::numeric * 1.5 + 0.25), avg((i + 1)::numeric * 2), min(i::numeric * -0.5),
                  max(i::numeric - 0.5), sum(s::numeric / 1 * 2), sum(s), count(b::numeric + 1), sum(b),
                  pg_typeof(sum(i::numeric * 1.5 + 0.25)), pg_typeof(min(i::numeric * -0.5))
                  FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_error($$SELECT sum(i), sum((i + 1)::numeric * 2) FROM agg_fold$$);
-- Totals past 9.2 * 10^36 in 128 bits, constants and factors past an int8
-- and past 10^36, and a factor whose computation would pass the format,
-- which folds nothing rather than fail the plan.
SELECT agg_folded($$SELECT sum(n), sum(n * 1000000000000000000000000000000) FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT sum(n), sum(n * 1000000000000000000000000000000), avg(n * 1000000000000000000000000000000)
                  FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT sum(1::numeric(40,36)), avg(1::numeric(40,36)) FROM agg_fold WHERE k = 0$$);
CREATE TABLE agg_fold_one WITH (autovacuum_enabled = off) AS
SELECT g % 1000 AS k, 1 AS x, 4611686018427387904 AS y FROM generate_series(1, 3000) AS g;
SELECT agg_folded($$SELECT k, sum(x), sum((x - 1) * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 2)
                    FROM agg_fold_one GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, sum(x),
                  sum((x - 1) * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 2),
                  max((x - 1) * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 2)
                  FROM agg_fold_one GROUP BY k) AS q$$);
SELECT agg_folded($$SELECT sum(y), sum((y - 4611686018427387904) * 4611686018427387904) FROM agg_fold_one$$);
SELECT agg_same($$SELECT sum(y), sum((y - 4611686018427387904) * 4611686018427387904),
                  sum((y - 4611686018427387904) * 4611686018427387904 + 7) FROM agg_fold_one$$);
SELECT agg_same($$SELECT sum(x - 1), sum(((x - 1)::numeric * 1e70000) * 1e70000) FROM agg_fold_one$$);
-- Rescanned under a nested loop, each row's numeric fallback made anew in
-- the row's memory.
SELECT agg_same($$SELECT sum(q.a), sum(q.b) FROM generate_series(1, 1000) AS o(i),
                  LATERAL (SELECT max(x) AS a, max((x - 1) * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 2) AS b
                           FROM agg_fold_one WHERE k = o.i % 2) AS q$$);
DROP TABLE agg_fold_one;
-- At the bounds: a factor of 99 961 digits folds and one of 99 971 does
-- not, nor a scale past 1 000; their sums are the core's.
SELECT agg_folded($$SELECT sum(n), sum(n * 1e99960) FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_folded($$SELECT sum(n), sum(n * 1e99970) FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT md5(sum(n * 1e99960)::text), md5(sum(n * 1e99970)::text), sum(n) FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_folded(format('SELECT sum(n), sum(n * %s), sum(n * %s) FROM agg_fold', '0.' || repeat('0', 997) || '1', '0.' || repeat('0', 998) || '1'));
SELECT agg_same(format('SELECT md5(sum(n * %s)::text), md5(sum(n * %s)::text), sum(n) FROM agg_fold', '0.' || repeat('0', 997) || '1', '0.' || repeat('0', 998) || '1'));
-- spec: aggregate/Forms the node does not fold
-- Each beside the same aggregate of its column alone.
CREATE TABLE agg_fold_other WITH (autovacuum_enabled = off) AS
SELECT g / 4.0::float8 AS f, date '2000-01-01' + g AS d, timestamp '2000-01-31' + g * interval '1 day' AS t,
       g AS x FROM generate_series(1, 300) AS g;
SELECT agg_folded($$SELECT sum(f), sum(f + 0.5) FROM agg_fold_other$$);
SELECT agg_same($$SELECT sum(f), sum(f + 0.5) FROM agg_fold_other$$);
SELECT agg_folded($$SELECT max(d), max(d + 1) FROM agg_fold_other$$);
SELECT agg_same($$SELECT max(d), max(d + 1) FROM agg_fold_other$$);
SELECT agg_folded($$SELECT max(t), max(t + interval '1 month') FROM agg_fold_other$$);
SELECT agg_same($$SELECT max(t), max(t + interval '1 month') FROM agg_fold_other$$);
SELECT agg_folded($$SELECT sum(x / 2 + 1), sum(x / 3) FROM agg_fold_other$$);
SELECT agg_same($$SELECT sum(x / 2 + 1), sum(x / 3) FROM agg_fold_other$$);
SELECT agg_folded($$SELECT sum(u), sum(u + 1) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(u), sum(u + 1) FROM agg_fold$$);
SELECT agg_folded($$SELECT sum(n), sum(n * 'Infinity') FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_same($$SELECT sum(n), sum(n * 'Infinity') FROM agg_fold WHERE n <> 'NaN'$$);
SELECT agg_folded($$SELECT sum(x), sum(x + 1) FROM json_to_recordset('[{"x": 1.5}, {"x": 2.25}]') AS r(x numeric(12,2))$$);
SELECT agg_same($$SELECT sum(x), sum(x + 1) FROM json_to_recordset('[{"x": 1.5}, {"x": 2.25}]') AS r(x numeric(12,2))$$);
PREPARE agg_fold_param(int) AS SELECT sum(x), sum(x + $1) FROM agg_fold_other;
SET plan_cache_mode = force_generic_plan;
EXPLAIN (VERBOSE, COSTS OFF) EXECUTE agg_fold_param(7);
EXECUTE agg_fold_param(7);
RESET plan_cache_mode;
EXECUTE agg_fold_param(7);
DEALLOCATE agg_fold_param;
DROP TABLE agg_fold_other;
-- Grouped, under FILTER conditions that leave groups no row, and over no rows.
SELECT agg_folded($$SELECT k, sum(s), sum(s + 1), avg(s * 2), count(s - 3), sum(i::bigint * 3), avg(i::bigint + 1),
                    sum(b - 1), avg(b + 1) FROM agg_fold WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000 GROUP BY k$$);
SELECT agg_same($$SELECT k, sum(s), sum(s + 1), avg(s * 2), count(s - 3), sum(i::bigint * 3), avg(i::bigint + 1),
                  sum(b - 1), avg(b + 1) FROM agg_fold WHERE b BETWEEN -3000000000000000000 AND 3000000000000000000 GROUP BY k$$);
-- HAVING over a folded aggregate the targets do not show.
SELECT agg_folded($$SELECT k, sum(s) FROM agg_fold GROUP BY k HAVING avg(s + 1) > 0$$);
SELECT agg_same($$SELECT k, sum(s) FROM agg_fold GROUP BY k HAVING avg(s + 1) > 0$$);
SELECT agg_folded($$SELECT k, sum(s + 1) FILTER (WHERE k = 3), count(s - 1) FILTER (WHERE k = 3),
                    avg(s * 2) FILTER (WHERE k = 3), sum(s) FILTER (WHERE s IS NULL),
                    count(s + 1) FILTER (WHERE s IS NULL) FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT k, sum(s + 1) FILTER (WHERE k = 3), count(s - 1) FILTER (WHERE k = 3),
                  avg(s * 2) FILTER (WHERE k = 3), sum(s) FILTER (WHERE s IS NULL),
                  count(s + 1) FILTER (WHERE s IS NULL) FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT sum(s), sum(s + 1), avg(s * 2), count(s - 3) FILTER (WHERE k = 3) FROM agg_fold WHERE k > 100$$);
SELECT agg_same($$SELECT sum(s + 1) FILTER (WHERE k > 100), avg(s * 2) FILTER (WHERE k > 100), count(s) FILTER (WHERE k > 100) FROM agg_fold$$);
SELECT agg_same($$SELECT k, sum(s), sum(s + 1), avg(s * 2), sum(b + 1), avg(b - 1) FROM agg_fold WHERE k > 100 GROUP BY k$$);
SELECT agg_same($$SELECT sum(b + 1), avg(b - 1), count(b + 1) FROM agg_fold WHERE k > 100$$);
-- spec: aggregate/Distinct values shifted and scaled
-- A factor not 0 maps the distinct values of e one to one: one set of
-- pairs for them all; a factor of 0, and sum and avg of a numeric's
-- distinct values, keep their own.
SELECT agg_folded($$SELECT count(DISTINCT r + 1), sum(DISTINCT r * 2), avg(DISTINCT 10 - r), count(DISTINCT r),
                    count(DISTINCT r * 0), count(DISTINCT n), count(DISTINCT n * 1.5),
                    count(DISTINCT n + 1), count(DISTINCT -n), sum(r + 1) FROM agg_fold$$);
SELECT agg_same($$SELECT count(DISTINCT r + 1), sum(DISTINCT r * 2), avg(DISTINCT 10 - r), count(DISTINCT r),
                  count(DISTINCT r * 0), count(DISTINCT n), count(DISTINCT n * 1.5),
                  count(DISTINCT n + 1), count(DISTINCT -n), sum(r + 1),
                  pg_typeof(sum(DISTINCT r * 2)), pg_typeof(avg(DISTINCT 10 - r)) FROM agg_fold$$);
-- The core's grouping, which the node leaves sum(DISTINCT) of numeric to.
SELECT agg_folded($$SELECT sum(DISTINCT n), sum(DISTINCT n + 1) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(DISTINCT n), sum(DISTINCT n + 1) FROM agg_fold$$);
SELECT agg_folded($$SELECT k, count(DISTINCT r + 1), sum(DISTINCT r * 2), avg(DISTINCT 10 - r), count(DISTINCT r * 0),
                    count(DISTINCT n), count(DISTINCT n * 1.5), count(DISTINCT i::bigint * 3), sum(DISTINCT i::bigint * 3 + 1)
                    FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT k, count(DISTINCT r + 1), sum(DISTINCT r * 2), avg(DISTINCT 10 - r), count(DISTINCT r * 0),
                  count(DISTINCT n), count(DISTINCT n * 1.5), count(DISTINCT i::bigint * 3), sum(DISTINCT i::bigint * 3 + 1)
                  FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT count(DISTINCT r + 1), sum(DISTINCT r * 2) FILTER (WHERE k = 3), count(DISTINCT r) FILTER (WHERE k = 3)
                  FROM agg_fold WHERE k > 100$$);
SELECT agg_error($$SELECT sum(DISTINCT i), sum(DISTINCT i + 1) FROM agg_fold$$);
-- spec: aggregate/A sum of 1 and an average of a numeric
-- Aggregates of constants read no column: the count of the rows under
-- their FILTER gives them, NULL without a row, 0 for count. PostgreSQL 19
-- makes count(3) count(*) itself: the folded ones are counted without it.
SELECT agg_folded($$SELECT sum(1), avg(2.50), max(7), min(1.5), sum(2::bigint), sum(2.25), avg(3::smallint) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(1), avg(2.50), max(7), count(3), min(1.5), sum(2::bigint), sum(2.25), avg(3::smallint),
                  pg_typeof(sum(1)), pg_typeof(sum(2::bigint)), pg_typeof(avg(2.50)), pg_typeof(max(7)) FROM agg_fold$$);
SELECT agg_folded($$SELECT k, sum(1), avg(2.50), max(7), sum(1) FILTER (WHERE k = 3), max(7) FILTER (WHERE k = 3),
                    count(*) FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT k, sum(1), avg(2.50), max(7), count(3), sum(1) FILTER (WHERE k = 3), max(7) FILTER (WHERE k = 3),
                  count(3) FILTER (WHERE k = 3), count(*) FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT sum(1), avg(2.50), max(7), count(3), min(1.5) FROM agg_fold WHERE k > 100$$);
SELECT agg_same($$SELECT k, sum(1), avg(2.50) FROM agg_fold WHERE k > 100 GROUP BY k$$);
-- With DISTINCT a constant keeps its own state.
SELECT agg_folded($$SELECT count(DISTINCT 3), sum(DISTINCT 1) FROM agg_fold$$);
SELECT agg_same($$SELECT count(DISTINCT 3), sum(DISTINCT 1) FROM agg_fold$$);
-- spec: aggregate/Past the range of each integer
-- Each fails at the least or the greatest value of its e.
SELECT agg_error($$SELECT sum(i), sum(i + 1) FROM agg_fold$$);
SELECT agg_error($$SELECT sum(i), sum(i - 1) FROM agg_fold$$);
SELECT agg_error($$SELECT sum(s), sum(s + (-1)::smallint) FROM agg_fold$$);
SELECT agg_error($$SELECT sum(s), sum(s + 1::smallint) FROM agg_fold$$);
SELECT agg_error($$SELECT sum(b), avg(b * -2) FROM agg_fold$$);
SELECT agg_error($$SELECT sum(b), sum(b + 1) FROM agg_fold WHERE b > 0$$);
SELECT agg_error($$SELECT sum(i), sum((i + 1)::bigint * 2) FROM agg_fold$$);
SELECT agg_error($$SELECT k, sum(i), count(i * 2) FROM agg_fold GROUP BY k$$);
-- spec: aggregate/Failing rows left out and kept
SELECT agg_error($$SELECT sum(i), sum(i + 1) FROM agg_fold WHERE i < 2147483647$$);
SELECT agg_same($$SELECT sum(i), sum(i + 1) FROM agg_fold WHERE i < 2147483647$$);
SELECT agg_error($$SELECT k, sum(i) FILTER (WHERE i < 2147483647), sum(i + 1) FILTER (WHERE i < 2147483647) FROM agg_fold GROUP BY k$$);
SELECT agg_same($$SELECT k, sum(i) FILTER (WHERE i < 2147483647), sum(i + 1) FILTER (WHERE i < 2147483647) FROM agg_fold GROUP BY k$$);
SELECT agg_error($$SELECT sum(i / 2 * 4) FILTER (WHERE i BETWEEN -500000000 AND 500000000), avg(i / 2 * 4 + 1) FILTER (WHERE i BETWEEN -500000000 AND 500000000) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(i / 2 * 4) FILTER (WHERE i BETWEEN -500000000 AND 500000000), avg(i / 2 * 4 + 1) FILTER (WHERE i BETWEEN -500000000 AND 500000000) FROM agg_fold$$);
SELECT agg_error($$SELECT k, sum(i), sum(i + 1) FROM agg_fold GROUP BY k HAVING max(i) < 2147483647$$);
SELECT agg_error($$SELECT k, sum(i), sum(i + 1) FROM agg_fold GROUP BY k LIMIT 1$$);
-- Groups past hash_mem, with one row that fails: of words, whose groups
-- spill, and of a bigint's sum state, whose rows of groups the frozen
-- table lacks go to disk; the rows read back are not checked again.
CREATE TABLE agg_fold_spill WITH (autovacuum_enabled = off) AS
SELECT g % 200000 AS k, CASE WHEN g % 17 = 0 THEN NULL ELSE g % 30001 - 15000 END::smallint AS s,
       CASE WHEN g = 599999 THEN 2147483647 ELSE g END AS v,
       CASE WHEN g = 599999 THEN 9223372036854775807 ELSE g END AS w,
       CASE WHEN g % 29 = 0 THEN 'NaN' ELSE g / 100.0 END::numeric(10,2) AS m
FROM generate_series(1, 600000) AS g;
ANALYZE agg_fold_spill;
SET work_mem = '1MB';
SELECT agg_folded($$SELECT k, sum(s), sum(s + 1), avg(s * 2), count(s - 3) FROM agg_fold_spill GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, sum(s), sum(s + 1), avg(s * 2), count(s - 3) FROM agg_fold_spill GROUP BY k) AS q$$);
SELECT agg_folded($$SELECT k, min(s), max(s + 1), min(-s * 2), max(s::bigint + 7) FROM agg_fold_spill GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, min(s), max(s + 1), min(-s * 2), max(s::bigint + 7) FROM agg_fold_spill GROUP BY k) AS q$$);
SELECT agg_folded($$SELECT k, sum(w), sum(w + 1), avg(w * 2) FROM agg_fold_spill WHERE w < 600000 GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, sum(w), sum(w + 1), avg(w * 2) FROM agg_fold_spill WHERE w < 600000 GROUP BY k) AS q$$);
-- DISTINCT pairs past hash_mem: the statistics, taken before the table
-- grew, let the node take the grouping.
CREATE TABLE agg_fold_pairs (g int, v int) WITH (autovacuum_enabled = off);
INSERT INTO agg_fold_pairs SELECT i % 100, i % 10 FROM generate_series(1, 1000) AS i;
ANALYZE agg_fold_pairs;
INSERT INTO agg_fold_pairs SELECT i % 100, i % 300000 FROM generate_series(1, 600000) AS i;
SELECT agg_folded($$SELECT g, count(DISTINCT v + 1), sum(DISTINCT v * 2), avg(DISTINCT 10 - v) FROM agg_fold_pairs GROUP BY g$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT g, count(DISTINCT v + 1), sum(DISTINCT v * 2), avg(DISTINCT 10 - v) FROM agg_fold_pairs GROUP BY g) AS q$$);
DROP TABLE agg_fold_pairs;
SELECT agg_folded($$SELECT k, sum(m), sum(m + 1), avg(m * 2), count(m), min(m), max(m + 0.5) FROM agg_fold_spill GROUP BY k$$);
SELECT agg_same($$SELECT md5(string_agg(q::text, ',' ORDER BY q::text)) FROM (SELECT k, sum(m), sum(m + 1), avg(m * 2), count(m), min(m), max(m + 0.5) FROM agg_fold_spill GROUP BY k) AS q$$);
SELECT agg_error($$SELECT k, sum(v), sum(v + 1) FROM agg_fold_spill GROUP BY k$$);
SELECT agg_error($$SELECT k, sum(w), sum(w + 1) FROM agg_fold_spill GROUP BY k$$);
RESET work_mem;
DROP TABLE agg_fold_spill;
-- spec: aggregate/A rescan with other rows
-- The folded grouping under a nested loop, scanned again for each outer
-- value: the rows of k = 3 fail, those of 4 and 5 do not.
SELECT agg_error($$SELECT o.v, q.* FROM (VALUES (3), (4)) AS o(v),
                   LATERAL (SELECT sum(i), sum(i + 1) FROM agg_fold WHERE k = o.v) AS q$$);
SELECT agg_error($$SELECT o.v, q.* FROM (VALUES (4), (3)) AS o(v),
                   LATERAL (SELECT sum(i), sum(i + 1) FROM agg_fold WHERE k = o.v) AS q$$);
SELECT agg_same($$SELECT o.v, q.* FROM (VALUES (4), (5)) AS o(v),
                  LATERAL (SELECT sum(i), sum(i + 1) FROM agg_fold WHERE k = o.v) AS q$$);
-- spec: aggregate/Aggregates left as they are
-- A form alone, e's own sum, avg and count, aggregates that would share
-- more states than they are, forms under a volatile FILTER (which holds
-- for every row), and forms of a volatile e.
SELECT agg_folded($$SELECT sum(i + 1) FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_folded($$SELECT sum(i), avg(i), count(i) FROM agg_fold$$);
SELECT agg_folded($$SELECT sum(s + 1), max(s) FROM agg_fold$$);
SELECT agg_same($$SELECT sum(s + 1), max(s) FROM agg_fold$$);
SELECT agg_folded($$SELECT sum(i + 1) FILTER (WHERE random() < 2), sum(i + 2) FILTER (WHERE random() < 2) FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
SELECT agg_same($$SELECT sum(i + 1) FILTER (WHERE random() < 2), sum(i + 2) FILTER (WHERE random() < 2) FROM agg_fold WHERE i BETWEEN -700000000 AND 700000000$$);
CREATE SEQUENCE agg_fold_seq;
SELECT agg_folded($$SELECT sum(nextval('agg_fold_seq')), sum(nextval('agg_fold_seq') + 1) FROM agg_fold$$);
DROP SEQUENCE agg_fold_seq;
-- spec: aggregate/More than 64 aggregates
-- Aggregates no form folds, each of an expression of its own, of every
-- kind in turn: sums, extremes, averages of numerics (sum states), the
-- greatest text (generic states) and DISTINCT counts; a record of more
-- than 64 states keeps a word of flags for each 64. Past the 64th, a
-- FILTER leaves some groups without a value, so that a state's flag
-- differs from the flags of the states 64 before it.
CREATE FUNCTION agg_many_list(n int, with_distinct bool) RETURNS text LANGUAGE sql AS $f$
    SELECT string_agg(CASE k % 5
                          WHEN 0 THEN format('sum(i / 4 + s * %s)', k)
                          WHEN 1 THEN format('max(i / 4 - s * %s)', k)
                          WHEN 2 THEN format('avg(n + i::bigint * %s)', k)
                          WHEN 3 THEN format('max(i::text || %L)', '-' || k)
                          ELSE CASE WHEN with_distinct THEN format('count(DISTINCT s * %s + k)', k)
                                    ELSE format('min(b / 4 - i::bigint * %s)', k) END
                      END ||
                      CASE WHEN k > 64 AND k % 5 <> 4 THEN format(' FILTER (WHERE k < %s)', k % 7)
                           ELSE '' END, ', ' ORDER BY k)
    FROM generate_series(1, n) AS k
$f$;
SELECT format('SELECT %s FROM agg_fold', agg_many_list(65, true)) AS many65,
       format('SELECT k, %s FROM agg_fold GROUP BY k', agg_many_list(65, true)) AS many65_k,
       format('SELECT %s FROM agg_fold', agg_many_list(200, true)) AS many200,
       format('SELECT k, %s FROM agg_fold GROUP BY k', agg_many_list(200, true)) AS many200_k \gset
SELECT agg_folded(:'many65'), agg_folded(:'many65_k'), agg_folded(:'many200'), agg_folded(:'many200_k');
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'many65'));
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'many65_k'));
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'many200'));
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'many200_k'));
-- 900 sums of one column under 900 FILTER conditions share their
-- argument, the column itself: 902 computed columns, within the bound.
SELECT format('SELECT k, %s FROM agg_fold GROUP BY k',
              string_agg(format('sum(i) FILTER (WHERE s > %s)', k), ', ')) AS shared900
FROM generate_series(1, 900) AS k \gset
SELECT agg_folded(:'shared900');
SELECT agg_same(format('SELECT md5(string_agg(q::text, %L ORDER BY q::text)) FROM (%s) AS q', ',', :'shared900'));
-- Groups past hash_mem with 200 states of words, which spill as groups,
-- the flags of those past the 64th set by a FILTER in some groups alone.
CREATE TABLE agg_many_spill WITH (autovacuum_enabled = off) AS
SELECT g % 50000 AS k, (g % 1000)::smallint AS s, g % 7919 AS i, g::bigint AS b,
       (g % 1000 / 8.0)::numeric(12,3) AS n
FROM generate_series(1, 150000) AS g;
ANALYZE agg_many_spill;
SET work_mem = '1MB';
SELECT format('SELECT k, %s FROM agg_many_spill GROUP BY k',
              string_agg(CASE k % 3 WHEN 0 THEN format('sum(i / 4 + s * %s)', k)
                                    WHEN 1 THEN format('max(i / 4 - s * %s)', k)
                                    ELSE format('min(b / 4 - i::bigint * %s)', k) END ||
                         CASE WHEN k > 64 THEN format(' FILTER (WHERE k %% 5 < %s)', k % 5)
                              ELSE '' END, ', ' ORDER BY k)) AS spill200
FROM generate_series(1, 200) AS k \gset
SELECT agg_folded(:'spill200');
SELECT agg_same(format('SELECT md5(string_agg(q::text, %L ORDER BY q::text)) FROM (%s) AS q', ',', :'spill200'));
RESET work_mem;
DROP TABLE agg_many_spill;
-- spec: aggregate/Past the bounds
-- 900 arguments under 900 FILTER conditions pass 1 664 computed columns;
-- 1 650 averages of bigint expressions, sum states of five words, pass
-- 64 kB a group: both the core's.
SELECT format('SELECT %s FROM agg_fold',
              string_agg(format('sum(i / 4 + s * %s) FILTER (WHERE s > %s)', k, k), ', ')) AS filters900
FROM generate_series(1, 900) AS k \gset
SELECT format('SELECT k, %s FROM agg_fold GROUP BY k',
              string_agg(format('avg(b / 4 + i::bigint * %s)', k), ', ')) AS avgs1650
FROM generate_series(1, 1650) AS k \gset
SELECT agg_folded(:'filters900'), agg_folded(:'avgs1650');
SELECT agg_same(format('SELECT md5(q::text) FROM (%s) AS q', :'filters900'));
SELECT agg_same(format('SELECT md5(string_agg(q::text, %L ORDER BY q::text)) FROM (%s) AS q', ',', :'avgs1650'));

-- A top-N by count past a floor (agg-count-floor): under a sort that
-- keeps the largest groups by count(*), the node reads its input twice
-- and makes groups only for the keys that can reach a floor. What
-- EXPLAIN shows of it, a floor and the one filter kept, or one pass,
-- and the core's rows.
CREATE FUNCTION agg_floor(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
    floor bigint;
    dropped bigint;
    gather boolean := false;
    loops int := 1;
    filters text[] := '{}';
BEGIN
    PERFORM set_config('tessera.enable', 'on', true);
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF) ' || query LOOP
        floor := coalesce(substring(line FROM 'Count Floor: (\d+)')::bigint, floor);
        IF line ~ 'Floor Counters:' THEN filters := filters || 'counters'::text; END IF;
        IF line ~ 'Floor Keys Met Twice:' THEN filters := filters || 'keys met twice'::text; END IF;
        dropped := coalesce(substring(line FROM 'Rows Below Floor: (\d+)')::bigint, dropped);
        gather := gather OR line ~ 'TessGather';
        -- The scan read again: the passes began, and were given up.
        loops := greatest(loops, substring(line FROM 'Tess(?:HeapScan|ParquetScan).*loops=(\d+)')::int);
    END LOOP;
    RETURN CASE WHEN floor IS NULL AND gather THEN 'one pass, over a gather'
                WHEN floor IS NULL AND loops > 1 THEN 'one pass, after a first given up'
                WHEN floor IS NULL THEN 'one pass'
                ELSE format('floor %s, rows dropped %s, %s',
                            CASE WHEN floor > 255 THEN 'past 255' WHEN floor > 1 THEN 'above 1'
                                 ELSE floor::text END, dropped > 0,
                            array_to_string(filters, ' and ')) END;
END $$;
-- 200 000 rows: ten keys of a thousand rows, the others mostly of one.
CREATE TABLE agg_top WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 20 = 0 THEN (g / 20) % 10 ELSE g END AS k,
       (g % 1000)::smallint AS s, g::bigint AS b, date '2020-01-01' + g % 400 AS d,
       g % 3 = 0 AS f, g::float8 AS x
FROM generate_series(1, 200000) AS g;
ANALYZE agg_top;
SET work_mem = '4MB';
-- spec: aggregate/A top-N by count past a floor
SELECT agg_floor($$SELECT k, count(*), sum(s), avg(b), min(d) FROM agg_top
                   GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
SELECT agg_same($$SELECT k, count(*), sum(s), avg(b), min(d) FROM agg_top
                  GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
-- spec: aggregate/Keys of several kinds
-- Keys of each kind a word holds, two keys, and a group of NULL keys
-- among the largest.
SELECT q, agg_floor(q), agg_same(q) FROM (VALUES
    ($$SELECT (k % 30000)::smallint AS key, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k::bigint * 1000003, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT date '2000-01-01' + k, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT timestamp '2000-01-01' + k * interval '1 second', count(*) FROM agg_top
       GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, f, count(*) FROM agg_top GROUP BY k, f ORDER BY 3 DESC, 1, 2 LIMIT 5$$),
    ($$SELECT CASE WHEN k = 3 THEN NULL ELSE k END, count(*) FROM agg_top
       GROUP BY 1 ORDER BY 2 DESC, 1 NULLS FIRST LIMIT 5$$)) AS cases (q);
-- spec: aggregate/Ties and floors past a counter
-- Thirty keys of 500 rows tie at the tenth; then ten keys of 10 000 rows
-- each, whose tenth group passes what a counter holds.
CREATE TABLE agg_ties WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 10 = 0 THEN (g / 10) % 30 ELSE g END AS k
FROM generate_series(1, 150000) AS g;
CREATE TABLE agg_wide WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 2 = 0 THEN (g / 2) % 10 ELSE g END AS k
FROM generate_series(1, 200000) AS g;
ANALYZE agg_ties, agg_wide;
SELECT q, agg_floor(q), agg_same(q) FROM (VALUES
    ($$SELECT k, count(*) FROM agg_ties GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$),
    ($$SELECT k, count(*) FROM agg_ties GROUP BY k ORDER BY count(*) DESC, k LIMIT 10 OFFSET 5$$)) AS cases (q);
SET work_mem = '16MB';
SELECT agg_floor($$SELECT k, count(*) FROM agg_wide GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
SELECT agg_same($$SELECT k, count(*) FROM agg_wide GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
SET work_mem = '4MB';
-- spec: aggregate/Groups of one row
-- Four keys of two rows, the first eight rows; every other key of one.
CREATE TABLE agg_ones WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g <= 8 THEN (g + 1) / 2 * 1000000 ELSE g END AS k
FROM generate_series(1, 200000) AS g;
ANALYZE agg_ones;
SELECT agg_floor($$SELECT k, count(*) FROM agg_ones GROUP BY k ORDER BY count(*) DESC LIMIT 10$$);
-- With the count alone: the four groups of two rows, and six of one row,
-- each a key of the input; with the key too, the core's rows.
WITH top AS (SELECT k, count(*) AS c FROM agg_ones GROUP BY k ORDER BY count(*) DESC LIMIT 10)
SELECT count(*) FILTER (WHERE c = 2 AND k IN (1000000, 2000000, 3000000, 4000000)) AS twos,
       count(*) FILTER (WHERE c = 1) AS ones,
       bool_and(k IN (SELECT k FROM agg_ones)) AS of_the_input
FROM top;
SELECT agg_floor($$SELECT k, count(*) FROM agg_ones GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
SELECT agg_same($$SELECT k, count(*) FROM agg_ones GROUP BY k ORDER BY count(*) DESC, k LIMIT 10$$);
-- spec: aggregate/A bound at run time and a rescan
-- A bound that is a parameter of a generic plan, executed with 10, then
-- 20; a lateral grouping whose clause and bound come from the outer row.
SET plan_cache_mode = force_generic_plan;
PREPARE agg_top_n(int) AS
    SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY count(*) DESC, k LIMIT $1;
SELECT agg_floor('EXECUTE agg_top_n(10)');
EXECUTE agg_top_n(10);
EXECUTE agg_top_n(20);
-- The core's rows: a statement of its own, planned with Tessera off, as
-- a cached plan keeps the nodes it was planned with.
SET tessera.enable = off;
PREPARE agg_top_n_core(int) AS
    SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY count(*) DESC, k LIMIT $1;
EXECUTE agg_top_n_core(20);
RESET tessera.enable;
DEALLOCATE agg_top_n;
DEALLOCATE agg_top_n_core;
RESET plan_cache_mode;
SELECT format('%s', $$SELECT o.r, x.k, x.c FROM (VALUES (0, 3), (1, 8)) AS o (r, n),
    LATERAL (SELECT k, count(*) AS c FROM agg_top WHERE k % 2 = o.r GROUP BY k
             ORDER BY count(*) DESC, k LIMIT o.n) AS x$$) AS lateral_top \gset
SELECT agg_floor(:'lateral_top'), agg_same(:'lateral_top');
-- A bound that grows from one outer row to the next over the same rows:
-- the sort reads its child again, and the node takes the new bound.
SELECT format('%s', $$SELECT o.n, x.k, x.c FROM (VALUES (3), (12)) AS o (n),
    LATERAL (SELECT k, count(*) AS c FROM agg_top GROUP BY k
             ORDER BY count(*) DESC, k LIMIT o.n) AS x$$) AS growing_top \gset
SELECT agg_floor(:'growing_top'), agg_same(:'growing_top');
-- spec: aggregate/Groupings that read their input once
-- Keys a word does not hold, HAVING, a volatile function, an aggregate
-- that can fail, an output of a group, a count with FILTER, another
-- order, no bound and few groups: one pass, the core's rows.
SELECT q, agg_floor(q), agg_same(q) FROM (VALUES
    ($$SELECT k::text, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k::numeric, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k::float8, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top GROUP BY k HAVING count(*) > 0 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top WHERE random() >= 0 GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*), sum(x) FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FILTER (WHERE f) AS c FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY 2, 1 LIMIT 5$$),
    ($$SELECT k, sum(s), count(*) FROM agg_top GROUP BY k ORDER BY 2 DESC, 3 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 OFFSET 189990$$),
    ($$SELECT k % 100, count(*) FROM agg_top GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$)) AS cases (q);
-- A column of variable length, read again in each pass, in a clause
-- run in batches, in one run by rows, or in a key that is a word: one
-- pass; the same grouping under a clause over its key: a floor.
CREATE TABLE agg_top_text WITH (autovacuum_enabled = off) AS
SELECT k, k::text AS t FROM agg_top;
ANALYZE agg_top_text;
SELECT q, agg_floor(q), agg_same(q) FROM (VALUES
    ($$SELECT k, count(*) FROM agg_top_text WHERE t <> '' GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top_text WHERE md5(t) <> '' GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT ('0' || t)::int, count(*) FROM agg_top_text GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 5$$),
    ($$SELECT k, count(*) FROM agg_top_text WHERE k <> -1 GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$)) AS cases (q);
EXPLAIN (COSTS OFF) SELECT k, count(*) FROM agg_top_text WHERE md5(t) <> '' GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5;
-- The errors of a small group a floor would drop: a sum of float8 past
-- its range, an argument and an output that divide by zero.
INSERT INTO agg_top VALUES (777777, 1, 1, '2020-01-01', true, 1e308),
                           (777777, 1, 1, '2020-01-01', true, 1e308);
SELECT agg_error($$SELECT k, count(*), sum(x) FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
SELECT agg_error($$SELECT k, count(*), sum(1000000 / (k - 777777)) FROM agg_top
                   GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
SELECT agg_error($$SELECT k, count(*), 1 / (k - 777777) FROM agg_top
                   GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
-- A sample past hash_mem: the passes given up, one pass from the first
-- row again.
SET work_mem = '64kB';
CREATE TABLE agg_many_keys WITH (autovacuum_enabled = off) AS
SELECT CASE WHEN g % 20 = 0 THEN (g / 20) % 10 ELSE g END AS k
FROM generate_series(1, 600000) AS g;
ANALYZE agg_many_keys;
SELECT agg_floor($$SELECT k, count(*) FROM agg_many_keys GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
SELECT agg_same($$SELECT k, count(*) FROM agg_many_keys GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
SET work_mem = '4MB';
-- A parallel plan: a grouping over a gather, whose rows come in another
-- order each time it is read, takes one pass.
SET max_parallel_workers_per_gather = 2;
SET parallel_setup_cost = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SET parallel_tuple_cost = 0;
SELECT agg_floor($$SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
SELECT agg_same($$SELECT k, count(*) FROM agg_top GROUP BY k ORDER BY 2 DESC, 1 LIMIT 5$$);
RESET max_parallel_workers_per_gather;
RESET parallel_setup_cost;
RESET tessera.scan_parallel_setup_cost;
RESET tessera.scan_worker_page_cost;
RESET parallel_tuple_cost;
RESET work_mem;
DROP TABLE agg_top, agg_top_text, agg_ties, agg_wide, agg_ones, agg_many_keys;
DROP FUNCTION agg_floor(text);
DROP FUNCTION agg_many_list(int, bool);
DROP TABLE agg_fold;
DROP FUNCTION agg_folded(text);
DROP FUNCTION agg_error(text);

DROP TABLE agg_t;
DROP FUNCTION agg_spill(text);
DROP FUNCTION agg_same(text);
DROP FUNCTION agg_memory(text);
DROP FUNCTION explain_neutral(text, text), core_neutral(text);
DROP EXTENSION tessera;
