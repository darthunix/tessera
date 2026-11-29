-- For each later clause column of ClickBench's Q40, in the order of the
-- table's columns, the selection the columns before it leave, by group:
-- the groups with a row left, the rows left, the runs (selected and
-- passed over), the rows of the groups, the rows of the windows of 1024
-- rows that hold a row left, and how many groups each rule of the pass
-- sends to a reader of every row: way C's, the group's rows against 32
-- a run, and way E's, the windows' rows against 32 a run.
SELECT * FROM duckdb.query($$
WITH gr AS (SELECT DISTINCT row_group_id, row_group_num_rows AS n FROM parquet_metadata('tessera-duckdb/target/clickbench-one/hits.parquet')),
gs AS (SELECT row_group_id AS g, sum(n) OVER (ORDER BY row_group_id) - n AS s FROM gr),
t0 AS (SELECT file_row_number AS r, (coalesce((DATE '1970-01-01' + EventDate::INTEGER) >= DATE '2013-07-01' AND (DATE '1970-01-01' + EventDate::INTEGER) <= DATE '2013-07-31', false)) AS p1, (coalesce((DATE '1970-01-01' + EventDate::INTEGER) >= DATE '2013-07-01' AND (DATE '1970-01-01' + EventDate::INTEGER) <= DATE '2013-07-31', false) AND coalesce(CounterID = 62, false)) AS p2, (coalesce((DATE '1970-01-01' + EventDate::INTEGER) >= DATE '2013-07-01' AND (DATE '1970-01-01' + EventDate::INTEGER) <= DATE '2013-07-31', false) AND coalesce(CounterID = 62, false) AND coalesce(IsRefresh = 0, false)) AS p3 FROM read_parquet('tessera-duckdb/target/clickbench-one/hits.parquet', file_row_number = true, binary_as_string = true)),
t AS (SELECT gs.g, (t0.r - gs.s) // 1024 AS win, t0.* FROM t0 ASOF JOIN gs ON t0.r >= gs.s),
u AS (SELECT g, win, p1, p2, (p1 IS DISTINCT FROM lag(p1) OVER (PARTITION BY g ORDER BY r))::int AS c1, (p2 IS DISTINCT FROM lag(p2) OVER (PARTITION BY g ORDER BY r))::int AS c2 FROM t),
w AS (SELECT g, win, count(*) AS wn, bool_or(p1)::int AS l1, sum(p1::int) AS s1, sum(c1) AS c1, bool_or(p2)::int AS l2, sum(p2::int) AS s2, sum(c2) AS c2 FROM u GROUP BY g, win),
v AS (SELECT g, sum(wn) AS n, sum(s1) AS rows1, sum(c1) AS runs1, sum(wn * l1) AS live1, sum(s2) AS rows2, sum(c2) AS runs2, sum(wn * l2) AS live2 FROM w GROUP BY g)
SELECT 'Q40 counterid after 1' AS col1, count(*) FILTER (WHERE rows1 > 0) AS groups1, sum(rows1) AS left1, sum(runs1) FILTER (WHERE rows1 > 0) AS runs1, sum(n) FILTER (WHERE rows1 > 0) AS group_rows1, sum(live1) FILTER (WHERE rows1 > 0) AS window_rows1, count(*) FILTER (WHERE rows1 > 0 AND n < runs1 * 32) AS every_c1, count(*) FILTER (WHERE rows1 > 0 AND live1 < runs1 * 32) AS every_e1, 'Q40 isrefresh after 2' AS col2, count(*) FILTER (WHERE rows2 > 0) AS groups2, sum(rows2) AS left2, sum(runs2) FILTER (WHERE rows2 > 0) AS runs2, sum(n) FILTER (WHERE rows2 > 0) AS group_rows2, sum(live2) FILTER (WHERE rows2 > 0) AS window_rows2, count(*) FILTER (WHERE rows2 > 0 AND n < runs2 * 32) AS every_c2, count(*) FILTER (WHERE rows2 > 0 AND live2 < runs2 * 32) AS every_e2 FROM v $$);
