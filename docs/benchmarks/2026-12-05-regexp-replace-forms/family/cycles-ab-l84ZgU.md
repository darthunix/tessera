# A/B: WORKTREE@968f8812c304214f8af4e5b135f130d205d3f8af against cb2120f6df0968ab59592d361ea2566a902d902b

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(filter_(host|not_digits)|match_(piece|host))$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_host | 20.474 | 23.502 | 1.155 | 1.148 | 1.000 | **slower** |
| regexp_filter_not_digits | 41.274 | 45.501 | 1.121 | 1.102 | 1.007 | **slower** |
| regexp_match_host | 183.655 | 195.037 | 1.061 | 1.062 | 0.997 | **slower** |
| regexp_match_piece | 119.438 | 129.700 | 1.088 | 1.086 | 1.005 | **slower** |

Runs: base pg-regexp-kEO6pI, pg-regexp-Hvnk6x; candidate pg-regexp-rmgQZy, pg-regexp-xfruXh.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

