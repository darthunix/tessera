# A/B: WORKTREE@b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_avg_digits18 | 19.320 | 20.131 | 1.041 | 1.042 | 1.009 | **slower** |
| g_avg_digits19 | 19.334 | 20.042 | 1.040 | 1.037 | 1.038 |  |
| g_avg_float8 | 17.671 | 18.107 | 1.029 | 1.025 | 1.010 | **slower** |
| g_avg_int8 | 24.582 | 25.683 | 1.039 | 1.045 | 1.009 | **slower** |
| g_bit_or | 57.707 | 59.558 | 1.033 | 1.032 | 1.002 | **slower** |
| g_bool_and_or | 41.411 | 41.147 | 0.995 | 0.994 | 0.963 |  |
| g_filter | 33.621 | 34.019 | 0.993 | 1.012 | 1.011 |  |
| g_group_few | 77.197 | 78.892 | 1.023 | 1.022 | 1.010 | **slower** |
| g_group_int2 | 53.585 | 54.454 | 1.020 | 1.016 | 1.009 |  |
| g_group_many | 80.077 | 80.973 | 1.017 | 1.011 | 1.021 |  |
| g_group_minmax_dates | 138.736 | 138.598 | 0.998 | 0.999 | 0.996 |  |
| g_group_minmax_int4 | 123.984 | 123.734 | 1.000 | 0.998 | 1.007 |  |
| g_group_minmax_int4_distinct | 123.252 | 124.073 | 1.010 | 1.007 | 1.030 |  |
| g_group_minmax_ints | 139.091 | 139.012 | 0.996 | 0.999 | 0.991 |  |
| g_group_numeric | 49.021 | 50.208 | 1.032 | 1.024 | 1.019 |  |
| g_group_numeric_col | 205.438 | 219.660 | 1.053 | 1.069 | 1.009 | **slower** |
| g_group_sum | 62.740 | 64.102 | 1.026 | 1.022 | 1.031 |  |
| g_group_sum_numeric | 50.071 | 51.341 | 1.028 | 1.025 | 1.016 |  |
| g_max_numeric | 13.394 | 13.991 | 1.040 | 1.045 | 1.008 | **slower** |
| g_max_numeric_col | 98.612 | 100.764 | 1.019 | 1.022 | 1.014 |  |
| g_max_text | 44.147 | 45.344 | 1.023 | 1.027 | 1.008 | **slower** |
| g_minmax_clock | 62.562 | 63.067 | 0.996 | 1.008 | 0.983 |  |
| g_minmax_date | 42.545 | 41.989 | 0.987 | 0.987 | 0.984 |  |
| g_minmax_int2 | 41.419 | 41.174 | 0.993 | 0.994 | 0.988 |  |
| g_minmax_int4 | 42.336 | 41.564 | 0.980 | 0.982 | 0.981 |  |
| g_minmax_int4_distinct | 42.050 | 41.065 | 0.977 | 0.977 | 1.002 | faster |
| g_minmax_timestamp | 42.084 | 41.744 | 0.994 | 0.992 | 0.991 |  |
| g_runs_digits18 | 64.337 | 65.107 | 1.008 | 1.012 | 0.995 |  |
| g_runs_digits19 | 64.731 | 66.809 | 1.035 | 1.032 | 1.018 | **slower** |
| g_spread_digits18 | 62.802 | 63.443 | 1.003 | 1.010 | 1.004 |  |
| g_spread_digits19 | 62.636 | 63.711 | 1.018 | 1.017 | 1.005 | **slower** |
| g_sum_digits18 | 19.257 | 20.046 | 0.994 | 1.041 | 1.007 |  |
| g_sum_digits19 | 19.328 | 19.291 | 1.000 | 0.998 | 1.033 |  |
| g_sum_int8 | 18.775 | 19.754 | 1.023 | 1.052 | 1.023 | **slower** |
| g_sum_numeric | 13.877 | 14.520 | 1.045 | 1.046 | 1.023 | **slower** |
| g_three | 72.919 | 72.201 | 0.996 | 0.990 | 1.027 |  |

Runs: base pg-anyagg-wOziEt; candidate pg-anyagg-A7E47J.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

