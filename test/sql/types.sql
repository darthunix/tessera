CREATE EXTENSION tessera;
-- EXPLAIN in the same words on every core: see the file.
\getenv abs_srcdir PG_ABS_SRCDIR
\set core_neutral :abs_srcdir '/sql/include/core_neutral.sql'
\set ECHO none
\i :core_neutral
\set ECHO all
LOAD 'tessera_nodes';
LOAD 'tessera_kernels';

-- The same result with Tessera on and off, as text.
CREATE FUNCTION types_same(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    with_tessera text[];
    without_tessera text[];
    wrapped text := format('SELECT array_agg(q::text ORDER BY q::text) FROM (%s) AS q', query);
BEGIN
    PERFORM set_config('tessera.enable', 'on', true);
    EXECUTE wrapped INTO with_tessera;
    PERFORM set_config('tessera.enable', 'off', true);
    EXECUTE wrapped INTO without_tessera;
    PERFORM set_config('tessera.enable', 'on', true);
    IF with_tessera IS DISTINCT FROM without_tessera THEN
        RETURN format('on: %s off: %s', with_tessera, without_tessera);
    END IF;
    RETURN 'same';
END
$$;

-- Keys the table keeps in a word besides int4 and int8: int2, date, bool
-- as int4, timestamp and timestamptz as int8; negative values, NULL.
CREATE TABLE types_f AS
SELECT i AS id,
       CASE WHEN i % 11 = 0 THEN NULL ELSE (i % 50 - 25)::int2 END AS s,
       CASE WHEN i % 13 = 0 THEN NULL ELSE date '2000-01-01' + (i % 40 - 20) END AS d,
       CASE WHEN i % 17 = 0 THEN NULL ELSE timestamp '2000-01-01' + (i % 30) * interval '1 hour' - interval '10 hours' END AS ts,
       CASE WHEN i % 19 = 0 THEN NULL ELSE timestamptz '2000-01-01 00:00+00' + (i % 30) * interval '1 minute' END AS tz,
       CASE WHEN i % 23 = 0 THEN NULL ELSE i % 3 = 0 END AS b,
       i % 1000 AS v
FROM generate_series(1, 3000) AS i;
CREATE TABLE types_d AS
SELECT i AS id, (i - 25)::int2 AS s, date '2000-01-01' + (i - 20) AS d,
       timestamp '2000-01-01' + i * interval '1 hour' - interval '10 hours' AS ts,
       timestamptz '2000-01-01 00:00+00' + i * interval '1 minute' AS tz,
       i % 2 = 0 AS b, i AS w
FROM generate_series(0, 49) AS i;
ANALYZE types_f, types_d;
SET max_parallel_workers_per_gather = 0;
SET enable_mergejoin = off;
SET enable_nestloop = off;

-- Hash joins on each type, and int2 against int4 and int8.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f JOIN types_d ON types_f.d = types_d.d;
SELECT types_same($$SELECT count(*), sum(types_d.w) FROM types_f JOIN types_d ON types_f.s = types_d.s$$);
SELECT types_same($$SELECT count(*), sum(types_d.w) FROM types_f JOIN types_d ON types_f.d = types_d.d$$);
SELECT types_same($$SELECT count(*), sum(types_d.w) FROM types_f JOIN types_d ON types_f.ts = types_d.ts$$);
SELECT types_same($$SELECT count(*), sum(types_d.w) FROM types_f JOIN types_d ON types_f.tz = types_d.tz$$);
SELECT types_same($$SELECT count(*), sum(types_d.w) FROM types_f JOIN types_d ON types_f.b = types_d.b AND types_f.s = types_d.s$$);
SELECT types_same($$SELECT count(*) FROM types_f JOIN types_d ON types_f.s = types_d.w$$);
SELECT types_same($$SELECT count(*) FROM types_f JOIN types_d ON types_f.s = types_d.w::bigint$$);
SELECT types_same($$SELECT types_f.d, types_d.w FROM types_f LEFT JOIN types_d ON types_f.d = types_d.d WHERE types_f.v < 30$$);
-- Comparisons of dates, timestamps and timestamps with time zone run in
-- batches as those of their integers: infinities are the integers'
-- extremes, NULL is no row.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE d < '2000-01-05' AND ts >= '2000-01-01 03:00' AND tz <> '2000-01-01 00:05+00';
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d < '2000-01-05'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d >= '-infinity' AND d <= 'infinity' AND d <> '1999-12-25'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE ts BETWEEN '2000-01-01 02:00' AND '2000-01-01 12:30' OR ts > 'infinity'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE tz > '2000-01-01 00:10+00' AND tz <= 'infinity' OR tz = '-infinity'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE ts > '2000-01-01 12:00' OR ts = '1999-12-31 20:00' OR tz < '2000-01-01 00:03+00'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE ts < '2000-01-01 03:00' AND ts <> '1999-12-31 22:00' AND tz >= '2000-01-01 00:02+00' AND tz <> '2000-01-01 00:07+00'$$);
CREATE TABLE types_inf AS SELECT d, ts, tz FROM types_d
UNION ALL SELECT 'infinity', 'infinity', '-infinity' UNION ALL SELECT '-infinity', '-infinity', 'infinity';
SELECT types_same($$SELECT d, ts, tz FROM types_inf WHERE d > '2000-01-10' AND ts > '2000-01-01 05:00'$$);
SELECT types_same($$SELECT d FROM types_inf WHERE d < '1999-12-15' OR tz > '2000-01-01 00:30+00'$$);
DROP TABLE types_inf;
-- A date against a timestamp constant: the timestamp made the date bound
-- each comparison keeps, a midnight or within a day, infinities the
-- dates', dates past the timestamps' range above every finite timestamp
-- and below infinity, the constant on either side; a timestamp column
-- stays row by row.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE d >= date '2000-01-01' + interval '1 day';
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d >= date '1999-12-25' + interval '1 day' AND d < timestamp '2000-01-10 12:00'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d > timestamp '2000-01-03 12:00' OR d <= timestamp '1999-12-20 00:00:01'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d = timestamp '2000-01-03' OR d = timestamp '2000-01-04 00:00:01'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d <> timestamp '2000-01-03' AND d <> timestamp '2000-01-05 06:00'$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE timestamp '2000-01-02 06:00' < d AND timestamp '2000-01-12' >= d$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d < timestamp '1999-12-31 23:00' OR d > timestamp '1999-12-11 00:00' - interval '1 hour'$$);
CREATE TABLE types_dinf AS SELECT d FROM types_d
UNION ALL SELECT 'infinity' UNION ALL SELECT '-infinity' UNION ALL SELECT '294277-01-01' UNION ALL SELECT '5874897-12-31';
SELECT types_same($$SELECT d FROM types_dinf WHERE d < 'infinity'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d > '294276-12-31 23:59'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d = 'infinity'::timestamp OR d = '-infinity'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d >= '-infinity'::timestamp AND d <= '2000-01-01'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d <> 'infinity'::timestamp AND d > '1999-12-31 12:00'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d = '2000-01-01 06:00'::timestamp$$);
SELECT types_same($$SELECT d FROM types_dinf WHERE d <> '1999-12-31 18:00'::timestamp$$);
DROP TABLE types_dinf;
-- The edges of the bound: the Julian day 0, the days around 2000-01-01,
-- the last day of the timestamps and the first past it, the last date,
-- infinities; each operator, the timestamp on either side, against a
-- midnight, a microsecond either side of it, a time before 2000 past
-- midnight, the first and the last timestamp, and infinities.
CREATE TABLE types_dedge AS
SELECT d::date AS d
FROM unnest(ARRAY['4714-11-24 BC', '1999-12-30', '1999-12-31', '2000-01-01', '2000-01-02',
                  '294276-12-31', '294277-01-01', '5874897-12-31', 'infinity', '-infinity']) AS d;
EXPLAIN (COSTS OFF) SELECT d FROM types_dedge WHERE d < '2000-01-01 00:00:00.000001'::timestamp;
CREATE FUNCTION types_dbound() RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    stamp text;
    op text;
    query text;
    result text;
    failures text := '';
BEGIN
    FOREACH stamp IN ARRAY ARRAY['2000-01-01 00:00', '2000-01-01 00:00:00.000001',
                                 '1999-12-31 23:59:59.999999', '1999-12-31 12:00',
                                 '4714-11-24 00:00 BC', '294276-12-31 23:59:59.999999',
                                 'infinity', '-infinity'] LOOP
        FOREACH op IN ARRAY ARRAY['<', '<=', '=', '<>', '>', '>='] LOOP
            FOREACH query IN ARRAY ARRAY[
                format('SELECT d FROM types_dedge WHERE d %s %L::timestamp', op, stamp),
                format('SELECT d FROM types_dedge WHERE %L::timestamp %s d', stamp, op)
            ] LOOP
                result := types_same(query);
                IF result <> 'same' THEN
                    failures := failures || query || ': ' || result || E'\n';
                END IF;
            END LOOP;
        END LOOP;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END
$$;
SELECT types_dbound();
DROP FUNCTION types_dbound();
DROP TABLE types_dedge;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE d > ts;
-- A smallint is its value sign-extended in the word and a boolean 0 or 1:
-- their comparisons run in batches as int4's; a smallint's arithmetic as
-- int4's, a smallint result checked against its range (22003), with an
-- integer as int4's, with a bigint as int8's over the smallint widened;
-- a boolean column is a condition, true where it is true, unknown where
-- NULL.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE s > 5 AND b AND s * 2 + 1 < 40;
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s > 5$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s = -3::int2 OR s <> 7 AND s < 20::int8$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s * 2 + 1 < 40 AND s - v::int2 > -1000 AND -s < 10$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s / 3 = 2 OR s % 7 = 1 OR s + 100000 > 100010 OR s * 3::int8 < -60$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s::int4 > 10 OR (v % 100)::int2 = 42$$);
SELECT types_same($$SELECT s * 1000, s + 32000, s::int8 - 5, s * 40 FROM types_f WHERE v < 50$$);
\set VERBOSITY terse
SELECT count(*) FROM types_f WHERE s * 2000::int2 > 0;
SELECT count(*) FROM types_f WHERE (v * 100)::int2 > 0;
SELECT count(*) FROM types_f WHERE s / (s - s) > 0;
\set VERBOSITY default
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE b$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE NOT b$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE b IS NOT TRUE AND b IS NOT UNKNOWN$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE b = false OR b < true AND s > 0$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE (b OR s > 20) AND NOT (b AND s < -20)$$);
SELECT types_same($$SELECT CASE WHEN b THEN v ELSE -v END, count(*) FROM types_f GROUP BY 1$$);
-- GREATEST and LEAST in batches: the argument that beats the result so
-- far by the type's comparison, NULLs aside, a scalar among them; abs of
-- an integer as GREATEST(x, -x), the smallest one failing as abs does;
-- IS [NOT] DISTINCT FROM as a condition of its parts.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE greatest(s, v % 7, 3) > 5 AND abs(s) < 10 AND s IS DISTINCT FROM 4;
SELECT types_same($$SELECT greatest(s, v % 7), least(s, v % 7, 0), greatest(s::int, NULL, v % 5), least(d, date '2000-01-05'), greatest(ts, timestamp '2000-01-01 05:00') FROM types_f WHERE v < 60$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE greatest(s, v % 7, 3) > 5 AND least(s, 0) < -10$$);
SELECT types_same($$SELECT abs(s), abs(v - 500), abs((v - 500)::int8) FROM types_f WHERE v < 40 OR v > 980$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE abs(s) < 10 AND abs(v - 500) > 400$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s IS DISTINCT FROM 4$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s IS NOT DISTINCT FROM 4 OR b IS DISTINCT FROM true$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d IS DISTINCT FROM date '2000-01-03' AND (s + 1) IS DISTINCT FROM (v % 3)$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s IS DISTINCT FROM (CASE WHEN v > 2000 THEN s END)$$);
CREATE TABLE types_min AS SELECT -2147483648 AS x, (-32768)::int2 AS y;
\set VERBOSITY terse
SELECT count(*) FROM types_min WHERE abs(x) > 0;
SELECT count(*) FROM types_min WHERE abs(y) > 0;
-- The edges of a smallint result, one error a statement, with Tessera on
-- and off: the least smallint over -1, negated, minus one; an integer
-- past the smallint range cast; the least smallint % -1, which is 0.
CREATE TABLE types_sedge AS SELECT y, s, 32768 AS x, -32769 AS z
FROM types_min, unnest(ARRAY[-32767, -1, 0, 1, 32767]::int2[]) AS s;
EXPLAIN (COSTS OFF) SELECT s + 0::int2, s / -1::int2, y % -1::int2, count(*) FROM types_sedge GROUP BY 1, 2, 3;
SELECT types_same($$SELECT s + 0::int2, s - 0::int2, s * 1::int2, s / 1::int2, s / -1::int2, s % -1::int2, -s, s::int4::int2, y % -1::int2, count(*) FROM types_sedge GROUP BY 1, 2, 3, 4, 5, 6, 7, 8, 9$$);
SELECT count(*) FROM types_sedge WHERE y / -1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE -y > 0;
SELECT count(*) FROM types_sedge WHERE y - 1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE s + 1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE x::int2 > 0;
SELECT count(*) FROM types_sedge WHERE z::int2 > 0;
SET tessera.enable = off;
SELECT count(*) FROM types_sedge WHERE y / -1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE -y > 0;
SELECT count(*) FROM types_sedge WHERE y - 1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE s + 1::int2 > 0;
SELECT count(*) FROM types_sedge WHERE x::int2 > 0;
SELECT count(*) FROM types_sedge WHERE z::int2 > 0;
RESET tessera.enable;
DROP TABLE types_sedge;
-- The first row that fails gives its error, as the core meets them row by
-- row: 64 rows, row 2 -32768 / -1, past the range, before a division by
-- zero at row 5, then the reverse, with Tessera on and off.
CREATE TABLE types_sfirst AS
SELECT i, CASE WHEN i IN (2, 5) THEN -32768 ELSE 1 END::int2 AS a,
       CASE WHEN i = 2 THEN -1 WHEN i = 5 THEN 0 ELSE 1 END::int2 AS b,
       CASE WHEN i = 2 THEN 0 WHEN i = 5 THEN -1 ELSE 1 END::int2 AS c
FROM generate_series(1, 64) AS i;
EXPLAIN (COSTS OFF) SELECT sum(a / b) FROM types_sfirst;
SELECT sum(a / b) FROM types_sfirst;
SELECT sum(a / c) FROM types_sfirst;
SET tessera.enable = off;
SELECT sum(a / b) FROM types_sfirst;
SELECT sum(a / c) FROM types_sfirst;
RESET tessera.enable;
DROP TABLE types_sfirst;
\set VERBOSITY default
DROP TABLE types_min;
-- IN and NOT IN of integer constants: a set of the integer words, sorted,
-- each row's word looked up; NULL x unknown, a NULL in the list making
-- every miss unknown, for a smallint, an integer, a date and a bigint
-- expression, under NOT and in a CASE.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE v IN (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33);
CREATE FUNCTION types_list(step int, first int, count int, quote text DEFAULT '') RETURNS text
LANGUAGE sql AS $$
SELECT string_agg(quote || (first + g * step)::text || quote, ',') FROM generate_series(0, count - 1) AS g
$$;
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v IN (%s)$$, types_list(7, 3, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v NOT IN (%s)$$, types_list(7, 3, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v IN (%s, %s)$$, types_list(-7, 300, 40), types_list(13, 5, 20)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v NOT IN (%s, NULL)$$, types_list(7, 3, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v IN (%s, NULL) OR v < 5$$, types_list(7, 3, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE s IN (%s)$$, types_list(3, -20, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE NOT (s IN (%s, NULL))$$, types_list(3, -20, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE (v %% 100)::int8 IN (%s)$$, types_list(3, 1, 40)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE d IN (%s)$$, (SELECT string_agg(quote_literal(date '1999-12-10' + g), ',') FROM generate_series(0, 38) AS g)));
SELECT types_same(format($$SELECT sum(CASE WHEN v IN (%s) THEN 1 ELSE 0 END), count(*) FROM types_f$$, types_list(11, 0, 50)));
-- A short list is a set too: a whole word compares its values with every
-- key at once, up to 64 int4 or 16 int8 keys, a longer list halves; an
-- int4 value equals no key beyond its range, for IN and for NOT IN.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f WHERE s IN (-3, 7);
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v IN (%s)$$, types_list(3, 1, 80)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE v NOT IN (%s)$$, types_list(3, 1, 80)));
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE v IN (900, 4294967301)$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE v NOT IN (-4294967291, 4294967301, 7)$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE s IN (-3, 7, NULL) OR s NOT IN (1, 2, 3)$$);
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE (v %% 100)::int8 IN (%s)$$, types_list(9, 2, 12)));
SELECT types_same(format($$SELECT count(*), sum(v) FROM types_f WHERE (v %% 100)::int8 NOT IN (%s, NULL) IS NULL$$, types_list(9, 2, 12)));
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE ts IN (timestamp '2000-01-01 02:00', timestamp '1999-12-31 20:00') OR b IN (true)$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE d NOT IN (date '2000-01-05', date '1999-12-20')$$);
SELECT types_same($$SELECT count(*), sum(v) FROM types_f WHERE tz IN (timestamptz '2000-01-01 00:05+00', timestamptz '2000-01-01 00:17+00')$$);
DROP FUNCTION types_list(int, int, int, text);
-- Text in batches under a deterministic collation, where equal strings are
-- equal bytes: equality and inequality of text, varchar and char(n), whose
-- trailing spaces do not count, a constant on either side or two columns,
-- IN and NOT IN through them; starts_with; LIKE and NOT LIKE by the
-- pattern's pieces (a prefix, a suffix, one inside, several, an exact
-- string, '%' alone, the empty one, multibyte text), another pattern (_ or
-- an escape) through the core's function a row; the lengths; values
-- compressed and stored outside the row; a nondeterministic collation
-- row by row.
CREATE TABLE types_t (id int, t text, t2 text, vc varchar(10), bc char(6), long text, ext text, u text, sp text);
ALTER TABLE types_t ALTER COLUMN ext SET STORAGE EXTERNAL;
INSERT INTO types_t
SELECT i, CASE WHEN i % 13 = 0 THEN NULL ELSE 'key-' || (i % 97) END,
       CASE WHEN i % 5 = 0 THEN 'key-' || (i % 96) ELSE 'key-' || (i % 97) END,
       ('v' || i % 30)::varchar(10),
       CASE WHEN i % 17 = 0 THEN NULL ELSE ('c' || i % 7)::char(6) END,
       CASE WHEN i % 50 = 0 THEN repeat('xy', 3000) || i ELSE 'short' || i END,
       CASE WHEN i % 60 = 0 THEN repeat('z', 3000) || i ELSE 'e' || i END,
       'ключ-' || i % 11,
       repeat(' ', i % 3) || 'p' || i % 5 || repeat(' ', i % 4)
FROM generate_series(1, 3000) AS i;
ANALYZE types_t;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_t WHERE t = 'key-5' AND vc <> 'v3' AND bc = 'c1' AND t LIKE 'key-1%';
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t = 'key-5' OR 'key-50' = t$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t <> 'key-5' AND t = t2$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t <> t2 OR vc = 'v3'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE bc = 'c1' OR bc = 'c2    ' OR bc <> 'c3'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t IN ('key-1', 'key-2', 'key-50') OR vc IN ('v7', 'v8')$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t NOT IN ('key-1', 'key-2')$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t NOT IN ('key-1', NULL)$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE starts_with(t, 'key-1') OR t ^@ 'key-2'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t LIKE 'key-1%'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t LIKE '%-5' OR t LIKE '%y-9%'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t LIKE 'key-%1%' OR t LIKE 'k%y%-%9'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t LIKE 'key-50' OR t LIKE '%' OR t LIKE ''$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t LIKE 'key_1%' OR t LIKE 'key\-2%'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE t NOT LIKE '%9%' AND t NOT LIKE 'key-1_'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE bc LIKE 'c1%' OR bc LIKE '%2 ' OR vc LIKE 'v1%'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE u LIKE 'клю%' AND u LIKE '%ч-1%' AND u NOT LIKE '%-1'$$);
SELECT types_same($$SELECT length(t), length(bc), octet_length(bc), char_length(u), count(*) FROM types_t GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT octet_length(u), length(long), octet_length(ext), character_length(ext), count(*) FROM types_t GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT count(*) FROM types_t WHERE long LIKE 'xyxy%50' OR long = repeat('xy', 3000) || '100' OR ext LIKE '%zzz6%' OR length(ext) > 3000$$);
-- Pieces of a string as text values of the batch: substring from and for
-- (a start before the first character, a length past the end, zero or
-- overflowing, none), substr, left and right of either sign, the trims of
-- spaces, char(n) as text; compared, in an IN list, grouped and returned,
-- over multibyte, compressed and external strings; a negative length
-- fails as the core's.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_t WHERE substring(t, 1, 5) = 'key-5' AND left(u, 3) = 'клю' AND rtrim(sp) = 'p1';
EXPLAIN (COSTS OFF) SELECT left(t, 5), count(*) FROM types_t GROUP BY 1;
SELECT types_same($$SELECT count(*), sum(id) FROM types_t WHERE substring(t, 1, 5) = 'key-5' OR substr(t, 5) = '7' OR substring(t FROM 0 FOR 3) = 'ke'$$);
EXPLAIN (COSTS OFF) SELECT substring(t, -1, 4), substring(t, 3, 2147483647), substring(t, 2147483647, 5), count(*) FROM types_t GROUP BY 1, 2, 3;
SELECT types_same($$SELECT substring(t, -1, 4), substring(t, 3, 2147483647), substring(t, 2147483647, 5), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT substring(t, 4, 0), substring(t, -5, 3), substring(u, 2, 3), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT substr(u, 6), left(u, -2), left(u, -20), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT right(u, 3), right(u, -3), right(u, 20), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT left(t, 0), right(t, -2147483648), left(t, 5), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT substring(u FROM 1 FOR 4), count(*) FROM types_t WHERE substring(u FROM 1 FOR 4) IN ('ключ', 'x') AND length(substring(t, 2)) > 4 GROUP BY 1$$);
SELECT types_same($$SELECT bc::text, rtrim(sp), ltrim(sp), count(*) FROM types_t GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT btrim(sp), rtrim(bc), count(*) FROM types_t GROUP BY 1, 2$$);
SELECT types_same($$SELECT count(*) FROM types_t WHERE bc::text = 'c1' OR btrim(sp) = 'p2' OR substring(long, 5990, 20) LIKE '%xy%' OR substring(ext, 2990) = 'zzzzzzzzzz60'$$);
\set VERBOSITY terse
SELECT count(*) FROM types_t WHERE substring(t, 2, -1) = 'x';
SELECT count(*) FROM types_t WHERE t IS NULL AND substring(t, 2, -1) = 'x';
\set VERBOSITY default
CREATE COLLATION types_tci (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_t WHERE t COLLATE types_tci = 'KEY-5';
SELECT types_same($$SELECT count(*) FROM types_t WHERE t COLLATE types_tci = 'KEY-5'$$);
DROP COLLATION types_tci;
DROP TABLE types_t;

-- spec: regexp-functions/Query 29's key
-- spec: regexp-functions/Matches and replacements
-- spec: regexp-functions/Patterns the crate does not take, or that change
-- spec: regexp-functions/The same results at any value
-- regexp_replace(text, text, text) in batches over Datum values. The
-- crate pg-regex computes a pattern's rows once the core's function has
-- computed tessera.regexp_compile_rows of them, set to 1 here, and each
-- pattern is first computed over a batch of a table of one row, so that
-- the crate computes the rows under test, which a build with assertions
-- compares with the core's function a row at a time. Over 3000 rows,
-- several batches, of URLs with and without www. and a path, of a
-- multibyte host, other strings, multibyte UTF-8, NULL rows, empty
-- strings and a compressed value: query 29's key as a grouping's key;
-- matches at the start, inside, at the end, empty, and none; the
-- replacements \1 to \9, \&, \\, \ before another character, and none;
-- patterns the crate refuses, \d and a back reference, which the core's
-- function computes inside the step; 40 patterns given by a parameter of
-- a prepared statement's generic plan, in turns; and a new pattern at the
-- setting's default, whose first rows the core's function computes, of
-- regexp_replace, of a filter by ~, of regexp_match, of its subscript and
-- of substring.
CREATE TABLE types_re AS
SELECT i AS id,
       CASE WHEN i = 1004 THEN 'https://www.long.ru/' || repeat('ab', 5000)
            WHEN i % 11 = 0 THEN NULL
            WHEN i % 11 = 1 THEN ''
            WHEN i % 11 = 2 THEN 'ключ-' || i % 7 || '/путь/' || i
            WHEN i % 11 = 3 THEN 'no url ' || i
            WHEN i % 11 = 4 THEN 'https://www.пример' || i % 3 || '.рф/' || i
            ELSE CASE WHEN i % 3 = 0 THEN 'http://' ELSE 'https://' END ||
                 CASE WHEN i % 4 = 0 THEN '' ELSE 'www.' END ||
                 'site' || i % 37 || '.ru' ||
                 CASE WHEN i % 5 = 0 THEN '' ELSE '/' || md5(i::text) || '/x.html?q=' || i END
       END AS u
FROM generate_series(1, 3000) AS i;
CREATE TABLE types_re_warm AS SELECT 'https://www.warm.ru/x'::text AS u;
ANALYZE types_re, types_re_warm;
SELECT pg_column_compression(u) AS compressed, octet_length(u) FROM types_re WHERE id = 1004;
-- Each pattern and replacement over the table of one row.
CREATE FUNCTION types_regexp_warm(pairs text[]) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
    pair text[];
BEGIN
    FOREACH pair SLICE 1 IN ARRAY pairs LOOP
        PERFORM regexp_replace(u, pair[1], pair[2]), count(*) FROM types_re_warm GROUP BY 1;
    END LOOP;
END $$;
-- spec: regexp-functions/The setting's values
SHOW tessera.regexp_compile_rows;
SET tessera.regexp_compile_rows = 1;
\set VERBOSITY terse
SET tessera.regexp_compile_rows = 0;
\echo :LAST_ERROR_SQLSTATE
\set VERBOSITY default
SHOW tessera.regexp_compile_rows;
EXPLAIN (COSTS OFF) SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, avg(length(u)) AS l, count(*) AS c, min(u) FROM types_re WHERE u <> '' GROUP BY k HAVING count(*) > 10 ORDER BY l DESC, k LIMIT 25;
SELECT types_regexp_warm(ARRAY[['^https?://(?:www\.)?([^/]+)/.*$', '\1'],
                               ['^https?', 'ftp'], ['([0-9]+)', '<\1>'], ['([a-z]+)$', '\1!'],
                               ['x*', '-'], ['zzz', 'y'],
                               ['^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)', '\9\8\7\6\5\4\3\2\1'],
                               ['site[0-9]+', '<\&>'], ['\.ru', '\\RU'], ['/', '\q'],
                               ['[aeiou]', '_'], ['\d+', '#'], ['([a-z])\1', '<\1\1>']]);
-- The crate computed rows of a query: its count of rows grew.
\getenv libdir PG_LIBDIR
\getenv dlsuffix PG_DLSUFFIX
\set kernels_module_test :libdir '/tessera_kernels_module_test' :dlsuffix
CREATE FUNCTION regexp_crate_rows() RETURNS int8
AS :'kernels_module_test', 'tessera_test_kernels_module_regexp_crate_rows'
LANGUAGE C STRICT;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, avg(length(u)) AS l, count(*) AS c, min(u) FROM types_re WHERE u <> '' GROUP BY k HAVING count(*) > 10 ORDER BY l DESC, k LIMIT 25$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
DROP FUNCTION regexp_crate_rows();
SELECT types_same($$SELECT regexp_replace(u, '^https?://(?:www\.)?([^/]+)/.*$', '\1') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT regexp_replace(u, '^https?', 'ftp'), regexp_replace(u, '([0-9]+)', '<\1>'), regexp_replace(u, '([a-z]+)$', '\1!'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, 'x*', '-'), regexp_replace(u, 'zzz', 'y'), count(*) FROM types_re GROUP BY 1, 2$$);
SELECT types_same($$SELECT regexp_replace(u, '^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)', '\9\8\7\6\5\4\3\2\1'), regexp_replace(u, 'site[0-9]+', '<\&>'), count(*) FROM types_re GROUP BY 1, 2$$);
SELECT types_same($$SELECT regexp_replace(u, '\.ru', '\\RU'), regexp_replace(u, '/', '\q'), regexp_replace(u, '[aeiou]', '_'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, '\d+', '#'), regexp_replace(u, '([a-z])\1', '<\1\1>'), count(*) FROM types_re GROUP BY 1, 2$$);
-- The 40 patterns given by a parameter, twice each in turns, by a generic
-- plan made with Tessera on and one made with it off.
SET plan_cache_mode = force_generic_plan;
PREPARE types_re_turn_on(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, $1, '\1') AS k, count(*) AS c FROM types_re WHERE id <= 400 GROUP BY 1) AS q;
PREPARE types_re_turn_off(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, $1, '\1') AS k, count(*) AS c FROM types_re WHERE id <= 400 GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) EXECUTE types_re_turn_on('');
CREATE FUNCTION types_regexp_turns() RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    pattern text;
    with_tessera text;
    without_tessera text;
    failures text := '';
BEGIN
    FOR turn IN 1..2 LOOP
        FOR n IN 1..40 LOOP
            pattern := '^https?://(?:www\.)?site' || n || '([0-9]*)\.ru/';
            PERFORM set_config('tessera.enable', 'on', true);
            EXECUTE format('EXECUTE types_re_turn_on(%L)', pattern) INTO with_tessera;
            PERFORM set_config('tessera.enable', 'off', true);
            EXECUTE format('EXECUTE types_re_turn_off(%L)', pattern) INTO without_tessera;
            PERFORM set_config('tessera.enable', 'on', true);
            IF with_tessera IS DISTINCT FROM without_tessera THEN
                failures := failures || pattern || ' ';
            END IF;
        END LOOP;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END $$;
SELECT types_regexp_turns();
DROP FUNCTION types_regexp_turns();
DEALLOCATE types_re_turn_on;
DEALLOCATE types_re_turn_off;
RESET plan_cache_mode;
-- At the setting's default, a pattern not seen before: the core's
-- function computes its first 1024 rows, the crate the rest.
RESET tessera.regexp_compile_rows;
SELECT types_same($$SELECT regexp_replace(u, '^https?://(?:www[.])?([^/]+)/.*$', '\1') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT id FROM types_re WHERE u ~ '^https?://(www[.])?site[0-9]'$$);
SELECT types_same($$SELECT regexp_match(u, '^https?://(?:www[.])?([^/]+)/') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT substring(u FROM '^https?://(?:www[.])?([a-z]+)[0-9]') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT (regexp_match(u, '^(https?)://(?:www[.])?([a-z]+)[0-9]'))[2] AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SET tessera.regexp_compile_rows = 1;
-- spec: regexp-functions/The core's errors
-- The core's errors, with Tessera on and then off: an invalid pattern at
-- the first row, and none over a table of no row; a nondeterministic
-- collation, which leaves the expression to the core; and no collation,
-- a column of collation "C" against a pattern a subquery takes from a
-- column of collation "POSIX", which the step leaves to the core's
-- function: its result's length, as a grouping by it would need the
-- collation the parser cannot choose.
CREATE TABLE types_re_none (u text);
CREATE TABLE types_re_c (u text COLLATE "C");
INSERT INTO types_re_c SELECT u FROM types_re WHERE id <= 100;
CREATE TABLE types_re_posix (p text COLLATE "POSIX");
INSERT INTO types_re_posix VALUES ('[0-9]+');
CREATE COLLATION types_re_ci (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
ANALYZE types_re_none, types_re_c, types_re_posix;
SELECT explain_neutral($$SELECT sum(length(regexp_replace(u, (SELECT p FROM types_re_posix), '#'))) FROM types_re_c$$, 'COSTS OFF, VERBOSE');
\set VERBOSITY terse
SELECT regexp_replace(u, '(', 'x') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_replace(u, '(', 'x') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT regexp_replace(u COLLATE types_re_ci, 'a', 'b') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT sum(length(regexp_replace(u, (SELECT p FROM types_re_posix), '#'))) FROM types_re_c;
\echo :LAST_ERROR_SQLSTATE
SET tessera.enable = off;
SELECT regexp_replace(u, '(', 'x') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_replace(u, '(', 'x') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT regexp_replace(u COLLATE types_re_ci, 'a', 'b') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT sum(length(regexp_replace(u, (SELECT p FROM types_re_posix), '#'))) FROM types_re_c;
\echo :LAST_ERROR_SQLSTATE
RESET tessera.enable;
\set VERBOSITY default
-- spec: regexp-functions/A filter of URLs
-- spec: regexp-functions/SIMILAR TO and conditions around a filter
-- spec: regexp-functions/Filters with patterns refused or that change
-- The filters ~ and !~ of text and of char(n), and regexp_like, in
-- batches over Datum values, the setting at 1 and each condition first
-- computed over a table of two rows, so that the crate computes the rows
-- under test, which a build with assertions compares with the core's
-- function: over the same 3000 rows, patterns that match at the start,
-- inside and at the end, match empty, match no string, and match
-- multibyte UTF-8; a quantified group that captures and | over a group
-- that captures, which only a filter's way to compile takes; ~ and !~ of
-- a char(n) column, its trailing spaces read as the core reads them;
-- SIMILAR TO and NOT SIMILAR TO, which the parser makes ~ and !~ of a
-- translated pattern, with %, _, | and parentheses; ~ ANY and !~ ALL of
-- a constant array, and ~ under NOT, OR and CASE; a back reference, which
-- the crate refuses and the core's function computes inside the step;
-- and 40 patterns given by a parameter of a generic plan, in turns. The
-- crate's count of rows grows over each list of conditions.
CREATE TABLE types_re_f AS SELECT id, u, left(u, 30)::char(30) AS c FROM types_re;
-- Two rows, so that a branch of OR, ANY or CASE after one that keeps
-- the first row gets the second.
CREATE TABLE types_re_fwarm AS
SELECT u, u::char(30) AS c FROM (VALUES ('https://www.warm.ru/x'), ('')) AS v(u);
ANALYZE types_re_f, types_re_fwarm;
-- Each condition over that table, then the rows it keeps with Tessera on
-- and off: the conditions whose rows differ, or same.
CREATE FUNCTION types_filters_same(conditions text[]) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    condition text;
    failures text := '';
BEGIN
    FOREACH condition IN ARRAY conditions LOOP
        EXECUTE format('SELECT count(*) FROM types_re_fwarm WHERE %s', condition);
        IF types_same(format('SELECT id FROM types_re_f WHERE %s', condition)) <> 'same' THEN
            failures := failures || condition || ' ';
        END IF;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END $$;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_f WHERE u ~ '^https?://(www\.)?site1' AND c !~ ' $' AND regexp_like(u, '(ru|рф)/|no url') AND u SIMILAR TO 'http_://%';
CREATE FUNCTION regexp_crate_rows() RETURNS int8
AS :'kernels_module_test', 'tessera_test_kernels_module_regexp_crate_rows'
LANGUAGE C STRICT;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_filters_same(ARRAY[
    $$u ~ '^https://'$$, $$regexp_like(u, '^http://www\.')$$,
    $$u ~ 'site1[0-9]\.ru'$$, $$u !~ '/[0-9a-f]{4}'$$,
    $$u ~ '=[0-9]*7$'$$, $$u !~ '\.ru$'$$,
    $$u !~ '.'$$, $$u ~ 'x*'$$, $$u ~ 'zzz'$$, $$u !~ 'zzz'$$,
    $$u ~ 'пример[0-9]\.рф/'$$, $$regexp_like(u, 'ключ-[0-3]/путь')$$,
    $$u ~ '^https?://(www\.)?site[0-9]+\.ru/'$$, $$u !~ '^https?://(www\.)?'$$,
    $$regexp_like(u, '(ru|рф)/[0-9a-f]|no url')$$,
    $$c ~ ' +$'$$, $$c !~ ' $'$$, $$c ~ '^https?://(www\.)?site1'$$, $$c !~ '^(no|ключ)'$$]);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_filters_same(ARRAY[
    $$u SIMILAR TO 'https://(www.)?site1%'$$, $$u SIMILAR TO '%.ru/%'$$,
    $$u NOT SIMILAR TO 'http_://%'$$, $$u SIMILAR TO '%(ru|рф)/[0-9]%'$$,
    $$u SIMILAR TO 'no url _%'$$,
    $$NOT (u ~ 'site1')$$, $$u ~ '^http://' OR u ~ 'рф/'$$,
    $$CASE WHEN u ~ '^https' THEN 1 WHEN u ~ 'рф' THEN 2 ELSE 0 END = 1$$]);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- ~ ANY and !~ ALL of a constant array, whose elements the expressions
-- give the filter one at a time, each over the rows the earlier left.
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_filters_same(ARRAY[
    $$u ~ ANY (ARRAY['^https://www', 'ключ', 'zzz'])$$,
    $$u !~ ALL (ARRAY['^http://', 'рф/'])$$]);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
SELECT types_filters_same(ARRAY[$$u ~ '([a-z])\1'$$, $$u !~ '(.)\1'$$]);
-- The 40 patterns given by a parameter, twice each in turns, by a generic
-- plan made with Tessera on and one made with it off.
SET plan_cache_mode = force_generic_plan;
PREPARE types_ref_turn_on(text) AS
SELECT string_agg(id::text, ',' ORDER BY id) FROM types_re WHERE id <= 400 AND u ~ $1;
PREPARE types_ref_turn_off(text) AS
SELECT string_agg(id::text, ',' ORDER BY id) FROM types_re WHERE id <= 400 AND u ~ $1;
EXPLAIN (COSTS OFF) EXECUTE types_ref_turn_on('');
CREATE FUNCTION types_filter_turns() RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    pattern text;
    with_tessera text;
    without_tessera text;
    failures text := '';
BEGIN
    FOR turn IN 1..2 LOOP
        FOR n IN 1..40 LOOP
            pattern := '^https?://(www\.)?site' || n || '\.ru';
            PERFORM set_config('tessera.enable', 'on', true);
            EXECUTE format('EXECUTE types_ref_turn_on(%L)', pattern) INTO with_tessera;
            PERFORM set_config('tessera.enable', 'off', true);
            EXECUTE format('EXECUTE types_ref_turn_off(%L)', pattern) INTO without_tessera;
            PERFORM set_config('tessera.enable', 'on', true);
            IF with_tessera IS DISTINCT FROM without_tessera THEN
                failures := failures || pattern || ' ';
            END IF;
        END LOOP;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END $$;
SELECT types_filter_turns();
DROP FUNCTION types_filter_turns();
DEALLOCATE types_ref_turn_on;
DEALLOCATE types_ref_turn_off;
RESET plan_cache_mode;
-- spec: regexp-functions/The core's errors of a filter
-- The core's errors of a filter, with Tessera on and then off: an invalid
-- pattern a subquery gives, and one of regexp_like, raise the core's error
-- at the first row, and none over a table of no row. A constant pattern
-- of ~ the core's planner compiles for its estimate of the rows kept, so
-- it raises the error over a table of no row too, on and off alike. A
-- nondeterministic collation leaves the condition to the core; and no
-- collation, a column of collation "C" against a pattern a subquery takes
-- from a column of collation "POSIX", leaves the step's rows to the core's
-- function.
SELECT explain_neutral($$SELECT count(*) FROM types_re WHERE u ~ (SELECT '(')$$, 'COSTS OFF');
SELECT explain_neutral($$SELECT count(*) FROM types_re_c WHERE u ~ (SELECT p FROM types_re_posix)$$, 'COSTS OFF, VERBOSE');
\set VERBOSITY terse
SELECT count(*) FROM types_re WHERE u ~ (SELECT '(');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE u ~ (SELECT '(');
SELECT count(*) FROM types_re WHERE regexp_like(u, '(');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE regexp_like(u, '(');
SELECT count(*) FROM types_re_none WHERE u ~ '(';
SELECT count(*) FROM types_re WHERE u COLLATE types_re_ci ~ 'a';
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_c WHERE u ~ (SELECT p FROM types_re_posix);
\echo :LAST_ERROR_SQLSTATE
SET tessera.enable = off;
SELECT count(*) FROM types_re WHERE u ~ (SELECT '(');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE u ~ (SELECT '(');
SELECT count(*) FROM types_re WHERE regexp_like(u, '(');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE regexp_like(u, '(');
SELECT count(*) FROM types_re_none WHERE u ~ '(';
SELECT count(*) FROM types_re WHERE u COLLATE types_re_ci ~ 'a';
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_c WHERE u ~ (SELECT p FROM types_re_posix);
\echo :LAST_ERROR_SQLSTATE
RESET tessera.enable;
\set VERBOSITY default
-- spec: regexp-functions/Arrays of groups
-- spec: regexp-functions/Matches with patterns refused or that change
-- regexp_match(text, text) in batches over Datum values, the setting at 1
-- and each pattern first computed over the table of one row, so that the
-- crate computes the rows under test, which a build with assertions
-- compares with the core's function, whether each row is NULL and the
-- bytes of its array: over the same 3000 rows, patterns of one, two and
-- ten groups, without groups, of multibyte UTF-8, that match empty and
-- that match no string, in an output column, in a grouping's key and in
-- a filter by IS NULL; a pattern the crate refuses whose group may take
-- no part, (a)|b, which gives {NULL} for b; and 40 patterns given by a
-- parameter of a generic plan, in turns. The crate's count of rows grows.
CREATE FUNCTION types_match_warm(patterns text[]) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
    pattern text;
BEGIN
    FOREACH pattern IN ARRAY patterns LOOP
        PERFORM regexp_match(u, pattern), count(*) FROM types_re_warm GROUP BY 1;
    END LOOP;
END $$;
SELECT types_match_warm(ARRAY['^https?://(?:www\.)?([^/]+)/', '^(https?)://(?:www\.)?[^/]+/([0-9a-f]+)',
                              '^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)(\.?)', 'site[0-9]+\.ru',
                              '([а-я]+)([0-9])\.рф/', 'ключ-([0-6])', 'x*', 'zzz']);
EXPLAIN (COSTS OFF) SELECT regexp_match(u, '^(https?)://(?:www\.)?[^/]+/([0-9a-f]+)') AS k, count(*) FROM types_re GROUP BY 1;
EXPLAIN (COSTS OFF, VERBOSE) SELECT id, regexp_match(u, '^https?://(?:www\.)?([^/]+)/') FROM types_re OFFSET 0;
EXPLAIN (COSTS OFF) SELECT id FROM types_re WHERE regexp_match(u, 'site[0-9]+\.ru') IS NULL;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT id, regexp_match(u, '^https?://(?:www\.)?([^/]+)/'), regexp_match(u, '^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)(\.?)') FROM types_re OFFSET 0$$);
-- The crate computed rows of the output columns alone, then of the
-- other queries.
SELECT regexp_crate_rows() > :crate_before AS output_crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT regexp_match(u, '^(https?)://(?:www\.)?[^/]+/([0-9a-f]+)') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT regexp_match(u, '([а-я]+)([0-9])\.рф/'), regexp_match(u, 'ключ-([0-6])'), regexp_match(u, 'x*'), regexp_match(u, 'zzz'), count(*) FROM types_re GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT id FROM types_re WHERE regexp_match(u, 'site[0-9]+\.ru') IS NULL$$);
SELECT types_same($$SELECT id FROM types_re WHERE regexp_match(u, '^(h)(t)(t)(p)(s?)(:)(/)(/)(w*)(\.?)') IS NOT NULL AND regexp_match(u, 'zzz') IS NULL$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- (a)|b, which the crate refuses: the core's function computes it inside
-- the step, a NULL element for the group that takes no part.
CREATE TABLE types_re_ab AS SELECT s FROM (VALUES ('a'), ('b'), ('xbx'), ('c'), (''), (NULL)) AS v(s);
ANALYZE types_re_ab;
EXPLAIN (COSTS OFF, VERBOSE) SELECT s, regexp_match(s, '(a)|b') FROM types_re_ab OFFSET 0;
SELECT * FROM (SELECT s, regexp_match(s, '(a)|b') AS m FROM types_re_ab OFFSET 0) AS q ORDER BY s;
SELECT types_same($$SELECT s, regexp_match(s, '(a)|b') FROM types_re_ab OFFSET 0$$);
SELECT types_same($$SELECT regexp_match(u, '(a)|b') AS k, count(*) FROM types_re GROUP BY 1$$);
DROP TABLE types_re_ab;
-- The 40 patterns given by a parameter, twice each in turns, by a generic
-- plan made with Tessera on and one made with it off.
SET plan_cache_mode = force_generic_plan;
PREPARE types_rem_turn_on(text) AS
SELECT string_agg(coalesce(k::text, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_match(u, $1) AS k, count(*) AS c FROM types_re WHERE id <= 400 GROUP BY 1) AS q;
PREPARE types_rem_turn_off(text) AS
SELECT string_agg(coalesce(k::text, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_match(u, $1) AS k, count(*) AS c FROM types_re WHERE id <= 400 GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) EXECUTE types_rem_turn_on('');
CREATE FUNCTION types_match_turns() RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    pattern text;
    with_tessera text;
    without_tessera text;
    failures text := '';
BEGIN
    FOR turn IN 1..2 LOOP
        FOR n IN 1..40 LOOP
            pattern := '^(https?)://(?:www\.)?site' || n || '([0-9]*)\.ru/';
            PERFORM set_config('tessera.enable', 'on', true);
            EXECUTE format('EXECUTE types_rem_turn_on(%L)', pattern) INTO with_tessera;
            PERFORM set_config('tessera.enable', 'off', true);
            EXECUTE format('EXECUTE types_rem_turn_off(%L)', pattern) INTO without_tessera;
            PERFORM set_config('tessera.enable', 'on', true);
            IF with_tessera IS DISTINCT FROM without_tessera THEN
                failures := failures || pattern || ' ';
            END IF;
        END LOOP;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END $$;
SELECT types_match_turns();
DROP FUNCTION types_match_turns();
DEALLOCATE types_rem_turn_on;
DEALLOCATE types_rem_turn_off;
RESET plan_cache_mode;
-- spec: regexp-functions/The core's errors of a match
-- The core's errors of regexp_match, with Tessera on and then off: an
-- invalid pattern at the first row, and none over a table of no row; a
-- nondeterministic collation, which leaves the expression to the core;
-- and no collation, a column of collation "C" against a pattern a
-- subquery takes from a column of collation "POSIX", which the step
-- leaves to the core's function: under IS NULL, as a grouping by the
-- array would need the collation the parser cannot choose.
SELECT explain_neutral($$SELECT count(*) FROM types_re_c WHERE regexp_match(u, (SELECT p FROM types_re_posix)) IS NULL$$, 'COSTS OFF, VERBOSE');
\set VERBOSITY terse
SELECT regexp_match(u, '(') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_match(u, '(') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT regexp_match(u COLLATE types_re_ci, 'a') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_c WHERE regexp_match(u, (SELECT p FROM types_re_posix)) IS NULL;
\echo :LAST_ERROR_SQLSTATE
SET tessera.enable = off;
SELECT regexp_match(u, '(') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_match(u, '(') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT regexp_match(u COLLATE types_re_ci, 'a') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_c WHERE regexp_match(u, (SELECT p FROM types_re_posix)) IS NULL;
\echo :LAST_ERROR_SQLSTATE
RESET tessera.enable;
\set VERBOSITY default
-- spec: regexp-functions/Pieces by a subscript and by substring
-- spec: regexp-functions/Subscripts left to the core
-- substring(text FROM text) in batches over Datum values, the setting at
-- 1 and each pattern first computed over the table of one row, so that
-- the crate computes the rows under test, which a build with assertions
-- compares with the core's function, textregexsubstr, whether each row is
-- NULL and the bytes of its text: over the same 3000 rows, the group 1 of
-- patterns of one and three groups, the match of patterns without groups,
-- of multibyte UTF-8, one that matches empty and one that matches no
-- string, in an output column, in a grouping's key and in a filter by =;
-- a group 1 that matches empty, an empty string where the core gives one;
-- a pattern the crate refuses whose group 1 may take no part, (a)?b,
-- NULL for b; and the core's errors of substring, with Tessera on and
-- then off: an invalid pattern at the first row, and none over a table of
-- no row. substring shares the entry of a pattern with regexp_match, so
-- ключ-([0-6]), x* and zzz, which regexp_match computed above, are
-- compiled already. The crate's count of rows grows. The subscript of
-- regexp_match by a constant follows, after substring's cases, and the
-- subscripts left to the core.
SELECT count(*) FROM (SELECT substring(u FROM '^https?://(?:www\.)?([a-zа-я]+)[0-9]'),
                             substring(u FROM '([0-9]+)\.(ru|рф)/([0-9a-f]*)'),
                             substring(u FROM '/[0-9a-f]+/'), substring(u FROM 'ключ-[0-6]'),
                             substring(u FROM 'ключ-([0-6])'), substring(u FROM '([а-я]+)[0-9]\.рф'),
                             substring(u FROM 'x*'), substring(u FROM 'zzz'),
                             substring(u FROM '^https?://(w*)'), count(*)
                      FROM types_re_warm GROUP BY 1, 2, 3, 4, 5, 6, 7, 8, 9) AS q;
EXPLAIN (COSTS OFF) SELECT substring(u FROM '([0-9]+)\.(ru|рф)/([0-9a-f]*)') AS k, count(*) FROM types_re GROUP BY 1;
EXPLAIN (COSTS OFF, VERBOSE) SELECT id, substring(u FROM '^https?://(?:www\.)?([a-zа-я]+)[0-9]') FROM types_re OFFSET 0;
EXPLAIN (COSTS OFF) SELECT id FROM types_re WHERE substring(u FROM 'ключ-([0-6])') = '3';
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT id, substring(u FROM '^https?://(?:www\.)?([a-zа-я]+)[0-9]'), substring(u FROM '/[0-9a-f]+/') FROM types_re OFFSET 0$$);
-- The crate computed rows of the output columns alone, then of the
-- other queries.
SELECT regexp_crate_rows() > :crate_before AS output_crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT substring(u FROM '([0-9]+)\.(ru|рф)/([0-9a-f]*)') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT substring(u FROM 'ключ-[0-6]'), substring(u FROM 'x*'), substring(u FROM 'zzz'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT id FROM types_re WHERE substring(u FROM 'ключ-([0-6])') = '3'$$);
SELECT types_same($$SELECT id FROM types_re WHERE substring(u FROM '([а-я]+)[0-9]\.рф') = 'пример'$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- A group 1 that matches empty: an empty string for the URLs without
-- www., by the crate.
SELECT regexp_crate_rows() AS crate_before \gset
SELECT substring(u FROM '^https?://(w*)') AS k, count(*) FROM types_re GROUP BY 1 ORDER BY 1;
SELECT types_same($$SELECT substring(u FROM '^https?://(w*)') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT regexp_crate_rows() > :crate_before AS empty_crate_computed;
-- (a)?b, which the crate refuses: the core's function computes it inside
-- the step, NULL for b, whose group 1 takes no part; of the subscript,
-- regexp_match_no_flags and the element of its array.
CREATE TABLE types_re_ab AS SELECT s FROM (VALUES ('ab'), ('b'), ('xbx'), ('c'), (''), (NULL)) AS v(s);
ANALYZE types_re_ab;
EXPLAIN (COSTS OFF, VERBOSE) SELECT s, substring(s FROM '(a)?b') FROM types_re_ab OFFSET 0;
SELECT * FROM (SELECT s, substring(s FROM '(a)?b') AS m FROM types_re_ab OFFSET 0) AS q ORDER BY s;
SELECT types_same($$SELECT s, substring(s FROM '(a)?b') FROM types_re_ab OFFSET 0$$);
SELECT types_same($$SELECT substring(u FROM '(a)?b') AS k, count(*) FROM types_re GROUP BY 1$$);
SELECT * FROM (SELECT s, (regexp_match(s, '(a)?b'))[1] AS m FROM types_re_ab OFFSET 0) AS q ORDER BY s;
SELECT types_same($$SELECT s, (regexp_match(s, '(a)?b'))[1], (regexp_match(s, '(a)?b'))[2] FROM types_re_ab OFFSET 0$$);
DROP TABLE types_re_ab;
-- The core's errors of substring and of the subscript, with Tessera on
-- and then off.
\set VERBOSITY terse
SELECT substring(u FROM '(') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT substring(u FROM '(') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT (regexp_match(u, '('))[1] AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT (regexp_match(u, '('))[1] AS k, count(*) FROM types_re_none GROUP BY 1;
SET tessera.enable = off;
SELECT substring(u FROM '(') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT substring(u FROM '(') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT (regexp_match(u, '('))[1] AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT (regexp_match(u, '('))[1] AS k, count(*) FROM types_re_none GROUP BY 1;
RESET tessera.enable;
\set VERBOSITY default
-- The subscript of regexp_match by a constant, (regexp_match(u, p))[n],
-- in batches over Datum values as a value of text, with no array made,
-- each row against the core's element in a build with assertions: n from
-- 0 to one past the pattern's pieces and -1, of patterns of one and three
-- groups, without groups, of multibyte UTF-8, one that matches empty and
-- one that matches no string, in an output column, in a grouping's key and
-- in a filter by =. The subscript shares the entry of a pattern with
-- regexp_match and substring, which computed these patterns above. The
-- crate's count of rows grows.
EXPLAIN (COSTS OFF) SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[2] AS k, count(*) FROM types_re GROUP BY 1;
EXPLAIN (COSTS OFF, VERBOSE) SELECT id, (regexp_match(u, '^https?://(?:www\.)?([^/]+)/'))[1] FROM types_re OFFSET 0;
EXPLAIN (COSTS OFF) SELECT id FROM types_re WHERE (regexp_match(u, '([а-я]+)([0-9])\.рф/'))[1] = 'пример';
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT id, (regexp_match(u, '^https?://(?:www\.)?([^/]+)/'))[1], (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[3] FROM types_re OFFSET 0$$);
-- The crate computed rows of the output columns alone, then of the
-- other queries.
SELECT regexp_crate_rows() > :crate_before AS output_crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[2] AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[0], (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[1], (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[4], (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[-1], count(*) FROM types_re GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT (regexp_match(u, '^https?://(?:www\.)?([^/]+)/'))[0], (regexp_match(u, '^https?://(?:www\.)?([^/]+)/'))[2], (regexp_match(u, '^https?://(?:www\.)?([^/]+)/'))[-1], count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT (regexp_match(u, 'ключ-[0-6]'))[1], (regexp_match(u, 'ключ-[0-6]'))[2], (regexp_match(u, 'x*'))[1], (regexp_match(u, 'zzz'))[1], count(*) FROM types_re GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT id FROM types_re WHERE (regexp_match(u, '([а-я]+)([0-9])\.рф/'))[1] = 'пример'$$);
SELECT types_same($$SELECT id FROM types_re WHERE (regexp_match(u, '([а-я]+)([0-9])\.рф/'))[2] = '1'$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- The subscripts left to the core, whose expressions the core's
-- interpreter computes a row, the crate's count of rows staying: a slice,
-- more than one subscript, a subscript taken from a column, a NULL
-- subscript, a subscript of an array no batch function makes, that of
-- string_to_array, and one given by a parameter of a generic plan, made
-- with Tessera on and with it off.
EXPLAIN (COSTS OFF) SELECT id FROM types_re WHERE (regexp_match(u, 'ключ-([0-6])'))[1:1] = '{3}' OR (regexp_match(u, 'ключ-([0-6])'))[1][1] = '3' OR (regexp_match(u, 'ключ-([0-6])'))[id % 2] = '3' OR (regexp_match(u, 'ключ-([0-6])'))[NULL] = '3' OR (string_to_array(u, '-'))[1] = 'ключ';
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[1:2] AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[id % 4] AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT types_same($$SELECT id FROM types_re WHERE (regexp_match(u, 'ключ-([0-6])'))[NULL] IS NULL AND u LIKE 'ключ%'$$);
SELECT types_same($$SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[1][1] AS k, (string_to_array(u, '/'))[3] AS h, count(*), sum(id) FROM types_re GROUP BY 1, 2$$);
SET plan_cache_mode = force_generic_plan;
PREPARE types_rem_piece_on(int) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[$1] AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
PREPARE types_rem_piece_off(int) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT (regexp_match(u, '([0-9]+)\.(ru|рф)/([0-9a-f]*)'))[$1] AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) EXECUTE types_rem_piece_on(2);
EXECUTE types_rem_piece_on(2);
SET tessera.enable = off;
EXECUTE types_rem_piece_off(2);
RESET tessera.enable;
DEALLOCATE types_rem_piece_on;
DEALLOCATE types_rem_piece_off;
RESET plan_cache_mode;
SELECT regexp_crate_rows() = :crate_before AS core_computed;
-- spec: regexp-functions/substring by SIMILAR
-- substring(text SIMILAR text ESCAPE text), which the planner makes
-- substring(text, text) of the translated pattern: one without the
-- escape before a double quote, whose translation the crate takes, gives
-- the whole string where it matches, and the crate computes its rows; the
-- form of the standard, with two such escapes around the piece to give,
-- translated to {1,1}?, which the crate refuses, gives the piece, and the
-- core's function computes its rows inside the step: the crate's count of
-- rows stays.
SELECT count(*) FROM (SELECT substring(u SIMILAR 'http_://%(ru|рф)/%' ESCAPE '#'),
                             substring(u SIMILAR '%#"site[0-9]+#".ru%' ESCAPE '#'), count(*)
                      FROM types_re_warm GROUP BY 1, 2) AS q;
EXPLAIN (COSTS OFF, VERBOSE) SELECT id, substring(u SIMILAR 'http_://%(ru|рф)/%' ESCAPE '#'), substring(u SIMILAR '%#"site[0-9]+#".ru%' ESCAPE '#') FROM types_re OFFSET 0;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT substring(u SIMILAR 'http_://%(ru|рф)/%' ESCAPE '#') AS k, count(*) FROM types_re GROUP BY 1$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT substring(u SIMILAR '%#"site[0-9]+#".ru%' ESCAPE '#') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$);
SELECT regexp_crate_rows() = :crate_before AS core_computed;
-- spec: regexp-functions/Every match replaced
-- spec: regexp-functions/A start and the number of a match
-- spec: regexp-functions/Flags and arguments left to the core
-- spec: regexp-functions/The core's errors of the forms
-- spec: regexp-functions/Strings past the crate's budget of work
-- The forms of regexp_replace with flags, a start and a count, in batches
-- over Datum values, Tessera on against off. Each pattern is computed
-- first over the table of one row by regexp_replace(text, text, text),
-- whose entry of the cache the forms share, so that the crate computes
-- the rows under test, which a build with assertions compares with the
-- core's function of the form a row at a time. Over the same 3000 rows:
-- every match, by g and by a start of 1 and a count of 0, of patterns
-- that match many times, digits among letters among them, match empty,
-- are tied by ^ or $, or match no string, with \1, \& and no reference;
-- starts of 1, inside a string, on a character of two bytes, one past a
-- string's last character and far past it, with counts of 0, 1, 2 and
-- past a string's matches, empty flags and g, which a count overrides;
-- the flags gc and cg, and c with a start and a count, which keep case;
-- and a start and a count, then flags, given by a parameter of a generic
-- plan, NULL among them; the flags i and gi, whose case does not matter,
-- given by a parameter in an entry of their own, the case being in the
-- key. The flags x, gx and in, the flag n given by a parameter after g
-- and i, and a flag, a start and a count of a column go to the core's
-- function: the crate's count of rows stays. The core's
-- errors of a start of 0, a count of -1, the flag z and flags that begin
-- with a digit, with their hint, over rows and over a table of no row,
-- Tessera on and off. And x[^y]*z|x with g over short strings, one of 64 x
-- in place and one of 3000 x compressed: the crate gives both up to the
-- core's function and computes the rest.
CREATE FUNCTION regexp_given_up() RETURNS int8
AS :'kernels_module_test', 'tessera_test_kernels_module_regexp_given_up'
LANGUAGE C STRICT;
SELECT types_regexp_warm(ARRAY[['[a-z]+', '<\&>'], ['([0-9]+)', '[\1]'], ['x*', '-'],
                               ['^https?', 'ftp'], ['[a-z]+$', '!'], ['zzz', 'y'],
                               ['[0-9]', '#'], ['[еуюи]', '_']]);
EXPLAIN (COSTS OFF) SELECT regexp_replace(u, '[a-z]+', '<\&>', 'g') AS k, regexp_replace(u, '[0-9]', '#', 3, 2, 'g') AS l, count(*) FROM types_re GROUP BY 1, 2;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT regexp_replace(u, '[a-z]+', '<\&>', 'g'), regexp_replace(u, '([0-9]+)', '[\1]', 1, 0), count(*) FROM types_re GROUP BY 1, 2$$);
SELECT types_same($$SELECT regexp_replace(u, 'x*', '-', 'g'), regexp_replace(u, '^https?', 'ftp', 'g'), regexp_replace(u, '[a-z]+$', '!', 1, 0, 'g'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, 'zzz', 'y', 'g'), regexp_replace(u, '[еуюи]', '_', 1, 0), regexp_replace(u, '[0-9]', '#', 'g'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- The flags gc, cg and c with a start and a count, each in a window of
-- its own, over the same rows in capitals, with an initial capital and
-- as they are, in turns, by patterns of capitals, which case matters to:
-- the crate's count of rows grows over each.
CREATE TABLE types_re_mixed AS
SELECT id, CASE id % 3 WHEN 0 THEN upper(u) WHEN 1 THEN initcap(u) ELSE u END AS u FROM types_re;
ANALYZE types_re_mixed;
-- Each query with Tessera on and off, and whether the crate computed rows.
CREATE FUNCTION types_crate_windows(queries text[]) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    query text;
    before int8;
    outcome text;
BEGIN
    FOREACH query IN ARRAY queries LOOP
        before := regexp_crate_rows();
        outcome := types_same(query);
        RETURN NEXT format('%s: %s, %s', query, outcome,
                           CASE WHEN regexp_crate_rows() > before THEN 'by the crate'
                                ELSE 'not by the crate' END);
    END LOOP;
END $$;
SELECT types_regexp_warm(ARRAY[['[A-Z]+', '<\&>'], ['([A-Z]+)([0-9]+)', '\2\1'], ['[A-Z]', '#']]);
SELECT types_crate_windows(ARRAY[
    $$SELECT regexp_replace(u, '[A-Z]+', '<\&>', 'gc') AS k, count(*) FROM types_re_mixed GROUP BY 1$$,
    $$SELECT regexp_replace(u, '([A-Z]+)([0-9]+)', '\2\1', 'cg') AS k, count(*) FROM types_re_mixed GROUP BY 1$$,
    $$SELECT regexp_replace(u, '[A-Z]', '#', 3, 2, 'c') AS k, count(*) FROM types_re_mixed GROUP BY 1$$]);
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT regexp_replace(u, '[a-z]+', '<\&>', 1), regexp_replace(u, '[a-z]+', '<\&>', 13), regexp_replace(u, '[еуюи]', '_', 2), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, '[0-9]', '#', 9, 0), regexp_replace(u, '[0-9]', '#', 2147483647, 0), regexp_replace(u, '[0-9]', '#', 3, 2), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, '[0-9]', '#', 1, 100), regexp_replace(u, '[0-9]', '#', 2, 1, 'g'), regexp_replace(u, '[a-z]+', '<\&>', 2, 2, ''), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
-- A start and a count, and flags, by a parameter of a generic plan made
-- with Tessera on and one made with it off, in turns.
SET plan_cache_mode = force_generic_plan;
PREPARE types_rf_on(int, int) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, '[0-9]', '#', $1, $2) AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
PREPARE types_rf_off(int, int) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, '[0-9]', '#', $1, $2) AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
PREPARE types_rflags_on(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, '[a-z]+', '<\&>', $1) AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
PREPARE types_rflags_off(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT regexp_replace(u, '[a-z]+', '<\&>', $1) AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) EXECUTE types_rf_on(1, 0);
CREATE FUNCTION types_forms_turns(statement text, arguments text[]) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    argument text;
    with_tessera text;
    without_tessera text;
    failures text := '';
BEGIN
    FOREACH argument IN ARRAY arguments LOOP
        PERFORM set_config('tessera.enable', 'on', true);
        EXECUTE format('EXECUTE %s_on(%s)', statement, argument) INTO with_tessera;
        PERFORM set_config('tessera.enable', 'off', true);
        EXECUTE format('EXECUTE %s_off(%s)', statement, argument) INTO without_tessera;
        PERFORM set_config('tessera.enable', 'on', true);
        IF with_tessera IS DISTINCT FROM without_tessera THEN
            failures := failures || argument || ' ';
        END IF;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END $$;
SELECT types_forms_turns('types_rf', ARRAY['1, 0', '3, 2', 'NULL, 1', '2, NULL', '2147483647, 1', '1, 0']);
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_forms_turns('types_rflags', ARRAY['''g''', '''''']);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_forms_turns('types_rflags', ARRAY['''i''', '''gi''']);
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
SELECT types_forms_turns('types_rflags', ARRAY['''g''', '''i''', '''n''', '''g''']);
DEALLOCATE types_rf_on;
DEALLOCATE types_rf_off;
DEALLOCATE types_rflags_on;
DEALLOCATE types_rflags_off;
RESET plan_cache_mode;
-- Flags the core's function computes, and arguments of a column, which
-- leave the expression to the core.
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_same($$SELECT regexp_replace(u, '[a-z] + # letters', '<\&>', 'x'), regexp_replace(u, '[a-z] + # letters', '<\&>', 'gx'), regexp_replace(u, '^[A-Z]+$', '<\&>', 2, 0, 'in'), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT regexp_replace(u, '[a-z]+', '<\&>', CASE WHEN id % 2 = 0 THEN 'g' ELSE '' END), regexp_replace(u, '[a-z]+', '<\&>', id % 5 + 1), regexp_replace(u, '[a-z]+', '<\&>', 1, id % 3), count(*) FROM types_re GROUP BY 1, 2, 3$$);
SELECT regexp_crate_rows() = :crate_before AS core_computed;
-- The core's errors, each with Tessera on and off, over rows and over a
-- table of no row.
CREATE FUNCTION types_form_errors(arguments text[]) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    argument text;
    setting text;
    tbl text;
    groups int8;
    hint text;
    outcome text;
BEGIN
    FOREACH argument IN ARRAY arguments LOOP
        FOREACH setting IN ARRAY ARRAY['on', 'off'] LOOP
            FOREACH tbl IN ARRAY ARRAY['types_re', 'types_re_none'] LOOP
                PERFORM set_config('tessera.enable', setting, true);
                BEGIN
                    EXECUTE format('SELECT count(*) FROM (SELECT regexp_replace(u, ''[a-z]+'', ''#'', %s) AS k, count(*) FROM %s GROUP BY 1) AS q',
                                   argument, tbl) INTO groups;
                    outcome := format('no error, %s groups', groups);
                EXCEPTION WHEN others THEN
                    GET STACKED DIAGNOSTICS hint = PG_EXCEPTION_HINT;
                    outcome := SQLSTATE || ' ' || SQLERRM || coalesce(nullif(' (' || hint || ')', ' ()'), '');
                END;
                RETURN NEXT format('%s, Tessera %s, %s: %s', argument, setting, tbl, outcome);
            END LOOP;
        END LOOP;
    END LOOP;
    PERFORM set_config('tessera.enable', 'on', true);
END $$;
SELECT types_form_errors(ARRAY['0', '1, -1', '''z''', '''1''', '2, 0, ''gz''']);
DROP FUNCTION types_form_errors(text[]);
-- Strings past their own budget of work.
CREATE TABLE types_re_given AS
SELECT i AS id, CASE i % 5 WHEN 0 THEN NULL WHEN 1 THEN '' WHEN 2 THEN 'axbz' || i
                           WHEN 3 THEN 'xyx' || i ELSE 'x' || i || 'z' END AS u
FROM generate_series(1, 300) AS i;
INSERT INTO types_re_given VALUES (1001, repeat('x', 64)), (1002, repeat('x', 3000));
ANALYZE types_re_given;
SELECT id, pg_column_compression(u) IS NOT NULL AS compressed, octet_length(u) FROM types_re_given WHERE id > 1000 ORDER BY id;
SELECT types_regexp_warm(ARRAY[['x[^y]*z|x', '-']]);
SELECT regexp_crate_rows() AS crate_before \gset
SELECT regexp_given_up() AS given_before \gset
SELECT types_same($$SELECT regexp_replace(u, 'x[^y]*z|x', '-', 'g') AS k, count(*), sum(id) FROM types_re_given GROUP BY 1$$);
SELECT regexp_crate_rows() - :crate_before AS crate_rows, regexp_given_up() - :given_before AS given_up;
DROP TABLE types_re_given;
-- spec: regexp-functions/Flags that keep case
-- spec: regexp-functions/The core's errors of flags
-- spec: regexp-functions/Flags left to the core
-- regexp_like and regexp_match with flags, in batches over Datum values,
-- Tessera on against off. Flags that keep case, empty, c, ic and cc of
-- regexp_like, and empty and c of regexp_match and of its subscript,
-- share the entry of the call without flags, each form in a window of its
-- own over the rows in capitals, with an initial capital and as they are,
-- by patterns of capitals, which case matters to, so that ic and i give
-- other rows: the crate's count of rows grows over each. Each pattern is
-- computed first over the table of one or two rows, so that the crate
-- computes the rows under test, which a build with assertions compares
-- with the core's function of three arguments a row at a time: over the
-- 3000 rows of URLs, multibyte UTF-8, NULL rows and empty strings. Then
-- the core's errors of g of both and of z of regexp_match, over rows and
-- over a table of no row, Tessera on and off. The flags x, n and in, and
-- flags of a column go to the core's function, x also over compressed
-- strings of more than 1 MiB, whose copies the core leaves in the
-- step's scratch context past its bound: the crate's count of rows
-- stays. Last, flags given by a parameter of a generic plan, c, i and n
-- in turns.
EXPLAIN (COSTS OFF) SELECT id FROM types_re_mixed WHERE regexp_like(u, '^HTTPS?://(WWW\.)?SITE2', 'c');
SELECT count(*) FROM types_re_fwarm WHERE regexp_like(u, '^HTTPS?://(WWW\.)?SITE2');
SELECT count(*) FROM types_re_fwarm WHERE regexp_like(u, 'КЛЮЧ-[0-6]|РФ/');
SELECT count(*) FROM types_re_fwarm WHERE regexp_like(u, '[0-9]\.RU/[0-9A-F]');
SELECT count(*) FROM types_re_fwarm WHERE regexp_like(u, '^NO URL');
SELECT types_crate_windows(ARRAY[
    $$SELECT id FROM types_re_mixed WHERE regexp_like(u, '^HTTPS?://(WWW\.)?SITE2', '')$$,
    $$SELECT id FROM types_re_mixed WHERE regexp_like(u, 'КЛЮЧ-[0-6]|РФ/', 'c')$$,
    $$SELECT id FROM types_re_mixed WHERE regexp_like(u, '[0-9]\.RU/[0-9A-F]', 'ic')$$,
    $$SELECT id FROM types_re_mixed WHERE NOT regexp_like(u, '^NO URL', 'cc')$$]);
SELECT count(*) FILTER (WHERE regexp_like(u, '[0-9]\.RU/[0-9A-F]', 'ic')) AS ic,
       count(*) FILTER (WHERE regexp_like(u, '[0-9]\.RU/[0-9A-F]', 'i')) AS i
FROM types_re_mixed;
SELECT types_match_warm(ARRAY['^(HTTPS?)://(?:WWW\.)?([A-Z]+)([0-9]+)', 'ПРИМЕР([0-9])\.РФ/([0-9]+)']);
EXPLAIN (COSTS OFF) SELECT (regexp_match(u, '^(HTTPS?)://(?:WWW\.)?([A-Z]+)([0-9]+)', 'c'))[2] AS k, count(*) FROM types_re_mixed GROUP BY 1;
EXPLAIN (COSTS OFF, VERBOSE) SELECT id, regexp_match(u, 'ПРИМЕР([0-9])\.РФ/([0-9]+)', '') FROM types_re_mixed OFFSET 0;
SELECT types_crate_windows(ARRAY[
    $$SELECT regexp_match(u, '^(HTTPS?)://(?:WWW\.)?([A-Z]+)([0-9]+)', '') AS k, count(*), sum(id) FROM types_re_mixed GROUP BY 1$$,
    $$SELECT id, regexp_match(u, 'ПРИМЕР([0-9])\.РФ/([0-9]+)', 'c') FROM types_re_mixed OFFSET 0$$,
    $$SELECT (regexp_match(u, '^(HTTPS?)://(?:WWW\.)?([A-Z]+)([0-9]+)', 'c'))[3] AS k, count(*) FROM types_re_mixed GROUP BY 1$$,
    $$SELECT id FROM types_re_mixed WHERE (regexp_match(u, 'ПРИМЕР([0-9])\.РФ/([0-9]+)', ''))[1] = '1'$$]);
\set VERBOSITY terse
SELECT count(*) FROM types_re WHERE regexp_like(u, 'site', 'g');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE regexp_like(u, 'site', 'g');
SELECT regexp_match(u, 'site', 'g') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_match(u, 'site', 'g') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT (regexp_match(u, 's(i)te', 'z'))[1] AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT (regexp_match(u, 's(i)te', 'z'))[1] AS k, count(*) FROM types_re_none GROUP BY 1;
SET tessera.enable = off;
SELECT count(*) FROM types_re WHERE regexp_like(u, 'site', 'g');
\echo :LAST_ERROR_SQLSTATE
SELECT count(*) FROM types_re_none WHERE regexp_like(u, 'site', 'g');
SELECT regexp_match(u, 'site', 'g') AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT regexp_match(u, 'site', 'g') AS k, count(*) FROM types_re_none GROUP BY 1;
SELECT (regexp_match(u, 's(i)te', 'z'))[1] AS k, count(*) FROM types_re GROUP BY 1;
\echo :LAST_ERROR_SQLSTATE
SELECT (regexp_match(u, 's(i)te', 'z'))[1] AS k, count(*) FROM types_re_none GROUP BY 1;
RESET tessera.enable;
\set VERBOSITY default
SELECT regexp_crate_rows() AS crate_before \gset
SELECT types_filters_same(ARRAY[
    $$regexp_like(u, 'site 1 [0-9] # a host', 'x')$$, $$regexp_like(u, '^no url', 'n')$$,
    $$regexp_like(u, '^NO URL', 'in')$$]);
SELECT types_same($$SELECT regexp_match(u, 'site ([0-9]+) # a host', 'x'), (regexp_match(u, '^no (url)', 'n'))[1], (regexp_match(u, 'SITE([0-9]+)', 'in'))[1], count(*) FROM types_re GROUP BY 1, 2, 3$$);
CREATE TABLE types_re_big AS SELECT i AS id, repeat('ab', 600000) || i AS u FROM generate_series(1, 3) AS i;
SELECT id, pg_column_compression(u) IS NOT NULL AS compressed, octet_length(u) FROM types_re_big ORDER BY id;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_big WHERE regexp_like(u, 'B[23]$', 'ix');
SELECT types_same($$SELECT id FROM types_re_big WHERE regexp_like(u, 'B[23]$', 'ix') ORDER BY id$$);
SELECT types_same($$SELECT id FROM types_re WHERE regexp_like(u, 'SITE1', CASE WHEN id % 2 = 0 THEN 'c' ELSE 'i' END) OR (regexp_match(u, 'site([0-9])', CASE WHEN id % 3 = 0 THEN '' ELSE 'c' END))[1] = '7'$$);
SELECT regexp_crate_rows() = :crate_before AS core_computed;
SET plan_cache_mode = force_generic_plan;
PREPARE types_rlike_on(text) AS
SELECT string_agg(id::text, ',' ORDER BY id) FROM types_re WHERE id <= 400 AND regexp_like(u, 'SITE1', $1);
PREPARE types_rlike_off(text) AS
SELECT string_agg(id::text, ',' ORDER BY id) FROM types_re WHERE id <= 400 AND regexp_like(u, 'SITE1', $1);
PREPARE types_rmatch_on(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT (regexp_match(u, 'SITE([0-9]+)', $1))[1] AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
PREPARE types_rmatch_off(text) AS
SELECT string_agg(coalesce(k, '(null)') || ':' || c, ',' ORDER BY k)
FROM (SELECT (regexp_match(u, 'SITE([0-9]+)', $1))[1] AS k, count(*) AS c FROM types_re GROUP BY 1) AS q;
EXPLAIN (COSTS OFF) EXECUTE types_rlike_on('c');
EXPLAIN (COSTS OFF) EXECUTE types_rmatch_on('c');
SELECT types_forms_turns('types_rlike', ARRAY['''c''', '''i''', '''n''', '''c''']);
SELECT types_forms_turns('types_rmatch', ARRAY['''c''', '''i''', '''n''', '''c''']);
DROP FUNCTION types_forms_turns(text, text[]);
DEALLOCATE types_rlike_on;
DEALLOCATE types_rlike_off;
DEALLOCATE types_rmatch_on;
DEALLOCATE types_rmatch_off;
RESET plan_cache_mode;
-- spec: regexp-functions/Filters without regard to case
-- spec: regexp-functions/Matches and replacements without regard to case
-- spec: regexp-functions/Collations of libc and the default
-- Matching without regard to case in batches over Datum values, Tessera
-- on against off, over the 3000 rows with URLs in capitals, with an
-- initial capital and as they are, whose rows of no URL hold instead
-- words of é, É, ı, İ, ſ, the Kelvin sign, ǅ, σ, ς, Σ and of i, I, s, S
-- and k, NULL rows, empty strings and the long compressed value. Each
-- query is computed first over a table of two rows, so that the crate
-- computes the rows under test, which a build with assertions compares
-- with the core's function under the call's collation a row at a time.
-- The filters ~*, !~* and regexp_like with i and ci, of patterns of
-- letters of both cases and of those letters, of ranges, single members
-- and bracket expressions with ^, and of a quantified group that
-- captures, and ~* and !~* of a char(n) column, under "C", "POSIX",
-- ucs_basic, pg_c_utf8 and "und-x-icu"; regexp_match and its subscript
-- with i, and regexp_replace with i, gi, ig and ic and with a start, a
-- count and i, of patterns of both cases and beyond ASCII with groups
-- and references to them, under "C" and pg_c_utf8; and ~*, regexp_match
-- and regexp_replace with i, of patterns of i, I, é and ǅ, under the
-- database's default collation and the collations of libc for a
-- language and Turkish, en_US.UTF-8 and tr_TR.UTF-8, or C.UTF-8 where the
-- machine lacks one, as tessera-crosscheck makes its lc. The crate's
-- count of rows grows over each query under "C" and pg_c_utf8, the same
-- on every machine and release.
CREATE TABLE types_re_cases AS
SELECT id, u, left(u, 30)::char(30) AS c
FROM (SELECT id, CASE WHEN id % 11 = 3
                      THEN (ARRAY['é', 'É', 'ı', 'İ', 'ſ', 'K', 'ǅ', 'σ', 'ς', 'Σ', 'i', 'I', 's', 'S',
                                  'k', 'ǆ', 'Ǆ'])[id % 17 + 1] || 'ite' || id % 37 || ' Word ' || id
                      ELSE u END AS u
      FROM types_re_mixed) AS q;
CREATE TABLE types_re_cwarm AS
SELECT 0 AS id, u, u::char(30) AS c FROM (VALUES ('https://www.warm.ru/x'), ('')) AS v(u);
ANALYZE types_re_cases, types_re_cwarm;
DO $$ BEGIN CREATE COLLATION types_lc (provider = libc, locale = 'en_US.UTF-8');
EXCEPTION WHEN OTHERS THEN CREATE COLLATION types_lc (provider = libc, locale = 'C.UTF-8');
END $$;
DO $$ BEGIN CREATE COLLATION types_tr (provider = libc, locale = 'tr_TR.UTF-8');
EXCEPTION WHEN OTHERS THEN CREATE COLLATION types_tr (provider = libc, locale = 'C.UTF-8');
END $$;
-- Each query, its collation put for %1$s, over the table of two rows,
-- then over the rows under test with Tessera on and off: for each
-- collation, the queries whose results differ, or same, and, where
-- counted, the queries whose rows the crate did not compute.
CREATE FUNCTION types_ci_same(collations text[], queries text[], counted bool) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    coll text;
    query text;
    before int8;
    differ text;
    core text;
BEGIN
    FOREACH coll IN ARRAY collations LOOP
        differ := '';
        core := '';
        FOREACH query IN ARRAY queries LOOP
            query := format(query, coll);
            EXECUTE replace(query, 'types_re_cases', 'types_re_cwarm');
            before := regexp_crate_rows();
            IF types_same(query) <> 'same' THEN
                differ := differ || query || ' ';
            END IF;
            IF counted AND regexp_crate_rows() = before THEN
                core := core || query || ' ';
            END IF;
        END LOOP;
        RETURN NEXT coll || ': ' || CASE WHEN differ = '' THEN 'same' ELSE 'differ: ' || differ END ||
            CASE WHEN NOT counted THEN '' WHEN core = '' THEN ', by the crate'
                 ELSE ', not by the crate: ' || core END;
    END LOOP;
END $$;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_cases WHERE u COLLATE "C" ~* '^HTTPS?://(WWW\.)?SITE1' AND c COLLATE "C" !~* '^NO' AND regexp_like(u COLLATE "C", 'SITE', 'i');
EXPLAIN (COSTS OFF) SELECT (regexp_match(u COLLATE "C", '^(HTTPS?)://', 'i'))[1] AS k, regexp_replace(u COLLATE "C", 'SITE', '#', 'gi') AS r, count(*) FROM types_re_cases GROUP BY 1, 2;
-- The filters, for each collation.
CREATE FUNCTION types_ci_filters() RETURNS text[]
LANGUAGE sql AS $f$ SELECT ARRAY[
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* '^HTTPS?://(WWW\.)?SITE1'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s !~* 'Site[0-9]+\.Ru/'$q$,
    $q$SELECT id FROM types_re_cases WHERE regexp_like(u COLLATE %1$s, 'ПРИМЕР[0-9]\.РФ/|КЛЮЧ-[0-3]', 'i')$q$,
    $q$SELECT id FROM types_re_cases WHERE regexp_like(u COLLATE %1$s, '/[A-F][0-9]', 'ci')$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* '^[^A-Z]ITE[0-9]'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* '[ſé]ITE|[İ]'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* 'É|ı|K'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s !~* 'ǅ|[ǅ]|Σ'$q$,
    $q$SELECT id FROM types_re_cases WHERE regexp_like(u COLLATE %1$s, 'ς|ſ', 'i')$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* '(WWW\.)+SITE([0-9])*\.'$q$,
    $q$SELECT id FROM types_re_cases WHERE c COLLATE %1$s ~* 'SITE1[0-9]* *$'$q$,
    $q$SELECT id FROM types_re_cases WHERE c COLLATE %1$s !~* '^HTTPS?://'$q$] $f$;
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], types_ci_filters(), true);
SELECT types_ci_same(ARRAY['"POSIX"', 'ucs_basic', '"und-x-icu"'], types_ci_filters(), false);
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], ARRAY[
    $q$SELECT regexp_match(u COLLATE %1$s, '^(HTTPS?)://(?:WWW\.)?([A-Z]+)([0-9]+)', 'i') AS k, count(*), sum(id) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT (regexp_match(u COLLATE %1$s, 'ПРИМЕР([0-9])\.РФ/([0-9]+)', 'i'))[2] AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT id, regexp_match(u COLLATE %1$s, '([ſéK])ITE([0-9]+)', 'i') FROM types_re_cases OFFSET 0$q$,
    $q$SELECT id FROM types_re_cases WHERE (regexp_match(u COLLATE %1$s, '([ſé])ITE([0-9]+)', 'i'))[2] = '1'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, 'SITE([0-9]+)', '<\1>', 'i') AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[A-Zé]+', '#', 'gi') AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '([ſÉK])(ITE)', '\2\1', 'ig') AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, 'SITE', '\&!', 'ic') AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '([A-Z])([0-9])', '\2\1', 3, 2, 'i') AS k, count(*) FROM types_re_cases GROUP BY 1$q$], true);
SELECT types_ci_same(ARRAY['"default"', 'types_lc', 'types_tr'], ARRAY[
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* 'I'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s ~* 'iTE|é'$q$,
    $q$SELECT id FROM types_re_cases WHERE u COLLATE %1$s !~* 'ǅ'$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '([iéǅ])TE([0-9]+)', 'i') AS k, count(*) FROM types_re_cases GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[IÉǅ]', '_', 'gi') AS k, count(*) FROM types_re_cases GROUP BY 1$q$], false);
-- spec: regexp-functions/Filters, matches and replacements with classes
-- spec: regexp-functions/Classes without regard to case
-- spec: regexp-functions/Classes under the default and libc
-- Classes of characters in batches over Datum values, Tessera on against
-- off, over the 3000 rows with URLs, whose rows of no URL hold instead
-- words between runs of white space, digits, signs and the characters
-- that the classes and the providers tell apart: Ǆ, ǅ, ǆ, ª, º, ², Ⅷ, ٣,
-- 𝟘, é, É, U+00A0, U+0085, U+3000, €, — and 中, past U+07FF and of four
-- bytes among them; NULL rows, empty strings and the long compressed
-- value. Each query is computed first over the same rows, so that the
-- crate computes the rows of its second run, which a build with
-- assertions compares with the core's function under the call's
-- collation a row at a time. The filters ~, !~ and regexp_like,
-- regexp_match and its subscript, substring, and regexp_replace without
-- flags and with g, a start and a count, of each class escape and its
-- complement, named classes, bracket expressions of classes and
-- characters, with ^ too, and groups, under "C", "POSIX", ucs_basic,
-- pg_c_utf8, pg_unicode_fast and "und-x-icu"; ~*, !~*, regexp_like with
-- i, regexp_match with i and regexp_replace with i and gi, of
-- [[:upper:]], [[:lower:]], [^[:upper:]], [[:upper:]x] and \w beside
-- letters, over letters of both cases and ǅ, of title case, under "C",
-- pg_c_utf8 and "und-x-icu"; and ~ and regexp_replace with g of \s+, \w+
-- and [[:punct:]] under the database's default collation and types_lc,
-- the collation of libc for a language. The crate's count of rows grows
-- over each query under "C" and pg_c_utf8, the same on every machine
-- and release.
CREATE TABLE types_re_classes AS
SELECT id, CASE WHEN id % 11 = 3
                THEN (ARRAY[' Ǆa  ǅb ǆc ', 'ª Ⅷ º²', '٣ 𝟘 12_ab', E'a\u00A0b\u3000c\u0085d\te',
                            'Привет,  Мир! 中文', '€5,00 — x.y-z_w', '  Été  ÉTÉ'])[id % 7 + 1] || ' ' || id
                ELSE u END AS u
FROM types_re;
ANALYZE types_re_classes;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_classes WHERE u COLLATE pg_c_utf8 ~ '^\w+://' AND regexp_like(u COLLATE pg_c_utf8, '\s\S+\s');
EXPLAIN (COSTS OFF) SELECT regexp_match(u COLLATE pg_c_utf8, '(\d+)\D*$') AS k, regexp_replace(u COLLATE pg_c_utf8, '\s+', ' ') AS r, count(*) FROM types_re_classes GROUP BY 1, 2;
CREATE FUNCTION types_class_queries() RETURNS text[]
LANGUAGE sql AS $f$ SELECT ARRAY[
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '^\w+://'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s !~ '\d'$q$,
    $q$SELECT id FROM types_re_classes WHERE regexp_like(u COLLATE %1$s, '\s\S+\s')$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '^\D+$'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '[[:upper:]][[:lower:]]+'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s !~ '[^[:alnum:]][[:digit:]]+$'$q$,
    $q$SELECT id FROM types_re_classes WHERE regexp_like(u COLLATE %1$s, '[[:space:][:punct:]]\W')$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '^[^\s]+$'$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '^(\w+)://(?:www\.)?[^/]+/(\w+)') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT (regexp_match(u COLLATE %1$s, '(\d+)\D*$'))[1] AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT substring(u COLLATE %1$s FROM '[[:alpha:]]+') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '^[^[:alpha:]]*([[:upper:]][[:lower:]]+)') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\s+', ' ') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\d+', '#', 'g') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[^\w]', '_', 'g') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\W+', '-', 3, 2) AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[\w.-]+', '<\&>', 'g') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[[:punct:][:space:]]+', '', 1, 0) AS k, count(*) FROM types_re_classes GROUP BY 1$q$] $f$;
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], types_class_queries(), true);
SELECT types_ci_same(ARRAY['"POSIX"', 'ucs_basic', 'pg_unicode_fast', '"und-x-icu"'], types_class_queries(), false);
-- \S, [[:graph:]], [[:print:]] and [[:word:]] each alone in a query, so
-- that the crate's count of rows shows the step finds each in the pattern.
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], ARRAY[
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '^\S+$'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '^[[:graph:]]+$'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s !~ '^[[:print:]]+$'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '[[:word:]]+://'$q$], true);
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], ARRAY[
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~* '[[:upper:]] [[:upper:]]'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s !~* '[[:lower:]]'$q$,
    $q$SELECT id FROM types_re_classes WHERE regexp_like(u COLLATE %1$s, '^[^[:upper:]]+$', 'i')$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~* '[[:upper:]x]B'$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '^(\w+)://WWW\.(\w+)', 'i') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[[:upper:]]+', '#', 'gi') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, 'ǅ\w|[[:lower:]]É', '<\&>', 'i') AS k, count(*) FROM types_re_classes GROUP BY 1$q$], true);
SELECT types_ci_same(ARRAY['"und-x-icu"'], ARRAY[
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~* '[[:upper:]] [[:upper:]]'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s !~* '[[:lower:]]'$q$,
    $q$SELECT id FROM types_re_classes WHERE regexp_like(u COLLATE %1$s, '^[^[:upper:]]+$', 'i')$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '[[:upper:]]+', '#', 'gi') AS k, count(*) FROM types_re_classes GROUP BY 1$q$], false);
SELECT types_ci_same(ARRAY['"default"', 'types_lc'], ARRAY[
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '\s+'$q$,
    $q$SELECT id FROM types_re_classes WHERE u COLLATE %1$s ~ '[[:punct:]]'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\w+', '<\&>', 'g') AS k, count(*) FROM types_re_classes GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\s+|[[:punct:]]', '', 'g') AS k, count(*) FROM types_re_classes GROUP BY 1$q$], false);
DROP FUNCTION types_class_queries();
DROP TABLE types_re_classes;
-- spec: regexp-functions/Filters, matches and replacements with anchors
-- spec: regexp-functions/Constraints under the default and libc
-- Anchors anywhere in batches over Datum values, Tessera on against off,
-- over the 3000 rows with URLs, whose rows of no URL hold instead words
-- between spaces, strings with spaces and tabs at both ends, at one and
-- inside alone, numbers apart by commas, and characters past ASCII,
-- U+00A0 at both ends among them, which \s holds under pg_c_utf8; NULL
-- rows, empty strings and the long compressed value. Each query is
-- computed first over the same rows, so that the crate computes the rows
-- of its second run, which a build with assertions compares with the
-- core's function under the call's collation a row at a time. The
-- filters ~, !~ and regexp_like, regexp_match and its subscript,
-- substring, and regexp_replace without flags and with g, i, a start and
-- a count, by ^\s+|\s+$, (^|/)[a-z]+, ([0-9]+)(,|$), ^a|b, ^$ and
-- \Ahttps?://([^/]+)\Z, under "C", "POSIX", ucs_basic, pg_c_utf8 and
-- "und-x-icu"; the crate's count of rows grows over each query under "C"
-- and pg_c_utf8, the same on every machine and release. Then ~ and
-- regexp_replace with g of ^\s+|\s+$ under types_lc, the collation of
-- libc for a language, its count of rows growing over each, and under the
-- database's default collation. Then the trim of '  a  ' under "C" by the
-- crate, a.
CREATE TABLE types_re_anchors AS
SELECT id, CASE WHEN id % 11 = 3
                THEN (ARRAY['  a  ', '  a b  ', E'\tx/y \t', '  lead', 'trail  ', 'in side',
                            '12,34,', 'b,a', '  Été  ', E'\u00A0nbsp\u00A0'])[id % 10 + 1]
                ELSE u END AS u
FROM types_re;
ANALYZE types_re_anchors;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_anchors WHERE u COLLATE pg_c_utf8 ~ '^\s+|\s+$' AND regexp_like(u COLLATE pg_c_utf8, '(^|/)[a-z]+');
EXPLAIN (COSTS OFF) SELECT regexp_match(u COLLATE "C", '([0-9]+)(,|$)') AS k, regexp_replace(u COLLATE "C", '^\s+|\s+$', '', 'g') AS r, count(*) FROM types_re_anchors GROUP BY 1, 2;
CREATE FUNCTION types_anchor_queries() RETURNS text[]
LANGUAGE sql AS $f$ SELECT ARRAY[
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s ~ '^\s+|\s+$'$q$,
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s !~ '(^|/)[a-z]+'$q$,
    $q$SELECT id FROM types_re_anchors WHERE regexp_like(u COLLATE %1$s, '([0-9]+)(,|$)')$q$,
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s ~ '^a|b'$q$,
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s ~ '^$'$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '(^|/)([a-z]+)') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT (regexp_match(u COLLATE %1$s, '([0-9]+)(,|$)'))[1] AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT substring(u COLLATE %1$s FROM '\Ahttps?://([^/]+)\Z') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^\s+|\s+$', '') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^\s+|\s+$', '', 'g') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '(^|/)[a-z]+', '#', 'gi') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '([0-9]+)(,|$)', '<\1>', 2, 0) AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^a|b', '_', 1, 2) AS k, count(*) FROM types_re_anchors GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^$', 'empty') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$] $f$;
SELECT types_ci_same(ARRAY['"C"', 'pg_c_utf8'], types_anchor_queries(), true);
SELECT types_ci_same(ARRAY['"POSIX"', 'ucs_basic', '"und-x-icu"'], types_anchor_queries(), false);
SELECT types_ci_same(ARRAY['types_lc'], ARRAY[
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s ~ '^\s+|\s+$'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^\s+|\s+$', '', 'g') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$], true);
SELECT types_ci_same(ARRAY['"default"'], ARRAY[
    $q$SELECT id FROM types_re_anchors WHERE u COLLATE %1$s ~ '^\s+|\s+$'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '^\s+|\s+$', '', 'g') AS k, count(*) FROM types_re_anchors GROUP BY 1$q$], false);
SELECT regexp_crate_rows() AS crate_before \gset
SELECT DISTINCT regexp_replace(u COLLATE "C", '^\s+|\s+$', '', 'g') AS trimmed FROM types_re_anchors WHERE u = '  a  ';
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
DROP FUNCTION types_anchor_queries();
DROP TABLE types_re_anchors;
-- spec: regexp-functions/Filters, matches and replacements with bounds of a word
-- spec: regexp-functions/Constraints under the default and libc
-- Bounds of a word in batches over Datum values, Tessera on against off,
-- over the 3000 rows with URLs, whose rows of no URL hold instead words
-- beside spaces, punctuation, _, digits and characters past ASCII, as
-- photo alone and inside photos, photo_1 and éphotoé, ab ab and abab;
-- NULL rows, empty strings and the long compressed value. Each query is
-- computed first over the same rows, so that the crate computes the rows
-- of its second run, which a build with assertions compares with the
-- core's function under the call's collation a row at a time. The filters
-- ~, !~ and regexp_like, regexp_match and its subscript, substring, and
-- regexp_replace without flags and with g, gi and a start of 2, by
-- \yphoto\y, \m[a-z]+\M, [[:<:]]w, \Y, \y\w+\y and \yab, under "C", "POSIX",
-- ucs_basic, pg_c_utf8 and "und-x-icu". Under the last two, not of the C
-- character type, alnum is given whole for \w beside a bound, and over
-- ASCII alone for a bound alone: the crate computes the rows of ASCII
-- alone and gives up those with a character past ASCII that its search
-- would walk, as éphotoé and Été photo, to the core's function. The
-- crate's count of rows grows over each query but under "und-x-icu",
-- which PostgreSQL 18 leaves to the core, the same on every machine and
-- release. Then \y\w+\y alone under pg_c_utf8 and "und-x-icu", and ~ and
-- regexp_replace with g of \yphoto\y under types_lc, never of the C
-- character type, where the crate's count of rows grows over each, and
-- under the database's default collation. Then \yab from the second
-- character of ab ab and of abab under "C" by the crate, ab X and abab.
CREATE TABLE types_re_bounds AS
SELECT id, CASE WHEN id % 11 = 3
                THEN (ARRAY['a photo', 'photos', 'photo_1', 'éphotoé', '2photo', 'photo.', 'ab ab',
                            'abab', 'www wiki', 'Été photo', 'x-y_z 9', 'photo'])[id % 12 + 1]
                ELSE u END AS u
FROM types_re;
ANALYZE types_re_bounds;
EXPLAIN (COSTS OFF) SELECT id FROM types_re_bounds WHERE u COLLATE "C" ~ '\yphoto\y' AND regexp_like(u COLLATE "C", '[[:<:]]w');
CREATE FUNCTION types_bound_queries() RETURNS text[]
LANGUAGE sql AS $f$ SELECT ARRAY[
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s ~ '\yphoto\y'$q$,
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s !~ '\m[a-z]+\M'$q$,
    $q$SELECT id FROM types_re_bounds WHERE regexp_like(u COLLATE %1$s, '[[:<:]]w')$q$,
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s ~ 'o\Y'$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '\y(\w+)\y') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT (regexp_match(u COLLATE %1$s, '\m([a-z]+)\M'))[1] AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT substring(u COLLATE %1$s FROM '[[:<:]]w\w*') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\yphoto\y', 'image') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\y\w+\y', '<\&>', 'g') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\Y', '.', 'g') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\yPHOTO\y', '#', 'gi') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\yab', 'X', 2, 0) AS k, count(*) FROM types_re_bounds GROUP BY 1$q$] $f$;
SELECT types_ci_same(ARRAY['"C"', '"POSIX"', 'ucs_basic', 'pg_c_utf8'], types_bound_queries(), true);
SELECT types_ci_same(ARRAY['"und-x-icu"'], types_bound_queries(), false);
CREATE FUNCTION types_word_queries() RETURNS text[]
LANGUAGE sql AS $f$ SELECT ARRAY[
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s ~ '\y\w+\y'$q$,
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s !~ '\y\w+\y'$q$,
    $q$SELECT id FROM types_re_bounds WHERE regexp_like(u COLLATE %1$s, '\y\w+\y')$q$,
    $q$SELECT regexp_match(u COLLATE %1$s, '\y(\w+)\y') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT (regexp_match(u COLLATE %1$s, '\y(\w+)\y'))[1] AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT substring(u COLLATE %1$s FROM '\y\w+\y') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\y\w+\y', '<\&>') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\y\w+\y', '<\&>', 'g') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$] $f$;
SELECT types_ci_same(ARRAY['pg_c_utf8'], types_word_queries(), true);
SELECT types_ci_same(ARRAY['"und-x-icu"'], types_word_queries(), false);
DROP FUNCTION types_word_queries();
SELECT types_ci_same(ARRAY['types_lc'], ARRAY[
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s ~ '\yphoto\y'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\yphoto\y', 'image', 'g') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$], true);
SELECT types_ci_same(ARRAY['"default"'], ARRAY[
    $q$SELECT id FROM types_re_bounds WHERE u COLLATE %1$s ~ '\yphoto\y'$q$,
    $q$SELECT regexp_replace(u COLLATE %1$s, '\yphoto\y', 'image', 'g') AS k, count(*) FROM types_re_bounds GROUP BY 1$q$], false);
SELECT regexp_crate_rows() AS crate_before \gset
SELECT DISTINCT u, regexp_replace(u COLLATE "C", '\yab', 'X', 2, 0) AS replaced FROM types_re_bounds WHERE u IN ('ab ab', 'abab') ORDER BY 1;
SELECT regexp_crate_rows() > :crate_before AS crate_computed;
DROP FUNCTION types_bound_queries();
DROP TABLE types_re_bounds;
-- spec: regexp-functions/The core's errors of a constraint
-- The core's errors of a constraint, with Tessera on and then off, a
-- line a statement: regexp_replace and a filter by ~ with ^*, \y+, a\z
-- and [[:<:]a], which a subquery gives, raise the core's error and its
-- SQLSTATE at the first row, and none over a table of no row; ^* as a
-- constant pattern of ~, which the core's planner compiles for its
-- estimate of the rows kept, raises it over a table of no row too, on and
-- off alike.
CREATE FUNCTION types_error(query text) RETURNS text
LANGUAGE plpgsql AS $$
BEGIN
    EXECUTE query;
    RETURN 'no error';
EXCEPTION WHEN OTHERS THEN
    RETURN SQLSTATE || ' ' || SQLERRM;
END $$;
CREATE FUNCTION types_constraint_errors() RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    pattern text;
    tab text;
    shape text;
    query text;
BEGIN
    FOREACH pattern IN ARRAY ARRAY['^*', '\y+', 'a\z', '[[:<:]a]'] LOOP
        FOREACH tab IN ARRAY ARRAY['types_re', 'types_re_none'] LOOP
            FOREACH shape IN ARRAY ARRAY[
                'SELECT regexp_replace(u, (SELECT %1$L), ''x'') AS k, count(*) FROM %2$s GROUP BY 1',
                'SELECT count(*) FROM %2$s WHERE u ~ (SELECT %1$L)'] LOOP
                query := format(shape, pattern, tab);
                RETURN NEXT query || ': ' || types_error(query);
            END LOOP;
        END LOOP;
    END LOOP;
    query := 'SELECT count(*) FROM types_re_none WHERE u ~ ''^*''';
    RETURN NEXT query || ': ' || types_error(query);
END $$;
SELECT explain_neutral($$SELECT regexp_replace(u, (SELECT '^*'), 'x') AS k, count(*) FROM types_re GROUP BY 1$$, 'COSTS OFF');
SELECT types_constraint_errors();
SET tessera.enable = off;
SELECT types_constraint_errors();
RESET tessera.enable;
DROP FUNCTION types_constraint_errors();
DROP FUNCTION types_error(text);
DROP FUNCTION types_ci_same(text[], text[], bool);
DROP FUNCTION types_ci_filters();
DROP COLLATION types_lc;
DROP COLLATION types_tr;
DROP TABLE types_re_cases, types_re_cwarm;
-- spec: regexp-functions/The budget's values
-- spec: regexp-functions/The same results at any budget
-- The setting tessera.regexp_call_budget: its default, 1, and 0 refused
-- with the core's error of a value out of range; a role's value is read
-- at the end of the file. Then the same 3000 rows, several batches with
-- the long compressed value among them, with Tessera on against off, at
-- 1, which gives the core's function the strings whose units pass a
-- thousand steps, at 3, which takes several calls a word, and at the
-- default: regexp_replace without flags, with g, with a start and a
-- count, and with all three, a filter by ~, regexp_match, its subscript
-- and substring, each pattern computed first over the table of one row,
-- so that the crate computes the rows under test, which a build with
-- assertions compares with the core's function a row at a time. At each
-- value, whether the crate gave strings up to the core's function.
SHOW tessera.regexp_call_budget;
SET tessera.regexp_call_budget = 1;
SHOW tessera.regexp_call_budget;
\set VERBOSITY terse
SET tessera.regexp_call_budget = 0;
\echo :LAST_ERROR_SQLSTATE
\set VERBOSITY default
RESET tessera.regexp_call_budget;
CREATE FUNCTION types_budgets_same(queries text[]) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    budget text;
    query text;
    given int8;
    failures text;
BEGIN
    FOREACH budget IN ARRAY ARRAY['1', '3', 'the default'] LOOP
        IF budget = 'the default' THEN
            RESET tessera.regexp_call_budget;
        ELSE
            PERFORM set_config('tessera.regexp_call_budget', budget, false);
        END IF;
        given := regexp_given_up();
        failures := '';
        FOREACH query IN ARRAY queries LOOP
            IF types_same(query) <> 'same' THEN
                failures := failures || query || ' ';
            END IF;
        END LOOP;
        RETURN NEXT format('at %s: %s, %s given up', budget,
            CASE WHEN failures = '' THEN 'same' ELSE failures END,
            CASE WHEN regexp_given_up() > given THEN 'strings' ELSE 'none' END);
    END LOOP;
END $$;
SELECT types_regexp_warm(ARRAY[['([0-9]+)', '<\1>'], ['[a-z]+', '#']]);
SELECT types_match_warm(ARRAY['([0-9]+)', '(ab)+$']);
SELECT count(*) FROM types_re_warm WHERE u ~ '[a-z]+[0-9]+' OR u ~ '(ab)+$';
SELECT types_budgets_same(ARRAY[
    $$SELECT regexp_replace(u, '([0-9]+)', '<\1>') AS k, count(*), sum(id) FROM types_re GROUP BY 1$$,
    $$SELECT regexp_replace(u, '[a-z]+', '#') AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT regexp_replace(u, '[a-z]+', '#', 'g') AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT regexp_replace(u, '[a-z]+', '#', 3, 2) AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT regexp_replace(u, '[a-z]+', '#', 2, 0, 'g') AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT id FROM types_re WHERE u ~ '[a-z]+[0-9]+'$$,
    $$SELECT id FROM types_re WHERE u ~ '(ab)+$'$$,
    $$SELECT regexp_match(u, '([0-9]+)') AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT regexp_match(u, '(ab)+$') AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT (regexp_match(u, '([0-9]+)'))[1] AS k, count(*) FROM types_re GROUP BY 1$$,
    $$SELECT substring(u FROM '(ab)+$') AS k, count(*) FROM types_re GROUP BY 1$$]);
RESET tessera.regexp_call_budget;
DROP FUNCTION types_budgets_same(text[]);
DROP FUNCTION types_crate_windows(text[]);
DROP TABLE types_re_mixed, types_re_big;
DROP FUNCTION regexp_given_up();
DROP FUNCTION types_match_warm(text[]);
DROP FUNCTION regexp_crate_rows();
DROP FUNCTION types_filters_same(text[]);
DROP TABLE types_re_f, types_re_fwarm;
RESET tessera.regexp_compile_rows;
DROP COLLATION types_re_ci;
DROP TABLE types_re_none, types_re_c, types_re_posix;
DROP FUNCTION types_regexp_warm(text[]);
DROP TABLE types_re, types_re_warm;

-- Dates and timestamps in batches: a date plus or minus days, the days
-- between dates, the casts between date and timestamp, a timestamp or a
-- date plus or minus an interval (months clamped to the month's last
-- day, days, microseconds; infinite intervals), extract of every field
-- (a numeric, NULL or an infinity for an infinite value), numeric
-- comparisons (NaN and infinities among the values) and casts of integers
-- to numeric, date_trunc of a
-- timestamp by every unit it knows (a week to its Monday, a decade,
-- century and millennium as the core rounds years, 1 BC being year 0),
-- a unit that is a column or one it does not know through the core's
-- function a row; over dates and times before 2000, before Christ and
-- around the years' ends, infinities kept; the errors as the core's,
-- shown with the node and without.
CREATE TABLE types_dt AS
SELECT i AS id,
       CASE WHEN i % 31 = 0 THEN NULL
            ELSE date '2000-01-01' + ((i * 7919) % 300000 - 150000) END AS d,
       CASE WHEN i % 37 = 0 THEN NULL
            ELSE date '2000-01-01' + (i * 104729) % 3000 - 1500 END AS d2,
       CASE WHEN i % 41 = 0 THEN NULL
            ELSE timestamp '2000-01-01' + make_interval(days => (i * 7919) % 300000 - 150000,
                                                        secs => (i * 104729) % 86400000 / 1000.0) END AS ts,
       (ARRAY['week', 'month', 'quarter', 'year', 'decade', 'century', 'millennium', 'day',
              'hour', 'minute', 'second', 'milliseconds', 'us'])[i % 13 + 1] AS unit,
       i % 400 - 200 AS n,
       CASE WHEN i % 43 = 0 THEN NULL
            ELSE make_interval(months => i % 25 - 12, days => i % 61 - 30, secs => i % 1000 * 37.5) END AS iv,
       CASE WHEN i % 47 = 0 THEN NULL WHEN i % 53 = 0 THEN 'NaN' WHEN i % 59 = 0 THEN 'Infinity'
            WHEN i % 61 = 0 THEN '-Infinity' ELSE (i % 1000 - 500) / 7.0 END AS num
FROM generate_series(1, 4000) AS i;
INSERT INTO types_dt (id, d, d2, ts, unit, n, iv) VALUES
    (5001, 'infinity', '-infinity', 'infinity', 'year', 1, '-infinity'),
    (5002, '-infinity', 'infinity', '-infinity', 'week', -1, 'infinity'),
    (5003, '0001-01-01 BC', '0001-12-31 BC', '0001-12-31 23:59:59.999999 BC', 'decade', 0, '1 month'),
    (5004, '4713-01-01 BC', '2000-12-31', '4713-01-01 12:00 BC', 'century', 3, '1 month'),
    (5005, '2020-12-28', '2021-01-03', '2021-01-03 23:00', 'week', 7, '1 month'),
    (5006, '2027-01-01', '2026-12-31', '2026-12-31 23:59:59.5', 'week', 5, '1 month'),
    (5007, '294276-12-31', '1999-12-31', '294276-12-31 23:59:59.999999', 'millennium', 2, '1 month');
ANALYZE types_dt;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_dt WHERE d + 30 > date '2000-01-01' AND d - n < d2 AND d - d2 > 5 AND ts::date = d AND d2::timestamp < date_trunc('month', ts);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE d + 30 > date '2000-01-01' OR d - n < d2 OR 7 + d2 = date '2001-01-01'$$);
SELECT types_same($$SELECT d + n, d - n, d2 - d, count(*) FROM types_dt WHERE d > '-infinity' AND d < 'infinity' AND d2 > '-infinity' AND d2 < 'infinity' GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT d2 + 30, d2 - 30, date '2000-01-01' + n, count(*) FROM types_dt GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT ts::date, d::timestamp, count(*) FROM types_dt WHERE id <> 5007 GROUP BY 1, 2$$);
SELECT types_same($$SELECT date_trunc('week', ts), date_trunc('month', ts), date_trunc('quarter', ts), count(*) FROM types_dt GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT date_trunc('year', ts), date_trunc('decade', ts), date_trunc('century', ts), count(*) FROM types_dt WHERE id <> 5004 GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT date_trunc('millennium', ts), date_trunc('day', ts), date_trunc('hour', ts), count(*) FROM types_dt WHERE id <> 5004 GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT date_trunc('minute', ts), date_trunc('SECOND', ts), date_trunc('milliseconds', ts), date_trunc('us', ts), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT date_trunc(unit, ts), count(*) FROM types_dt WHERE id <> 5004 GROUP BY 1$$);
SELECT types_same($$SELECT count(*) FROM types_dt WHERE date_trunc('week', d::timestamp) = d::timestamp OR date_trunc('month', ts) > timestamp '2000-01-01'$$);
EXPLAIN (COSTS OFF) SELECT ts + interval '1 day 02:00', d - interval '1 month', count(*) FROM types_dt WHERE ts - iv > timestamp '2000-01-01' GROUP BY 1, 2;
SELECT types_same($$SELECT ts + interval '1 day 02:00', ts - interval '1 month', d + interval '1 month', d - interval '3 days 12:00', count(*) FROM types_dt WHERE id <> 5007 GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT ts + interval '1 year 2 months 3 days 04:05:06.789', ts - interval '-13 months -40 days', interval '1 month' + ts, count(*) FROM types_dt WHERE id <> 5007 GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT ts + iv, d - iv, ts - iv, count(*) FROM types_dt WHERE id < 5000 GROUP BY 1, 2, 3$$);
SELECT types_same($$SELECT ts + interval 'infinity', d - interval 'infinity', count(*) FROM types_dt WHERE id NOT IN (5001, 5002) GROUP BY 1, 2$$);
SELECT types_same($$SELECT count(*) FROM types_dt WHERE id <> 5007 AND (ts + interval '30 days' > timestamp '2000-01-01' OR d - iv < timestamp '1990-01-01')$$);
EXPLAIN (COSTS OFF) SELECT extract(year FROM d), count(*) FROM types_dt WHERE extract(month FROM ts) > 6 AND num > 10.5 AND n::numeric <> num GROUP BY 1;
SELECT types_same($$SELECT extract(year FROM d), extract(month FROM d), extract(day FROM d), extract(quarter FROM d), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(week FROM d), extract(isoyear FROM d), extract(dow FROM d), extract(isodow FROM d), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(doy FROM d), extract(decade FROM d), extract(century FROM d), extract(millennium FROM d), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(julian FROM d), extract(epoch FROM d), count(*) FROM types_dt GROUP BY 1, 2$$);
SELECT types_same($$SELECT extract(year FROM ts), extract(month FROM ts), extract(day FROM ts), extract(hour FROM ts), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(minute FROM ts), extract(second FROM ts), extract(milliseconds FROM ts), extract(microseconds FROM ts), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(week FROM ts), extract(isoyear FROM ts), extract(dow FROM ts), extract(isodow FROM ts), extract(doy FROM ts), count(*) FROM types_dt GROUP BY 1, 2, 3, 4, 5$$);
SELECT types_same($$SELECT extract(decade FROM ts), extract(century FROM ts), extract(millennium FROM ts), extract(quarter FROM ts), count(*) FROM types_dt GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT extract(julian FROM ts), extract(epoch FROM ts), count(*) FROM types_dt GROUP BY 1, 2$$);
SELECT types_same($$SELECT "extract"(unit, ts), count(*) FROM types_dt GROUP BY 1$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE extract(year FROM d) = 2021 OR extract(month FROM ts) > 10 OR extract(dow FROM d) IN (0, 6)$$);
-- extract's decimals for a numeric consumer: a field of the scale the plan
-- fixes (seconds 6, milliseconds 3, the others 0) as its scaled integer, a
-- chain on it, a field the core computes (a timestamp's epoch) a numeric.
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE extract(second FROM ts) > 30.5 OR extract(milliseconds FROM ts) * 2 < 5000 OR extract(epoch FROM d) > 1.6e9 OR extract(julian FROM d) - 2459000 BETWEEN 0 AND 100$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE extract(epoch FROM ts) > 1.6e9 OR extract(doy FROM ts) + extract(second FROM ts) > 300 OR extract(microseconds FROM ts) < 1000000$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE num > 10.5 OR num = 'NaN' OR num <= -2$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE num <> 3 AND num >= '-Infinity' AND num < 'Infinity' AND 20 > num$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE num > n::numeric OR n::int2::numeric = 7 OR (id::int8 * 1000000)::numeric > 3.5e9$$);
SELECT types_same($$SELECT n::numeric, (id * 100000)::numeric, count(*) FROM types_dt GROUP BY 1, 2$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_dt WHERE (id % 5)::numeric < (id % 3 * 16)::numeric OR (id % 5)::numeric = (id % 2 * 16 + 4)::numeric$$);
-- An int8 of 19 digits to numeric: past the decimals' 18, it stays a
-- numeric in a column of decimals (found by tessera-crosscheck, plan 9.8;
-- the cast, a comparison with a numeric and arithmetic on it failed).
CREATE TABLE types_big AS
SELECT v, v::numeric AS m
FROM unnest(ARRAY[-9223372036854775808, -1000000000000000000, -999999999999999999,
                  0, 5, 999999999999999999, 1000000000000000000,
                  9223372036854775807, NULL]::int8[]) AS v;
SELECT types_same($$SELECT v::numeric, count(*) FROM types_big GROUP BY 1$$);
SELECT types_same($$SELECT count(*) FROM types_big WHERE v = m$$);
SELECT types_same($$SELECT v::numeric + 1, v::numeric * 2 FROM types_big$$);
DROP TABLE types_big;
\set VERBOSITY terse
SELECT count(*) FROM types_dt WHERE d + 2147483000 > d;
SELECT count(*) FROM types_dt WHERE d - (-2147483648) > d;
SELECT count(*) FROM types_dt WHERE d2 + 2146000000 > d2;
SELECT count(*) FROM types_dt WHERE id > 5000 AND d - d2 > 0;
SELECT count(*) FROM types_dt WHERE id = 5007 AND (d + 1)::timestamp > ts;
SELECT count(*) FROM types_dt WHERE id = 5004 AND date_trunc('century', ts) > ts;
SELECT count(*) FROM types_dt WHERE date_trunc('fortnight', ts) > ts;
SELECT count(*) FROM types_dt WHERE date_trunc('dow', ts) > ts;
SELECT count(*) FROM types_dt WHERE ts + interval '300000 years' > ts;
SELECT count(*) FROM types_dt WHERE ts - make_interval(months => -2147483648) > ts;
SELECT count(*) FROM types_dt WHERE id = 5001 AND ts + iv > ts;
SELECT count(*) FROM types_dt WHERE id = 5007 AND (d + 1) + interval '1 day' > ts;
SELECT count(*) FROM types_dt WHERE extract(hour FROM d) > 1;
SELECT count(*) FROM types_dt WHERE extract(timezone FROM ts) > 1;
SELECT count(*) FROM types_dt WHERE extract(fortnight FROM d) > 1;
SET tessera.enable = off;
SELECT count(*) FROM types_dt WHERE d + 2147483000 > d;
SELECT count(*) FROM types_dt WHERE d - (-2147483648) > d;
SELECT count(*) FROM types_dt WHERE d2 + 2146000000 > d2;
SELECT count(*) FROM types_dt WHERE id > 5000 AND d - d2 > 0;
SELECT count(*) FROM types_dt WHERE id = 5007 AND (d + 1)::timestamp > ts;
SELECT count(*) FROM types_dt WHERE id = 5004 AND date_trunc('century', ts) > ts;
SELECT count(*) FROM types_dt WHERE date_trunc('fortnight', ts) > ts;
SELECT count(*) FROM types_dt WHERE date_trunc('dow', ts) > ts;
SELECT count(*) FROM types_dt WHERE ts + interval '300000 years' > ts;
SELECT count(*) FROM types_dt WHERE ts - make_interval(months => -2147483648) > ts;
SELECT count(*) FROM types_dt WHERE id = 5001 AND ts + iv > ts;
SELECT count(*) FROM types_dt WHERE id = 5007 AND (d + 1) + interval '1 day' > ts;
SELECT count(*) FROM types_dt WHERE extract(hour FROM d) > 1;
SELECT count(*) FROM types_dt WHERE extract(timezone FROM ts) > 1;
SELECT count(*) FROM types_dt WHERE extract(fortnight FROM d) > 1;
RESET tessera.enable;
\set VERBOSITY default
DROP TABLE types_dt;

-- A timestamp with time zone in the session's zone, as the core reads it:
-- date_trunc of a timestamptz and of a date (which becomes the
-- timestamptz of its local midnight), extract of a timestamptz, the casts
-- between date and timestamptz; in zones with daylight saving, a half-hour
-- offset, a half-hour shift, a shift at midnight (no 00:00 that day) and
-- local mean time before 1900; infinities kept, the rest by the core.
CREATE TABLE types_tz AS
SELECT i AS id,
       CASE WHEN i % 29 = 0 THEN NULL
            ELSE timestamptz '2000-01-01 00:00+00' + make_interval(days => (i * 7919) % 60000 - 30000,
                                                                   secs => (i * 104729) % 86400000 / 1000.0) END AS tz,
       CASE WHEN i % 31 = 0 THEN NULL ELSE date '2000-01-01' + (i * 7919) % 60000 - 30000 END AS d
FROM generate_series(1, 3000) AS i;
INSERT INTO types_tz VALUES
    (5001, 'infinity', 'infinity'), (5002, '-infinity', '-infinity'),
    (5003, '1850-06-15 12:34:56.789+00', '1850-06-15'), (5004, '1937-07-01 00:00:10+00', '1937-07-01'),
    (5005, '2018-11-04 02:59:59+00', '2018-11-04'), (5006, '2018-11-04 03:00:00+00', '2019-02-17');
ANALYZE types_tz;
EXPLAIN (COSTS OFF) SELECT date_trunc('month', d), extract(hour FROM tz), count(*) FROM types_tz WHERE tz::date > date '2000-01-01' GROUP BY 1, 2;
CREATE FUNCTION types_zone(zone text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    query text;
    result text;
    failures text := '';
BEGIN
    PERFORM set_config('timezone', zone, true);
    FOREACH query IN ARRAY ARRAY[
        $q$SELECT date_trunc('day', tz), date_trunc('week', tz), date_trunc('month', tz), count(*) FROM types_tz GROUP BY 1, 2, 3$q$,
        $q$SELECT date_trunc('quarter', tz), date_trunc('year', tz), date_trunc('decade', tz), date_trunc('century', tz), count(*) FROM types_tz GROUP BY 1, 2, 3, 4$q$,
        $q$SELECT date_trunc('hour', tz), date_trunc('minute', tz), date_trunc('second', tz), date_trunc('ms', tz), count(*) FROM types_tz GROUP BY 1, 2, 3, 4$q$,
        $q$SELECT date_trunc('month', d), date_trunc('week', d), date_trunc('day', d), date_trunc('year', d), count(*) FROM types_tz GROUP BY 1, 2, 3, 4$q$,
        $q$SELECT d::timestamptz, tz::date, count(*) FROM types_tz GROUP BY 1, 2$q$,
        $q$SELECT extract(hour FROM tz), extract(minute FROM tz), extract(second FROM tz), extract(day FROM tz), count(*) FROM types_tz GROUP BY 1, 2, 3, 4$q$,
        $q$SELECT extract(dow FROM tz), extract(doy FROM tz), extract(year FROM tz), extract(week FROM tz), extract(timezone FROM tz), count(*) FROM types_tz GROUP BY 1, 2, 3, 4, 5$q$,
        $q$SELECT count(*), sum(id) FROM types_tz WHERE date_trunc('month', tz) < timestamptz '1990-01-01 00:00+00' OR tz::date = d OR extract(hour FROM tz) = 3$q$,
        $q$SELECT count(*), sum(id) FROM types_tz WHERE extract(second FROM tz) > 29.5 OR extract(hour FROM tz) * 60 + extract(minute FROM tz) < 90$q$
    ] LOOP
        result := types_same(query);
        IF result <> 'same' THEN
            failures := failures || query || ': ' || result || E'\n';
        END IF;
    END LOOP;
    RETURN CASE WHEN failures = '' THEN 'same' ELSE failures END;
END
$$;
SELECT zone, types_zone(zone)
FROM unnest(ARRAY['UTC', 'America/New_York', 'Asia/Kolkata', 'Australia/Lord_Howe',
                  'America/Sao_Paulo', 'Europe/Amsterdam']) AS zone;
-- A change of zone and back in one session: the caches of the zone are
-- the process's and must forget the zone they were filled in.
SELECT zone, types_zone(zone)
FROM unnest(ARRAY['America/New_York', 'Asia/Kolkata', 'America/New_York']) AS zone;
DROP FUNCTION types_zone(text);
DROP TABLE types_tz;
-- The edges of the zone's rules: the first timestamp, whose local day in
-- a zone west of UTC falls before the Julian day 0 and is the core's to
-- give; the first date, whose local midnight in a zone east of UTC falls
-- before the first timestamp, and the first date past the timestamps,
-- both errors of the core; the last day of the timestamps and its last
-- microsecond, which local time takes past it in a zone east of UTC.
CREATE TABLE types_tzedge AS
SELECT tz::timestamptz AS tz, d::date AS d
FROM (VALUES ('2000-01-01 00:00:00+00', '2000-01-01'),
             ('294276-12-31 23:59:59.999999+00', '294276-12-31')) AS v (tz, d);
CREATE TABLE types_tzmin AS
SELECT '4714-11-24 00:00:00+00 BC'::timestamptz AS tz, '4714-11-24 BC'::date AS d;
CREATE TABLE types_tzpast AS SELECT '294277-01-01'::date AS d;
SET TimeZone = 'America/New_York';
EXPLAIN (COSTS OFF) SELECT tz::date, d::timestamptz, date_trunc('hour', tz), count(*) FROM types_tzedge GROUP BY 1, 2, 3;
SELECT types_same($$SELECT tz::date, d::timestamptz, date_trunc('day', tz), date_trunc('hour', tz), count(*) FROM types_tzedge GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT tz::date, d::timestamptz, count(*) FROM types_tzmin GROUP BY 1, 2$$);
SET TimeZone = 'Asia/Tokyo';
SELECT types_same($$SELECT tz::date, d::timestamptz, date_trunc('day', tz), date_trunc('hour', tz), count(*) FROM types_tzedge GROUP BY 1, 2, 3, 4$$);
SELECT types_same($$SELECT tz::date, count(*) FROM types_tzmin GROUP BY 1$$);
\set VERBOSITY terse
SET TimeZone = 'America/New_York';
SELECT count(*) FROM types_tzmin WHERE tz::date > '2000-01-01';
SET TimeZone = 'Asia/Tokyo';
SELECT count(*) FROM types_tzmin WHERE d::timestamptz < 'infinity';
SELECT count(*) FROM types_tzpast WHERE d::timestamptz < 'infinity';
SET tessera.enable = off;
SET TimeZone = 'America/New_York';
SELECT count(*) FROM types_tzmin WHERE tz::date > '2000-01-01';
SET TimeZone = 'Asia/Tokyo';
SELECT count(*) FROM types_tzmin WHERE d::timestamptz < 'infinity';
SELECT count(*) FROM types_tzpast WHERE d::timestamptz < 'infinity';
RESET tessera.enable;
\set VERBOSITY default
RESET TimeZone;
DROP TABLE types_tzedge, types_tzmin, types_tzpast;

-- Floats in batches: comparisons of float8, float4 and the two, NaN equal
-- to itself and above every number, -0 equal to 0; arithmetic, negation
-- and abs; casts between floats and integers, rounding halves to even;
-- overflow, underflow and division by zero raising the core's errors.
CREATE TABLE types_fl AS
SELECT i AS id,
       (CASE WHEN i % 37 = 0 THEN NULL WHEN i % 41 = 0 THEN 'NaN' WHEN i % 43 = 0 THEN 'Infinity'
             WHEN i % 47 = 0 THEN '-Infinity' WHEN i % 53 = 0 THEN '-0'
             ELSE (((i * 7919) % 20000 - 10000) / 8.0)::text END)::float8 AS f8,
       (CASE WHEN i % 31 = 0 THEN NULL WHEN i % 59 = 0 THEN 'NaN'
             ELSE (((i * 104729) % 2000 - 1000) / 4.0)::text END)::float4 AS f4,
       i % 200 - 100 AS n, (i % 200 - 100)::int8 * 100000000000 AS n8, (i % 200 - 100)::int2 AS n2
FROM generate_series(1, 3000) AS i;
INSERT INTO types_fl VALUES (5001, 1e300, 1e30, 1, 1, 1), (5002, 1e-300, 1e-30, 2, 2, 2),
    (5003, 2147483646.5, 32767.5, 3, 3, 3), (5004, -2147483648.5, -32768.5, 4, 4, 4),
    (5005, 4.9e-324, 1.4e-45, 5, 5, 5), (5006, 2147483647.5, 2147483520, 6, 6, 6),
    (5007, 9223372036854775807, 9.223372e18, 7, 7, 7),
    (5008, -9223372036854775808, -9.223372e18, 8, 8, 8);
ANALYZE types_fl;
EXPLAIN (COSTS OFF) SELECT id % 10, min(f8 * 2), sum(f4::int) FROM types_fl WHERE f8 > 100.5 AND f4 < f8 AND f8::int % 2 = 0 GROUP BY 1;
SELECT types_same($$SELECT count(*), sum(id) FROM types_fl WHERE f8 > 100.5 OR f8 = 'NaN' OR f8 <= -2 OR f8 = 0$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_fl WHERE f8 <> 'Infinity' AND f8 >= '-Infinity' AND f8 < 'NaN' AND 50 > f8$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_fl WHERE f4 > 10 OR f4 = 'NaN' OR f4 < f8 OR f8 >= f4 AND f4 <> 0$$);
-- The values through our aggregation (a float key or DISTINCT goes to
-- the core's): min and max of each expression, NaN and infinities among
-- them, by a key of integers; every row by exact sums of the finite
-- values scaled to integers.
SELECT types_same($$SELECT id % 10, min(f8 * 2), max(f8 + f4), min(f8 - 1.5), max(f8 / 3), min(f8 / 3) FROM types_fl WHERE id < 5000 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum((f8 * 2 * 1000)::int8), sum(((f8 + f4) * 1000)::int8), sum(((f8 - 1.5) * 1000)::int8), sum((f8 / 3 * 1000)::int8) FROM types_fl WHERE id < 5000 AND f8 BETWEEN -1e6 AND 1e6 AND f4 BETWEEN -1e6 AND 1e6 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, min(f4 * 2::float4), max(f4 + f4), min(f4 - 1.5::float4), max(f4 / 3::float4), min(f4 * f8) FROM types_fl WHERE id < 5000 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum((f4 * 2::float4 * 1000::float4)::int8), sum(((f4 - 1.5::float4) * 1000::float4)::int8), sum((f4 / 3::float4 * 1000::float4)::int8), sum((f4 * f8 * 1000)::int8) FROM types_fl WHERE id < 5000 AND f8 BETWEEN -1e6 AND 1e6 AND f4 BETWEEN -1e6 AND 1e6 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, min(-f8), max(abs(f8)), min(@ f4), max(-f4), min(f8 / f4), max(f8 / f4) FROM types_fl WHERE id < 5000 AND f4 <> 0 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum((-f8 * 1000)::int8), sum((abs(f8) * 1000)::int8), sum((@ f4 * 1000::float4)::int8), sum((f8 / f4 * 1000)::int8) FROM types_fl WHERE id < 5000 AND f4 <> 0 AND f8 BETWEEN -1e6 AND 1e6 AND f4 BETWEEN -1e6 AND 1e6 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, min(n::float8), max(n8::float8), min(n2::float8), max(n::float4), min(n8::float4), max(n2::float4), min(f4::float8), sum((n8::float8 / 7)::int8), sum((n::float4 / 7::float4 * 1000::float4)::int8), sum((f4::float8 * 1000)::int8) FROM types_fl WHERE f4 BETWEEN -1e6 AND 1e6 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum((f8::float4 * 1000::float4)::int8), sum(f8::int), sum(f8::int8), sum(f4::int), sum(f4::int2), sum(f4::int8) FROM types_fl WHERE id < 5000 AND f8 BETWEEN -30000 AND 30000 AND f4 BETWEEN -30000 AND 30000 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum((f8 / 4 + 0.125)::int), sum((f4 / 4 + 0.125::float4)::int2) FROM types_fl WHERE id < 5000 AND f8 BETWEEN -30000 AND 30000 AND f4 BETWEEN -30000 AND 30000 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum(f8::int), sum(f8::int8), sum(f4::int) FROM types_fl WHERE id IN (5003, 5004) OR id = 7 GROUP BY 1$$);
-- Subnormal values compare; NaN divided by zero and an infinity times
-- zero are NaN, not errors; the casts at the edges of int4 and int8.
SELECT types_same($$SELECT count(*) FROM types_fl WHERE id = 5005 AND f8 > 0 AND f4 > 0 AND f8 < 1e-300 AND f4 < 1e-40::float8$$);
SELECT types_same($$SELECT count(*) FROM types_fl WHERE id < 5000 AND f8 = 'NaN' AND f8 / (n - n) = 'NaN'$$);
SELECT types_same($$SELECT count(*) FROM types_fl WHERE (f8 = 'Infinity' OR f8 = '-Infinity') AND f8 * (n - n) = 'NaN'$$);
SELECT types_same($$SELECT id % 10, sum(f8::int8), sum(f4::int8), sum(f4::int) FROM types_fl WHERE id = 5006 OR id = 7 GROUP BY 1$$);
SELECT types_same($$SELECT id % 10, sum(f8::int8), sum(f4::int8) FROM types_fl WHERE id = 5008 OR id = 7 GROUP BY 1$$);
-- Comparisons at equality, where < and <= part: zeros of both signs.
SELECT types_same($$SELECT count(*) FROM types_fl WHERE f8 < 0$$);
SELECT types_same($$SELECT count(*) FROM types_fl WHERE f8 >= 0$$);
SELECT types_same($$SELECT count(*) FROM types_fl WHERE f4 <= 0$$);
SELECT types_same($$SELECT count(*) FROM types_fl WHERE f4 > 0::float8$$);
-- Results that succeed at the edges, in batch filters: a subnormal
-- doubled, a float4 subnormal through float8 and back, the casts to -2^63
-- and near the top of int4 and of float4's integers.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_fl WHERE id = 5008 AND f8::int8 = -9223372036854775808 AND f4::int8 = -9223372036854775808;
SELECT count(*) FROM types_fl WHERE id = 5008 AND f8::int8 = -9223372036854775808 AND f4::int8 = -9223372036854775808;
SELECT count(*) FROM types_fl WHERE id = 5005 AND f8 * 2 > f8 AND f4 * 2::float4 > f4 AND f4::float8::float4 = f4;
SELECT count(*) FROM types_fl WHERE id = 5006 AND f4::int = 2147483520 AND f8::int8 = 2147483648;
\set VERBOSITY terse
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8 * 1e300 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f8 * 1e-300 > 0;
SELECT count(*) FROM types_fl WHERE id < 5000 AND f8 / (n - n) > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8::int > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f4 * f4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5003 AND f4::int2 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f4 * f4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5005 AND f8 / 2 > 0;
SELECT count(*) FROM types_fl WHERE id = 5005 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id < 5000 AND f8 = 0 AND f8 / (n - n) > 0;
SELECT count(*) FROM types_fl WHERE id = 5006 AND f8::int > 0;
SELECT count(*) FROM types_fl WHERE id = 5007 AND f8::int8 > 0;
SELECT count(*) FROM types_fl WHERE id = 5007 AND f4::int8 > 0;
SET tessera.enable = off;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8 * 1e300 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f8 * 1e-300 > 0;
SELECT count(*) FROM types_fl WHERE id < 5000 AND f8 / (n - n) > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8::int > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5001 AND f4 * f4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5003 AND f4::int2 > 0;
SELECT count(*) FROM types_fl WHERE id = 5002 AND f4 * f4 > 0;
SELECT count(*) FROM types_fl WHERE id = 5005 AND f8 / 2 > 0;
SELECT count(*) FROM types_fl WHERE id = 5005 AND f8::float4 > 0;
SELECT count(*) FROM types_fl WHERE id < 5000 AND f8 = 0 AND f8 / (n - n) > 0;
SELECT count(*) FROM types_fl WHERE id = 5006 AND f8::int > 0;
SELECT count(*) FROM types_fl WHERE id = 5007 AND f8::int8 > 0;
SELECT count(*) FROM types_fl WHERE id = 5007 AND f4::int8 > 0;
RESET tessera.enable;
\set VERBOSITY default
DROP TABLE types_fl;

-- Numeric in batches: a value of at most 18 digits read as an int64 of
-- its scale; comparisons at the larger scale (0.10 = 0.1), + and - at the
-- larger scale, * at the sum of scales, negation, abs, casts to int4 and
-- int8 rounding halves away from zero; NaN, infinities, longer values and
-- longer results by the core's functions, their errors the core's. The
-- values through our aggregation: min and max keep the result's scale,
-- sum is exact.
CREATE TABLE types_nm AS
SELECT i AS id,
       (CASE WHEN i % 41 = 0 THEN NULL WHEN i % 43 = 0 THEN 'NaN'
             ELSE (((i * 7919) % 200000 - 100000) / 100.0)::text END)::numeric(15, 2) AS p,
       (((i * 104729) % 2000 - 1000) / 1000.0)::numeric(6, 3) AS d3,
       i::numeric * 123456789012345678 AS big,
       (CASE WHEN i % 59 = 0 THEN 'Infinity' WHEN i % 61 = 0 THEN '-Infinity' WHEN i % 67 = 0 THEN 'NaN'
             ELSE (i / 7.0)::text END)::numeric AS u,
       i % 20 AS g,
       (CASE WHEN i % 17 = 0 THEN 9999999999999999.99 ELSE (i * 7919 % 100000) / 10.0 END)::numeric(18, 2) AS wide
FROM generate_series(1, 3000) AS i;
ANALYZE types_nm;
EXPLAIN (COSTS OFF) SELECT g, min(p * d3), sum(p + d3) FROM types_nm WHERE p > 10.5 AND d3 <> 0 GROUP BY 1;
SELECT types_same($$SELECT g, count(*) FILTER (WHERE p > 10.5), count(*) FILTER (WHERE p = 'NaN'), count(*) FILTER (WHERE p <= -2), count(*) FILTER (WHERE p <> d3), count(*) FILTER (WHERE p = 0.10 OR d3 = 0.1), count(*) FILTER (WHERE big > 1e20), count(*) FILTER (WHERE u < 'Infinity' AND u > p) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(p + d3), sum(p - d3), sum(p * d3), min(p * d3), max(p - 0.001), min(d3 * d3 * d3) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, min(p * 2.5), max(-p), min(abs(p)), max(abs(d3)), sum(-d3), min(p * p * p * p), max(p * p * p * p) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(big * 3), min(big - p), max(u + 1), min(u * d3), sum(u - u) FILTER (WHERE u < 'Infinity' AND u > '-Infinity') FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(p::int), sum(p::int8), sum((p * 1.5)::int), sum((d3 * 2)::int8), sum((p / 1)::int), sum((u * 2)::int) FILTER (WHERE u < 1e6 AND u > -1e6) FROM types_nm WHERE p <> 'NaN' GROUP BY 1$$);
\set VERBOSITY terse
SELECT count(*) FROM types_nm WHERE (big * 1e10)::int > 0;
SELECT count(*) FROM types_nm WHERE p::int > 0;
SELECT count(*) FROM types_nm WHERE u::int8 > 0;
SET tessera.enable = off;
SELECT count(*) FROM types_nm WHERE (big * 1e10)::int > 0;
SELECT count(*) FROM types_nm WHERE p::int > 0;
SELECT count(*) FROM types_nm WHERE u::int8 > 0;
RESET tessera.enable;
\set VERBOSITY default
-- The steps of a numeric chain pass decimals, integers of the scale the
-- plan fixes (numeric(15,2) * numeric(6,3) at 5), without the numerics in
-- between; a row past 18 digits (wide * wide) or NaN goes as a numeric
-- among the decimals. A consumer of decimals reads them (a comparison, a
-- cast to int, sum, avg, min and max of the node's own); any other gets
-- numerics made from them: a grouping key, the core's aggregate, DISTINCT,
-- CASE, rows written to disk.
EXPLAIN (COSTS OFF) SELECT g, sum(p * (1 - d3)), max(p * 2) FROM types_nm WHERE p * 2 - 1 > 10 GROUP BY 1;
SELECT types_same($$SELECT g, count(*) FILTER (WHERE p * 2 - 1 > 1000), count(*) FILTER (WHERE p * d3 + 1 < 0), count(*) FILTER (WHERE -p * 3 >= abs(d3 - 2)), count(*) FILTER (WHERE wide * wide > 1e30), count(*) FILTER (WHERE p <> 'NaN' AND (p * 1000)::int > 5), count(*) FILTER (WHERE (wide * 3)::int8 < 1000) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(p * (1 - d3)), avg(p * 2), min(p * 1.08), max(p - 0.5), min(-p), max(abs(p - 500)) FROM types_nm WHERE p <> 'NaN' GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(p * (1 - d3)), avg(p * 2), min(p * 1.08), max(p - 0.5) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(wide * wide), max(wide * 1000), min(wide * -1000), avg(wide * wide) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT sum(p * (1 - d3)), avg(p * 2), min(p * 1.08), max(p - 0.5), sum(wide * wide), max(wide * d3) FROM types_nm WHERE p <> 'NaN'$$);
SELECT types_same($$SELECT p * 2, count(*), max(p * 2), sum(p * 2) FROM types_nm GROUP BY 1$$);
-- A column read as decimals once a batch, by every consumer that asks: its
-- aggregates and its expressions, while its key gets its numerics.
SELECT types_same($$SELECT p, count(*), sum(p), max(p), min(p * 2), avg(p - d3) FROM types_nm GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(p), avg(p), min(p), max(p), sum(p * 1.5), max(p - 1) FROM types_nm WHERE p > -500 GROUP BY 1$$);
SELECT types_same($$SELECT g, sum(DISTINCT p * 2), variance(p * 3), max(CASE WHEN g > 5 THEN p * 2 ELSE p - 1 END) FROM types_nm WHERE p <> 'NaN' GROUP BY 1$$);
SET work_mem = '64kB';
SELECT types_same($$SELECT count(*), sum(x), max(y) FROM (SELECT id, sum(p * 2) AS x, max(p * d3) AS y FROM types_nm GROUP BY id) AS t$$);
RESET work_mem;
DROP TABLE types_nm;
-- A date against a timestamp compares other than bit for bit: the core's.
-- Without Material, which PostgreSQL 18 puts under its plan and 19 does not.
SET enable_material = off;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_f JOIN types_d ON types_f.d = types_d.ts;
SELECT types_same($$SELECT count(*) FROM types_f JOIN types_d ON types_f.d = types_d.ts$$);
RESET enable_material;

-- Grouping, DISTINCT and UNION by each type; the keys come back as the
-- core's values, NULL a group of its own.
EXPLAIN (COSTS OFF) SELECT d, count(*) FROM types_f GROUP BY d;
SELECT types_same($$SELECT s, count(*), sum(v) FROM types_f GROUP BY s$$);
SELECT types_same($$SELECT d, count(*), sum(v) FROM types_f GROUP BY d$$);
SELECT types_same($$SELECT ts, count(*) FROM types_f GROUP BY ts$$);
SELECT types_same($$SELECT tz, count(*) FROM types_f GROUP BY tz$$);
SELECT types_same($$SELECT b, s, count(*) FROM types_f GROUP BY b, s$$);
SELECT types_same($$SELECT d + 1, count(*) FROM types_f GROUP BY d + 1$$);
SELECT types_same($$SELECT DISTINCT d FROM types_f$$);
SELECT types_same($$SELECT DISTINCT b, ts FROM types_f$$);
SELECT explain_neutral($$SELECT d FROM types_f UNION SELECT d FROM types_d$$, 'VERBOSE, COSTS OFF');
SELECT types_same($$SELECT d FROM types_f UNION SELECT d FROM types_d$$);
SELECT types_same($$SELECT s, b FROM types_f UNION SELECT s, b FROM types_d$$);

-- Sorts by each type, both directions and places of NULL, and a top-N.
EXPLAIN (COSTS OFF) SELECT id, d FROM types_f ORDER BY d, id;
CREATE FUNCTION types_order(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    with_tessera text;
    without_tessera text;
    wrapped text := format('SELECT string_agg(q::text, '','') FROM (%s) AS q', query);
BEGIN
    PERFORM set_config('tessera.enable', 'on', true);
    EXECUTE wrapped INTO with_tessera;
    PERFORM set_config('tessera.enable', 'off', true);
    EXECUTE wrapped INTO without_tessera;
    PERFORM set_config('tessera.enable', 'on', true);
    RETURN CASE WHEN with_tessera IS NOT DISTINCT FROM without_tessera THEN 'same' ELSE 'differ' END;
END
$$;
SELECT types_order($$SELECT id, s FROM types_f ORDER BY s, id$$);
SELECT types_order($$SELECT id, d FROM types_f ORDER BY d DESC NULLS LAST, id$$);
SELECT types_order($$SELECT id, ts FROM types_f ORDER BY ts NULLS FIRST, id DESC$$);
SELECT types_order($$SELECT id, tz FROM types_f ORDER BY tz DESC, id$$);
SELECT types_order($$SELECT id, b FROM types_f ORDER BY b, s, id$$);
SELECT types_order($$SELECT id, d FROM types_f ORDER BY d DESC, id LIMIT 7$$);

-- Keys a word does not hold: text, numeric, an expression over them; their
-- values get numbers through a dictionary by the type's hash and equality,
-- and go out as the values. numeric 1.0 and 1.00 are one group.
CREATE TABLE types_g AS
SELECT i AS id,
       CASE WHEN i % 17 = 0 THEN NULL ELSE 'k' || (i % 40) END AS t,
       CASE WHEN i % 13 = 0 THEN NULL ELSE ((i % 30) * 1.5)::numeric END AS n,
       CASE WHEN i % 2 = 0 THEN 1.0 ELSE 1.00 END::numeric AS one,
       i % 7 AS w, repeat('x', i % 50) || i % 60 AS long
FROM generate_series(1, 5000) AS i;
ANALYZE types_g;
EXPLAIN (COSTS OFF) SELECT t, count(*) FROM types_g GROUP BY t;
SELECT types_same($$SELECT t, count(*), sum(w), max(n) FROM types_g GROUP BY t$$);
SELECT types_same($$SELECT n, count(*), max(t) FROM types_g GROUP BY n$$);
SELECT types_same($$SELECT t, w, n, count(*) FROM types_g GROUP BY t, w, n$$);
SELECT types_same($$SELECT upper(t), count(*) FROM types_g GROUP BY upper(t)$$);
SELECT types_same($$SELECT count(*), sum(c) FROM (SELECT one, count(*) AS c FROM types_g GROUP BY one) AS q$$);
SELECT types_same($$SELECT long, count(*) FROM types_g GROUP BY long HAVING count(*) > 50$$);
SELECT types_same($$SELECT DISTINCT t FROM types_g$$);
SELECT types_same($$SELECT DISTINCT n, t FROM types_g$$);
SELECT explain_neutral($$SELECT t FROM types_g UNION SELECT label FROM (VALUES ('k1'), ('new')) AS v(label)$$, 'VERBOSE, COSTS OFF');
SELECT types_same($$SELECT t FROM types_g UNION SELECT label FROM (VALUES ('k1'), ('new')) AS v(label)$$);
SELECT types_same($$SELECT n FROM types_g UNION SELECT n * 2 FROM types_g$$);
-- Text, varchar, bytea and char(n), this one without its trailing blanks,
-- are hashed and compared by their bytes, without a call through fmgr: a
-- value stored compressed goes the type's way and is one group with the
-- same value computed, uncompressed; under a nondeterministic collation
-- every value goes the type's way.
CREATE TABLE types_b AS
SELECT i AS id, CASE WHEN i % 9 = 0 THEN NULL ELSE ('v' || (i % 23))::varchar END AS v,
       CASE WHEN i % 11 = 0 THEN NULL ELSE convert_to('b' || (i % 19), 'UTF8') END AS b,
       repeat('long', 3000) || (i % 5) AS big,
       CASE WHEN i % 13 = 0 THEN NULL ELSE ('c' || (i % 17))::char(8) END AS c,
       ('w' || (i % 7) || repeat(' ', i % 3))::bpchar AS cb,
       (repeat('long', 3000) || (i % 5))::bpchar AS bigc
FROM generate_series(1, 3000) AS i;
ANALYZE types_b;
SELECT pg_column_compression(big) IS NOT NULL AS compressed FROM types_b LIMIT 1;
SELECT types_same($$SELECT v, count(*) FROM types_b GROUP BY v$$);
SELECT types_same($$SELECT b, count(*), max(id) FROM types_b GROUP BY b$$);
EXPLAIN (COSTS OFF) SELECT c, count(*) FROM types_b GROUP BY c;
SELECT types_same($$SELECT c, count(*), max(id) FROM types_b GROUP BY c$$);
SELECT types_same($$SELECT rtrim(cb), count(*), max(id) FROM types_b GROUP BY cb$$);
-- With two keys each group keeps its own first row's form of char(n),
-- as the core's hashed grouping does: equal values of other trailing
-- blanks are one number, not one form.
SET enable_sort = off;
EXPLAIN (COSTS OFF) SELECT c, cb, octet_length(cb), count(*) FROM types_b GROUP BY c, cb;
SELECT types_same($$SELECT c, cb, octet_length(cb), count(*) FROM types_b GROUP BY c, cb$$);
RESET enable_sort;
SELECT types_same($$SELECT count(*) FROM (SELECT DISTINCT cb FROM types_b) AS q$$);
SELECT types_same($$SELECT rtrim(x) FROM (SELECT cb FROM types_b INTERSECT SELECT ('w' || (i % 3))::bpchar FROM generate_series(1, 10) AS i) AS q(x)$$);
SELECT pg_column_compression(bigc) IS NOT NULL AS compressed FROM types_b LIMIT 1;
SELECT types_same($$SELECT length(t), count(*) FROM (SELECT bigc AS t FROM types_b UNION ALL SELECT (repeat('long', 3000) || (i % 7) || '  ')::bpchar FROM generate_series(1, 50) AS i) AS q GROUP BY t$$);
SELECT types_same($$SELECT length(t), count(*) FROM (SELECT big AS t FROM types_b UNION ALL SELECT repeat('long', 3000) || (i % 7) FROM generate_series(1, 50) AS i) AS q GROUP BY t$$);
-- Values past a quarter of the dictionary's block of 64 kB are copies of their own.
SELECT types_same($$SELECT length(t), md5(t), count(*) FROM (SELECT repeat(v, 5000) AS t FROM types_b UNION ALL SELECT v FROM types_b) AS q GROUP BY t$$);
SELECT types_same($$SELECT length(t), md5(t) FROM (SELECT big AS t FROM types_b INTERSECT ALL SELECT repeat('long', 3000) || (i % 3) FROM generate_series(1, 700) AS i) AS q$$);
SELECT types_same($$SELECT md5(big) FROM (SELECT big FROM types_b EXCEPT ALL SELECT repeat('long', 3000) || (i % 3) FROM generate_series(1, 700) AS i) AS q$$);
CREATE COLLATION types_nd (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
SELECT types_same($$SELECT lower(t), count(*) FROM (SELECT (CASE WHEN id % 2 = 0 THEN upper(v) ELSE v END) COLLATE types_nd AS t FROM types_b) AS q GROUP BY t$$);
SELECT count(*) FROM (SELECT (CASE WHEN id % 2 = 0 THEN upper(v) ELSE v END) COLLATE types_nd AS t FROM types_b GROUP BY 1) AS q;
SELECT types_same($$SELECT lower(rtrim(t)), count(*) FROM (SELECT (CASE WHEN id % 2 = 0 THEN upper(cb) ELSE cb END)::bpchar COLLATE types_nd AS t FROM types_b) AS q GROUP BY t$$);
SELECT count(*) FROM (SELECT (CASE WHEN id % 2 = 0 THEN upper(cb) ELSE cb END)::bpchar COLLATE types_nd AS t FROM types_b GROUP BY 1) AS q;
DROP COLLATION types_nd;
DROP TABLE types_b;
-- Past hash_mem the rows spill with their values, by the values' hashes,
-- and each partition numbers its values anew.
SET work_mem = '64kB';
SET enable_sort = off;
SELECT types_same($$SELECT count(*), sum(c), max(m) FROM (SELECT long, t, count(*) AS c, max(id) AS m FROM types_g GROUP BY long, t) AS q$$);
SELECT types_same($$SELECT t, n, count(*) FROM types_g GROUP BY t, n$$);
RESET enable_sort;
RESET work_mem;
-- Rescan numbers the values anew.
SELECT types_same($$SELECT x, (SELECT count(*) FROM (SELECT t FROM types_g WHERE w = x GROUP BY t) AS q) FROM generate_series(0, 3) AS x$$);

-- Sorts by keys a word does not hold: the kernels order the keys up to
-- the first such one, whose word is its abbreviated key (numeric, text
-- under "C", uuid), and the rows whose words are equal are ordered by the
-- type's comparison; numeric NaN and infinities, 1.0 and 1.00 equal,
-- text with long common prefixes, two such keys, float8 after an integer.
CREATE TABLE types_s AS
SELECT id, t, long, w,
       CASE WHEN id % 97 = 0 THEN 'NaN'::numeric WHEN id % 89 = 0 THEN 'Infinity'::numeric
            WHEN id % 83 = 0 THEN '-Infinity'::numeric ELSE n END AS n,
       one, md5((id % 700)::text)::uuid AS u,
       CASE WHEN id % 31 = 0 THEN NULL WHEN id % 37 = 0 THEN 'NaN'::float8
            WHEN id % 41 = 0 THEN '-0'::float8 ELSE (id % 90) / 7.0 END AS f
FROM types_g;
ANALYZE types_s;
EXPLAIN (COSTS OFF) SELECT id, n FROM types_s ORDER BY n, id;
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n, id$$);
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n DESC NULLS LAST, id$$);
SELECT types_order($$SELECT id, one FROM types_s ORDER BY one, id DESC$$);
EXPLAIN (COSTS OFF) SELECT id, t FROM types_s ORDER BY t COLLATE "C" DESC, id;
SELECT types_order($$SELECT id, t FROM types_s ORDER BY t COLLATE "C", id$$);
SELECT types_order($$SELECT id, t FROM types_s ORDER BY t COLLATE "C" DESC NULLS FIRST, id$$);
SELECT types_order($$SELECT id, long FROM types_s ORDER BY long COLLATE "C", id DESC$$);
SELECT types_order($$SELECT id, n, t FROM types_s ORDER BY n, t COLLATE "C" DESC, id$$);
SELECT types_order($$SELECT id, u FROM types_s ORDER BY u DESC, id$$);
SELECT types_order($$SELECT id, w, t FROM types_s ORDER BY w, t, id$$);
SELECT types_order($$SELECT id, w, f FROM types_s ORDER BY w DESC, f NULLS FIRST, id$$);
SELECT types_order($$SELECT id, upper(t) FROM types_s ORDER BY upper(t) COLLATE "C", n, id$$);
CREATE FUNCTION types_sort_method(query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query
    LOOP
        IF line ~ 'TessSort|Sort Method|Rebuilt' THEN
            RETURN NEXT regexp_replace(line, '\d+', 'N', 'g');
        END IF;
    END LOOP;
END
$$;
-- A first key without an abbreviated key (float8; text under a collation
-- of libc too): every row one group, which the comparison orders, NaN
-- last, -0 equal to 0, NULLs at their place. varchar by text's family.
EXPLAIN (COSTS OFF) SELECT id, f FROM types_s ORDER BY f, id;
SELECT types_order($$SELECT id, f FROM types_s ORDER BY f, id$$);
SELECT types_order($$SELECT id, f FROM types_s ORDER BY f DESC NULLS LAST, id LIMIT 30$$);
SELECT types_order($$SELECT id, f, n FROM types_s ORDER BY f NULLS FIRST, n DESC, id LIMIT 200$$);
EXPLAIN (COSTS OFF) SELECT id FROM types_s ORDER BY t::varchar COLLATE "C", id;
SELECT types_order($$SELECT id, t::varchar FROM types_s ORDER BY t::varchar COLLATE "C" DESC, id$$);
-- Top-N: a heap in C by the items' words and then the comparisons; rows
-- whose words equal the worst's are compared by value (1.0 and 1.00, text
-- with a common prefix of 45 bytes), a bound past the rows, an offset,
-- keys in the reverse of the rows' order, rebuilt past 65536 records.
EXPLAIN (COSTS OFF) SELECT id, n FROM types_s ORDER BY n, id LIMIT 5;
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n, id LIMIT 5$$);
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n DESC NULLS LAST, id LIMIT 40$$);
SELECT types_order($$SELECT id, one FROM types_s ORDER BY one, id DESC LIMIT 3$$);
SELECT types_order($$SELECT id, long FROM types_s ORDER BY long COLLATE "C" DESC, id LIMIT 25$$);
SELECT types_order($$SELECT id, n, t FROM types_s ORDER BY n, t COLLATE "C" DESC, id LIMIT 30 OFFSET 7$$);
SELECT types_order($$SELECT id, w, t FROM types_s ORDER BY w, t, id LIMIT 100$$);
SELECT types_order($$SELECT id, u FROM types_s ORDER BY u, id LIMIT 6000$$);
SELECT types_order($$SELECT id FROM types_s ORDER BY t COLLATE "C" NULLS FIRST, id LIMIT 0$$);
SELECT types_order($$SELECT i, s FROM (SELECT i, (-i)::numeric AS s FROM generate_series(1, 200000) AS i) AS q ORDER BY s, i LIMIT 10$$);
SELECT types_sort_method($$SELECT i, s FROM (SELECT i, (-i)::numeric AS s FROM generate_series(1, 200000) AS i) AS q ORDER BY s, i LIMIT 10$$);
-- The five best rows come first and outlive every rebuild.
SELECT types_order($$SELECT i, s FROM (SELECT i, CASE WHEN i <= 5 THEN -1000000 - i ELSE -i END::numeric AS s FROM generate_series(1, 200000) AS i) AS q ORDER BY s, i LIMIT 10$$);
-- Past work_mem: runs on disk, merged in C by the words and the comparisons.
SET work_mem = '64kB';
SELECT types_sort_method($$SELECT id, long, n FROM types_s ORDER BY long COLLATE "C", n DESC, id$$);
-- The order of a type's abbreviated keys, which the node knows by the
-- core's comparator: a core that renamed its comparators would show none
-- here and sort slower, unseen otherwise. float8 has none; text under C
-- orders by its bytes, by the kernels' words; long text of a common
-- prefix under an ICU collation gives them up.
CREATE FUNCTION types_abbrev(query text) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query
    LOOP
        IF line ~ 'Abbreviated Keys: ' THEN
            RETURN substring(line FROM 'Abbreviated Keys: (.*)$');
        END IF;
    END LOOP;
    RETURN NULL;
END
$$;
SELECT types_abbrev($$SELECT id, n FROM types_s ORDER BY n, id$$) AS numeric_keys,
       types_abbrev($$SELECT id, u FROM types_s ORDER BY u, id$$) AS uuid_keys,
       types_abbrev($$SELECT id, t FROM types_s ORDER BY t COLLATE "C", id$$) AS text_keys,
       types_abbrev($$SELECT id, long FROM types_s ORDER BY long COLLATE "C", id$$) AS long_text_keys,
       types_abbrev($$SELECT id, long FROM types_s ORDER BY long COLLATE "und-x-icu", id$$) AS icu_long_keys,
       types_abbrev($$SELECT id, f FROM types_s ORDER BY f, id$$) AS float8_keys,
       types_abbrev($$SELECT id FROM types_s ORDER BY id$$) AS int_keys;
DROP FUNCTION types_abbrev(text);
SELECT types_order($$SELECT id, long, n FROM types_s ORDER BY long COLLATE "C", n DESC, id$$);
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n NULLS FIRST, id$$);
SELECT types_order($$SELECT id, w, t FROM types_s ORDER BY w, t, id$$);
-- A scrollable cursor over one run read by blocks.
BEGIN;
DECLARE c SCROLL CURSOR FOR SELECT id, n FROM types_s ORDER BY n DESC, id;
FETCH ABSOLUTE 2500 FROM c;
FETCH BACKWARD 2 FROM c;
FETCH LAST FROM c;
FETCH FIRST FROM c;
CLOSE c;
COMMIT;
RESET work_mem;
-- Rescan with a new parameter sorts anew; workers sort their shares and
-- TessGatherMerge merges them by their words and the comparisons, the
-- leader's share among them, a bound reaching the workers.
SELECT types_order($$SELECT x, (SELECT string_agg(id::text, ',') FROM (SELECT id FROM types_s WHERE w = x ORDER BY n DESC, id) AS q) FROM generate_series(0, 3) AS x$$);
SET parallel_setup_cost = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET max_parallel_workers_per_gather = 2;
EXPLAIN (COSTS OFF) SELECT id, n FROM types_s ORDER BY n, id;
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n, id$$);
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n DESC NULLS LAST, id$$);
SELECT types_order($$SELECT id, one FROM types_s ORDER BY one, id DESC$$);
SELECT types_order($$SELECT id, long FROM types_s ORDER BY long COLLATE "C", id$$);
SELECT types_order($$SELECT id, n, t FROM types_s ORDER BY n, t COLLATE "C" DESC, id$$);
SELECT types_order($$SELECT id, w, t FROM types_s ORDER BY w, t, id$$);
EXPLAIN (COSTS OFF) SELECT id, long FROM types_s ORDER BY long COLLATE "C" DESC, id LIMIT 20;
SELECT types_order($$SELECT id, long FROM types_s ORDER BY long COLLATE "C" DESC, id LIMIT 20$$);
SELECT types_order($$SELECT id, u FROM types_s ORDER BY u, id LIMIT 700$$);
-- A first key without an abbreviated key: the merge by the comparison.
EXPLAIN (COSTS OFF) SELECT id, f FROM types_s ORDER BY f DESC, id;
SELECT types_order($$SELECT id, f FROM types_s ORDER BY f DESC, id$$);
-- Two workers' shares of 200000 rows with equal words: numeric of 1000
-- values, text whose abbreviated keys share a prefix of 21 bytes.
CREATE TABLE types_p AS
SELECT i AS id, ((i % 1000) * 1.5)::numeric AS n, 'k' || repeat('x', 20) || (i % 777) AS t
FROM generate_series(1, 200000) AS i;
ANALYZE types_p;
SET parallel_leader_participation = off;
SELECT types_order($$SELECT id, n FROM types_p ORDER BY n, id$$);
SELECT types_order($$SELECT id, t FROM types_p ORDER BY t COLLATE "C" DESC, id$$);
SELECT types_order($$SELECT id, t, n FROM types_p ORDER BY t COLLATE "C", n DESC, id LIMIT 50$$);
SELECT types_order($$SELECT id, n FROM types_s ORDER BY n, id$$);
RESET parallel_leader_participation;
DROP TABLE types_p;
SET work_mem = '64kB';
SELECT types_order($$SELECT id, long, n FROM types_s ORDER BY long COLLATE "C", n DESC, id$$);
RESET work_mem;
RESET parallel_setup_cost;
RESET tessera.scan_parallel_setup_cost;
RESET tessera.scan_worker_page_cost;
RESET parallel_tuple_cost;
RESET min_parallel_table_scan_size;
SET max_parallel_workers_per_gather = 0;
DROP TABLE types_s;
DROP FUNCTION types_sort_method(text);

-- Hash joins by keys a word does not hold: the table keeps the 64-bit hash
-- of the value, and the equality stays a join clause that decides the
-- pair; with a word key, every kind of join, NULL keys that never match,
-- numeric 1.0 equal to 1.00, a case-insensitive collation.
CREATE COLLATION types_ci (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
CREATE TABLE types_h AS
SELECT i AS id,
       (CASE WHEN i % 2 = 0 THEN upper('k' || (i % 45)) ELSE 'k' || (i % 45) END) COLLATE types_ci AS c,
       CASE WHEN i % 9 = 0 THEN NULL ELSE 'k' || (i % 45) END AS t,
       CASE WHEN i % 11 = 0 THEN NULL ELSE ((i % 35) * 1.5)::numeric END AS n,
       1.00::numeric AS one, i % 7 AS w
FROM generate_series(1, 400) AS i;
ANALYZE types_h;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_g JOIN types_h ON types_g.t = types_h.t;
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.t = types_h.t$$);
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.n = types_h.n$$);
SELECT types_same($$SELECT count(*) FROM types_g JOIN types_h ON types_g.one = types_h.one AND types_g.w = types_h.w$$);
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.t = types_h.t AND types_g.w = types_h.w AND types_g.n = types_h.n$$);
SELECT types_same($$SELECT types_g.id, types_h.id FROM types_g LEFT JOIN types_h ON types_g.t = types_h.t AND types_g.w = types_h.w WHERE types_g.id < 300$$);
SELECT types_same($$SELECT types_g.id, types_h.id FROM types_g RIGHT JOIN types_h ON types_g.t = types_h.t AND types_g.w = types_h.w WHERE types_h.id < 100$$);
SELECT types_same($$SELECT count(*), count(types_g.id), count(types_h.id) FROM types_g FULL JOIN types_h ON types_g.n = types_h.n AND types_g.w = types_h.w$$);
SELECT types_same($$SELECT count(*) FROM types_g WHERE EXISTS (SELECT FROM types_h WHERE types_h.t = types_g.t AND types_h.w = types_g.w)$$);
SELECT types_same($$SELECT count(*) FROM types_g WHERE NOT EXISTS (SELECT FROM types_h WHERE types_h.t = types_g.t AND types_h.w = types_g.w)$$);
SELECT types_same($$SELECT count(*) FROM types_g JOIN types_h ON upper(types_g.t) = upper(types_h.t)$$);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_h AS a JOIN types_h AS b ON a.c = b.c;
SELECT types_same($$SELECT count(*) FROM types_h AS a JOIN types_h AS b ON a.c = b.c$$);
-- A column under a binary coercion is the column: varchar compared as
-- text, with varchar and with text; a domain over int4 as a word.
CREATE DOMAIN types_pos AS int CHECK (VALUE >= 0);
CREATE TABLE types_v AS SELECT id, t::varchar(10) AS v, w::types_pos AS p FROM types_h;
ANALYZE types_v;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_v AS a JOIN types_v AS b ON a.v = b.v;
SELECT types_same($$SELECT count(*), sum(b.id) FROM types_v AS a JOIN types_v AS b ON a.v = b.v$$);
SELECT types_same($$SELECT count(*), sum(types_g.id) FROM types_g JOIN types_v ON types_g.t = types_v.v$$);
SELECT types_same($$SELECT count(*), sum(types_g.id) FROM types_g JOIN types_v ON types_g.w = types_v.p$$);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_g JOIN types_v ON types_g.w = types_v.p;
DROP TABLE types_v;
DROP DOMAIN types_pos;
-- No Bloom filter below: the scan has the values, not their hashes.
SET tessera.join_bloom_ratio = 1;
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.t = types_h.t WHERE types_g.long LIKE '%1%'$$);
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.w = types_h.w AND types_g.t = types_h.t WHERE types_g.long LIKE '%1%'$$);
RESET tessera.join_bloom_ratio;
-- Workers build one shared table of hashes.
SET parallel_setup_cost = 0;
SET tessera.scan_parallel_setup_cost = 0;
SET tessera.scan_worker_page_cost = 0;
SET parallel_tuple_cost = 0;
SET min_parallel_table_scan_size = 0;
SET max_parallel_workers_per_gather = 2;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_g JOIN types_h ON types_g.t = types_h.t AND types_g.w = types_h.w;
SELECT types_same($$SELECT count(*), sum(types_h.id) FROM types_g JOIN types_h ON types_g.t = types_h.t AND types_g.w = types_h.w$$);
SELECT types_same($$SELECT count(*), count(types_h.id) FROM types_g LEFT JOIN types_h ON types_g.n = types_h.n$$);
RESET parallel_setup_cost;
RESET tessera.scan_parallel_setup_cost;
RESET tessera.scan_worker_page_cost;
RESET parallel_tuple_cost;
RESET min_parallel_table_scan_size;
SET max_parallel_workers_per_gather = 0;
-- Past hash_mem both sides spill with the hashes as keys.
SET work_mem = '64kB';
SELECT types_same($$SELECT count(*), sum(b.id) FROM types_g AS a JOIN types_g AS b ON a.long = b.long AND a.t = b.t$$);
SELECT types_same($$SELECT count(*), count(b.id) FROM types_g AS a LEFT JOIN types_g AS b ON a.long = b.long AND a.w = b.w$$);
RESET work_mem;
DROP TABLE types_g, types_h;

-- Equal values of other forms: numeric 1.0, 1.00 and 1.000, float8 -0
-- and 0, text of either case under a case-insensitive collation. A group
-- of several keys goes out in its first row's form, as the core's hashed
-- grouping puts it out, though its value's number keeps the first form of
-- the whole input; a single key's group is its value's.
CREATE TABLE types_v AS
SELECT i AS id, i % 7 AS w,
       CASE i % 3 WHEN 0 THEN 1.0 WHEN 1 THEN 1.00 ELSE 1.000 END::numeric AS n,
       CASE WHEN i % 4 < 2 THEN '-0'::float8 ELSE 0::float8 END AS f,
       (CASE WHEN i % 5 < 2 THEN 'K' ELSE 'k' END || i % 2) COLLATE types_ci AS c
FROM generate_series(1, 3000) AS i;
ANALYZE types_v;
SET enable_sort = off;
EXPLAIN (COSTS OFF) SELECT w, n, count(*) FROM types_v GROUP BY w, n;
SELECT types_same($$SELECT w, n, count(*) FROM types_v GROUP BY w, n$$);
SELECT types_same($$SELECT w, f, count(*) FROM types_v GROUP BY w, f$$);
SELECT types_same($$SELECT w, c, count(*) FROM types_v GROUP BY w, c$$);
SELECT types_same($$SELECT DISTINCT n, f, c FROM types_v$$);
SELECT types_same($$SELECT n, count(*) FROM types_v GROUP BY n$$);
SELECT types_same($$SELECT w, n, f FROM types_v INTERSECT SELECT w, n, f FROM types_v WHERE id > 1000$$);
-- Past hash_mem: a partition's groups by a dictionary of its own.
SET work_mem = '64kB';
SELECT types_same($$SELECT id % 500, n, count(*) FROM types_v GROUP BY 1, 2$$);
RESET work_mem;
RESET enable_sort;
DROP TABLE types_v;
DROP COLLATION types_ci;

-- Keys of time and money in a word: int8 values, of the microseconds of a
-- day and of cents, equal exactly when their words are. A grouping,
-- DISTINCT, UNION and a join by time, a grouping by money, a sort by
-- each; their comparisons, IN lists and extremes run in batches as an
-- int8's. The edges of the ranges, both signs of money, NULL.
CREATE TABLE types_k AS
SELECT i AS id,
       CASE WHEN i % 17 = 0 THEN NULL WHEN i = 1 THEN time '00:00' WHEN i = 2 THEN time '24:00'
            ELSE time '08:00' + (i % 50) * interval '1 minute' END AS tm,
       CASE WHEN i % 19 = 0 THEN NULL WHEN i = 3 THEN '-92233720368547758.08'::money
            WHEN i = 4 THEN '92233720368547758.07'::money ELSE (i % 40 - 20)::money END AS mo,
       (i % 30)::float4 AS f4, (i % 30)::float8 AS f8, (i % 8)::bit(3)::varbit AS vb
FROM generate_series(1, 2000) AS i;
ANALYZE types_k;
EXPLAIN (COSTS OFF) SELECT tm, count(*) FROM types_k GROUP BY tm;
SELECT types_same($$SELECT tm, count(*) FROM types_k GROUP BY tm$$);
-- The join keeps no filter of the equality: equal words are equal times.
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k AS a JOIN types_k AS b ON a.tm = b.tm;
SELECT types_same($$SELECT count(*) FROM types_k AS a JOIN types_k AS b ON a.tm = b.tm$$);
SELECT types_same($$SELECT a.id, b.id FROM types_k AS a LEFT JOIN types_k AS b ON a.tm = b.tm AND b.id < 5 WHERE a.id < 60$$);
-- A grouping by money, which the core can only sort, is the node's.
EXPLAIN (COSTS OFF) SELECT mo, count(*) FROM types_k GROUP BY mo;
SELECT types_same($$SELECT mo, count(*), min(tm), max(tm) FROM types_k GROUP BY mo$$);
EXPLAIN (COSTS OFF) SELECT DISTINCT tm FROM types_k;
SELECT types_same($$SELECT DISTINCT tm FROM types_k$$);
SELECT explain_neutral($$SELECT tm FROM types_k WHERE id < 100 UNION SELECT tm FROM types_k WHERE id > 1900$$, 'COSTS OFF');
SELECT types_same($$SELECT tm FROM types_k WHERE id < 100 UNION SELECT tm FROM types_k WHERE id > 1900$$);
SELECT types_same($$SELECT count(DISTINCT tm), count(DISTINCT mo) FROM types_k$$);
EXPLAIN (COSTS OFF) SELECT id, tm FROM types_k ORDER BY tm DESC NULLS LAST, id;
SELECT types_order($$SELECT id, tm FROM types_k ORDER BY tm DESC NULLS LAST, id$$);
SELECT types_order($$SELECT id, mo FROM types_k ORDER BY mo, id$$);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k WHERE tm < '12:00' AND mo > '0'::money;
SELECT types_same($$SELECT count(*), sum(id) FROM types_k WHERE tm >= '08:10' AND tm <> '08:20' OR tm = '24:00'$$);
SELECT types_same($$SELECT count(*), sum(id) FROM types_k WHERE mo <= '-5'::money OR mo > '92233720368547758.00'::money$$);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k WHERE tm IN ('08:01', '08:02', '00:00') AND mo NOT IN ('1', '-2');
SELECT types_same($$SELECT count(*) FROM types_k WHERE tm IN ('08:01', '08:02', '00:00', '24:00')$$);
SELECT types_same($$SELECT count(*) FROM types_k WHERE mo NOT IN ('1', '-2', '92233720368547758.07')$$);
SELECT types_same($$SELECT count(*) FROM types_k WHERE tm <> ALL ('{}'::time[]) AND NOT (mo = ANY ('{}'::money[]))$$);
-- The extremes by the kernels of int8: a call a batch and aggregate.
CREATE FUNCTION types_kernels(query text) RETURNS SETOF text
LANGUAGE plpgsql AS $$
DECLARE
    line text;
BEGIN
    FOR line IN EXECUTE 'EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF, BUFFERS OFF) ' || query LOOP
        IF line ~ 'Custom Scan|Kernel Calls' THEN
            RETURN NEXT btrim(line);
        END IF;
    END LOOP;
END $$;
SELECT types_kernels($$SELECT min(tm), max(tm), min(mo), max(mo) FROM types_k$$);
DROP FUNCTION types_kernels(text);
SELECT types_same($$SELECT min(tm), max(tm), min(mo), max(mo) FROM types_k$$);
SELECT types_same($$SELECT id % 7, min(tm), max(tm), min(mo), max(mo) FROM types_k GROUP BY 1$$);

-- Keys left to the core: a grouping and a join by bit varying, which has
-- no hash function; a join by money, whose equality PostgreSQL does not
-- let a hash join use; DISTINCT and INTERSECT of money, which the core
-- can only sort, where the node offers its plan beside the core's hashed
-- one alone; and a join by the equality of two types other than the
-- integers, float4 with float8.
EXPLAIN (COSTS OFF) SELECT vb, count(*) FROM types_k GROUP BY vb;
SET enable_material = off;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k AS a JOIN types_k AS b ON a.vb = b.vb;
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k AS a JOIN types_k AS b ON a.mo = b.mo;
RESET enable_material;
EXPLAIN (COSTS OFF) SELECT DISTINCT mo FROM types_k;
SELECT explain_neutral($$SELECT mo FROM types_k INTERSECT SELECT mo FROM types_k WHERE id < 100$$, 'COSTS OFF');
SELECT types_same($$SELECT mo FROM types_k INTERSECT SELECT mo FROM types_k WHERE id < 100$$);
EXPLAIN (COSTS OFF) SELECT count(*) FROM types_k AS a JOIN types_k AS b ON a.f4 = b.f8;
DROP TABLE types_k;

-- The settings tessera.regexp_compile_rows and
-- tessera.regexp_call_budget of a role, read by a new session once it
-- loads the modules: the nodes' module defines the settings and keeps
-- the values given before.
\set types_user :USER
CREATE ROLE regress_tessera_regexp SUPERUSER LOGIN;
ALTER ROLE regress_tessera_regexp SET tessera.regexp_compile_rows = 5;
ALTER ROLE regress_tessera_regexp SET tessera.regexp_call_budget = 5;
\c - regress_tessera_regexp
LOAD 'tessera';
LOAD 'tessera_nodes';
SHOW tessera.regexp_compile_rows;
SHOW tessera.regexp_call_budget;
\c - :types_user
DROP ROLE regress_tessera_regexp;

DROP FUNCTION types_order(text);
DROP FUNCTION types_same(text);
DROP TABLE types_f, types_d;
DROP FUNCTION explain_neutral(text, text), core_neutral(text);
DROP EXTENSION tessera;
