# A/B: ccb7b8fd1c860359c77909ecf1d6a070f29a754b against 77331ce18c2832c9243ee0992db061e848180a40

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^regexp_(word|filter_path|start|match_piece)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_path | 148.434 | 148.608 | 1.001 | 1.001 | 1.000 |  |
| regexp_match_piece | 584.067 | 583.705 | 0.999 | 0.999 | 1.000 |  |
| regexp_start | 533.166 | 537.844 | 1.009 | 1.009 | 1.000 |  |
| regexp_word | 131.321 | 131.490 | 1.001 | 1.001 | 1.000 |  |

Runs: base pg-regexp-F24a3f; candidate pg-regexp-Yl7fbZ.

