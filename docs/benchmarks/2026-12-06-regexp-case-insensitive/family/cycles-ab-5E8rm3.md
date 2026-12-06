# A/B: WORKTREE@de9474e4a73a570103ec493cbaa61f0dda78823f against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_ci_(filter_path|like_q29|word)|guard_ci_flags)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_ci_flags | 316.980 | 339.480 | 1.071 | 1.071 | 1.003 | **slower** |
| regexp_ci_filter_path | 315.354 | 32.632 | 0.102 | 0.103 | 0.997 | faster |
| regexp_ci_like_q29 | 567.874 | 32.295 | 0.056 | 0.057 | 1.011 | faster |
| regexp_ci_word | 216.200 | 25.216 | 0.116 | 0.117 | 1.014 | faster |

Runs: base pg-regexp-QOfN8a, pg-regexp-rhXPBz; candidate pg-regexp-pgSGXt, pg-regexp-7wrtwq.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

