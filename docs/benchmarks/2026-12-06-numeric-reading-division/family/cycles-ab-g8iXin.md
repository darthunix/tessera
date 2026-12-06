# A/B: WORKTREE@41a14d3983e9c2954fa89b40bc59d595067e6c7a against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-numeric-reading/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(twin_ten_numeric|fold_ten_numeric|fold_ten_numeric_m1m|twin_ten_numeric_m1m|fold_mixed|g_sum_numeric|g_max_numeric_col|g_group_numeric_col|g_group_sum_numeric)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| fold_mixed | 184.429 | 187.524 | 1.018 | 1.017 | 1.014 | – |  |
| fold_ten_numeric | 84.774 | 89.283 | 1.030 | 1.053 | 0.979 | – | **slower** |
| fold_ten_numeric_m1m | 2036.235 | 2039.993 | 0.999 | 1.002 | 0.994 | 1.000 |  |
| twin_ten_numeric | 85.249 | 86.759 | 1.017 | 1.018 | 0.996 | – | **slower** |
| twin_ten_numeric_m1m | 2662.252 | 2668.561 | 1.003 | 1.002 | 0.989 | 1.000 |  |

Runs: base pg-aggfold-Rj5qnU, pg-aggfold-vbSYqy; candidate pg-aggfold-NXOkoA, pg-aggfold-k8QqVf.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_group_numeric_col | 210.624 | 216.361 | 1.013 | 1.027 | 1.064 |  |
| g_group_sum_numeric | 50.903 | 50.834 | 1.001 | 0.999 | 1.002 |  |
| g_max_numeric_col | 94.838 | 100.712 | 1.028 | 1.062 | 1.032 | **slower** |
| g_sum_numeric | 13.898 | 14.203 | 1.009 | 1.022 | 0.984 |  |

Runs: base pg-anyagg-4bNb24, pg-anyagg-fUkBl6; candidate pg-anyagg-SQDB58, pg-anyagg-zA5Tzy.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

