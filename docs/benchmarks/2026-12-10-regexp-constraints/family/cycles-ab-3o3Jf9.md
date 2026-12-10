# A/B: ccb7b8fd1c860359c77909ecf1d6a070f29a754b against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(q29|host|like_q29|match_host|substring_host)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_host | 95.545 | 94.802 | 0.988 | 0.992 | 0.976 |  |
| regexp_like_q29 | 32.810 | 32.455 | 1.035 | 0.989 | 0.990 |  |
| regexp_match_host | 186.945 | 186.688 | 0.999 | 0.999 | 0.994 |  |
| regexp_q29 | 78.869 | 78.530 | 1.004 | 0.996 | 0.977 |  |
| regexp_substring_host | 93.409 | 89.779 | 0.972 | 0.961 | 0.983 | faster |

Runs: base pg-regexp-UGxaN1, pg-regexp-Y9lofX; candidate pg-regexp-egkArF, pg-regexp-rvJtFo.

