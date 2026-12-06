# A/B: WORKTREE@bf32f892b2bcff9d9d0925b412527700f03e405a against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_ci_(g_path|match_piece|c_utf8)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_ci_c_utf8 | 314.788 | 33.045 | 0.105 | 0.105 | 1.004 | faster |
| regexp_ci_g_path | 2598.071 | 1233.990 | 0.475 | 0.475 | 0.998 | faster |
| regexp_ci_match_piece | 2725.756 | 122.080 | 0.045 | 0.045 | 0.998 | faster |

Runs: base pg-regexp-sUXlUt, pg-regexp-75IzoN; candidate pg-regexp-1najBO, pg-regexp-GdWujg.

