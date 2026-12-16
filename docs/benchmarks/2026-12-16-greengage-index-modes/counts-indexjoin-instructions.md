# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT -falign-functions=64; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## indexjoin

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| anti_both_sides | 51.727 | 51.731 | 1.000 | 1.000 | 1.000 |  |
| anti_fifth | 45.151 | 45.158 | 1.000 | 1.000 | 1.000 |  |
| anti_miss | 60.953 | 60.953 | 1.000 | 1.000 | 1.000 |  |
| anti_none | 43.110 | 43.117 | 1.000 | 1.000 | 1.000 |  |
| clustered | 118.231 | 118.302 | 1.000 | 1.001 | 1.000 |  |
| cross_type | 44.499 | 44.516 | 1.000 | 1.000 | 1.000 |  |
| date_key | 45.184 | 45.204 | 1.000 | 1.000 | 1.000 |  |
| few | 22.825 | 22.825 | 1.000 | 1.000 | 1.000 |  |
| four | 30.761 | 30.763 | 1.000 | 1.000 | 1.000 |  |
| hot_key | 6597.863 | 6597.883 | 1.000 | 1.000 | 1.000 |  |
| left_miss | 63.910 | 63.919 | 1.000 | 1.000 | 1.000 |  |
| pk | 44.290 | 44.310 | 1.000 | 1.000 | 1.000 |  |
| pk_20k | 108.845 | 108.884 | 1.000 | 1.000 | 0.999 |  |
| pk_shuffled | 72.811 | 72.815 | 1.000 | 1.000 | 1.000 |  |
| repeated | 67.910 | 67.910 | 1.000 | 1.000 | 1.000 |  |
| scattered | 51.040 | 51.305 | 1.005 | 1.005 | 1.000 |  |
| semi_all | 66.884 | 66.880 | 1.000 | 1.000 | 1.000 |  |
| semi_fifth | 45.093 | 45.101 | 1.000 | 1.000 | 1.000 |  |
| semi_pk | 42.883 | 42.899 | 1.000 | 1.000 | 1.000 |  |
| semi_shuffled | 73.877 | 73.873 | 1.000 | 1.000 | 1.000 |  |
| semi_three_fifths | 46.728 | 46.741 | 1.000 | 1.000 | 1.000 |  |
| sparse | 74.712 | 74.712 | 1.000 | 1.000 | 1.000 |  |
| text_key | 120.437 | 118.277 | 0.988 | 0.982 | 1.000 | faster |

Runs: base pg-indexjoin-Y72ZS6; candidate pg-indexjoin-LzogbX.

