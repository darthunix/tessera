# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(twin_|many_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| many_200 | 3793.110 | 3739.784 | 0.986 | 0.986 | 0.997 | – | faster |
| many_200_k37 | 5652.544 | 5706.879 | 1.010 | 1.010 | 1.000 | – |  |
| many_65 | 1239.448 | 1216.767 | 0.985 | 0.982 | 0.998 | – | faster |
| many_65_k37 | 1884.827 | 1935.009 | 1.028 | 1.027 | 0.989 | – | **slower** |
| many_65_spill | 8646.044 | 8700.332 | 1.006 | 1.006 | 0.996 | 1.000 |  |
| twin_distinct_int4_k37 | 460.525 | 453.914 | 0.987 | 0.986 | 1.013 | 1.000 | faster |
| twin_kinds_int4 | 54.709 | 53.915 | 0.986 | 0.985 | 1.004 | – | faster |
| twin_ten_abs | 72.696 | 73.011 | 1.003 | 1.004 | 0.995 | – |  |
| twin_ten_int2 | 52.573 | 53.188 | 1.011 | 1.012 | 0.997 | – | **slower** |
| twin_ten_int4 | 54.765 | 53.960 | 0.990 | 0.985 | 1.000 | – |  |
| twin_ten_int4_k37 | 180.823 | 179.344 | 0.995 | 0.992 | 0.993 | – |  |
| twin_ten_int4_m1m | 671.109 | 665.915 | 0.997 | 0.992 | 1.008 | 1.000 |  |
| twin_ten_int4_spill | 672.369 | 655.155 | 0.973 | 0.974 | 1.016 | 1.000 | faster |
| twin_ten_int8 | 52.833 | 52.671 | 0.998 | 0.997 | 1.000 | – |  |
| twin_ten_numeric | 83.664 | 85.694 | 1.013 | 1.024 | 1.004 | – | **slower** |
| twin_ten_numeric_m1m | 2619.610 | 2684.265 | 1.026 | 1.025 | 0.998 | 1.000 | **slower** |
| twin_two_int4 | 42.163 | 42.523 | 1.006 | 1.009 | 0.980 | – |  |

Runs: base pg-aggfold-1lMD5i; candidate pg-aggfold-R6E0nE.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

