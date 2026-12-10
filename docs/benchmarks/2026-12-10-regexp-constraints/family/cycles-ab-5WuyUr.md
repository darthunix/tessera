# A/B: 0c6a9ec9e5dcbefff502fe1636ef3a2e9f98deaa against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 96.040 | 97.555 | 1.024 | 1.016 | 0.937 | **slower** |
| regexp_like_q29 | 33.045 | 34.137 | 1.050 | 1.033 | 0.993 | **slower** |
| regexp_match_host | 193.944 | 191.325 | 0.998 | 0.986 | 0.990 |  |
| regexp_q29 | 80.540 | 77.771 | 0.951 | 0.966 | 0.971 |  |
| regexp_substring_host | 92.955 | 93.301 | 1.024 | 1.004 | 0.983 | **slower** |

Runs: base pg-regexp-QZE9Rp, pg-regexp-ukdUuB; candidate pg-regexp-aBUcbQ, pg-regexp-eJDy3P.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

