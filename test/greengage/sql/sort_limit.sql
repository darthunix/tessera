-- Tessera's sort and limit on the segments: TessSort on each segment,
-- the Gather Motion merging its rows by the same keys; keys of every
-- kind, both directions and places of NULL; the preliminary limit on
-- each segment as TessLimit, whose bound makes the sort below a top-N
-- one, the core's limit above; a query sent to one segment, a
-- replicated table, a sort on the coordinator, sorts above an
-- aggregation, a join and partitions; a sort spilled to disk; cursors.
-- Each query's rows come in the same order with Tessera on and off
-- (tess_same_order), and the plan shows Tessera's nodes.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- sl_t (100000 rows by k), every key with NULLs: a, an int of 50
-- values; b, an int8 past the int4 range; c, text under the database's
-- collation, some of it with a shared prefix of nine bytes, some of 300
-- bytes; cc, the same under C; n, numeric; f, float8 with NaN, -0 and
-- Infinity; d, a date. k is unique: every ORDER BY ends with it, so that
-- no two rows tie. sl_rep: the first 2000 rows, replicated. sl_ao and
-- sl_co: copies in append-optimized tables, of rows and of columns.
CREATE TABLE sl_t (k int, a int, b bigint, c text, cc text COLLATE "C", n numeric,
	f float8, d date) DISTRIBUTED BY (k);
INSERT INTO sl_t
SELECT i, CASE WHEN i % 7 = 0 THEN NULL ELSE i % 50 - 25 END,
	CASE WHEN i % 19 = 0 THEN NULL ELSE (i % 13 - 6)::bigint * 5000000000 END, t, t,
	CASE WHEN i % 23 = 0 THEN NULL ELSE (i % 997) / 7.0 END,
	CASE WHEN i % 29 = 0 THEN NULL WHEN i % 101 = 0 THEN 'NaN'::float8 WHEN i % 103 = 0 THEN '-0'::float8
		WHEN i % 107 = 0 THEN 'Infinity'::float8 ELSE (i % 1009) / 3.0::float8 END,
	CASE WHEN i % 31 = 0 THEN NULL ELSE date '2020-01-01' + i % 400 END
FROM generate_series(1, 100000) i,
	LATERAL (SELECT CASE WHEN i % 11 = 0 THEN NULL
		WHEN i % 5 = 0 THEN 'prefix123' || i * 31 % 1000
		WHEN i % 17 = 0 THEN repeat('w', 300) || i % 89
		ELSE md5(i::text) END AS t) v;
CREATE TABLE sl_rep AS SELECT * FROM sl_t WHERE k <= 2000 DISTRIBUTED REPLICATED;
CREATE TABLE sl_ao WITH (appendonly = true) AS SELECT * FROM sl_t DISTRIBUTED BY (k);
CREATE TABLE sl_co WITH (appendonly = true, orientation = column) AS SELECT * FROM sl_t
DISTRIBUTED BY (k);
-- sl_p: partitions by d, of a heap table, an append-optimized one and
-- the default.
CREATE TABLE sl_p (k int, d date, v int) DISTRIBUTED BY (k) PARTITION BY RANGE (d)
	(PARTITION p1 START ('2020-01-01') END ('2020-03-01'),
	 PARTITION p2 START ('2020-03-01') END ('2020-05-01') WITH (appendonly = true),
	 DEFAULT PARTITION rest);
INSERT INTO sl_p SELECT i, date '2020-01-01' + i % 200, i % 1000 FROM generate_series(1, 30000) i;
ANALYZE sl_t;
ANALYZE sl_rep;
ANALYZE sl_ao;
ANALYZE sl_co;
ANALYZE sl_p;

-- TessSort on each segment, the Gather Motion merging by its keys.
SELECT line FROM tess_plan('SELECT * FROM sl_t ORDER BY a, k') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_t ORDER BY a, k');
-- Keys of each kind, both directions and places of NULL: a merge that
-- took them otherwise than the sort would reorder the rows.
SELECT tess_same_order('SELECT k, a FROM sl_t ORDER BY a DESC NULLS LAST, k DESC');
SELECT tess_same_order('SELECT k, a, b FROM sl_t ORDER BY b, a DESC NULLS FIRST, k');
SELECT tess_same_order('SELECT k, c FROM sl_t ORDER BY c DESC NULLS FIRST, k');
SELECT tess_same_order('SELECT k, cc FROM sl_t ORDER BY cc, k');
SELECT tess_same_order('SELECT k, n FROM sl_t ORDER BY n DESC, k');
SELECT tess_same_order('SELECT k, f FROM sl_t ORDER BY f, k');
SELECT tess_same_order('SELECT k, d FROM sl_t ORDER BY d DESC, k');
-- A key the query does not return, and a key computed from a column.
SELECT tess_same_order('SELECT k FROM sl_t ORDER BY c, k');
SELECT line FROM tess_plan('SELECT k, a * 3 % 7 FROM sl_t ORDER BY a * 3 % 7, k') ORDER BY n;
SELECT tess_same_order('SELECT k, a * 3 % 7 FROM sl_t ORDER BY a * 3 % 7, k');
-- Append-optimized tables, read by TessPack.
SELECT line FROM tess_plan('SELECT * FROM sl_ao ORDER BY d DESC, k') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_ao ORDER BY d DESC, k');
SELECT tess_same_order('SELECT * FROM sl_co ORDER BY n NULLS FIRST, cc, k');

-- A limit: the core limits each segment's rows before the Gather Motion
-- too, by offset + count, with TessLimit, whose bound makes TessSort
-- keep only that many rows; the core's limit above takes the merged
-- rows. No row, one, fewer than a segment has, more than it has, more
-- than all; an offset before them.
SELECT line FROM tess_plan('SELECT * FROM sl_t ORDER BY b DESC, k LIMIT 100') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_t ORDER BY b DESC, k LIMIT 100');
SELECT tess_same_order('SELECT k, a FROM sl_t ORDER BY a, k LIMIT 0');
SELECT tess_same_order('SELECT k, a FROM sl_t ORDER BY a, k LIMIT 1');
SELECT tess_same_order('SELECT k, c FROM sl_t ORDER BY c NULLS FIRST, k LIMIT 1000');
SELECT tess_same_order('SELECT k, a FROM sl_t ORDER BY a DESC, k LIMIT 50000');
SELECT tess_same_order('SELECT k, a FROM sl_t ORDER BY a, k LIMIT 200000');
SELECT tess_same_order('SELECT k, cc FROM sl_t ORDER BY cc DESC, k OFFSET 50 LIMIT 100');
SELECT tess_same_order('SELECT * FROM sl_co ORDER BY n NULLS FIRST, k LIMIT 7');
-- An offset alone: no limit on the segments, which sort every row.
SELECT line FROM tess_plan('SELECT k, c FROM sl_t ORDER BY c, k OFFSET 99990') ORDER BY n;
SELECT tess_same_order('SELECT k, c FROM sl_t ORDER BY c, k OFFSET 99990');
-- A first key of float8 under a limit: the core sorts, by design.
SELECT line FROM tess_plan('SELECT k, f FROM sl_t ORDER BY f, k LIMIT 10') ORDER BY n;
SELECT tess_same_order('SELECT k, f FROM sl_t ORDER BY f, k LIMIT 10');
-- A volatile column, computed above the sort by a Result: on each
-- segment TessLimit goes below it, so that its bound reaches TessSort,
-- and the Result computes the limit's rows alone.
SELECT line FROM tess_plan('SELECT k, a, random() >= 0 FROM sl_t ORDER BY a, k LIMIT 10') ORDER BY n;
SELECT tess_same_order('SELECT k, a, random() >= 0 FROM sl_t ORDER BY a, k LIMIT 10');
-- With no sort the scan computes the column itself: TessLimit stands
-- over it, with no Result.
SELECT line FROM tess_plan('SELECT k, random() >= 0 FROM sl_t LIMIT 10') ORDER BY n;
-- A limit and an offset from the parameters of a generic plan, which
-- TessLimit takes on the segments. A cached plan keeps the setting it was
-- planned with: prepared anew after each change. The comment "order"
-- keeps a result's rows in their order for gpdiff, which sorts those of
-- a line without "select" first.
SET plan_cache_mode = force_generic_plan;
SET tessera.enable = on;
PREPARE sl_q(int, int) AS SELECT k, a FROM sl_t ORDER BY a DESC NULLS FIRST, k OFFSET $1 LIMIT $2;
SELECT line FROM tess_plan('EXECUTE sl_q(5, 10)') ORDER BY n;
EXECUTE sl_q(5, 10); -- order 1,2
EXECUTE sl_q(0, 3); -- order 1,2
DEALLOCATE sl_q;
SET tessera.enable = off;
PREPARE sl_q(int, int) AS SELECT k, a FROM sl_t ORDER BY a DESC NULLS FIRST, k OFFSET $1 LIMIT $2;
EXECUTE sl_q(5, 10); -- order 1,2
EXECUTE sl_q(0, 3); -- order 1,2
DEALLOCATE sl_q;
RESET plan_cache_mode;
-- A limit without an order: which rows is open, their number is not.
SELECT line FROM tess_plan('SELECT k FROM sl_t LIMIT 10') ORDER BY n;
SET tessera.enable = on;
SELECT count(*) FROM (SELECT k FROM sl_t LIMIT 10) s;
SET tessera.enable = off;
SELECT count(*) FROM (SELECT k FROM sl_t LIMIT 10) s;

-- A query on one segment, by the key of distribution: a Gather Motion
-- 1:1 above TessLimit and TessSort.
SELECT line FROM tess_plan('SELECT k, a FROM sl_t WHERE k = 42 ORDER BY a, k LIMIT 5') ORDER BY n;
SELECT tess_same_order('SELECT k, a FROM sl_t WHERE k = 42 ORDER BY a, k LIMIT 5');
-- A replicated table, sorted on one segment: the limit stands there
-- alone.
SELECT line FROM tess_plan('SELECT * FROM sl_rep ORDER BY c, k LIMIT 10') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_rep ORDER BY c, k LIMIT 10');
SELECT tess_same_order('SELECT * FROM sl_rep ORDER BY a NULLS FIRST, b DESC, k');
-- A sort on the coordinator, of rows a limit gathered there; and the
-- same query's rows as a client reads them, in order.
SELECT line FROM tess_plan('SELECT * FROM (SELECT k, a, c FROM sl_t ORDER BY k LIMIT 1000) s ORDER BY c, k') ORDER BY n;
SELECT tess_same_order('SELECT * FROM (SELECT k, a, c FROM sl_t ORDER BY k LIMIT 1000) s ORDER BY c, k');
SET tessera.enable = on;
SELECT k, a FROM (SELECT k, a FROM sl_t ORDER BY k LIMIT 40) s ORDER BY a DESC NULLS FIRST, k;
SET tessera.enable = off;
SELECT k, a FROM (SELECT k, a FROM sl_t ORDER BY k LIMIT 40) s ORDER BY a DESC NULLS FIRST, k;

-- Sorts above other nodes on the segments: the groups of a two-stage
-- aggregation, after their Redistribute; a join with the replicated
-- table; partitions of every kind, appended.
SELECT line FROM tess_plan('SELECT a, count(*), sum(n) FROM sl_t GROUP BY a ORDER BY a') ORDER BY n;
SELECT tess_same_order('SELECT a, count(*), sum(n) FROM sl_t GROUP BY a ORDER BY a');
SELECT line FROM tess_plan('SELECT o.k, o.c, r.b FROM sl_t o JOIN sl_rep r ON o.k = r.k ORDER BY o.c, o.k') ORDER BY n;
SELECT tess_same_order('SELECT o.k, o.c, r.b FROM sl_t o JOIN sl_rep r ON o.k = r.k ORDER BY o.c, o.k');
SELECT line FROM tess_plan('SELECT * FROM sl_p WHERE d < ''2020-04-01'' ORDER BY d, k') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_p WHERE d < ''2020-04-01'' ORDER BY d, k');
SELECT tess_same_order('SELECT * FROM sl_p ORDER BY v DESC, d, k LIMIT 25');
-- A set operation the planner does not make one relation of: UNION ALL
-- of int and bigint. The Motion above the sort finds its keys among the
-- sort's targets as the set operation's columns, which a node of
-- Tessera's shows as its first branch's: the sort stays the core's.
SELECT line FROM tess_plan('SELECT a, k FROM sl_t UNION ALL SELECT b, k FROM sl_rep ORDER BY 1, 2') ORDER BY n;
SELECT tess_same_order('SELECT a, k FROM sl_t UNION ALL SELECT b, k FROM sl_rep ORDER BY 1, 2');

-- Spilled past a statement_mem of 3 MB: 300000 rows of 200 bytes, about
-- 20 MB on each segment, sorted in runs on disk and merged; text under
-- C, so that the rows shown below are the same under any collation.
CREATE TABLE sl_big AS
SELECT i AS k, (repeat(md5((i::bigint * 7919 % 300000)::text), 6) || i) COLLATE "C" AS t
FROM generate_series(1, 300000) i DISTRIBUTED BY (k);
ANALYZE sl_big;
SET statement_mem = '3MB';
SELECT line FROM tess_plan('SELECT * FROM sl_big ORDER BY t, k') ORDER BY n;
SELECT tess_same_order('SELECT * FROM sl_big ORDER BY t, k');
-- With no temporary file allowed, the query fails: it spills. A query of
-- its own, not tess_same_order's: temp_file_limit is no setting the
-- core sends to the processes that run a cursor's slices.
SET temp_file_limit = 0;
SET tessera.enable = on;
SELECT k FROM sl_big ORDER BY t DESC, k OFFSET 299999;
-- Under a limit, the bound reaches TessSort, which keeps the best rows
-- in memory: the query runs, where its whole sort spills. Narrow rows of
-- 40 bytes: at 3400 kB, less 100 kB for each other node, TessSort has
-- 3000 kB under the limit, and 3100 kB for the whole sort of 100000
-- rows, about 4000 kB. The processes that failed stay, and with them the
-- setting. From a constant, then from a generic plan's parameter, which
-- TessLimit takes on the segments.
SET statement_mem = '3400kB';
SELECT k FROM sl_big ORDER BY k DESC OFFSET 299999;
SELECT line FROM tess_plan('SELECT k FROM sl_big ORDER BY k DESC LIMIT 10') ORDER BY n;
SELECT k FROM sl_big ORDER BY k DESC LIMIT 10;
SET plan_cache_mode = force_generic_plan;
PREPARE sl_top(int) AS SELECT k FROM sl_big ORDER BY k DESC LIMIT $1;
EXECUTE sl_top(10); -- order 1
DEALLOCATE sl_top;
RESET plan_cache_mode;
SET tessera.enable = off;
SELECT k FROM sl_big ORDER BY k DESC LIMIT 10;
-- The same with a volatile column: the bound reaches TessSort below the
-- Result that computes it.
SET tessera.enable = on;
SELECT k, random() >= 0 FROM sl_big ORDER BY k DESC LIMIT 10;
-- At 2800 kB TessSort has 2400 kB, less than 65536 rows take: its top-N
-- appends as many rows as fit before it rebuilds them, and runs where
-- the whole sort spills.
SET tessera.enable = on;
SET statement_mem = '2800kB';
SELECT k FROM sl_big ORDER BY k DESC OFFSET 299999;
SELECT k FROM sl_big ORDER BY k DESC LIMIT 3;
-- A bound of 13000 stays a top-N, its rows rebuilt more often than at
-- four times the bound. One of 13750 sorts every row, and spills: its
-- heap and rows fit the node's memory, but not with what a rebuild takes
-- beside them. The edge, near 13550 rows here, moves with the node's
-- share of statement_mem.
SELECT k FROM sl_big ORDER BY k DESC OFFSET 12999 LIMIT 1;
SELECT k FROM sl_big ORDER BY k DESC OFFSET 13749 LIMIT 1;
RESET temp_file_limit;
RESET statement_mem;

-- A cursor reads the rows in parts: the same rows with Tessera on and
-- off, as many as each fetch asks for, after a move past many of them;
-- Greengage moves a cursor forward only. A cursor's plan is its own,
-- planned for its first rows.
SELECT line FROM tess_plan('DECLARE sl_c CURSOR FOR SELECT k, a FROM sl_t ORDER BY a DESC NULLS FIRST, k') ORDER BY n;
BEGIN;
SET LOCAL tessera.enable = on;
DECLARE sl_c CURSOR FOR SELECT k, a FROM sl_t ORDER BY a DESC NULLS FIRST, k;
FETCH 5 FROM sl_c; -- order 1,2
MOVE 30000 IN sl_c;
FETCH 5 FROM sl_c; -- order 1,2
FETCH BACKWARD 1 FROM sl_c;
ROLLBACK;
BEGIN;
SET LOCAL tessera.enable = off;
DECLARE sl_c CURSOR FOR SELECT k, a FROM sl_t ORDER BY a DESC NULLS FIRST, k;
FETCH 5 FROM sl_c; -- order 1,2
MOVE 30000 IN sl_c;
FETCH 5 FROM sl_c; -- order 1,2
ROLLBACK;
-- A cursor kept past its transaction, over a top-N: its rows are read
-- after the commit.
SELECT line FROM tess_plan('DECLARE sl_h CURSOR WITH HOLD FOR SELECT k, b FROM sl_t ORDER BY b DESC, k LIMIT 12') ORDER BY n;
BEGIN;
SET LOCAL tessera.enable = on;
DECLARE sl_h CURSOR WITH HOLD FOR SELECT k, b FROM sl_t ORDER BY b DESC, k LIMIT 12;
COMMIT;
FETCH 4 FROM sl_h; -- order 1,2
FETCH ALL FROM sl_h; -- order 1,2
CLOSE sl_h;
BEGIN;
SET LOCAL tessera.enable = off;
DECLARE sl_h CURSOR WITH HOLD FOR SELECT k, b FROM sl_t ORDER BY b DESC, k LIMIT 12;
COMMIT;
FETCH 4 FROM sl_h; -- order 1,2
FETCH ALL FROM sl_h; -- order 1,2
CLOSE sl_h;
