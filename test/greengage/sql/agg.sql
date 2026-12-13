-- Tessera's aggregation on the segments: in two stages, the partial one
-- on each segment and the final one after the Motion that brings each
-- group together, the partial values crossing the Motion; in one stage
-- on the segment that holds each group; over input without duplicates
-- for DISTINCT; with no rows, on every segment or on some; spilled to
-- disk past statement_mem, in one stage and in two. Rows it writes to a table
-- land on the segments the table's distribution names. Each query runs
-- with Tessera off, then on: the digest of its rows is the same, and the
-- plan shows Tessera's nodes.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- Groups of every size: g of 500 and NULL, h of seven, s with 80% of the
-- rows in one group and 100 in each other, k unique and the key of
-- distribution; arguments of integers, bigints, numerics past 38 digits
-- with NULLs (n), numerics with NULLs of scales 0 to 3, small but for a
-- few past 18 digits (m), text. agg_g holds the same rows by g.
CREATE TABLE agg_t (k int, g int, h int, s int, v bigint, n numeric,
	m numeric, t text)
DISTRIBUTED BY (k);
INSERT INTO agg_t
SELECT i, CASE WHEN i % 97 = 0 THEN NULL ELSE i % 500 END, i % 7,
	CASE WHEN i % 10 < 8 THEN 7 ELSE i % 1000 END, i::bigint * 1000000007,
	CASE WHEN i % 13 = 0 THEN NULL ELSE i * 1e30 + i / 7.0 END,
	CASE WHEN i % 11 = 0 THEN NULL WHEN i % 500 = 1 THEN i * 1e20
		ELSE round(i / 7.0, i % 4) END,
	'v' || i % 300
FROM generate_series(1, 100000) i;
CREATE TABLE agg_g AS SELECT * FROM agg_t DISTRIBUTED BY (g);
ANALYZE agg_t;
ANALYZE agg_g;

-- Two stages: counts, sums, averages and extremes of each type a word
-- holds, bool_and and bool_or, and FILTER, whose partial values cross
-- the Motion, grouped by a column with NULLs; then by the group of 80%
-- of the rows; then with no group.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, count(*), count(n), sum(h), sum(v), sum(n), sum(m), avg(h), avg(v), avg(n), avg(m), min(h), max(v), bool_and(v > 7000000049), bool_or(n IS NULL), sum(v) FILTER (WHERE h = 3), count(*) FILTER (WHERE t COLLATE "C" < ''v5'') FROM agg_t GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT s, count(*), sum(v), avg(n), sum(m), max(k) FROM agg_t GROUP BY s) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(n), sum(v), sum(n), sum(m), avg(h), avg(n), avg(m), min(k), bool_and(v > 7000000049) FROM agg_t'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- One stage, grouped by the key of distribution of agg_g: each group on
-- its segment, with extremes of numeric and text, the core's statistics
-- and bit operations.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, count(*), sum(v), min(n), max(t COLLATE "C"), stddev(v), bit_or(h) FROM agg_g GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- The same aggregates in two stages, with sums, averages and extremes
-- of float8, an aggregate of two arguments and sum states beside them:
-- the partial values of the core's aggregates are its states, which the
-- final stage combines by its functions. The float8 sums add integers,
-- exact in any order.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, count(*), min(n), max(t COLLATE "C"), stddev(v), bit_or(h), sum(h::float8), avg(h::float8), max(m::float8), regr_count(h, k), sum(v), avg(n) FROM agg_t GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- DISTINCT: one argument with NULLs, over input without duplicates that
-- Tessera's stages make, about 500 values in the large group and one in
-- each other; the same with no group; several, whose rows the core's
-- TupleSplit makes for each argument and Tessera's stages group above
-- the Motion.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT s, count(DISTINCT g), sum(DISTINCT g) FROM agg_t GROUP BY s) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(DISTINCT g), sum(DISTINCT g) FROM agg_t'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT s, count(DISTINCT g), count(DISTINCT n) FROM agg_t GROUP BY s) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- One DISTINCT aggregate beside others: Greengage's stages by the keys
-- and the argument, the ordinary aggregates' partial values made, sent
-- by the keys and merged, then the final stage, which merges them and
-- counts the argument without DISTINCT; aggregates of every format of
-- partial value (int8, an array, the node's sum states, the core's
-- states) and FILTER. With the input on the segment of each group, no
-- Motion; with no group, the final stage over a Gather Motion, sums and
-- averages of numeric with NaN on some segments among them; the argument
-- sent before the stages; keys of two columns.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT s, count(DISTINCT g), sum(v), count(*), avg(k), max(t), sum(n), avg(m), min(m), count(h) FILTER (WHERE k % 3 = 0) FROM agg_t GROUP BY s) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT g, count(DISTINCT s), sum(v), count(*), avg(v) FROM agg_g GROUP BY g');
SELECT line FROM tess_plan('SELECT g, count(DISTINCT s), sum(v), count(*), avg(v) FROM agg_g GROUP BY g') ORDER BY n;
SELECT tess_same_rows('SELECT count(DISTINCT g), sum(v), count(*), max(t), avg(k), avg(v) FROM agg_t');
SELECT line FROM tess_plan('SELECT count(DISTINCT g), sum(v), count(*), max(t), avg(k), avg(v) FROM agg_t') ORDER BY n;
SELECT tess_same_rows('SELECT count(DISTINCT g), sum(n), count(*) FROM agg_t');
CREATE TABLE agg_nan AS SELECT k, g, n FROM agg_t DISTRIBUTED BY (k);
INSERT INTO agg_nan VALUES (100001, 3, 'NaN'), (100002, 4, 'NaN'), (100003, 4, 'NaN');
ANALYZE agg_nan;
SELECT tess_same_rows('SELECT count(DISTINCT g), sum(n), avg(n), count(*) FROM agg_nan');
SET gp_enable_agg_distinct_pruning = off;
SELECT tess_same_rows('SELECT s, count(DISTINCT g), sum(v), count(*), avg(n) FROM agg_t GROUP BY s');
SELECT line FROM tess_plan('SELECT s, count(DISTINCT g), sum(v), count(*), avg(n) FROM agg_t GROUP BY s') ORDER BY n;
RESET gp_enable_agg_distinct_pruning;
SELECT tess_same_rows('SELECT h, s, sum(DISTINCT g), count(*), sum(v) FROM agg_t GROUP BY h, s');
SELECT tess_same_rows('SELECT h, count(DISTINCT t), count(*), sum(v) FROM agg_t GROUP BY h');
-- A FILTER of the DISTINCT aggregate alone, of its argument, which the
-- core's top stage applies to the rows left once the duplicates are
-- dropped: the node's stages, its top one applying it as the core's.
-- Beside other aggregates, where the final stage would apply it, the
-- core's.
\set q 'SELECT h, count(DISTINCT g) FILTER (WHERE g > 100) FROM agg_t GROUP BY h'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows(:'q');
\set q 'SELECT h, count(DISTINCT g) FILTER (WHERE g > 100), sum(v) FROM agg_t GROUP BY h'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows(:'q');

-- A few groups after a selective filter: the grouping costs a sliver of
-- the scan below, within add_path's fuzz, and the order of the core's
-- sorted grouping, which the query sorts away, no longer keeps TessAgg
-- out, in two stages and in one under LIMIT. ORDER BY the keys uses the
-- core's order, which stays; so does an order that holds DISTINCT ON's
-- keys, though a longer ORDER BY sorts it again, and that of a
-- subquery, which an outer query may read.
SELECT tess_same_order('SELECT h, count(*), sum(v) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 2 DESC, 1');
SELECT line FROM tess_plan('SELECT h, count(*), sum(v) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 2 DESC, 1') ORDER BY n;
SELECT tess_same_order('SELECT g, count(*), max(v) FROM agg_t WHERE k < 300 GROUP BY g ORDER BY 2 DESC, 1 LIMIT 5');
SELECT tess_same_order('SELECT h, count(*), sum(v) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY h');
SELECT tess_same_order('SELECT DISTINCT ON (h) h, g, count(*) FROM agg_t WHERE k < 300 GROUP BY h, g ORDER BY h, 3 DESC, g');
SELECT line FROM tess_plan('SELECT count(*), sum(c) FROM (SELECT h, count(*) c FROM agg_t WHERE k < 300 GROUP BY h) r') ORDER BY n;

-- The same with a DISTINCT aggregate: the core keeps only its one-stage
-- sorted grouping, its stages having lost to it within the fuzz, and
-- Tessera makes the stages in their shape over its input, beside other
-- aggregates, alone, under LIMIT, and with the argument a key. An
-- aggregate without a combine function, a key named twice or as the
-- argument under a relabeling, or Greengage's setting against DISTINCT
-- stages leaves the grouping to the core; so does the argument under a
-- relabeling alone, where the core's own stages drop the duplicates by
-- the key and the argument, which its flat target lists keep as one
-- column, and under HAVING.
SELECT tess_same_order('SELECT h, count(DISTINCT g), sum(v), count(*), max(t) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 3 DESC, 1');
SELECT line FROM tess_plan('SELECT h, count(DISTINCT g), sum(v), count(*), max(t) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 3 DESC, 1') ORDER BY n;
SELECT tess_same_order('SELECT h, count(DISTINCT g) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 2 DESC, 1');
SELECT tess_same_order('SELECT h, count(DISTINCT g), sum(v), avg(n) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 3 DESC, 1 LIMIT 3');
SELECT tess_same_order('SELECT h, count(DISTINCT h), count(*) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 3 DESC, 1');
SELECT tess_same_order('SELECT h, count(DISTINCT g), string_agg(h::text, '','') FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 2 DESC, 1');
SELECT tess_same_order('SELECT h, h, count(DISTINCT g) FROM agg_t WHERE k < 300 GROUP BY 1, 2 ORDER BY 3 DESC, 1');
SELECT tess_same_order('SELECT t, count(DISTINCT t::varchar), count(*) FROM agg_t WHERE k < 300 GROUP BY t ORDER BY 3 DESC, 1');
\set q 'SELECT t, count(DISTINCT t::varchar) FROM agg_t GROUP BY t HAVING count(DISTINCT t::varchar) > 0'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows(:'q');
SELECT tess_same_rows('SELECT t, count(DISTINCT t::varchar) FROM agg_t GROUP BY t');
SET gp_enable_agg_distinct = off;
SELECT tess_same_order('SELECT h, count(DISTINCT g), sum(v), count(*), max(t) FROM agg_t WHERE k < 300 GROUP BY h ORDER BY 3 DESC, 1');
RESET gp_enable_agg_distinct;

-- Grouping sets and ROLLUP, which the core computes over Tessera's scan.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, h, GROUPING(g, h), count(*), sum(v) FROM agg_t GROUP BY ROLLUP (g, h)) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, h, GROUPING(g, h), sum(n) FROM agg_t GROUP BY GROUPING SETS ((g), (h), ())) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- HAVING over the final stage, each of its clauses rejecting groups the
-- other keeps.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, sum(v) FROM agg_t GROUP BY g HAVING sum(v) > 9900000000000000 AND count(n) > 183) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT count(*) FILTER (WHERE sum_v AND count_n) AS both,
	count(*) FILTER (WHERE sum_v AND NOT count_n) AS sum_only,
	count(*) FILTER (WHERE count_n AND NOT sum_v) AS count_only
FROM (SELECT sum(v) > 9900000000000000 AS sum_v, count(n) > 183 AS count_n
	FROM agg_t GROUP BY g) c;

-- HAVING over a DISTINCT aggregate's stages, which the top one applies
-- and those below carry the aggregates of: the DISTINCT aggregate of the
-- targets, and one that HAVING alone names beside an ordinary one;
-- beside others, with a count of 80000 rows that passes only once the
-- stages merge, the pairs of group and argument below holding a few
-- hundred each; with no group, passing and not; where the core kept
-- only its one-stage grouping; on the segment that holds each group.
\set q 'SELECT s, count(DISTINCT g) FROM agg_t GROUP BY s HAVING count(DISTINCT g) > 1 AND sum(DISTINCT g) > 300'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT s, count(*) FROM agg_t GROUP BY s HAVING count(DISTINCT g) > 1');
\set q 'SELECT s, count(DISTINCT g), sum(v), avg(n) FROM agg_t GROUP BY s HAVING count(*) > 50000 AND count(DISTINCT g) > 300'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT s, count(DISTINCT g), max(t) FROM agg_t GROUP BY s HAVING min(m) > 1 AND count(DISTINCT g) = 1');
\set q 'SELECT count(DISTINCT g) FROM agg_t HAVING count(DISTINCT g) > 100'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT count(DISTINCT g) FROM agg_t HAVING sum(DISTINCT g) < 100');
SELECT tess_same_rows('SELECT count(DISTINCT g), sum(v) FROM agg_t HAVING count(*) > 50000');
SELECT tess_same_rows('SELECT count(DISTINCT g), sum(v) FROM agg_t HAVING count(*) > 100000');
SELECT tess_same_order('SELECT h, count(DISTINCT g), sum(v), count(*), max(t) FROM agg_t WHERE k < 300 GROUP BY h HAVING count(DISTINCT g) > 42 ORDER BY 3 DESC, 1');
SELECT tess_same_order('SELECT h, count(DISTINCT g) FROM agg_t WHERE k < 300 GROUP BY h HAVING count(*) > 42 ORDER BY 2 DESC, 1');
SELECT tess_same_rows('SELECT g, count(DISTINCT s) FROM agg_g GROUP BY g HAVING count(DISTINCT s) > 21');
-- An ordinary aggregate that HAVING alone names, the targets' all
-- DISTINCT: the core finds it in no target and counts it over the rows
-- left once the duplicates are dropped, 400 for the group of 80000, so
-- that the group fails the bound. Tessera does not take these stages,
-- and the grouping stays the core's.
\set q 'SELECT s, count(DISTINCT g) FROM agg_t GROUP BY s HAVING count(*) > 50000'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT count(DISTINCT g) FROM agg_t HAVING count(*) > 50000');

-- DISTINCT aggregates of different arguments: the core's TupleSplit
-- makes a row of each row for each argument, tagged with its number,
-- and its streaming grouping drops duplicates before the Motion; above
-- it Tessera's stages drop them again, then count each aggregate over
-- the rows of its tag. Three arguments, two aggregates of one of them,
-- text and numerics of several scales with NULLs; an argument that is
-- also the key; one that HAVING alone names; rows on a segment or two
-- and on none; with the streaming grouping off, TupleSplit under the
-- Motion.
\set q 'SELECT h, count(DISTINCT g), sum(DISTINCT g), count(DISTINCT t), count(DISTINCT m) FROM agg_t GROUP BY h'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT h, count(DISTINCT h), count(DISTINCT g) FROM agg_t GROUP BY h');
SELECT tess_same_rows('SELECT s, count(DISTINCT g) FROM agg_t GROUP BY s HAVING count(DISTINCT n) > 3');
SELECT tess_same_rows('SELECT h, count(DISTINCT g), count(DISTINCT n) FROM agg_t WHERE k < 3 GROUP BY h');
SELECT tess_same_rows('SELECT h, count(DISTINCT g), count(DISTINCT n) FROM agg_t WHERE k < 0 GROUP BY h');
SET gp_enable_agg_distinct_pruning = off;
\set q 'SELECT g, count(DISTINCT h), count(DISTINCT s) FROM agg_t GROUP BY g'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
RESET gp_enable_agg_distinct_pruning;
-- Different arguments the core groups: without groups, where its stage
-- after the Motion keeps DISTINCT; beside an ordinary aggregate, whose
-- stages differ; with a FILTER, which the core moves into TupleSplit.
SELECT tess_same_rows('SELECT count(DISTINCT g), count(DISTINCT n) FROM agg_t');
SELECT tess_same_rows('SELECT h, count(DISTINCT g), count(DISTINCT n), count(*) FROM agg_t GROUP BY h');
\set q 'SELECT h, count(DISTINCT g) FILTER (WHERE k > 10), count(DISTINCT n) FROM agg_t GROUP BY h'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- No rows on any segment, an InitPlan's bound leaving none when the
-- query runs (a third of the rows, as planned): one row of empty
-- aggregates without groups, none with. Rows on one segment, of one
-- value of agg_g's key, through an expression the core does not send to
-- that segment alone: the query runs on every segment, and the empty
-- partial values of the others merge with its own.
\set q 'SELECT count(*), count(n), sum(v), sum(n), avg(n), min(k), bool_and(v > 0) FROM agg_t WHERE v > (SELECT max(v) FROM agg_t)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT g, count(*), sum(v) FROM agg_t WHERE v > (SELECT max(v) FROM agg_t) GROUP BY g'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT count(*) AS rows, count(DISTINCT gp_segment_id) AS segments FROM agg_g WHERE g % 500 = 5;
\set q 'SELECT count(*), count(n), sum(v), sum(n), sum(m), avg(n), min(k), bool_and(v > 0) FROM agg_g WHERE g % 500 = 5'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- Spilled past the least statement_mem: 200000 groups of three rows in
-- one stage after the Motion; 60000 groups of 20 rows in two stages,
-- the partial one holding all of them on each segment. With no
-- temporary file allowed, each query fails: it spills.
CREATE TABLE agg_spill (k int, g int, v bigint, n numeric) DISTRIBUTED BY (k);
INSERT INTO agg_spill SELECT i, i % 200000, i, i / 7.0 FROM generate_series(1, 600000) i;
CREATE TABLE agg_spill2 (k int, g int, v bigint, n numeric) DISTRIBUTED BY (k);
INSERT INTO agg_spill2 SELECT i, i % 60000, i, i / 7.0 FROM generate_series(1, 1200000) i;
ANALYZE agg_spill;
ANALYZE agg_spill2;
SET statement_mem = '1000kB';
\set q 'SELECT count(*), sum(c), sum(s), sum(hashtext(r::text)::bigint) FROM (SELECT g, count(*) c, sum(v) s, sum(n) FROM agg_spill GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
\set q 'SELECT count(*), sum(c), sum(s), sum(hashtext(r::text)::bigint) FROM (SELECT g, count(*) c, sum(v) s, sum(n) FROM agg_spill2 GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
-- The core's aggregates in two stages: the partial one sends its
-- states up whenever its table fills, the final one spills its rows.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g, min(n::text COLLATE "C"), stddev(v), bit_or(k), avg(v::float8), min(n), sum(v) FROM agg_spill2 GROUP BY g) r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
-- One DISTINCT aggregate beside others, 200000 pairs of key and argument:
-- the stages above the Motion spill, none putting a pair out early,
-- which the final stage would count twice: their rows, with a sum of
-- numeric, or their groups, of words only; with the stages' argument
-- sent before them too.
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g % 7 AS h, count(DISTINCT g), count(*), sum(v), sum(n), max(k) FROM agg_spill GROUP BY g % 7) r'
SELECT tess_same_rows(:'q');
SET tessera.enable = on;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
SET gp_enable_agg_distinct_pruning = off;
SELECT tess_same_rows(:'q');
RESET gp_enable_agg_distinct_pruning;
\set q 'SELECT count(*), sum(hashtext(r::text)::bigint) FROM (SELECT g % 7 AS h, count(DISTINCT g), count(*), max(k) FROM agg_spill GROUP BY g % 7) r'
SELECT tess_same_rows(:'q');
SET tessera.enable = on;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
-- DISTINCT aggregates of different arguments, 200000 values of one and
-- 1000 of the other in seven groups: the stage after the Motion spills,
-- with the core's streaming grouping below it and without. The core
-- keeps TupleSplit's stages here only with its sorted grouping off.
CREATE TABLE agg_split (k int, g int, h int, w int) DISTRIBUTED BY (k);
INSERT INTO agg_split SELECT i, i % 200000, i % 7, i % 1000 FROM generate_series(1, 600000) i;
ANALYZE agg_split;
SET enable_groupagg = off;
\set q 'SELECT h, count(DISTINCT g), count(DISTINCT w) FROM agg_split GROUP BY h'
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET tessera.enable = on;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
SET gp_enable_agg_distinct_pruning = off;
SELECT tess_same_rows(:'q');
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET tessera.enable = on;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
RESET gp_enable_agg_distinct_pruning;
RESET enable_groupagg;
RESET statement_mem;

-- Rows written to tables: by the grouping key, by another column, which
-- moves them again, and replicated, a copy on every segment. Each lands
-- where the core's own plan puts it.
SET tessera.enable = off;
CREATE TABLE agg_by_g_core AS SELECT g, count(*) c, sum(n) s FROM agg_t GROUP BY g
DISTRIBUTED BY (g);
CREATE TABLE agg_by_c_core (g int, c bigint) DISTRIBUTED BY (c);
INSERT INTO agg_by_c_core SELECT g, count(n) FROM agg_t GROUP BY g;
CREATE TABLE agg_rep_core AS SELECT h, count(*) c FROM agg_t GROUP BY h
DISTRIBUTED REPLICATED;
SET tessera.enable = on;
SELECT line FROM tess_plan('CREATE TABLE agg_by_g AS SELECT g, count(*) c, sum(n) s FROM agg_t GROUP BY g DISTRIBUTED BY (g)') ORDER BY n;
CREATE TABLE agg_by_g AS SELECT g, count(*) c, sum(n) s FROM agg_t GROUP BY g
DISTRIBUTED BY (g);
CREATE TABLE agg_by_c (g int, c bigint) DISTRIBUTED BY (c);
SELECT line FROM tess_plan('INSERT INTO agg_by_c SELECT g, count(n) FROM agg_t GROUP BY g') ORDER BY n;
INSERT INTO agg_by_c SELECT g, count(n) FROM agg_t GROUP BY g;
SELECT line FROM tess_plan('CREATE TABLE agg_rep AS SELECT h, count(*) c FROM agg_t GROUP BY h DISTRIBUTED REPLICATED') ORDER BY n;
CREATE TABLE agg_rep AS SELECT h, count(*) c FROM agg_t GROUP BY h
DISTRIBUTED REPLICATED;
-- Rows in one table and not in the other, segment by segment, read
-- without Tessera: none.
SET tessera.enable = off;
SELECT count(*) AS misplaced FROM (
	(SELECT gp_segment_id, g, c, s FROM agg_by_g EXCEPT ALL
	 SELECT gp_segment_id, g, c, s FROM agg_by_g_core) UNION ALL
	(SELECT gp_segment_id, g, c, s FROM agg_by_g_core EXCEPT ALL
	 SELECT gp_segment_id, g, c, s FROM agg_by_g)) d;
SELECT count(*) AS misplaced FROM (
	(SELECT gp_segment_id, g, c FROM agg_by_c EXCEPT ALL
	 SELECT gp_segment_id, g, c FROM agg_by_c_core) UNION ALL
	(SELECT gp_segment_id, g, c FROM agg_by_c_core EXCEPT ALL
	 SELECT gp_segment_id, g, c FROM agg_by_c)) d;
-- Each segment joins its rows of agg_t, which hold every h, with its
-- copy of a replicated table: the rows of each segment's join, by the
-- segment, differ in none from the core's. A copy that lacks a row,
-- repeats one or holds a wrong count shows; one more of an h that agg_t
-- lacks, in the count of the copies' rows.
SELECT count(*) AS differ FROM (
	(SELECT a.gp_segment_id, r.h, r.c, count(*) FROM agg_t a JOIN agg_rep r ON a.h = r.h
	 GROUP BY 1, 2, 3 EXCEPT ALL
	 SELECT a.gp_segment_id, r.h, r.c, count(*) FROM agg_t a JOIN agg_rep_core r ON a.h = r.h
	 GROUP BY 1, 2, 3) UNION ALL
	(SELECT a.gp_segment_id, r.h, r.c, count(*) FROM agg_t a JOIN agg_rep_core r ON a.h = r.h
	 GROUP BY 1, 2, 3 EXCEPT ALL
	 SELECT a.gp_segment_id, r.h, r.c, count(*) FROM agg_t a JOIN agg_rep r ON a.h = r.h
	 GROUP BY 1, 2, 3)) d;
SELECT count(*) AS rows_in_copies FROM gp_dist_random('agg_rep');
