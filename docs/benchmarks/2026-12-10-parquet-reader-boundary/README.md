# The Parquet reader's boundary, stage 1, 2026-12-08 to 2026-12-10

The count of stage 1 of the OpenSpec change `parquet-reader-boundary`.
Stage 1 moves the making of a batch's values out of the Parquet node:
the reader of a row group, in `crates/tessera-parquet`, now holds the
group's windows and makes the values of the rows a caller asks for, in
the caller's order. The node, the wrapper's rows and `ANALYZE` ask it.
The count asked whether a query of ClickBench takes more cycles than at
the base. Cycles decide, by the maintainer's rule; instructions stand
beside them.

- **Tessera**, release builds. The base is `0b4eb09c`, `main` at the
  branch's point. The end was counted as each way of the change's
  measurement plan was tried, from `557a961a`, way A, to `c9cb7470`,
  way A8, the build kept. The commits after it change tests, a tool
  and the mutants' settings alone. The ids here are those the runs
  measured; the branch was then rebased onto `main`, whose new commits
  touch no code of the reader or the node, and on it the ways are, in
  order, `ed26f67e`, `f01359fb`, `ffda001b`, `f106f6c9`, `aede82f6`,
  `66167067`, `65b85a6f` and `720836b0`, the same code.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu;
  `hits.parquet`, 99,997,496 rows in 226 row groups.
- **Method**: `cargo clickbench run --mode on --counters --tries 5
  --workers 0 --work-mem 2GB --queries <n>`, one query a run, the
  medians of the five readings each run keeps after one that warms up.
  A round ran the set on one side, then on the other, in one worktree
  switched to each side ([count.sh](clickbench/count.sh)); Tessera off
  and the other extra runs by [extra.sh](clickbench/extra.sh), which
  takes the mode, the workers and the timeout from the environment.
  Each way's chain of rounds is kept as it ran (`chain-*.sh`,
  `resume-*.sh`). A quiet check before each run waited for two checks
  10 s apart with no process above 60 per cent of a core.
- **The set**, 26 queries, each with what it reads: the change's design
  names them. Q3 and Q21 also ran with Tessera off, the wrapper's rows;
  Q3 and Q13 with four workers.
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains for every run,
  at the maintainer's word; the other sessions of the machine were
  told and quiet, a virtual machine of another session idle at about a
  tenth of a core during the last count.
- **Files**: [runs.txt](clickbench/runs.txt), every run in order with
  its id under `target/bench-runs/`, the pauses for other sessions and
  the rounds cut short; [readings.txt](clickbench/readings.txt), every
  reading of every run; [pairs.txt](clickbench/pairs.txt), every pair
  as `tessera-clickbench report` printed it; the settings
  ([pg_settings.txt](clickbench/pg_settings.txt)) and the libraries'
  hashes ([source-base.txt](clickbench/source-base.txt),
  [source-end.txt](clickbench/source-end.txt)) of the last pair.

## The ways

Each way was written into the change's design before it ran, with the
cause it answered and what it should give. Two pairs a way, the base
then the way, then both again ([pairs.txt](clickbench/pairs.txt)).
The set's sum of cycles, over the base:

- **A**, the design: 1.022, at 1.102 of the instructions. Q3 1.66, Q4
  1.65 and Q7 1.96: the group's ask walked the rows asked twice, a row
  at a time.
- **A2**, a run of rows set by words: 1.034. Many queries still 2 to
  12 per cent over.
- **A3**, one loop a kind of places, the window's own words zeroed:
  1.031 and 1.018.
- **A4**, rising rows held in a row take their places by count: 1.014
  and 1.005. Q3, Q4 and Q7 still 4 to 10 per cent over.
- **A5**, an ask zeroes and checks only the words it sets: 1.015 and
  1.010. Q3, Q4 and Q7 within 2 per cent; Q6 6 and 2 per cent over.
- **A6**, the loops over the rows kept apart, as in the base, and dense
  entries of the bytes form copied whole: 1.004 and 1.001. Q6 1.004
  and 1.000.
- **A7**, a whole window made into the caller's array: undone. The
  wrapper's excess stayed, and Q3, Q4 and Q7 took 3 to 5 per cent more
  cycles than the base.
- **A8**, dense rows copied whole, their `NULL` flags set a word of the
  mask at a time, dense text without an order of places: 0.994 and
  0.995, at 0.990 of the instructions. Kept.

## The build kept

A8 against the base, two pairs ([pairs.txt](clickbench/pairs.txt),
"A8"):

- Q3, Q4 and Q7, numbers of every row: 0.93 to 0.95 of the base's
  cycles, 0.85 to 0.87 of its instructions.
- Q6, the bytes form of every row: 0.966 in both pairs.
- Q2: 1.025 and 1.022, at 0.999 of the instructions; see below.
- Q20, Q40 and Q42 over 2 per cent in one pair alone, Q1, the control,
  1.020 and 0.986; every other query within 2 per cent in both.
- Q21 with Tessera off: 1.018 and 1.004, at the same instructions.
- Q3 with Tessera off: 1.045, 1.004, 1.048 and 1.044 in four pairs, at
  the same instructions, 151.6 G; see below.

## Q2 and the allocator of macOS

Q2, `COUNT(*)` under `AdvEngineID <> 0`, took 1 to 7 per cent more
cycles than the base in every pair since A6, at the same instructions.
Its code is the same on both sides. A profile of each side found the
excess in the frees of Arrow's arrays of the clause pass: macOS's
allocator hands a freed block to a deferred reclaim, which reads the
clock and zeroes the memory. The base's own readings of Q2 move
between 0.43 and 0.47 G from round to round. With the reclaim turned
off for the server, `MallocDeferredReclaim=0`, Q2 took 0.987 and
0.993 of the base's cycles ([pairs.txt](clickbench/pairs.txt), "Q2
with MallocDeferredReclaim=0").

## Q3 with Tessera off

The wrapper's rows ask the group for a window's values and copy them
out of the reader's array; the base made them in place. After A8 the
wrapper runs the base's instructions to 0.1 per cent, and Q3 still
takes 29.4 to 29.5 G cycles against the base's 28.1 to 28.3 in three
pairs of four. The loop that hands a row's attributes to the core lies
across a line of 64 bytes on both sides
([parquet.txt](disasm/parquet.txt), `_parquet_scan_next`). The cause
was not found. The maintainer took the excess on 2026-12-10, and the
roadmap's entry `parquet-wrapper-rows` holds it with the loop that
sets all 105 attributes of a row, 60 per cent of the query's
instructions, at the base as on the branch.

## Four workers

Q3 and Q13 with four workers, one pair at A6
([pairs.txt](clickbench/pairs.txt), "four workers"): Q3 1.037 at 0.989
of the instructions, Q13 1.003. A8 makes dense values cheaper still
and was not counted with workers.

## The paths

Each query of the set under `EXPLAIN (ANALYZE, TIMING off)` on both
sides ([explain.sh](clickbench/explain.sh),
[explain-base.txt](clickbench/explain-base.txt),
[explain-end.txt](clickbench/explain-end.txt)): the two files are the
same but for their first line, the same rows, `Row Groups Skipped` and
`Values Decoded` in each plan.

## The answers

`cargo clickbench check` of the set, Tessera on and pg_duckdb against
Tessera off, at A6 and at A8 ([check.txt](clickbench/check.txt)):
every answer the same.

## The machine code

`tessera-bench --base 0b4eb09c --disasm --module parquet`, the end at
`c9cb7470` ([parquet.txt](disasm/parquet.txt)): the reading path's
functions changed or moved into the group, as the change intends, and
the report gives the place of each in its lines of 64 bytes. The
frames of a batch's path ([frames.txt](disasm/frames.txt),
`tools/binary-stack-usage`) are no larger: the node's `batch_column`
704 bytes before and 448 after, `batch_bytes` 736 and 512, the
group's entries of values, text and bytes 336 to 560 against the old
entries' 400 to 832. Two frames off that path grew. The wrapper's
`read_window`, once a window, takes 448 and 592. `ANALYZE`'s
`sample_rows` takes 960 and 2832: its reading of a window, inlined,
keeps the places of the window's 1024 rows, 2 KiB, on the stack, once
a call of `ANALYZE`.

## The base against itself

The base ran in each of the eight rounds. Round against round, its
queries moved by up to 7 per cent, Q39 of 0.14 G by 15 between the
first two rounds, and its sum by 1 to 3
([pairs.txt](clickbench/pairs.txt), "the base against itself"): a pair
over 2 per cent in one pair alone is read as this spread.
