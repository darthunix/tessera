# A/B: f3a127296b427814905c76c4c599005c1c976bc3 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); times; 2 round(s) a side, base and candidate alternating; cases ^regexp_(trim_g|trim_url_g|word_bound|anchor_branch|q29_az|q29)$; repetitions 5; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's time over the base's; below 1 is less. `min` compares the least time of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 2% by its minimum and by its median beyond the control.

## regexp

| case | base, ms | candidate, ms | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_anchor_branch | 107.280 | 13.300 | 0.122 | 0.124 | 1.006 | faster |
| regexp_q29 | 17.608 | 17.738 | 1.011 | 1.007 | 1.006 |  |
| regexp_q29_az | 478.150 | 17.728 | 0.037 | 0.037 | 1.002 | faster |
| regexp_trim_g | 87.078 | 39.789 | 0.453 | 0.457 | 0.999 | faster |
| regexp_trim_url_g | 115.763 | 69.949 | 0.604 | 0.604 | 0.997 | faster |
| regexp_word_bound | 52.398 | 5.128 | 0.097 | 0.098 | 0.998 | faster |

Runs: base pg-regexp-TVYK8U, pg-regexp-GMJmuK; candidate pg-regexp-xDlzWK, pg-regexp-5ZOm9e.

