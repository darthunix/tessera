# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## index

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| bm_both | 53.319 | 53.323 | 1.000 | 1.000 | 1.000 |  |
| bm_dense | 249.687 | 249.696 | 1.000 | 1.000 | 1.000 |  |
| bm_either | 67.887 | 67.875 | 1.000 | 1.000 | 1.000 |  |
| bm_mid | 83.050 | 83.050 | 1.000 | 1.000 | 1.000 |  |
| bm_rows | 78.862 | 78.862 | 1.000 | 1.000 | 1.000 |  |
| bm_sparse | 39.964 | 39.949 | 1.000 | 1.000 | 1.000 |  |
| bm_third | 267.501 | 267.505 | 1.000 | 1.000 | 1.000 |  |
| brin_month | 19.560 | 19.560 | 1.000 | 1.000 | 1.000 |  |
| brin_months | 89.083 | 89.079 | 1.000 | 1.000 | 1.000 |  |
| brin_rows | 12.720 | 12.720 | 1.000 | 1.000 | 1.000 |  |
| brin_week | 9.040 | 9.040 | 1.000 | 1.000 | 1.000 |  |
| ios_count | 107.820 | 107.828 | 1.000 | 1.000 | 1.000 |  |
| ios_fifth | 215.508 | 215.515 | 1.000 | 1.000 | 1.000 |  |
| ios_group | 122.864 | 122.864 | 1.000 | 1.000 | 1.000 |  |
| ios_half | 232.313 | 232.316 | 1.000 | 1.000 | 1.000 |  |
| ios_order | 56.646 | 56.646 | 1.000 | 1.000 | 1.000 |  |
| ios_rows | 53.736 | 53.736 | 1.000 | 1.000 | 1.000 |  |
| ios_sparse | 10.934 | 10.934 | 1.000 | 1.000 | 1.000 |  |
| ios_sum | 110.859 | 110.853 | 1.000 | 1.000 | 1.000 |  |
| ix_filter | 65.922 | 65.922 | 1.000 | 1.000 | 1.000 |  |
| ix_half | 272.152 | 272.159 | 1.000 | 1.000 | 1.000 |  |
| ix_order | 58.789 | 58.811 | 1.000 | 1.000 | 1.000 |  |
| ix_range | 125.791 | 125.793 | 1.000 | 1.000 | 1.000 |  |
| ix_rows | 58.339 | 58.339 | 1.000 | 1.000 | 1.000 |  |
| ix_short | 37.540 | 37.540 | 1.000 | 1.000 | 1.000 |  |
| ix_third | 249.528 | 249.528 | 1.000 | 1.000 | 1.000 |  |

Runs: base pg-index-feA1Qp; candidate pg-index-7rp9hc.

