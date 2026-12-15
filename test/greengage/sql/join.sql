-- Tessera's hash join on the segments, with the Motions the core places
-- for it: rows of both sides moved by the key, a small side sent to
-- every segment, a replicated side, sides already together on the key
-- of distribution; every type of join, keys with NULLs, of two columns
-- and of text, residual clauses; an empty side, and an inner one that
-- leaves the outer side behind its Motion unread; a LIMIT that stops
-- the join early; three tables; partitions the join's keys prune, and
-- those the core's Partition Selector prunes; spilled to disk past
-- statement_mem. Rows it writes to a table land on the segments the
-- table's distribution names; rows it deletes and updates are those the
-- core's join finds; a catalog's rows. Each query runs with Tessera off, then on:
-- the digest of its rows is the same, and the plan shows Tessera's nodes.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- jo (60000 rows) and ji (40000), both by k, joined on a: 0..4999 in jo,
-- 1000..5999 in ji, so that each side has keys the other lacks, and
-- NULLs in both; b of 7 for a key of two columns, which matches some of
-- a's pairs; text keys with NULLs,
-- of 40 bytes and more for every fifth value. js: 40 rows, of keys a
-- partly past jo's. jrep: the same, replicated. jr: rows of ji at
-- random.
CREATE TABLE jo (k int, a int, b int, t text, v bigint) DISTRIBUTED BY (k);
INSERT INTO jo
SELECT i, CASE WHEN i % 101 = 0 THEN NULL ELSE i % 5000 END, i % 7,
	CASE WHEN i % 103 = 0 THEN NULL WHEN i % 3000 % 5 = 0 THEN repeat('p', 40) || i % 3000
		ELSE 'k' || i % 3000 END,
	i::bigint * 1000000007
FROM generate_series(1, 60000) i;
CREATE TABLE ji (k int, a int, b int, t text, w bigint) DISTRIBUTED BY (k);
INSERT INTO ji
SELECT i, CASE WHEN i % 89 = 0 THEN NULL ELSE 1000 + i % 5000 END, i % 7,
	CASE WHEN i % 107 = 0 THEN NULL WHEN (500 + i % 3000) % 5 = 0 THEN repeat('p', 40) || 500 + i % 3000
		ELSE 'k' || 500 + i % 3000 END,
	i
FROM generate_series(1, 40000) i;
CREATE TABLE js (a int, b int, t text) DISTRIBUTED BY (a);
INSERT INTO js SELECT i * 197, i % 37, 'k' || i * 31 FROM generate_series(1, 40) i;
CREATE TABLE jrep (LIKE js) DISTRIBUTED REPLICATED;
INSERT INTO jrep SELECT * FROM js;
CREATE TABLE jr (LIKE ji) DISTRIBUTED RANDOMLY;
INSERT INTO jr SELECT * FROM ji;
ANALYZE jo;
ANALYZE ji;
ANALYZE js;
ANALYZE jrep;
ANALYZE jr;

-- Every type of join on a, with the Motions the core places for it: the
-- digest of the joined rows, their columns and the NULLs of a side not
-- matched.
\set q 'SELECT count(*), count(o.k), count(i.k), sum(hashtext((o.k, o.t, i.k, i.t, i.w)::text)::bigint) FROM jo o JOIN ji i ON o.a = i.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(o.k), count(i.k), sum(hashtext((o.k, o.t, i.k, i.t, i.w)::text)::bigint) FROM jo o LEFT JOIN ji i ON o.a = i.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(o.k), count(i.k), sum(hashtext((o.k, i.k)::text)::bigint) FROM jo o RIGHT JOIN ji i ON o.a = i.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(o.k), count(i.k), sum(hashtext((o.k, o.t, i.k, i.t, i.w)::text)::bigint) FROM jo o FULL JOIN ji i ON o.a = i.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(o.k::text)::bigint) FROM jo o WHERE EXISTS (SELECT 1 FROM ji i WHERE i.a = o.a)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(o.k::text)::bigint) FROM jo o WHERE NOT EXISTS (SELECT 1 FROM ji i WHERE i.a = o.a)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
-- NOT IN of a column that can be NULL, whose comparison the core wraps
-- for NULLs and whose inner side it sends to every segment: the node
-- applies the core's rules on each. jo's rows with a NULL a are left
-- out, as the inner side has rows; an empty inner side leaves them in;
-- a NULL among the inner rows leaves no row: on every segment, from one
-- segment only, and in batches of NULLs alone.
\set q 'SELECT count(*), sum(hashtext(o.k::text)::bigint) FROM jo o WHERE o.a NOT IN (SELECT a FROM ji WHERE a IS NOT NULL)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE o.a NOT IN (SELECT a FROM ji WHERE k < 0)');
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE o.a NOT IN (SELECT a FROM ji)');
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE o.a NOT IN (SELECT a FROM ji WHERE a IS NOT NULL OR k = 89)');
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE o.a NOT IN (SELECT a FROM ji WHERE a IS NULL)');
-- An inner side that every segment holds whole needs no Motion.
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE o.a NOT IN (SELECT a FROM jrep)');
-- Where the core moved the inner side by a constant of the key's class
-- instead, nothing tells the node that a segment sees the whole side,
-- and the join stays the core's.
\set q 'SELECT count(*), sum(o.k) FROM jo o WHERE o.k = 5 AND o.a NOT IN (SELECT a FROM ji i WHERE i.k = 5)'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_rows(:'q');
-- Read again in a correlated subquery, whose join keeps its table over
-- the scans: without an inner NULL, and with one, where every scan
-- returns no row. The core's join returns rows there from its second
-- scan on, so the rows are compared with those of the same query
-- written without NOT IN, which the core computes.
SELECT line FROM tess_plan('SELECT s.a, (SELECT count(*) FROM jo o WHERE o.b = s.b AND o.a NOT IN (SELECT a FROM ji WHERE a IS NOT NULL)) FROM js s') ORDER BY n;
SELECT count(*), sum(c) FROM (SELECT s.a, (SELECT count(*) FROM jo o WHERE o.b = s.b AND o.a NOT IN (SELECT a FROM ji WHERE a IS NOT NULL)) c FROM js s) x;
SELECT count(*), sum(c) FROM (SELECT s.a, (SELECT count(*) FROM jo o WHERE o.b = s.b AND o.a NOT IN (SELECT a FROM ji)) c FROM js s) x;
SET tessera.enable = off;
SELECT count(*), sum(c) FROM (SELECT s.a, (SELECT count(*) FROM jo o WHERE o.b = s.b AND o.a IS NOT NULL AND NOT EXISTS (SELECT 1 FROM ji i WHERE i.a = o.a)) c FROM js s) x;
SELECT count(*), sum(c) FROM (SELECT s.a, (SELECT count(*) FROM jo o WHERE o.b = s.b AND o.a IS NOT NULL AND NOT EXISTS (SELECT 1 FROM ji i WHERE i.a = o.a) AND NOT EXISTS (SELECT 1 FROM ji WHERE a IS NULL)) c FROM js s) x;
SET tessera.enable = on;

-- NOT IN of one column declared NOT NULL, which Greengage plans as a
-- hash join of its own type: the node runs it as an anti join with the
-- core's rules for NULLs, under the Motions the core placed. jn_o (30000
-- rows) and jn_i (20000), by k: a of 0..4999 and of 1000..5999. A
-- grouping over a join and a NOT IN, as TPC-H's Q16; an inner side of
-- one value, which the other segments lack when the core moves it by
-- the key, and of no row.
CREATE TABLE jn_o (k int NOT NULL, a int NOT NULL, b int NOT NULL) DISTRIBUTED BY (k);
INSERT INTO jn_o SELECT i, i % 5000, i % 7 FROM generate_series(1, 30000) i;
CREATE TABLE jn_i (k int NOT NULL, a int NOT NULL, b int NOT NULL) DISTRIBUTED BY (k);
INSERT INTO jn_i SELECT i, 1000 + i % 5000, i % 7 FROM generate_series(1, 20000) i;
ANALYZE jn_o;
ANALYZE jn_i;
SELECT line FROM tess_plan('SELECT count(*), sum(o.k) FROM jn_o o WHERE o.a NOT IN (SELECT a FROM jn_i)') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jn_o o WHERE o.a NOT IN (SELECT a FROM jn_i)');
SELECT line FROM tess_plan('SELECT o.b, count(*), count(DISTINCT o.a) FROM jn_o o JOIN jn_i d ON d.k = o.k WHERE o.a NOT IN (SELECT a FROM jn_i WHERE b = 3) GROUP BY o.b') ORDER BY n;
SELECT tess_same_rows('SELECT o.b, count(*), count(DISTINCT o.a) FROM jn_o o JOIN jn_i d ON d.k = o.k WHERE o.a NOT IN (SELECT a FROM jn_i WHERE b = 3) GROUP BY o.b');
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jn_o o WHERE o.a NOT IN (SELECT a FROM jn_i WHERE a = 1234)');
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jn_o o WHERE o.a NOT IN (SELECT a FROM jn_i WHERE k < 0)');
-- The same past a statement_mem of 3 MB: 600000 rows against a column
-- of 300000 values, half of them past the outer side's. With no
-- temporary file allowed, the query fails: it spills.
CREATE TABLE jn_big (k int NOT NULL, a int NOT NULL, c int NOT NULL, late int, early int) DISTRIBUTED BY (k);
INSERT INTO jn_big SELECT i, i % 300000, 150000 + i % 300000,
	CASE WHEN i > 599990 THEN NULL ELSE 150000 + i % 300000 END,
	CASE WHEN i % 1000 = 1 THEN NULL ELSE 150000 + i % 300000 END
FROM generate_series(1, 600000) i;
ANALYZE jn_big;
SET statement_mem = '3MB';
\set q 'SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT c FROM jn_big)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
-- Columns that can be NULL, the inner side sent to every segment and
-- spilled there: without a NULL; with NULLs in its last rows, which
-- come after the spill began; with NULLs from its first rows on, where
-- the join ends while the Motion below still sends. With no temporary
-- file allowed, the first two fail, as they spill, and the third ends
-- before it would.
\set q 'SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT late FROM jn_big WHERE late IS NOT NULL)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT late FROM jn_big);
SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT early FROM jn_big);
RESET temp_file_limit;
SELECT tess_same_rows('SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT late FROM jn_big)');
SELECT tess_same_rows('SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT early FROM jn_big)');
SELECT tess_same_rows('SELECT count(*), sum(x.k) FROM jn_big x WHERE x.a NOT IN (SELECT c FROM jn_big)');
RESET statement_mem;
-- NOT IN, which the core computes.
-- Two columns at once, declared NOT NULL and not: the core's join, whose
-- rules look at all the keys of a row.
SELECT line FROM tess_plan('SELECT count(*), sum(o.k) FROM jn_o o WHERE (o.a, o.b) NOT IN (SELECT a, b FROM jn_i)') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jn_o o WHERE (o.a, o.b) NOT IN (SELECT a, b FROM jn_i)');
SELECT line FROM tess_plan('SELECT count(*), sum(o.k) FROM jo o WHERE (o.a, o.b) NOT IN (SELECT a, b FROM ji WHERE a IS NOT NULL)') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(o.k) FROM jo o WHERE (o.a, o.b) NOT IN (SELECT a, b FROM ji WHERE a IS NOT NULL)');
DROP TABLE jn_o, jn_i, jn_big;

-- Keys of two columns and of text, long ones included; a residual
-- clause that rejects some of the pairs of a key, in an inner join, in
-- a left one, whose rows it leaves without a match, and in an anti one.
\set q 'SELECT count(*), count(i.k), sum(hashtext((o.k, i.k)::text)::bigint) FROM jo o LEFT JOIN ji i ON o.a = i.a AND o.b = i.b'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(i.k), sum(hashtext((o.k, i.k, i.t)::text)::bigint) FROM jo o JOIN ji i ON o.t = i.t'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(i.k), sum(hashtext((o.k, i.k)::text)::bigint) FROM jo o JOIN ji i ON o.a = i.a AND o.k % 11 > i.k % 7'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(i.k), sum(hashtext((o.k, i.k)::text)::bigint) FROM jo o LEFT JOIN ji i ON o.a = i.a AND o.k % 11 > i.k % 7'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(o.k::text)::bigint) FROM jo o WHERE NOT EXISTS (SELECT 1 FROM ji i WHERE i.a = o.a AND o.k % 11 > i.k % 7)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- The small side sent to every segment, as inner side; a replicated
-- inner side, read where the outer one is; a replicated side preserved
-- by an outer join, whose 15 rows without a match come once, which the
-- core joins; the key of distribution on both sides, which no Motion
-- moves; a side at random.
\set q 'SELECT count(*), sum(hashtext((o.k, s.a)::text)::bigint) FROM jo o JOIN js s ON o.b = s.b'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext((o.k, r.a)::text)::bigint) FROM jo o JOIN jrep r ON o.b = r.b'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), count(o.k), sum(hashtext((r.a, o.k)::text)::bigint) FROM jrep r LEFT JOIN jo o ON o.a = r.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext((o.k, i.w)::text)::bigint) FROM jo o JOIN ji i ON o.k = i.k'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
\set q 'SELECT count(*), sum(hashtext((o.k, r.k)::text)::bigint) FROM jo o JOIN jr r ON o.a = r.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- Three tables: a join over a join, a Motion between them.
\set q 'SELECT count(*), sum(hashtext((o.k, i.k, s.a)::text)::bigint) FROM jo o JOIN ji i ON o.a = i.a JOIN js s ON i.b = s.b'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- An empty outer side, which an InitPlan's bound empties when the query
-- runs, behind its Motion: the small inner side of a full join comes
-- whole, without a match.
\set q 'SELECT count(*), count(o.k), sum(hashtext(s.a::text)::bigint) FROM (SELECT * FROM jo WHERE v > (SELECT max(v) FROM jo)) o FULL JOIN js s ON o.a = s.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- An empty inner side, which an InitPlan's bound empties when the query
-- runs: the join reads none of the outer side, whose Motion it stops;
-- then a query of the same tables.
\set q 'SELECT count(*) FROM (SELECT * FROM jo WHERE k <= 12000) o JOIN ji i ON o.a = i.a WHERE i.w > (SELECT max(w) FROM ji)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
SELECT count(*) FROM jo o JOIN ji i ON o.a = i.a WHERE i.w < 100;

-- A LIMIT that stops the join before its end, the Motions below it
-- left; then a query of the same tables, with Tessera off and on.
SET tessera.enable = on;
SELECT line FROM tess_plan('SELECT count(*) FROM (SELECT o.k FROM jo o JOIN ji i ON o.a = i.a LIMIT 10) s') ORDER BY n;
SELECT count(*) FROM (SELECT o.k FROM jo o JOIN ji i ON o.a = i.a LIMIT 10) s;
\set q 'SELECT count(*), sum(hashtext((o.k, i.k)::text)::bigint) FROM jo o JOIN ji i ON o.a = i.a WHERE i.w < 100'
:q;
SET tessera.enable = off;
:q;

-- Partitions by a, of every kind, with the rows of each a on one
-- segment: keys of the inner side in the first and the third, which
-- the join prunes the others by: their nodes never run. (TessPack
-- reads an append-optimized table itself, never running the Seq Scan
-- under it: its own node is the one that runs or not.)
CREATE TABLE jp (a int, v bigint) DISTRIBUTED BY (a) PARTITION BY RANGE (a);
CREATE TABLE jp_1 PARTITION OF jp FOR VALUES FROM (0) TO (1000);
CREATE TABLE jp_2 PARTITION OF jp FOR VALUES FROM (1000) TO (2000)
WITH (appendoptimized = true);
CREATE TABLE jp_3 PARTITION OF jp FOR VALUES FROM (2000) TO (3000)
WITH (appendoptimized = true, orientation = column);
CREATE TABLE jp_rest PARTITION OF jp DEFAULT;
INSERT INTO jp SELECT i % 5000, i FROM generate_series(1, 50000) i;
CREATE TABLE jkeys (a int) DISTRIBUTED BY (a);
INSERT INTO jkeys VALUES (500), (2500);
ANALYZE jp;
ANALYZE jkeys;
\set q 'SELECT count(*), sum(p.v) FROM jp p JOIN jkeys j ON p.a = j.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
-- A third table joined above by another column, and the rows sorted by
-- an aggregate, then by a window function, which the planner keeps
-- among the expressions it knows equal: the check for a join above that
-- may prune the partitions reads past them.
\set q 'SELECT j.a, count(*), sum(p.v) FROM jp p JOIN jkeys j ON p.a = j.a JOIN jkeys k ON k.a = p.v GROUP BY j.a ORDER BY sum(p.v)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
\set q 'SELECT j.a, p.v, row_number() OVER (ORDER BY p.v DESC) AS r FROM jp p JOIN jkeys j ON p.a = j.a JOIN jkeys k ON k.a = p.v ORDER BY r'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;

-- Partitions by a text key, which Tessera's join does not prune: the
-- core's join and its Partition Selector, whose pruned partitions never
-- run, over Tessera's scans.
CREATE TABLE jpt (t text, v bigint) DISTRIBUTED BY (t) PARTITION BY LIST (t);
CREATE TABLE jpt_a PARTITION OF jpt FOR VALUES IN ('a1', 'a2');
CREATE TABLE jpt_b PARTITION OF jpt FOR VALUES IN ('b1', 'b2');
CREATE TABLE jpt_c PARTITION OF jpt FOR VALUES IN ('c1', 'c2');
INSERT INTO jpt SELECT (ARRAY['a1', 'a2', 'b1', 'b2', 'c1', 'c2'])[1 + i % 6], i
FROM generate_series(1, 30000) i;
CREATE TABLE jtkeys (t text) DISTRIBUTED BY (t);
INSERT INTO jtkeys VALUES ('a2'), ('c1');
ANALYZE jpt;
ANALYZE jtkeys;
\set q 'SELECT count(*), sum(p.v) FROM jpt p JOIN jtkeys j ON p.t = j.t'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- Spilled past a statement_mem of 3 MB: 600000 rows joined with
-- themselves on a key of two rows each, both sides moved by it, 200000
-- rows to build on each segment. With no temporary file allowed, the
-- query fails: it spills.
CREATE TABLE jbig (k int, a int, w bigint) DISTRIBUTED BY (k);
INSERT INTO jbig SELECT i, i % 300000, i FROM generate_series(1, 600000) i;
ANALYZE jbig;
SET statement_mem = '3MB';
\set q 'SELECT count(*), sum(hashtext((x.k, y.w)::text)::bigint) FROM jbig x JOIN jbig y ON x.a = y.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET temp_file_limit = 0;
:q;
RESET temp_file_limit;
RESET statement_mem;

-- A semi join the core plans as an inner join, whose pairs its Unique
-- above dedupes by the id of a row of the side it sends to every segment
-- (JOIN_DEDUP_SEMI_REVERSE): the join carries the id its inner side
-- computed, TessHeapScan, TessFilter or TessHashJoin, through two pairs
-- a row of jbig; a replicated side sent from one segment; a Unique by
-- sort; the join spilled past a statement_mem of 3 MB.
SELECT tess_same_rows('SELECT * FROM js WHERE a IN (SELECT a FROM jbig)');
SELECT line FROM tess_plan('SELECT * FROM js WHERE a IN (SELECT a FROM jbig)', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT * FROM js WHERE b < 30 AND a IN (SELECT a FROM jbig)');
SELECT tess_same_rows('SELECT s.a, r.t FROM js s JOIN jrep r ON s.b = r.b WHERE s.a IN (SELECT a FROM jbig)');
SELECT line FROM tess_plan('SELECT s.a, r.t FROM js s JOIN jrep r ON s.b = r.b WHERE s.a IN (SELECT a FROM jbig)') ORDER BY n;
SELECT tess_same_rows('SELECT * FROM jrep WHERE a IN (SELECT a FROM jbig)');
SELECT line FROM tess_plan('SELECT * FROM jrep WHERE a IN (SELECT a FROM jbig)') ORDER BY n;
SET enable_hashagg = off;
SELECT tess_same_rows('SELECT * FROM js WHERE a IN (SELECT a FROM jbig)');
SELECT line FROM tess_plan('SELECT * FROM js WHERE a IN (SELECT a FROM jbig)') ORDER BY n;
RESET enable_hashagg;
SET statement_mem = '3MB';
SELECT tess_same_rows('SELECT k, v FROM jo WHERE a IN (SELECT a FROM jbig)');
SELECT line FROM tess_plan('SELECT k, v FROM jo WHERE a IN (SELECT a FROM jbig)') ORDER BY n;
SET tessera.enable = on;
SET temp_file_limit = 0;
SELECT count(*), sum(v) FROM jo WHERE a IN (SELECT a FROM jbig);
RESET temp_file_limit;
RESET statement_mem;

-- Rows written to a table distributed by a column of the inner side:
-- each lands where the core's own plan puts it.
SET tessera.enable = off;
CREATE TABLE jout_core AS SELECT o.k, i.k AS ik, i.w FROM jo o JOIN ji i ON o.a = i.a
DISTRIBUTED BY (ik);
SET tessera.enable = on;
SELECT line FROM tess_plan('CREATE TABLE jout AS SELECT o.k, i.k AS ik, i.w FROM jo o JOIN ji i ON o.a = i.a DISTRIBUTED BY (ik)') ORDER BY n;
CREATE TABLE jout AS SELECT o.k, i.k AS ik, i.w FROM jo o JOIN ji i ON o.a = i.a
DISTRIBUTED BY (ik);
-- Read without Tessera.
SET tessera.enable = off;
SELECT count(*) AS misplaced FROM (
	(SELECT gp_segment_id, k, ik, w FROM jout EXCEPT ALL
	 SELECT gp_segment_id, k, ik, w FROM jout_core) UNION ALL
	(SELECT gp_segment_id, k, ik, w FROM jout_core EXCEPT ALL
	 SELECT gp_segment_id, k, ik, w FROM jout)) d;

-- Rows deleted and updated through a join: the Explicit Redistribute
-- Motion above it sends each row back to the segment that holds it, by
-- the system columns the join carries; an update of the key of
-- distribution splits each row into a deletion and an insertion, and
-- each row may match one row only. Each table the same as the core's
-- after, row by row and segment by segment. jdml_u is by the key of the
-- join, which only the target's rows cross a Motion for; jdml_v, small,
-- is sent to every segment. Only the rows of every seventh a match.
CREATE TABLE jdml_on (k int, a int, b bigint) DISTRIBUTED BY (k);
INSERT INTO jdml_on SELECT i, i % 100, i FROM generate_series(1, 20000) i;
CREATE TABLE jdml_off AS SELECT * FROM jdml_on DISTRIBUTED BY (k);
CREATE TABLE jdml_u (k int, a int, c int) DISTRIBUTED BY (a);
INSERT INTO jdml_u SELECT i, i % 100, i % 100 % 7 FROM generate_series(1, 5000) i;
CREATE TABLE jdml_v AS SELECT a, a % 7 AS c FROM generate_series(0, 99) a DISTRIBUTED BY (a);
ANALYZE jdml_on;
ANALYZE jdml_off;
ANALYZE jdml_u;
ANALYZE jdml_v;
SELECT line FROM tess_plan('DELETE FROM jdml_on USING jdml_u u WHERE jdml_on.a = u.a AND u.c = 3 AND jdml_on.b < 100') ORDER BY n;
SELECT line FROM tess_plan('UPDATE jdml_on SET b = jdml_on.b + 1000000 FROM jdml_u u WHERE jdml_on.a = u.a AND u.c = 3 AND jdml_on.b BETWEEN 100 AND 300') ORDER BY n;
SELECT line FROM tess_plan('UPDATE jdml_on SET k = jdml_on.k + 100000 FROM jdml_v v WHERE jdml_on.a = v.a AND v.c = 3 AND jdml_on.b BETWEEN 300 AND 500') ORDER BY n;
SET tessera.enable = on;
DELETE FROM jdml_on USING jdml_u u WHERE jdml_on.a = u.a AND u.c = 3 AND jdml_on.b < 100;
UPDATE jdml_on SET b = jdml_on.b + 1000000 FROM jdml_u u WHERE jdml_on.a = u.a AND u.c = 3 AND jdml_on.b BETWEEN 100 AND 300;
UPDATE jdml_on SET k = jdml_on.k + 100000 FROM jdml_v v WHERE jdml_on.a = v.a AND v.c = 3 AND jdml_on.b BETWEEN 300 AND 500;
SET tessera.enable = off;
DELETE FROM jdml_off USING jdml_u u WHERE jdml_off.a = u.a AND u.c = 3 AND jdml_off.b < 100;
UPDATE jdml_off SET b = jdml_off.b + 1000000 FROM jdml_u u WHERE jdml_off.a = u.a AND u.c = 3 AND jdml_off.b BETWEEN 100 AND 300;
UPDATE jdml_off SET k = jdml_off.k + 100000 FROM jdml_v v WHERE jdml_off.a = v.a AND v.c = 3 AND jdml_off.b BETWEEN 300 AND 500;
SELECT count(*) AS rows, count(*) FILTER (WHERE b > 1000000) AS updated,
	count(*) FILTER (WHERE k > 100000) AS moved FROM jdml_on;
SELECT count(*) AS differ FROM (
	(SELECT gp_segment_id, * FROM jdml_on EXCEPT ALL SELECT gp_segment_id, * FROM jdml_off) UNION ALL
	(SELECT gp_segment_id, * FROM jdml_off EXCEPT ALL SELECT gp_segment_id, * FROM jdml_on)) d;

-- A catalog's rows joined with a table's.
SELECT line FROM tess_plan('SELECT a.attname, count(*), sum(o.v) FROM jo o JOIN pg_attribute a ON a.attnum = o.b AND a.attrelid = ''jo''::regclass GROUP BY 1') ORDER BY n;
SELECT tess_same_rows('SELECT a.attname, count(*), sum(o.v) FROM jo o JOIN pg_attribute a ON a.attnum = o.b AND a.attrelid = ''jo''::regclass GROUP BY 1');
