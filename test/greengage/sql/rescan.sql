-- Tessera's nodes read again, on the segments and the coordinator.
-- Greengage runs a correlated subquery as a SubPlan whose clauses with
-- the outer row's parameters stand in a Result over a Materialize, which
-- keeps the rows under it: the nodes above it, TessAgg, TessSort,
-- TessLimit and TessPack, are read again for every outer row with a
-- changed parameter, and must make their rows anew. A nested loop in a
-- SubPlan stops the nodes under it when it ends, and the next outer row
-- starts them again. A nested loop without a Materialize reads its inner
-- Tessera nodes again with no parameter changed, TessPack over an
-- append-optimized table too, which it reads itself, and TessFilter
-- without a clause over it. TessHashJoin in a SubPlan, its outer side's
-- rows changed. Also: a common table
-- expression read twice, a recursive one, and one plan run again for
-- other parameters. Each query runs with Tessera off, then on: the
-- digest of its rows is the same; the plan shows Tessera's nodes and how
-- many times they ran.
SET optimizer = off;
-- Statistics of every row, so that no plan depends on ANALYZE's sample.
SET default_statistics_target = 10000;
\set ECHO none
\i sql/include/helpers.sql
\set ECHO all

-- rs_t: 2000 rows, replicated: a of 100 values with NULLs, b of 7, c
-- text, v. rs_o: 60 outer rows, replicated, so that a query of both runs
-- on one segment, which the plans count the runs of: a with NULLs, and
-- values below 1, below every a of rs_t, which leave a range empty. rs_d: the same
-- rows by k, so that a SubPlan's inner rows come by a Broadcast Motion.
-- rs_td: rs_t's rows by k. rs_ao: rs_t's rows append-optimized,
-- replicated.
CREATE TABLE rs_t (k int, a int, b int, c text, v bigint) DISTRIBUTED REPLICATED;
INSERT INTO rs_t
SELECT i, CASE WHEN i % 13 = 0 THEN NULL ELSE i % 100 END, i % 7, md5(i::text), i * 7919 % 10007
FROM generate_series(1, 2000) i;
CREATE TABLE rs_o (k int, a int, b int) DISTRIBUTED REPLICATED;
INSERT INTO rs_o
SELECT i, CASE WHEN i % 11 = 0 THEN NULL ELSE i * 37 % 100 - 3 END, i % 7
FROM generate_series(1, 60) i;
CREATE TABLE rs_d AS SELECT * FROM rs_o DISTRIBUTED BY (k);
CREATE TABLE rs_td AS SELECT * FROM rs_t DISTRIBUTED BY (k);
CREATE TABLE rs_ao WITH (appendoptimized = true) AS SELECT * FROM rs_t DISTRIBUTED REPLICATED;
ANALYZE rs_t;
ANALYZE rs_o;
ANALYZE rs_d;
ANALYZE rs_td;
ANALYZE rs_ao;

-- An aggregate of the rows in a range below the outer row's a: TessAgg and
-- TessPack read again for each of the 60 outer rows, with a NULL
-- parameter and empty ranges among them. The SubPlans run on the
-- coordinator, which computes the digest of their values.
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT count(*) + coalesce(sum(r.v), 0) FROM rs_t r WHERE r.a > o.a - 20 AND r.a < o.a) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
-- The same with the outer rows on the segments, which run the SubPlans,
-- the inner rows sent to each by a Broadcast Motion.
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT count(*) + coalesce(sum(r.v), 0) FROM rs_t r WHERE r.a > o.a - 20 AND r.a < o.a) AS x FROM rs_d o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- The first row in an order, then the second and third, of the rows
-- below the outer row's a: TessSort sorts anew for each, and TessLimit
-- takes its counts anew. Then a limit from the outer row itself.
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT r.k FROM rs_t r WHERE r.a < o.a ORDER BY r.c DESC, r.k LIMIT 1) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT sum(hashtext(t.k::text)::bigint) FROM (SELECT r.k FROM rs_t r WHERE r.a < o.a ORDER BY r.b, r.k OFFSET 1 LIMIT 2) t) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT sum(t.v) FROM (SELECT r.v FROM rs_t r WHERE r.b = o.b ORDER BY r.v, r.k LIMIT o.k) t) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
-- The parameter's clause above the limit: TessLimit and TessSort read
-- again for every outer row with no parameter changed, their rows the
-- same each time.
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT count(*) + coalesce(sum(g.v), 0) FROM (SELECT r.k, r.v FROM rs_t r ORDER BY r.c, r.k LIMIT 50) g WHERE g.v > o.k * 100) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- A nested loop in a SubPlan, whose outer side is a grouped TessAgg
-- under the parameter's clause: read to its end, the loop stops the
-- nodes under it, and each outer row starts them again with no
-- parameter changed, the groups made anew. The clause keeps a part of
-- the groups that differs from row to row.
SET enable_nestloop = on;
SET enable_hashjoin = off;
SET enable_mergejoin = off;
SET enable_material = off;
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT count(*) + coalesce(sum(r.v + g.n), 0) FROM (SELECT a, max(k) AS m, count(*) AS n FROM rs_t GROUP BY a) g JOIN rs_t r ON r.a = g.a AND r.k < 300 WHERE g.m > 1800 + o.k * 3) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- A nested loop without a Materialize: the inner Tessera nodes read
-- again for every outer row, with no parameter changed.
\set q 'SELECT count(*), sum(hashtext((g.a, g.c, o.k)::text)::bigint) FROM (SELECT a, count(*) AS c FROM rs_t GROUP BY a) g JOIN rs_o o ON g.a < o.a AND o.k <= 40'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
\set q 'SELECT count(*), sum(hashtext((g.a, g.c, o.k)::text)::bigint) FROM (SELECT a, count(*) AS c FROM rs_t GROUP BY a) g JOIN rs_ao o ON g.a < o.a AND o.b <= 2 AND o.k <= 300'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
-- Without clauses of its own: TessFilter without a clause over the pack.
\set q 'SELECT count(*), sum(hashtext((g.a, g.c, o.k)::text)::bigint) FROM (SELECT a, count(*) AS c FROM rs_t GROUP BY a) g JOIN rs_ao o ON g.a < o.a'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;
RESET enable_nestloop;
RESET enable_hashjoin;
RESET enable_mergejoin;
RESET enable_material;

-- TessHashJoin in a SubPlan: the outer side's rows differ from row to
-- row, the inner side's do not.
\set q 'SELECT count(*), sum(hashtext(s::text)::bigint) FROM (SELECT o.k, (SELECT count(*) + coalesce(sum(r.v + d.v), 0) FROM rs_t r JOIN rs_td d ON r.k = d.k WHERE r.a < o.a) AS x FROM rs_o o) s'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- A common table expression read twice: shared, its producer runs once
-- and both readers take its rows; not shared, it is planned twice.
\set q 'WITH c AS (SELECT a, count(*) AS n, sum(v) AS s FROM rs_td GROUP BY a) SELECT count(*), sum(hashtext((x.a, x.n, y.s)::text)::bigint) FROM c x JOIN c y ON x.a = y.a + 1'
SET gp_cte_sharing = on;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
SET gp_cte_sharing = off;
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q') ORDER BY n;
RESET gp_cte_sharing;

-- A recursive query, whose recursive term's SubPlan aggregates anew at
-- every step.
\set q 'WITH RECURSIVE w(n, s) AS (SELECT 1, 0::bigint UNION ALL SELECT w.n + 1, w.s + (SELECT (count(*) + coalesce(sum(r.v), 0))::bigint FROM rs_t r WHERE r.a < w.n * 10) FROM w WHERE w.n < 12) SELECT count(*), sum(hashtext((n, s)::text)::bigint) FROM w'
SET tessera.enable = off;
:q;
SET tessera.enable = on;
:q;
SELECT line FROM tess_plan(:'q', run => true) ORDER BY n;

-- One plan run again for other parameters: a generic plan of an
-- aggregation and of a join, run three times. A cached plan keeps the
-- setting it was planned with: prepared anew after each change.
SET plan_cache_mode = force_generic_plan;
SET tessera.enable = on;
PREPARE rs_agg(int, int) AS SELECT count(*), sum(v), min(c) FROM rs_td WHERE a BETWEEN $1 AND $2;
PREPARE rs_join(int) AS SELECT count(*), sum(hashtext((o.k, r.k)::text)::bigint) FROM rs_d o JOIN rs_t r ON r.a = o.a WHERE r.b = $1;
SELECT line FROM tess_plan('EXECUTE rs_agg(10, 20)') ORDER BY n;
SELECT line FROM tess_plan('EXECUTE rs_join(3)') ORDER BY n;
EXECUTE rs_agg(10, 20);
EXECUTE rs_agg(50, 49);
EXECUTE rs_agg(0, 99);
EXECUTE rs_join(3);
EXECUTE rs_join(0);
EXECUTE rs_join(7);
DEALLOCATE rs_agg;
DEALLOCATE rs_join;
SET tessera.enable = off;
PREPARE rs_agg(int, int) AS SELECT count(*), sum(v), min(c) FROM rs_td WHERE a BETWEEN $1 AND $2;
PREPARE rs_join(int) AS SELECT count(*), sum(hashtext((o.k, r.k)::text)::bigint) FROM rs_d o JOIN rs_t r ON r.a = o.a WHERE r.b = $1;
EXECUTE rs_agg(10, 20);
EXECUTE rs_agg(50, 49);
EXECUTE rs_agg(0, 99);
EXECUTE rs_join(3);
EXECUTE rs_join(0);
EXECUTE rs_join(7);
DEALLOCATE rs_agg;
DEALLOCATE rs_join;
RESET plan_cache_mode;
