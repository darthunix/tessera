# A/B: WORKTREE@de9474e4a73a570103ec493cbaa61f0dda78823f against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_ci_(beyond_ascii|cases_ascii)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_ci_beyond_ascii | 232.106 | 33.188 | 0.158 | 0.143 | 1.010 | faster |
| regexp_ci_cases_ascii | 251.252 | 31.911 | 0.127 | 0.127 | 0.998 | faster |

Runs: base pg-regexp-8JbMNF, pg-regexp-9IxMVk; candidate pg-regexp-sX7WD2, pg-regexp-Cc0sus.

