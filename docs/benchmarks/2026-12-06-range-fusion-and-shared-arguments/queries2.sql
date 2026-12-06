\set QUIET on
\pset pager off
SET max_parallel_workers_per_gather = 0;
SET jit = off;
select count(*) from lineitem;
\echo r4
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem where l_shipdate >= date '1994-01-01';
\echo r3t
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem
where l_shipdate >= date '1994-01-01'
	and l_shipdate < date '1998-01-01' + interval '1' year;
\echo r3
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem
where l_shipdate >= date '1994-01-01' and l_shipdate < date '1999-01-01';
\echo q06
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select sum(l_extendedprice * l_discount) as revenue
from lineitem
where l_shipdate >= date '1994-01-01'
	and l_shipdate < date '1994-01-01' + interval '1' year
	and l_discount between 0.06 - 0.01 and 0.06 + 0.01
	and l_quantity < 24;
