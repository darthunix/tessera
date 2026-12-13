-- Set operations on Greengage. UNION without ALL is grouping of the
-- branches' rows by every column: TessAgg groups them where the core's
-- HashAggregate would, over the Redistribute Motion that brings the
-- copies of a row to one segment, or over the Append of branches that
-- are on every segment alike. INTERSECT and EXCEPT: TessAgg in place
-- of the core's SetOp, over its two sides. Each query runs with
-- Tessera on and off, and the rows are compared in any order
-- (tess_same_rows); the plans show the first branch's columns in place
-- of the set operation's.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- st_a: 30000 rows by k; a of 1000 values and NULL, b of 50 and NULL,
-- t of 500 texts. st_b: the same columns of other rows, by a, so that
-- the branches' rows meet on no segment. st_r: 2000 rows, replicated.
-- st_ao: st_b append-optimized, by k.
CREATE TABLE st_a (k int, a int, b bigint, t text) DISTRIBUTED BY (k);
INSERT INTO st_a SELECT i, CASE WHEN i % 17 = 0 THEN NULL ELSE i % 1000 END,
	CASE WHEN i % 13 = 0 THEN NULL ELSE i % 50 END, md5((i % 500)::text)
FROM generate_series(1, 30000) i;
CREATE TABLE st_b (k int, a int, b bigint, t text) DISTRIBUTED BY (a);
INSERT INTO st_b SELECT i, CASE WHEN i % 19 = 0 THEN NULL ELSE i % 1500 END,
	CASE WHEN i % 11 = 0 THEN NULL ELSE i % 70 END, md5((i % 700)::text)
FROM generate_series(1, 30000) i;
CREATE TABLE st_r AS SELECT * FROM st_a WHERE k <= 2000 DISTRIBUTED REPLICATED;
CREATE TABLE st_ao WITH (appendoptimized = true) AS SELECT * FROM st_b DISTRIBUTED BY (k);
ANALYZE st_a;
ANALYZE st_b;
ANALYZE st_r;
ANALYZE st_ao;
SET tessera.enable = on;

-- Two columns of words; NULL is a value of its own, duplicates within a
-- branch and across them.
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION SELECT a, b FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a UNION SELECT a, b FROM st_b');
-- Three branches, one Append: one append-optimized, one replicated,
-- under a Result the core puts over it.
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao UNION SELECT b, a FROM st_r') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao UNION SELECT b, a FROM st_r');
-- One column: the core's grouping costs less than the node's batches of
-- the rows from the Motion and its grouping of them.
SELECT line FROM tess_plan('SELECT a FROM st_a UNION SELECT a FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT a FROM st_a UNION SELECT a FROM st_b');
-- Branches of int and bigint: the first branch casts its column.
SELECT line FROM tess_plan('SELECT a, k FROM st_a UNION SELECT b, k FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT a, k FROM st_a UNION SELECT b, k FROM st_b');
-- Replicated branches: the rows of one segment, grouped there.
SELECT line FROM tess_plan('SELECT a, b FROM st_r UNION SELECT b, a FROM st_r') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_r UNION SELECT b, a FROM st_r');
-- Text, through the node's dictionary: the core's grouping costs less
-- here (below, under a small work_mem, the node's).
SELECT line FROM tess_plan('SELECT t FROM st_a UNION SELECT t FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT t FROM st_a UNION SELECT t FROM st_b');
-- A branch's constant column: the core's (see test/sql/union.sql).
SELECT line FROM tess_plan('SELECT a, 1 FROM st_a UNION SELECT a, 2 FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT a, 1 FROM st_a UNION SELECT a, 2 FROM st_b');
-- A catalog's branch: the rows of the other gathered, grouped on the
-- coordinator.
SELECT line FROM tess_plan('SELECT a, b FROM st_a WHERE a < 5 UNION SELECT attnum::int, attlen::bigint FROM pg_attribute WHERE attrelid = ''st_a''::regclass') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a WHERE a < 5 UNION SELECT attnum::int, attlen::bigint FROM pg_attribute WHERE attrelid = ''st_a''::regclass');
-- Read on one segment, by the key of distribution in both branches.
SELECT line FROM tess_plan('SELECT k, a FROM st_a WHERE k = 7 UNION SELECT k, b::int FROM st_a WHERE k = 7') ORDER BY n;
SELECT tess_same_rows('SELECT k, a FROM st_a WHERE k = 7 UNION SELECT k, b::int FROM st_a WHERE k = 7');

-- Above: an aggregate over a UNION in a subquery; a limit with no order.
SELECT line FROM tess_plan('SELECT count(*), sum(a), sum(b) FROM (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) s') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(a), sum(b) FROM (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) s');
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION SELECT a, b FROM st_b LIMIT 10') ORDER BY n;
SELECT count(*) FROM (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b LIMIT 10) s;
-- In a common table expression read twice; under IN; written by INSERT
-- into a table of another key, the Motion above its subquery's scan.
SELECT line FROM tess_plan('WITH w AS (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) SELECT count(*) FROM w x JOIN w y ON x.a = y.b') ORDER BY n;
SELECT tess_same_rows('WITH w AS (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) SELECT count(*) FROM w x JOIN w y ON x.a = y.b');
SELECT line FROM tess_plan('SELECT count(*) FROM st_r WHERE (a, b) IN (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b)') ORDER BY n;
SELECT tess_same_rows('SELECT count(*) FROM st_r WHERE (a, b) IN (SELECT a, b FROM st_a UNION SELECT a, b FROM st_b)');
CREATE TABLE st_ins (a int, b bigint) DISTRIBUTED BY (b);
INSERT INTO st_ins SELECT a, b FROM st_a UNION SELECT a, b FROM st_b;
SELECT count(*), sum(a), sum(b) FROM st_ins;
DROP TABLE st_ins;
-- A UNION within UNION ALL, whose Append reads its columns by position.
SELECT line FROM tess_plan('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) UNION ALL SELECT a, b FROM st_ao') ORDER BY n;
SELECT tess_same_rows('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_b) UNION ALL SELECT a, b FROM st_ao');
-- Where the core looks the set operation's columns up among the targets
-- below by expression, TessAgg stands under the core's Append of one
-- child, whose targets are the operation's own, and which the finished
-- plan no longer holds: ORDER BY, whose Motion merges the sorted rows,
-- by a column whose type differs between the branches too; CREATE TABLE
-- AS, whose Motion distributes them by a column not the first, each row
-- on the segment the core's own plan puts it, or at random, the rows
-- the same; a materialized view, refreshed after its inputs change,
-- whose rows are the query's and on the segments of the core's view. A
-- recursive union's stays the core's.
\set q 'SELECT a, b FROM st_a UNION SELECT a, b FROM st_b ORDER BY a, b'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_order(:'q');
\set q 'SELECT a, k FROM st_a UNION SELECT b, k FROM st_b ORDER BY a DESC, k'
SELECT line FROM tess_plan(:'q') ORDER BY n;
SELECT tess_same_order(:'q');
SELECT line FROM tess_plan('CREATE TABLE st_c AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED BY (b)') ORDER BY n;
SET tessera.enable = off;
CREATE TABLE st_c_core AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED BY (b);
SET tessera.enable = on;
CREATE TABLE st_c AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED BY (b);
CREATE TABLE st_rnd AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED RANDOMLY;
SET tessera.enable = off;
SELECT (SELECT count(*) FROM st_c) AS rows,
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_c
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_c_core) d) AS not_in_core,
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_c_core
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_c) d) AS not_in_node,
	(SELECT count(*) FROM (SELECT a, b FROM st_rnd EXCEPT ALL SELECT a, b FROM st_c_core) d) +
	(SELECT count(*) FROM (SELECT a, b FROM st_c_core EXCEPT ALL SELECT a, b FROM st_rnd) d) AS random_apart;
DROP TABLE st_c, st_c_core, st_rnd;
CREATE TABLE st_m1 AS SELECT a, b FROM st_a WHERE k <= 20000 DISTRIBUTED BY (a);
CREATE TABLE st_m2 AS SELECT a, b FROM st_b WHERE k <= 20000 DISTRIBUTED BY (a);
CREATE MATERIALIZED VIEW st_mv_core AS SELECT a, b FROM st_m1 UNION SELECT a, b FROM st_m2 DISTRIBUTED BY (b);
SET tessera.enable = on;
CREATE MATERIALIZED VIEW st_mv AS SELECT a, b FROM st_m1 UNION SELECT a, b FROM st_m2 DISTRIBUTED BY (b);
INSERT INTO st_m1 SELECT a + 5000, b FROM st_a WHERE k > 20000;
DELETE FROM st_m2 WHERE a % 3 = 0;
REFRESH MATERIALIZED VIEW st_mv;
SET tessera.enable = off;
REFRESH MATERIALIZED VIEW st_mv_core;
SELECT (SELECT count(*) FROM st_mv) AS rows,
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_mv
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_mv_core) d) AS not_in_core,
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_mv_core
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_mv) d) AS not_in_node;
DROP MATERIALIZED VIEW st_mv, st_mv_core;
DROP TABLE st_m1, st_m2;
SET tessera.enable = on;
-- A column whose typmod differs between the branches, timestamp(0) and
-- timestamp(6), the table distributed as the Motion below distributes
-- the rows: the core's, whose column is timestamp, where the node's plan,
-- the top of the query, would show its first branch's timestamp(0).
CREATE TABLE st_ts0 (ts timestamp(0), x int) DISTRIBUTED BY (x);
CREATE TABLE st_ts6 (ts timestamp(6), x int) DISTRIBUTED BY (x);
INSERT INTO st_ts0 SELECT '2020-01-01'::timestamp + (i % 5000) * interval '1 second', i % 7
FROM generate_series(1, 100000) i;
INSERT INTO st_ts6 SELECT '2020-01-01'::timestamp + (i % 5000) * interval '1.5 second', i % 7
FROM generate_series(1, 100000) i;
ANALYZE st_ts0;
ANALYZE st_ts6;
\set q 'CREATE TABLE st_tsu AS SELECT ts, x FROM st_ts0 UNION SELECT ts, x FROM st_ts6 DISTRIBUTED BY (ts, x)'
SELECT line FROM tess_plan(:'q') ORDER BY n;
:q;
SELECT format_type(atttypid, atttypmod) FROM pg_attribute WHERE attrelid = 'st_tsu'::regclass AND attname = 'ts';
DROP TABLE st_ts0, st_ts6, st_tsu;
SELECT line FROM tess_plan('WITH RECURSIVE w(x) AS (SELECT 1 UNION SELECT x + 1 FROM w WHERE x < 5) SELECT * FROM w') ORDER BY n;
-- In a correlated subquery, which runs where its outer row is: the
-- core's.
SELECT line FROM tess_plan('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_r WHERE a < o.k UNION SELECT b, a FROM st_r WHERE b < o.k) s) FROM st_r o WHERE o.k < 40') ORDER BY n;
SELECT tess_same_rows('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_r WHERE a < o.k UNION SELECT b, a FROM st_r WHERE b < o.k) s) FROM st_r o WHERE o.k < 40');
SELECT line FROM tess_plan('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k UNION SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40') ORDER BY n;
SELECT tess_same_rows('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k UNION SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40');

-- INTERSECT and EXCEPT, with ALL or not: both sides grouped by every
-- column, the left side's rows first, each group counting its rows of
-- either side. The core reads the two from one Append, each with a flag
-- column past the set operation's, a constant, which the node's plan
-- gives as NULL: nothing above reads it.
EXPLAIN (COSTS off, VERBOSE) SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b;
SELECT tess_same_rows('SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b');
SELECT tess_same_rows('SELECT a, b FROM st_a INTERSECT ALL SELECT a, b FROM st_b');
SELECT tess_same_rows('SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b');
SELECT tess_same_rows('SELECT a, b FROM st_a EXCEPT ALL SELECT a, b FROM st_b');
SELECT tess_same_rows('SELECT b, a FROM st_b EXCEPT ALL SELECT b, a FROM st_a');
-- An append-optimized side; replicated sides, gathered to the
-- coordinator; a catalog's side beside a gathered one; a function's
-- side, cast, which the core reads first as the smaller of INTERSECT;
-- a smaller right side, which it reads first too.
SELECT line FROM tess_plan('SELECT k, a FROM st_a EXCEPT ALL SELECT k, a FROM st_ao') ORDER BY n;
SELECT tess_same_rows('SELECT k, a FROM st_a EXCEPT ALL SELECT k, a FROM st_ao');
SELECT line FROM tess_plan('SELECT a, b FROM st_r INTERSECT ALL SELECT b, a FROM st_r') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_r INTERSECT ALL SELECT b, a FROM st_r');
SELECT line FROM tess_plan('SELECT a, b FROM st_a EXCEPT SELECT attnum::int, attlen::bigint FROM pg_attribute WHERE attrelid = ''st_a''::regclass') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a EXCEPT SELECT attnum::int, attlen::bigint FROM pg_attribute WHERE attrelid = ''st_a''::regclass');
SELECT line FROM tess_plan('SELECT a, b FROM st_a INTERSECT SELECT g, g FROM generate_series(1, 40) g') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a INTERSECT SELECT g, g FROM generate_series(1, 40) g');
SELECT line FROM tess_plan('SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b WHERE a < 100') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b WHERE a < 100');
-- Text: the core's grouping costs less (below, under a small work_mem,
-- the node's). A side's constant column: the core's.
SELECT line FROM tess_plan('SELECT t, a FROM st_a INTERSECT SELECT t, a FROM st_b') ORDER BY n;
SELECT line FROM tess_plan('SELECT a, b FROM st_a EXCEPT SELECT a, 7 FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a EXCEPT SELECT a, 7 FROM st_b');
-- An empty left side: the core's SetOp reads its one input whole, the
-- right side's rows too, and so the node, with the error they raise in
-- its own process, on the coordinator.
SELECT line FROM tess_plan('SELECT attnum::int, attlen::int FROM pg_attribute WHERE attrelid = 0 EXCEPT ALL SELECT g + 2147483647, g FROM generate_series(1, 300) g') ORDER BY n;
SELECT attnum::int, attlen::int FROM pg_attribute WHERE attrelid = 0 EXCEPT ALL SELECT g + 2147483647, g FROM generate_series(1, 300) g;
SELECT tess_same_rows('SELECT a, b FROM st_a WHERE k < 0 INTERSECT SELECT a, b FROM st_b');
-- Above: an aggregate; IN; INSERT into a table of another key. A limit
-- past the rows the core expects: the segments' limit the core's, which
-- reads the node's columns by position. Under a smaller limit, the
-- core's SetOp, whose first row the core costs as if it came at once.
SELECT line FROM tess_plan('SELECT count(*), sum(a), sum(b) FROM (SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b) s') ORDER BY n;
SELECT tess_same_rows('SELECT count(*), sum(a), sum(b) FROM (SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b) s');
SELECT tess_same_rows('SELECT count(*) FROM st_r WHERE (a, b) IN (SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b)');
CREATE TABLE st_ins (a int, b bigint) DISTRIBUTED BY (b);
INSERT INTO st_ins SELECT a, b FROM st_a EXCEPT ALL SELECT a, b FROM st_b;
SELECT count(*), sum(a), sum(b) FROM st_ins;
DROP TABLE st_ins;
SELECT line FROM tess_plan('SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b LIMIT 5 OFFSET 9000') ORDER BY n;
SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b LIMIT 5 OFFSET 9000;
SELECT line FROM tess_plan('SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b LIMIT 5') ORDER BY n;
-- So with UNIONs for sides, whose flag the core puts over them.
SELECT line FROM tess_plan('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao) EXCEPT (SELECT a, b FROM st_b UNION SELECT b, a FROM st_r) LIMIT 5 OFFSET 90000') ORDER BY n;
(SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao) EXCEPT (SELECT a, b FROM st_b UNION SELECT b, a FROM st_r) LIMIT 5 OFFSET 90000;
SELECT tess_same_rows('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao) EXCEPT (SELECT a, b FROM st_b UNION SELECT b, a FROM st_r) LIMIT 100000');
-- A UNION over an INTERSECT, whose flag the core takes off below it:
-- TessLimit over the node's UNION.
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION (SELECT a, b FROM st_b INTERSECT SELECT a, b FROM st_ao) LIMIT 100000') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a UNION (SELECT a, b FROM st_b INTERSECT SELECT a, b FROM st_ao) LIMIT 100000');
-- Within other set operations: a UNION over INTERSECT the node's, as
-- the flag past the columns is no column of its, the INTERSECT its
-- first branch too, cast; EXCEPT of EXCEPT and INTERSECT or EXCEPT of
-- UNION, whose inner one the core projects, the node's outside it.
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION (SELECT a, b FROM st_b INTERSECT SELECT a, b FROM st_ao)') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a UNION (SELECT a, b FROM st_b INTERSECT SELECT a, b FROM st_ao)');
SELECT line FROM tess_plan('(SELECT a, k FROM st_a INTERSECT SELECT a, k FROM st_ao) UNION SELECT b, k FROM st_b') ORDER BY n;
SELECT tess_same_rows('(SELECT a, k FROM st_a INTERSECT SELECT a, k FROM st_ao) UNION SELECT b, k FROM st_b');
SELECT line FROM tess_plan('(SELECT a, k FROM st_a UNION SELECT a, k FROM st_ao) EXCEPT SELECT b, k FROM st_b') ORDER BY n;
SELECT tess_same_rows('(SELECT a, k FROM st_a UNION SELECT a, k FROM st_ao) EXCEPT SELECT b, k FROM st_b');
SELECT line FROM tess_plan('SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b EXCEPT SELECT b, a FROM st_r') ORDER BY n;
SELECT tess_same_rows('SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b EXCEPT SELECT b, a FROM st_r');
SELECT line FROM tess_plan('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao) INTERSECT ALL SELECT a, b FROM st_b') ORDER BY n;
SELECT tess_same_rows('(SELECT a, b FROM st_a UNION SELECT a, b FROM st_ao) INTERSECT ALL SELECT a, b FROM st_b');
-- Under ORDER BY and in CREATE TABLE AS, TessAgg under the core's
-- Append of one child, as for UNION; in a correlated subquery, the
-- core's.
SELECT line FROM tess_plan('SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b ORDER BY a, b') ORDER BY n;
SELECT tess_same_order('SELECT a, b FROM st_a EXCEPT SELECT a, b FROM st_b ORDER BY a, b');
SET tessera.enable = off;
CREATE TABLE st_c_core AS SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b DISTRIBUTED BY (b);
SET tessera.enable = on;
SELECT line FROM tess_plan('CREATE TABLE st_c AS SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b DISTRIBUTED BY (b)') ORDER BY n;
CREATE TABLE st_c AS SELECT a, b FROM st_a INTERSECT SELECT a, b FROM st_b DISTRIBUTED BY (b);
SET tessera.enable = off;
SELECT (SELECT count(*) FROM st_c) AS rows,
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_c
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_c_core) d) +
	(SELECT count(*) FROM (SELECT gp_segment_id, a, b FROM st_c_core
		EXCEPT ALL SELECT gp_segment_id, a, b FROM st_c) d) AS apart;
SET tessera.enable = on;
DROP TABLE st_c, st_c_core;
SELECT line FROM tess_plan('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k EXCEPT SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40') ORDER BY n;
SELECT tess_same_rows('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k EXCEPT SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40');

-- More groups than the core's table may hold in work_mem: the core
-- sorts the rows and keeps the first of each group, the node groups
-- them in place of the Sort and the Unique; text too, through its
-- dictionary. With hashing off, the core's.
CREATE TABLE st_big AS SELECT i AS k FROM generate_series(1, 300000) i DISTRIBUTED BY (k);
ANALYZE st_big;
SET work_mem = '1MB';
SET tessera.enable = off;
EXPLAIN (COSTS off) SELECT k FROM st_big UNION SELECT k / 2 FROM st_big;
SET tessera.enable = on;
SELECT line FROM tess_plan('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big') ORDER BY n;
SELECT tess_same_rows('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big');
SELECT line FROM tess_plan('SELECT t, a FROM st_a UNION SELECT t, a FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT t, a FROM st_a UNION SELECT t, a FROM st_b');
-- INTERSECT and EXCEPT: in place of the core's sorted SetOp; text at a
-- smaller work_mem, which the core's sorts too. With hashing off, UNION
-- the core's; INTERSECT and EXCEPT the node's, which takes the core's
-- sorted SetOp as PostgreSQL 18's does.
SET tessera.enable = off;
EXPLAIN (COSTS off) SELECT k, k % 7 FROM st_big EXCEPT ALL SELECT k * 2, k % 7 FROM st_big;
SET tessera.enable = on;
SELECT line FROM tess_plan('SELECT k, k % 7 FROM st_big EXCEPT ALL SELECT k * 2, k % 7 FROM st_big') ORDER BY n;
SELECT tess_same_rows('SELECT k, k % 7 FROM st_big EXCEPT ALL SELECT k * 2, k % 7 FROM st_big');
SET work_mem = '64kB';
SELECT line FROM tess_plan('SELECT t, a FROM st_a INTERSECT SELECT t, a FROM st_b') ORDER BY n;
SELECT tess_same_rows('SELECT t, a FROM st_a INTERSECT SELECT t, a FROM st_b');
SET work_mem = '1MB';
SET enable_hashagg = off;
SELECT line FROM tess_plan('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big') ORDER BY n;
SELECT line FROM tess_plan('SELECT k, k % 7 FROM st_big EXCEPT ALL SELECT k * 2, k % 7 FROM st_big') ORDER BY n;
RESET enable_hashagg;
-- Spilled at a statement_mem of 3 MB: about 100000 groups a segment.
-- With no temporary file allowed, the query fails: a statement of its
-- own, as temp_file_limit reaches no process of a cursor's slices.
SET statement_mem = '3MB';
SELECT tess_same_rows('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big');
SELECT line FROM tess_plan('SELECT count(*) FROM (SELECT k FROM st_big UNION SELECT k / 2 FROM st_big) s') ORDER BY n;
SELECT tess_same_rows('SELECT k, k % 7 FROM st_big INTERSECT ALL SELECT k / 2, k / 2 % 7 FROM st_big');
SELECT line FROM tess_plan('SELECT count(*) FROM (SELECT k, k % 7 FROM st_big INTERSECT ALL SELECT k / 2, k / 2 % 7 FROM st_big) s') ORDER BY n;
SET temp_file_limit = 0;
SELECT count(*) FROM (SELECT k FROM st_big UNION SELECT k / 2 FROM st_big) s;
SELECT count(*) FROM (SELECT k, k % 7 FROM st_big INTERSECT ALL SELECT k / 2, k / 2 % 7 FROM st_big) s;
RESET temp_file_limit;
RESET statement_mem;
RESET work_mem;
