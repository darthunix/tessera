# A/B: WORKTREE@de9474e4a73a570103ec493cbaa61f0dda78823f against cc9e1c49147d428dfe6f09e35432003b0e190260

PostgreSQL 19 (/Users/darthunix/git/tessera-duckdb/target/pg19/bin/pg_config); times; 2 round(s) a side, base and candidate alternating; cases ^regexp_(ci_(filter_path|like_q29|word|c_utf8|beyond_ascii|cases_ascii|match_piece)|filter_path|like_q29|word|match_piece)$; repetitions 11; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's time over the base's; below 1 is less. `min` compares the least time of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 2% by its minimum and by its median beyond the control.

## regexp

| case | base, ms | candidate, ms | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_ci_beyond_ascii | 48.929 | 7.514 | 0.152 | 0.154 | 1.011 | faster |
| regexp_ci_c_utf8 | 70.501 | 7.421 | 0.104 | 0.105 | 1.015 | faster |
| regexp_ci_cases_ascii | 57.179 | 7.340 | 0.125 | 0.128 | 1.010 | faster |
| regexp_ci_filter_path | 70.410 | 7.393 | 0.104 | 0.105 | 1.008 | faster |
| regexp_ci_like_q29 | 125.941 | 7.359 | 0.057 | 0.058 | 1.012 | faster |
| regexp_ci_match_piece | 612.030 | 27.399 | 0.045 | 0.045 | 1.014 | faster |
| regexp_ci_word | 48.418 | 5.716 | 0.117 | 0.118 | 1.008 | faster |
| regexp_filter_path | 5.498 | 5.548 | 1.005 | 1.009 | 1.009 |  |
| regexp_like_q29 | 7.214 | 7.308 | 1.011 | 1.013 | 1.007 |  |
| regexp_match_piece | 27.090 | 27.444 | 1.015 | 1.013 | 1.018 |  |
| regexp_word | 4.770 | 4.834 | 1.008 | 1.013 | 1.015 |  |

Runs: base pg-regexp-FtcJub, pg-regexp-VLBchN; candidate pg-regexp-0NhjC1, pg-regexp-zA3ve5.

