# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_avg_digits18 | 19.025 | 18.947 | 0.999 | 0.996 | 1.001 |  |
| g_avg_digits19 | 19.038 | 18.957 | 0.995 | 0.996 | 1.014 |  |
| g_avg_float8 | 17.351 | 17.395 | 0.999 | 1.003 | 1.001 |  |
| g_avg_int8 | 24.453 | 24.550 | 1.013 | 1.004 | 1.003 |  |
| g_bit_or | 55.625 | 55.207 | 1.007 | 0.992 | 1.005 |  |
| g_bool_and_or | 40.955 | 41.070 | 1.000 | 1.003 | 1.007 |  |
| g_filter | 33.838 | 35.162 | 1.014 | 1.039 | 0.998 | **slower** |
| g_group_few | 77.358 | 76.930 | 0.987 | 0.994 | 1.006 | faster |
| g_group_int2 | 52.915 | 52.669 | 0.994 | 0.995 | 0.993 |  |
| g_group_many | 78.371 | 78.999 | 0.994 | 1.008 | 1.001 |  |
| g_group_minmax_dates | 138.358 | 137.751 | 0.996 | 0.996 | 0.999 |  |
| g_group_minmax_int4 | 123.767 | 123.436 | 0.997 | 0.997 | 0.996 |  |
| g_group_minmax_int4_distinct | 123.065 | 122.910 | 0.999 | 0.999 | 0.999 |  |
| g_group_minmax_ints | 138.804 | 137.987 | 0.996 | 0.994 | 1.005 |  |
| g_group_numeric | 49.118 | 49.211 | 1.003 | 1.002 | 1.004 |  |
| g_group_numeric_col | 206.637 | 210.022 | 1.016 | 1.016 | 1.006 |  |
| g_group_sum | 63.106 | 62.658 | 0.990 | 0.993 | 1.007 |  |
| g_group_sum_numeric | 50.476 | 50.876 | 1.003 | 1.008 | 0.989 |  |
| g_max_numeric | 13.389 | 13.462 | 1.014 | 1.005 | 1.014 |  |
| g_max_numeric_col | 95.245 | 97.194 | 1.011 | 1.020 | 0.993 | **slower** |
| g_max_text | 45.019 | 44.606 | 1.014 | 0.991 | 1.026 |  |
| g_minmax_clock | 61.564 | 61.530 | 1.001 | 0.999 | 1.004 |  |
| g_minmax_date | 42.105 | 41.724 | 0.993 | 0.991 | 1.008 |  |
| g_minmax_int2 | 41.567 | 41.099 | 0.992 | 0.989 | 1.000 |  |
| g_minmax_int4 | 41.465 | 41.789 | 1.009 | 1.008 | 1.007 |  |
| g_minmax_int4_distinct | 41.185 | 41.298 | 1.000 | 1.003 | 0.992 |  |
| g_minmax_timestamp | 41.604 | 41.542 | 1.001 | 0.999 | 0.996 |  |
| g_runs_digits18 | 64.335 | 64.373 | 0.997 | 1.001 | 1.001 |  |
| g_runs_digits19 | 64.385 | 64.208 | 0.998 | 0.997 | 1.005 |  |
| g_spread_digits18 | 63.009 | 63.006 | 1.000 | 1.000 | 1.024 |  |
| g_spread_digits19 | 62.783 | 63.272 | 0.999 | 1.008 | 1.000 |  |
| g_sum_digits18 | 19.154 | 18.997 | 0.997 | 0.992 | 0.998 |  |
| g_sum_digits19 | 19.372 | 19.367 | 1.006 | 1.000 | 0.997 |  |
| g_sum_int8 | 19.098 | 18.957 | 1.003 | 0.993 | 1.008 |  |
| g_sum_numeric | 13.794 | 13.973 | 1.019 | 1.013 | 1.002 | **slower** |
| g_three | 72.080 | 72.644 | 1.001 | 1.008 | 0.985 |  |

Runs: base pg-anyagg-fZXjMn; candidate pg-anyagg-rpNX3C.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

