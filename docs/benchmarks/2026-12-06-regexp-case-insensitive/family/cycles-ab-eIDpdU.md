# A/B: WORKTREE@de9474e4a73a570103ec493cbaa61f0dda78823f against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(q29|filter_path|like_q29|word)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_path | 24.449 | 24.625 | 1.007 | 1.007 | 1.002 |  |
| regexp_like_q29 | 33.039 | 32.512 | 1.016 | 0.984 | 1.000 |  |
| regexp_q29 | 78.317 | 78.800 | 1.003 | 1.006 | 0.996 |  |
| regexp_word | 21.137 | 20.927 | 0.987 | 0.990 | 1.001 | faster |

Runs: base pg-regexp-TudWeM, pg-regexp-DRgYxf; candidate pg-regexp-WDivhr, pg-regexp-wuo8Eh.

