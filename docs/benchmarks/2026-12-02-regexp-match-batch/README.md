# Filters and matches in batches, `regexp-match-batch`, 2026-12-02

The count of the OpenSpec change `regexp-match-batch`. Before it, the
core's functions computed a filter by `~`, `!~` or `regexp_like`,
`regexp_match(text, text)`, its subscript and `substring(text FROM
pattern)` a row at a time inside Tessera's nodes. They are now batch
functions on the crate `pg-regex`, as `regexp_replace` already was: once
the core's function has computed a pattern's first rows for a use of it,
`tessera.regexp_compile_rows` of them, the crate compiles the pattern,
for a filter without its groups, and computes its rows a word of 64 at
a time; `regexp_match` makes its array on the C side, and its subscript
and `substring` copy one piece with no array made. The rows the core
still computes go through a call frame of the step's own, in a scratch
context reset after each row. Cycles decide, by the maintainer's rule;
instructions stand beside them.

- **Tessera**, release builds: the base `e75e5528`, task 2.1, which
  adds the family's nine new cases and changes no code; the end
  `09d786dc`, task 2.11. `cargo ab` builds both sides in its own
  directories and takes the family from the branch for both.
- **The commits' ids** are those of the branch when it was counted: the
  base is the commit "regexp-match-batch 2.1: the family's cases of
  filters and matches", the end "regexp-match-batch 2.11: the count
  split by the match in pg-regex-check". A merge by rebase gives the
  commits other ids. After the counts, CI's build on PostgreSQL 18
  asked a cast of two pointers in the commit of task 2.7, in the check
  that builds with assertions alone compile; the release builds
  counted are the same code, and the counts were not run again.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu
  (`~/git/tessera-duckdb/target/pg19`), by the hashes in each run's
  `source.txt`.
- **`regexp`**: the family's own table of 200 000 rows, a URL `u` of 60
  to 100 bytes and a string `x` of 8 to 16, in two counts of six cases
  each, so that each fits its deadline: the filters, `--cases
  '^(regexp_filter_|regexp_like_|guard_filter_)'`, and the matches with
  the cases of `regexp_replace` whose rows of the core changed their
  call, `--cases '^(regexp_(match_|substring_|q29|turns)|guard_refused)'`.
  Each is `cargo ab measure --base e75e5528 --family regexp --counters
  --cycles --rounds 2 --deadline 300`, and the same with `--counters`
  alone for the instructions ([family/](family)).
- **The bound** of a call that answers only "matches": the family's
  columns `u` and `x` written to files by `\copy` from the bench
  cluster, then `sudo target/release/pg-regex-check count --lines
  --filter --pattern ...` over each, a `--pattern` for each filter's
  pattern, run by the maintainer, as the counters need root on macOS
  ([regexp-bound-u.txt](regexp-bound-u.txt),
  [regexp-bound-x.txt](regexp-bound-x.txt)).
- **Machine**: Apple M5 Pro, 18 cores, on AC power, as each run's
  `power.txt` and each report say.

## Hypotheses

Written in the design before the runs:

1. The filters in far fewer cycles than at the base, where the core
   builds its automata's states again at each row and turns each string
   into 4-byte characters.
2. `regexp_filter_capture`, with `(www\.)?`, as `regexp_filter_host`:
   compiled without its groups, it has the same automata.
3. `!~` over the short strings, `regexp_filter_not_digits`, gains less:
   the step's work a row weighs more beside some 12 bytes.
4. `regexp_like_q29` far fewer than at the base, near
   `regexp_filter_host`: compiled without its group, it walks the host
   once.
5. The bare match fewer than at the base, its arrays and the copies of
   their pieces adding some hundreds of cycles a row; the piece and the
   substring fewer than the bare match, with one copy and no array.
6. `guard_filter_refused` the same or fewer: the core's function
   computes its rows in both, from the row filter of TessFilter at the
   base and inside the batch filter at the end.
7. `regexp_q29` the same: its step gains only the use in its lookup.
8. `regexp_turns` and `guard_refused` the same: their rows of the core
   go through the new call frame and scratch context, a copy of each
   result and a reset a row, small beside the core's work.
9. The bound of a call that answers only "matches" under 5 per cent of
   the cycles of `regexp_filter_host`, `regexp_filter_capture` and
   `regexp_filter_path`, whose rows mostly do not match; not for
   `regexp_filter_not_digits` and `regexp_like_q29`, most or all of
   whose strings match.

The threshold: each case of a filter or a match in fewer cycles than at
the base, beyond the control's move; `guard_filter_refused` in fewer or
the same; `regexp_q29`, `regexp_turns` and `guard_refused` within their
readings' spread and the control's move. Above it, a stop for the
maintainer's decision. A filter case whose bound passes 5 per cent of
its cycles makes the call that answers only "matches" an entry of the
roadmap with the numbers.

## Result: the filters

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better
([cycles](family/cycles-ab-duUEvN.md),
[instructions](family/instructions-ab-LHUM2X.md)):

- `regexp_filter_host`: `u ~ '^https?://(?:www\.)?site1[0-9]{2}\.ru/'`,
  4 000 rows kept;
- `regexp_filter_capture`: the same with `(www\.)?`;
- `regexp_filter_path`: `u ~ '/(?:photo|video)/'`, 19 873 rows kept;
- `regexp_filter_not_digits`: `x !~ '[0-9]{3}'`, 40 390 rows kept;
- `regexp_like_q29`: `regexp_like(u, '^https?://(?:www\.)?([^/]+)/.*$')`,
  every row kept;
- `guard_filter_refused`: `x ~ '\d{3}'`, which the crate refuses.

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_filter_host` | 0.044 / 0.044 | 0.988 | 0.039 |
| `regexp_filter_capture` | 0.043 / 0.044 | 0.996 | 0.039 |
| `regexp_filter_path` | 0.075 / 0.076 | 0.999 | 0.076 |
| `regexp_filter_not_digits` | 0.261 / 0.263 | 0.980 | 0.189 |
| `regexp_like_q29` | 0.056 / 0.057 | 1.004 | 0.050 |
| `guard_filter_refused` | 0.996 / 1.004 | 0.991 | 1.016 |

Cycles a row of the whole case, the query over its 200 000 rows, the
base's median against the end's:

| case | base | end |
|---|--:|--:|
| `regexp_filter_host` | 2 326 | 102.6 |
| `regexp_filter_capture` | 2 318 | 101.5 |
| `regexp_filter_path` | 1 577 | 119.2 |
| `regexp_filter_not_digits` | 782 | 205.8 |
| `regexp_like_q29` | 2 818 | 159.6 |
| `guard_filter_refused` | 779 | 782.7 |

Runs: cycles `ab-duUEvN`, base `pg-regexp-IH9hlT` and
`pg-regexp-mYJhSb`, end `pg-regexp-dztyqv` and `pg-regexp-lOmmFX`;
instructions `ab-LHUM2X`, base `pg-regexp-OUqJUb` and
`pg-regexp-3eN3cd`, end `pg-regexp-bHpDa8` and `pg-regexp-z3ypbU`; each
with its plans and readings under [family/](family). Every case ran one
plan shape on both sides. At the base TessFilter shows each condition as
a `Filter`, computed a row at a time; at the end as a `Batch Filter`,
the guard's among them, whose step calls the core's function a row.

The filters take 0.04 to 0.26 of the base's cycles. The pattern with
`(www\.)?` costs what its form without a group costs, to a cycle a row.
The short strings gain least, as the core's case takes 782 cycles a row
there against 2 326 for the host. The guard moved 0.4 per cent by its
median and -0.4 by its minimum, against a control of 0.991, and the
tool did not flag it; its instructions rose 1.6 per cent, some 67 a
row, which the tool flags: the rows of the core now go through the
step's own call frame and the reset of its scratch context, as below.

## Result: the matches and the cases of `regexp_replace`

The same reading ([cycles](family/cycles-ab-QUMsEQ.md),
[instructions](family/instructions-ab-yeOqHF.md)):

- `regexp_match_host`: `regexp_match(u,
  '^(https?)://(?:www\.)?[^/]+/([a-z]+)')`, a grouping's key of 40
  groups;
- `regexp_match_piece`: piece 2 of the same, by a subscript;
- `regexp_substring_host`: `substring(u FROM
  '^https?://(?:www\.)?([^/]+)/')`, the host, as a grouping's key;
- `regexp_q29`: query 29's key by `regexp_replace`, which the crate
  computed at the base too;
- `regexp_turns`: 40 patterns of `regexp_replace` in turns, 128 rows a
  turn, whose first rows the core computes at every turn;
- `guard_refused`: `regexp_replace(x, '\d+', '#')`, which the crate
  refuses, so the core's function computes every row in both.

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_match_host` | 0.069 / 0.069 | 1.002 | 0.056 |
| `regexp_match_piece` | 0.045 / 0.045 | 0.989 | 0.034 |
| `regexp_substring_host` | 0.058 / 0.058 | 1.002 | 0.051 |
| `regexp_q29` | 0.998 / 0.993 | 0.984 | 1.000 |
| `regexp_turns` | 1.008 / 1.004 | 0.997 | 1.002 |
| `guard_refused` | 1.028 / 1.038 | 0.999 | 1.039 |

Cycles a row of the whole case, as above:

| case | base | end |
|---|--:|--:|
| `regexp_match_host` | 13 292 | 917.3 |
| `regexp_match_piece` | 13 136 | 594.0 |
| `regexp_substring_host` | 7 420 | 431.5 |
| `regexp_q29` | 389.7 | 387.0 |
| `guard_refused` | 1 116 | 1 158 |

`regexp_turns` is left out of this table: its inner side reads 102 400
rows, 128 a turn, not the table's 200 000, so a figure a row of the
table would not fit it. Its totals are 18.107 million cycles at the
base and 18.186 at the end.

Runs: cycles `ab-QUMsEQ`, base `pg-regexp-aCKKeQ` and
`pg-regexp-JK4JYh`, end `pg-regexp-Sw4a7s` and `pg-regexp-Rg0E5Y`;
instructions `ab-yeOqHF`, base `pg-regexp-kqoC0p` and
`pg-regexp-kJtfze`, end `pg-regexp-qlDlsw` and `pg-regexp-z09oLC`. Every
case ran one plan shape on both sides.

The bare match took 0.069 of the base's cycles, the piece 0.045 and the
substring 0.058. The array costs some 320 cycles a row over the piece
of the same pattern, 917 against 594: the text value of each of its two
pieces, the array that `construct_md_array` makes of them, and the
reset of the scratch context. `regexp_q29` and `regexp_turns` stayed
within the tool's threshold of 1 per cent and their controls.

`guard_refused` took 1.028 by its minimum and 1.038 by its median,
against a control of 0.999, and 1.039 of the instructions: some 42
cycles and 229 instructions a row more, all its rows being the core's.
That is the cost of the rows of the core through the step's own call
frame: the frame filled a row, the copy of each result into the call's
memory, and the reset of the scratch context after each row, where the
base called the core's function by `DirectFunctionCall` in the call's
memory and kept its work until the batch's end. The 42 cycles are 3.8
per cent of this case's row, the core's work over a string of some 12
bytes, and under 1 per cent of a URL's row, some 8 600 cycles of the
core's function.

## Result: the bound of a call that answers only "matches"

A filter reads only whether each string holds a match, from the
crate's `find_batch` over a pattern compiled without its groups. A call
that answers only that would save nothing on a string without a match,
and at most the find's whole work on a string with one. So the find's
cycles over the strings that match, spread over all the strings, bound
the saving from above: the count does not measure the saving, which
only the call would show. `pg-regex-check count` divides the strings by
the answer of `find_batch` first, then counts the batches of each part
apart; its line `bound` is the part that matches, a string of all.

The medians of five readings after one, in batches of 64, over the
family's own strings: `u`, 200 000 strings of 73.4 bytes on average, and
`x`, 200 000 of 12.0. Below, `matching` is the strings that match,
`find` the find's cycles a matching string, `bound` the bound's cycles
a string of all, `a row` the end's cycles a row of the filter's case,
above, and `share` the bound against it:

| case | matching | find | bound | a row | share |
|---|--:|--:|--:|--:|--:|
| `regexp_filter_host` | 4 000 | 109.5 | 2.2 | 102.6 | 2.1 % |
| `regexp_filter_capture` | 4 000 | 112.9 | 2.3 | 101.5 | 2.3 % |
| `regexp_filter_path` | 19 873 | 117.9 | 11.7 | 119.2 | 9.8 % |
| `regexp_like_q29` | 200 000 | 97.8 | 97.8 | 159.6 | 61.3 % |
| `regexp_filter_not_digits` | 159 610 | 178.2 | 142.3 | 205.8 | 69.1 % |

`regexp_filter_not_digits` keeps the strings that do not match
`[0-9]{3}`, so its matching strings are the ones it drops. Three cases
pass 5 per cent: the path, with a tenth of its strings matching, and
the two whose strings mostly or all match. The bound is from above: it
counts all of the find's work on a string that matches, the walk a test
needs too, and it counts it in batches of matching strings alone. Only
the call's own count could show what it saves.

## Runs that counted nothing

- Before the counts, `bench/pg/run.sh setup` made the bench cluster,
  and `cargo ab measure --base e75e5528 --family regexp --cases
  '^nothing$'` (`ab-xakpAy`, its runs `pg-regexp-710se3`,
  `pg-regexp-ABsia6`, `pg-regexp-WRIHB9` and `pg-regexp-c8KdiA`) built
  the release libraries of both sides and made the family's tables, so
  that no build fell within the deadline of five minutes of a count;
  its cases matched none of the family's, by intent, so it measured
  nothing, and its `timings.csv` holds no timings. It is not kept here.
- The first launch of the two counts of cycles passed `--counters
  --cycles` to `cargo ab` as one argument, a slip of the shell.
  `tessera-ab` refused the argument at once, before it built or
  measured anything, and left no run. The two counts of instructions
  then ran, `ab-LHUM2X` and `ab-yeOqHF`, and after them the two counts
  of cycles, once, with the right flags, `ab-duUEvN` and `ab-QUMsEQ`.
  No count was run again.

## Verdict

1. Holds: the filters at 0.044 to 0.263 of the base's cycles.
2. Holds: `regexp_filter_capture` 0.044, as `regexp_filter_host`.
3. Holds: `!~` over the short strings gains least, 0.263.
4. Holds: `regexp_like_q29` at 0.057, near the host's 0.044; it costs
   57 cycles a row more than the host, as every row matches and its
   `.*$` walks to the string's end.
5. Holds: the bare match at 0.069; the piece at 0.045 and the substring
   at 0.058, fewer than the bare match, whose array costs some 320
   cycles a row.
6. Holds by the cycles: `guard_filter_refused` at 0.996 by its minimum
   and 1.004 by its median, against a control of 0.991, not flagged; its
   instructions rose 1.6 per cent.
7. Holds: `regexp_q29` at 0.998 and 0.993.
8. Holds for `regexp_turns`, at 1.008 and 1.004. Fails for
   `guard_refused`: 1.028 to 1.038 of the cycles and 1.039 of the
   instructions, against a control of 0.999, above its threshold, by
   the cost of the rows of the core's own call frame, the copy of each
   result and the reset of the scratch context a row: some 42 cycles
   and 229 instructions a row, 3 to 4 per cent of a short string's row
   and under 1 per cent of a URL's. The maintainer decided on
   2026-12-02 to accept it.
9. Holds for the host and the capture, at 2.1 and 2.3 per cent; fails
   for the path, at 9.8 per cent, beside the two the design expected to
   pass, at 61.3 and 69.1. The call that answers only "matches" becomes
   an entry of the roadmap with these numbers.

Every threshold of a filter and a match is met, and `regexp_q29`,
`regexp_turns` and `guard_filter_refused` are within theirs;
`guard_refused` is above its threshold and accepted by the maintainer.
The change is kept.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
