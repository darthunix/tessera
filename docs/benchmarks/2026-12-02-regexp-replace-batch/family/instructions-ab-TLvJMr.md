# A/B: WORKTREE@edfaa5495f44515a8ad7e9358ecc466fa87aad00 against 6ae45e4dc87592c9a579cf4f8d9345b2b6ae18b4

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_refused | 1185.543 | 1181.471 | 0.997 | 0.997 | 1.000 |  |
| regexp_digits | 1184.738 | 323.439 | 0.273 | 0.273 | 1.000 | faster |
| regexp_host | 5973.088 | 527.063 | 0.088 | 0.088 | 1.000 | faster |
| regexp_q29 | 11983.821 | 457.084 | 0.038 | 0.038 | 1.000 | faster |
| regexp_turns | 1721.742 | 108.300 | 0.063 | 0.063 | 1.000 | faster |

Runs: base pg-regexp-2PnLVp, pg-regexp-SzjBfk; candidate pg-regexp-3PK4xF, pg-regexp-azjYVE.

