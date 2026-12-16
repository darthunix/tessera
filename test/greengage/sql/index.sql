-- Tessera's scan of heap tables by an index and by an index alone on the
-- segments: TessHeapScan over the core's index scan or index-only scan,
-- under a grouping, at the top of a query, in the index's order merged
-- by the Gather Motion, with a key an InitPlan computes, and on a nested
-- loop's inner side, read again; a partial index read by the index
-- alone, a GiST index too; rows updated after the last VACUUM; fewer
-- rows than the gate on a segment and a table with a dropped column,
-- left to the core. Each query runs with
-- Tessera on and off: the rows are the same, and the plan shows
-- TessHeapScan over the core's scan.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all
-- Bitmaps are the task of another suite: here the index scans compete
-- with Tessera's full scan alone.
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

DROP TABLE index_o;
DROP TABLE index_i;
DROP TABLE index_d;
DROP TABLE index_g;
DROP TABLE index_r;
DROP TABLE index_x;
