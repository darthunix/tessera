# A/B: WORKTREE@09d786dceca13b69acd9a0db0c510f970589c2f4 against e75e55289af30dfcf79b91d9873bb6c00ef21f71

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_filter_|regexp_like_|guard_filter_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_filter_refused | 833.071 | 846.480 | 1.016 | 1.016 | 1.000 | **slower** |
| regexp_filter_capture | 3192.617 | 125.774 | 0.039 | 0.039 | 1.000 | faster |
| regexp_filter_host | 3192.574 | 125.837 | 0.039 | 0.039 | 1.000 | faster |
| regexp_filter_not_digits | 834.620 | 157.966 | 0.189 | 0.189 | 1.000 | faster |
| regexp_filter_path | 1882.546 | 142.306 | 0.076 | 0.076 | 1.000 | faster |
| regexp_like_q29 | 3391.427 | 168.239 | 0.050 | 0.050 | 1.000 | faster |

Runs: base pg-regexp-OUqJUb, pg-regexp-3eN3cd; candidate pg-regexp-bHpDa8, pg-regexp-z3ypbU.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

