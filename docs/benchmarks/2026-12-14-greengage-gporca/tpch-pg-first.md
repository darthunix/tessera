# Queries derived from TPC-H, run xkH9KA

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB; a23c32ab7c94 at 2026-12-14 13:16:44.019429+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 1355.1 | 417.2 | 0.308 | 0.294–0.315 |
| Q02 minimum cost supplier | same | 29 | 100 % | 77.0 | 32.2 | 0.418 | 0.402–0.424 |
| Q03 shipping priority | same | 12 | 100 % | 235.9 | 58.4 | 0.247 | 0.240–0.258 |
| Q04 order priority checking | same | 10 | 100 % | 221.8 | 44.0 | 0.198 | 0.194–0.204 |
| Q05 local supplier volume | same | 22 | 100 % | 250.3 | 78.0 | 0.312 | 0.305–0.316 |
| Q06 forecasting revenue change | same | 5 | 100 % | 138.0 | 55.9 | 0.405 | 0.394–0.437 |
| Q07 volume shipping | same | 18 | 100 % | 218.1 | 64.0 | 0.293 | 0.287–0.300 |
| Q08 national market share | same | 25 | 100 % | 250.7 | 65.5 | 0.261 | 0.251–0.272 |
| Q09 product type profit measure | same | 16 | 100 % | 565.1 | 238.2 | 0.422 | 0.397–0.443 |
| Q10 returned item reporting | same | 15 | 100 % | 215.6 | 100.5 | 0.466 | 0.414–0.471 |
| Q11 important stock identification | same | 21 | 100 % | 56.0 | 22.0 | 0.393 | 0.362–0.446 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 219.8 | 68.6 | 0.312 | 0.272–0.323 |
| Q13 customer distribution | same | 11 | 100 % | 212.1 | 68.0 | 0.321 | 0.230–0.348 |
| Q14 promotion effect | same | 8 | 100 % | 103.9 | 32.1 | 0.309 | 0.278–0.338 |
| Q15 top supplier | same | 14 | 100 % | 185.3 | 76.5 | 0.413 | 0.400–0.426 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 74.2 | 47.7 | 0.642 | 0.630–0.666 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 626.8 | 135.9 | 0.217 | 0.212–0.219 |
| Q18 large volume customer | same | 14 | 100 % | 439.7 | 152.9 | 0.348 | 0.344–0.352 |
| Q19 discounted revenue | same | 9 | 100 % | 135.5 | 57.1 | 0.421 | 0.410–0.429 |
| Q20 potential part promotion | same | 20 | 100 % | 213.4 | 93.7 | 0.439 | 0.371–0.496 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 397.8 | 103.6 | 0.260 | 0.256–0.266 |
| Q22 global sales opportunity | same | 11 | 100 % | 61.4 | 59.7 | 0.972 | 0.771–1.225 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.356 over 22 queries, 0.356 over the 22 with Tessera nodes
- sum of the medians: off 6.25 s, on 2.07 s
- beyond 3 %: 21 faster, 0 slower; 1 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
