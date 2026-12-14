# Queries derived from TPC-H, run YNi7k6

SF 1, schema pk, serial, work_mem 256MB, jit off, 31 pairs ABBA after 1 warm-up, Greengage with 3 segments, ao-column, statement_mem 1GB, GPORCA in on,off; 1da257f297a2 at 2026-12-14 16:55:38.732309+07, PostgreSQL 12.22, AC Power

| query | answer | Tessera nodes | rows via Tessera | off, ms | on, ms | on/off | 95 % interval |
|---|---|--:|--:|--:|--:|--:|--:|
| Q10 returned item reporting | same | 2 | 0 % | 161.4 | 160.9 | 0.997 | 0.983–1.027 |
| Q13 customer distribution | same | 5 | 0 % | 195.9 | 128.4 | 0.655 | 0.595–0.669 |
| Q18 large volume customer | same | 5 | 44 % | 457.8 | 267.7 | 0.585 | 0.576–0.588 |

- answers: 3 of 3 the same as the published ones and in both modes
- geometric mean of on/off: 0.725 over 3 queries, 0.725 over the 3 with Tessera nodes
- sum of the medians: off 0.82 s, on 0.56 s
- beyond 3 %: 2 faster, 0 slower; 1 even

The ratio is the median time with Tessera on over the median with it off: below one Tessera is faster. The interval is the 95 % bootstrap interval of the ratio over the pairs. Rows via Tessera is the share of the rows read from the tables that TessHeapScan read.

Derived from TPC-H: the queries and data of the TPC Benchmark H, run with fixed validation parameters on data from tpchgen rather than DBGen, without the refresh functions and the throughput test. The results are not comparable to published TPC-H results.
