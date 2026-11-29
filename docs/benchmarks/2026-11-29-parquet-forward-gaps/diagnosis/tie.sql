SET search_path = fdw; SET tessera.enable = on; SET max_parallel_workers_per_gather = 0; SET work_mem = '2GB';
SET enable_sort = on;
\echo ==== K sort on: SearchPhrase, COUNT(*)
EXPLAIN SELECT SearchPhrase, COUNT(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = off;
\echo ==== K sort off: SearchPhrase, COUNT(*)
EXPLAIN SELECT SearchPhrase, COUNT(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = on;
\echo ==== L sort on: SearchPhrase, MIN(URL), COUNT(*)
EXPLAIN SELECT SearchPhrase, MIN(URL), COUNT(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = off;
\echo ==== L sort off: SearchPhrase, MIN(URL), COUNT(*)
EXPLAIN SELECT SearchPhrase, MIN(URL), COUNT(*) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = on;
\echo ==== M sort on: SearchPhrase, COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, COUNT(DISTINCT UserID) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = off;
\echo ==== M sort off: SearchPhrase, COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, COUNT(DISTINCT UserID) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = on;
\echo ==== N sort on: SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = off;
\echo ==== N sort off: SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID) FROM hits WHERE Title LIKE '%Google%' AND URL NOT LIKE '%.google.%' AND SearchPhrase <> '' GROUP BY SearchPhrase;
SET enable_sort = off;
\echo ==== P sort off, no LIKE: SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, MIN(URL), MIN(Title), COUNT(*), COUNT(DISTINCT UserID) FROM hits WHERE SearchPhrase <> '' GROUP BY SearchPhrase;
\echo ==== Q sort off, no LIKE: SearchPhrase, MIN(URL), COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, MIN(URL), COUNT(DISTINCT UserID) FROM hits WHERE SearchPhrase <> '' GROUP BY SearchPhrase;
\echo ==== R sort off, no LIKE: SearchPhrase, COUNT(DISTINCT UserID)
EXPLAIN SELECT SearchPhrase, COUNT(DISTINCT UserID) FROM hits WHERE SearchPhrase <> '' GROUP BY SearchPhrase;
