-- GPORCA's partitioned tables with Tessera's nodes. GPORCA reads a
-- partitioned table by a dynamic scan, and prunes it by a join: a
-- Partition Selector over the join's inner side chooses the partitions
-- the inner rows can match, and the dynamic scan on the outer side
-- reads only those. The join is TessHashJoin over the core's selector,
-- read through a TessPack; the dynamic scan stays the core's, under a
-- TessPack. Keys of integer, date, numeric and text, partitions by
-- range and by list with a default one, NULL keys on both sides; inner
-- and semi joins, two selectors, an empty inner side, a selector over a
-- Motion and over a replicated table; the dynamic scan read again on a
-- nested loop's inner side, the join in a subplan. Each query runs with
-- Tessera on and off, the same rows, and with Tessera the partitions
-- each dynamic scan read.
SET optimizer = on;
SET tessera.enable = on;

-- The dynamic scans of a query as it runs, and how many partitions each
-- read on a segment: on average and at most.
CREATE FUNCTION op_scanned(query text) RETURNS SETOF text LANGUAGE plpgsql AS $$
DECLARE
	line text;
BEGIN
	FOR line IN EXECUTE 'EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF) ' || query LOOP
		IF line ~ 'Dynamic Seq Scan|Partitions scanned' THEN
			RETURN NEXT trim(regexp_replace(regexp_replace(line, ' \(actual.*\)', ''),
											' \(seg\d+\)', ''));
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

-- spec: greengage/Partitions chosen by a join
-- Keys of each type, the inner rows sent to every segment by a
-- Broadcast Motion under the selector: an integer key whose rows choose
-- two ranges, the inner rows of a NULL key matching none; a date, a
-- numeric, and a text of a list whose letters past 'c' go to the
-- default partition.
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_int f JOIN op_dim d ON f.p = d.i WHERE d.k < 15 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_date f JOIN op_dim d ON f.p = d.d WHERE d.k < 20 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.flag, count(*), sum(f.v) FROM op_num f JOIN op_dim d ON f.p = d.n WHERE d.k BETWEEN 10 AND 20 GROUP BY d.flag'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT d.t, count(*), sum(f.v) FROM op_text f JOIN op_dim d ON f.p = d.t WHERE d.k < 20 GROUP BY d.t'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- A semi join over the selector; two selectors, each of its own table,
-- the inner join's over a replicated table, with no Motion, the outer
-- join's inner side holding the inner join and its selector; an empty
-- inner side, which chooses no partition.
\set q 'SELECT count(*), sum(f.v) FROM op_int f WHERE f.p IN (SELECT i FROM op_dim WHERE flag = 2 AND k < 30)'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(f.v) FROM op_int f JOIN op_dim a ON f.p = a.i JOIN op_date b ON f.k = b.k JOIN op_rep c ON b.p = c.d WHERE a.k < 25 AND c.k > 8'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;
\set q 'SELECT count(*), sum(f.v) FROM op_int f JOIN op_dim d ON f.p = d.i WHERE d.k > 1000'
EXPLAIN (COSTS OFF) :q;
:q;
SELECT op_scanned(:'q');
SET tessera.enable = off;
:q;
SET tessera.enable = on;

-- The dynamic scan read again: on a nested loop's inner side, under the
-- join over the selector, read for every row of the loop's outer side
-- with the partitions chosen once. The join in a correlated subplan,
-- under a Materialize over a Motion, which keeps its rows: the
-- subplan's grouping reads them again for every outer row.
CREATE TABLE op_loop (k int) DISTRIBUTED REPLICATED;
INSERT INTO op_loop SELECT g FROM generate_series(1, 3000) g;
ANALYZE op_loop;
SET optimizer_join_order = query;
SET optimizer_enable_materialize = off;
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

DROP FUNCTION op_scanned(text);
DROP TABLE op_int, op_date, op_num, op_text, op_dim, op_rep;
