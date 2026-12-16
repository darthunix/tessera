# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT -falign-functions=64; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## indexjoin

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| anti_both_sides | 8.232 | 8.240 | 0.997 | 1.001 | 1.010 |  |
| anti_fifth | 7.111 | 7.081 | 0.999 | 0.996 | 1.000 |  |
| anti_miss | 9.729 | 9.717 | 0.991 | 0.999 | 1.002 |  |
| anti_none | 6.598 | 6.624 | 0.999 | 1.004 | 0.995 |  |
| clustered | 20.896 | 20.869 | 0.993 | 0.999 | 1.000 |  |
| cross_type | 7.047 | 7.064 | 1.001 | 1.002 | 1.018 |  |
| date_key | 7.186 | 7.176 | 0.998 | 0.999 | 1.010 |  |
| few | 3.784 | 3.786 | 1.000 | 1.001 | 1.006 |  |
| four | 5.000 | 4.988 | 0.996 | 0.998 | 0.997 |  |
| hot_key | 964.380 | 969.015 | 0.991 | 1.005 | 1.002 |  |
| left_miss | 10.258 | 10.237 | 0.992 | 0.998 | 1.001 |  |
| pk | 7.207 | 7.231 | 0.991 | 1.003 | 1.021 |  |
| pk_20k | 18.383 | 18.116 | 0.972 | 0.985 | 1.016 | faster |
| pk_shuffled | 19.318 | 19.830 | 1.015 | 1.026 | 0.982 | **slower** |
| repeated | 11.379 | 11.770 | 1.004 | 1.034 | 0.999 |  |
| scattered | 9.651 | 9.781 | 1.018 | 1.013 | 0.992 | **slower** |
| semi_all | 10.422 | 10.359 | 0.990 | 0.994 | 0.999 |  |
| semi_fifth | 7.092 | 7.086 | 0.995 | 0.999 | 1.000 |  |
| semi_pk | 6.913 | 6.879 | 1.014 | 0.995 | 1.009 |  |
| semi_shuffled | 16.444 | 16.822 | 0.999 | 1.023 | 0.996 |  |
| semi_three_fifths | 7.299 | 7.265 | 0.999 | 0.995 | 0.999 |  |
| sparse | 13.755 | 15.152 | 1.048 | 1.102 | 0.998 | **slower** |
| text_key | 22.393 | 22.366 | 1.003 | 0.999 | 1.003 |  |

Runs: base pg-indexjoin-SFfuqp, pg-indexjoin-54pzbl; candidate pg-indexjoin-bRmwDo, pg-indexjoin-GWce0V.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

