# A/B: f3a127296b427814905c76c4c599005c1c976bc3 against 99a4ba04580933627c7f9bb308988e15ff23332d

PostgreSQL 19 (/Users/darthunix/git/tessera-regexp-constraints/target/pg19/bin/pg_config); cycles counted by pg_pmu; 2 round(s) a side, base and candidate alternating; cases ^(regexp_word_bound(_utf8|_scripts)?|regexp_word)$; repetitions 3; workers 0; COPT none; Now drawing from 'AC Power'.

Each ratio is the candidate's count of cycles over the base's; below 1 is less. `min` compares the least count of cycles of any run, `median` the mean of the runs' medians, `control` the medians of mode off, without Tessera, which move with the machine, not with the change. A case is flagged when it moves past 1% by its minimum and by its median beyond the control.

`disk` compares the kB the plan's nodes report written to disk (Disk Usage, which the core's sort and hash join do not print), where either side wrote any, and is flagged past the same threshold where every count of a side wrote the same; with parallel workers it varies and is not judged. A case is counted fairly only where all its counts on both sides ran one plan shape: EXPLAIN ANALYZE counts the rows of a row-wise node one by one and of a batch node batch by batch. A case whose plans differ has no ratio and is marked `plan differs`, and one whose control's plans differ has no control.

## regexp

| case | base, M cycles | candidate, M cycles | min | median | control | |
|---|---:|---:|---:|---:|---:|---|
| regexp_word | 21.041 | 21.822 | 1.028 | 1.037 | 0.998 | **slower** |
| regexp_word_bound | 236.722 | 22.365 | 0.094 | 0.094 | 1.002 | faster |
| regexp_word_bound_scripts | 284.956 | 300.457 | 1.053 | 1.054 | 0.984 | **slower** |
| regexp_word_bound_utf8 | 235.964 | 24.917 | 0.105 | 0.106 | 0.999 | faster |

Runs: base pg-regexp-JNEt98, pg-regexp-ioRuBT; candidate pg-regexp-li6q86, pg-regexp-FJ3l8A.

Cycles move with memory, the processor's state and the code's place, as a time does: count the instructions of the case too (--counters without --cycles), and where they did not move, compare the machine code's places (tessera-bench --disasm --module nodes --function NAME).

