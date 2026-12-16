# Queries derived from TPC-H, run YrMN4U

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; a2be8c2f8a26 at 2026-12-16 08:41:53.694557+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 818.6 | 244.6 | 0.299 | 0.288–0.303 |
| Q02 minimum cost supplier | same | 23 | 99 % | 63.8 | 30.1 | 0.472 | 0.469–0.483 |
| Q03 shipping priority | same | 10 | 98 % | 161.5 | 40.0 | 0.248 | 0.239–0.254 |
| Q04 order priority checking | same | 10 | 100 % | 223.8 | 45.1 | 0.202 | 0.196–0.204 |
| Q05 local supplier volume | same | 17 | 80 % | 157.9 | 61.0 | 0.386 | 0.370–0.396 |
| Q06 forecasting revenue change | same | 5 | 100 % | 87.6 | 55.9 | 0.638 | 0.634–0.654 |
| Q07 volume shipping | same | 12 | 100 % | 142.0 | 47.2 | 0.333 | 0.327–0.340 |
| Q08 national market share | same | 20 | 87 % | 827.0 | 806.8 | 0.976 | 0.972–0.980 |
| Q09 product type profit measure | same | 13 | 81 % | 6859.2 | 6822.0 | 0.995 | 0.989–1.000 |
| Q10 returned item reporting | same | 13 | 100 % | 158.4 | 63.4 | 0.400 | 0.388–0.410 |
| Q11 important stock identification | same | 8 | 0 % | 467.3 | 467.9 | 1.001 | 0.978–1.025 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 153.9 | 69.1 | 0.449 | 0.444–0.451 |
| Q13 customer distribution | same | 8 | 9 % | 195.6 | 103.5 | 0.529 | 0.499–0.570 |
| Q14 promotion effect | same | 6 | 72 % | 50.1 | 37.4 | 0.746 | 0.700–0.794 |
| Q15 top supplier | same | 0 | 0 % | 101.1 | 101.3 | 1.002 | 0.972–1.020 |
| Q16 parts/supplier relationship | same | 11 | 99 % | 44.7 | 26.3 | 0.588 | 0.549–0.606 |
| Q17 small-quantity-order revenue | same | 13 | 100 % | 636.1 | 133.1 | 0.209 | 0.207–0.217 |
| Q18 large volume customer | same | 14 | 100 % | 443.1 | 151.3 | 0.342 | 0.336–0.344 |
| Q19 discounted revenue | same | 4 | 0 % | 291.2 | 291.6 | 1.001 | 0.995–1.008 |
| Q20 potential part promotion | same | 8 | 0 % | 188.7 | 163.3 | 0.865 | 0.697–0.919 |
| Q21 suppliers who kept orders waiting | same | 16 | 100 % | 435.2 | 160.6 | 0.369 | 0.367–0.390 |
| Q22 global sales opportunity | same | 11 | 8 % | 61.4 | 73.2 | 1.191 | 1.104–1.377 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.523 over 22 queries, 0.507 over the 21 with Tessera nodes
- sum of the medians: off 12.57 s, on 9.99 s
- beyond 3 %: 16 faster, 1 slower; 5 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
