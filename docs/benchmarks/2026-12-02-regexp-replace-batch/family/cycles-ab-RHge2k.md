# A/B: WORKTREE@edfaa5495f44515a8ad7e9358ecc466fa87aad00 against 6ae45e4dc87592c9a579cf4f8d9345b2b6ae18b4

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_refused | 225.578 | 224.852 | 0.994 | 0.997 | 0.992 |  |
| regexp_digits | 225.582 | 100.448 | 0.442 | 0.445 | 1.001 | faster |
| regexp_host | 912.174 | 92.724 | 0.101 | 0.102 | 1.003 | faster |
| regexp_q29 | 2105.026 | 80.442 | 0.038 | 0.038 | 1.003 | faster |
| regexp_turns | 269.941 | 18.658 | 0.069 | 0.069 | 1.001 | faster |

Runs: base pg-regexp-6K0slJ, pg-regexp-04C9OU; candidate pg-regexp-pG4BLf, pg-regexp-wHcDtQ.

