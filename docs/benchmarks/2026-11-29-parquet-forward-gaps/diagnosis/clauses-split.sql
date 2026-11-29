SET search_path = fdw; SET tessera.enable = on; SET max_parallel_workers_per_gather = 0; SET work_mem = '2GB';
\echo ==== T: Title LIKE '%Google%'
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%';
\echo ==== U: URL NOT LIKE '%.google.%'
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE URL NOT LIKE '%.google.%';
\echo ==== S: SearchPhrase <> ''
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE SearchPhrase <> '';
\echo ==== TU: Title LIKE '%Google%' AND URL NOT LIKE '%.google.%'
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%';
\echo ==== TS: Title LIKE '%Google%' AND SearchPhrase <> ''
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%' AND SearchPhrase <> '';
\echo ==== UT: URL NOT LIKE '%.google.%' AND Title LIKE '%Google%'
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE URL NOT LIKE '%.google.%' AND Title LIKE '%Google%';
