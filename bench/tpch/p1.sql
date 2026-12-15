-- P1, a query of tessera-tpch's own over the tables of --partitioned:
-- lineitem joined to the table of days by its partition key, the days
-- choosing none of lineitem's months: the days of 1991, which the table of
-- days holds and no partition does.
SELECT d_month, count(*) AS lines,
       sum(l_extendedprice * (1 - l_discount)) AS revenue
FROM lineitem JOIN tpch_days ON l_shipdate = d_date
WHERE d_year = 1991
GROUP BY d_month
ORDER BY d_month;
