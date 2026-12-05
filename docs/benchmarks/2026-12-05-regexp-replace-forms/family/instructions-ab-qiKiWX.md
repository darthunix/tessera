# A/B: WORKTREE@968f8812c304214f8af4e5b135f130d205d3f8af against cb2120f6df0968ab59592d361ea2566a902d902b

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(filter_(host|not_digits)|match_(piece|host))$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_host | 125.829 | 141.672 | 1.126 | 1.126 | 1.000 | **slower** |
| regexp_filter_not_digits | 157.961 | 176.492 | 1.117 | 1.117 | 1.000 | **slower** |
| regexp_match_host | 950.511 | 1011.220 | 1.064 | 1.064 | 1.000 | **slower** |
| regexp_match_piece | 564.200 | 627.228 | 1.111 | 1.112 | 0.998 | **slower** |

Runs: base pg-regexp-mMFgIi, pg-regexp-VwDXXY; candidate pg-regexp-eBU6Ws, pg-regexp-GxjSYe.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

