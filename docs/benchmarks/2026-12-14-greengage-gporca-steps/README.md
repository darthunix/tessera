# Tessera's nodes in GPORCA's plans: the steps, 2026-12-14

The runs of the change `greengage-gporca` after each step of the
rewrite, against GPORCA alone, as its plan of measurement says:
Tessera on against off, both planned by GPORCA (`--gporca on,off`),
every answer the published one. The cluster, the machine and the data
are those of [the base](../2026-12-14-greengage-gporca/README.md).

- **Step 3.2** at aab3724e: a grouping in one stage as `TessAgg`, the
  scans below it read in batches.
- **Step 3.3** at 43338d24: groupings in two stages and over sorted
  input as well; and at 1da257f2, the same with the fix of the scan
  rewrite that its check of ClickBench's answers called for (below).
  1da257f2 has the tree b443262b, now f100dc61, had before the branch
  moved onto `main`.
- **Step 3.4** at 2f2ebfda: sorts and limits on the segments as well.
  The reviews of Fable and Codex then found faults the rewrite fixes
  in bfa14a69, 524b8194 and 666135dd; the checks at 666135dd give the
  plans and answers of 2f2ebfda (below).
- **Step 3.5** at 935dab24: GPORCA's hash joins as `TessHashJoin`, with
  the fixes its reviews called for (419392ac to 935dab24). The runs'
  tree held one more change, to the text of `docs/greengage.md`.

The branch then moved onto `main`, which changed no line of the code;
the tools' own files name each commit by its id before: a691317b for
aab3724e, 7d7ad4ce for 43338d24, b443262b for f100dc61, 07a66d03 for
2f2ebfda, 482840d1 for 666135dd, 6dbed7ca for 935dab24.

The threshold: no query slower with Tessera than with GPORCA alone by
more than 5 % beyond the spread of its pairs.

## TPC-H

`cargo tpch run --attach 7400 --gporca on,off`, one warm-up and 11
pairs in ABBA order; the ratio is the median with Tessera over the
median without it, with its 95 % interval.

- **3.2** ([tpch-3.2.md](tpch-3.2.md), run XH2meE): 22 answers the
  published ones; the geometric mean of the ratios 0.892, 0.779 over
  the 10 queries with Tessera's nodes; 9 faster by more than 3 %, none
  slower. Q04 0.317, Q13 0.585, Q18 0.609.
- **3.3** ([tpch-3.3.md](tpch-3.3.md), run 8qd4KX): 0.794, 0.786 over
  the 21 queries with Tessera's nodes; 9 faster, one slower by more
  than 3 %: Q10, 1.055 [1.024, 1.068]. Q01 0.291, Q06 0.666, Q17
  0.366. Repeated at 1da257f2 in 31 pairs
  ([tpch-3.3-repeat.md](tpch-3.3-repeat.md), run YNi7k6): Q10 0.997
  [0.983, 1.027], Q13 0.655, Q18 0.585. Q10's plan is the same in
  both steps, `TessAgg` over the core's joins through `TessPack`: the
  first figure was the machine's.
- **3.4** ([tpch-3.4.md](tpch-3.4.md), run PeB8OL): 0.782, 0.772 over
  the 21 queries with Tessera's nodes; 12 faster by more than 3 %, none
  slower. Q20 0.866 and Q11 0.930, whose plans gained a `TessSort`;
  Q22, 0.863, has an interval from 0.629 to 1.479.
- **3.5** ([tpch-3.5.md](tpch-3.5.md), run MM21qd): 0.431, 0.414 over
  the 21 queries with Tessera's nodes; 21 faster by more than 3 %, none
  slower. 60 of the 62 hash joins of the plans are `TessHashJoin`; the
  other two are Q15's, under the `Sequence` of a common table
  expression, which the core keeps, and Q15, 1.017, has none of
  Tessera's nodes. The plans with joins read most of their rows in
  batches: Q03 0.240, Q04 0.199, Q08 0.287, Q17 0.207, Q21 0.366. Q22,
  0.939, has an interval from 0.745 to 1.466 again.

## ClickBench

`cargo clickbench check --attach 7400 --modes off,on --gporca on,off`
checks the answers; `cargo clickbench run --attach 7400 --tries 5`
times one mode a run, the hot time the least of the tries after the
first, the means geometric of the hot times plus 10 ms.

- **Answers.** 43 the same at 3.2
  ([clickbench-answers-3.2.txt](clickbench-answers-3.2.txt)). At
  43338d24 Q35 and Q36 failed with "TessAgg does not take GPORCA's
  stages" ([before the fix](clickbench-answers-3.3-before-fix.txt)):
  the scan rewrite changed the core's scan, whose targets the grouping
  above still read, and a key the scan computed, a constant or
  `ClientIP - 1`, went out of range. f100dc61 fixes it, with a test in
  the suite `orca`; 43 the same at 1da257f2
  ([clickbench-answers-3.3.txt](clickbench-answers-3.3.txt)).
- **3.2, whole runs** ([clickbench-3.2.txt](clickbench-3.2.txt)):
  GPORCA alone 0.498 s, with Tessera 0.519 s. The runs came right
  after a video call on the machine and drift: GPORCA alone took
  0.356 s an hour later. They are not read query by query.
- **3.2, alternating**
  ([clickbench-3.2-alternating.txt](clickbench-3.2-alternating.txt)):
  the 14 queries with Tessera's nodes and three without, in runs on,
  off, off, on. The two runs off agree within 11 %; Q31 took 1.21 and
  1.22 of GPORCA's time in the runs on, and was repeated at 3.3.
- **3.3, whole runs** at 1da257f2
  ([clickbench-3.3.txt](clickbench-3.3.txt)): GPORCA alone 0.356 s,
  with Tessera 0.222 s, 0.62 of it; Q29 0.08, Q3 0.22, Q7 0.21.
  Slower by more than 5 %: Q26, 1.06, which has none of Tessera's
  nodes, and Q31, 1.09.
- **Q31 at 3.3** ([clickbench-3.3-q31.txt](clickbench-3.3-q31.txt)):
  16 runs of Q31 and Q32 in four blocks on, off, off, on. Q31 with
  Tessera takes 1.057 of GPORCA's time by the medians, the blocks
  0.931, 1.060, 1.055 and 1.061; Q32, of the same form, 0.981. Q31
  stays inside the threshold, the slowest of the queries: a grouping
  of 400 000 rows into 240 000 groups on each segment, `TessAgg` over
  `TessPack` over the Redistribute Motion, where the core's
  `HashAggregate` reads the Motion's rows itself.

- **3.4, answers**: 43 the same at 2f2ebfda
  ([clickbench-answers-3.4.txt](clickbench-answers-3.4.txt)) and at
  666135dd ([clickbench-answers-3.4-reviewed.txt](clickbench-answers-3.4-reviewed.txt)),
  each query's Tessera nodes the same in both; TPC-H's 22 answers the
  published ones at 666135dd, its plans those of 2f2ebfda.
- **3.4, whole runs** ([clickbench-3.4.txt](clickbench-3.4.txt)):
  GPORCA alone 0.359 s, with Tessera 0.205 s, 0.57 of it. The plans of
  30 queries gain `TessSort` and most `TessLimit`; a sort over the
  table read in batches gains most: Q24 0.37, Q25 0.53, Q26 0.51, Q27
  0.58. No query with Tessera's nodes is slower by more than 5 %; Q20,
  1.24, has none.
- **3.5**: 43 answers the same at 935dab24
  ([clickbench-answers-3.5.txt](clickbench-answers-3.5.txt)). ClickBench
  has no join: each query's Tessera nodes are those of 3.4. The whole
  runs ([clickbench-3.5.txt](clickbench-3.5.txt), GPORCA alone KxDBMG,
  Tessera OzzQ7A): GPORCA alone 0.361 s, with Tessera 0.206 s, 0.57 of
  it, as at 3.4. Q20, 1.14, has none of Tessera's nodes again.

## Files

- `tpch-3.2.md`, `tpch-3.3.md`, `tpch-3.3-repeat.md`, `tpch-3.4.md`,
  `tpch-3.5.md`: the summaries of the TPC-H runs, each with the commit
  and the time it ran.
- `clickbench-*.txt`: the reports of `cargo clickbench report` and the
  checks' answers.
- `source-tpch-3.3.txt`, `source-clickbench-3.3.txt`: the build and
  the settings of the runs at 3.3.
