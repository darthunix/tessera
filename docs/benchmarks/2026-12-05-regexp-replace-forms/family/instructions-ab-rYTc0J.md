# A/B: WORKTREE@af9b845841140408065835f8eb00346d4a8298b5 against cb2120f6df0968ab59592d361ea2566a902d902b

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(filter_(host|not_digits)|match_(piece|host))$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_host | 125.829 | 133.021 | 1.057 | 1.057 | 1.000 | **slower** |
| regexp_filter_not_digits | 157.961 | 169.806 | 1.075 | 1.075 | 1.000 | **slower** |
| regexp_match_host | 950.526 | 975.311 | 1.026 | 1.026 | 1.000 | **slower** |
| regexp_match_piece | 564.210 | 589.268 | 1.044 | 1.044 | 1.000 | **slower** |

Runs: base pg-regexp-h6E5cX, pg-regexp-OjhYlD; candidate pg-regexp-fR5FJX, pg-regexp-WuEC2m.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

