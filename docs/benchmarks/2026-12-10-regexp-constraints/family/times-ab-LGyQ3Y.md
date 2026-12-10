# A/B: f3a127296b427814905c76c4c599005c1c976bc3 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); times; 2 round(s) a side, base and candidate alternating; cases ^regexp_word_bound_(utf8|scripts|absent)$; repetitions 5; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's time over the base's; below 1 is less. `min` compares the least time of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 2% by its minimum and by its median beyond the control.

## regexp

| case | base, ms | candidate, ms | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_word_bound_absent | 65.637 | 4.810 | 0.072 | 0.073 | 1.012 | faster |
| regexp_word_bound_scripts | 62.687 | 66.641 | 1.057 | 1.063 | 1.007 | **slower** |
| regexp_word_bound_utf8 | 52.251 | 5.654 | 0.107 | 0.108 | 1.004 | faster |

Runs: base pg-regexp-YoY6gs, pg-regexp-xbrWMe; candidate pg-regexp-UYEiwH, pg-regexp-bneaoM.

Measure a flagged case again alone and longer (--cases, --repetitions 101); if it stays, --copt=-falign-functions=64 tells whether it is the code's place.

