-- GPORCA's partitioned tables with Tessera's nodes. GPORCA reads a
-- partitioned table by a dynamic scan of the partitions it chose when
-- it planned, and prunes it by a join: a Partition Selector over the
-- join's inner side chooses the partitions the inner rows can match,
-- and the dynamic scan on the outer side reads only those. The dynamic
-- scan is a TessDynamicScan, its conditions a TessFilter over it; the
-- join is TessHashJoin over the core's selector, read through a
-- TessPack. Partitions chosen when planned by a constant, a prepared
-- statement's parameter and now(); partitions heap and append-optimized
-- by row and by column, whose columns differ from the root's. Keys of
-- integer, date, numeric and text, partitions by range and by list with
-- a default one, NULL keys on both sides; inner and semi joins, two
-- selectors, an empty inner side, a selector over a Motion and over a
-- replicated table; the dynamic scan read again on a nested loop's
-- inner side, and a join over a selector there, which stays the core's;
-- the join in a subplan; a prepared plan after a partition's storage
-- changed. Each query runs with Tessera on and off, the same rows.
SET optimizer = on;
SET tessera.enable = on;

-- A query's plan with the time GPORCA put in place of now(), which
-- changes from run to run, shown as <now>.
CREATE FUNCTION op_plan(query text) RETURNS SETOF text LANGUAGE plpgsql AS $$
DECLARE
	line text;
BEGIN
	FOR line IN EXECUTE 'EXPLAIN (COSTS OFF) ' || query LOOP
		RETURN NEXT regexp_replace(line, '''[^'']*''::timestamp with time zone', '<now>');
	END LOOP;
END
$$;

-- The rows a query's dynamic scans read, on the segment that read the
-- most, and how many times they started: the partitions they chose.
CREATE FUNCTION op_read(query text) RETURNS SETOF text LANGUAGE plpgsql AS $$
DECLARE
	line text;
BEGIN
	FOR line IN EXECUTE 'EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF) ' || query LOOP
		IF line LIKE '%TessDynamicScan%' THEN
			RETURN NEXT line;
		END IF;
	END LOOP;
END
$$;

-- op_int by range of an integer, op_date of a date, op_num of a
-- numeric, op_text by list of a text, each with a default partition,
-- which holds the rows past the ranges and those of a NULL key. 4000
-- rows each, by k. The numeric keys lie a half past each integer, a
-- step of exactly 1, since a double holds a half exactly: where two
-- buckets of their histograms meet in a point, GPORCA takes the overlap
-- for 1 wide and asserts that neither bucket is narrower, so keys a
-- tenth apart, or a tenth past each integer, fail the assertion and
-- send the query to the core's planner on a build with assertions.
CREATE TABLE op_int (k int, p int, v int) DISTRIBUTED BY (k) PARTITION BY RANGE (p);
CREATE TABLE op_int_0 PARTITION OF op_int FOR VALUES FROM (0) TO (10);
CREATE TABLE op_int_1 PARTITION OF op_int FOR VALUES FROM (10) TO (20);
CREATE TABLE op_int_2 PARTITION OF op_int FOR VALUES FROM (20) TO (30);
CREATE TABLE op_int_d PARTITION OF op_int DEFAULT;
INSERT INTO op_int SELECT g, CASE WHEN g % 97 = 0 THEN NULL ELSE g % 40 END, g % 7
FROM generate_series(1, 4000) g;
CREATE TABLE op_date (k int, p date, v int) DISTRIBUTED BY (k) PARTITION BY RANGE (p);
CREATE TABLE op_date_1 PARTITION OF op_date FOR VALUES FROM ('2024-01-01') TO ('2024-02-01');
CREATE TABLE op_date_2 PARTITION OF op_date FOR VALUES FROM ('2024-02-01') TO ('2024-03-01');
CREATE TABLE op_date_3 PARTITION OF op_date FOR VALUES FROM ('2024-03-01') TO ('2024-04-01');
CREATE TABLE op_date_d PARTITION OF op_date DEFAULT;
INSERT INTO op_date SELECT g, date '2024-01-01' + g % 120, g % 7 FROM generate_series(1, 4000) g;
CREATE TABLE op_num (k int, p numeric, v int) DISTRIBUTED BY (k) PARTITION BY RANGE (p);
CREATE TABLE op_num_1 PARTITION OF op_num FOR VALUES FROM (0) TO (15);
CREATE TABLE op_num_2 PARTITION OF op_num FOR VALUES FROM (15) TO (30);
CREATE TABLE op_num_d PARTITION OF op_num DEFAULT;
INSERT INTO op_num SELECT g, g % 50 + 0.5, g % 7 FROM generate_series(1, 4000) g;
CREATE TABLE op_text (k int, p text, v int) DISTRIBUTED BY (k) PARTITION BY LIST (p);
CREATE TABLE op_text_ab PARTITION OF op_text FOR VALUES IN ('a', 'b');
CREATE TABLE op_text_c PARTITION OF op_text FOR VALUES IN ('c');
CREATE TABLE op_text_d PARTITION OF op_text DEFAULT;
INSERT INTO op_text SELECT g, CASE WHEN g % 89 = 0 THEN NULL ELSE chr(97 + g % 6) END, g % 7
FROM generate_series(1, 4000) g;
-- op_dim: 60 rows by k, a key of each type, NULL in some rows; op_rep
-- its rows, replicated.
CREATE TABLE op_dim (k int, i int, d date, n numeric, t text, flag int) DISTRIBUTED BY (k);
INSERT INTO op_dim
SELECT g, CASE WHEN g % 13 = 0 THEN NULL ELSE g END, date '2024-01-01' + g * 2,
	g + 0.5, CASE WHEN g % 11 = 0 THEN NULL ELSE chr(97 + g % 8) END, g % 5
FROM generate_series(0, 59) g;
CREATE TABLE op_rep AS SELECT * FROM op_dim DISTRIBUTED REPLICATED;
ANALYZE op_int;
ANALYZE op_date;
ANALYZE op_num;
ANALYZE op_text;
ANALYZE op_dim;
ANALYZE op_rep;

-- spec: greengage/Partitions chosen when planned
-- A grouping of op_date's rows of a range of dates: by constants, by a
-- prepared statement's parameter, and up to now(), past every date. The
-- core's plan scans as many partitions.
\set q 'SELECT v, count(*), min(p) FROM op_date WHERE p >= date \'2024-02-10\' AND p < date \'2024-03-20\' GROUP BY v'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = on;
PREPARE op_since(date) AS SELECT v, count(*), min(p) FROM op_date WHERE p >= $1 GROUP BY v;
EXPLAIN (COSTS OFF) EXECUTE op_since('2024-03-05');
EXECUTE op_since('2024-03-05');
SET tessera.enable = off;
EXPLAIN (COSTS OFF) EXECUTE op_since('2024-03-05');
EXECUTE op_since('2024-03-05');
SET tessera.enable = on;
DEALLOCATE op_since;
\set q 'SELECT v, count(*), min(p) FROM op_date WHERE p >= date \'2024-03-20\' AND p < now() GROUP BY v'
SELECT op_plan(:'q');
:q;
SET tessera.enable = off;
SELECT op_plan(:'q');
:q;
SET tessera.enable = on;

-- spec: greengage/Partitions of every storage
-- op_cols: the root's second column dropped, which its first partition
-- drops too; its second partition attached with two dropped columns of
-- its own and its columns in another order, read by name; its third
-- append-optimized by row, with rows deleted; its fourth by column,
-- attached with a dropped column of its own and its columns in another
-- order. Then its first partition made append-optimized by column under
-- a prepared plan, which is planned again.
CREATE TABLE op_cols (k int, x int, a int, b text, v int) DISTRIBUTED BY (k)
PARTITION BY RANGE (a);
CREATE TABLE op_cols_1 PARTITION OF op_cols FOR VALUES FROM (0) TO (10);
ALTER TABLE op_cols DROP COLUMN x;
CREATE TABLE op_cols_2 (b text, y int, z int, v int, k int, a int) DISTRIBUTED BY (k);
ALTER TABLE op_cols_2 DROP COLUMN y, DROP COLUMN z;
ALTER TABLE op_cols ATTACH PARTITION op_cols_2 FOR VALUES FROM (10) TO (20);
CREATE TABLE op_cols_3 PARTITION OF op_cols FOR VALUES FROM (20) TO (30) USING ao_row;
CREATE TABLE op_cols_4 (v int, w int, a int, b text, k int) USING ao_column DISTRIBUTED BY (k);
ALTER TABLE op_cols_4 DROP COLUMN w;
ALTER TABLE op_cols ATTACH PARTITION op_cols_4 FOR VALUES FROM (30) TO (40);
INSERT INTO op_cols SELECT g, g % 40, chr(97 + g % 3), g % 7 FROM generate_series(1, 3000) g;
DELETE FROM op_cols WHERE a = 25 AND v < 3;
ANALYZE op_cols;
\set q 'SELECT b, count(*), sum(a), sum(v) FROM op_cols WHERE v > 0 GROUP BY b'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
PREPARE op_cols_q AS SELECT b, count(*), sum(a), sum(v) FROM op_cols WHERE v > 0 GROUP BY b;
EXECUTE op_cols_q;
ALTER TABLE op_cols_1 SET ACCESS METHOD ao_column;
EXECUTE op_cols_q;
DEALLOCATE op_cols_q;
-- A target and a condition that read no column, under a grouping:
-- TessFilter computes them over the dynamic scan, which reads none, and
-- counts every row seen, of every storage.
\set q 'SELECT count(*), sum((random() * 0)::int) FROM op_cols WHERE random() >= 0'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
DROP TABLE op_cols;

-- spec: greengage/Partitions chosen by a join
-- Keys of each type, the inner rows sent to every segment by a
-- Broadcast Motion under the selector: an integer key whose rows choose
-- two ranges, the inner rows of a NULL key matching none; a date, a
-- numeric, and a text of a list whose letters past 'c' go to the
-- default partition. The scan by the integer key reads the rows of the
-- two ranges, 674 on the segment that holds the most of them, where all
-- four hold 1354.
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_int f JOIN op_dim d ON f.p = d.i WHERE d.k < 15 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
SELECT op_read(:'q');
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_date f JOIN op_dim d ON f.p = d.d WHERE d.k < 20 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_num f JOIN op_dim d ON f.p = d.n WHERE d.k BETWEEN 10 AND 20 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.t, count(*), sum(f.v) FROM op_text f JOIN op_dim d ON f.p = d.t WHERE d.k < 20 GROUP BY d.t'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- A semi join over the selector, its inner side holding NULL keys; two
-- selectors, each of its own table, the inner join's over a replicated
-- table, with no Motion, the outer join's inner side holding the inner
-- join and its selector; an empty inner side, after which the join
-- reads nothing of its outer side.
\set q 'SELECT count(*), sum(f.v) FROM op_int f WHERE f.p IN (SELECT i FROM op_dim WHERE (flag = 2 AND k < 30) OR i IS NULL)'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(f.v) FROM op_int f JOIN op_dim a ON f.p = a.i JOIN op_date b ON f.k = b.k JOIN op_rep c ON b.p = c.d WHERE a.k < 25 AND c.k > 8'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(f.v) FROM op_int f JOIN op_dim d ON f.p = d.i WHERE d.k > 1000'
EXPLAIN (COSTS OFF) :q;
SELECT op_read(:'q');
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- The dynamic scan read again on a nested loop's inner side, under a
-- grouping: it reads the three partitions GPORCA chose each time it
-- starts.
CREATE TABLE op_loop (k int) DISTRIBUTED REPLICATED;
INSERT INTO op_loop SELECT g FROM generate_series(1, 3000) g;
ANALYZE op_loop;
SET optimizer_join_order = query;
SET optimizer_enable_materialize = off;
\set q 'SELECT count(*), sum(g.s) FROM op_rep o JOIN (SELECT f.k, sum(f.v) s FROM op_int f WHERE f.p < 15 GROUP BY f.k) g ON g.s > o.flag'
EXPLAIN (COSTS OFF) :q;
SELECT op_read(:'q');
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- spec: greengage/A join read again stays the core's
-- A join over the selector on a nested loop's inner side, under a
-- grouping, stays the core's with its selector: the selector gives no
-- rows when read again. The core's dynamic scan on a nested loop's
-- inner side, the loop under a TessPack, with the partitions it chose
-- first. The join in a correlated subplan, under a Materialize over a
-- Motion, which keeps its rows: the subplan's grouping reads them again
-- for every outer row.
\set q 'SELECT count(*), sum(g.s) FROM op_rep o JOIN (SELECT f.k, sum(f.v) s FROM op_int f JOIN op_rep r ON f.p = r.i WHERE r.k < 15 GROUP BY f.k) g ON g.s > o.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(j.v) FROM op_loop o JOIN (SELECT f.v FROM op_int f JOIN op_rep r ON f.p = r.i WHERE r.i < 2) j ON o.k < j.v'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
RESET optimizer_join_order;
RESET optimizer_enable_materialize;
SET optimizer_enforce_subplans = on;
\set q 'SELECT count(*), sum(c) FROM (SELECT d.k, (SELECT count(*) FROM op_int f JOIN op_rep r ON f.p = r.i WHERE f.k = d.k AND r.flag = d.flag) AS c FROM op_dim d) s'
EXPLAIN (COSTS OFF) :q;
:q;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
RESET optimizer_enforce_subplans;
DROP TABLE op_loop;

DROP FUNCTION op_plan(text);
DROP FUNCTION op_read(text);
DROP TABLE op_int, op_date, op_num, op_text, op_dim, op_rep;
