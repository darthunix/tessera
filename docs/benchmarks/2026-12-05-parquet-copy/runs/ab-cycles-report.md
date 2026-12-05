# A/B: WORKTREE@faf35bc4c0e9e3bd5d50fd58ad0be112475ada10 against de15a006e4dd50aa6fbdeb237f6ce13c5ad95a98

PostgreSQL 19 (/Users/darthunix/git/tessera-copy/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 11; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## copy

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| codes_table | 307.094 | 279.383 | 0.934 | 0.910 | 0.995 | faster |
| mixed_query | 365.731 | 285.080 | 0.775 | 0.779 | 0.949 | faster |
| mixed_table | 371.274 | 282.028 | 0.758 | 0.760 | 0.963 | faster |
| narrow_half | 549.378 | 351.898 | 0.620 | 0.641 | 0.977 | faster |
| narrow_plain_query | 961.164 | 602.473 | 0.599 | 0.627 | 0.996 | faster |
| narrow_plain_table | 978.438 | 579.678 | 0.588 | 0.592 | 0.972 | faster |
| narrow_query | 984.988 | 605.711 | 0.608 | 0.615 | 0.983 | faster |
| narrow_table | 991.691 | 600.965 | 0.610 | 0.606 | 0.995 | faster |
| urls_plain_query | 56.185 | 55.290 | 0.977 | 0.984 | 0.866 |  |
| urls_plain_table | 57.328 | 55.407 | 0.953 | 0.966 | 0.877 |  |
| urls_query | 133.326 | 132.208 | 0.982 | 0.992 | 0.805 |  |
| urls_table | 134.405 | 131.804 | 0.989 | 0.981 | 0.876 |  |
| wide_query | 1807.740 | 681.511 | 0.372 | 0.377 | 0.987 | faster |
| wide_table | 1795.828 | 697.607 | 0.373 | 0.388 | 0.951 | faster |

Runs: base pg-copy-CdWoOx, pg-copy-MWSQ22; candidate pg-copy-PaZTm6, pg-copy-XejqjJ.

