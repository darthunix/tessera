# A/B: 0c6a9ec9e5dcbefff502fe1636ef3a2e9f98deaa against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^guard_(filter_)?refused$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_filter_refused | 153.665 | 156.726 | 1.061 | 1.020 | 1.049 |  |
| guard_refused | 230.548 | 233.930 | 1.042 | 1.015 | 1.012 |  |

Runs: base pg-regexp-PT7RX4, pg-regexp-oshQKP; candidate pg-regexp-vphcV7, pg-regexp-p85u67.

