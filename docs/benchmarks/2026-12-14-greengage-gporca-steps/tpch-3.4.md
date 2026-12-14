# Queries derived from TPC-H, run PeB8OL

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; 07a66d033e94 at 2026-12-14 17:10:28.572857+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 827.5 | 244.5 | 0.295 | 0.290–0.297 |
| Q02 minimum cost supplier | same | 5 | 0 % | 61.3 | 55.3 | 0.902 | 0.891–0.928 |
| Q03 shipping priority | same | 4 | 0 % | 163.4 | 155.1 | 0.949 | 0.925–0.970 |
| Q04 order priority checking | same | 8 | 80 % | 225.5 | 71.4 | 0.317 | 0.313–0.318 |
| Q05 local supplier volume | same | 5 | 0 % | 161.5 | 162.2 | 1.004 | 0.989–1.020 |
| Q06 forecasting revenue change | same | 5 | 100 % | 88.5 | 56.5 | 0.638 | 0.600–0.647 |
| Q07 volume shipping | same | 5 | 0 % | 155.8 | 152.8 | 0.981 | 0.927–1.014 |
| Q08 national market share | same | 5 | 0 % | 168.5 | 168.2 | 0.999 | 0.983–1.021 |
| Q09 product type profit measure | same | 5 | 0 % | 325.4 | 321.8 | 0.989 | 0.973–1.004 |
| Q10 returned item reporting | same | 4 | 0 % | 164.6 | 162.4 | 0.987 | 0.974–1.018 |
| Q11 important stock identification | same | 8 | 0 % | 26.2 | 24.4 | 0.930 | 0.899–0.992 |
| Q12 shipping modes and order priority | same | 5 | 0 % | 151.0 | 150.1 | 0.994 | 0.980–1.020 |
| Q13 customer distribution | same | 6 | 0 % | 191.7 | 126.7 | 0.661 | 0.561–0.670 |
| Q14 promotion effect | same | 4 | 0 % | 100.3 | 98.7 | 0.984 | 0.953–1.020 |
| Q15 top supplier | same | 0 | 0 % | 96.5 | 98.2 | 1.018 | 0.984–1.045 |
| Q16 parts/supplier relationship | same | 5 | 0 % | 45.8 | 44.1 | 0.965 | 0.932–1.008 |
| Q17 small-quantity-order revenue | same | 8 | 49 % | 641.4 | 233.2 | 0.364 | 0.354–0.373 |
| Q18 large volume customer | same | 6 | 44 % | 451.4 | 255.3 | 0.566 | 0.557–0.574 |
| Q19 discounted revenue | same | 4 | 0 % | 137.5 | 137.8 | 1.002 | 0.997–1.026 |
| Q20 potential part promotion | same | 4 | 0 % | 198.4 | 171.9 | 0.866 | 0.787–0.913 |
| Q21 suppliers who kept orders waiting | same | 4 | 0 % | 435.4 | 437.2 | 1.004 | 0.982–1.025 |
| Q22 global sales opportunity | same | 8 | 8 % | 57.4 | 49.6 | 0.863 | 0.629–1.479 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.782 over 22 queries, 0.772 over the 21 with Tessera nodes
- sum of the medians: off 4.88 s, on 3.38 s
- beyond 3 %: 12 faster, 0 slower; 10 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
