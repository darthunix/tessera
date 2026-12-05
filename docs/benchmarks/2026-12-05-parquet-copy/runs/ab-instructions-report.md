# A/B: WORKTREE@faf35bc4c0e9e3bd5d50fd58ad0be112475ada10 against de15a006e4dd50aa6fbdeb237f6ce13c5ad95a98

PostgreSQL 19 (/Users/darthunix/git/tessera-copy/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 11; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## copy

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| codes_table | 1825.592 | 1701.352 | 0.931 | 0.932 | 1.000 | faster |
| mixed_query | 1682.543 | 1424.000 | 0.846 | 0.846 | 1.000 | faster |
| mixed_table | 1682.047 | 1424.473 | 0.847 | 0.847 | 1.000 | faster |
| narrow_half | 2417.734 | 1854.508 | 0.766 | 0.767 | 0.999 | faster |
| narrow_plain_query | 4318.479 | 3201.619 | 0.743 | 0.741 | 1.000 | faster |
| narrow_plain_table | 4322.333 | 3202.675 | 0.743 | 0.741 | 1.000 | faster |
| narrow_query | 4367.019 | 3246.882 | 0.744 | 0.744 | 0.999 | faster |
| narrow_table | 4369.854 | 3248.068 | 0.743 | 0.743 | 1.000 | faster |
| urls_plain_query | 239.323 | 246.823 | 1.038 | 1.031 | 1.003 | **slower** |
| urls_plain_table | 238.731 | 246.577 | 1.030 | 1.033 | 1.000 | **slower** |
| urls_query | 409.059 | 413.287 | 0.999 | 1.010 | 1.000 |  |
| urls_table | 409.801 | 411.615 | 0.997 | 1.004 | 1.000 |  |
| wide_query | 6469.550 | 2709.719 | 0.419 | 0.419 | 1.000 | faster |
| wide_table | 6467.363 | 2710.347 | 0.419 | 0.419 | 1.000 | faster |

Runs: base pg-copy-Zq1tyl; candidate pg-copy-lEedc2.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

