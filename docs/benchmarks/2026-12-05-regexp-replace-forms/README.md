# The forms of `regexp_replace` in batches, `regexp-replace-forms`, 2026-12-05

The count of the OpenSpec change `regexp-replace-forms`. Before it,
`regexp_replace` with flags, with a start and with a start and the
number of the match to replace went whole to the core's interpreter, a
row at a time, even inside Tessera's batch nodes: Tessera's compiler of
expressions took calls of three arguments at most, and these forms take
four to six. They are now batch functions on the crate `pg-regex`:
every match of a string by `Regex::matches` and
`Replacement::replace_every`, the match a count names by `next_match`,
and the first match from a start by `Regex::find_batch_from`, a batch
at a time. Every call of the crate over a word of 64 rows now works
within a budget of steps, the setting `tessera.regexp_call_budget`,
125 506 thousand steps by default, and Tessera checks for interrupts
between the calls. That budget costs the old paths, the first match,
the filters and `regexp_match`, some of their cycles. Cycles decide, by
the maintainer's rule; instructions stand beside them.

- **Tessera**, release builds. The base is `cb2120f6`,
  "regexp-replace-forms 2.1: the family's cases of g, a start and N",
  which adds the family's six new cases and changes no code. Three
  candidates were counted, each at the branch's commit of the day:
  `968f8812`,
  "regexp-replace-forms 2.12: the forms and the budget in random
  queries"; `af9b8458`, "regexp-replace-forms 2.14: one check where the
  budget covers the work"; and `4289c238`, "regexp-replace-forms 2.15:
  the first match from a start by a batch". The merge by rebase gave
  the three other ids on `main`, `988c3006`, `e12fc86f` and `3432ccbd`;
  the base kept its id. `cargo ab` builds both sides in its own
  directories and takes the family from the branch for both.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu
  (`~/git/tessera-duckdb/target/pg19`).
- **The sources and the protocol.** Each run's `source.txt` holds the
  commit the family was taken from and the SHA-256 of the libraries
  installed and of `postgres`. The family's SQL, `setup.sql`,
  `reading.sql` and `regexp.sql` of `bench/pg`, was the same in all the
  runs, as at the base and on `main` after the change. The protocol
  fixed before the runs, the `README.md` of `bench/pg` that `cargo ab`
  copies into each run as `protocol.md`, was the same in every run too,
  so it is kept once, [protocol.md](protocol.md).
- **`regexp`**: the family's own table of 200 000 rows, a URL `u` of 60
  to 100 bytes, 73.4 on average, and a string `x` of 8 to 16, 12.0 on
  average. Its six new cases:
  - `regexp_g_digits`: `max(regexp_replace(x, '[0-9]+', '#', 'g'))`,
    several matches a short string, no literal;
  - `regexp_g_path`: `max(regexp_replace(u, '[^a-z]+', ' ', 'g'))`, a
    dozen matches and more a URL;
  - `regexp_g_word`: `max(regexp_replace(u, '/photo/', '/p/', 'g'))`, a
    literal that one URL in twenty holds;
  - `regexp_start`: `max(regexp_replace(u, '[a-z]+', 'w', 9))`, the
    first word after the scheme, by a start;
  - `regexp_nth`: `max(regexp_replace(u, '[0-9]+', '#', 1, 2))`, the
    second run of digits;
  - `guard_flags_refused`: `max(regexp_replace(x, '[0-9]+', '#',
    'gi'))`, flags that Tessera leaves to the core's function.

  And the controls, which Tessera computed in batches at the base too:
  `regexp_q29`, `regexp_digits` and `guard_refused` of `regexp_replace`
  without flags, the filters `regexp_filter_host` and
  `regexp_filter_not_digits`, and the matches `regexp_match_host` and
  `regexp_match_piece`.
- **The counts**: four groups of three or four cases, so that each
  fits its deadline: `--cases '^regexp_g_'`, `--cases
  '^(regexp_(start|nth)|guard_flags_refused)$'`, `--cases
  '^(regexp_(q29|digits)|guard_refused)$'` and `--cases
  '^regexp_(filter_(host|not_digits)|match_(piece|host))$'`. Each is
  `cargo ab measure --base cb2120f6 --family regexp --counters --cycles
  --rounds 2 --deadline 300`, then the same with `--counters` alone for
  the instructions ([family/](family)). Every count ran at the default
  of `tessera.regexp_call_budget`.
- **The crate alone**: `pg-regex-check count`, the calibration of the
  setting's default with no budget and its validation at the default,
  in steps by the build with the feature `steps` and in cycles by the
  processor's counters, run by the maintainer, as the counters need root
  on macOS ([crate/](crate)).
- **Machine**: Apple M5 Pro, 18 cores, on AC power, as each run's
  `power.txt` and each report say. Before the recount the load was 0.6
  to 1.0, with a virtual machine taking some 20 to 25 per cent of a
  core, a chat client and a browser in the background, as in earlier
  counts.

## Hypotheses

Written in the design before the runs:

1. The cases of `g`, of a start and of `N` in far fewer cycles than at
   the base: the core builds its automata's states again at each row
   and at each search, and turns each string into 4-byte characters.
2. The two searches of every match, one that sizes the results and one
   that writes them, cost about twice the crate's work of one:
   `pg-regex-check count` shows it, some 1 to 3 cycles a byte a search
   for patterns like these, as the crate took for the first match.
3. `regexp_g_word` gains least of the three cases of `g`: most of its
   strings cost the scan of the literal twice, and the core finds them
   without a match as fast.
4. `regexp_start` and `regexp_nth` as the first match of the same
   pattern: one search, the answers kept for the write.
5. `guard_flags_refused` the same: the core's function computes every
   row in both, by the projection's row expression at the base and
   through the step's frame at the end, some 42 cycles a row more.
6. `regexp_q29`, `regexp_digits` and `guard_refused` the same, and the
   controls of a filter and a match the same, within their spread,
   though each gains a check and a charge of the budget a unit of the
   crate's work, a turn of the loop of interrupts a call and a row's
   result, and for `regexp_match_host` the sum of each row's array
   before it is made.
7. No string of the family given up, at the default budget of a call
   too; of the worst cases, two given up by their own budgets,
   `x{100}z|x` over `x` and the replacement of 2 000 references, and
   the others not.

The thresholds: each case of `g`, of a start and of `N` in fewer cycles
than at the base, beyond the control's move; `guard_flags_refused`
within 5 per cent of the base's cycles; `regexp_q29`, `regexp_digits`,
`guard_refused` and the controls of a filter and of a match within
their readings' spread and the control's move; no string of the family
given up, nor a word of it taking a second call, at the default; and
the longest stretch between two checks for interrupts, a call of the
crate with the zeroing of its buffer, part (a), and the making of one
row's result, part (c), within about a second on the target, with the
margin of a half. A row of the core's own function and the unpacking of
a compressed value, part (b), are recorded as the core's own, with no
threshold. Past any threshold, a stop for the maintainer's decision.

## The first count, at `968f8812`

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better. The instructions are by
the median. Cycles a row are of the whole case, the query over its
200 000 rows, the mean of the rounds' medians as the report gives it.

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_g_digits` | 0.581 / 0.580 | 1.002 | 0.444 |
| `regexp_g_path` | 0.522 / 0.521 | 0.998 | 0.394 |
| `regexp_g_word` | 0.336 / 0.336 | 0.996 | 0.309 |
| `regexp_start` | 1.059 / 1.050 | 1.095 | 0.563 |
| `regexp_nth` | 0.586 / 0.589 | 1.045 | 0.337 |
| `guard_flags_refused` | 1.020 / 1.040 | 1.026 | 1.012 |
| `regexp_q29` | 1.049 / 1.048 | 1.001 | 1.071 |
| `regexp_digits` | 1.058 / 1.060 | 0.996 | 1.074 |
| `guard_refused` | 0.998 / 1.008 | 0.996 | 1.002 |
| `regexp_filter_host` | 1.155 / 1.148 | 1.000 | 1.126 |
| `regexp_filter_not_digits` | 1.121 / 1.102 | 1.007 | 1.117 |
| `regexp_match_host` | 1.061 / 1.062 | 0.997 | 1.064 |
| `regexp_match_piece` | 1.088 / 1.086 | 1.005 | 1.112 |

Runs, cycles then instructions, each with its base's and its
candidate's two runs under [family/](family):

- `regexp_g_`: `ab-tFFHUN` (base `pg-regexp-YcE2av`,
  `pg-regexp-FD8HQN`; end `pg-regexp-6CZKwx`, `pg-regexp-0Gym1a`) and
  `ab-xEhtgs` (base `pg-regexp-nMNdJc`, `pg-regexp-iz0A5v`; end
  `pg-regexp-SYmQb1`, `pg-regexp-A0OtAa`);
- a start and `N`: `ab-LfAgss` (base `pg-regexp-vbtpkh`,
  `pg-regexp-ge7zjt`; end `pg-regexp-qVTQTJ`, `pg-regexp-AEkDsJ`) and
  `ab-K4GbwK` (base `pg-regexp-p3MpiV`, `pg-regexp-qQAp3O`; end
  `pg-regexp-dTLRDi`, `pg-regexp-DjroTK`);
- `regexp_replace` without flags: `ab-M3irGZ` (base
  `pg-regexp-9wq2aC`, `pg-regexp-kaS7rl`; end `pg-regexp-umNiJ6`,
  `pg-regexp-gsUkw7`) and `ab-IwaJJ6` (base `pg-regexp-aLCTyK`,
  `pg-regexp-I4Te9r`; end `pg-regexp-O6HYYa`, `pg-regexp-o8wTcI`);
- the filters and the matches: `ab-l84ZgU` (base `pg-regexp-kEO6pI`,
  `pg-regexp-Hvnk6x`; end `pg-regexp-rmgQZy`, `pg-regexp-xfruXh`) and
  `ab-qiKiWX` (base `pg-regexp-mMFgIi`, `pg-regexp-VwDXXY`; end
  `pg-regexp-eBU6Ws`, `pg-regexp-GxjSYe`).

Every case ran one plan shape on both sides. The cases of `g` and `N`
took 0.34 to 0.59 of the base's cycles. `regexp_start` took 1.05, with
a control of 1.095 and 0.563 of the instructions. The old paths, the
controls computed in batches at the base too, passed their threshold:
1.05 to 1.15 of the base's cycles and 1.06 to 1.13 of its
instructions, `guard_refused` alone within its spread.

### The diagnosis of the old paths

The count stopped for the maintainer. A diagnosis then split the loss
of instructions of three cases, a row, between the base and `968f8812`,
by variants of the candidate built and counted on the bench cluster,
`EXPLAIN (ANALYZE, PMU)` after a warm-up, the median of three sessions.
Its instructions a row more than the base: `regexp_filter_host` 79.2,
`regexp_q29` 161.0, `regexp_match_piece` 314.5. Of them:

| where | filter_host | q29 | match_piece |
|---|--:|--:|--:|
| the crate's check and charge of each unit | 17.7 | 143.2 | 193.9 |
| of which the replacement's units | 0.1 | 39.3 | 0.1 |
| the setting read by its name once a call | 39.6 | 39.7 | 39.7 |
| the rows not finished found by a walk of the word | 5.0 | 3.7 | 3.7 |
| the turn of the loop "regexp results" | 0.0 | 5.2 | 4.1 |
| the size of each row's array for a subscript | 0.0 | 0.2 | 47.2 |
| the reading of the forms' arguments | 0.0 | 3.8 | -0.6 |
| the second sizing the write no longer makes, saved | 0.0 | -53.9 | -1.2 |
| found in all | 62.3 | 141.9 | 288.6 |
| left | 16.9 | 19.1 | 25.9 |

The loop of calls over a word, tried as a variant of one call, cost
nothing measurable. What was left came, by the commits of the range,
from the shape of the entry points and of the step, the `Result` of
each unit, and the check of the stack's depth where an expression is
evaluated, some 1.5 to 3 a row. Two tasks followed: 2.13 cut the
step's own costs (the setting found once a backend, the array's size
checked once a word where no row can pass the limit, the rows not
finished given at once, `regexp_replace(text, text, text)` past the
forms' arguments), and 2.14 checked the crate's budget once where what
is left covers the most work of the units, the steps charged as before.

## The recount, at `af9b8458`

The same reading, after tasks 2.13 and 2.14:

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_g_digits` | 0.547 / 0.542 | 1.011 | 0.436 |
| `regexp_g_path` | 0.485 / 0.482 | 1.013 | 0.388 |
| `regexp_g_word` | 0.327 / 0.325 | 0.998 | 0.303 |
| `regexp_start` | 1.027 / 1.018 | 0.992 | 0.552 |
| `regexp_start`, again | 1.029 / 1.029 | 1.011 | |
| `regexp_nth` | 0.575 / 0.567 | 1.000 | 0.331 |
| `guard_flags_refused` | 1.013 / 1.002 | 1.002 | 1.012 |
| `regexp_q29` | 1.008 / 1.006 | 1.003 | 1.032 |
| `regexp_digits` | 1.033 / 1.024 | 0.992 | 1.037 |
| `guard_refused` | 0.997 / 1.001 | 1.002 | 1.001 |
| `regexp_filter_host` | 1.055 / 1.054 | 0.999 | 1.057 |
| `regexp_filter_not_digits` | 1.012 / 1.024 | 1.012 | 1.075 |
| `regexp_match_host` | 1.038 / 1.045 | 1.000 | 1.026 |
| `regexp_match_piece` | 1.040 / 1.043 | 0.998 | 1.044 |

Runs:

- `regexp_g_`: `ab-P8G5YG` (base `pg-regexp-wGPP7o`,
  `pg-regexp-kvxrTi`; end `pg-regexp-RnW3eX`, `pg-regexp-x6LAzr`) and
  `ab-hO51f8` (base `pg-regexp-xQw1G0`, `pg-regexp-ZOms6L`; end
  `pg-regexp-VTTYhR`, `pg-regexp-PGrABY`);
- a start and `N`: `ab-U7FhG2` (base `pg-regexp-pa092O`,
  `pg-regexp-0Z70rL`; end `pg-regexp-9l5nRO`, `pg-regexp-dmg4IE`) and
  `ab-p0WDUN` (base `pg-regexp-rcoR1d`, `pg-regexp-7HNOeD`; end
  `pg-regexp-mj2F0U`, `pg-regexp-vTtIjV`); `regexp_start` again,
  `ab-tCHqYm` (base `pg-regexp-c1OCNe`, `pg-regexp-oTtaWn`; end
  `pg-regexp-q3exWF`, `pg-regexp-RCCdT9`);
- `regexp_replace` without flags: `ab-1LCoXH` (base
  `pg-regexp-zWJ9z0`, `pg-regexp-bP4AnR`; end `pg-regexp-9z3e5o`,
  `pg-regexp-L16X26`) and `ab-ychKh4` (base `pg-regexp-lggcrd`,
  `pg-regexp-Jw5bum`; end `pg-regexp-CInV0x`, `pg-regexp-cROeqF`);
- the filters and the matches: `ab-sZawcO` (base `pg-regexp-Yjof2A`,
  `pg-regexp-DPMhRA`; end `pg-regexp-095Kdy`, `pg-regexp-yluFal`) and
  `ab-rYTc0J` (base `pg-regexp-h6E5cX`, `pg-regexp-OjhYlD`; end
  `pg-regexp-fR5FJX`, `pg-regexp-WuEC2m`).

The old paths came down to 1.006 to 1.054 of the base's cycles, and
their instructions a row over the base from the first count to the
recount: `regexp_filter_host` 79 to 36, `regexp_filter_not_digits` 93
to 59, `regexp_q29` 162 to 73, `regexp_digits` 120 to 59,
`regexp_match_host` 303 to 124, `regexp_match_piece` 315 to 125.

`regexp_start` was still no faster than the base, 1.018 and, run again
by itself, 1.029, with 0.552 of the instructions. Its diagnosis on the
bench cluster at `af9b8458`, the median of three counts after a
warm-up, a row of 200 000:

| statement | Tessera | instructions a row | cycles a row |
|---|---|--:|--:|
| `max(regexp_replace(u, '[a-z]+', 'w', 9))` | on | 3 838 | 1 215 to 1 249 |
| `max(regexp_replace(u, '[a-z]+', 'w', 2))` | on | 3 949 | 1 286 |
| `max(regexp_replace(u, '[a-z]+', 'w'))` | on | 2 690 | 1 052 to 1 057 |
| `max(u)` | on | 702 | 131 |
| a start of 9 | off | 7 192 | 1 258 |
| a start of 2 | off | 7 167 | 1 225 |
| a start of 1 | off | 7 054 | 1 338 |

A start other than 1 went through `Regex::matches` and `next_match`, a
string at a time, not through the search of a batch: the walk back that
marks every start, the words of the marks cleared and looked up, each
unit checked, a call and a sizing a string. That was some 1 250
instructions and 200 to 230 cycles a row more than the search of a
batch over the same strings, which brought the crate to the core's
cycles for `[a-z]+` over the URLs. The maintainer decided on 2026-12-05
to search the first match from a start by a batch, task 2.15.

## The count of a start and `N`, at `4289c238`

Task 2.15 changed only the first match from a start, and the machine
code of `find_batch` stayed the same instruction for instruction
(`tessera-bench --disasm`), so the other groups of the recount stand.
This group was counted again:

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_start` | 0.875 / 0.854 | 1.005 | 0.383 |
| `regexp_nth` | 0.567 / 0.560 | 1.007 | 0.331 |
| `guard_flags_refused` | 1.012 / 1.002 | 0.984 | 1.012 |

Runs: `ab-LIieuA` (base `pg-regexp-d3CKgj`, `pg-regexp-l4Sst0`; end
`pg-regexp-G8zPgS`, `pg-regexp-X4OO5G`) and `ab-Tsnn7L` (base
`pg-regexp-xHv1vg`, `pg-regexp-EjHA7F`; end `pg-regexp-25XfIo`,
`pg-regexp-xhTppX`). On the bench cluster, before task 2.15 and after
it, instructions a row: a start of 9, 3 838 and 2 675; a start of 2,
3 949 and 2 734; no start, 2 690 and 2 687.

## Result

The cases of `g` and the controls by the recount, a start and `N` by
the count at `4289c238`; cycles by the median:

| case | cycles | instructions | control |
|---|--:|--:|--:|
| `regexp_g_digits` | 0.542 | 0.436 | 1.011 |
| `regexp_g_path` | 0.482 | 0.388 | 1.013 |
| `regexp_g_word` | 0.325 | 0.303 | 0.998 |
| `regexp_start` | 0.854 | 0.383 | 1.005 |
| `regexp_nth` | 0.560 | 0.331 | 1.007 |
| `guard_flags_refused` | 1.002 | 1.012 | 0.984 |
| `guard_refused` | 1.001 | 1.001 | 1.002 |
| `regexp_q29` | 1.006 | 1.032 | 1.003 |
| `regexp_digits` | 1.024 | 1.037 | 0.992 |
| `regexp_filter_host` | 1.054 | 1.057 | 0.999 |
| `regexp_filter_not_digits` | 1.024 | 1.075 | 1.012 |
| `regexp_match_host` | 1.045 | 1.026 | 1.000 |
| `regexp_match_piece` | 1.043 | 1.044 | 0.998 |

Cycles a row of the whole case, the base against the end, from the
same runs:

| case | base | end |
|---|--:|--:|
| `regexp_g_digits` | 3 259 | 1 765 |
| `regexp_g_path` | 12 909 | 6 229 |
| `regexp_g_word` | 1 487 | 483 |
| `regexp_start` | 1 207 | 1 031 |
| `regexp_nth` | 2 417 | 1 353 |
| `guard_flags_refused` | 3 312 | 3 319 |
| `guard_refused` | 1 167 | 1 167 |
| `regexp_q29` | 392 | 394 |
| `regexp_digits` | 497 | 509 |
| `regexp_filter_host` | 101.5 | 107.0 |
| `regexp_filter_not_digits` | 210.2 | 215.2 |
| `regexp_match_host` | 922.8 | 964.6 |
| `regexp_match_piece` | 597.3 | 623.1 |

What the old paths keep is the cost of the budget's promises: the steps
charged string by string, the check for interrupts before each row's
result, and the check of the stack's depth where an expression is
evaluated. Some 9 to 21 instructions a row are not explained.

## Result: the crate alone

`pg-regex-check count` over batches of 64 strings, the medians of five
readings after one, each pass of a replacement apart: the sizing of
the results and their write. The files are under [crate/](crate).

### The calibration of the default

Task 2.7, at the commits "regexp-replace-forms 2.7: every match, a
budget and a copy in count" and "regexp-replace-forms 2.7: the default
of the call's budget counted", with no budget, over a string of a
million bytes for the worst cases of the design, in steps
(`steps-*.txt`) and in cycles (`cycles-*.txt`), the counters' own
reads subtracted. Cycles a step of each pass:

- 32 groups that may be empty, `(x?)` 32 times, by `\1` over empty
  matches: 17.17, the most;
- 32 groups `y?(y?)` before an `x`, by 63 `\1`, over `x`: 13.2; with a
  tail that fails late, `(?:x{60}z)?`: 12.3;
- `x{67}z|x` over `x`, the costliest walks the budget of the walks
  keeps: 4.9;
- `(x)(y*)` by 63 `\2`: 4.3;
- `x{100}z|x` over `x`: 4.45, and `(x)(y*)` by 2 000 `\2`: 2.2, both
  given up past their own budgets;
- at full size, a string of 268 435 454 bytes, the longest the core
  takes: a walk 2.3, a count of characters 0.5, a scan of literals
  0.08.

`count --copy 1073741823` (`cycles-copy.txt`): zeroing a buffer of a
gigabyte 18.3 million cycles, 4.3 ms, and copying into it 71.0 million,
16.5 ms; the copy gives the clock of the same run, 4.31 GHz. So the
default is 0.5 × 4.309 × 10⁹ / 17.1664 / 1000 = 125 506 thousand
steps, half a second of the M5 Pro over the costliest steps, a margin
for the target, Linux on x86-64, where nothing counts yet. The
maintainer accepted the number on 2026-12-04.

### The validation of the default

At the default, `--budget 125506000`, over the same strings
(`valid-*.txt` of [crate/calibration](crate/calibration)):

- the longest call, two million `y` under 32 groups that may be empty:
  2.146 billion cycles, 0.50 s at 4.31 GHz, its last unit included, the
  string then given up past a call's budget; over a million `y` each
  pass fits a budget of its own, 1.7 billion cycles a pass, and nothing
  is given up;
- 32 groups `y?(y?)`: 1.64 billion cycles, 0.38 s, and with the tail
  1.52 billion, 0.35 s, each string then given up past a call's budget;
- a walk of 268 435 454 bytes, one unit past the budget: 0.54 billion
  cycles, 0.12 s; a count of characters from past its end 0.37 billion,
  and a scan of literals 0.02 billion; each of the three strings of
  268 435 454 bytes then given up past a call's budget, as its whole
  work passes it;
- `x{100}z|x` and 2 000 `\2` given up past their own budgets, as
  without a budget; `x{67}z|x` and 63 `\2` kept.

By pg_pmu on the bench cluster, one statement each (`pg.txt`): part
(b), a row of the core's `regexp_replace` over 268 435 454 bytes with a
start past the end, 0.74 billion cycles, 0.17 s, and the unpacking of a
gigabyte compressed by pglz, 12 MB stored, 0.41 billion, 0.10 s, both
the core's own work; part (c), `regexp_match` with 16 nested groups
over just below 64 MiB with Tessera on, the value's unpacking and the
call of the crate included, 1.36 billion, 0.32 s.

### The family's strings at the default

The family's columns written to files by `\copy` from the bench
cluster, then `count --budget 125506000`, run by the maintainer at
`968f8812` ([crate/validation](crate/validation)), cycles a byte of
the call, both passes:

| pattern over | what | cycles a byte | a string |
|---|---|--:|--:|
| `[0-9]+` over `x` | every match | 135.7 | 1 628 |
| `[^a-z]+` over `u` | every match | 87.5 | 6 417 |
| `/photo/` over `u` | every match | 3.6 | 265 |
| `[a-z]+` over `u` | every match from 9 | 85.5 | 6 269 |
| `[0-9]+` over `u` | the first match | 11.4 | 837 |
| `[0-9]+` over `x` | the first match | 28.1 | 338 |

No string given up, and one call a batch of 64, 3 125 calls over 3 125
batches, in each. The count of steps (`steps-valid.txt` at `968f8812`,
`steps-valid-af9b.txt` at `af9b8458`, the same to the step) says the
same over the seven runs, and `steps-valid-start-4289.txt` at
`4289c238` for the first match of `[a-z]+` from 9 by the new search of
a batch, 3.083 steps a byte.

## Runs that counted nothing

Before each count, `cargo ab measure --base cb2120f6 --family regexp
--cases '^nothing$' --deadline 300` built the release libraries of both
sides and made the family's tables, so that no build fell within the
deadline of a count; its cases matched none of the family's, by intent,
and it ended with its expected error "timings.csv has no timings":
`ab-JFlWef` at `968f8812` (base `pg-regexp-NIJzBd`, `pg-regexp-JGakkH`;
end `pg-regexp-hstesp`, `pg-regexp-DKaUPK`), `ab-ims08g` at `af9b8458`
(base `pg-regexp-mbUPT3`, `pg-regexp-9ymJQW`; end `pg-regexp-WHoDmn`,
`pg-regexp-OeaC1W`) and `ab-uSRGoK` at `4289c238` (base
`pg-regexp-Ug9fxr`, `pg-regexp-I6ewYa`; end `pg-regexp-2oUbb5`,
`pg-regexp-AEwMQQ`). They are kept under [family/](family): each
`ab-` folder with the logs of the two installs and its four summaries
of no row, and each run with its `run.log`, which shows the family's
tables made, its `summary.txt`, and its `timings.csv` of a header
alone. The tool printed the error itself to the terminal, and no file
keeps it. No count was run again but
`regexp_start` at `af9b8458`, `ab-tCHqYm`, a repeat by itself to see
whether 1.018 was the machine's, which the diagnosis then explained.

## Verdict

1. Holds: `g` at 0.325 to 0.542 of the base's cycles, `N` at 0.560,
   and a start at 0.854 once its first match is searched by a batch;
   before that, a start took 1.050, then 1.018 and 1.029.
2. Holds for the two searches: the sizing and the write cost alike,
   43.7 and 43.8 cycles a byte for `[^a-z]+` over the URLs. Fails for
   their size: a pass of every match costs some 44 cycles a byte there
   and some 67 over the short strings, against 1 to 3; only `/photo/`,
   1.7 and 1.9, is within it. The search of every match costs some 270
   cycles a match beyond its bytes, and the whole case is still about
   twice as fast as the core.
3. Fails: `regexp_g_word` gains most, 0.325. The core's function takes
   some 1 487 cycles a row even for a URL without the literal, and the
   crate's scans of it some 265 cycles a string.
4. Holds for `regexp_start` after task 2.15: a start of 9 runs 2 675
   instructions a row, the first match without a start 2 687. Before
   it, 3 838: the search of every match served the first. `regexp_nth`
   took 0.560 of the cycles; no count compares it with the first match
   of its pattern over the same strings.
5. Holds: `guard_flags_refused` at 1.002 by its median and 1.012 by its
   minimum, within 5 per cent, against a control of 0.984; some 7 cycles
   and 212 instructions a row more, the rows of the core through the
   step's own frame.
6. Holds for `regexp_q29`, 1.006, and `guard_refused`, 1.001. Fails for
   `regexp_digits` 1.024, `regexp_filter_host` 1.054,
   `regexp_filter_not_digits` 1.024 against a control of 1.012,
   `regexp_match_host` 1.045 and `regexp_match_piece` 1.043: the cost
   of the budget's promises, as above. The maintainer decided on
   2026-12-05 to accept it.
7. Holds: no string of the family given up and one call a batch at the
   default; of the worst cases, `x{100}z|x` and 2 000 references given
   up past their own budgets, and the others not. At the default
   budget of a call, the strings whose whole work passes it, 32 groups
   over a million bytes, the empty matches over two million, and the
   walk, the count of characters and the scan of literals over the
   three strings of 268 435 454 bytes, are given up past a call's
   budget, as the design means them to be.

The longest stretch between two checks, on the M5 Pro: part (a), the
budget at most 0.50 s, its last unit at most 0.12 s more, and the
zeroing of a write's buffer 4 ms; part (c) 0.32 s. Both are within
about a second, the M5 Pro's half-second default keeping the margin
for the target. Part (b), recorded: 0.17 s and 0.10 s.

The forms are kept. The old paths are above their threshold by the
cost of the budget, which the maintainer accepted.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
