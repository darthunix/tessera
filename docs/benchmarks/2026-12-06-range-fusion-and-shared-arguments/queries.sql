\set QUIET on
\pset pager off
SET max_parallel_workers_per_gather = 0;
SET jit = off;
\echo q01
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select l_returnflag, l_linestatus, sum(l_quantity) as sum_qty,
	sum(l_extendedprice) as sum_base_price,
	sum(l_extendedprice * (1 - l_discount)) as sum_disc_price,
	sum(l_extendedprice * (1 - l_discount) * (1 + l_tax)) as sum_charge,
	avg(l_quantity) as avg_qty, avg(l_extendedprice) as avg_price,
	avg(l_discount) as avg_disc, count(*) as count_order
from lineitem
where l_shipdate <= date '1998-12-01' - interval '90' day
group by l_returnflag, l_linestatus
order by l_returnflag, l_linestatus;
\echo q06
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select sum(l_extendedprice * l_discount) as revenue
from lineitem
where l_shipdate >= date '1994-01-01'
	and l_shipdate < date '1994-01-01' + interval '1' year
	and l_discount between 0.06 - 0.01 and 0.06 + 0.01
	and l_quantity < 24;
\echo r1
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem where l_shipdate < date '1995-01-01';
\echo r2
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem
where l_shipdate >= date '1992-01-01' and l_shipdate < date '1995-01-01';
\echo c0
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select sum(l_extendedprice), avg(l_discount) from lineitem
where l_shipdate <= date '1998-12-01' - interval '90' day;
\echo c2
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select sum(l_extendedprice * (1 - l_discount)), avg(l_discount) from lineitem
where l_shipdate <= date '1998-12-01' - interval '90' day;
\echo e1
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem where l_shipdate >= date '1992-01-01';
\echo e2
EXPLAIN (ANALYZE, PMU, TIMING OFF, COSTS OFF)
select count(*) from lineitem
where l_shipdate >= date '1992-01-01'
	and l_shipdate < date '1998-01-01' + interval '1' year;
