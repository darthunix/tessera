# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(fold_|guard_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| fold_distinct_int4_k37 | 457.534 | 460.330 | 1.005 | 1.006 | 1.004 | 1.000 |  |
| fold_kinds_int4 | 57.997 | 57.664 | 0.995 | 0.994 | 0.981 | – |  |
| fold_mixed | 182.658 | 187.963 | 1.014 | 1.029 | 1.014 | – | **slower** |
| fold_ten_abs | 76.434 | 76.434 | 1.000 | 1.000 | 0.998 | – |  |
| fold_ten_int2 | 52.279 | 52.615 | 1.007 | 1.006 | 1.031 | – |  |
| fold_ten_int4 | 45.173 | 45.395 | 0.992 | 1.005 | 0.998 | – |  |
| fold_ten_int4_k37 | 156.062 | 154.353 | 0.991 | 0.989 | 1.002 | – |  |
| fold_ten_int4_m1m | 783.426 | 773.967 | 0.988 | 0.988 | 1.018 | 1.000 | faster |
| fold_ten_int4_spill | 777.652 | 774.533 | 0.995 | 0.996 | 1.000 | 1.000 |  |
| fold_ten_int8 | 42.238 | 42.181 | 0.996 | 0.999 | 1.018 | – |  |
| fold_ten_numeric | 83.209 | 84.972 | 1.018 | 1.021 | 0.987 | – | **slower** |
| fold_ten_numeric_m1m | 2048.242 | 2054.188 | 0.999 | 1.003 | 0.991 | 1.000 |  |
| fold_two_int4 | 45.516 | 45.316 | 1.000 | 0.996 | 1.009 | – |  |
| guard_float | 470.453 | 464.471 | 0.990 | 0.987 | 0.996 | – |  |
| guard_lone | 47.729 | 48.357 | 1.013 | 1.013 | 0.998 | – | **slower** |
| guard_parallel | 45.467 | 45.219 | 0.994 | 0.995 | 1.007 | – |  |
| guard_tie | 51.876 | 52.799 | 1.017 | 1.018 | 1.008 | – |  |

Runs: base pg-aggfold-qtGU9s; candidate pg-aggfold-9HQLco.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

