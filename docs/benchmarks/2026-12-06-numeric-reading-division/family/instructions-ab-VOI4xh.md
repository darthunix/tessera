# A/B: WORKTREE@41a14d3983e9c2954fa89b40bc59d595067e6c7a against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-numeric-reading/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(twin_ten_numeric|fold_ten_numeric|fold_ten_numeric_m1m|twin_ten_numeric_m1m|fold_mixed|g_sum_numeric|g_max_numeric_col|g_group_numeric_col|g_group_sum_numeric)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M instructions | candidate, M instructions | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| fold_mixed | 1305.694 | 1302.348 | 0.997 | 0.997 | 1.000 | – |  |
| fold_ten_numeric | 640.875 | 637.234 | 0.994 | 0.994 | 1.000 | – |  |
| fold_ten_numeric_m1m | 13921.967 | 13912.035 | 0.999 | 0.999 | 1.000 | 1.000 |  |
| twin_ten_numeric | 640.859 | 637.210 | 0.994 | 0.994 | 1.000 | – |  |
| twin_ten_numeric_m1m | 16534.310 | 16525.634 | 0.999 | 0.999 | 0.999 | 1.000 |  |

Runs: base pg-aggfold-soXrzO; candidate pg-aggfold-lShUMl.

## anyagg

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_group_numeric_col | 1317.820 | 1316.794 | 0.999 | 0.999 | 1.000 |  |
| g_group_sum_numeric | 332.994 | 333.363 | 1.001 | 1.001 | 1.000 |  |
| g_max_numeric_col | 618.016 | 618.012 | 1.000 | 1.000 | 1.000 |  |
| g_sum_numeric | 86.425 | 86.424 | 1.000 | 1.000 | 1.000 |  |

Runs: base pg-anyagg-co8J3k; candidate pg-anyagg-z9Cu7D.

