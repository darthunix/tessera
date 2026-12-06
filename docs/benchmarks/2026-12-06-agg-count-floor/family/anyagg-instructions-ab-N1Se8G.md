# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anyagg

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_avg_digits18 | 118.310 | 118.312 | 1.000 | 1.000 | 1.000 |  |
| g_avg_digits19 | 118.310 | 118.315 | 1.000 | 1.000 | 1.000 |  |
| g_avg_float8 | 116.367 | 116.378 | 1.000 | 1.000 | 1.000 |  |
| g_avg_int8 | 153.623 | 153.625 | 1.000 | 1.000 | 1.000 |  |
| g_bit_or | 382.203 | 382.208 | 1.000 | 1.000 | 1.000 |  |
| g_bool_and_or | 240.254 | 240.258 | 1.000 | 1.000 | 1.000 |  |
| g_filter | 211.180 | 211.194 | 1.000 | 1.000 | 1.000 |  |
| g_group_few | 482.657 | 483.068 | 1.001 | 1.001 | 1.000 |  |
| g_group_int2 | 340.010 | 340.479 | 1.001 | 1.001 | 1.000 |  |
| g_group_many | 478.730 | 479.119 | 1.001 | 1.001 | 1.000 |  |
| g_group_minmax_dates | 844.320 | 846.234 | 1.002 | 1.002 | 1.000 |  |
| g_group_minmax_int4 | 764.674 | 766.593 | 1.003 | 1.003 | 1.000 |  |
| g_group_minmax_int4_distinct | 764.680 | 766.597 | 1.003 | 1.003 | 1.000 |  |
| g_group_minmax_ints | 844.340 | 846.234 | 1.002 | 1.002 | 1.000 |  |
| g_group_numeric | 325.161 | 325.595 | 1.001 | 1.001 | 1.000 |  |
| g_group_numeric_col | 1317.774 | 1319.842 | 1.002 | 1.002 | 1.000 |  |
| g_group_sum | 420.330 | 420.794 | 1.001 | 1.001 | 1.000 |  |
| g_group_sum_numeric | 332.994 | 333.431 | 1.001 | 1.001 | 1.000 |  |
| g_max_numeric | 84.371 | 84.367 | 1.000 | 1.000 | 1.000 |  |
| g_max_numeric_col | 618.038 | 618.026 | 1.000 | 1.000 | 1.000 |  |
| g_max_text | 277.927 | 277.933 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_clock | 365.388 | 365.415 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_date | 240.258 | 240.255 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_int2 | 240.332 | 240.328 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_int4 | 240.290 | 240.290 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_int4_distinct | 240.289 | 240.294 | 1.000 | 1.000 | 1.000 |  |
| g_minmax_timestamp | 241.783 | 241.768 | 1.000 | 1.000 | 1.000 |  |
| g_runs_digits18 | 355.562 | 356.473 | 1.003 | 1.003 | 1.000 |  |
| g_runs_digits19 | 355.544 | 356.488 | 1.003 | 1.003 | 0.999 |  |
| g_spread_digits18 | 421.137 | 422.071 | 1.002 | 1.002 | 1.000 |  |
| g_spread_digits19 | 419.039 | 419.960 | 1.002 | 1.002 | 1.000 |  |
| g_sum_digits18 | 118.313 | 118.314 | 1.000 | 1.000 | 1.000 |  |
| g_sum_digits19 | 118.327 | 118.331 | 1.000 | 1.000 | 1.000 |  |
| g_sum_int8 | 118.653 | 118.659 | 1.000 | 1.000 | 1.000 |  |
| g_sum_numeric | 86.421 | 86.426 | 1.000 | 1.000 | 1.000 |  |
| g_three | 456.075 | 456.057 | 1.000 | 1.000 | 1.000 |  |

Runs: base pg-anyagg-ZHP6fU; candidate pg-anyagg-cxu6Cd.

