# Queries derived from TPC-H, run A6i0oh

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB; a23c32ab7c94+ at 2026-12-14 14:30:23.70934+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 643.0 | 196.7 | 0.306 | 0.304–0.308 |
| Q02 minimum cost supplier | same | 29 | 100 % | 47.1 | 20.5 | 0.434 | 0.426–0.440 |
| Q03 shipping priority | same | 12 | 100 % | 141.5 | 33.5 | 0.237 | 0.230–0.245 |
| Q04 order priority checking | same | 10 | 100 % | 119.3 | 25.5 | 0.214 | 0.205–0.217 |
| Q05 local supplier volume | same | 22 | 100 % | 128.5 | 42.1 | 0.328 | 0.319–0.334 |
| Q06 forecasting revenue change | same | 5 | 100 % | 68.4 | 30.6 | 0.448 | 0.436–0.454 |
| Q07 volume shipping | same | 18 | 100 % | 118.9 | 37.9 | 0.319 | 0.313–0.323 |
| Q08 national market share | same | 25 | 100 % | 136.9 | 40.2 | 0.294 | 0.290–0.299 |
| Q09 product type profit measure | same | 16 | 100 % | 341.7 | 121.5 | 0.356 | 0.349–0.360 |
| Q10 returned item reporting | same | 15 | 100 % | 110.4 | 51.0 | 0.463 | 0.456–0.466 |
| Q11 important stock identification | same | 21 | 100 % | 32.6 | 15.4 | 0.471 | 0.435–0.485 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 138.3 | 43.1 | 0.311 | 0.307–0.314 |
| Q13 customer distribution | same | 11 | 100 % | 136.6 | 49.2 | 0.360 | 0.356–0.367 |
| Q14 promotion effect | same | 8 | 100 % | 71.0 | 22.5 | 0.317 | 0.315–0.319 |
| Q15 top supplier | same | 14 | 100 % | 142.0 | 61.1 | 0.430 | 0.426–0.434 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 65.6 | 43.0 | 0.655 | 0.639–0.668 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 585.2 | 118.6 | 0.203 | 0.200–0.205 |
| Q18 large volume customer | same | 14 | 100 % | 380.0 | 127.2 | 0.335 | 0.331–0.339 |
| Q19 discounted revenue | same | 9 | 100 % | 116.3 | 48.1 | 0.414 | 0.411–0.424 |
| Q20 potential part promotion | same | 20 | 100 % | 140.4 | 67.9 | 0.483 | 0.480–0.489 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 329.7 | 89.9 | 0.273 | 0.265–0.278 |
| Q22 global sales opportunity | same | 11 | 100 % | 49.9 | 47.6 | 0.953 | 0.894–0.987 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.366 over 22 queries, 0.366 over the 22 with Tessera nodes
- sum of the medians: off 4.04 s, on 1.33 s
- beyond 3 %: 22 faster, 0 slower; 0 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
