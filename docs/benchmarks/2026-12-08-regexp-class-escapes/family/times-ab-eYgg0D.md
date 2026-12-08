# A/B: WORKTREE@96d2c5a974f6cced4f9e34e460f4be64a74ffed3 against 84b18736a42134eb2e1bfea2857525cdac9754ec

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); times; 2 round(s) a side, base and candidate alternating; cases ^regexp_class_(word_(piece|utf8|icu|scripts|scripts_c)|alpha_g|space_g|space_utf8_g)$; repetitions 5; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's time over the base's; below 1 is less. `min` compares the least time of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 2% by its minimum and by its median beyond the control.

## regexp

| case | base, ms | candidate, ms | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_class_alpha_g | 584.926 | 278.226 | 0.471 | 0.476 | 1.045 | faster |
| regexp_class_space_g | 244.200 | 116.997 | 0.474 | 0.479 | 1.059 | faster |
| regexp_class_space_utf8_g | 246.502 | 120.240 | 0.475 | 0.488 | 1.041 | faster |
| regexp_class_word_icu | 430.116 | 27.645 | 0.064 | 0.064 | 1.011 | faster |
| regexp_class_word_piece | 424.037 | 27.503 | 0.066 | 0.065 | 1.011 | faster |
| regexp_class_word_scripts | 125.382 | 20.206 | 0.161 | 0.161 | 1.031 | faster |
| regexp_class_word_scripts_c | 128.742 | 32.092 | 0.251 | 0.249 | 1.008 | faster |
| regexp_class_word_utf8 | 427.714 | 28.070 | 0.064 | 0.066 | 1.006 | faster |

Runs: base pg-regexp-ftRrxC, pg-regexp-N9Q26i; candidate pg-regexp-rX3usE, pg-regexp-yGss8z.

