# A/B: c03e31a42eff9a46c7be9ec78de6cede265165e1 against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 95.592 | 96.847 | 1.021 | 1.013 | 0.995 | **slower** |
| regexp_like_q29 | 32.625 | 33.100 | 1.036 | 1.015 | 1.002 | **slower** |
| regexp_match_host | 188.033 | 188.522 | 1.003 | 1.003 | 0.998 |  |
| regexp_q29 | 79.685 | 78.587 | 0.986 | 0.986 | 0.996 | faster |
| regexp_substring_host | 91.082 | 90.970 | 0.995 | 0.999 | 0.991 |  |

Runs: base pg-regexp-lUd6RL, pg-regexp-9qSRG6; candidate pg-regexp-SRTJOu, pg-regexp-n5ATJo.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

