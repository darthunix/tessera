# Queries derived from TPC-H, run MM21qd

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; 6dbed7ca598b+ at 2026-12-14 18:50:39.72084+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 826.2 | 245.3 | 0.297 | 0.294–0.301 |
| Q02 minimum cost supplier | same | 26 | 100 % | 61.6 | 27.0 | 0.439 | 0.423–0.451 |
| Q03 shipping priority | same | 10 | 98 % | 165.0 | 39.6 | 0.240 | 0.236–0.247 |
| Q04 order priority checking | same | 10 | 100 % | 229.6 | 45.7 | 0.199 | 0.192–0.204 |
| Q05 local supplier volume | same | 17 | 80 % | 163.1 | 61.4 | 0.377 | 0.370–0.382 |
| Q06 forecasting revenue change | same | 5 | 100 % | 90.3 | 57.5 | 0.636 | 0.632–0.639 |
| Q07 volume shipping | same | 18 | 100 % | 154.6 | 47.7 | 0.309 | 0.305–0.316 |
| Q08 national market share | same | 24 | 97 % | 171.2 | 49.2 | 0.287 | 0.281–0.294 |
| Q09 product type profit measure | same | 17 | 98 % | 327.9 | 112.7 | 0.344 | 0.337–0.348 |
| Q10 returned item reporting | same | 13 | 100 % | 161.6 | 65.0 | 0.402 | 0.396–0.403 |
| Q11 important stock identification | same | 18 | 100 % | 25.2 | 12.5 | 0.494 | 0.476–0.510 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 152.8 | 68.6 | 0.449 | 0.445–0.457 |
| Q13 customer distribution | same | 8 | 9 % | 197.6 | 105.6 | 0.534 | 0.515–0.593 |
| Q14 promotion effect | same | 6 | 3 % | 102.2 | 92.5 | 0.906 | 0.860–0.918 |
| Q15 top supplier | same | 0 | 0 % | 97.4 | 99.1 | 1.017 | 0.970–1.050 |
| Q16 parts/supplier relationship | same | 11 | 99 % | 45.3 | 25.2 | 0.556 | 0.541–0.569 |
| Q17 small-quantity-order revenue | same | 13 | 100 % | 661.5 | 137.1 | 0.207 | 0.204–0.211 |
| Q18 large volume customer | same | 14 | 100 % | 451.4 | 150.0 | 0.332 | 0.315–0.336 |
| Q19 discounted revenue | same | 7 | 97 % | 139.9 | 61.0 | 0.436 | 0.432–0.437 |
| Q20 potential part promotion | same | 10 | 0 % | 203.7 | 163.8 | 0.804 | 0.752–0.902 |
| Q21 suppliers who kept orders waiting | same | 19 | 100 % | 431.1 | 157.9 | 0.366 | 0.358–0.370 |
| Q22 global sales opportunity | same | 11 | 8 % | 63.3 | 59.4 | 0.939 | 0.745–1.466 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.431 over 22 queries, 0.414 over the 21 with Tessera nodes
- sum of the medians: off 4.92 s, on 1.88 s
- beyond 3 %: 21 faster, 0 slower; 1 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
