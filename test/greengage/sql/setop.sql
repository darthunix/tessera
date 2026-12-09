-- Set operations on Greengage. UNION without ALL is grouping of the
-- branches' rows by every column: TessAgg groups them where the core's
-- HashAggregate would, over the Redistribute Motion that brings the
-- copies of a row to one segment, or over the Append of branches that
-- are on every segment alike. Each query runs with Tessera on and off,
-- and the rows are compared in any order (tess_same_rows); the plans
-- show the first branch's columns in place of the set operation's.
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
-- The core's, where it looks the set operation's columns up among the
-- targets below by expression: ORDER BY, whose Motion merges the sorted
-- rows; CREATE TABLE AS and a materialized view, whose Motion
-- distributes them by another column. So is a recursive union's.
SELECT line FROM tess_plan('SELECT a, b FROM st_a UNION SELECT a, b FROM st_b ORDER BY a, b') ORDER BY n;
SELECT tess_same_order('SELECT a, b FROM st_a UNION SELECT a, b FROM st_b ORDER BY a, b');
CREATE TABLE st_c AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED BY (b);
SELECT count(*), sum(a), sum(b) FROM st_c;
DROP TABLE st_c;
CREATE MATERIALIZED VIEW st_mv AS SELECT a, b FROM st_a UNION SELECT a, b FROM st_b DISTRIBUTED BY (b);
REFRESH MATERIALIZED VIEW st_mv;
SELECT count(*), sum(a), sum(b) FROM st_mv;
DROP MATERIALIZED VIEW st_mv;
SELECT line FROM tess_plan('WITH RECURSIVE w(x) AS (SELECT 1 UNION SELECT x + 1 FROM w WHERE x < 5) SELECT * FROM w') ORDER BY n;
-- In a correlated subquery, which runs where its outer row is: the
-- core's.
SELECT line FROM tess_plan('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_r WHERE a < o.k UNION SELECT b, a FROM st_r WHERE b < o.k) s) FROM st_r o WHERE o.k < 40') ORDER BY n;
SELECT tess_same_rows('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_r WHERE a < o.k UNION SELECT b, a FROM st_r WHERE b < o.k) s) FROM st_r o WHERE o.k < 40');
SELECT line FROM tess_plan('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k UNION SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40') ORDER BY n;
SELECT tess_same_rows('SELECT o.k, (SELECT count(*) FROM (SELECT a, b FROM st_a WHERE a = o.k UNION SELECT a, b FROM st_b WHERE a = o.k) s) FROM st_r o WHERE o.k < 40');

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
SET enable_hashagg = off;
SELECT line FROM tess_plan('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big') ORDER BY n;
RESET enable_hashagg;
-- Spilled at a statement_mem of 3 MB: about 100000 groups a segment.
-- With no temporary file allowed, the query fails: a statement of its
-- own, as temp_file_limit reaches no process of a cursor's slices.
SET statement_mem = '3MB';
SELECT tess_same_rows('SELECT k FROM st_big UNION SELECT k / 2 FROM st_big');
SELECT line FROM tess_plan('SELECT count(*) FROM (SELECT k FROM st_big UNION SELECT k / 2 FROM st_big) s') ORDER BY n;
SET temp_file_limit = 0;
SELECT count(*) FROM (SELECT k FROM st_big UNION SELECT k / 2 FROM st_big) s;
RESET temp_file_limit;
RESET statement_mem;
RESET work_mem;
