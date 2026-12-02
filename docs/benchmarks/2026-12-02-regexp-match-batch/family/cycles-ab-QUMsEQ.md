# A/B: WORKTREE@09d786dceca13b69acd9a0db0c510f970589c2f4 against e75e55289af30dfcf79b91d9873bb6c00ef21f71

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_(match_|substring_|q29|turns)|guard_refused); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_refused | 223.203 | 231.629 | 1.028 | 1.038 | 0.999 | **slower** |
| regexp_match_host | 2658.401 | 183.467 | 0.069 | 0.069 | 1.002 | faster |
| regexp_match_piece | 2627.284 | 118.805 | 0.045 | 0.045 | 0.989 | faster |
| regexp_q29 | 77.942 | 77.402 | 0.998 | 0.993 | 0.984 |  |
| regexp_substring_host | 1484.011 | 86.306 | 0.058 | 0.058 | 1.002 | faster |
| regexp_turns | 18.107 | 18.186 | 1.008 | 1.004 | 0.997 |  |

Runs: base pg-regexp-aCKKeQ, pg-regexp-JK4JYh; candidate pg-regexp-Sw4a7s, pg-regexp-Rg0E5Y.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

