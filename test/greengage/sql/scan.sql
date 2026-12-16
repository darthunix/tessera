-- Tessera's scan of heap tables and its filter over heap and
-- append-optimized ones, by row with zstd and by column with RLE, which
-- TessPack reads itself where the core's scan under it would only read
-- their columns: tables by key, at random and replicated; text in
-- every form of varlena, whose headers Greengage writes in the network
-- byte order; rows deleted and updated; rows through a Motion; an error
-- raised on a segment; system columns; partitions of every kind, pruned
-- when planned, at the start of a generic plan and by an InitPlan's
-- value, and of other orders of their columns; an index scan where a
-- setting disables the sequential one. Each query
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

\set run false
\set t scan_h
\i sql/include/scan_cases.sql
\set t scan_r
\i sql/include/scan_cases.sql
\set t scan_rep
\i sql/include/scan_cases.sql
-- TessPack reads an append-optimized table itself, by Greengage's
-- primitives, in each of these cases: the core's Seq Scan under it never
-- runs.
\set run true
\set t scan_ao
\i sql/include/scan_cases.sql
\set t scan_co
\i sql/include/scan_cases.sql

-- An append-optimized table without clauses: under a row-wise parent, a
-- Gather Motion or the core's aggregate, TessFilter without a clause
-- gives the rows of the pack that reads the table's blocks, and computes
-- the targets' expressions; under a batch parent, TessAgg or TessLimit,
-- the pack stands alone. A limit's bound reaches the pack through the
-- filter that computes its targets: the pack reads 7 rows, not a batch.
-- An empty table; system columns, which leave the core's scan alone.
SELECT line FROM tess_plan('SELECT * FROM scan_ao', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT * FROM scan_ao');
SELECT tess_same_rows('SELECT * FROM scan_co');
SELECT line FROM tess_plan('SELECT k + 1, upper(t), n * 2, d - 1 FROM scan_co', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT k + 1, upper(t), n * 2, d - 1 FROM scan_co');
SELECT line FROM tess_plan('SELECT g, count(DISTINCT v), count(DISTINCT n), sum(n) FROM scan_co GROUP BY g', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT g, count(DISTINCT v), count(DISTINCT n), sum(n) FROM scan_co GROUP BY g');
SELECT line FROM tess_plan('SELECT g, count(*), sum(v) FROM scan_co GROUP BY g', run => true) ORDER BY n;
EXPLAIN (ANALYZE, COSTS off, TIMING off, SUMMARY off) SELECT k + 1, upper(t) FROM scan_ao LIMIT 7;
SELECT count(*), count(DISTINCT k) FROM (SELECT k + 1 AS k, upper(t) FROM scan_ao LIMIT 7) s;
CREATE TABLE scan_ao_empty (LIKE scan_h) WITH (appendoptimized = true) DISTRIBUTED BY (k);
SELECT line FROM tess_plan('SELECT * FROM scan_ao_empty', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT * FROM scan_ao_empty');
SELECT line FROM tess_plan('SELECT gp_segment_id, k FROM scan_ao') ORDER BY n;
SELECT tess_same_rows('SELECT gp_segment_id, k FROM scan_ao');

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

-- System columns: the segment of a row, its place and its table, which
-- the core's scan reads under TessPack, of a heap table and of an
-- append-optimized one, whose Seq Scan runs then.
SELECT line FROM tess_plan('SELECT gp_segment_id, count(*), sum(v) FROM scan_h WHERE g < 50 GROUP BY 1') ORDER BY n;
SELECT tess_same_rows('SELECT gp_segment_id, count(*), sum(v) FROM scan_h WHERE g < 50 GROUP BY 1');
SELECT tess_same_rows('SELECT gp_segment_id, ctid, tableoid::regclass, k FROM scan_h WHERE g < 3');
SELECT line FROM tess_plan('SELECT gp_segment_id, ctid, tableoid::regclass, k FROM scan_ao WHERE g < 3', run => true) ORDER BY n;
SELECT tess_same_rows('SELECT gp_segment_id, ctid, tableoid::regclass, k FROM scan_ao WHERE g < 3');
SELECT tess_same_rows('SELECT gp_segment_id, ctid, tableoid::regclass, k FROM scan_co WHERE g < 3');

-- Partitions of other layouts of their columns: one with the column its
-- parent dropped, one made after it, one attached with its columns in
-- another order, one append-optimized in a third order.
CREATE TABLE scan_l (k int, d int, junk int, v bigint) DISTRIBUTED BY (k)
PARTITION BY RANGE (d);
CREATE TABLE scan_l_1 PARTITION OF scan_l FOR VALUES FROM (0) TO (10);
ALTER TABLE scan_l DROP COLUMN junk;
CREATE TABLE scan_l_2 PARTITION OF scan_l FOR VALUES FROM (10) TO (20);
CREATE TABLE scan_l_3 (v bigint, k int, d int) DISTRIBUTED BY (k);
ALTER TABLE scan_l ATTACH PARTITION scan_l_3 FOR VALUES FROM (20) TO (30);
CREATE TABLE scan_l_4 (d int, v bigint, k int) WITH (appendoptimized = true) DISTRIBUTED BY (k);
ALTER TABLE scan_l ATTACH PARTITION scan_l_4 FOR VALUES FROM (30) TO (40);
INSERT INTO scan_l SELECT i, i % 40, i * 7 FROM generate_series(1, 40000) i;
ANALYZE scan_l;
SELECT line FROM tess_plan('SELECT d % 3, count(*), sum(v) FROM scan_l WHERE k > 10 GROUP BY 1') ORDER BY n;
SELECT tess_same_rows('SELECT d % 3, count(*), sum(v) FROM scan_l WHERE k > 10 GROUP BY 1');
SELECT tess_same_rows('SELECT k, d, v FROM scan_l WHERE v % 11 = 1');
-- Without clauses: the append-optimized partition under the core's
-- Append, through TessFilter without a clause.
SELECT line FROM tess_plan('SELECT k, d, v FROM scan_l') ORDER BY n;
SELECT tess_same_rows('SELECT k, d, v FROM scan_l');

-- EXTRACT of a timestamp and of a timestamptz, before PostgreSQL 14
-- date_part, a float8: the kernels compute the fields in the filter, the
-- seconds and the milliseconds to the last bit of the core's, which the
-- columns made with Tessera off hold, NULL and infinity alike; the Julian
-- day, the epoch, the zone and the infinities go to the core's function
-- a row. Of a date, an SQL function, it is the date's timestamp's; of a
-- constant timestamptz, the same field on every row.
SET tessera.enable = off;
CREATE TABLE scan_ts AS
SELECT k, ts, tz,
	extract(second FROM ts) s, extract(milliseconds FROM ts) ms,
	extract(microseconds FROM ts) us, extract(minute FROM ts) mi,
	extract(hour FROM ts) h, extract(day FROM ts) d, extract(month FROM ts) mo,
	extract(quarter FROM ts) q, extract(week FROM ts) w, extract(year FROM ts) y,
	extract(decade FROM ts) de, extract(century FROM ts) c,
	extract(millennium FROM ts) mil, extract(isoyear FROM ts) iy,
	extract(dow FROM ts) dw, extract(isodow FROM ts) idw, extract(doy FROM ts) dy,
	extract(julian FROM ts) jul, extract(epoch FROM ts) ep,
	extract(doy FROM ts::date) dyd,
	extract(second FROM tz) tz_s, extract(milliseconds FROM tz) tz_ms,
	extract(hour FROM tz) tz_h, extract(day FROM tz) tz_d,
	extract(year FROM tz) tz_y, extract(timezone FROM tz) tz_z,
	extract(microseconds FROM tz) tz_us, extract(minute FROM tz) tz_mi,
	extract(week FROM tz) tz_w, extract(dow FROM tz) tz_dw,
	extract(doy FROM tz) tz_dy, extract(isoyear FROM tz) tz_iy,
	extract(hour FROM timestamptz '2021-03-14 10:30:00+00') c_h
FROM (SELECT i k,
		timestamp '1990-01-01' + i * interval '3 hours 17 minutes 29.123457 seconds' ts,
		timestamptz '1990-01-01 00:00:00+00' + i * interval '5 hours 3 minutes 7.654321 seconds' tz
	FROM generate_series(1, 30000) i
	UNION ALL VALUES (0, timestamp '0044-03-15 12:34:56.789012 BC',
		timestamptz '0044-03-15 12:34:56.789012+00 BC'),
	(-1, 'infinity', '-infinity'), (-2, NULL, NULL)) v (k, ts, tz)
DISTRIBUTED BY (k);
ANALYZE scan_ts;
SET tessera.enable = on;
\set q 'SELECT count(*) FROM scan_ts WHERE extract(second FROM ts) IS DISTINCT FROM s OR extract(milliseconds FROM ts) IS DISTINCT FROM ms OR extract(microseconds FROM ts) IS DISTINCT FROM us OR extract(minute FROM ts) IS DISTINCT FROM mi OR extract(hour FROM ts) IS DISTINCT FROM h OR extract(day FROM ts) IS DISTINCT FROM d OR extract(month FROM ts) IS DISTINCT FROM mo OR extract(quarter FROM ts) IS DISTINCT FROM q OR extract(week FROM ts) IS DISTINCT FROM w OR extract(year FROM ts) IS DISTINCT FROM y OR extract(decade FROM ts) IS DISTINCT FROM de OR extract(century FROM ts) IS DISTINCT FROM c OR extract(millennium FROM ts) IS DISTINCT FROM mil OR extract(isoyear FROM ts) IS DISTINCT FROM iy OR extract(dow FROM ts) IS DISTINCT FROM dw OR extract(isodow FROM ts) IS DISTINCT FROM idw OR extract(doy FROM ts) IS DISTINCT FROM dy OR extract(julian FROM ts) IS DISTINCT FROM jul OR extract(epoch FROM ts) IS DISTINCT FROM ep OR extract(doy FROM ts::date) IS DISTINCT FROM dyd OR extract(second FROM tz) IS DISTINCT FROM tz_s OR extract(milliseconds FROM tz) IS DISTINCT FROM tz_ms OR extract(hour FROM tz) IS DISTINCT FROM tz_h OR extract(day FROM tz) IS DISTINCT FROM tz_d OR extract(year FROM tz) IS DISTINCT FROM tz_y OR extract(timezone FROM tz) IS DISTINCT FROM tz_z OR extract(microseconds FROM tz) IS DISTINCT FROM tz_us OR extract(minute FROM tz) IS DISTINCT FROM tz_mi OR extract(week FROM tz) IS DISTINCT FROM tz_w OR extract(dow FROM tz) IS DISTINCT FROM tz_dw OR extract(doy FROM tz) IS DISTINCT FROM tz_dy OR extract(isoyear FROM tz) IS DISTINCT FROM tz_iy OR extract(hour FROM timestamptz ''2021-03-14 10:30:00+00'') IS DISTINCT FROM c_h'
SELECT line FROM tess_plan(:'q') ORDER BY n;
:q;
SELECT tess_same_rows('SELECT count(*), sum(k) FROM scan_ts WHERE extract(second FROM ts) > 30.5 OR extract(milliseconds FROM tz) < 5000 OR extract(year FROM ts) < 0');

-- A sequential scan a setting disables stays so: the ranking by the
-- model's times, which lowers a faster full scan's cost below a slower
-- index scan's, leaves the cost the core raised by disable_cost. The
-- node's own index scans are kept out by their gate, so that the core's
-- index scan stands.
CREATE TABLE scan_ix (k int, v int) DISTRIBUTED BY (k);
INSERT INTO scan_ix SELECT g, g % 100 FROM generate_series(1, 300000) g;
CREATE INDEX scan_ix_k ON scan_ix (k);
VACUUM ANALYZE scan_ix;
SET enable_bitmapscan = off;
SET tessera.index_min_rows = 1000000000;
SELECT line FROM tess_plan($$SELECT count(*), sum(v) FROM scan_ix WHERE k < 100000$$) ORDER BY n;
SET enable_seqscan = off;
SELECT line FROM tess_plan($$SELECT count(*), sum(v) FROM scan_ix WHERE k < 100000$$) ORDER BY n;
SELECT tess_same_rows($$SELECT count(*), sum(v) FROM scan_ix WHERE k < 100000$$);
RESET enable_seqscan;
RESET tessera.index_min_rows;
RESET enable_bitmapscan;
DROP TABLE scan_ix;
