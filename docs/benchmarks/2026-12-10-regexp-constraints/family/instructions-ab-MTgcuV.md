# A/B: 0525f674e18c4181b42af4438b448a75a38fc0a6 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 534.924 | 536.788 | 1.004 | 1.003 | 1.000 |  |
| regexp_like_q29 | 174.503 | 176.624 | 1.012 | 1.012 | 1.000 | **slower** |
| regexp_match_host | 970.417 | 972.174 | 1.002 | 1.002 | 1.000 |  |
| regexp_q29 | 469.028 | 471.115 | 1.004 | 1.004 | 1.000 |  |
| regexp_substring_host | 525.874 | 527.617 | 1.003 | 1.003 | 1.000 |  |

Runs: base pg-regexp-DgSGto; candidate pg-regexp-p7o1TC.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

