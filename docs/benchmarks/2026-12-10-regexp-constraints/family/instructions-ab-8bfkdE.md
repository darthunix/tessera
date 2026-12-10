# A/B: c03e31a42eff9a46c7be9ec78de6cede265165e1 against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^regexp_(space_g|digits|filter_not_digits)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_digits | 294.980 | 294.998 | 1.000 | 1.000 | 1.000 |  |
| regexp_filter_not_digits | 168.349 | 168.383 | 1.000 | 1.000 | 1.000 |  |
| regexp_space_g | 2413.641 | 2392.092 | 0.991 | 0.991 | 1.000 |  |

Runs: base pg-regexp-LXujAI; candidate pg-regexp-QAVnRC.

