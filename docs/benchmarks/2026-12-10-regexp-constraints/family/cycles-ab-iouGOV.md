# A/B: 0525f674e18c4181b42af4438b448a75a38fc0a6 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 97.046 | 94.187 | 0.964 | 0.971 | 0.987 | faster |
| regexp_like_q29 | 32.630 | 32.924 | 0.997 | 1.009 | 0.984 |  |
| regexp_match_host | 190.160 | 188.620 | 0.996 | 0.992 | 1.002 |  |
| regexp_q29 | 78.787 | 79.138 | 0.999 | 1.004 | 0.999 |  |
| regexp_substring_host | 91.060 | 90.433 | 1.002 | 0.993 | 1.007 |  |

Runs: base pg-regexp-2t5BJQ, pg-regexp-e5UV0S; candidate pg-regexp-tGpRjr, pg-regexp-qJFoF4.

