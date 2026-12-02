# A/B: WORKTREE@09d786dceca13b69acd9a0db0c510f970589c2f4 against e75e55289af30dfcf79b91d9873bb6c00ef21f71

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_(match_|substring_|q29|turns)|guard_refused); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| guard_refused | 1181.440 | 1227.211 | 1.039 | 1.039 | 1.000 | **slower** |
| regexp_match_host | 17006.254 | 950.574 | 0.056 | 0.056 | 0.998 | faster |
| regexp_match_piece | 16816.621 | 563.986 | 0.034 | 0.034 | 0.998 | faster |
| regexp_q29 | 457.082 | 457.127 | 1.000 | 1.000 | 1.000 |  |
| regexp_substring_host | 9859.375 | 502.399 | 0.051 | 0.051 | 0.999 | faster |
| regexp_turns | 108.414 | 108.634 | 0.999 | 1.002 | 1.000 |  |

Runs: base pg-regexp-kqoC0p, pg-regexp-kJtfze; candidate pg-regexp-qlDlsw, pg-regexp-z09oLC.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

