# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(fold_|guard_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M instructions | candidate, M instructions | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| fold_distinct_int4_k37 | 2186.740 | 2187.719 | 1.000 | 1.000 | 1.000 | 1.000 |  |
| fold_kinds_int4 | 326.211 | 326.206 | 1.000 | 1.000 | 1.000 | – |  |
| fold_mixed | 1305.696 | 1305.712 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_abs | 427.388 | 427.178 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_int2 | 294.164 | 294.211 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_int4 | 263.881 | 263.887 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_int4_k37 | 1008.913 | 1011.115 | 1.002 | 1.002 | 1.000 | – |  |
| fold_ten_int4_m1m | 4721.779 | 4721.997 | 1.000 | 1.000 | 0.999 | 1.000 |  |
| fold_ten_int4_spill | 4719.962 | 4721.658 | 1.000 | 1.000 | 1.000 | 1.000 |  |
| fold_ten_int8 | 271.339 | 271.337 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_numeric | 640.885 | 640.874 | 1.000 | 1.000 | 1.000 | – |  |
| fold_ten_numeric_m1m | 13928.446 | 13930.950 | 1.000 | 1.000 | 1.000 | 1.000 |  |
| fold_two_int4 | 263.842 | 263.844 | 1.000 | 1.000 | 1.000 | – |  |
| guard_float | 3802.686 | 3802.699 | 1.000 | 1.000 | 1.000 | – |  |
| guard_lone | 270.378 | 270.384 | 1.000 | 1.000 | 1.000 | – |  |
| guard_parallel | 263.881 | 263.886 | 1.000 | 1.000 | 1.000 | – |  |
| guard_tie | 312.169 | 312.167 | 1.000 | 1.000 | 1.000 | – |  |

Runs: base pg-aggfold-8PuijI; candidate pg-aggfold-VJasHO.

