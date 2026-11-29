SET search_path = fdw; SET tessera.enable = on; SET max_parallel_workers_per_gather = 0; SET work_mem = '2GB';
\echo ==== TUS: Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> ''
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '';
\echo ==== TS: Title LIKE '%Google%' AND SearchPhrase <> ''
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%' AND SearchPhrase <> '';
\echo ==== Q23
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT SearchPhrase, MIN(URL), MIN(Title), COUNT(*) AS c, COUNT(DISTINCT UserID) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase ORDER BY c DESC LIMIT 10;
