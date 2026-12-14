# Queries derived from TPC-H, run Wni8ZS

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in off; a23c32ab7c94+ at 2026-12-14 13:18:43.724213+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 6 | 100 % | 828.0 | 245.9 | 0.297 | 0.294–0.299 |
| Q02 minimum cost supplier | same | 29 | 100 % | 60.3 | 23.5 | 0.390 | 0.372–0.399 |
| Q03 shipping priority | same | 12 | 100 % | 169.2 | 39.3 | 0.232 | 0.226–0.237 |
| Q04 order priority checking | same | 10 | 100 % | 231.9 | 29.1 | 0.125 | 0.121–0.129 |
| Q05 local supplier volume | same | 22 | 100 % | 159.1 | 48.0 | 0.302 | 0.293–0.306 |
| Q06 forecasting revenue change | same | 5 | 100 % | 87.3 | 38.5 | 0.441 | 0.425–0.456 |
| Q07 volume shipping | same | 18 | 100 % | 147.9 | 44.8 | 0.303 | 0.295–0.309 |
| Q08 national market share | same | 25 | 100 % | 164.5 | 46.9 | 0.285 | 0.281–0.289 |
| Q09 product type profit measure | same | 16 | 100 % | 331.2 | 146.7 | 0.443 | 0.424–0.452 |
| Q10 returned item reporting | same | 15 | 100 % | 162.4 | 61.8 | 0.381 | 0.378–0.384 |
| Q11 important stock identification | same | 21 | 100 % | 24.5 | 17.6 | 0.719 | 0.619–0.743 |
| Q12 shipping modes and order priority | same | 8 | 100 % | 158.9 | 55.5 | 0.349 | 0.316–0.363 |
| Q13 customer distribution | same | 11 | 100 % | 205.1 | 64.6 | 0.315 | 0.241–0.345 |
| Q14 promotion effect | same | 8 | 100 % | 113.6 | 31.4 | 0.276 | 0.249–0.291 |
| Q15 top supplier | same | 14 | 100 % | 98.6 | 76.7 | 0.778 | 0.733–0.794 |
| Q16 parts/supplier relationship | same | 10 | 100 % | 53.7 | 46.6 | 0.867 | 0.818–0.915 |
| Q17 small-quantity-order revenue | same | 14 | 100 % | 652.6 | 134.1 | 0.205 | 0.203–0.208 |
| Q18 large volume customer | same | 14 | 100 % | 450.2 | 156.2 | 0.347 | 0.342–0.353 |
| Q19 discounted revenue | same | 9 | 100 % | 140.7 | 56.5 | 0.401 | 0.394–0.409 |
| Q20 potential part promotion | same | 20 | 100 % | 195.6 | 89.1 | 0.455 | 0.418–0.524 |
| Q21 suppliers who kept orders waiting | same | 22 | 100 % | 444.4 | 103.0 | 0.232 | 0.229–0.242 |
| Q22 global sales opportunity | same | 11 | 100 % | 66.3 | 58.2 | 0.879 | 0.757–1.157 |

- answers: 22 of 22 the same as the published ones and in both modes
- geometric mean of on/off: 0.366 over 22 queries, 0.366 over the 22 with Tessera nodes
- sum of the medians: off 4.95 s, on 1.61 s
- beyond 3 %: 22 faster, 0 slower; 0 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
