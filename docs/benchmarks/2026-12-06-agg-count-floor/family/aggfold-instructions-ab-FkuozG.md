# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(twin_|many_); repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M instructions | candidate, M instructions | min | median | control | disk | |
|---|---:|---:|---:|---:|---:|---:|---|
| many_200 | 21251.952 | 21251.820 | 1.000 | 1.000 | 1.000 | – |  |
| many_200_k37 | 37163.682 | 37191.862 | 1.001 | 1.001 | 1.000 | – |  |
| many_65 | 7039.895 | 7039.877 | 1.000 | 1.000 | 1.000 | – |  |
| many_65_k37 | 12620.452 | 12630.962 | 1.001 | 1.001 | 1.000 | – |  |
| many_65_spill | 48207.090 | 48242.631 | 1.001 | 1.001 | 1.000 | 1.000 |  |
| twin_distinct_int4_k37 | 2166.059 | 2168.487 | 1.001 | 1.001 | 0.999 | 1.000 |  |
| twin_kinds_int4 | 305.809 | 305.830 | 1.000 | 1.000 | 1.000 | – |  |
| twin_ten_abs | 406.779 | 407.009 | 1.001 | 1.001 | 1.000 | – |  |
| twin_ten_int2 | 294.331 | 294.344 | 1.000 | 1.000 | 1.000 | – |  |
| twin_ten_int4 | 305.812 | 305.824 | 1.000 | 1.000 | 1.000 | – |  |
| twin_ten_int4_k37 | 1215.110 | 1217.579 | 1.002 | 1.002 | 1.000 | – |  |
| twin_ten_int4_m1m | 3531.047 | 3535.997 | 1.001 | 1.001 | 1.001 | 1.000 |  |
| twin_ten_int4_spill | 3533.371 | 3534.020 | 0.999 | 1.000 | 1.000 | 1.000 |  |
| twin_ten_int8 | 317.112 | 317.123 | 1.000 | 1.000 | 1.000 | – |  |
| twin_ten_numeric | 640.844 | 640.850 | 1.000 | 1.000 | 1.000 | – |  |
| twin_ten_numeric_m1m | 16542.035 | 16537.636 | 1.000 | 1.000 | 1.000 | 1.000 |  |
| twin_two_int4 | 243.486 | 243.485 | 1.000 | 1.000 | 1.000 | – |  |

Runs: base pg-aggfold-DDmzdK; candidate pg-aggfold-c4QCA3.

