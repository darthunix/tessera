# A/B: WORKTREE@b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anykey

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| any_distinct | 65.554 | 64.083 | 0.977 | 0.978 | 0.972 |  |
| any_join_numeric | 361.449 | 367.213 | 1.018 | 1.016 | 1.004 | **slower** |
| any_join_semi | 328.864 | 325.368 | 0.986 | 0.989 | 1.008 | faster |
| any_join_text | 287.188 | 281.330 | 0.985 | 0.980 | 1.013 | faster |
| any_join_two | 327.195 | 328.405 | 1.006 | 1.004 | 1.008 |  |
| any_numeric | 68.893 | 68.937 | 1.019 | 1.001 | 0.979 | **slower** |
| any_text_agg | 61.922 | 61.892 | 0.994 | 1.000 | 0.989 |  |
| any_text_col | 111.440 | 104.690 | 0.937 | 0.939 | 0.900 |  |
| any_text_few | 58.781 | 57.377 | 0.966 | 0.976 | 0.970 |  |
| any_union | 125.963 | 124.401 | 0.986 | 0.988 | 0.991 |  |

Runs: base pg-anykey-F4SnZL; candidate pg-anykey-uRgQDE.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

