# A/B: WORKTREE@968f8812c304214f8af4e5b135f130d205d3f8af against cb2120f6df0968ab59592d361ea2566a902d902b

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_g_; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_g_digits | 659.503 | 382.562 | 0.581 | 0.580 | 1.002 | faster |
| regexp_g_path | 2591.441 | 1349.216 | 0.522 | 0.521 | 0.998 | faster |
| regexp_g_word | 292.663 | 98.296 | 0.336 | 0.336 | 0.996 | faster |

Runs: base pg-regexp-YcE2av, pg-regexp-FD8HQN; candidate pg-regexp-6CZKwx, pg-regexp-0Gym1a.

