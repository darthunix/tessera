SELECT * FROM duckdb.query($$
WITH gr AS (SELECT DISTINCT row_group_id, row_group_num_rows AS n FROM parquet_metadata('tessera-duckdb/target/clickbench-one/hits.parquet')),
gs AS (SELECT row_group_id AS g, sum(n) OVER (ORDER BY row_group_id) - n AS s FROM gr),
t0 AS (SELECT file_row_number AS r, (coalesce(URL LIKE '%google%', false)) AS p1, (coalesce(URL LIKE '%google%', false) AND coalesce(SearchPhrase <> '', false)) AS p2 FROM read_parquet('tessera-duckdb/target/clickbench-one/hits.parquet', file_row_number = true, binary_as_string = true)),
t AS (SELECT gs.g, t0.* FROM t0 ASOF JOIN gs ON t0.r >= gs.s),
u AS (SELECT g, p1, (p1 IS DISTINCT FROM lag(p1) OVER w)::int AS c1 FROM t WINDOW w AS (PARTITION BY g ORDER BY r)),
v AS (SELECT g, count(*) AS n, sum(p1::int) AS rows1, sum(coalesce(c1,0)) AS ch1 FROM u GROUP BY g)
SELECT 'Q22 searchphrase after 1' AS col1, count(*) FILTER (WHERE rows1 > 0) AS groups1, count(*) FILTER (WHERE rows1 > 0 AND n < ch1 * 32) AS every1, sum(rows1) AS left1, sum(ch1) FILTER (WHERE rows1 > 0) AS runs1 FROM v $$);