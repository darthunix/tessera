# A/B: f3a127296b427814905c76c4c599005c1c976bc3 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^regexp_(anchor_branch|slash_www|q29_az|q29)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_anchor_branch | 3203.269 | 365.682 | 0.114 | 0.114 | 1.000 | faster |
| regexp_q29 | 469.025 | 469.607 | 1.001 | 1.001 | 1.000 |  |
| regexp_q29_az | 12388.712 | 469.691 | 0.038 | 0.038 | 1.000 | faster |
| regexp_slash_www | 273.766 | 274.982 | 1.004 | 1.004 | 1.000 |  |

Runs: base pg-regexp-9iwYty; candidate pg-regexp-QrjhdE.

