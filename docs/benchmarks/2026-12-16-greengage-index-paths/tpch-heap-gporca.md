# Queries derived from TPC-H, run ujqisT

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, statement_mem 1GB, GPORCA in on,off; a2be8c2f8a26 at 2026-12-16 08:36:03.815034+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 789.9 | 239.5 | 0.303 | 0.302–0.316 |
| Q02 minimum cost supplier | same | 19 | 100 % | 64.5 | 36.4 | 0.564 | 0.550–0.572 |
| Q03 shipping priority | same | 9 | 87 % | 241.2 | 117.6 | 0.487 | 0.485–0.500 |
| Q04 order priority checking | same | 9 | 99 % | 259.6 | 101.2 | 0.390 | 0.385–0.393 |
| Q05 local supplier volume | same | 14 | 96 % | 184.7 | 89.5 | 0.485 | 0.482–0.494 |
| Q06 forecasting revenue change | same | 4 | 0 % | 625.1 | 616.8 | 0.987 | 0.976–0.999 |
| Q07 volume shipping | same | 11 | 45 % | 1353.5 | 1282.4 | 0.947 | 0.937–0.954 |
| Q08 national market share | same | 17 | 90 % | 268.8 | 107.1 | 0.398 | 0.393–0.403 |
| Q09 product type profit measure | same | 15 | 98 % | 385.3 | 138.4 | 0.359 | 0.353–0.365 |
| Q10 returned item reporting | same | 10 | 97 % | 187.2 | 93.1 | 0.498 | 0.492–0.502 |
| Q11 important stock identification | same | 12 | 100 % | 28.0 | 16.4 | 0.585 | 0.573–0.600 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 198.3 | 131.1 | 0.661 | 0.641–0.671 |
| Q13 customer distribution | same | 8 | 9 % | 193.1 | 104.3 | 0.540 | 0.474–0.587 |
| Q14 promotion effect | same | 6 | 72 % | 84.3 | 73.2 | 0.868 | 0.833–0.892 |
| Q15 top supplier | same | 0 | 0 % | 183.3 | 185.2 | 1.011 | 0.974–1.015 |
| Q16 parts/supplier relationship | same | 11 | 99 % | 49.8 | 33.2 | 0.666 | 0.630–0.677 |
| Q17 small-quantity-order revenue | same | 13 | 100 % | 723.3 | 191.9 | 0.265 | 0.262–0.269 |
| Q18 large volume customer | same | 14 | 100 % | 518.6 | 219.8 | 0.424 | 0.421–0.429 |
| Q19 discounted revenue | same | 4 | 0 % | 26.0 | 25.8 | 0.991 | 0.931–1.065 |
| Q20 potential part promotion | same | 12 | 52 % | 733.8 | 716.1 | 0.976 | 0.972–0.979 |
| Q21 suppliers who kept orders waiting | same | 16 | 100 % | 537.5 | 253.5 | 0.472 | 0.462–0.481 |
| Q22 global sales opportunity | same | 11 | 8 % | 63.3 | 78.7 | 1.244 | 0.910–1.473 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.587 over 22 queries, 0.572 over the 21 with Tessera nodes
- sum of the medians: off 7.70 s, on 4.85 s
- beyond 3 %: 17 faster, 1 slower; 4 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
