# A/B: b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## anykey

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| any_distinct | 394.073 | 394.485 | 1.001 | 1.001 | 1.000 |  |
| any_join_numeric | 1989.994 | 1990.161 | 1.000 | 1.000 | 1.000 |  |
| any_join_semi | 1469.259 | 1469.241 | 1.000 | 1.000 | 1.000 |  |
| any_join_text | 1367.132 | 1367.154 | 1.000 | 1.000 | 1.000 |  |
| any_join_two | 1687.287 | 1687.288 | 1.000 | 1.000 | 1.000 |  |
| any_numeric | 453.718 | 454.084 | 1.001 | 1.001 | 1.000 |  |
| any_text_agg | 387.545 | 387.971 | 1.001 | 1.001 | 1.000 |  |
| any_text_col | 495.485 | 495.907 | 1.001 | 1.001 | 1.000 |  |
| any_text_few | 360.293 | 360.670 | 1.001 | 1.001 | 1.000 |  |
| any_union | 759.985 | 760.806 | 1.001 | 1.001 | 1.000 |  |

Runs: base pg-anykey-NirAYg; candidate pg-anykey-bPWAla.

