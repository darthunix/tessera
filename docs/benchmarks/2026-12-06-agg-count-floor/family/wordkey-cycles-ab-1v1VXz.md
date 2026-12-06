# A/B: WORKTREE@b5d4af4e2d06cf52d1fac82f8d23b20948903e85 against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## wordkey

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| key_clock_filter | 49.631 | 49.242 | 1.000 | 0.992 | 1.014 |  |
| key_date_group | 100.510 | 98.559 | 0.983 | 0.981 | 1.005 | faster |
| key_date_join | 99.536 | 95.792 | 0.958 | 0.962 | 0.981 | faster |
| key_date_order | 183.385 | 181.142 | 0.995 | 0.988 | 1.005 |  |
| key_int2_group | 123.481 | 123.881 | 1.000 | 1.003 | 0.998 |  |
| key_money_group | 102.750 | 97.452 | 0.947 | 0.948 | 0.986 | faster |
| key_money_order | 205.638 | 203.671 | 0.990 | 0.990 | 0.999 |  |
| key_time_distinct | 84.273 | 83.553 | 0.994 | 0.991 | 0.997 |  |
| key_time_group | 96.453 | 97.223 | 1.008 | 1.008 | 0.989 |  |
| key_time_join | 96.168 | 94.030 | 0.984 | 0.978 | 0.995 | faster |
| key_ts_distinct | 92.513 | 90.851 | 0.987 | 0.982 | 1.015 | faster |
| key_ts_group | 105.567 | 105.094 | 0.999 | 0.996 | 1.002 |  |

Runs: base pg-wordkey-z4uiEm; candidate pg-wordkey-SEd4c8.

