# A/B: WORKTREE@96d2c5a974f6cced4f9e34e460f4be64a74ffed3 against 84b18736a42134eb2e1bfea2857525cdac9754ec

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^regexp_(class_word_(piece|utf8|icu)|match_piece)$; repetitions 3; workers 0; COPT none; Now drawing from 'Battery Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_class_word_icu | 1886.950 | 123.291 | 0.065 | 0.065 | 0.999 | faster |
| regexp_class_word_piece | 1882.229 | 123.256 | 0.065 | 0.065 | 0.997 | faster |
| regexp_class_word_utf8 | 1878.731 | 122.028 | 0.065 | 0.065 | 0.995 | faster |
| regexp_match_piece | 122.487 | 127.856 | 0.995 | 1.044 | 0.990 |  |

Runs: base pg-regexp-EaD2Kn, pg-regexp-RvyfRN; candidate pg-regexp-K7BydC, pg-regexp-uTkExA.

