# Queries derived from TPC-H, run Xhml4L

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, statement_mem 1GB; 10b92d5da31b at 2026-12-16 20:22:32.831329+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 815.5 | 253.0 | 0.310 | 0.309–0.312 |
| Q02 minimum cost supplier | same | 29 | 100 % | 61.4 | 33.7 | 0.550 | 0.530–0.586 |
| Q03 shipping priority | same | 12 | 100 % | 198.5 | 67.5 | 0.340 | 0.338–0.348 |
| Q04 order priority checking | same | 10 | 100 % | 195.6 | 69.2 | 0.354 | 0.349–0.359 |
| Q05 local supplier volume | same | 21 | 100 % | 150.8 | 94.9 | 0.629 | 0.619–0.644 |
| Q06 forecasting revenue change | same | 5 | 100 % | 101.0 | 92.6 | 0.917 | 0.913–0.922 |
| Q07 volume shipping | same | 18 | 100 % | 178.2 | 70.5 | 0.395 | 0.388–0.408 |
| Q08 national market share | same | 24 | 100 % | 175.3 | 82.9 | 0.473 | 0.433–0.484 |
| Q09 product type profit measure | same | 15 | 100 % | 378.7 | 208.6 | 0.551 | 0.503–0.562 |
| Q10 returned item reporting | same | 14 | 100 % | 174.5 | 90.3 | 0.517 | 0.516–0.533 |
| Q11 important stock identification | same | 21 | 100 % | 42.7 | 25.3 | 0.592 | 0.581–0.608 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 205.3 | 107.7 | 0.525 | 0.521–0.530 |
| Q13 customer distribution | same | 11 | 100 % | 191.3 | 60.4 | 0.316 | 0.267–0.431 |
| Q14 promotion effect | same | 8 | 100 % | 88.4 | 77.3 | 0.875 | 0.875–0.907 |
| Q15 top supplier | same | 13 | 100 % | 178.3 | 154.3 | 0.866 | 0.854–0.870 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 71.5 | 49.4 | 0.692 | 0.672–0.699 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 659.9 | 193.0 | 0.293 | 0.290–0.294 |
| Q18 large volume customer | same | 13 | 100 % | 482.8 | 222.8 | 0.461 | 0.455–0.470 |
| Q19 discounted revenue | same | 9 | 100 % | 159.6 | 54.0 | 0.338 | 0.328–0.344 |
| Q20 potential part promotion | same | 20 | 100 % | 218.6 | 164.3 | 0.752 | 0.645–0.800 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 505.2 | 210.5 | 0.417 | 0.412–0.423 |
| Q22 global sales opportunity | same | 10 | 100 % | 66.6 | 77.5 | 1.164 | 0.724–1.277 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.519 over 22 queries, 0.519 over the 22 with Tessera nodes
- sum of the medians: off 5.30 s, on 2.46 s
- beyond 3 %: 21 faster, 1 slower; 0 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
