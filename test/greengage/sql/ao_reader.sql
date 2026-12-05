-- The reader of append-only tables (nodes/ao_reader.c) against the
-- core's scan. Each query q runs with Tessera off, then on, and the two
-- results are the same; kept_as(q) shows that the pack read the table's
-- blocks itself, so the second result is the reader's.
SET optimizer = off;

CREATE FUNCTION kept_as(query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
	line text;
BEGIN
	FOR line IN EXECUTE 'EXPLAIN (VERBOSE, COSTS off) ' || query LOOP
		IF line LIKE '%Rows Kept As%' THEN
			RETURN NEXT btrim(line);
		END IF;
	END LOOP;
END
$$;

-- ao_row: columns added after rows were written, which those rows do not
-- store and read as the column's missing value.
CREATE TABLE ao_added (id int, a int)
WITH (appendonly = true, orientation = row) DISTRIBUTED BY (id);
INSERT INTO ao_added SELECT g, g FROM generate_series(1, 20000) g;
ALTER TABLE ao_added ADD COLUMN b int DEFAULT 7;
INSERT INTO ao_added SELECT g, g, g FROM generate_series(20001, 30000) g;
ALTER TABLE ao_added ADD COLUMN c text DEFAULT 'x';
INSERT INTO ao_added SELECT g, g, NULL, 'y' || g
FROM generate_series(30001, 35000) g;

\set q 'SELECT count(*), sum(a), sum(b), count(b), count(c), sum(length(c)) FROM ao_added'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

-- ao_row: rows larger than a block, each alone in a block of its own,
-- and rows past 64 kB, whose memtuples take the layout of a large one,
-- between blocks of small rows.
CREATE TABLE ao_large (id int, t text, k int)
WITH (appendonly = true, orientation = row, blocksize = 8192) DISTRIBUTED BY (id);
ALTER TABLE ao_large ALTER COLUMN t SET STORAGE plain;
INSERT INTO ao_large SELECT g, md5(g::text), g % 5 FROM generate_series(1, 5000) g;
INSERT INTO ao_large
SELECT g, (SELECT string_agg(md5(g::text || i::text), '') FROM generate_series(1, 300) i),
	g % 5
FROM generate_series(5001, 5300) g;
INSERT INTO ao_large
SELECT g, (SELECT string_agg(md5(g::text || i::text), '') FROM generate_series(1, 2200) i),
	g % 5
FROM generate_series(5301, 5320) g;
INSERT INTO ao_large SELECT g, md5(g::text), g % 5 FROM generate_series(5321, 10000) g;
-- Some of the rows that fill a block of their own are deleted: the row
-- number of such a block says whether its row is visible.
DELETE FROM ao_large WHERE id BETWEEN 5001 AND 5320 AND id % 3 = 0;

\set q 'SELECT count(*), sum(length(t)), sum(k), sum(id::int8 * k) FROM ao_large'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

-- ao_row and ao_column, compressed, with NULLs of fixed and of variable
-- width before other attributes, and negative narrow values.
CREATE TABLE ao_zstd (id int, a int8, n int4, t text, s int2)
WITH (appendonly = true, orientation = row, compresstype = zstd) DISTRIBUTED BY (id);
INSERT INTO ao_zstd
SELECT g, g * 3, CASE WHEN g % 5 = 0 THEN NULL ELSE g END,
	CASE WHEN g % 7 = 0 THEN NULL ELSE md5(g::text) END, (g % 300 - 150)::int2
FROM generate_series(1, 50000) g;
CREATE TABLE aoco_zstd (LIKE ao_zstd)
WITH (appendonly = true, orientation = column, compresstype = zstd) DISTRIBUTED BY (id);
INSERT INTO aoco_zstd SELECT * FROM ao_zstd;
CREATE TABLE aoco_rle (id int, a int, s int2)
WITH (appendonly = true, orientation = column, compresstype = rle_type)
DISTRIBUTED BY (id);
INSERT INTO aoco_rle
SELECT g, g / 1000, (g / 500 % 50 - 25)::int2 FROM generate_series(1, 50000) g;

\set q 'SELECT count(*), sum(a), sum(n), count(n), count(t), sum(length(t)), sum(s) FROM ao_zstd'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*), sum(a), sum(n), count(n), count(t), sum(length(t)), sum(s) FROM aoco_zstd'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*), sum(a), sum(s) FROM aoco_rle'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

-- Deleted and updated rows, which the visibility map hides, over several
-- inserts; and a column added to an ao_column table later.
CREATE TABLE ao_deleted (id int, a int)
WITH (appendonly = true, orientation = row) DISTRIBUTED BY (id);
INSERT INTO ao_deleted SELECT g, g FROM generate_series(1, 30000) g;
INSERT INTO ao_deleted SELECT g, -g FROM generate_series(30001, 40000) g;
DELETE FROM ao_deleted WHERE id % 3 = 0;
UPDATE ao_deleted SET a = a + 1 WHERE id % 11 = 0;
CREATE TABLE aoco_deleted (id int, a int, t text)
WITH (appendonly = true, orientation = column) DISTRIBUTED BY (id);
INSERT INTO aoco_deleted SELECT g, g, md5(g::text) FROM generate_series(1, 30000) g;
DELETE FROM aoco_deleted WHERE id % 3 = 0;
ALTER TABLE aoco_deleted ADD COLUMN b int DEFAULT 5;
INSERT INTO aoco_deleted SELECT g, g, md5(g::text), g FROM generate_series(30001, 35000) g;

\set q 'SELECT count(*), sum(a), sum(id) FROM ao_deleted'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*), sum(a), sum(b), count(t), sum(length(t)) FROM aoco_deleted'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

-- Empty tables, and a LIMIT that stops the scan inside a block.
CREATE TABLE ao_empty (id int, a int)
WITH (appendonly = true, orientation = row) DISTRIBUTED BY (id);
CREATE TABLE aoco_empty (id int, a int)
WITH (appendonly = true, orientation = column) DISTRIBUTED BY (id);

\set q 'SELECT count(*), sum(a) FROM ao_empty'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*), sum(a) FROM aoco_empty'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*) FROM (SELECT a FROM ao_added WHERE a % 2 = 0 LIMIT 1000) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');

\set q 'SELECT count(*) FROM (SELECT a FROM aoco_zstd WHERE a % 2 = 0 LIMIT 1000) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT kept_as(:'q');
