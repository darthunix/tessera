SET search_path = fdw; SET tessera.enable = on; SET max_parallel_workers_per_gather = 0; SET work_mem = '2GB';
\echo ==== clauses alone, count(*)
EXPLAIN (ANALYZE, BUFFERS OFF, COSTS OFF) SELECT count(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '';
