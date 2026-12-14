# Queries derived from TPC-H, run XH2meE

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; a691317b8384 at 2026-12-14 16:23:08.488055+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 0 | 0 % | 834.4 | 832.5 | 0.998 | 0.991–1.013 |
| Q02 minimum cost supplier | same | 2 | 0 % | 62.3 | 56.1 | 0.901 | 0.888–0.936 |
| Q03 shipping priority | same | 2 | 0 % | 166.1 | 158.4 | 0.954 | 0.943–0.980 |
| Q04 order priority checking | same | 3 | 80 % | 230.7 | 73.2 | 0.317 | 0.313–0.322 |
| Q05 local supplier volume | same | 0 | 0 % | 165.9 | 166.3 | 1.003 | 0.993–1.039 |
| Q06 forecasting revenue change | same | 0 | 0 % | 93.7 | 94.5 | 1.008 | 0.980–1.038 |
| Q07 volume shipping | same | 0 | 0 % | 156.2 | 155.1 | 0.993 | 0.971–1.013 |
| Q08 national market share | same | 0 | 0 % | 173.7 | 173.4 | 0.998 | 0.979–1.020 |
| Q09 product type profit measure | same | 0 | 0 % | 334.0 | 331.4 | 0.992 | 0.966–1.015 |
| Q10 returned item reporting | same | 2 | 0 % | 163.4 | 164.5 | 1.007 | 0.992–1.039 |
| Q11 important stock identification | same | 2 | 0 % | 25.5 | 24.3 | 0.955 | 0.905–1.056 |
| Q12 shipping modes and order priority | same | 0 | 0 % | 162.4 | 165.9 | 1.022 | 0.965–1.079 |
| Q13 customer distribution | same | 2 | 0 % | 237.0 | 138.6 | 0.585 | 0.567–0.627 |
| Q14 promotion effect | same | 0 | 0 % | 98.3 | 99.4 | 1.011 | 0.974–1.051 |
| Q15 top supplier | same | 0 | 0 % | 111.4 | 107.8 | 0.968 | 0.949–1.000 |
| Q16 parts/supplier relationship | same | 4 | 0 % | 54.6 | 52.1 | 0.956 | 0.931–0.990 |
| Q17 small-quantity-order revenue | same | 0 | 0 % | 1051.4 | 1032.1 | 0.982 | 0.974–1.053 |
| Q18 large volume customer | same | 2 | 44 % | 710.4 | 433.0 | 0.609 | 0.594–0.643 |
| Q19 discounted revenue | same | 0 | 0 % | 221.5 | 221.3 | 0.999 | 0.872–1.166 |
| Q20 potential part promotion | same | 2 | 0 % | 250.0 | 237.3 | 0.949 | 0.939–0.959 |
| Q21 suppliers who kept orders waiting | same | 2 | 0 % | 729.4 | 711.4 | 0.975 | 0.940–1.005 |
| Q22 global sales opportunity | same | 0 | 0 % | 88.0 | 88.0 | 1.000 | 0.992–1.006 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.892 over 22 queries, 0.779 over the 10 with Tessera nodes
- sum of the medians: off 6.12 s, on 5.52 s
- beyond 3 %: 9 faster, 0 slower; 13 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
