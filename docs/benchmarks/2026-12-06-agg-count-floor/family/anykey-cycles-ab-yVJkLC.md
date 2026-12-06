# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anykey

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| any_distinct | 65.424 | 63.740 | 0.978 | 0.974 | 1.002 | faster |
| any_join_numeric | 363.321 | 367.702 | 1.009 | 1.012 | 1.026 |  |
| any_join_semi | 328.146 | 325.870 | 1.009 | 0.993 | 0.999 |  |
| any_join_text | 302.977 | 278.605 | 0.951 | 0.920 | 1.022 | faster |
| any_join_two | 325.718 | 322.859 | 0.991 | 0.991 | 1.011 |  |
| any_numeric | 68.377 | 69.470 | 1.012 | 1.016 | 0.989 | **slower** |
| any_text_agg | 62.023 | 62.221 | 1.007 | 1.003 | 0.989 |  |
| any_text_col | 103.986 | 104.146 | 1.011 | 1.002 | 1.015 |  |
| any_text_few | 56.933 | 58.203 | 1.037 | 1.022 | 1.002 | **slower** |
| any_union | 126.289 | 125.083 | 0.973 | 0.990 | 1.000 |  |

Runs: base pg-anykey-ADWaGD; candidate pg-anykey-gnsO0m.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

