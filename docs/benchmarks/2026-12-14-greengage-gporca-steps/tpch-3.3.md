# Queries derived from TPC-H, run 8qd4KX

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; 7d7ad4ce8f0d at 2026-12-14 16:41:01.50789+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 837.6 | 244.0 | 0.291 | 0.287–0.295 |
| Q02 minimum cost supplier | same | 2 | 0 % | 60.8 | 55.4 | 0.912 | 0.898–0.939 |
| Q03 shipping priority | same | 2 | 0 % | 163.7 | 157.2 | 0.961 | 0.935–0.978 |
| Q04 order priority checking | same | 8 | 80 % | 226.8 | 71.1 | 0.314 | 0.310–0.319 |
| Q05 local supplier volume | same | 4 | 0 % | 157.9 | 157.7 | 0.999 | 0.857–1.074 |
| Q06 forecasting revenue change | same | 5 | 100 % | 89.9 | 59.8 | 0.666 | 0.615–0.680 |
| Q07 volume shipping | same | 5 | 0 % | 151.6 | 148.8 | 0.981 | 0.966–1.020 |
| Q08 national market share | same | 5 | 0 % | 169.3 | 169.2 | 0.999 | 0.971–1.023 |
| Q09 product type profit measure | same | 5 | 0 % | 327.2 | 321.6 | 0.983 | 0.970–1.006 |
| Q10 returned item reporting | same | 2 | 0 % | 158.9 | 167.7 | 1.055 | 1.024–1.068 |
| Q11 important stock identification | same | 6 | 0 % | 25.4 | 25.0 | 0.984 | 0.962–1.016 |
| Q12 shipping modes and order priority | same | 5 | 0 % | 149.9 | 149.4 | 0.997 | 0.993–1.025 |
| Q13 customer distribution | same | 5 | 0 % | 189.4 | 125.2 | 0.661 | 0.565–0.686 |
| Q14 promotion effect | same | 4 | 0 % | 106.1 | 104.3 | 0.983 | 0.913–1.175 |
| Q15 top supplier | same | 0 | 0 % | 99.0 | 97.9 | 0.989 | 0.961–1.019 |
| Q16 parts/supplier relationship | same | 4 | 0 % | 45.7 | 44.3 | 0.971 | 0.940–1.002 |
| Q17 small-quantity-order revenue | same | 8 | 49 % | 646.2 | 236.2 | 0.366 | 0.361–0.379 |
| Q18 large volume customer | same | 5 | 44 % | 448.5 | 260.8 | 0.581 | 0.574–0.589 |
| Q19 discounted revenue | same | 4 | 0 % | 139.5 | 138.2 | 0.991 | 0.975–1.041 |
| Q20 potential part promotion | same | 2 | 0 % | 196.8 | 180.1 | 0.915 | 0.865–0.958 |
| Q21 suppliers who kept orders waiting | same | 2 | 0 % | 441.4 | 435.0 | 0.985 | 0.937–1.019 |
| Q22 global sales opportunity | same | 8 | 8 % | 65.0 | 65.3 | 1.004 | 0.739–1.170 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.794 over 22 queries, 0.786 over the 21 with Tessera nodes
- sum of the medians: off 4.90 s, on 3.41 s
- beyond 3 %: 9 faster, 1 slower; 12 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
