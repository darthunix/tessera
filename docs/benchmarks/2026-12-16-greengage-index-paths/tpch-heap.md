# Queries derived from TPC-H, run QD2f1h

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, statement_mem 1GB; a2be8c2f8a26 at 2026-12-16 08:34:20.12417+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 672.6 | 214.1 | 0.318 | 0.316–0.321 |
| Q02 minimum cost supplier | same | 29 | 100 % | 54.4 | 30.0 | 0.551 | 0.536–0.560 |
| Q03 shipping priority | same | 12 | 100 % | 171.5 | 57.7 | 0.337 | 0.331–0.338 |
| Q04 order priority checking | same | 9 | 99 % | 166.2 | 58.9 | 0.355 | 0.350–0.357 |
| Q05 local supplier volume | same | 20 | 96 % | 126.3 | 81.3 | 0.643 | 0.639–0.652 |
| Q06 forecasting revenue change | same | 4 | 0 % | 88.3 | 87.8 | 0.994 | 0.986–1.000 |
| Q07 volume shipping | same | 18 | 100 % | 147.3 | 58.9 | 0.400 | 0.388–0.406 |
| Q08 national market share | same | 24 | 100 % | 144.1 | 69.0 | 0.478 | 0.474–0.481 |
| Q09 product type profit measure | same | 15 | 100 % | 340.2 | 149.8 | 0.440 | 0.438–0.445 |
| Q10 returned item reporting | same | 13 | 99 % | 140.5 | 74.8 | 0.532 | 0.520–0.535 |
| Q11 important stock identification | same | 21 | 100 % | 36.5 | 21.9 | 0.601 | 0.580–0.621 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 177.9 | 93.4 | 0.525 | 0.521–0.532 |
| Q13 customer distribution | same | 11 | 100 % | 135.8 | 49.6 | 0.365 | 0.334–0.400 |
| Q14 promotion effect | same | 6 | 72 % | 77.8 | 69.0 | 0.886 | 0.861–0.930 |
| Q15 top supplier | same | 11 | 2 % | 160.4 | 142.4 | 0.888 | 0.884–0.895 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 65.4 | 44.5 | 0.680 | 0.666–0.709 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 603.0 | 165.0 | 0.274 | 0.272–0.279 |
| Q18 large volume customer | same | 13 | 100 % | 431.9 | 194.7 | 0.451 | 0.432–0.459 |
| Q19 discounted revenue | same | 9 | 100 % | 139.3 | 47.5 | 0.341 | 0.335–0.350 |
| Q20 potential part promotion | same | 18 | 53 % | 181.5 | 143.9 | 0.793 | 0.773–0.818 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 437.6 | 184.9 | 0.422 | 0.404–0.448 |
| Q22 global sales opportunity | same | 10 | 100 % | 57.8 | 52.4 | 0.906 | 0.882–1.104 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.516 over 22 queries, 0.516 over the 22 with Tessera nodes
- sum of the medians: off 4.56 s, on 2.09 s
- beyond 3 %: 21 faster, 0 slower; 1 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
