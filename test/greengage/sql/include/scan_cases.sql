-- The cases of the suite scan over the table :t: each query with
-- Tessera off, then on, the same digest of its rows, and the plan, run
-- when :run is true, so that a node that does not run says so.

-- Clauses the filter evaluates in batches: integers, a bigint, a date,
-- a numeric.
\set q 'SELECT count(*), sum(v), sum(n), sum(hashtext(s::text)::bigint) FROM (SELECT * FROM ' :t ' WHERE k BETWEEN 700 AND 25000 AND v % 1000 > 100 AND d >= date ''2020-03-01'' AND g <> 42 AND n > 1e33) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => :run) ORDER BY n;

-- Text in every form, row by row: a prefix, a range, a length, NULLs.
\set q 'SELECT count(*), count(t), sum(octet_length(t)), sum(hashtext(s::text)::bigint) FROM (SELECT * FROM ' :t ' WHERE t LIKE ''x1%'' OR t COLLATE "C" BETWEEN ''y'' AND ''z'' OR octet_length(t) > 9000 OR t IS NULL) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => :run) ORDER BY n;

-- A clause the filter evaluates row by row, beside numeric arithmetic
-- in batches.
\set q 'SELECT count(*), sum(n * 3), sum(hashtext(s::text)::bigint) FROM (SELECT * FROM ' :t ' WHERE md5(coalesce(t, ''-'')) COLLATE "C" < ''4'' AND n * 3 > 3e31) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => :run) ORDER BY n;

-- Rows through a Motion: aggregated in one stage, on the coordinator,
-- over the rows of every column a Gather brings, text in every form.
SET gp_enable_multiphase_agg = off;
\set q 'SELECT count(*), count(t), sum(hashtext(t)::bigint), sum(n), sum(v), sum(d - date ''2020-01-01'') FROM ' :t ' WHERE k % 3 = 0'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => :run) ORDER BY n;
RESET gp_enable_multiphase_agg;
