# A/B: 0525f674e18c4181b42af4438b448a75a38fc0a6 against 77331ce18c2832c9243ee0992db061e848180a40

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(start|nth|match_piece)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_match_piece | 123.504 | 123.776 | 1.004 | 1.002 | 0.994 |  |
| regexp_nth | 274.496 | 273.473 | 0.994 | 0.996 | 1.019 |  |
| regexp_start | 206.648 | 209.544 | 1.019 | 1.014 | 1.011 |  |

Runs: base pg-regexp-Aqo0KE, pg-regexp-x7nUal; candidate pg-regexp-LHbUbo, pg-regexp-taXY8f.

