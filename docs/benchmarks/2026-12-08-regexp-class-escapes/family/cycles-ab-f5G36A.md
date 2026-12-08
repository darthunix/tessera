# A/B: WORKTREE@96d2c5a974f6cced4f9e34e460f4be64a74ffed3 against 84b18736a42134eb2e1bfea2857525cdac9754ec

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(class_digits|digits|class_not_digits|filter_not_digits)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_class_digits | 224.048 | 91.988 | 0.411 | 0.411 | 1.006 | faster |
| regexp_class_not_digits | 155.933 | 42.395 | 0.269 | 0.272 | 0.990 | faster |
| regexp_digits | 91.858 | 92.487 | 1.000 | 1.007 | 0.995 |  |
| regexp_filter_not_digits | 41.941 | 41.978 | 1.004 | 1.001 | 0.989 |  |

Runs: base pg-regexp-SYF7FI, pg-regexp-tEqK16; candidate pg-regexp-CdDKs7, pg-regexp-nBSEIk.

