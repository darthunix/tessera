# A/B: WORKTREE@96d2c5a974f6cced4f9e34e460f4be64a74ffed3 against 84b18736a42134eb2e1bfea2857525cdac9754ec

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(class_space_g|space_g|class_space_utf8_g)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_class_space_g | 1099.105 | 515.922 | 0.473 | 0.469 | 0.986 | faster |
| regexp_class_space_utf8_g | 1100.149 | 520.686 | 0.470 | 0.473 | 0.971 | faster |
| regexp_space_g | 519.652 | 517.670 | 0.991 | 0.996 | 0.989 |  |

Runs: base pg-regexp-9xEk4X, pg-regexp-6tYUI5; candidate pg-regexp-G3YVOQ, pg-regexp-a2M27E.

