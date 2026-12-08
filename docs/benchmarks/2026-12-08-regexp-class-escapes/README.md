# Classes of characters in batches, `regexp-class-escapes`, 2026-12-08

The count of the OpenSpec change `regexp-class-escapes`. Before it, a
pattern with a class of characters went to the core's function a row
at a time, even inside Tessera's batch nodes: the crate `pg-regex`
refused every class escape, `\d`, `\s`, `\w` and their complements, and
every named class of a bracket expression, as `[[:alpha:]]`, so the
step of `kernels/regexp.c` left their rows to the core. Now the crate
takes them under every deterministic collation: the step builds the
characters of each class a pattern names by the core's own test of one
character under the entry's collation, `pg_iswalnum` and its siblings
on PostgreSQL 19, and gives them to the crate with the pattern, while
the entry compiles. Cycles decide, by the maintainer's rule;
instructions stand beside them.

- **Tessera**, release builds. The base is `84b18736`,
  "regexp-class-escapes 2.2: the cases of classes in the family
  regexp", which adds the family's twelve new cases and its two tables
  and changes no code. The candidate is the branch's tree at
  `96d2c5a9`, "regexp-class-escapes 2.9: the crosscheck draws the
  classes", which a merge by rebase gives another id. `cargo ab` builds
  both sides in its own directories and takes the family from the
  branch for both.
- **PostgreSQL** 19rc2, release, without LLVM, with ICU, with pg_pmu
  (`~/git/tessera-duckdb/target/pg19`).
- **The stand's locale**, the family's database, read by `SELECT
  datlocprovider, datcollate, datctype FROM pg_database WHERE datname =
  current_database()` before the runs: provider `c`, libc;
  `datcollate` `C.UTF-8`; `datctype` `en_US.UTF-8`. No case depends on
  it: every case names its collation. The default collation of the
  probe below is this one, libc's with the character type of
  `en_US.UTF-8`.
- **The sources and the protocol.** Each run's `source.txt` holds the
  commit the family was taken from and the SHA-256 of the libraries
  installed and of `postgres`. The family's SQL, `setup.sql`,
  `reading.sql` and `regexp.sql` of `bench/pg`, was the same in all 44
  runs, as at the base and on the branch after it. The protocol fixed
  before the runs, the `README.md` of `bench/pg` that `cargo ab` copies
  into each run as `protocol.md`, was the same in every run too, so it
  is kept once, [protocol.md](protocol.md).
- **`regexp`**: the family's table `bench_regexp` of 200 000 rows, a URL
  `u` of 60 to 100 bytes, 73.4 on average, and a string `x` of 8 to 16;
  `bench_regexp_spaces`, `u` with each `/` written as two spaces and
  each `-` as three, so that runs of white space occur, some five a
  string; and `bench_regexp_scripts`, 200 000 strings of five to eight
  words of Latin with accents, Greek, Cyrillic, Arabic, Devanagari and
  Han, and numbers in the digits of five scripts, between spaces and
  signs, so that a walk under a collation of Unicode visits the states
  of its classes. Its twelve new cases, each naming its collation:
  - `regexp_class_digits`: `max(regexp_replace(x COLLATE "C", '\d+',
    '#'))`, its twin `regexp_digits`, `[0-9]+`;
  - `regexp_class_not_digits`: `count(*) WHERE x COLLATE "C" !~
    '[[:digit:]]{3}'`, its twin `regexp_filter_not_digits`,
    `[0-9]{3}`;
  - `regexp_class_space_g`: `max(regexp_replace(w COLLATE "C", '\s+',
    ' ', 'g'))` over `bench_regexp_spaces`, its twin `regexp_space_g`;
  - `regexp_space_g`: the same with `E'[ \t\n\x0B\f\r]+'`, the six
    characters of `\s` under `C` written out, a bracket expression the
    crate takes at the base;
  - `regexp_class_space_utf8_g`: `regexp_class_space_g` under
    `pg_c_utf8`, whose `\s` holds Unicode's white space, its twin
    `regexp_class_space_g`;
  - `regexp_class_word_piece`: the group 2 of `regexp_match(u COLLATE
    "C", '^(\w+)://(?:www\.)?[^/]+/(\w+)')` as a grouping's key, its
    twin `regexp_match_piece`, `^(https?)://(?:www\.)?[^/]+/([a-z]+)`,
    which gives the same pieces over the family's URLs;
  - `regexp_class_word_utf8` and `regexp_class_word_icu`:
    `regexp_class_word_piece` under `pg_c_utf8` and under
    `"und-x-icu"`, a `\w` of Unicode's letters, their twin
    `regexp_class_word_piece`;
  - `regexp_class_alpha_g`: `max(regexp_replace(u COLLATE "C",
    '[^[:alpha:]]+', ' ', 'g'))`, its twin `regexp_g_path`, `[^a-z]+`,
    the same over URLs without capitals;
  - `regexp_class_alpha_utf8_g`: `regexp_class_alpha_g` under
    `pg_c_utf8`, a class of letters of Unicode with no anchor, its twin
    `regexp_class_alpha_g`;
  - `regexp_class_word_scripts`: the groups by `substring(s COLLATE
    "pg_c_utf8" FROM '^\W*(\w+)')` over `bench_regexp_scripts`, whose
    walks cross Unicode's letters, its twin
    `regexp_class_word_scripts_c`, the same under `"C"`, whose `\w` of
    ASCII walks the same strings by small tables.

  The same commit changed the SQL of four cases: the twins
  `regexp_digits` and `regexp_filter_not_digits` read their column
  under `COLLATE "C"`, as their new cases do; and the guards
  `guard_refused` and `guard_filter_refused`, whose patterns were `\d+`
  and `\d{3}` because the crate refused them, became `***:[0-9]+` and
  `***:[0-9]{3}`: the director `***:` says the rest is an advanced
  expression, as it is by default, so the core reads the same `[0-9]+`
  and does the same work, and the crate refuses a director. The
  controls, computed in batches at the base already by the same path at
  the end but for the flags and the description read: `regexp_digits`,
  `regexp_filter_not_digits`, `regexp_space_g`, `regexp_match_piece`
  and `regexp_g_path`; the guards, the core's at both sides.
- **The plans.** Every case ran a batch projection or a batch filter at
  both sides, one plan shape in every run, as each report says by
  flagging none. The new cases' calls were the step's rows of the core
  at the base and the crate's at the end; EXPLAIN prints no count of
  the step's rows of the core, so the path shows in the ratios and in
  the crate's rows the check below reads.
- **The counts**: six groups of two to four cases, so that each fits
  its deadline and each case runs beside its twin, by `--cases`
  `'^regexp_(class_digits|digits|class_not_digits|filter_not_digits)$'`,
  `'^regexp_(class_space_g|space_g|class_space_utf8_g)$'`,
  `'^regexp_(class_word_(piece|utf8|icu)|match_piece)$'`,
  `'^regexp_(class_alpha_g|g_path|class_alpha_utf8_g)$'`,
  `'^regexp_class_word_scripts(_c)?$'` and
  `'^guard_(filter_)?refused$'`. Each is `cargo ab measure --base
  84b18736 --family regexp --counters --cycles --rounds 2 --deadline
  300`, then `cargo ab measure --base 84b18736 --family regexp
  --counters --deadline 300` for the instructions, one round a side,
  the tool's default ([family/](family)), at the default of
  `tessera.regexp_call_budget`. None was run again.
- **The probe of the classes**, the builder alone: the kernels' test
  module's function that builds a class's characters, under pg_pmu's
  `EXPLAIN (ANALYZE, PMU)` ([probe/](probe)); and the first and the
  second execution of a query in a new session.
- **The crate alone**: `pg-regex-check classes` wrote the classes of
  `C`, `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu` from a server of
  the same build; the family's columns `u`, `x`, `w` and `s` were
  written to files by `\copy`, which are not kept; and
  [crate/crate.sh](crate/crate.sh) ran `pg-regex-check count --classes`
  over them, in steps at the default budget by the build with the
  feature `steps` ([crate/steps.txt](crate/steps.txt)), and in cycles by
  the processor's counters, run by the maintainer under `sudo`, as the
  counters need root on macOS ([crate/cycles.txt](crate/cycles.txt)).
- **Machine**: Apple M5 Pro, 18 cores. The other sessions on the
  machine held their work by agreement; another session's process ran
  at 99 per cent for some 20 s before any run and was gone before the
  first. The build run and counts 1 to 3 ran on battery, the rest on
  mains, as each run's `power.txt` and each report say; the load was 4
  to 9 during the first three counts, much of it the runs' own builds
  and installs, and 1.5 to 2 during counts 4 to 6.

## Hypotheses

Written in the design before the runs:

1. Each new case the crate computes in at most half of the base's
   cycles: its twins took 0.26 to 0.45 of the core's over the short
   strings and some 0.05 over the URLs.
2. Each case under `C` within a twentieth of its twin's cycles a row:
   `\d` is `[0-9]` there, `\s` its six characters; `\w` holds 63
   characters where `[a-z]` holds 26, and `[^[:alpha:]]` 52 where
   `[^a-z]` 26, other classes of bytes but the same walk, a byte a
   step.
3. Each case under `pg_c_utf8` or `"und-x-icu"` within a quarter of
   the same case under `C` over ASCII, and `regexp_class_word_scripts`
   within a half of its twin under `C`: larger tables, the same steps.
4. The guards as at the base, the core's at both.
5. The controls within their spread; the disassembly's walks as at the
   base.
6. No string of the family given up, nor a batch in a second call.
7. Under 17 cycles a step for the patterns the crate takes under
   Unicode's classes, over the strings of many scripts too.
8. The probe of `alnum` under `pg_c_utf8` under 50 ms and under ICU and
   libc under 20 ms, of the nine together under ten times that; the
   compilings and refusals of the measured patterns within 90 ms, as
   the gate calibrated them; the first execution of a pattern with
   `[:alpha:]` outside a bracket expression under `pg_c_utf8`, which
   names no class and is taken at the first try, as its twin with
   `[:alph]`.

The thresholds: each new case in fewer cycles than at the base, beyond
the control's move; each case under `C` at most 1.1 times its twin's
cycles a row, under `pg_c_utf8` or `"und-x-icu"` at most 1.5 times the
case under `C`, and `regexp_class_word_scripts` at most twice its twin;
the guards within 5 per cent of the base's cycles; the controls within
their readings' spread and the control's move; no loop of the
disassembly longer without a reason; no string given up and no second
call at the default; at most 17 cycles a step under Unicode's classes;
each compiling, taken or refused, with the step's first try before it,
within a tenth of a second; the first execution of the pattern with
`[:alpha:]` within 5 per cent of its twin's; the timed run not against
the cycles. Past any of these, a stop for the maintainer's decision.
And the second stage of the sets of classes, the classes kept for the
collation in the cache, put to the maintainer where the probe of one
class passes 20 ms, or a pattern's probe a tenth of its compiling and
the core's first rows, under a provider of the stand.

## The machine code

`tessera-bench --base 84b18736 --disasm --module kernels`, at
`96d2c5a9`, before any run with counters, `disasm-LQnysx`
([disasm/report.txt](disasm/report.txt)): 4 466 functions the same, 47
changed, 6 only before and 20 only after, so it ends "different", as
the change adds code.

- The step's C loops, `_step_rows`, `_crate_word`, `_check_word`,
  `_core_word`, `_unpacked_rows`, `_filter_call`, `_match_call` and
  `_replace_call`, and `Regex::find_batch` and `find_batch_from`: the
  base's instruction for instruction, moved (`find_batch`'s entry from
  36 to 20).
- `divide::<u64>`: its per-byte loops of 27 and 31 instructions grew
  by one, `ldr x0, [sp, #0x78]`, the bound of the bitset's words
  reloaded from the stack before a comparison, where the base held it in
  a register: the boxing of the walkers of the engine's tree, known
  before. The reload sits on the path that tests the bitset after a
  state, not on every byte, as the twins' instructions below show. Its
  larger loops shrank, as the tree's node and the building of the
  walkers are out of line now. `divide::<Covered>`'s small loops are
  the base's.
- `find_apart::<u64, Character>`: one span of 29 instructions grew by
  one, a back edge over the function's epilogue, once a search, not a
  byte. The other `find_apart`, `answer_covered` and `next_match`
  loops equal or shorter.
- `tessera-capi`: `first_from`'s per-row loop 52 to 53, the answers of
  a compiled value behind a pointer and a bound checked, a row's cost;
  the entry points' per-row loops of `_tess_text_regexp_find`,
  `_tess_text_regexp_write` and `_write_from` 3 to 7 instructions
  longer, a branch and the block of a `slice_index_fail` call laid out
  inside their spans, a row's cost at most; `_tess_text_regexp_match`
  one shorter.
- Grown once a compiling only: `_regex_compile`, which makes the two
  tries, `_tess_regex_compile` and its sibling, `parse_with` and
  `add_forwards`; new, `_regex_classes`.

No per-byte loop grew but `divide::<u64>`'s, by the known reload.

## The counts

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better. The instructions are by
the median of one round a side. Cycles a row are of the whole case, the
query over its 200 000 rows, the mean of the rounds' medians as the
report gives it.

| case | cycles, min/median | control | instructions | base a row | end a row |
|---|--:|--:|--:|--:|--:|
| `regexp_class_digits` | 0.411/0.411 | 1.006 | 0.247 | 1 120 | 459.9 |
| `regexp_class_not_digits` | 0.269/0.272 | 0.990 | 0.201 | 779.7 | 212.0 |
| `regexp_digits` | 1.000/1.007 | 0.995 | 0.993 | 459.3 | 462.4 |
| `regexp_filter_not_digits` | 1.004/1.001 | 0.989 | 0.990 | 209.7 | 209.9 |
| `regexp_class_space_g` | 0.473/0.469 | 0.986 | 0.401 | 5 496 | 2 580 |
| `regexp_class_space_utf8_g` | 0.470/0.473 | 0.971 | 0.401 | 5 501 | 2 603 |
| `regexp_space_g` | 0.991/0.996 | 0.989 | 0.988 | 2 598 | 2 588 |
| `regexp_class_word_piece` | 0.065/0.065 | 0.997 | 0.049 | 9 411 | 616.3 |
| `regexp_class_word_utf8` | 0.065/0.065 | 0.995 | 0.049 | 9 394 | 610.1 |
| `regexp_class_word_icu` | 0.065/0.065 | 0.999 | 0.049 | 9 435 | 616.5 |
| `regexp_match_piece` | 0.995/1.044 | 0.990 | 0.991 | 612.4 | 639.3 |
| `regexp_class_alpha_g` | 0.470/0.503 | 1.004 | 0.378 | 13 027 | 6 551 |
| `regexp_class_alpha_utf8_g` | 0.470/0.488 | 1.021 | 0.378 | 13 088 | 6 390 |
| `regexp_g_path` | 1.003/1.049 | 1.017 | 0.986 | 6 166 | 6 470 |
| `regexp_class_word_scripts` | 0.162/0.163 | 1.014 | 0.140 | 2 790 | 454.7 |
| `regexp_class_word_scripts_c` | 0.251/0.250 | 0.998 | 0.194 | 2 885 | 721.3 |
| `guard_filter_refused` | 1.003/1.002 | 1.009 | 1.000 | 771.5 | 773.1 |
| `guard_refused` | 1.015/1.001 | 1.017 | 1.000 | 1 157 | 1 159 |

Runs, cycles then instructions, each with its base's and its
candidate's runs under [family/](family):

- digits: `ab-f5G36A` (base `pg-regexp-SYF7FI`, `pg-regexp-tEqK16`;
  end `pg-regexp-CdDKs7`, `pg-regexp-nBSEIk`) and `ab-m9Z0s0` (base
  `pg-regexp-6JyYhA`; end `pg-regexp-S5dJiX`);
- spaces: `ab-Xgupdx` (base `pg-regexp-9xEk4X`, `pg-regexp-6tYUI5`;
  end `pg-regexp-G3YVOQ`, `pg-regexp-a2M27E`) and `ab-TtBxWa` (base
  `pg-regexp-84Jra0`; end `pg-regexp-Z0fg0P`);
- words: `ab-9tATMS` (base `pg-regexp-EaD2Kn`, `pg-regexp-RvyfRN`;
  end `pg-regexp-K7BydC`, `pg-regexp-uTkExA`) and `ab-SFOM6b` (base
  `pg-regexp-U0UZtW`; end `pg-regexp-mcRb7R`);
- letters: `ab-ZmPiDU` (base `pg-regexp-f62jrZ`, `pg-regexp-rmIMd1`;
  end `pg-regexp-CfQl4X`, `pg-regexp-vo9YGv`) and `ab-PrRcBo` (base
  `pg-regexp-g80lgU`; end `pg-regexp-f9ejOZ`);
- scripts: `ab-tb6Qfe` (base `pg-regexp-I7yvC2`, `pg-regexp-KFK9S8`;
  end `pg-regexp-MFGQxx`, `pg-regexp-3J0I3B`) and `ab-LkkcTg` (base
  `pg-regexp-6KB8z5`; end `pg-regexp-NQMjor`);
- guards: `ab-Ryr3fL` (base `pg-regexp-Nm2SbM`, `pg-regexp-0HNA8u`;
  end `pg-regexp-RVpGQ5`, `pg-regexp-h5zVGt`) and `ab-8v6MtZ` (base
  `pg-regexp-PQx5BA`; end `pg-regexp-rJBz3X`).

Every new case took 0.065 to 0.503 of the base's cycles by the median,
0.065 to 0.473 by the least counts. Two controls' medians passed their
spread, rounds of the machine, not the code:

- `regexp_match_piece`, `ab-9tATMS`: the base read 122.2 to 123.1 M
  cycles a run in both rounds; the candidate 133.2 to 133.8 in its
  round 1 and 121.5 to 123.9 in its round 2, and its
  `regexp_class_word_piece`, the same walk, 122.5 to 123.6 in both. A
  round of the machine; its least counts 0.995.
- `regexp_g_path`, `ab-ZmPiDU`: the candidate's round 2 moved every
  reading, Tessera off too, 2 678 to 2 729 M cycles off against 2 596
  to 2 611 in its round 1, where Tessera on read 1 228.9 to 1 232.2
  against the base's 1 225.4 to 1 241.9; its least counts 1.003.

The twins' instructions fell 0.7 to 1.4 per cent, some 25 to 30 a match
(`regexp_digits` 10 a row fewer, `regexp_match_piece` 27,
`regexp_space_g` 143 at some five matches, `regexp_g_path` 381 at a
dozen and more), their cycles within the controls: by the search, not
the byte, as the disassembly's shorter `find_apart` and `next_match`
loops and fewer reloads of the entry points show.

Each case over its twin at the end, M cycles a run by the median:

- `regexp_class_digits` over `regexp_digits`: 91.99 against 92.49,
  0.995;
- `regexp_class_not_digits` over `regexp_filter_not_digits`: 42.40
  against 41.98, 1.010;
- `regexp_class_space_g` over `regexp_space_g`: 515.92 against 517.67,
  0.997;
- `regexp_class_word_piece` over `regexp_match_piece`: 123.26 against
  127.86, 0.964;
- `regexp_class_alpha_g` over `regexp_g_path`: 1 310.16 against
  1 293.96, 1.013;
- `regexp_class_space_utf8_g` over `regexp_class_space_g`: 520.69
  against 515.92, 1.009;
- `regexp_class_word_utf8` over `regexp_class_word_piece`: 122.03
  against 123.26, 0.990;
- `regexp_class_word_icu` over `regexp_class_word_piece`: 123.29
  against 123.26, 1.000;
- `regexp_class_alpha_utf8_g` over `regexp_class_alpha_g`: 1 278.03
  against 1 310.16, 0.975;
- `regexp_class_word_scripts` over `regexp_class_word_scripts_c`:
  90.94 against 144.25, 0.630.

By the least counts, `regexp_class_word_piece` over its twin is 1.008,
122.5 against 121.5, and `regexp_class_alpha_g` 0.995, 1 223.0 against
1 228.9.

## The probe of the classes

The kernels' test module, built by `make -C test
tessera_kernels_module_test.dylib` against the same PostgreSQL, the
candidate's release build installed, its function
`tessera_test_kernels_module_regexp_class_ranges` defined in a schema
of its own for the count and dropped after
([probe/probe-classes.sql](probe/probe-classes.sql),
[probe/probe-explain.sql](probe/probe-explain.sql)). Under `EXPLAIN
(ANALYZE, PMU)`, a session a collation, three calls of `alnum`, the
largest class, then three of the nine
([probe/probe.txt](probe/probe.txt)); the first call of a session also
opens the collation's locale, 0.415 ms and 1.41 M cycles under `"C"`.
The ranges, then the calls' times and cycles:

- `"C"`: `alnum` 3 ranges, 0.003 to 0.004 ms, 7 to 11 thousand cycles
  after the first call; the nine 16, 0.006 to 0.009 ms.
- `pg_c_utf8`: `alnum` 762 ranges, 6.6 to 7.7 ms, 27.9 to 28.4 M
  cycles; the nine 4 707, 68.2 to 69.4 ms, 310.6 to 314.4 M.
- `pg_unicode_fast`: `alnum` 807, 12.6 to 13.3 ms, 57.7 to 60.5 M; the
  nine 4 664, 76.5 to 84.5 ms, 347.7 to 384.3 M.
- `"und-x-icu"`: `alnum` 736, 2.3 to 3.1 ms, 10.4 to 14.0 M; the nine
  4 503, 24.5 to 30.5 ms, 111.4 to 138.1 M.
- The default collation, libc's: `alnum` 705, 18.0 to 18.7 ms, 82.5 to
  84.6 M; the nine 4 353, 158.9 to 161.3 ms, 724.1 to 734.8 M.

The counts of ranges equal those `pg-regex-check classes` wrote from
the core under the four named collations, `alnum`'s and the sums of
the nine. Times are of the execution; at about 4.5 GHz, the clock the
long probes' cycles over their times give.

## The first and the second execution

Each pattern in a new session, Tessera on, `EXPLAIN (ANALYZE, PMU,
VERBOSE)` ([probe/first-second.txt](probe/first-second.txt)), the
execution:

- `regexp_class_word_utf8`'s query: first 277.29 M cycles, 1 396.85 M
  instructions, 62.37 ms; second 124.55 M, 592.17 M, 27.23 ms.
- `^(https?)://(?:www\.)?[^/]+/([:alpha:]+)` under `pg_c_utf8`, the
  piece 2 of `regexp_match` in the same query, a pattern whose
  `[:alpha:]` stands outside a bracket expression and names no class:
  first 81.65 M, 312.27 M, 17.84 ms; second 62.04 M, 271.81 M, 13.64
  ms.
- The same with `[:alph]`: first 75.28 M, 311.65 M, 16.55 ms; second
  60.07 M, 271.64 M, 13.25 ms.

The first execution of `regexp_class_word_utf8` took 152.7 M cycles,
some 35 ms, more than its second: the probe of `alnum`, 28.2 M, some
7 ms, and the rest, 124.5 M, the compiling, the core's first rows and
the warming of the executor, some 15 M of which the pair above shows.
The probe is 0.23 of that rest. The crate's compiling of the pattern
under `pg_c_utf8` is some 100.1 M of it (below).

`[:alpha:]` over `[:alph]` read 1.085 by cycles in the first execution,
1.002 by instructions and 1.078 by time, and 1.033 and 1.001 in the
second: one reading each, past the threshold of 5 per cent.

## The maintainer's decisions at the count

The count stopped twice for the maintainer:

1. **The pair `[:alpha:]` and `[:alph]`, past its threshold.** The
   crate's count of the case: 2.395 steps a byte as its twin, no string
   given up, one call a batch, 1.03 cycles a step as its twin, taken at
   the first try with no class in 0.63 to 0.65 M cycles. He had the
   pair repeated five times in turn, each pattern in a new session, the
   threshold kept at 5 per cent of the twin's first execution. The
   repeat meets it (below).
2. **The probe past a tenth.** No probe of one class passed 20 ms, the
   most `alnum` under libc, 18.7 ms; but the probe of `alnum` in
   `regexp_class_word_utf8`'s first execution, 28.2 M cycles, is 0.23
   of its compiling and the core's first rows, 124.5 M, under the
   builtin provider, past the tenth that asks the second stage. He
   kept the first stage, the classes built for an entry while it
   compiles, in the call's memory, and freed after; the second stage,
   the classes kept for the collation in the cache, goes to the roadmap
   with these numbers.

### The repeat of the pair

On the cluster as it ran, its postmaster preloading the candidate's
libraries. A check first ([probe/check.txt](probe/check.txt)): the
second execution of `regexp_class_word_utf8`'s query took 592.18 M
instructions and 126.76 M cycles, the candidate's 592.17 M of the
first count, where the base's core takes some 12 100 M: the crate
answers. Then five pairs in turn, `[:alpha:]` first, each pattern in a
new session, the first and the second execution as before
([probe/repeat.txt](probe/repeat.txt)). The first execution, M cycles:

- `[:alpha:]`: 72.86, 75.90, 74.16, 73.00, 73.57; median 73.57.
- `[:alph]`: 73.29, 74.22, 74.00, 74.97, 73.72; median 74.00.
- The pairs: 0.994, 1.023, 1.002, 0.974, 0.998; median 0.998, from
  0.974 to 1.023; the medians' ratio 0.994. Instructions 311.64 to
  311.81 M each, the medians' ratio 0.9999.

The second execution: `[:alpha:]` 59.16 to 63.25 M, `[:alph]` 59.24 to
61.61; the pairs 0.987 to 1.068, median 0.999; instructions 1.0000.
The reading of the count, 81.65 M, lies past every reading of the
repeat, 72.86 to 75.90, with the same instructions: one reading of the
machine's state, not the pattern's work.

## The timed run

After the counts, one timed run of the cases whose automata grow:
`cargo ab measure --base 84b18736 --family regexp --cases
'^regexp_class_(word_(piece|utf8|icu|scripts|scripts_c)|alpha_g|space_g|space_utf8_g)$'
--repetitions 5 --deadline 300`, its repetitions lowered to fit the
deadline, `ab-eYgg0D` (base `pg-regexp-ftRrxC`, `pg-regexp-N9Q26i`;
end `pg-regexp-rX3usE`, `pg-regexp-yGss8z`), 3 min 17 s, milliseconds
by the median ([family/times-ab-eYgg0D.md](family/times-ab-eYgg0D.md)):

| case | base | end | end / base | control |
|---|--:|--:|--:|--:|
| `regexp_class_alpha_g` | 584.926 | 278.226 | 0.476 | 1.045 |
| `regexp_class_space_g` | 244.200 | 116.997 | 0.479 | 1.059 |
| `regexp_class_space_utf8_g` | 246.502 | 120.240 | 0.488 | 1.041 |
| `regexp_class_word_icu` | 430.116 | 27.645 | 0.064 | 1.011 |
| `regexp_class_word_piece` | 424.037 | 27.503 | 0.065 | 1.011 |
| `regexp_class_word_scripts` | 125.382 | 20.206 | 0.161 | 1.031 |
| `regexp_class_word_scripts_c` | 128.742 | 32.092 | 0.249 | 1.008 |
| `regexp_class_word_utf8` | 427.714 | 28.070 | 0.066 | 1.006 |

The controls, 1.006 to 1.059, say the core ran slower in the
candidate's rounds. The ratios are those of the cycles: `alpha_g`
0.476 against 0.503 by the median of the cycles and 0.470 by their
least, the spaces 0.479 and 0.488 against 0.469 and 0.473, the words
0.064 to 0.066 against 0.065, the scripts 0.161 and 0.249 against
0.163 and 0.250. At the end `regexp_class_word_utf8` took 1.021 of
`regexp_class_word_piece`'s time and `regexp_class_word_icu` 1.005,
`regexp_class_space_utf8_g` 1.028 of `regexp_class_space_g`'s, and
`regexp_class_word_scripts` 0.630 of its twin's: no contradiction.

## Result: the crate alone

`pg-regex-check classes` ([crate/classes.txt](crate/classes.txt)),
from its own server of the same `PG_CONFIG`, PostgreSQL 19rc2 of
Unicode 17.0 and ICU of Unicode 17.0: `C` `alnum` 3 ranges and the nine
16, [crate/classes-C.txt](crate/classes-C.txt); `pg_c_utf8` 762 and
4 707; `pg_unicode_fast` 807 and 4 664; `und-x-icu` 736 and 4 503. The
files of the three last hold the ranges of the files of the gate,
`crates/pg-regex/tests/data/`, written from PostgreSQL master, and
differ from them in the line of the server's version alone, so they are
not kept again. `\copy` wrote the columns `u` and `x` of
`bench_regexp`, `w` of `bench_regexp_spaces` and `s` of
`bench_regexp_scripts`, 200 000 lines each, no backslash among them.

In steps, at the default budget, `--budget 125506000`
([crate/steps.txt](crate/steps.txt)): every pattern gave up no string
and took 3 125 calls over 3 125 batches of 64, one a batch. Each class
pattern took as many steps a byte as its twin, or fewer:

- `\d+` under `C`, the first match over `x`: 3.529, as `[0-9]+`;
- `[[:digit:]]{3}` under `C`, a filter over `x`: 1.413, as `[0-9]{3}`;
- `\s+` under `C` and under `pg_c_utf8`, every match over `w`: 4.722,
  as the six characters written out;
- the piece of `\w` under `C`, `pg_c_utf8` and `und-x-icu`, the match
  over `u`: 2.493, its twin 2.510;
- `[^[:alpha:]]+` under `C` and under `pg_c_utf8`, every match over
  `u`: 5.962, as `[^a-z]+`;
- `^\W*(\w+)` over `s`: 2.102 under `pg_c_utf8`, its twin under `C`
  2.335;
- `[:alpha:]` and `[:alph]` under `pg_c_utf8`, over `u`: 2.395 each.

The steps a byte are those of all a pattern's passes, as the tool sums
them: the match and the replacement, or every match's sizing and its
write.

In cycles, the medians of five readings after one, run by the
maintainer under `sudo` on the cores 12 to 17, all 50 counts ending
with 0 ([crate/cycles.txt](crate/cycles.txt)). Another session's
ClickBench count ran at the time too, one of its runs overlapping, so
the machine was not quiet, and such noise can only raise a reading; a
call's five readings agree within some 3 per cent. Cycles a step, the
call's cycles a byte, the filter's match alone, over its steps a byte
above, counted with no budget, as the count of steps gave nothing up:

- `\d+` under `C` 7.75, `[0-9]+` 7.71, over `x`;
- `[[:digit:]]{3}` under `C`, a filter, 9.34, `[0-9]{3}` 9.44;
- `\s+` under `C` 6.23 and under `pg_c_utf8` 6.35, the six written out
  6.49, over `w`;
- the piece of `\w` under `C` 2.50, `pg_c_utf8` 2.52 and `und-x-icu`
  2.52, its twin 2.50, over `u`;
- `[^[:alpha:]]+` under `C` 13.46 and under `pg_c_utf8` 13.36,
  `[^a-z]+` 13.44, every match over `u`, its sizing and its write;
- `^\W*(\w+)` over the strings of many scripts, 1.61 under
  `pg_c_utf8` and 3.00 under `C`;
- `[:alpha:]` and `[:alph]` under `pg_c_utf8` 1.03 each.

Under Unicode's classes the most is 13.36, `[^[:alpha:]]+` under
`pg_c_utf8`, the same as its twin of ASCII, and 1.61 over the strings
of many scripts, against the 17 cycles a step the budget's default was
set by.

Compiling, `--compile`, the medians of 21 readings after one, at
4.5 GHz. The step's first try with no class refuses every pattern that
names a class in 0.5 to 1.3 thousand cycles; then the compiling with
the collation's classes takes each, refusing none. The first try and
the compiling together, the median and in brackets most of the 21
readings, and the memory the compiled pattern holds:

- Under `C`: `\d+` 0.10 M cycles (0.13 M), 420 bytes; `[[:digit:]]{3}`
  0.11 M (0.15 M), 456 bytes; `\s+` 0.09 M (0.14 M), 636 bytes; the
  piece of `\w` 0.60 M (0.67 M), 18 271 bytes; `[^[:alpha:]]+` 0.23 M
  (0.29 M), 4 668 bytes; `^\W*(\w+)` 0.23 M (0.28 M), 7 492 bytes.
- Under `pg_c_utf8`: `\d+` 0.10 M, 420 bytes; `[[:digit:]]{3}` 0.11 M,
  456 bytes; `\s+` 0.28 M (0.34 M), 5 256 bytes; the piece of `\w`
  100.1 M (105.2 M), 1 468 895 bytes; `[^[:alpha:]]+` 99.8 M
  (102.5 M), 885 040 bytes; `^\W*(\w+)` 58.7 M (63.0 M), 975 740 bytes.
- Under `pg_unicode_fast`: `\d+` 1.88 M (2.03 M), 64 544 bytes;
  `[[:digit:]]{3}` 4.79 M (5.16 M), 151 996 bytes; `\s+` 0.28 M, 5 256
  bytes; the piece of `\w` 105.3 M (106.0 M), 1 517 743 bytes;
  `[^[:alpha:]]+` 101.3 M (103.7 M), 885 040 bytes; `^\W*(\w+)` 58.3 M
  (61.9 M), 1 007 700 bytes.
- Under `und-x-icu`: `\d+` 1.86 M (1.99 M), 64 544 bytes;
  `[[:digit:]]{3}` 4.90 M (5.29 M), 151 996 bytes; `\s+` 0.28 M
  (0.35 M), 5 256 bytes; the piece of `\w` 106.7 M (111.3 M), 1 499 711
  bytes; `[^[:alpha:]]+` 98.6 M (102.1 M), 877 256 bytes; `^\W*(\w+)`
  56.0 M (57.5 M), 995 812 bytes.
- `[:alpha:]` and `[:alph]` outside a bracket expression: taken at the
  first try with no class under each collation, 0.63 to 0.65 M cycles,
  22 571 bytes; `[:alpha:]` 0.2 to 2.2 per cent more than `[:alph]`, two
  bytes longer.
- The twins with no class: `[0-9]+` 0.10 M, 420 bytes; `[0-9]{3}`
  0.10 M, 456 bytes; the six written out 0.09 M, 636 bytes; the piece's
  twin 0.60 M, 18 507 bytes; `[^a-z]+` 0.22 M, 4 660 bytes.

The most, the piece of `\w` under `und-x-icu`, 106.7 M cycles, its most
reading 111.3 M: 23.7 and 24.7 ms at 4.5 GHz, a quarter of a tenth of a
second.

## Runs that counted nothing

Before the first count, `cargo ab measure --base 84b18736 --family
regexp --cases '^nothing$' --deadline 300` built the release libraries
of both sides and made the family's tables, `bench_regexp_spaces` and
`bench_regexp_scripts` among them, so that no build fell within the
deadline of a count; its cases matched none of the family's, by
intent, and it ended with its expected error "timings.csv has no
timings": `ab-SqLuqB` at `96d2c5a9` (base `pg-regexp-k0THDg`,
`pg-regexp-YJFzFZ`; end `pg-regexp-v5H8hg`, `pg-regexp-icDvUw`). It is
kept under [family/](family): the `ab-` folder with the logs of the two
installs, its four summaries of no row and the tool's own output to the
terminal, `terminal.txt`, which ends with the error; and each run with
its `run.log`, which shows the family's tables made, its `summary.txt`,
and its `timings.csv` of a header alone. No count was run again.

## Verdict

1. Holds but for `regexp_class_alpha_g`'s median, 0.503 for at most a
   half: its least counts 0.470 and its time 0.476. The other new
   cases took 0.065 to 0.488 of the base's cycles, every one beyond the
   control's move.
2. Holds: under `C` each case within 1.3 per cent of its twin, 0.964 to
   1.013, by the median, where a twentieth was the hypothesis and 1.1
   the threshold.
3. Holds: under `pg_c_utf8` or `"und-x-icu"` 0.975 to 1.009 of the same
   case under `C`, within a quarter; `regexp_class_word_scripts` 0.630
   of its twin under `C`, within a half.
4. Holds: the guards 1.001 and 1.002 of the base's cycles, 1.000 of its
   instructions.
5. Holds: the controls within their spread and the control's move, the
   medians of `regexp_match_piece` and `regexp_g_path` past it by
   single rounds of the machine, as above; no per-byte loop longer but
   `divide::<u64>`'s, by a reload known and named.
6. Holds: no string given up, one call a batch of 64, at the default.
7. Holds: at most 13.36 cycles a step under Unicode's classes, as its
   twin of ASCII, and 1.61 over the strings of many scripts.
8. Holds for the probes: `alnum` 6.6 to 7.7 ms under `pg_c_utf8`, 2.3
   to 3.1 under ICU and 18.0 to 18.7 under libc, the nine ten times or
   less; and for the compilings, 24.7 ms at most. The pair with
   `[:alpha:]` held by the repeat, 0.998 by the median of five, where
   one reading of the count gave 1.085.

The timed run does not contradict the cycles. Every threshold is met,
the pair's by its repeat, as the maintainer decided. The probe of
`regexp_class_word_utf8`, 0.23 of its compiling and the core's first
rows, past the tenth that asks the second stage of the sets of
classes, went to the maintainer, who kept the first stage.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
