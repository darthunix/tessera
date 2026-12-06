# A/B: WORKTREE@41a14d3983e9c2954fa89b40bc59d595067e6c7a against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-numeric-reading/target/pg19/bin/pg_config); cycles counted by pg_pmu; 3 round(s) a side, base and candidate alternating; cases ^(twin_ten_numeric|fold_ten_numeric|g_max_numeric_col|g_sum_numeric)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| fold_ten_numeric | 85.315 | 84.226 | 0.991 | 0.987 | 1.020 |  |
| twin_ten_numeric | 85.594 | 84.865 | 0.987 | 0.991 | 0.992 |  |

Runs: base pg-aggfold-8ZlbkB, pg-aggfold-CHc56f, pg-aggfold-ZjLj9L; candidate pg-aggfold-caV2xf, pg-aggfold-QncMfE, pg-aggfold-T7G84i.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_max_numeric_col | 95.940 | 95.266 | 0.999 | 0.993 | 0.995 |  |
| g_sum_numeric | 13.917 | 14.036 | 1.010 | 1.009 | 1.005 |  |

Runs: base pg-anyagg-9fAPrn, pg-anyagg-iO7sX4, pg-anyagg-V6qgph; candidate pg-anyagg-xI4FN9, pg-anyagg-lzNKbA, pg-anyagg-qg05x1.

