# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); cycles counted by pg_pmu; 3 round(s) a side, base and candidate alternating; cases ^(sparse|pk_shuffled|repeated|scattered|semi_shuffled|pk)$; repetitions 3; workers 0; COPT -falign-functions=64; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## indexjoin

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| pk | 7.166 | 7.343 | 1.016 | 1.025 | 0.998 | **slower** |
| pk_shuffled | 19.209 | 19.110 | 1.006 | 0.995 | 0.985 |  |
| repeated | 11.355 | 11.402 | 1.003 | 1.004 | 1.004 |  |
| scattered | 9.933 | 9.647 | 0.993 | 0.971 | 0.992 |  |
| semi_shuffled | 16.452 | 16.861 | 1.005 | 1.025 | 1.038 |  |
| sparse | 13.763 | 13.491 | 0.983 | 0.980 | 0.981 |  |

Runs: base pg-indexjoin-yn0qvd, pg-indexjoin-HFFWoU, pg-indexjoin-kIHE0Y; candidate pg-indexjoin-o9DxES, pg-indexjoin-m5A6oe, pg-indexjoin-x1GNII.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

