# A/B: b330b42f1edd3e0701af96f25c9d89715a4788e6 against 94b1dd4755802a9ef32d34c0021502552accb9a0

PostgreSQL 19 (/Users/darthunix/git/tessera-gg-parquet/target/pg-release/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases all; repetitions 3; workers 0; COPT -falign-functions=64; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## index

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| bm_both | 17.017 | 16.966 | 1.010 | 0.997 | 0.994 |  |
| bm_dense | 44.824 | 44.207 | 1.003 | 0.986 | 1.017 |  |
| bm_either | 20.066 | 21.948 | 1.013 | 1.094 | 1.079 | **slower** |
| bm_mid | 19.932 | 19.152 | 0.996 | 0.961 | 0.960 |  |
| bm_rows | 19.144 | 19.353 | 0.990 | 1.011 | 1.039 | faster |
| bm_sparse | 10.388 | 10.190 | 1.005 | 0.981 | 0.966 |  |
| bm_third | 48.024 | 47.257 | 0.986 | 0.984 | 0.999 | faster |
| brin_month | 2.944 | 2.821 | 0.935 | 0.958 | 1.005 | faster |
| brin_months | 12.662 | 12.856 | 0.993 | 1.015 | 1.001 |  |
| brin_rows | 1.804 | 1.910 | 1.084 | 1.059 | 1.000 | **slower** |
| brin_week | 1.310 | 1.263 | 0.997 | 0.964 | 0.989 |  |
| ios_count | 15.061 | 14.776 | 1.000 | 0.981 | 1.001 |  |
| ios_fifth | 30.503 | 29.776 | 0.980 | 0.976 | 0.996 | faster |
| ios_group | 17.133 | 16.914 | 0.988 | 0.987 | 0.990 |  |
| ios_half | 40.953 | 40.823 | 0.993 | 0.997 | 0.999 |  |
| ios_order | 7.951 | 7.729 | 0.977 | 0.972 | 1.013 | faster |
| ios_rows | 7.523 | 7.282 | 0.964 | 0.968 | 1.010 | faster |
| ios_sparse | 1.508 | 1.506 | 1.010 | 0.998 | 0.998 |  |
| ios_sum | 15.718 | 15.465 | 0.983 | 0.984 | 1.011 | faster |
| ix_filter | 11.011 | 9.894 | 0.995 | 0.899 | 0.993 |  |
| ix_half | 44.653 | 44.441 | 0.983 | 0.995 | 0.999 |  |
| ix_order | 8.124 | 8.234 | 1.013 | 1.014 | 0.997 | **slower** |
| ix_range | 18.626 | 18.559 | 1.002 | 0.996 | 1.004 |  |
| ix_rows | 8.471 | 8.411 | 0.997 | 0.993 | 1.000 |  |
| ix_short | 5.499 | 5.495 | 0.996 | 0.999 | 1.004 |  |
| ix_third | 41.861 | 40.906 | 0.989 | 0.977 | 0.995 | faster |

Runs: base pg-index-LaRTU6, pg-index-v3bmED; candidate pg-index-5aISqR, pg-index-AX8MHG.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

