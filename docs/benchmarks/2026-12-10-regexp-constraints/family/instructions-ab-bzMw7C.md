# A/B: f3a127296b427814905c76c4c599005c1c976bc3 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); instructions counted by pg_pmu; 1 round(s) a side, base and candidate alternating; cases ^(regexp_word_bound(_utf8|_scripts)?|regexp_word)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of instructions over the base's; below 1 is less. `min` compares the least count of instructions of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M instructions | candidate, M instructions | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_word | 131.294 | 131.498 | 1.001 | 1.002 | 1.000 |  |
| regexp_word_bound | 1300.215 | 134.833 | 0.104 | 0.104 | 1.000 | faster |
| regexp_word_bound_scripts | 1217.747 | 1282.079 | 1.053 | 1.053 | 1.000 | **slower** |
| regexp_word_bound_utf8 | 1301.226 | 145.514 | 0.112 | 0.112 | 1.000 | faster |

Runs: base pg-regexp-KHV8vd; candidate pg-regexp-B5Aihf.

A count does not move with the code's place: a flagged case runs more instructions. Compare the machine code of the functions it runs (tessera-bench --disasm --module nodes --function NAME); a change that trades instructions for memory is judged by time.

