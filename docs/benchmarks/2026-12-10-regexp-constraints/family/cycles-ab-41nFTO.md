# A/B: c03e31a42eff9a46c7be9ec78de6cede265165e1 against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(word|g_path|filter_path)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_path | 24.516 | 24.920 | 0.997 | 1.016 | 1.004 |  |
| regexp_g_path | 1237.840 | 1236.149 | 0.999 | 0.999 | 1.002 |  |
| regexp_word | 21.144 | 21.479 | 0.993 | 1.016 | 1.001 |  |

Runs: base pg-regexp-k2jOcF, pg-regexp-Wz6L43; candidate pg-regexp-3X3nLR, pg-regexp-4VYpL0.

