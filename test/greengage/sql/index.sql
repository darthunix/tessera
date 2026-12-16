-- Tessera's scan of heap tables by an index, by an index alone and by a
-- bitmap on the segments: TessHeapScan over the core's index scan or
-- index-only scan, or over the plan of a bitmap, under a grouping, at
-- the top of a query, in the index's order merged by the Gather Motion,
-- with a key an InitPlan computes, and on a nested loop's inner side,
-- read again; a partial index read by the index alone, a GiST index
-- too; bitmaps combined by AND and OR, and one too large to keep each
-- row, its pages counted on a segment; rows updated after the last
-- VACUUM; fewer rows than the gate on a segment, a table with a dropped
-- column, Greengage's bitmap index and append-optimized tables, left to
-- the core. Each query runs with Tessera on and off: the rows are the
-- same, and the plan shows TessHeapScan over the core's scan, or the
-- core's scan under the pack node.
-- spec: greengage/Heap tables by an index and by a bitmap
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all
-- The bitmaps come last: until then the index scans compete with
-- Tessera's full scan alone.
SET enable_bitmapscan = off;

-- By an index: the core's index scan in the table's order, which the
-- node packs into batches, a segment's share of the rows above
-- tessera.index_min_rows.
CREATE TABLE index_o (id int, w int, t text) DISTRIBUTED BY (id);
INSERT INTO index_o
SELECT g, CASE WHEN g % 11 = 0 THEN NULL ELSE g % 50 END, 'o' || g
FROM generate_series(1, 300000) g;
CREATE INDEX index_o_id ON index_o (id);
VACUUM ANALYZE index_o;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_o WHERE id < 15000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), count(w), max(t) FROM index_o WHERE id < 15000$$);
-- Fewer rows than tessera.index_min_rows on each segment, though more
-- in all: the core's index scan stands.
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_o WHERE id < 2400$$) ORDER BY n;
-- At the top of a query, a clause past the index's condition.
SELECT line FROM tess_plan($$SELECT id, t FROM index_o WHERE id BETWEEN 3000 AND 12000 AND w < 10$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, t FROM index_o WHERE id BETWEEN 3000 AND 12000 AND w < 10$$);
-- In the index's order, which the Gather Motion merges.
SELECT line FROM tess_plan($$SELECT id, t FROM index_o WHERE id BETWEEN 3000 AND 12000 ORDER BY id$$) ORDER BY n;
SELECT tess_same_order($$SELECT id, t FROM index_o WHERE id BETWEEN 3000 AND 12000 ORDER BY id$$);
-- Rows updated after the last VACUUM: the index finds their old
-- versions too, which the scan leaves out.
UPDATE index_o SET t = t || 'u' WHERE id % 7 = 0;
SELECT line FROM tess_plan($$SELECT count(*), max(t), sum(length(t)) FROM index_o WHERE id < 15000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), max(t), sum(length(t)) FROM index_o WHERE id < 15000$$);

-- By an index alone: keys out of the table's order, read from the index
-- with the table's page only where the visibility map does not show it
-- all visible.
CREATE TABLE index_i (id int, k int, w int, x int) DISTRIBUTED BY (id);
INSERT INTO index_i
SELECT g, CASE WHEN g % 17 = 0 THEN NULL ELSE (g::bigint * 7919 % 300000)::int END,
	g % 50, g * 2
FROM generate_series(1, 300000) g;
CREATE INDEX index_i_k ON index_i (k);
VACUUM ANALYZE index_i;
SELECT line FROM tess_plan($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(k), count(k) FROM index_i WHERE k < 9000$$);
-- Backward, in the index's order, which the Gather Motion merges.
SELECT line FROM tess_plan($$SELECT k FROM index_i WHERE k < 9000 ORDER BY k DESC$$) ORDER BY n;
SELECT tess_same_order($$SELECT k FROM index_i WHERE k < 9000 ORDER BY k DESC$$);
-- A key an InitPlan computes, which the scan's runtime keys take: the
-- planner, which estimates a third of the rows for it, reads the table
-- whole unless sequential scans are off.
-- The plan in full shows the key in the index's condition.
SET enable_seqscan = off;
SET tessera.enable = on;
EXPLAIN (COSTS OFF) SELECT count(*), sum(k) FROM index_i WHERE k < (SELECT 9000);
RESET tessera.enable;
SELECT tess_same_rows($$SELECT count(*), sum(k) FROM index_i WHERE k < (SELECT 9000)$$);
RESET enable_seqscan;
-- A partial index read by the index alone: its predicate implies the
-- clause on w, a column the index lacks, which the core's scan leaves
-- out, and so does the filter above it; where it implies every clause,
-- the node's scan stands alone.
CREATE INDEX index_i_kw ON index_i (k) WHERE w < 25;
ANALYZE index_i;
SELECT line FROM tess_plan($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000 AND w < 25$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000 AND w < 25$$);
SET enable_seqscan = off;
SELECT line FROM tess_plan($$SELECT count(*), sum(k) FROM index_i WHERE w < 25$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(k) FROM index_i WHERE w < 25$$);
RESET enable_seqscan;
-- Pages not all visible: the scan reads them for the rows' visibility.
UPDATE index_i SET x = x + 1 WHERE id % 7 = 0;
DELETE FROM index_i WHERE id % 11 = 0;
SELECT line FROM tess_plan($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000$$);
SELECT tess_same_rows($$SELECT count(*), sum(k) FROM index_i WHERE k < 9000 AND w < 25$$);

-- On a nested loop's inner side, read again from the first for each
-- outer row of a replicated table: by an index on the segments of a
-- distributed one, by an index alone on the one segment of a replicated
-- one, where the loop runs with no Motion between it and the scan.
CREATE TABLE index_r (id int, w int, t text) DISTRIBUTED REPLICATED;
INSERT INTO index_r SELECT * FROM index_o WHERE id <= 60000;
CREATE INDEX index_r_id ON index_r (id);
CREATE TABLE index_x (x int) DISTRIBUTED REPLICATED;
INSERT INTO index_x VALUES (1), (2), (3), (4);
VACUUM ANALYZE index_r;
ANALYZE index_x;
SET enable_hashjoin = off;
SET enable_mergejoin = off;
SET enable_material = off;
SET enable_seqscan = off;
SELECT line FROM tess_plan($$SELECT x, count(t), max(t) FROM index_x JOIN index_o ON x > 0 AND index_o.id < 6000 GROUP BY x$$, true) ORDER BY n;
SELECT tess_same_rows($$SELECT x, count(t), max(t) FROM index_x JOIN index_o ON x > 0 AND index_o.id < 6000 GROUP BY x$$);
SELECT line FROM tess_plan($$SELECT x, count(id), sum(id) FROM index_x LEFT JOIN (SELECT id FROM index_r WHERE id < 2000) AS s ON x > 0 GROUP BY x$$, true) ORDER BY n;
SELECT tess_same_rows($$SELECT x, count(id), sum(id) FROM index_x LEFT JOIN (SELECT id FROM index_r WHERE id < 2000) AS s ON x > 0 GROUP BY x$$);
RESET enable_hashjoin;
RESET enable_mergejoin;
RESET enable_material;
RESET enable_seqscan;

-- A GiST index read by the index alone: an index without an order,
-- whose scan keeps the direction it is given, and which gives its rows
-- as heap tuples. Its estimate of a box is below the gate, at 0 here.
CREATE TABLE index_g (id int, p point) DISTRIBUTED BY (id);
INSERT INTO index_g SELECT g, point(g % 1000, g / 1000) FROM generate_series(1, 300000) g;
CREATE INDEX index_g_p ON index_g USING gist (p);
VACUUM ANALYZE index_g;
SET enable_seqscan = off;
SET tessera.index_min_rows = 0;
SELECT line FROM tess_plan($$SELECT p FROM index_g WHERE p <@ box '((0,0),(100,100))'$$) ORDER BY n;
SELECT tess_same_rows($$SELECT p FROM index_g WHERE p <@ box '((0,0),(100,100))'$$);
RESET tessera.index_min_rows;
RESET enable_seqscan;

-- A table with a dropped column: the core's index scan cannot give the
-- tuple as the page holds it, and the index mode is left to the core.
CREATE TABLE index_d (id int, gone int, v int, t text) DISTRIBUTED BY (id);
INSERT INTO index_d SELECT g, g, g % 100, 't' || g FROM generate_series(1, 300000) g;
CREATE INDEX index_d_id ON index_d (id);
ALTER TABLE index_d DROP COLUMN gone;
VACUUM ANALYZE index_d;
SET enable_seqscan = off;
SELECT line FROM tess_plan($$SELECT count(*), sum(v), max(t) FROM index_d WHERE id < 15000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(v), max(t) FROM index_d WHERE id < 15000$$);
RESET enable_seqscan;

-- By a bitmap: on this core the node iterates the bitmap itself and
-- hands the table one page at a time, and the filter above checks every
-- clause again. Two columns out of the table's order, whose bitmaps the
-- planner takes over their index scans.
RESET enable_bitmapscan;
CREATE TABLE index_b (id int, k int, j int, w int, t text) DISTRIBUTED BY (id);
INSERT INTO index_b
SELECT g, (g::bigint * 7919 % 300000)::int, (g::bigint * 104729 % 300000)::int,
	g % 50, 'b' || g
FROM generate_series(1, 300000) g;
CREATE INDEX index_b_k ON index_b (k);
CREATE INDEX index_b_j ON index_b (j);
VACUUM ANALYZE index_b;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 9000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 9000$$);
SELECT tess_same_rows($$SELECT id, k, t FROM index_b WHERE k < 3000$$);
-- Two bitmaps combined: by AND, whose few rows a page pass the gate at
-- 0, and by OR.
SET tessera.bitmap_page_rows = 0;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 3000 AND j < 3000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 3000 AND j < 3000$$);
RESET tessera.bitmap_page_rows;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 6000 OR j < 6000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 6000 OR j < 6000$$);
-- A bitmap too large to keep each row in a work_mem of 64 kB: it keeps
-- most pages whole, and the filter checks their rows.
SET work_mem = '64kB';
SET enable_seqscan = off;
SET enable_indexscan = off;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 60000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 60000$$);
-- The rows of the bitmap's pages count as the core counts them, a fetch
-- each, every row of a page kept whole too, where the scan reads a
-- column: both add the same to the table's statistics on the segments.
BEGIN;
SELECT sum(idx_tup_fetch) AS before FROM gp_stat_xact_user_tables
WHERE relname = 'index_b' \gset
SET LOCAL tessera.enable = on;
SELECT count(*), sum(w) FROM index_b WHERE k < 60000;
SELECT sum(idx_tup_fetch) - :before AS fetched FROM gp_stat_xact_user_tables
WHERE relname = 'index_b' \gset
SET LOCAL tessera.enable = off;
SELECT count(*), sum(w) FROM index_b WHERE k < 60000;
SELECT :fetched AS fetched_on, sum(idx_tup_fetch) - :before - :fetched AS fetched_off
FROM gp_stat_xact_user_tables WHERE relname = 'index_b';
COMMIT;
RESET work_mem;
-- An empty bitmap, its one row a page past the gate at 0.
SET tessera.bitmap_page_rows = 0;
SELECT line FROM tess_plan($$SELECT count(*), max(t) FROM index_b WHERE k < 0$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), max(t) FROM index_b WHERE k < 0$$);
RESET tessera.bitmap_page_rows;
-- Under a limit, which ends the iterator before the bitmap's end.
SELECT line FROM tess_plan($$SELECT count(t) FROM (SELECT t FROM index_b WHERE k < 9000 LIMIT 5) AS s$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(t) FROM (SELECT t FROM index_b WHERE k < 9000 LIMIT 5) AS s$$);
-- On a nested loop's inner side, read again for each outer row.
SET enable_hashjoin = off;
SET enable_mergejoin = off;
SET enable_material = off;
SELECT line FROM tess_plan($$SELECT x, count(t), max(t) FROM index_x JOIN index_b ON x > 0 AND k < 6000 GROUP BY x$$, true) ORDER BY n;
SELECT tess_same_rows($$SELECT x, count(t), max(t) FROM index_x JOIN index_b ON x > 0 AND k < 6000 GROUP BY x$$);
RESET enable_hashjoin;
RESET enable_mergejoin;
RESET enable_material;
RESET enable_indexscan;
RESET enable_seqscan;
-- On one segment, in utility mode, where EXPLAIN ANALYZE shows the
-- node's counters: the node counts the pages kept whole (lossy) and by
-- their rows (exact) as the core's scan does, and its filter removes
-- the rows the core's recheck removes. There, without Greengage's
-- Motions, the core plans a nested loop whose inner side a limit stops
-- in the middle of the bitmap and reads again for each outer row.
SELECT format('port=%s options=', current_setting('port')) AS coordinator \gset
SELECT format('port=%s options=-cgp_role=utility', port) AS segment
FROM gp_segment_configuration WHERE content = 0 AND role = 'p' \gset
\c -reuse-previous=on :segment
SET work_mem = '64kB';
SET enable_seqscan = off;
SET enable_indexscan = off;
SET tessera.enable = on;
EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF)
SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 60000;
SET tessera.enable = off;
EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF)
SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 60000;
RESET work_mem;
SET enable_hashjoin = off;
SET enable_mergejoin = off;
SET enable_material = off;
SELECT line FROM tess_plan($$SELECT x, count(t), sum(y) FROM index_x CROSS JOIN LATERAL (SELECT t, x AS y FROM index_b WHERE k < 6000 LIMIT 3) AS s GROUP BY x$$, true) ORDER BY n;
SELECT tess_same_rows($$SELECT x, count(t), sum(y) FROM index_x CROSS JOIN LATERAL (SELECT t, x AS y FROM index_b WHERE k < 6000 LIMIT 3) AS s GROUP BY x$$);
\c -reuse-previous=on :coordinator
SET optimizer = off;
SET default_statistics_target = 10000;
-- Rows updated and deleted after the last VACUUM: the bitmap names
-- their old versions too, which the table leaves out, and the new
-- versions, at the end of an update's chain or on another page. A run
-- of ids deleted leaves pages of the bitmap without a visible row
-- before pages with them.
UPDATE index_b SET t = t || 'u' WHERE id % 7 = 0;
DELETE FROM index_b WHERE id % 11 = 0 OR id BETWEEN 100001 AND 130000;
SELECT line FROM tess_plan($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 9000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(w), max(t) FROM index_b WHERE k < 9000$$);
SELECT tess_same_rows($$SELECT id, k, t FROM index_b WHERE k < 3000 OR j < 3000$$);

-- spec: greengage/Greengage's bitmap index
-- Greengage's bitmap index gives a stream of row ids in place of a
-- bitmap, alone and combined with a btree's by OR and by AND: the
-- core's scan reads it under the pack node. Read row by row, it is an
-- index like any other, and Tessera's scan reads by it.
CREATE INDEX index_b_w ON index_b USING bitmap (w);
ANALYZE index_b;
SET enable_seqscan = off;
SET enable_indexscan = off;
SELECT line FROM tess_plan($$SELECT id, count(*), sum(k) FROM index_b WHERE w = 7 GROUP BY id$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, count(*), sum(k) FROM index_b WHERE w = 7 GROUP BY id$$);
SELECT line FROM tess_plan($$SELECT id, count(*), sum(k) FROM index_b WHERE k < 3000 OR w = 7 GROUP BY id$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, count(*), sum(k) FROM index_b WHERE k < 3000 OR w = 7 GROUP BY id$$);
SELECT line FROM tess_plan($$SELECT id, count(*), sum(k) FROM index_b WHERE w = 7 AND k < 3000 GROUP BY id$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, count(*), sum(k) FROM index_b WHERE w = 7 AND k < 3000 GROUP BY id$$);
RESET enable_indexscan;
SET enable_bitmapscan = off;
SET tessera.index_min_correlation = 0;
SELECT line FROM tess_plan($$SELECT id, t FROM index_b WHERE w = 7$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, t FROM index_b WHERE w = 7$$);
RESET tessera.index_min_correlation;
RESET enable_bitmapscan;
RESET enable_indexscan;
RESET enable_seqscan;

-- spec: greengage/Append-optimized tables by an index
-- Tables append-optimized by row and by column, with rows deleted after
-- the last VACUUM, read by a bitmap and by an index alone: the core's
-- scans, under the pack node, with both planners. Under PostgreSQL's
-- planner the rows are compared one by one, a group for each row.
CREATE TABLE index_aor (id int, k int, w int, t text)
	WITH (appendoptimized = true, orientation = row) DISTRIBUTED BY (id);
CREATE TABLE index_aoc (id int, k int, w int, t text)
	WITH (appendoptimized = true, orientation = column) DISTRIBUTED BY (id);
INSERT INTO index_aor
SELECT g, (g::bigint * 7919 % 300000)::int, g % 50, 'a' || g
FROM generate_series(1, 300000) g;
INSERT INTO index_aoc SELECT * FROM index_aor;
CREATE INDEX index_aor_k ON index_aor (k);
CREATE INDEX index_aoc_k ON index_aoc (k);
VACUUM ANALYZE index_aor;
VACUUM ANALYZE index_aoc;
DELETE FROM index_aor WHERE id % 11 = 0;
DELETE FROM index_aoc WHERE id % 11 = 0;
ANALYZE index_aor;
ANALYZE index_aoc;
SELECT line FROM tess_plan($$SELECT id, sum(k), sum(w) FROM index_aor WHERE k < 9000 GROUP BY id$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, sum(k), sum(w) FROM index_aor WHERE k < 9000 GROUP BY id$$);
SELECT line FROM tess_plan($$SELECT id, sum(k), sum(w) FROM index_aoc WHERE k < 9000 GROUP BY id$$) ORDER BY n;
SELECT tess_same_rows($$SELECT id, sum(k), sum(w) FROM index_aoc WHERE k < 9000 GROUP BY id$$);
SET enable_bitmapscan = off;
SELECT line FROM tess_plan($$SELECT k, count(*) FROM index_aor WHERE k < 9000 GROUP BY k$$) ORDER BY n;
SELECT tess_same_rows($$SELECT k, count(*) FROM index_aor WHERE k < 9000 GROUP BY k$$);
SELECT line FROM tess_plan($$SELECT k, count(*) FROM index_aoc WHERE k < 9000 GROUP BY k$$) ORDER BY n;
SELECT tess_same_rows($$SELECT k, count(*) FROM index_aoc WHERE k < 9000 GROUP BY k$$);
RESET enable_bitmapscan;
-- GPORCA plans them so too, and Tessera puts its nodes above.
SET optimizer = on;
SET tessera.enable = on;
EXPLAIN (COSTS OFF) SELECT count(*), sum(k), sum(w) FROM index_aor WHERE k < 9000;
SELECT count(*), sum(k), sum(w) FROM index_aor WHERE k < 9000;
EXPLAIN (COSTS OFF) SELECT count(*), sum(k), sum(w) FROM index_aoc WHERE k < 9000;
SELECT count(*), sum(k), sum(w) FROM index_aoc WHERE k < 9000;
EXPLAIN (COSTS OFF) SELECT count(*), sum(k) FROM index_aor WHERE k < 9000;
SELECT count(*), sum(k) FROM index_aor WHERE k < 9000;
EXPLAIN (COSTS OFF) SELECT count(*), sum(k) FROM index_aoc WHERE k < 9000;
SELECT count(*), sum(k) FROM index_aoc WHERE k < 9000;
SET tessera.enable = off;
SELECT count(*), sum(k), sum(w) FROM index_aor WHERE k < 9000;
SELECT count(*), sum(k), sum(w) FROM index_aoc WHERE k < 9000;
SELECT count(*), sum(k) FROM index_aor WHERE k < 9000;
SELECT count(*), sum(k) FROM index_aoc WHERE k < 9000;
RESET tessera.enable;
SET optimizer = off;

DROP TABLE index_aor;
DROP TABLE index_aoc;
DROP TABLE index_b;
DROP TABLE index_o;
DROP TABLE index_i;
DROP TABLE index_d;
DROP TABLE index_g;
DROP TABLE index_r;
DROP TABLE index_x;
