# Queries derived from TPC-H, run lVW9UQ

SF 1, schema pk, serial, work_mem 256MB, jit off, 11 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, partitioned by month, statement_mem 1GB, GPORCA in on,off; b8b4f6e61508 at 2026-12-15 08:18:40.066668+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q01 pricing summary report | same | 5 | 0 % | 645.1 | 339.4 | 0.526 | 0.523–0.533 |
| Q02 minimum cost supplier | same | 26 | 100 % | 52.6 | 23.5 | 0.448 | 0.438–0.456 |
| Q03 shipping priority | same | 8 | 0 % | 120.0 | 82.6 | 0.688 | 0.673–0.699 |
| Q04 order priority checking | same | 8 | 0 % | 209.6 | 102.4 | 0.489 | 0.484–0.496 |
| Q05 local supplier volume | same | 17 | 94 % | 135.7 | 133.6 | 0.985 | 0.964–0.992 |
| Q06 forecasting revenue change | same | 4 | 0 % | 21.9 | 22.4 | 1.026 | 0.942–1.106 |
| Q07 volume shipping | same | 17 | 100 % | 91.3 | 74.2 | 0.812 | 0.784–0.837 |
| Q08 national market share | same | 23 | 45 % | 148.2 | 151.5 | 1.022 | 0.991–1.038 |
| Q09 product type profit measure | same | 17 | 80 % | 300.3 | 230.8 | 0.769 | 0.757–0.774 |
| Q10 returned item reporting | same | 11 | 100 % | 129.5 | 114.3 | 0.883 | 0.868–0.891 |
| Q11 important stock identification | same | 18 | 100 % | 20.5 | 11.0 | 0.535 | 0.517–0.559 |
| Q12 shipping modes and order priority | same | 7 | 0 % | 143.3 | 125.0 | 0.872 | 0.868–0.888 |
| Q13 customer distribution | same | 8 | 100 % | 137.0 | 85.9 | 0.627 | 0.622–0.631 |
| Q14 promotion effect | same | 6 | 100 % | 15.3 | 7.6 | 0.494 | 0.473–0.510 |
| Q15 top supplier | same | 0 | 0 % | 18.3 | 18.8 | 1.027 | 0.950–1.060 |
| Q16 parts/supplier relationship | same | 11 | 99 % | 46.3 | 28.4 | 0.615 | 0.609–0.643 |
| Q17 small-quantity-order revenue | same | 13 | 100 % | 617.5 | 257.7 | 0.417 | 0.413–0.421 |
| Q18 large volume customer | same | 14 | 100 % | 445.1 | 279.1 | 0.627 | 0.617–0.631 |
| Q19 discounted revenue | same | 6 | 0 % | 127.2 | 123.3 | 0.970 | 0.965–0.985 |
| Q20 potential part promotion | same | 10 | 5 % | 114.6 | 63.6 | 0.555 | 0.540–0.559 |
| Q21 suppliers who kept orders waiting | same | 19 | 100 % | 378.6 | 334.7 | 0.884 | 0.876–0.896 |
| Q22 global sales opportunity | same | 11 | 50 % | 51.7 | 55.7 | 1.078 | 1.054–1.101 |
| P1 no month | same | 5 | 0 % | 2.3 | 2.4 | 1.064 | 1.032–1.084 |
| P2 one month | same | 5 | 0 % | 7.4 | 5.7 | 0.781 | 0.763–0.807 |
| P3 a year | same | 5 | 0 % | 57.6 | 40.2 | 0.697 | 0.684–0.762 |
| P4 every month | same | 5 | 0 % | 374.1 | 252.6 | 0.675 | 0.668–0.736 |

- answers: 26 of 26 the same as the published ones and in both modes
- geometric mean of on/off: 0.723 over 26 queries, 0.713 over the 25 with Tessera nodes
- sum of the medians: off 4.41 s, on 2.97 s
- beyond 3 %: 19 faster, 2 slower; 5 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
