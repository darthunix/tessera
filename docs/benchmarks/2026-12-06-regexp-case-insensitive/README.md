# Matching without regard to case, `regexp-case-insensitive`, 2026-12-06

The count of the OpenSpec change `regexp-case-insensitive`. Before it,
matching without regard to case went to the core's function a row at a
time, even inside Tessera's batch nodes: `~*` and `!~*` were not
registered, so a filter by them ran through the core's interpreter
inside `TessFilter`; `regexp_like` and `regexp_match` with flags were
not registered either; and the step of `regexp_replace` left every row
of a call with `i` to the core's function. Now they are batch functions
on the crate `pg-regex`: the step builds, once a compiling, a table of
the lower and upper case of the pattern's characters and of ASCII by
the core's own mapping of one character under the call's collation, and
the crate folds the pattern by it, as the core's `allcases` and `range`
do. Cycles decide, by the maintainer's rule; instructions stand beside
them.

- **Tessera**, release builds. The base is `cc9e1c49`,
  "regexp-case-insensitive 2.1: the cases without regard to case",
  which adds the family's ten new cases and changes no code. Two
  candidates were counted, each at the branch's commit of the day:
  `de9474e4`, "regexp-case-insensitive 2.8: the crosscheck draws calls
  without case", `main` after pull request 233, which kept the ids of
  the base and of this commit; and `bf32f892`, "regexp-case-insensitive
  2.9: a filter's core rows reset once a word", which a merge by rebase
  gives another id. `cargo ab` builds both sides in its own directories
  and takes the family from the branch for both.
- **PostgreSQL** 19rc2, release, without LLVM, with ICU, with pg_pmu
  (`~/git/tessera-duckdb/target/pg19`).
- **The stand's locale**, the family's database, read by `SELECT
  datlocprovider, datcollate, datctype FROM pg_database WHERE datname =
  current_database()` before the runs: provider `c`, libc; `datcollate`
  `C.UTF-8`; `datctype` `en_US.UTF-8`. No case depends on it: every case
  whose way through the step matters names its collation.
- **The sources and the protocol.** Each run's `source.txt` holds the
  commit the family was taken from and the SHA-256 of the libraries
  installed and of `postgres`. The family's SQL, `setup.sql`,
  `reading.sql` and `regexp.sql` of `bench/pg`, was the same in all 106
  runs, as at the base and on the branch after the change. The protocol
  fixed before the runs, the `README.md` of `bench/pg` that `cargo ab`
  copies into each run as `protocol.md`, was the same in every run too,
  so it is kept once, [protocol.md](protocol.md).
- **`regexp`**: the family's own table `bench_regexp` of 200 000 rows,
  a URL `u` of 60 to 100 bytes, 73.4 on average, and a string `x` of 8
  to 16; and the table `bench_regexp_cases`, made once from `u` with its
  host's `site` written in turn as `ſite`, `Site`, `SITE` and `site`,
  200 000 rows of 73.6 bytes on average, so that letters whose cases
  differ in length in UTF-8 occur and match. Its ten new cases:
  - `regexp_ci_filter_path`: `count(*) WHERE u COLLATE "C" ~*
    '/(?:PHOTO|VIDEO)/'`, its twin with case `regexp_filter_path`;
  - `regexp_ci_like_q29`: `regexp_like(u COLLATE "C",
    '^HTTPS?://(?:WWW\.)?([^/]+)/.*$', 'i')`, its twin
    `regexp_like_q29`;
  - `regexp_ci_g_path`: `max(regexp_replace(u COLLATE "C", '[^A-Z]+',
    ' ', 'gi'))`, its twin `regexp_g_path`;
  - `regexp_ci_match_piece`: the group 2 of `regexp_match(u COLLATE
    "C", '^(HTTPS?)://(?:WWW\.)?[^/]+/([A-Z]+)', 'i')` as a grouping's
    key, its twin `regexp_match_piece`;
  - `regexp_ci_word`: `count(*) WHERE u COLLATE "C" ~* 'PHOTO'`, a
    literal of five letters, 32 literals once folded, its twin
    `regexp_word`;
  - `regexp_word`: `count(*) WHERE u COLLATE "C" ~ 'photo'`, one
    literal;
  - `regexp_ci_c_utf8`: the pattern of `regexp_ci_filter_path` under
    the builtin provider's `pg_c_utf8`, its twin that case;
  - `regexp_ci_beyond_ascii`: `count(*) FROM bench_regexp_cases WHERE v
    COLLATE "pg_c_utf8" ~* 'ſite1'`, `ſ` folding to `ſ` and `S`, of two
    bytes and one; its twin `regexp_ci_cases_ascii`, the same with
    `Site1`;
  - `guard_ci_flags`: `count(*) WHERE regexp_like(u COLLATE "C",
    '/(?:photo|video)/', 'ix')`, flags with `x`, which Tessera leaves to
    the core's function in both.

  The same commit changed the SQL of five cases: the twins
  `regexp_filter_path`, `regexp_like_q29`, `regexp_g_path` and
  `regexp_match_piece` read their column under `COLLATE "C"`, as their
  new cases do, so that each pair differs by case alone; and the flags
  of `guard_flags_refused` became `gx` in place of `gi`, as `gi` became
  the crate's. The controls, computed in batches at the base too:
  `regexp_q29`, `regexp_filter_path`, `regexp_like_q29`,
  `regexp_g_path`, `regexp_match_piece` and `regexp_word`; the guards,
  `guard_filter_refused`, a filter's pattern the crate refuses, and
  `guard_flags_refused`, whose rows the core's function computes through
  the step's frame at both sides.
- **The plans.** At the base the new filters ran in `TessFilter`'s row
  filter, "Rows Removed by Residual Filter", the core's interpreter; at
  the end in its "Batch Filter". The values ran in a batch projection at
  both, the call by the projection's row expression at the base where it
  was not registered, and by the step's rows of the core for
  `regexp_replace` with `gi`. Every case ran one plan shape on both
  sides in every run, as each report says by flagging none.
- **The counts**: six groups of two to four cases, so that each fits
  its deadline, by `--cases`
  `'^(regexp_ci_(filter_path|like_q29|word)|guard_ci_flags)$'`,
  `'^regexp_ci_(g_path|match_piece|c_utf8)$'`,
  `'^regexp_ci_(beyond_ascii|cases_ascii)$'`,
  `'^regexp_(q29|filter_path|like_q29|word)$'`,
  `'^regexp_(g_path|match_piece)$'` and
  `'^guard_(filter|flags)_refused$'`. Each is `cargo ab measure --base
  cc9e1c49 --family regexp --counters --cycles --rounds 2 --deadline
  300`, then the same with `--counters` alone for the instructions
  ([family/](family)), at the default of `tessera.regexp_call_budget`.
- **The crate alone**: `pg-regex-check cases` wrote the tables of cases
  of the patterns under `C` and `pg_c_utf8` from the bench cluster,
  [crate/c.txt](crate/c.txt) and [crate/cutf8.txt](crate/cutf8.txt);
  the family's columns `u`, `x` and `v` were written to files by
  `\copy`, which are not kept; and [crate/crate.sh](crate/crate.sh) ran
  `pg-regex-check count --cases` over them, in steps at the default
  budget by the build with the feature `steps`
  ([crate/steps.txt](crate/steps.txt)), and in cycles by the
  processor's counters, run by the maintainer under `sudo`, as the
  counters need root on macOS ([crate/cycles.txt](crate/cycles.txt)).
- **Machine**: Apple M5 Pro, 18 cores, on AC power, as each run's
  `power.txt` and each report say. The other sessions on the machine
  held their work by agreement for both counts; the load was 0.6 before
  the first and 1.6 to 2 during it, with a virtual machine and the
  Activity Monitor running.

## Hypotheses

Written in the design before the runs:

1. Each new case without regard to case but the guard in far fewer
   cycles than at the base, some tenth or less, as for the twins against
   the core's function: the core builds its automata's states again at
   each row and turns each string into 4-byte characters, with or
   without `REG_ICASE`.
2. Each case without regard to case within a tenth of its twin's cycles
   a row: the same automata a byte a step, and for
   `regexp_ci_filter_path` a search of many literals in place of a few.
3. `regexp_ci_word` within a half of the cycles of `regexp_word` a row,
   as counted by the crate alone: 32 literals by `Teddy` against one by
   `memchr`.
4. `regexp_ci_c_utf8` as `regexp_ci_filter_path`, the same folding for
   the same pattern; `regexp_ci_beyond_ascii` within a tenth of
   `regexp_ci_cases_ascii`, the same count of literals, of several
   lengths in bytes.
5. The guards as at the base: the core's function computes their rows
   in both, through the step's frame at the end, some 67 instructions a
   row more for a filter's `bool`.
6. The controls within their spread: a few bytes of flags read and a
   field of the key a batch.
7. The disassembly: the walks and the search of literals as at the
   base, the folding being in the parser alone.
8. No string of the family given up, nor a batch in a second call, at
   the default budget.

The thresholds: each new case without regard to case but the guard in
fewer cycles than at the base, beyond the control's move; each such case
at most one and a half times its twin's cycles a row at the end; the
guards within 5 per cent of the base's cycles; the controls within their
readings' spread and the control's move; no loop of the disassembly
longer without a reason; no string given up and no second call at the
default; the timed run not against the cycles. Past any of these, a
stop for the maintainer's decision, with the crate's count of the case
that passed it.

## The machine code

`tessera-bench --base cc9e1c49 --disasm --module kernels`, at
`de9474e4`, before any run with counters
([disasm/report.txt](disasm/report.txt)). It ends "different", as the
change adds code: the crate's walks, `find_batch`, `find_batch_from`,
`answer_covered`, `divide`, and the search of `Teddy`, are the base's
instruction for instruction, moved (`find_batch`'s loop from 60:24 to
16:24 in its line of 64 bytes, its entry from 0 to 20). What changed is
done once a call, not a row: the filter's, the match's and the
replacement's steps read the flags or the count of arguments,
`_regex_step_start` and `_filter_call` pass the case, `_regex_key_match`
compares the key's case, `_tess_table_combine` differs in registers
alone; and the compiling, `Regex::with_options`, `Cases::new`, the
parser's folding, `case_rows` of `tessera-capi`, `read_flags` and
`regex_cases`, is new.

## The first count, at `de9474e4`

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better. The instructions are by
the median. Cycles a row are of the whole case, the query over its
200 000 rows, the mean of the rounds' medians as the report gives it.

| case | cycles, min / median | control | instructions | base, a row | end, a row |
|---|--:|--:|--:|--:|--:|
| `regexp_ci_filter_path` | 0.102 / 0.103 | 0.997 | 0.107 | 1 577 | 163.2 |
| `regexp_ci_like_q29` | 0.056 / 0.057 | 1.011 | 0.051 | 2 839 | 161.5 |
| `regexp_ci_word` | 0.116 / 0.117 | 1.014 | 0.136 | 1 081 | 126.1 |
| `guard_ci_flags` | 1.071 / 1.071 | 1.003 | 1.087 | 1 585 | 1 697 |
| `regexp_ci_c_utf8` | 0.103 / 0.103 | 0.996 | 0.107 | 1 583 | 162.8 |
| `regexp_ci_g_path` | 0.473 / 0.476 | 0.992 | 0.384 | 13 005 | 6 193 |
| `regexp_ci_match_piece` | 0.045 / 0.045 | 0.998 | 0.034 | 13 682 | 610.6 |
| `regexp_ci_beyond_ascii` | 0.158 / 0.143 | 1.010 | 0.141 | 1 161 | 165.9 |
| `regexp_ci_cases_ascii` | 0.127 / 0.127 | 0.998 | 0.130 | 1 256 | 159.6 |
| `regexp_filter_path` | 1.007 / 1.007 | 1.002 | 1.002 | 122.2 | 123.1 |
| `regexp_like_q29` | 1.016 / 0.984 | 1.000 | 1.001 | 165.2 | 162.6 |
| `regexp_q29` | 1.003 / 1.006 | 0.996 | 1.000 | 391.6 | 394.0 |
| `regexp_word` | 0.987 / 0.990 | 1.001 | 1.002 | 105.7 | 104.6 |
| `regexp_g_path` | 1.005 / 1.002 | 0.969 | 1.000 | 6 197 | 6 211 |
| `regexp_match_piece` | 0.991 / 0.995 | 0.993 | 1.000 | 621.3 | 618.1 |
| `guard_filter_refused` | 1.004 / 1.002 | 1.002 | 1.000 | 791.3 | 792.7 |
| `guard_flags_refused` | 0.965 / 0.974 | 0.960 | 1.000 | 3 324 | 3 239 |

Runs, cycles then instructions, each with its base's and its
candidate's two runs under [family/](family):

- group 1: `ab-5E8rm3` (base `pg-regexp-QOfN8a`, `pg-regexp-rhXPBz`;
  end `pg-regexp-pgSGXt`, `pg-regexp-7wrtwq`) and `ab-6CYnl6` (base
  `pg-regexp-xftWxu`, `pg-regexp-p39tC6`; end `pg-regexp-aeJ724`,
  `pg-regexp-dFE5jr`);
- group 2: `ab-riEm7m` (base `pg-regexp-Kxp4on`, `pg-regexp-OKmeOX`;
  end `pg-regexp-2D901x`, `pg-regexp-Qxp6dZ`) and `ab-AqHpEG` (base
  `pg-regexp-PXjlS8`, `pg-regexp-gcgKc5`; end `pg-regexp-Blvbtp`,
  `pg-regexp-UHZtON`);
- group 3: `ab-VGY0rh` (base `pg-regexp-8JbMNF`, `pg-regexp-9IxMVk`;
  end `pg-regexp-sX7WD2`, `pg-regexp-Cc0sus`) and `ab-24wu14` (base
  `pg-regexp-coTG7c`, `pg-regexp-DKvM6O`; end `pg-regexp-KPczOH`,
  `pg-regexp-C0r8Uc`);
- group 4: `ab-eIDpdU` (base `pg-regexp-TudWeM`, `pg-regexp-DRgYxf`;
  end `pg-regexp-WDivhr`, `pg-regexp-wuo8Eh`) and `ab-EsH2wt` (base
  `pg-regexp-cpy2jR`, `pg-regexp-pMVt1G`; end `pg-regexp-eHIzgG`,
  `pg-regexp-sbSHea`);
- group 5: `ab-jgoC07` (base `pg-regexp-ALm7DJ`, `pg-regexp-ophC1E`;
  end `pg-regexp-zIiUj5`, `pg-regexp-CETnVe`) and `ab-ZWVRAp` (base
  `pg-regexp-KBJDMO`, `pg-regexp-qCzhUP`; end `pg-regexp-Vb6c7A`,
  `pg-regexp-3TdtP6`);
- group 6: `ab-DXJESw` (base `pg-regexp-eV8SPx`, `pg-regexp-PYHg13`;
  end `pg-regexp-fJgeSu`, `pg-regexp-xyfaFX`) and `ab-C711EB` (base
  `pg-regexp-xOzvoK`, `pg-regexp-U4VzNG`; end `pg-regexp-9phGqR`,
  `pg-regexp-sC5qZe`).

Every new case but the guard took 0.045 to 0.476 of the base's cycles.
The controls stayed within their spread. The guard `guard_ci_flags`
passed its threshold: 1.071 of the base's cycles and 1.087 of its
instructions.

### The guard past its threshold

`guard_ci_flags` took some 825 instructions and 112 cycles a row more
than at the base: 1 900.3 million instructions with Tessera on at the
base, 2 065.3 at the end, and 2 078.3 with Tessera off at both. At the
base the core's interpreter inside `TessFilter` computed
`regexp_like(u, p, 'ix')`, as the function with flags was not
registered. At the end the step takes the call and leaves its rows to
the core's function through its call frame, whose scratch context was
reset after each row. The hypothesis written before the try: the
core's regular expressions take blocks past the context's first block
at each row and free them, so each reset gives them back to `malloc`,
and the next row takes them again. The try reset the context once a
word for a predicate
([family/try-reset-word.diff](family/try-reset-word.diff), applied to
`de9474e4` and reverted after), counted in instructions alone by
`cargo ab measure --base cc9e1c49 --family regexp --cases
'^guard_(ci_flags|filter_refused)$' --counters --rounds 1 --deadline
300`, `ab-9C3Tlo` (base `pg-regexp-0CIEyZ`; end `pg-regexp-b3QJb5`):
`guard_ci_flags` 0.999 of the base's instructions, and
`guard_filter_refused` 0.985. The count stopped for the maintainer,
who decided on 2026-12-06 to fix it, task 2.9: a predicate's rows reset
the scratch context after the rows of a word computed together, up to
64, and after a row that leaves it holding more than 1 MiB, as a
compressed string the core detoasts there does; a value's rows still
reset it each row. The way refused: the cost accepted as the guard's.

## The recount, at `bf32f892`

The six counts again, after task 2.9, the same reading:

| case | cycles, min / median | control | instructions | base, a row | end, a row |
|---|--:|--:|--:|--:|--:|
| `regexp_ci_filter_path` | 0.103 / 0.104 | 0.997 | 0.107 | 1 569 | 163.1 |
| `regexp_ci_like_q29` | 0.057 / 0.057 | 1.006 | 0.051 | 2 838 | 162.8 |
| `regexp_ci_word` | 0.116 / 0.117 | 1.002 | 0.136 | 1 085 | 126.5 |
| `guard_ci_flags` | 1.003 / 0.998 | 1.002 | 1.000 | 1 577 | 1 573 |
| `regexp_ci_c_utf8` | 0.105 / 0.105 | 1.004 | 0.107 | 1 574 | 165.2 |
| `regexp_ci_g_path` | 0.475 / 0.475 | 0.998 | 0.384 | 12 990 | 6 170 |
| `regexp_ci_match_piece` | 0.045 / 0.045 | 0.998 | 0.034 | 13 629 | 610.4 |
| `regexp_ci_beyond_ascii` | 0.150 / 0.151 | 0.967 | 0.141 | 1 099 | 165.7 |
| `regexp_ci_cases_ascii` | 0.126 / 0.126 | 0.986 | 0.130 | 1 270 | 159.8 |
| `regexp_filter_path` | 1.006 / 1.004 | 1.014 | 1.002 | 123.5 | 123.9 |
| `regexp_like_q29` | 1.037 / 1.036 | 1.021 | 1.001 | 160.5 | 166.3 |
| `regexp_q29` | 0.997 / 1.010 | 1.023 | 1.000 | 393.4 | 397.1 |
| `regexp_word` | 0.994 / 1.022 | 1.004 | 1.002 | 106.1 | 108.5 |
| `regexp_g_path` | 0.986 / 0.964 | 0.968 | 1.000 | 6 367 | 6 136 |
| `regexp_match_piece` | 0.997 / 1.000 | 0.993 | 1.000 | 617.9 | 617.9 |
| `guard_filter_refused` | 0.975 / 0.980 | 1.010 | 0.988 | 804.3 | 787.9 |
| `guard_flags_refused` | 0.991 / 0.988 | 1.018 | 1.000 | 3 359 | 3 320 |

Runs:

- group 1: `ab-cBWMcB` (base `pg-regexp-fxx5V4`, `pg-regexp-Jjc7ML`;
  end `pg-regexp-GVP4C9`, `pg-regexp-aV16Dt`) and `ab-5w3lTs` (base
  `pg-regexp-MPSWSY`, `pg-regexp-AqykJ5`; end `pg-regexp-vATWut`,
  `pg-regexp-D6mOUS`);
- group 2: `ab-p6GaZ1` (base `pg-regexp-sUXlUt`, `pg-regexp-75IzoN`;
  end `pg-regexp-1najBO`, `pg-regexp-GdWujg`) and `ab-ilJMB1` (base
  `pg-regexp-qQ1PjF`, `pg-regexp-5aH8Qj`; end `pg-regexp-uvpXqt`,
  `pg-regexp-P1I4RQ`);
- group 3: `ab-686C22` (base `pg-regexp-buOIS9`, `pg-regexp-rVYCkF`;
  end `pg-regexp-mmmnt5`, `pg-regexp-cSmvWX`) and `ab-I4mdBg` (base
  `pg-regexp-UcTwSo`, `pg-regexp-hkwI4K`; end `pg-regexp-AdmAEL`,
  `pg-regexp-HqsKRj`);
- group 4: `ab-KUAn8E` (base `pg-regexp-49K25k`, `pg-regexp-vBN3bD`;
  end `pg-regexp-a9aFL3`, `pg-regexp-pGO2io`) and `ab-44Rqw5` (base
  `pg-regexp-liOEnc`, `pg-regexp-NeT7sD`; end `pg-regexp-XPdUzu`,
  `pg-regexp-aWDDfG`);
- group 5: `ab-2qZ3F7` (base `pg-regexp-9vsttz`, `pg-regexp-qPSYZZ`;
  end `pg-regexp-QsiXCu`, `pg-regexp-vrhgfm`) and `ab-JsnyRJ` (base
  `pg-regexp-f6xW4m`, `pg-regexp-qRYYO8`; end `pg-regexp-f6PqXr`,
  `pg-regexp-tdGwZK`);
- group 6: `ab-zLiDaa` (base `pg-regexp-buk2xq`, `pg-regexp-ku65Gt`;
  end `pg-regexp-NWYrJb`, `pg-regexp-oIiWTs`) and `ab-mqlReJ` (base
  `pg-regexp-yx7qSy`, `pg-regexp-qo498n`; end `pg-regexp-DkqOpB`,
  `pg-regexp-eWKs1k`).

`guard_ci_flags` came to 0.998 of the base's cycles and 1.000 of its
instructions. `guard_filter_refused`, whose rows the core computed
through the step's frame at both sides, took some 51 instructions a row
fewer than at the base, the resets it no longer makes.

The report flagged `regexp_like_q29` "slower": 1.036 of the base's
cycles by its median and 1.037 by its minimum, with its control at
1.021 and 1.001 of its instructions. It is the machine's spread, not
the change's. At `de9474e4`, whose code differs from `bf32f892` only
in the rows of the core, which this case never reaches, it read 0.984
with a control of 1.000. Its counts in million cycles over the two
counts: the base 33.04 and 32.10, the end 32.51 and 33.26, the four
within 3.6 per cent; and the controls of the same run moved 1.004 to
1.023. Not run again.

## The timed run

After the counts, one timed run of the cases whose search or checks of
literals change and of their twins: `cargo ab measure --base cc9e1c49
--family regexp --cases
'^regexp_(ci_(filter_path|like_q29|word|c_utf8|beyond_ascii|cases_ascii|match_piece)|filter_path|like_q29|word|match_piece)$'
--repetitions 11 --deadline 300`, at `de9474e4`, `ab-qxLGmk` (base
`pg-regexp-FtcJub`, `pg-regexp-VLBchN`; end `pg-regexp-0NhjC1`,
`pg-regexp-zA3ve5`), milliseconds by the median:

| case | base | end | end / base | control |
|---|--:|--:|--:|--:|
| `regexp_ci_filter_path` | 70.410 | 7.393 | 0.105 | 1.008 |
| `regexp_ci_like_q29` | 125.941 | 7.359 | 0.058 | 1.012 |
| `regexp_ci_word` | 48.418 | 5.716 | 0.118 | 1.008 |
| `regexp_ci_c_utf8` | 70.501 | 7.421 | 0.105 | 1.015 |
| `regexp_ci_beyond_ascii` | 48.929 | 7.514 | 0.154 | 1.011 |
| `regexp_ci_cases_ascii` | 57.179 | 7.340 | 0.128 | 1.010 |
| `regexp_ci_match_piece` | 612.030 | 27.399 | 0.045 | 1.014 |
| `regexp_filter_path` | 5.498 | 5.548 | 1.009 | 1.009 |
| `regexp_like_q29` | 7.214 | 7.308 | 1.013 | 1.007 |
| `regexp_word` | 4.770 | 4.834 | 1.013 | 1.015 |
| `regexp_match_piece` | 27.090 | 27.444 | 1.013 | 1.018 |

Each case against its twin at the end: `regexp_ci_filter_path` 1.33,
`regexp_ci_word` 1.18, `regexp_ci_like_q29` 1.01,
`regexp_ci_match_piece` 1.00, `regexp_ci_c_utf8` 1.00 of
`regexp_ci_filter_path`, `regexp_ci_beyond_ascii` 1.02 of
`regexp_ci_cases_ascii`: as the cycles, so the times do not contradict
them.

## Result

The recount at `bf32f892`; cycles by the median; the last column is a
case's cycles a row at the end over its twin's, from the same recount:

| case | cycles | instructions | control | over its twin |
|---|--:|--:|--:|--:|
| `regexp_ci_filter_path` | 0.104 | 0.107 | 0.997 | 1.32 |
| `regexp_ci_like_q29` | 0.057 | 0.051 | 1.006 | 0.98 |
| `regexp_ci_word` | 0.117 | 0.136 | 1.002 | 1.17 |
| `regexp_ci_c_utf8` | 0.105 | 0.107 | 1.004 | 1.01 |
| `regexp_ci_g_path` | 0.475 | 0.384 | 0.998 | 1.01 |
| `regexp_ci_match_piece` | 0.045 | 0.034 | 0.998 | 0.99 |
| `regexp_ci_beyond_ascii` | 0.151 | 0.141 | 0.967 | 1.04 |
| `regexp_ci_cases_ascii` | 0.126 | 0.130 | 0.986 | |
| `guard_ci_flags` | 0.998 | 1.000 | 1.002 | |
| `guard_filter_refused` | 0.980 | 0.988 | 1.010 | |
| `guard_flags_refused` | 0.988 | 1.000 | 1.018 | |
| `regexp_q29` | 1.010 | 1.000 | 1.023 | |
| `regexp_filter_path` | 1.004 | 1.002 | 1.014 | |
| `regexp_like_q29` | 1.036 | 1.001 | 1.021 | |
| `regexp_word` | 1.022 | 1.002 | 1.004 | |
| `regexp_g_path` | 0.964 | 1.000 | 0.968 | |
| `regexp_match_piece` | 1.000 | 1.000 | 0.993 | |

The twins: `regexp_ci_c_utf8` against `regexp_ci_filter_path`,
`regexp_ci_beyond_ascii` against `regexp_ci_cases_ascii`, and each other
case against the same call with regard to case. The first count gave
the same ratios to the twins within 0.04: 1.33, 0.99, 1.20, 1.00, 1.00,
0.99 and 1.04.

## Result: the crate alone

`pg-regex-check count` over batches of 64 strings of the family's
columns, the patterns of the new cases and of their twins, each with
regard to case and without it by the tables of
[crate/c.txt](crate/c.txt) and [crate/cutf8.txt](crate/cutf8.txt).

In steps, at the default budget, `--budget 125506000`
([crate/steps.txt](crate/steps.txt)): every pattern gave up no string
and took 3 125 calls over 3 125 batches, one a batch. The steps a byte
were the same with and without regard to case for the filters of
`/(?:PHOTO|VIDEO)/`, 0.942, and `PHOTO`, 0.925, for `ſite1` and
`Site1`, 1.220, and for every run of what is not a letter, 5.962; and
fewer without it for query 29's pattern, 0.339 against 0.356, and the
match of the piece, 2.493 against 2.510.

In cycles, the medians of five readings after one, run by the
maintainer under `sudo`, every count ending with 0, the readings within
4 per cent, on the cores 12 to 17
([crate/cycles.txt](crate/cycles.txt)), cycles a byte of the call,
without regard to case and with it:

| pattern | over | without / with | ratio |
|---|---|--:|--:|
| `/(?:PHOTO\|VIDEO)/`, a filter | `u` | 1.57 / 1.02 | 1.54 |
| the same, strings that match | `u` | 3.44 / 1.63 | 2.11 |
| the same, strings that do not | `u` | 1.28 / 0.91 | 1.41 |
| `PHOTO`, a filter | `u` | 1.07 / 0.79 | 1.35 |
| query 29's pattern, a filter | `u` | 1.40 / 1.44 | 0.97 |
| `[^A-Z]+` by `gi`, every match | `u` | 81.58 / 81.27 | 1.004 |
| the piece's pattern, the match | `u` | 6.43 / 6.37 | 1.009 |
| `ſite1` against `Site1`, both without | `v` | 1.57 / 1.51 | 1.04 |

The filter of `/(?:PHOTO|VIDEO)/` under `pg_c_utf8` took 1.56, as
under `C`. Over the 19 873 strings of 200 000 that match it, its search
costs twice its twin's; over the others, 1.4 times: folded, a match of
each word begins with one of the literals of every case of the word,
which `Teddy` searches as many literals in place of the twin's two.
The steps are the same, so the walks do the same work. The crate's
difference a string, some 41 cycles, 115.5 against 74.6, is what the
SQL case takes a row more than its twin, some 39 cycles, 163.1 against
123.9; `PHOTO`'s, some 20 cycles a string, 78.2 against 57.8, against
some 18 a row in SQL.

Compiling, the median of 21 readings after one, cycles without regard
to case and with it: `/(?:PHOTO|VIDEO)/` without its groups 428 331
and 178 950, 2.39 times; `PHOTO` 197 610 and 62 118, 3.18; query 29's
pattern 257 542 and 241 830, 1.06; the piece's pattern with its groups
and a replacement 672 183 and 571 922, 1.18; `ſite1` 237 596 and
`Site1` 171 405, both without regard to case. That is once a pattern
in a backend each time it enters the cache, at most some 0.16 ms at
4.3 GHz, after 1 024 rows of the core's function by default.

## Runs that counted nothing

Before the first count, `cargo ab measure --base cc9e1c49 --family
regexp --cases '^nothing$' --deadline 300` built the release libraries
of both sides and made the family's tables, so that no build fell
within the deadline of a count; its cases matched none of the family's,
by intent, and it ended with its expected error "timings.csv has no
timings": `ab-4U6Sji` at `de9474e4` (base `pg-regexp-9L6Tm0`,
`pg-regexp-s7hNo7`; end `pg-regexp-g4s1rO`, `pg-regexp-lXacyv`). It is
kept under [family/](family): the `ab-` folder with the logs of the two
installs, its four summaries of no row and the tool's own output to the
terminal, `terminal.txt`, which ends with the error; and each run with
its `run.log`, which shows the family's tables made, its `summary.txt`,
and its `timings.csv` of a header alone. No count was run again.

## Verdict

1. Holds: every new case without regard to case but the guard in far
   fewer cycles than at the base, beyond the control's move: 0.045 to
   0.151, `regexp_ci_g_path` 0.475. About a tenth or less for the
   filters of the path, `regexp_like` and the piece; 0.117 to 0.151 for
   `PHOTO` and the two cases of `bench_regexp_cases`, whose base was
   cheaper a row; and 0.475 for every match, whose search costs some 81
   cycles a byte a call either way, as with regard to case.
2. Holds for `regexp_ci_like_q29` 0.98 of its twin, `regexp_ci_g_path`
   1.01 and `regexp_ci_match_piece` 0.99. Fails, within the threshold
   of one and a half, for `regexp_ci_filter_path` 1.32 and
   `regexp_ci_word` 1.17: the search of many literals costs more than
   the hypothesis said, as the crate's count shows, 1.54 and 1.35 of the
   twins' cycles a byte, and its difference a string is the SQL case's
   difference a row.
3. Holds: `regexp_ci_word` 1.17 of `regexp_word`, 1.20 in the first
   count, within a half; the crate alone 1.35.
4. Holds: `regexp_ci_c_utf8` 1.01 of `regexp_ci_filter_path`, 1.00 in
   the first count; `regexp_ci_beyond_ascii` 1.04 of
   `regexp_ci_cases_ascii`, the crate alone 1.04.
5. Failed for `guard_ci_flags` at first, 1.071 of the base's cycles and
   1.087 of its instructions, past 5 per cent: the reset of the scratch
   context after each row, some 825 instructions a row where the
   hypothesis said 67. Holds after task 2.9, the maintainer's decision
   of 2026-12-06: 0.998 and 1.000. `guard_flags_refused` held, 0.974
   and then 0.988, and `guard_filter_refused` 1.002 and then 0.980, 51
   instructions a row fewer after task 2.9.
6. Holds: the controls within their spread, `regexp_like_q29`'s flag in
   the recount the machine's, as above.
7. Holds: the walks and the search of literals the base's instruction
   for instruction, moved; what changed runs once a call or a compiling.
8. Holds: no string given up, one call a batch of 64, at the default.

The timed run does not contradict the cycles. Every threshold is met
after task 2.9; the most a case without regard to case takes over its
twin is 1.32, against one and a half. The cost of the search of many
literals, and of compiling a pattern without regard to case, 1.1 to 3.2
times its twin's cycles, go to the maintainer as findings.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
