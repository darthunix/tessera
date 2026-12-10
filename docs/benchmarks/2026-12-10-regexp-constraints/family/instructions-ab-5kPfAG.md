# A/B: 0c6a9ec9e5dcbefff502fe1636ef3a2e9f98deaa against 4a8e37b6dc061e39f5ea98d11fad98652f7762d7

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 534.911 | 541.915 | 1.013 | 1.013 | 1.000 | **slower** |
| regexp_like_q29 | 174.515 | 175.312 | 1.005 | 1.005 | 1.000 |  |
| regexp_match_host | 970.436 | 983.233 | 1.013 | 1.013 | 1.000 | **slower** |
| regexp_q29 | 469.020 | 477.225 | 1.017 | 1.017 | 1.000 | **slower** |
| regexp_substring_host | 525.881 | 540.100 | 1.027 | 1.027 | 1.000 | **slower** |

Runs: base pg-regexp-6nHlTj; candidate pg-regexp-n4kUI4.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

