# A/B: WORKTREE@bf32f892b2bcff9d9d0925b412527700f03e405a against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_ci_(filter_path|like_q29|word)|guard_ci_flags)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_ci_flags | 1900.366 | 1900.093 | 1.000 | 1.000 | 1.000 |  |
| regexp_ci_filter_path | 1883.008 | 202.304 | 0.107 | 0.107 | 1.000 | faster |
| regexp_ci_like_q29 | 3402.521 | 174.893 | 0.051 | 0.051 | 1.000 | faster |
| regexp_ci_word | 1217.270 | 165.233 | 0.136 | 0.136 | 1.000 | faster |

Runs: base pg-regexp-MPSWSY, pg-regexp-AqykJ5; candidate pg-regexp-vATWut, pg-regexp-D6mOUS.

