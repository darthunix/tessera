-- For each later clause column of ClickBench's Q22, in the order of the
-- table's columns, the selection the columns before it leave, by group:
-- the groups with a row left, the rows left, the runs (selected and
-- passed over), the rows of the groups, the rows of the windows of 1024
-- rows that hold a row left, and how many groups each rule of the pass
-- sends to a reader of every row: way C's, the group's rows against 32
-- a run, and way E's, the windows' rows against 32 a run.
SELECT * FROM duckdb.query($$
WITH gr AS (SELECT DISTINCT row_group_id, row_group_num_rows AS n FROM parquet_metadata('tessera-duckdb/target/clickbench-one/hits.parquet')),
gs AS (SELECT row_group_id AS g, sum(n) OVER (ORDER BY row_group_id) - n AS s FROM gr),
t0 AS (SELECT file_row_number AS r, (coalesce(URL LIKE '%google%', false)) AS p1, (coalesce(URL LIKE '%google%', false) AND coalesce(SearchPhrase <> '', false)) AS p2 FROM read_parquet('tessera-duckdb/target/clickbench-one/hits.parquet', file_row_number = true, binary_as_string = true)),
t AS (SELECT gs.g, (t0.r - gs.s) // 1024 AS win, t0.* FROM t0 ASOF JOIN gs ON t0.r >= gs.s),
u AS (SELECT g, win, p1, (p1 IS DISTINCT FROM lag(p1) OVER (PARTITION BY g ORDER BY r))::int AS c1 FROM t),
w AS (SELECT g, win, count(*) AS wn, bool_or(p1)::int AS l1, sum(p1::int) AS s1, sum(c1) AS c1 FROM u GROUP BY g, win),
v AS (SELECT g, sum(wn) AS n, sum(s1) AS rows1, sum(c1) AS runs1, sum(wn * l1) AS live1 FROM w GROUP BY g)
SELECT 'Q22 searchphrase after 1' AS col1, count(*) FILTER (WHERE rows1 > 0) AS groups1, sum(rows1) AS left1, sum(runs1) FILTER (WHERE rows1 > 0) AS runs1, sum(n) FILTER (WHERE rows1 > 0) AS group_rows1, sum(live1) FILTER (WHERE rows1 > 0) AS window_rows1, count(*) FILTER (WHERE rows1 > 0 AND n < runs1 * 32) AS every_c1, count(*) FILTER (WHERE rows1 > 0 AND live1 < runs1 * 32) AS every_e1 FROM v $$);
