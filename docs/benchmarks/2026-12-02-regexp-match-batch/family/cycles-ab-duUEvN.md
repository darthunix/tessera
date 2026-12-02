# A/B: WORKTREE@09d786dceca13b69acd9a0db0c510f970589c2f4 against e75e55289af30dfcf79b91d9873bb6c00ef21f71

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_filter_|regexp_like_|guard_filter_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_filter_refused | 155.861 | 156.538 | 0.996 | 1.004 | 0.991 |  |
| regexp_filter_capture | 463.512 | 20.292 | 0.043 | 0.044 | 0.996 | faster |
| regexp_filter_host | 465.203 | 20.524 | 0.044 | 0.044 | 0.988 | faster |
| regexp_filter_not_digits | 156.489 | 41.168 | 0.261 | 0.263 | 0.980 | faster |
| regexp_filter_path | 315.421 | 23.836 | 0.075 | 0.076 | 0.999 | faster |
| regexp_like_q29 | 563.568 | 31.924 | 0.056 | 0.057 | 1.004 | faster |

Runs: base pg-regexp-IH9hlT, pg-regexp-mYJhSb; candidate pg-regexp-dztyqv, pg-regexp-lOmmFX.

