# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## index

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| bm_both | 16.254 | 16.871 | 1.031 | 1.038 | 1.102 |  |
| bm_dense | 43.464 | 44.514 | 1.011 | 1.024 | 1.036 |  |
| bm_either | 20.008 | 21.327 | 1.008 | 1.066 | 1.072 |  |
| bm_mid | 19.150 | 19.236 | 0.989 | 1.004 | 1.026 | faster |
| bm_rows | 18.801 | 18.690 | 1.006 | 0.994 | 1.020 |  |
| bm_sparse | 10.386 | 10.435 | 1.019 | 1.005 | 0.987 | **slower** |
| bm_third | 47.209 | 47.574 | 1.001 | 1.008 | 1.027 |  |
| brin_month | 2.810 | 2.719 | 0.978 | 0.968 | 1.001 | faster |
| brin_months | 13.230 | 12.760 | 0.983 | 0.964 | 0.998 | faster |
| brin_rows | 1.809 | 1.760 | 0.997 | 0.973 | 1.018 |  |
| brin_week | 1.316 | 1.282 | 0.971 | 0.974 | 0.984 |  |
| ios_count | 15.189 | 15.082 | 1.001 | 0.993 | 0.996 |  |
| ios_fifth | 30.640 | 35.599 | 1.004 | 1.162 | 1.065 |  |
| ios_group | 17.330 | 17.226 | 0.996 | 0.994 | 1.048 |  |
| ios_half | 40.610 | 42.108 | 1.015 | 1.037 | 1.035 |  |
| ios_order | 7.865 | 9.246 | 1.021 | 1.176 | 1.107 | **slower** |
| ios_rows | 7.468 | 7.984 | 1.038 | 1.069 | 0.979 | **slower** |
| ios_sparse | 1.563 | 1.608 | 1.009 | 1.029 | 1.031 |  |
| ios_sum | 15.512 | 16.698 | 1.043 | 1.076 | 1.006 | **slower** |
| ix_filter | 9.843 | 9.860 | 1.003 | 1.002 | 0.984 |  |
| ix_half | 43.860 | 44.914 | 1.017 | 1.024 | 0.994 | **slower** |
| ix_order | 8.121 | 8.193 | 1.004 | 1.009 | 0.995 |  |
| ix_range | 18.555 | 18.435 | 1.008 | 0.994 | 0.992 |  |
| ix_rows | 8.495 | 8.403 | 0.990 | 0.989 | 0.989 |  |
| ix_short | 5.482 | 5.465 | 1.007 | 0.997 | 0.999 |  |
| ix_third | 40.727 | 41.213 | 1.024 | 1.012 | 1.025 |  |

Runs: base pg-index-1hAXEm, pg-index-N68Ddf; candidate pg-index-tCkuJN, pg-index-2miahu.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

