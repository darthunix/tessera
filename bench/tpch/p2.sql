-- P2, a query of tessera-tpch's own over the tables of --partitioned:
-- lineitem joined to the table of days by its partition key, the days
-- choosing one month of lineitem's eighty-four.
SELECT d_month, count(*) AS lines,
       sum(l_extendedprice * (1 - l_discount)) AS revenue
FROM lineitem JOIN tpch_days ON l_shipdate = d_date
WHERE d_month = '1995-06'
GROUP BY d_month
ORDER BY d_month;
