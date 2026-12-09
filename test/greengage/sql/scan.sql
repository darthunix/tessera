-- Tessera's scan of heap tables and its filter over heap and
-- append-optimized ones, by row with zstd and by column with RLE, whose
-- rows the core reads and TessPack packs: tables by key, at random and replicated; text in
-- every form of varlena, whose headers Greengage writes in the network
-- byte order; rows deleted and updated; rows through a Motion; an error
-- raised on a segment; partitions of every kind, pruned when planned,
-- at the start of a generic plan and by an InitPlan's value. Each query
-- runs with Tessera off, then on: the digest of its rows is the same, and
-- the plan shows Tessera's nodes.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- Values: integers, a bigint, a numeric past 38 digits, dates, and text
-- of every form of varlena: a short header (most rows), a long one
-- uncompressed (200 bytes), compressed inline (10000 bytes of one
-- letter), stored outside the row (10240 bytes of digits that do not
-- compress), and NULL. Greengage's pages are 32 kB: a row is compressed
-- and moved out past 8 kB, not 2 kB. Tables by row move values out to a
-- TOAST table; by column, they keep them in the column's blocks.
CREATE TABLE scan_h (k int, g int, v bigint, n numeric, d date, t text)
DISTRIBUTED BY (k);
INSERT INTO scan_h
SELECT i, i % 100, i::bigint * 1000000007, i * 1e30 + i / 7.0,
	date '2020-01-01' + i % 400,
	CASE WHEN i % 10 = 0 THEN NULL
		WHEN i % 10 = 1 THEN repeat('y', 200) || i
		WHEN i % 10 = 2 THEN repeat('z', 10000) || i
		WHEN i % 1000 = 3 THEN
			(SELECT string_agg(md5(i::text || j::text), '') FROM generate_series(1, 320) j)
		ELSE 'x' || i END
FROM generate_series(1, 30000) i;
-- Rows deleted and rows updated, whose old versions a scan must skip.
DELETE FROM scan_h WHERE k % 11 = 0;
UPDATE scan_h SET v = v + 1, t = t || 'u' WHERE k % 13 = 0;
CREATE TABLE scan_r (LIKE scan_h) DISTRIBUTED RANDOMLY;
INSERT INTO scan_r SELECT * FROM scan_h;
DELETE FROM scan_r WHERE k % 23 = 0;
CREATE TABLE scan_rep (LIKE scan_h) DISTRIBUTED REPLICATED;
INSERT INTO scan_rep SELECT * FROM scan_h;
UPDATE scan_rep SET n = n + 1 WHERE k % 29 = 0;
CREATE TABLE scan_ao (LIKE scan_h)
WITH (appendoptimized = true, compresstype = zstd, compresslevel = 1)
DISTRIBUTED BY (k);
INSERT INTO scan_ao SELECT * FROM scan_h;
DELETE FROM scan_ao WHERE k % 17 = 0;
CREATE TABLE scan_co (LIKE scan_h)
WITH (appendoptimized = true, orientation = column, compresstype = rle_type)
DISTRIBUTED BY (k);
INSERT INTO scan_co SELECT * FROM scan_h;
UPDATE scan_co SET g = g + 1 WHERE k % 19 = 0;
ANALYZE scan_h;
ANALYZE scan_r;
ANALYZE scan_rep;
ANALYZE scan_ao;
ANALYZE scan_co;

-- The forms of the text, as stored in the heap table: values compressed
-- inline, long headers, values outside the row in the TOAST table.
SELECT k % 10 = 2 AS compressible, count(*),
	count(*) FILTER (WHERE pg_column_size(t) < octet_length(t)) AS compressed,
	count(*) FILTER (WHERE octet_length(t) BETWEEN 127 AND 2000) AS long_header,
	count(*) FILTER (WHERE octet_length(t) > 9000) AS over_8k
FROM scan_h GROUP BY 1 ORDER BY 1;
SELECT relname, pg_relation_size(reltoastrelid) > 0 AS toasted FROM pg_class
WHERE relname IN ('scan_h', 'scan_ao') ORDER BY relname;

\set t scan_h
\i sql/include/scan_cases.sql
\set t scan_r
\i sql/include/scan_cases.sql
\set t scan_rep
\i sql/include/scan_cases.sql
\set t scan_ao
\i sql/include/scan_cases.sql
\set t scan_co
\i sql/include/scan_cases.sql

-- The plan with Tessera off has none of its nodes.
SET tessera.enable = off;
EXPLAIN (COSTS off) SELECT count(*) FROM scan_co WHERE g < 3;

-- An error on a segment, in a clause of the filter, in the middle of a
-- scan, and the next query of the table.
SET tessera.enable = on;
SELECT line FROM tess_plan('SELECT count(*) FROM scan_h WHERE v / (g - g) > 0') ORDER BY n;
SELECT count(*) FROM scan_h WHERE v / (g - g) > 0;
SELECT count(*) FROM scan_h WHERE g < 3;
SELECT line FROM tess_plan('SELECT count(*) FROM scan_co WHERE k > 20000 AND v / (g - g) > 0') ORDER BY n;
SELECT count(*) FROM scan_co WHERE k > 20000 AND v / (g - g) > 0;
SELECT count(*) FROM scan_co WHERE g < 3;

-- Partitions by month of every kind, and the default one, which holds
-- April and could hold any date before January.
CREATE TABLE scan_p (k int, d date, v bigint) DISTRIBUTED BY (k)
PARTITION BY RANGE (d);
CREATE TABLE scan_p_1 PARTITION OF scan_p
FOR VALUES FROM ('2020-01-01') TO ('2020-02-01');
CREATE TABLE scan_p_2 PARTITION OF scan_p
FOR VALUES FROM ('2020-02-01') TO ('2020-03-01') WITH (appendoptimized = true);
CREATE TABLE scan_p_3 PARTITION OF scan_p
FOR VALUES FROM ('2020-03-01') TO ('2020-04-01')
WITH (appendoptimized = true, orientation = column);
CREATE TABLE scan_p_rest PARTITION OF scan_p DEFAULT;
INSERT INTO scan_p SELECT i, date '2020-01-01' + i % 120, i FROM generate_series(1, 60000) i;
CREATE TABLE scan_bounds (d date) DISTRIBUTED BY (d);
INSERT INTO scan_bounds VALUES ('2020-02-10'), ('2020-03-05');
ANALYZE scan_p;
ANALYZE scan_bounds;

-- Pruned when planned.
\set q 'SELECT count(*), sum(v) FROM scan_p WHERE d < date ''2020-02-15'''
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;

-- Pruned at the start of a generic plan: one partition, all but the
-- default one, all (a NULL bound), none. A cached plan keeps the value of tessera.enable it
-- was made with: the statement is prepared again for the other.
SET plan_cache_mode = force_generic_plan;
SET tessera.enable = off;
PREPARE scan_until(date) AS SELECT count(*), sum(v) FROM scan_p WHERE d < $1;
EXECUTE scan_until('2020-02-15');
EXECUTE scan_until('2019-01-01');
EXECUTE scan_until(NULL);
EXECUTE scan_until('2021-01-01');
DEALLOCATE scan_until;
SET tessera.enable = on;
PREPARE scan_until(date) AS SELECT count(*), sum(v) FROM scan_p WHERE d < $1;
SELECT line FROM tess_plan('EXECUTE scan_until(''2020-02-15'')') ORDER BY n;
SELECT line FROM tess_plan('EXECUTE scan_until(''2019-01-01'')') ORDER BY n;
SELECT line FROM tess_plan('EXECUTE scan_until(NULL)') ORDER BY n;
SELECT line FROM tess_plan('EXECUTE scan_until(''2021-01-01'')') ORDER BY n;
EXECUTE scan_until('2020-02-15');
EXECUTE scan_until('2019-01-01');
EXECUTE scan_until(NULL);
EXECUTE scan_until('2021-01-01');
DEALLOCATE scan_until;
RESET plan_cache_mode;

-- Bounded by InitPlans, whose values prune the partition of January and
-- the default one on the segments: their nodes never run. (TessPack
-- reads an append-optimized table itself, never running the Seq Scan
-- under it.)
\set q 'SELECT count(*), sum(v) FROM scan_p WHERE d BETWEEN (SELECT min(d) FROM scan_bounds) AND (SELECT max(d) FROM scan_bounds)'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
