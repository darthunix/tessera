# Constraints in batches, `regexp-constraints`, 2026-12-10

The count of the OpenSpec change `regexp-constraints`. A constraint of
a regular expression matches no character: it looks at the place
between two characters. Before the change, the crate `pg-regex` took
`^` only as the first character of a pattern with no `|` outside a
group, and `$` only as its last. It refused every other constraint:
`^` and `$` beside a `|` or in a group, `\A` and `\Z`, and the bounds
of a word `\y`, `\Y`, `\m`, `\M`, `[[:<:]]` and `[[:>:]]`. So the step
of `kernels/regexp.c` left the rows of such a pattern to the core's
function, a row at a time, even inside Tessera's batch nodes. Now the
crate takes them. It reads a bound of a word on bytes, by the
characters of ASCII of the class `alnum` the step gives it. Where the
collation's `alnum` may hold characters past ASCII, as under
`pg_c_utf8`, the crate checks a string's bytes before its first walk
and gives up a string with a byte past ASCII; the step gives that row
to the core's function. Cycles decide, by the maintainer's rule;
instructions stand beside them.

- **Tessera**, release builds. The base is `99a4ba04`,
  "regexp-constraints 2.1: the cases of constraints in the family
  regexp", which adds the family's thirteen new cases and its table
  `bench_regexp_padded` and changes no code. The candidate is the
  branch's tree at `f3a12729`, "regexp-constraints 2.8: the
  constraints in crosscheck", which a merge by rebase gives another
  id. `cargo ab` builds both sides in its own directories and takes the
  family from the branch for both.
- **PostgreSQL** 19rc2, release, without LLVM, with ICU, with pg_pmu
  (`~/git/tessera-regexp-constraints/target/pg19`), its cluster on the
  port 55476.
- **The stand's locale**, the family's database, read by `SELECT
  datlocprovider, datcollate, datctype FROM pg_database WHERE datname =
  current_database()` before the runs: provider `c`, libc;
  `datcollate` `C.UTF-8`; `datctype` `en_US.UTF-8`; no `datlocale`;
  the encoding UTF8. No case depends on it: every case names its
  collation but `regexp_q29_az` and its twin `regexp_q29`, whose
  patterns name no class and read no bound.
- **The sources and the protocol.** Each run's `source.txt` holds the
  commit the family was taken from and the SHA-256 of the libraries
  installed and of `postgres`. The family's SQL, `setup.sql`,
  `reading.sql` and `regexp.sql` of `bench/pg`, was the same in all 42
  runs. The 21 runs of the base installed one set of libraries, the 21
  of the candidate another. The protocol fixed before the runs, the
  `README.md` of `bench/pg` that `cargo ab` copies into each run as
  `protocol.md`, was the same in every run too, so it is kept once,
  [protocol.md](protocol.md).
- **`regexp`**: the family's table `bench_regexp` of 200 000 rows, a
  URL `u` of 60 to 100 bytes, 73.4 on average, and a string `x` of 8 to
  16; `bench_regexp_scripts`, 200 000 strings of five to eight words of
  many scripts, 80.5 bytes on average, each with characters past ASCII
  and none with `photo`; and the new `bench_regexp_padded`, `x` as `p`,
  15.0 bytes on average, and `u` as `v`, 76.4, each with none to three
  spaces before it and none to three after, by its row's number, so
  that 15 strings in 16 have a run to trim. Its thirteen new cases:
  - `regexp_trim_g`: `max(regexp_replace(p COLLATE "C", '^\s+|\s+$',
    '', 'g'))` over `bench_regexp_padded`, its twin
    `regexp_trim_twice`;
  - `regexp_trim_twice`: `max(regexp_replace(regexp_replace(p COLLATE
    "C", '^\s+', ''), '\s+$', ''))`, the same strings by two calls the
    crate takes at the base;
  - `regexp_trim_url_g` and `regexp_trim_url_twice`: the same two over
    `v`, the long strings;
  - `regexp_trim_utf8_g`: `regexp_trim_g` under `pg_c_utf8`, whose
    `\s` holds Unicode's white space, its twin `regexp_trim_g`;
  - `regexp_word_bound`: `count(*) FROM bench_regexp WHERE u COLLATE
    "C" ~ '\yphoto\y'`, its twin `regexp_word`, `photo`;
  - `regexp_word_bound_utf8`: `regexp_word_bound` under `pg_c_utf8`,
    whose `alnum` goes past ASCII, over URLs all of ASCII, its twin
    `regexp_word_bound`;
  - `regexp_word_bound_scripts`: `count(*) FROM bench_regexp_scripts
    WHERE s COLLATE "pg_c_utf8" ~ '\y[0-9]+\y'`, a pattern with no
    literal the crate searches, so that the crate gives every row up
    and the core's function computes it, as at the base;
  - `regexp_word_bound_absent`: the same strings by `'\yphoto\y'`,
    which the crate answers by its search of `photo`, which finds
    none, its twin `regexp_word_absent`;
  - `regexp_word_absent`: the same by `'photo'`, which the crate takes
    at the base;
  - `regexp_anchor_branch`: `max(regexp_replace(u COLLATE "C",
    '(^|/)www\.', '\1'))`, its twin `regexp_slash_www`;
  - `regexp_slash_www`: `max(regexp_replace(u COLLATE "C", '/www\.',
    '/'))`, the same strings, as no URL begins with `www.`;
  - `regexp_q29_az`: query 29's key by
    `\Ahttps?://(?:www\.)?([^/]+)/.*\Z`, its twin `regexp_q29`, the
    same parsed pattern.

  The twins `regexp_trim_twice`, `regexp_trim_url_twice`,
  `regexp_word_absent` and `regexp_slash_www` are the crate's at both
  sides, as are the older twins `regexp_word` and `regexp_q29`.
- **The plans.** Every case ran a batch projection or a batch filter
  at both sides, one plan shape in every run: the text of the plans,
  the rows of each node among it, is the same in all runs of each
  report, and no report marks a case `plan differs`. The new cases but
  the twins were the step's rows of the core at the base: their
  readings with Tessera lie at or below the core's own without it, as
  `regexp_word_bound`'s 235.0 to 238.5 M cycles against 239.2 to 242.9.
  At the end they were the crate's. EXPLAIN prints no count of the
  step's rows of the core, so the path shows in the ratios and in the
  crate's count below. `regexp_word_bound_scripts` is the core's at
  both sides: the crate gives every one of its strings up.
- **The counts**: five groups, each case beside its twin, by `--cases`
  `'^regexp_trim_(g|twice|utf8_g)$'`,
  `'^regexp_trim_url_(g|twice)$'`,
  `'^(regexp_word_bound(_utf8|_scripts)?|regexp_word)$'`,
  `'^regexp_word_(bound_)?absent$'` and
  `'^regexp_(anchor_branch|slash_www|q29_az|q29)$'`. Each is `cargo ab
  measure --base 99a4ba04 --candidate f3a12729 --family regexp
  --counters --cycles --rounds 2 --deadline 300`, then the same with
  `--counters --rounds 1` for the instructions, one round a side
  ([family/](family)), at the default of `tessera.regexp_call_budget`.
  None was run again; none reached its deadline. The controls of the
  walks and of the shared paths were counted before, against the same
  base, and are not repeated; their runs are kept here too (see "The
  controls, counted before").
- **The timed runs**, after the counts: the same command with
  `--repetitions 5` and no `--counters`, by `--cases`
  `'^regexp_(trim_g|trim_url_g|word_bound|anchor_branch|q29_az|q29)$'`
  and `'^regexp_word_bound_(utf8|scripts|absent)$'`.
- **The crate alone**: `pg-regex-check classes` wrote the classes of
  `C` and `pg_c_utf8` from its own server of the same build; `\copy`
  wrote the columns `p` and `v` of `bench_regexp_padded`, `u` of
  `bench_regexp` and `s` of `bench_regexp_scripts`, 200 000 lines
  each, no backslash among them; and two files of 1 000 lines of 900
  characters of two to four bytes, none of ASCII. The one drawn at
  random is `SELECT setseed(0.5)`, then `\copy (SELECT string_agg(c, ''
  ORDER BY n) FROM (SELECT n, (ARRAY['é', 'ж', '中', '€', '𝟘',
  '😀'])[1 + floor(random() * 6)::int] AS c FROM generate_series(0,
  899999) AS n) AS d GROUP BY n / 900 ORDER BY n / 900) TO
  'random.txt'`, each character some 150 000 times, its SHA-256
  `3a11caf0aef26ff4fc041028f1cf0f2f13046b632fe8e8f0f653830980f630b8`;
  the query again gave it byte for byte. The other is `repeat('é中𝟘',
  300)` on each line, a control. None of these files is kept.
  [crate/crate.sh](crate/crate.sh) ran `pg-regex-check count
  --classes` over them, in steps at the default budget by the build
  with the feature `steps` ([crate/steps.txt](crate/steps.txt)), and
  in cycles by the processor's counters, at the same budget, run by
  the maintainer under `sudo`, as the counters need root on macOS
  ([crate/cycles.txt](crate/cycles.txt)).
- **Machine**: Apple M5 Pro, 18 cores, on mains, as each run's
  `power.txt` and each report say. The counts and the timed runs ran
  from 09:02:47 to 09:08:04 in a window the maintainer agreed with the
  other sessions on the machine; the load at the start of a run was 1.9
  to 4.1, the most at the start of the first count's instructions. The
  maintainer ran the crate's cycles after it.

## Hypotheses

Written in the design before the runs:

1. Each new case the crate computes in at most half of the base's
   cycles.
2. `regexp_trim_g` within 1.5 times the cycles of `regexp_trim_twice`
   over the short strings, and `regexp_trim_url_g` within 3 times
   `regexp_trim_url_twice` over the URLs: the trim's work grows with
   the string's length, its twin's does not.
3. `regexp_trim_utf8_g` within 1.1 times `regexp_trim_g`: a `\s` of
   "some 25 ranges", the same walks; the file of the classes holds 25
   characters in 10 ranges.
4. `regexp_word_bound` within 1.2 times `regexp_word`: the same search
   of `photo`, and from each candidate a walk of a few bytes.
5. `regexp_anchor_branch` within 1.3 times `regexp_slash_www`: two
   literals in place of one, and a walk from each `www.`.
6. `regexp_q29_az` as `regexp_q29`, within the control's move: the
   same automata and code.
7. `regexp_word_bound_utf8` within 1.1 times `regexp_word_bound`: the
   same walks and a check of the URL's bytes.
8. `regexp_word_bound_scripts` within 1.03 times the base's cycles:
   the same rows of the core, after a call of the crate that checks
   each string up to its first byte past ASCII and gives it up.
9. `regexp_word_bound_absent` within 1.1 times `regexp_word_absent`:
   the same search of `photo`, which finds none, and no walk.
10. In the crate's count: no string given up by every match, and no
    batch in a second call; given up past ASCII by the first match,
    200 000 strings of `\y[0-9]+\y` over `s`, every one, and none of
    any other pattern.
11. Under 17 cycles a step for every new pattern, and `\Y` within 1.1
    times the cycles a step of `a{0}` over the random file.
12. The compiling of each new pattern within 1 ms.
13. The timed run as the cycles.

The thresholds: each new case the crate computes in fewer cycles than
at the base, beyond the control's move; `regexp_trim_g` at most twice
`regexp_trim_twice`, and `regexp_trim_url_g` at most four times
`regexp_trim_url_twice`; `regexp_trim_utf8_g` at most 1.25 times
`regexp_trim_g`; `regexp_word_bound` at most 1.3 times `regexp_word`;
`regexp_anchor_branch` at most 1.5 times `regexp_slash_www`;
`regexp_q29_az` within 2 per cent of `regexp_q29`;
`regexp_word_bound_utf8` at most 1.2 times `regexp_word_bound`;
`regexp_word_bound_scripts` within 5 per cent of the base's cycles;
`regexp_word_bound_absent` at most 1.2 times `regexp_word_absent`; no
string given up by every match and no second call at the default; the
strings the first match gives up as the hypothesis counts them; at most
17 cycles a step, and `\Y` at most 1.25 times `a{0}` over the random
file; each compiling and each refusal within a tenth of a second; the
timed run not against the cycles. Past any of these, a stop for the
maintainer's decision, with the crate's count of the case.

## The counts

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better. The instructions are by
the median of one round a side. Cycles a row are of the whole case, the
query over its 200 000 rows, the mean of the rounds' medians as the
report gives it.

| case | cycles, min/median | control | instructions | base a row | end a row |
|---|--:|--:|--:|--:|--:|
| `regexp_trim_g` | 0.450/0.450 | 0.993 | 0.439 | 1 943 | 873.9 |
| `regexp_trim_twice` | 0.991/0.981 | 1.005 | 1.003 | 352.6 | 345.9 |
| `regexp_trim_utf8_g` | 0.449/0.455 | 1.003 | 0.439 | 1 938 | 881.5 |
| `regexp_trim_url_g` | 0.603/0.604 | 0.993 | 0.480 | 2 594 | 1 565 |
| `regexp_trim_url_twice` | 1.011/0.987 | 1.031 | 1.003 | 348.9 | 344.2 |
| `regexp_word` | 1.028/1.037 | 0.998 | 1.002 | 105.2 | 109.1 |
| `regexp_word_bound` | 0.094/0.094 | 1.002 | 0.104 | 1 184 | 111.8 |
| `regexp_word_bound_scripts` | 1.053/1.054 | 0.984 | 1.053 | 1 425 | 1 502 |
| `regexp_word_bound_utf8` | 0.105/0.106 | 0.999 | 0.112 | 1 180 | 124.6 |
| `regexp_word_absent` | 0.987/0.981 | 0.997 | 1.002 | 105.1 | 103.2 |
| `regexp_word_bound_absent` | 0.071/0.072 | 1.006 | 0.098 | 1 488 | 107.1 |
| `regexp_anchor_branch` | 0.124/0.122 | 1.004 | 0.114 | 2 408 | 294.7 |
| `regexp_q29` | 1.008/1.001 | 0.999 | 1.001 | 395.6 | 396.0 |
| `regexp_q29_az` | 0.036/0.037 | 1.004 | 0.038 | 10 809 | 399.0 |
| `regexp_slash_www` | 1.016/0.944 | 0.989 | 1.004 | 235.9 | 222.7 |

Runs, cycles then instructions, each with its base's and its
candidate's runs under [family/](family):

- trims: `ab-Y7iJ1Y` (base `pg-regexp-SOIqjP`, `pg-regexp-YeCF09`; end
  `pg-regexp-8IiO2x`, `pg-regexp-kEcqOY`) and `ab-HqhjHY` (base
  `pg-regexp-5XnhA6`; end `pg-regexp-0UpEGx`);
- trims of the URLs: `ab-zqA6hG` (base `pg-regexp-gSFbLu`,
  `pg-regexp-fbIceR`; end `pg-regexp-xt6m3w`, `pg-regexp-ENk7EU`) and
  `ab-y4xo0E` (base `pg-regexp-xGISWZ`; end `pg-regexp-syFPTe`);
- bounds: `ab-ysf3tn` (base `pg-regexp-JNEt98`, `pg-regexp-ioRuBT`;
  end `pg-regexp-li6q86`, `pg-regexp-FJ3l8A`) and `ab-bzMw7C` (base
  `pg-regexp-KHV8vd`; end `pg-regexp-B5Aihf`);
- absent: `ab-yogGoz` (base `pg-regexp-t5MhEX`, `pg-regexp-u40v4i`;
  end `pg-regexp-G3W41a`, `pg-regexp-h5Pzrb`) and `ab-wIBGJd` (base
  `pg-regexp-JUvla1`; end `pg-regexp-nwqfnZ`);
- anchors: `ab-d6sKwd` (base `pg-regexp-kk5sU7`, `pg-regexp-snzzl8`;
  end `pg-regexp-NFXv7c`, `pg-regexp-o7bY4K`) and `ab-k9N1xW` (base
  `pg-regexp-9iwYty`; end `pg-regexp-QrjhdE`).

Every new case the crate computes at the end took 0.037 to 0.604 of
the base's cycles by the median, 0.036 to 0.603 by the least counts,
each beyond the control's move. `regexp_word_bound_scripts`, the core's
at both sides, took 1.053 by the least counts and 1.054 by the median,
its instructions 1.053: some 77 cycles and 321 instructions a row
more.

The twins, the crate's at both sides:

- `regexp_word` read 1.028 and 1.037 by cycles at 1.002 by
  instructions, the control 0.998. The base read 20.91 to 21.42 M
  cycles a run, the end 21.50 to 21.93: apart, with the same
  instructions. The same search of `photo` over the strings of many
  scripts, `regexp_word_absent`, read 0.987 and 0.981. Against the
  same base, the count of the controls at the shared paths read
  `regexp_word` 1.014 and 1.008 by cycles, 1.001 by instructions.
  Read after the count, between task 2.5's last shape, `ccb7b8fd`, and
  the end, the machine code of the filter and of `find_apart` is the
  same, and their places in a 64-byte line moved (see "The machine
  code"). The maintainer then took these cycles as the place of the
  code (see "The maintainer's decisions at the count").
- `regexp_slash_www` read 1.016 by the least counts and 0.944 by the
  median: the base's first round read 46.0 to 53.8 M cycles, its
  second 43.5 to 44.0, the end 44.2 to 45.1, within the base's spread.
  `regexp_trim_url_twice`, 1.011 and 0.987, likewise: the base 67.7 to
  72.2 M, the end 68.4 to 69.3.
- `regexp_trim_twice` 0.991 and 0.981, `regexp_q29` 1.008 and 1.001;
  the instructions of every twin within 0.4 per cent.

Each case over its twin at the end, M cycles a run by the median, and
in brackets by the least counts:

- `regexp_trim_g` over `regexp_trim_twice`: 174.78 against 69.17,
  2.527 (2.524);
- `regexp_trim_url_g` over `regexp_trim_url_twice`: 313.08 against
  68.84, 4.548 (4.492);
- `regexp_trim_utf8_g` over `regexp_trim_g`: 176.31 against 174.78,
  1.009 (0.996);
- `regexp_word_bound` over `regexp_word`: 22.37 against 21.82, 1.025
  (1.028); against the base's `regexp_word`, 21.04, 1.063;
- `regexp_word_bound_utf8` over `regexp_word_bound`: 24.92 against
  22.37, 1.114 (1.110);
- `regexp_word_bound_absent` over `regexp_word_absent`: 21.41 against
  20.63, 1.038 (1.031);
- `regexp_anchor_branch` over `regexp_slash_www`: 58.94 against
  44.54, 1.323 (1.326);
- `regexp_q29_az` over `regexp_q29`: 79.81 against 79.21, 1.008
  (0.992); instructions 469.69 against 469.61 M, 1.0002.

## The maintainer's decisions at the count

Four thresholds were passed. The maintainer accepted all four on
2026-12-10 and had them recorded as findings, with no try now:

1. **`regexp_trim_g` over `regexp_trim_twice`, 2.527, past 2.** The
   crate's count of the case over `p`: every match takes a sizing of
   346.7 and a write of 364.1 cycles a string, 23.11 and 24.27 a byte,
   where the twin's two first matches take 81.1 and 86.4. The sizing
   and the write each search the string whole, some 2.3 steps a byte,
   where each first match stops in some 3 steps at its end. Its
   finding: the replacement of every match searches twice, and a
   roadmap entry, written at the close, keeps the matches the sizing
   finds for the write.
2. **`regexp_trim_url_g` over `regexp_trim_url_twice`, 4.548, past 4.**
   The same over `v`: 658.6 and 678.5 cycles a string against 69.2 and
   73.2. The same finding and entry.
3. **`regexp_word_bound_scripts`, 1.053 of the base's cycles, past 5
   per cent**, its instructions 1.053. The crate's count over `s`:
   every one of the 200 000 strings given up past ASCII, at 59.3 cycles
   and 213.3 instructions a string, its first byte past ASCII near its
   start, 1.5 steps a string; the query took some 77.5 cycles a row
   more, so some 18 in the step. The compiling takes the pattern, so
   the base's cycles read as rows given up, not as a pattern refused.
   Its finding: the cost of a string given up.
4. **Cycles a step past 17** for two patterns. `\Y` over the random
   file: 19.97, where `a{0}`, no constraint, reads 19.48 over the same
   file, the cost a match of the path of every match, some 350 cycles
   for each of the some 900 empty matches of a string. `\y[0-9]+\y` over
   `s`: 39.08, as a string given up is charged some 1.5 steps for the
   59 cycles of its call.

And one decision on a twin no threshold of this count judges:

5. **`regexp_word`, 1.028 and 1.037 of the base's cycles at 1.002 of
   its instructions**, against 1.014 and 1.008 at the final recount of
   the controls against the same base. The machine code between task
   2.5's last shape and the end, `disasm-0WmOYC`
   ([disasm/disasm-0WmOYC-2.8-against-2.5.txt](disasm/disasm-0WmOYC-2.8-against-2.5.txt)),
   shows the code of the filter and of `find_apart` the same and their
   places in a 64-byte line moved. On 2026-12-10 the maintainer took
   these cycles as the place of the code.

## The timed runs

After the counts, milliseconds by the median:

`ab-AItURy` (base `pg-regexp-TVYK8U`, `pg-regexp-GMJmuK`; end
`pg-regexp-xDlzWK`, `pg-regexp-5ZOm9e`), 1 min 29 s
([family/times-ab-AItURy.md](family/times-ab-AItURy.md)):

| case | base | end | min | median | control |
|---|--:|--:|--:|--:|--:|
| `regexp_anchor_branch` | 107.280 | 13.300 | 0.122 | 0.124 | 1.006 |
| `regexp_q29` | 17.608 | 17.738 | 1.011 | 1.007 | 1.006 |
| `regexp_q29_az` | 478.150 | 17.728 | 0.037 | 0.037 | 1.002 |
| `regexp_trim_g` | 87.078 | 39.789 | 0.453 | 0.457 | 0.999 |
| `regexp_trim_url_g` | 115.763 | 69.949 | 0.604 | 0.604 | 0.997 |
| `regexp_word_bound` | 52.398 | 5.128 | 0.097 | 0.098 | 0.998 |

`ab-LGyQ3Y` (base `pg-regexp-YoY6gs`, `pg-regexp-xbrWMe`; end
`pg-regexp-UYEiwH`, `pg-regexp-bneaoM`), 22 s
([family/times-ab-LGyQ3Y.md](family/times-ab-LGyQ3Y.md)):

| case | base | end | min | median | control |
|---|--:|--:|--:|--:|--:|
| `regexp_word_bound_absent` | 65.637 | 4.810 | 0.072 | 0.073 | 1.012 |
| `regexp_word_bound_scripts` | 62.687 | 66.641 | 1.057 | 1.063 | 1.007 |
| `regexp_word_bound_utf8` | 52.251 | 5.654 | 0.107 | 0.108 | 1.004 |

The ratios are those of the cycles: the anchors 0.124 against 0.122,
`regexp_q29_az` 0.037 as the cycles, the trims 0.457 and 0.604
against 0.450 and 0.604, the bounds 0.098, 0.073 and 0.108 against
0.094, 0.072 and 0.106, and `regexp_word_bound_scripts` 1.063 against
1.054, slower in both. No contradiction.

## Result: the crate alone

`pg-regex-check classes` ([crate/classes.txt](crate/classes.txt)),
from its own server of the same `PG_CONFIG`, PostgreSQL 19rc2 of
Unicode 17.0 and ICU of Unicode 17.0: `C` `alnum` 3 ranges and `space`
2, [crate/classes-C.txt](crate/classes-C.txt); `pg_c_utf8` `alnum`
762 and `space` 10, 25 characters. The file of `pg_c_utf8` holds the
ranges of the gate's file, `crates/pg-regex/tests/data/`, written from
PostgreSQL master, and differs from it in the line of the server's
version alone, so it is not kept again.

Each pattern was counted by the classes of its case's collation as the
step gives them: none to a pattern that names no class and reads no
bound; `alnum` of `pg_c_utf8` over ASCII alone to `\yphoto\y` and
`\y[0-9]+\y`, whose bounds alone read it, as `Classes::with_ascii`
gives it. The trims by every match, the filters as filters, the others
by the first match. The second call of `regexp_trim_twice` was counted
over `p` and `v` as they are, not over the first call's results.

In steps, at the default budget, `--budget 125506000`
([crate/steps.txt](crate/steps.txt)): 3 125 calls over 3 125 batches
of 64 for each pattern over the columns, 16 over 16 over the files of
characters, one a batch. `\y[0-9]+\y` over `s` gave up 200 000 strings
past ASCII by the first match, every one; no other pattern gave up a
string, by any reason. The steps and words a byte of all a pattern's
passes:

- `^\s+|\s+$` over `p`, under `C` and under `pg_c_utf8`: 4.767 each;
  `^\s+` and `\s+$`: 2.150 each;
- `^\s+|\s+$` over `v`: 4.201; `^\s+` and `\s+$`: 2.029 each;
- `\yphoto\y` over `u`: 0.925 under `C`, as `photo`, and 1.071 under
  `pg_c_utf8`, the check of the bytes of each of the 28 612 strings
  where the search finds `photo`, some 74 steps, its length;
- over `s`: `\y[0-9]+\y` 0.019, 1.5 steps a string; `\yphoto\y` and
  `photo` 1.000 each;
- over `u`: `(^|/)www\.` 2.534, `/www\.` 2.350; the key of query 29 by
  `\A` and `\Z` and by `^` and `$` 0.985 each;
- `\Y` and `a{0}` by every match under `C`: 6.033 each over the random
  file and 6.034 each over the repeated one.

In cycles, the medians of five readings after one, run by the
maintainer under `sudo` at 09:15, on the cores 12 to 17 but one
reading on core 8, all 25 counts ending with 0
([crate/cycles.txt](crate/cycles.txt)). A call's five readings agree
within some 4 per cent, the short calls' rounded to two places, and
`\y[0-9]+\y`'s within 12, the one on core 8 the highest. Cycles a
step, the call's cycles a byte, the filter's match alone, over its
steps and words a byte above:

- `^\s+|\s+$` over `p`: 9.94 under `C`, 9.83 under `pg_c_utf8`; its
  twin's `^\s+` 2.51 and `\s+$` 2.68;
- `^\s+|\s+$` over `v`: 4.17; `^\s+` 0.45 and `\s+$` 0.47;
- `\yphoto\y` over `u`: 0.89 under `C` and 0.96 under `pg_c_utf8`,
  `photo` 0.85;
- over `s`: `\y[0-9]+\y` 39.08; `\yphoto\y` 0.73, `photo` 0.73;
- `(^|/)www\.` 0.94, `/www\.` 0.62; query 29's key by `\A` and `\Z`
  3.35, by `^` and `$` 3.33;
- `\Y` 19.97 and `a{0}` 19.48 over the random file, 1.025; 15.10 and
  15.90 over the repeated one, 0.950.

All but two under the 17 cycles a step the budget's default was set
by: `\y[0-9]+\y` over `s` and `\Y` over the random file, the fourth
decision above.

Compiling, `--compile`, the medians of 21 readings after one, at
4.5 GHz. The step's first try with no class refuses each pattern with
a class or a bound in 0.5 to 1.2 thousand cycles; then the compiling
with the collation's classes takes each. The compiling, the median and
in brackets the most of the 21 readings, and the memory the compiled
pattern holds:

- Under `C`: `^\s+|\s+$` 0.111 M cycles (0.172 M), 1 004 bytes;
  `^\s+` 0.024 M, 324 bytes; `\s+$` 0.017 M, 316 bytes; `\yphoto\y` as
  a filter 0.094 M (0.131 M), 3 065 bytes; `\Y` 0.048 M (0.072 M),
  928 bytes.
- Under `pg_c_utf8`: `^\s+|\s+$` 0.445 M (0.498 M), 8 120 bytes;
  `\yphoto\y` as a filter 0.096 M (0.119 M), 3 065 bytes;
  `\y[0-9]+\y` as a filter 0.114 M (0.123 M), 1 116 bytes, taken.
- With no class: `photo` as a filter 0.063 M (0.102 M), 1 605 bytes;
  `(^|/)www\.` 0.161 M (0.224 M), 6 689 bytes; `/www\.` 0.063 M
  (0.097 M), 965 bytes; query 29's key by `\A` and `\Z` 0.570 M
  (0.674 M), by `^` and `$` 0.562 M (0.570 M), 19 267 bytes each;
  `a{0}` 0.030 M, 252 bytes, taken at the first try.

The most, query 29's key by `\A` and `\Z`, 0.570 M cycles, its most
reading 0.674 M: 0.13 and 0.15 ms at 4.5 GHz.

## Runs that counted nothing

Before the first count, `cargo ab measure --base 99a4ba04 --candidate
f3a12729 --family regexp --cases '^nothing$' --deadline 300` built the
release libraries of both sides and found the family's tables made,
so that no build fell within the deadline of a count; its cases
matched none of the family's, by intent, and it ended with its
expected error "timings.csv has no timings": `ab-mBWJlM` (base
`pg-regexp-lsEOE4`,
`pg-regexp-dQCpqU`; end `pg-regexp-DW9acb`, `pg-regexp-RP3X4G`). It is
kept under [family/](family): the `ab-` folder with the logs of the two
installs, its four summaries of no row and the tool's own output to
the terminal, `terminal.txt`, which ends with the error; and each run
with its `run.log`, its `summary.txt`, and its `timings.csv` of a
header alone. No count was run again.

## The controls, counted before

The **controls** are cases the crate computes at both sides of the
change, so that a ratio of theirs shows what the change costs the
patterns taken before it. The measurement plan counted them twice
before the new cases: at task 2.2, as every walk of the crate changed,
and at task 2.5, as the paths every call of the first match shares
changed. A count of the controls is five groups, by `--cases`
`'^regexp_(q29|host|like_q29|match_host|substring_host)$'`,
`'^regexp_(start|nth|match_piece)$'`,
`'^regexp_(word|g_path|filter_path)$'`,
`'^regexp_(space_g|digits|filter_not_digits)$'` and
`'^guard_(filter_)?refused$'`, the last two cases the core's at both
sides: cycles in two rounds, then instructions in one round a side,
each with `--deadline 300`, none run again. Each report is kept under
[family/](family) as `cycles-<id>.md` or `instructions-<id>.md`, and
its last line names its runs, kept beside it as the runs above, with
their `build.txt`, `plans.txt`, `power.txt`, `source.txt`,
`summary.txt` and `timings.csv`. The family's SQL and `bench/pg`'s
`README.md`, the protocol, are the same at every commit named here, so
the protocol of these runs is [protocol.md](protocol.md) too.

The commits. `4a8e37b6` is task 2.1 before the branch was rebased,
now `99a4ba04`; `0c6a9ec9` is task 2.2 as first written, and
`c03e31a4` task 2.2 with the copy of the search for a pattern that
holds a constraint, now `c7cb8d07`; these trees differ from the
rebased ones only in `openspec/`. `77331ce1` is task 2.4. `0525f674`
is task 2.5 at its first count, before the tries on its machine code;
`ccb7b8fd` is its last shape, whose code is that of `3412388d` but for
comments and tests. The `source.txt` of a run names as `HEAD` the
commit the family was taken from: `d03fc9e4`, a commit of task 2.3
before the rebase, for the count with the copy.

The groups, in the order they ran on 2026-12-09:

1. **Task 2.2, the first count**, `0c6a9ec9` against `4a8e37b6`, from
   10:18 to 10:24, on mains but the guards, on battery: cycles
   `ab-5WuyUr`, `ab-41q0jl`, `ab-jeSGMx`, `ab-8rP0Kw` and `ab-ZB5yUe`;
   instructions `ab-5kPfAG`, `ab-rZGFWd`, `ab-CeBbtZ`, `ab-GepkIh` and
   `ab-GG9hS1`. It passed the threshold of 2 per cent more
   instructions: `regexp_substring_host` 1.027 and `regexp_match_piece`
   1.022; and the cycles of `regexp_like_q29` read 1.050 and 1.033,
   the control 0.993. So task 2.2 made the copy of the search, as the
   plan said to do past a threshold.
2. **Task 2.2 with the copy**, `c03e31a4` against `4a8e37b6`, from
   11:23 to 11:29, on battery: cycles `ab-H4R2ND`, `ab-antl2V`,
   `ab-41nFTO`, `ab-n5ZAmE` and `ab-FCV3Yi`; instructions `ab-ISaqjO`,
   `ab-Bxgpzc`, `ab-PMHrRw`, `ab-8bfkdE` and `ab-pyU7pK`. Every control
   at the base's instructions or fewer, 0.989 to 1.000; the cycles of
   `regexp_host` 1.021 and 1.013, the control 0.995, and of
   `regexp_like_q29` 1.036 and 1.015, the control 1.002, the others
   within. The maintainer took those cycles as the place of the code.
   `docs/measuring.md` asks for mains; the same controls were counted
   again on mains, against the same base, in group 5.
3. **Task 2.5, the first count**, `0525f674` against `99a4ba04`, from
   19:14 to 19:19, on mains: cycles `ab-iouGOV`, `ab-6Jiwr9`,
   `ab-t2xMjB`, `ab-pLbe8l` and `ab-VNEtFe`; instructions `ab-MTgcuV`,
   `ab-S7fnQW`, `ab-J53BKe`, `ab-7bYNQ8` and `ab-E00uVI`. It passed the
   threshold of the cycles: `regexp_filter_path` 1.030 and 1.031, the
   control 1.008; `regexp_word` 1.019 and 1.023, the control 0.989;
   `regexp_start` 1.020 by its least counts. The instructions read at
   most 1.018.
4. **Its diagnostic against task 2.4**, `0525f674` against `77331ce1`,
   from 19:21 to 19:23, on mains, of the cases past the threshold and
   their groups: `ab-xfxxD2` and `ab-NEtXOs`, the cycles and the
   instructions of `'^regexp_(word|g_path|filter_path)$'`, and
   `ab-SypxfN` and `ab-WAml9u`, of `'^regexp_(start|nth|match_piece)$'`.
   Against task 2.4 the instructions of `regexp_word` read 1.017, of
   `regexp_filter_path` 1.015 and of `regexp_start` 1.012: what group 3
   found came with task 2.5. Task 2.5 then searched its machine code,
   each try a hypothesis written before it, until the find's sizing and
   the filter's loop over its answers were those of task 2.4.
5. **Task 2.5, the final recount**, `ccb7b8fd` against `99a4ba04`,
   from 21:34 to 21:40, on mains: cycles `ab-3o3Jf9`, `ab-wPYStC`,
   `ab-jEPiIw`, `ab-UJtVME` and `ab-I77nHK`; instructions `ab-2htLlf`,
   `ab-Wksy32`, `ab-PZ5FSN`, `ab-doUcS4` and `ab-jTcm2n`. It decides the
   change's thresholds for the controls, as the plan says: the
   instructions 0.990 to 1.009, the most `regexp_start`; the cycles
   within the spread and the control's move, `regexp_start` 1.012 and
   1.010, the control 1.012, `regexp_word` 1.014 and 1.008, the control
   1.000, and the guards 0.951 to 0.973, the controls 0.979 and 0.980.
6. **Its diagnostic against task 2.4**, `ccb7b8fd` against `77331ce1`,
   from 21:40 to 21:41, on mains: `ab-BUSpWL` and `ab-b4W2Nr`, the
   cycles and the instructions of
   `'^regexp_(word|filter_path|start|match_piece)$'`. `regexp_start`
   read 1.012 and 1.026 by cycles, the control 1.001, and 1.009 by
   instructions; `regexp_word` 1.014 and 1.014, the control 1.021, and
   1.001.

These are 46 reports and 138 runs.

## The machine code

`tessera-bench --disasm --module kernels` compares the machine code of
the kernels' library of two builds function by function, and gives the
place in a 64-byte line of each changed function's entry and of the
heads of its loops. Three of its reports are kept under
[disasm/](disasm), each named by its run, its candidate and its base:

- [disasm-JEBxnL-2.5-against-2.4.txt](disasm/disasm-JEBxnL-2.5-against-2.4.txt):
  task 2.5 at the end of the tries on its machine code, the working
  tree on `0525f674`, against task 2.4, `77331ce1`, the diagnostic of
  group 4 above: the find's sizing and the filter's loop over its
  answers are those of 2.4, and the match takes 5 instructions more an
  answer with no match.
- [disasm-Wl3rFF-2.5-against-2.1.txt](disasm/disasm-Wl3rFF-2.5-against-2.1.txt):
  the same tree against the base, `99a4ba04`.
- [disasm-0WmOYC-2.8-against-2.5.txt](disasm/disasm-0WmOYC-2.8-against-2.5.txt):
  the end, `f3a12729`, against task 2.5's last shape, `ccb7b8fd`, read
  for `regexp_word` after the count of the new cases: the code of the
  filter, `tess_text_regexp_filter`, and of `find_apart` is the same,
  and their places in a 64-byte line moved.

The machine code read at task 2.2 is not kept here.

## The gate's timed runs

The crate's test `the_classes_of_unicode`, the gate, compiles each
pattern of its list, with its groups and as a filter, by the classes
PostgreSQL master gives under `pg_c_utf8`, `pg_unicode_fast` and
`und-x-icu`, and holds each to its pin, taken or refused. With
`PG_REGEX_GATE_TIMES=1` it also prints the median of nine compilings of
each case, a pattern under a collation with its groups or as a filter,
and `PG_REGEX_GATE_COLLATION` names the one collation a run times. As
the change's tasks asked, each timed run was the binary of the crate's
unit tests in a release build, one a collation, under
`perl -e 'alarm 300; exec @ARGV'`, so that the alarm stops the process
that compiles; each ended with its test passed. The
bound is a compiling or a refusal within 90 ms, a tenth short of the
tenth of a second that `Regex::new` documents. The logs are kept under
[gate/](gate), named by task and collation:

- **Task 2.3, the anchors**, on 2026-12-09 from 11:29 to 11:38:
  `2.3-pg_c_utf8.log`, `2.3-pg_unicode_fast.log` and
  `2.3-und-x-icu.log`, 426 cases each, among them six patterns of
  anchors beside `\w` and `\s`, as `(?:^|\s)(\w+)`, `^\s+|\s+$` and
  `(?:^|x)\w{1,4}`. No case with a constraint passed 90 ms: the slowest
  was `(?:^|x)\w{1,4}`, 82.5 ms as a filter under `pg_c_utf8` and 81.2
  ms with its groups under `und-x-icu`. 38, 37 and 36 cases passed 90
  ms under the three collations, every one a pattern without a
  constraint, as `\w{1,7}$` to `\w{1,12}$`, `[^[:upper:]]{1,7}` and
  `[^[:alnum:]]{1,4}`, up to 153.3 ms; the line of each says what the
  crate does with it. `2.3-before-pg_c_utf8.log` is the same run of the
  code before the anchors, 414 cases under `pg_c_utf8`: the same 38
  cases past 90 ms, up to 156.1 ms, the anchors' code taking 0.975 to
  0.991 of their times. `2.3-pins.log` is the run of the pins alone,
  `cargo test --release --locked -p pg-regex the_classes_of_unicode`,
  which passed.
- **Task 2.5, the bounds beside `\w`**, from 18:40 to 18:43:
  `2.5-pg_c_utf8.log`, `2.5-pg_unicode_fast.log` and
  `2.5-und-x-icu.log`, 434 cases each, the four patterns of bounds
  `\y\w+\y`, `\y\w{1,20}\y`, `\y\w{1,4}` and `\y\w{1,5}` among them.
  No case with a constraint passed 90 ms: the slowest bound was
  `\y\w{1,4}`, 79.3 ms as a filter under `pg_c_utf8`, and the slowest
  anchor `(?:^|x)\w{1,4}`, 82.9 ms with its groups there. 37, 39 and 38
  cases passed 90 ms, none with a constraint. Its run of the pins, the
  test's whole output of 237 KB, is not kept.

## Verdict

1. Holds but for `regexp_trim_url_g`, 0.604 for at most a half, its
   time 0.604 too: the trim walks the whole URL. The other new cases
   the crate computes took 0.037 to 0.455 of the base's cycles, every
   one beyond the control's move, as the threshold asks.
2. Does not hold, and the thresholds are passed: 2.527 for 1.5 and
   2, and 4.548 for 3 and 4; the first and the second decision.
3. Holds: 1.009.
4. Holds: 1.025, and 1.063 against the base's `regexp_word`.
5. Holds within its threshold, not its hypothesis: 1.323 for 1.3, at
   most 1.5.
6. Holds: 1.008 by the median, 0.992 by the least counts, 1.0002 by
   the instructions, within 2 per cent.
7. Holds within its threshold, not its hypothesis: 1.114 for 1.1, at
   most 1.2; the crate's filter takes 75.2 cycles a string under
   `pg_c_utf8` against 60.6 under `C`, the check of bytes.
8. Does not hold, and the threshold is passed: 1.053 for 1.03, at most
   1.05; the third decision.
9. Holds: 1.038.
10. Holds: no string given up by every match, one call a batch, and
    200 000 strings given up past ASCII by `\y[0-9]+\y` over `s`, none
    by any other pattern.
11. Holds but for `\Y` over the random file, 19.97, and `\y[0-9]+\y`
    over `s`, 39.08, past the 17; the fourth decision. `\Y` over
    `a{0}` 1.025, within 1.1.
12. Holds: 0.570 M cycles at most, 0.13 ms; every refusal within 1.2
    thousand cycles.
13. Holds: the timed runs as the cycles.

Four thresholds are passed, and the maintainer accepted each as a
finding. The twin `regexp_word` read 1.028 and 1.037 by cycles with
its instructions the same; it is no threshold of this count, and the
maintainer took its cycles as the place of the code, its machine code
the same.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
