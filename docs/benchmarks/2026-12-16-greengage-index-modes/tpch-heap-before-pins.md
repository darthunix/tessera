# Queries derived from TPC-H, run v4CcAc

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, statement_mem 1GB; 0d6a0e400cd8 at 2026-12-16 18:47:51.245127+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 732.5 | 234.8 | 0.321 | 0.309–0.323 |
| Q02 minimum cost supplier | same | 29 | 100 % | 59.2 | 31.9 | 0.540 | 0.538–0.566 |
| Q03 shipping priority | same | 12 | 100 % | 185.4 | 60.0 | 0.324 | 0.319–0.326 |
| Q04 order priority checking | same | 10 | 100 % | 190.2 | 63.3 | 0.333 | 0.325–0.343 |
| Q05 local supplier volume | same | 21 | 100 % | 139.5 | 86.9 | 0.623 | 0.620–0.633 |
| Q06 forecasting revenue change | same | 5 | 100 % | 97.0 | 89.5 | 0.923 | 0.902–0.951 |
| Q07 volume shipping | same | 18 | 100 % | 159.9 | 62.7 | 0.392 | 0.390–0.398 |
| Q08 national market share | same | 24 | 100 % | 158.5 | 72.1 | 0.455 | 0.397–0.466 |
| Q09 product type profit measure | same | 15 | 100 % | 399.1 | 163.8 | 0.410 | 0.400–0.424 |
| Q10 returned item reporting | same | 14 | 100 % | 160.6 | 84.4 | 0.525 | 0.504–0.553 |
| Q11 important stock identification | same | 21 | 100 % | 40.6 | 23.9 | 0.588 | 0.571–0.600 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 194.1 | 100.1 | 0.516 | 0.509–0.521 |
| Q13 customer distribution | same | 11 | 100 % | 180.2 | 50.5 | 0.280 | 0.252–0.551 |
| Q14 promotion effect | same | 8 | 100 % | 86.3 | 76.6 | 0.888 | 0.837–0.906 |
| Q15 top supplier | same | 13 | 100 % | 176.6 | 151.7 | 0.859 | 0.857–0.890 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 72.8 | 50.8 | 0.698 | 0.669–0.733 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 663.7 | 184.7 | 0.278 | 0.274–0.280 |
| Q18 large volume customer | same | 13 | 100 % | 480.1 | 218.2 | 0.454 | 0.438–0.460 |
| Q19 discounted revenue | same | 9 | 100 % | 156.8 | 51.5 | 0.329 | 0.321–0.337 |
| Q20 potential part promotion | same | 20 | 100 % | 237.5 | 161.6 | 0.680 | 0.652–0.804 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 497.5 | 209.9 | 0.422 | 0.412–0.425 |
| Q22 global sales opportunity | same | 10 | 100 % | 64.7 | 71.8 | 1.111 | 0.708–1.205 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.501 over 22 queries, 0.501 over the 22 with Tessera nodes
- sum of the medians: off 5.13 s, on 2.30 s
- beyond 3 %: 21 faster, 1 slower; 0 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
