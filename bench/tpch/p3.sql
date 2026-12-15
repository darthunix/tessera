-- P3, a query of tessera-tpch's own over the tables of --partitioned:
-- lineitem joined to the table of days by its partition key, the days
-- choosing the twelve months of a year.
SELECT d_month, count(*) AS lines,
       sum(l_extendedprice * (1 - l_discount)) AS revenue
FROM lineitem JOIN tpch_days ON l_shipdate = d_date
WHERE d_year = 1995
GROUP BY d_month
ORDER BY d_month;
