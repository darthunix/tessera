# Queries derived from TPC-H, run ObpG7J

SF 1, schema indexed, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB; a2be8c2f8a26 at 2026-12-16 08:40:25.612605+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 817.6 | 244.4 | 0.299 | 0.294–0.302 |
| Q02 minimum cost supplier | same | 29 | 100 % | 55.6 | 23.6 | 0.425 | 0.420–0.438 |
| Q03 shipping priority | same | 12 | 100 % | 159.6 | 39.5 | 0.248 | 0.244–0.251 |
| Q04 order priority checking | same | 9 | 99 % | 130.0 | 30.3 | 0.233 | 0.224–0.236 |
| Q05 local supplier volume | same | 21 | 96 % | 139.8 | 53.3 | 0.381 | 0.377–0.386 |
| Q06 forecasting revenue change | same | 4 | 0 % | 50.6 | 49.5 | 0.980 | 0.974–0.995 |
| Q07 volume shipping | same | 18 | 100 % | 147.9 | 45.4 | 0.307 | 0.303–0.314 |
| Q08 national market share | same | 25 | 100 % | 169.1 | 48.0 | 0.284 | 0.273–0.289 |
| Q09 product type profit measure | same | 16 | 100 % | 355.4 | 165.8 | 0.466 | 0.415–0.503 |
| Q10 returned item reporting | same | 14 | 99 % | 129.5 | 67.3 | 0.519 | 0.512–0.528 |
| Q11 important stock identification | same | 21 | 100 % | 38.7 | 17.4 | 0.449 | 0.438–0.455 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 159.1 | 50.3 | 0.317 | 0.308–0.323 |
| Q13 customer distribution | same | 11 | 100 % | 184.1 | 56.7 | 0.308 | 0.278–0.428 |
| Q14 promotion effect | same | 6 | 72 % | 38.0 | 29.2 | 0.769 | 0.707–0.784 |
| Q15 top supplier | same | 12 | 2 % | 84.9 | 66.9 | 0.788 | 0.771–0.817 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 69.7 | 43.9 | 0.629 | 0.606–0.663 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 614.9 | 131.5 | 0.214 | 0.213–0.217 |
| Q18 large volume customer | same | 14 | 100 % | 439.7 | 152.3 | 0.346 | 0.340–0.352 |
| Q19 discounted revenue | same | 9 | 100 % | 138.5 | 55.9 | 0.404 | 0.399–0.418 |
| Q20 potential part promotion | same | 18 | 53 % | 154.9 | 98.9 | 0.638 | 0.494–0.675 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 398.0 | 105.8 | 0.266 | 0.258–0.276 |
| Q22 global sales opportunity | same | 11 | 100 % | 57.7 | 59.0 | 1.021 | 0.856–1.126 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.419 over 22 queries, 0.419 over the 22 with Tessera nodes
- sum of the medians: off 4.53 s, on 1.63 s
- beyond 3 %: 20 faster, 0 slower; 2 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that Tessera's scans read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
