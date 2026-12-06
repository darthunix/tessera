# A/B: WORKTREE@41a14d3983e9c2954fa89b40bc59d595067e6c7a against 41a14d3983e9c2954fa89b40bc59d595067e6c7a

PostgreSQL 19 (/Users/darthunix/git/tessera-numeric-reading/target/pg19/bin/pg_config); cycles counted by pg_pmu; 10 round(s) a side, base and candidate alternating; cases ^(twin_ten_numeric|fold_ten_numeric|twin_ten_int4|g_max_numeric_col|g_sum_numeric)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## aggfold

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| fold_ten_numeric | 84.296 | 85.112 | 1.000 | 1.010 | 1.005 |  |
| twin_ten_int4 | 54.742 | 54.905 | 0.995 | 1.003 | 1.004 |  |
| twin_ten_numeric | 85.421 | 85.069 | 0.989 | 0.996 | 1.014 | faster |

Runs: base pg-aggfold-7KrJkM, pg-aggfold-KaVkKh, pg-aggfold-DwuyMd, pg-aggfold-f6h1Su, pg-aggfold-rar1OL, pg-aggfold-FEwK3R, pg-aggfold-GzREmh, pg-aggfold-gsvTyW, pg-aggfold-95Lh4Y, pg-aggfold-0BMQsF; candidate pg-aggfold-c3xq6Y, pg-aggfold-OxEkJn, pg-aggfold-wlqTyW, pg-aggfold-hiwGP8, pg-aggfold-phcRfc, pg-aggfold-zP70Ka, pg-aggfold-ntFva7, pg-aggfold-E1BbaD, pg-aggfold-4qID2G, pg-aggfold-XTOkgd.

## anyagg

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| g_max_numeric_col | 96.898 | 96.330 | 1.017 | 0.994 | 0.983 | **slower** |
| g_sum_numeric | 13.931 | 13.981 | 1.001 | 1.004 | 1.002 |  |

Runs: base pg-anyagg-hz3tKy, pg-anyagg-XkrFuJ, pg-anyagg-ziiQph, pg-anyagg-aUmCe2, pg-anyagg-Iml77M, pg-anyagg-GsKgbA, pg-anyagg-XAudmv, pg-anyagg-oZdbDZ, pg-anyagg-FbWBt8, pg-anyagg-fOKgF2; candidate pg-anyagg-2st8lN, pg-anyagg-om7zDM, pg-anyagg-oqvt6E, pg-anyagg-HfBprt, pg-anyagg-X0lANu, pg-anyagg-on1K0n, pg-anyagg-l3m8mi, pg-anyagg-ssTzgD, pg-anyagg-wrDxD2, pg-anyagg-0mQHLP.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

