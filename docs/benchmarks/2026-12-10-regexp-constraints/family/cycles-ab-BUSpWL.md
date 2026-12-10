# A/B: ccb7b8fd1c860359c77909ecf1d6a070f29a754b against 77331ce18c2832c9243ee0992db061e848180a40

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(word|filter_path|start|match_piece)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_filter_path | 24.527 | 24.925 | 1.029 | 1.016 | 1.025 |  |
| regexp_match_piece | 122.400 | 124.666 | 1.003 | 1.019 | 1.008 |  |
| regexp_start | 203.994 | 209.272 | 1.012 | 1.026 | 1.001 | **slower** |
| regexp_word | 21.009 | 21.299 | 1.014 | 1.014 | 1.021 |  |

Runs: base pg-regexp-68t6YP, pg-regexp-jCDDYe; candidate pg-regexp-C4doxG, pg-regexp-M6wMTu.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

