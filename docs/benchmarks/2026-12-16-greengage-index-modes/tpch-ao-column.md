# Queries derived from TPC-H, run 2I1R5s

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB; 0d6a0e400cd8 at 2026-12-16 18:50:23.936749+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 816.7 | 244.7 | 0.300 | 0.296–0.302 |
| Q02 minimum cost supplier | same | 29 | 100 % | 57.2 | 23.6 | 0.412 | 0.407–0.429 |
| Q03 shipping priority | same | 12 | 100 % | 164.8 | 39.8 | 0.241 | 0.233–0.244 |
| Q04 order priority checking | same | 9 | 99 % | 135.5 | 29.8 | 0.220 | 0.216–0.227 |
| Q05 local supplier volume | same | 21 | 96 % | 144.7 | 54.3 | 0.375 | 0.367–0.380 |
| Q06 forecasting revenue change | same | 4 | 0 % | 50.0 | 49.2 | 0.984 | 0.967–1.002 |
| Q07 volume shipping | same | 18 | 100 % | 150.6 | 45.1 | 0.299 | 0.294–0.303 |
| Q08 national market share | same | 25 | 100 % | 170.9 | 47.5 | 0.278 | 0.276–0.284 |
| Q09 product type profit measure | same | 15 | 100 % | 386.7 | 160.9 | 0.416 | 0.389–0.426 |
| Q10 returned item reporting | same | 14 | 99 % | 133.3 | 68.6 | 0.515 | 0.482–0.519 |
| Q11 important stock identification | same | 21 | 100 % | 40.0 | 17.4 | 0.436 | 0.423–0.444 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 165.4 | 50.4 | 0.305 | 0.302–0.309 |
| Q13 customer distribution | same | 11 | 100 % | 187.1 | 69.4 | 0.371 | 0.292–0.406 |
| Q14 promotion effect | same | 6 | 72 % | 45.5 | 32.0 | 0.702 | 0.576–0.781 |
| Q15 top supplier | same | 12 | 2 % | 85.1 | 65.7 | 0.772 | 0.772–0.788 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 70.5 | 44.4 | 0.630 | 0.619–0.649 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 632.4 | 134.1 | 0.212 | 0.208–0.214 |
| Q18 large volume customer | same | 14 | 100 % | 447.1 | 153.2 | 0.343 | 0.337–0.345 |
| Q19 discounted revenue | same | 9 | 100 % | 139.1 | 57.2 | 0.411 | 0.403–0.427 |
| Q20 potential part promotion | same | 18 | 53 % | 172.4 | 99.7 | 0.578 | 0.568–0.750 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 405.0 | 107.2 | 0.265 | 0.262–0.270 |
| Q22 global sales opportunity | same | 11 | 100 % | 54.5 | 51.0 | 0.936 | 0.712–1.281 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.410 over 22 queries, 0.410 over the 22 with Tessera nodes
- sum of the medians: off 4.65 s, on 1.65 s
- beyond 3 %: 21 faster, 0 slower; 1 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
