# A/B: WORKTREE@af9b845841140408065835f8eb00346d4a8298b5 against cb2120f6df0968ab59592d361ea2566a902d902b

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_g_; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_g_digits | 3501.411 | 1526.070 | 0.436 | 0.436 | 1.000 | faster |
| regexp_g_path | 13763.343 | 5336.254 | 0.388 | 0.388 | 1.000 | faster |
| regexp_g_word | 1692.713 | 512.647 | 0.303 | 0.303 | 1.000 | faster |

Runs: base pg-regexp-xQw1G0, pg-regexp-ZOms6L; candidate pg-regexp-VTTYhR, pg-regexp-PGrABY.

