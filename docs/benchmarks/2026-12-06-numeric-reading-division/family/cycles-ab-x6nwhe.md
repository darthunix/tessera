# A/B: WORKTREE@41a14d3983e9c2954fa89b40bc59d595067e6c7a against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-numeric-reading/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(twin_ten_numeric|fold_ten_numeric|fold_ten_numeric_m1m|twin_ten_numeric_m1m|fold_mixed|g_sum_numeric|g_max_numeric_col|g_group_numeric_col|g_group_sum_numeric)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| fold_mixed | 189.188 | 186.820 | 0.961 | 0.987 | 1.088 | – | faster |
| fold_ten_numeric | 90.667 | 85.909 | 0.983 | 0.948 | 0.993 | – | faster |
| fold_ten_numeric_m1m | 2069.532 | 2021.765 | 0.988 | 0.977 | 0.975 | 1.000 |  |
| twin_ten_numeric | 88.443 | 83.726 | 0.947 | 0.947 | 0.990 | – | faster |
| twin_ten_numeric_m1m | 2700.327 | 2639.081 | 0.999 | 0.977 | 0.977 | 1.000 |  |

Runs: base pg-aggfold-S75HYg, pg-aggfold-uIUawI; candidate pg-aggfold-lAW5zk, pg-aggfold-Soub45.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_group_numeric_col | 210.303 | 209.458 | 1.017 | 0.996 | 0.995 |  |
| g_group_sum_numeric | 50.674 | 50.951 | 1.006 | 1.005 | 1.008 |  |
| g_max_numeric_col | 93.987 | 101.619 | 1.011 | 1.081 | 0.996 | **slower** |
| g_sum_numeric | 13.888 | 14.025 | 1.019 | 1.010 | 1.001 |  |

Runs: base pg-anyagg-J3R8by, pg-anyagg-wvacVd; candidate pg-anyagg-rAtXNA, pg-anyagg-wGrtkG.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

