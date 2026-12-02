# regexp_replace in batches, `regexp-replace-batch`, 2026-12-02

The count of the OpenSpec change `regexp-replace-batch`. Before it, the
core's function computed `regexp_replace(text, text, text)` a row at a
time inside Tessera's nodes. It is now a batch function: once the
core's function has computed a pattern's first rows in a process,
`tessera.regexp_compile_rows` of them, 1 024 by default, the crate
`pg-regex` compiles the pattern, keeps it in a cache of the process, and
computes its rows a word of 64 at a time, over the column's bytes where
the input offers them. Cycles decide, by the maintainer's rule;
instructions stand beside them, and times stand for ClickBench's query
29.

- **Tessera**, release builds: the base `6ae45e4d`, task 2.1, which
  adds the family `regexp` and changes no code; the end `edfaa549`,
  task 2.6. `cargo ab` builds both sides in its own directories and
  takes the family from the branch for both; ClickBench's runs are of
  the end, the branch's worktree.
- **The commits' ids** are those of the branch when it was counted: the
  base is the commit "regexp-replace-batch 2.1: the family regexp", the
  end "regexp-replace-batch 2.6: regexp_replace in the random queries".
  After the counts, a fix went into the commit of task 2.3, as a mutant
  survived in CI: `tess_regex_compile` reads its bound of 4 000 bytes
  in one comparison, and a test more. No counted path runs it, and the
  counts were not run again, so the end merged differs from the end
  counted by that comparison and that test; a merge by rebase gives
  the commits other ids too.
- **PostgreSQL** 19rc2, release, without LLVM, with pg_pmu and
  pg_duckdb 1.2.0 (`~/git/tessera-duckdb/target/pg19`), by the hashes
  in each run's `source.txt`. The check over the partitioned files ran
  on PostgreSQL master (20devel) built with assertions.
- **`regexp`**: the family's own table of 200 000 rows, `cargo ab
  measure --base 6ae45e4d --family regexp --counters --cycles --rounds 2
  --deadline 300`, then `--counters` alone for the instructions
  ([family/](family)).
- **ClickBench**: `hits.parquet`, 100 M rows, `cargo clickbench
  run --mode on --counters --tries 5 --workers 0 --work-mem
  2GB --queries 29 --deadline 300`, then the same with `--mode duckdb`;
  the medians of the five readings the tool keeps after its own that
  warms up ([clickbench/](clickbench)).
- **The check**: `cargo clickbench check --queries 29`, Tessera on, off
  and pg_duckdb over `hits.parquet` on PostgreSQL 19, and on and off
  over ClickBench's partitioned files on master with assertions, where
  the step compares each row the crate computes with the core's
  function.
- **Compiling**: `sudo -n target/release/pg-regex-check count
  --compile`, run by the maintainer, as the counters need root on macOS
  ([compile-count.txt](compile-count.txt)).
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains.

## Hypotheses

Written in the design before the runs:

1. Query 29's key, the host and the digits, computed by the crate after
   their first 1 024 rows, in far fewer cycles than at the base, where
   the core's function takes some 8 600 a row against the crate's some
   300 with the copy of each result and the lookup.
2. The pattern the crate refuses: the same, as the core's function
   computes it in both.
3. The 40 patterns that take turns: fewer, as the cache holds all of
   them and each passes its 1 024 rows after eight turns.
4. Compiling: under the core's 8.8 million cycles of 1 024 rows for the
   family's patterns and query 29's.

The threshold: query 29 in no more cycles with Tessera than with
pg_duckdb, the medians of five tries; the family's four cases in fewer
cycles than at the base, and its guard within its readings' spread; a
compiling of each pattern in no more than 8.8 million cycles; the check
passed. Above it, a stop for the maintainer's decision.

## Result: the family

`end / base` by the minimum and the median of two rounds; the control
is the same with Tessera off; lower is better
([cycles](family/cycles-ab-RHge2k.md),
[instructions](family/instructions-ab-TLvJMr.md)):

- `regexp_q29`: query 29's key by `\1`, grouped;
- `regexp_host`: `^https?://([^/]+)` by `\1`, an output;
- `regexp_digits`: `[0-9]+` by `#`, over strings of 8 to 16 bytes;
- `regexp_turns`: 40 patterns in turns, 128 rows a turn;
- `guard_refused`: `\d+`, which the crate refuses.

| case | cycles, min / median | control | instructions |
|---|--:|--:|--:|
| `regexp_q29` | 0.038 / 0.038 | 1.003 | 0.038 |
| `regexp_host` | 0.101 / 0.102 | 1.003 | 0.088 |
| `regexp_digits` | 0.442 / 0.445 | 1.001 | 0.273 |
| `regexp_turns` | 0.069 / 0.069 | 1.001 | 0.063 |
| `guard_refused` | 0.994 / 0.997 | 0.992 | 0.997 |

Runs: cycles, base `pg-regexp-6K0slJ` and `pg-regexp-04C9OU`, end
`pg-regexp-pG4BLf` and `pg-regexp-wHcDtQ`; instructions, base
`pg-regexp-2PnLVp` and `pg-regexp-SzjBfk`, end `pg-regexp-3PK4xF` and
`pg-regexp-azjYVE`; each with its plans and readings under
[family/](family). Every case ran one plan shape on both sides.

Query 29's key went from some 10 500 cycles a row for the whole case
to some 400. The cases with the crate take some 400 to 500 cycles a
row whatever the pattern, while the core's function costs by its
pattern: the digits gain least, as the core's case takes some 1 100
cycles a row there, against 4 600 for the host. The guard
moved 0.3 per cent, within its control's move and under the tool's
threshold of 1 per cent.

## Result: ClickBench's query 29

Billions of cycles and of instructions, and seconds, the medians of
five readings ([clickbench/](clickbench)):

| run | mode | cycles | instructions | seconds | spread |
|---|---|--:|--:|--:|--:|
| `clickbench-nSp9xd` | Tessera on | 103.801 | 411.563 | 23.15 | 0.1 % |
| `clickbench-UjsWjQ` | pg_duckdb | 156.990 | 1 038.748 | 35.89 | 0.4 % |

Tessera takes 0.66 of pg_duckdb's cycles and 0.40 of its instructions.
Before the change the query ran past the timeout of 60 s with
Tessera, some 800 billion cycles by a profile, against pg_duckdb's
156.5 billion: some 7.7 times the cycles it takes now.

## Result: the check

- `clickbench-TKVoye`, over `hits.parquet` on PostgreSQL 19rc2: with
  Tessera off 166.67 s, the reference; on 22.89 s, the same 25 rows;
  pg_duckdb 35.50 s, the same under DuckDB's rule, whose `.` matches no
  newline where PostgreSQL's does, and some values of `Referer` hold
  one.
- `clickbench-CYzIuz`, over 10 of ClickBench's 100 partitioned files,
  the ones on the machine, 10 M rows, on PostgreSQL master with
  assertions: off 27.61 s, on 25.51 s, the same 14 rows, and no row
  differing from the core's function in the server's log. The other 90
  files were not checked row by row.

## Result: compiling

The medians of 21 compilings after one that warms up, of the pattern
and its replacement as Tessera compiles them, and the rows of the
core's function they equal at 8 600 cycles a row
([compile-count.txt](compile-count.txt)):

| pattern | replacement | cycles | rows |
|---|---|--:|--:|
| `^https?://(?:www\.)?([^/]+)/.*$`, query 29's | `\1` | 506 051 | 59 |
| `^https?://([^/]+)`, the host | `\1` | 334 490 | 39 |
| `[0-9]+`, the digits | `#` | 91 384 | 11 |
| `^https?://(?:www\.)?site40([0-9]*)\.ru/`, a turn's | `\1` | 276 362 | 32 |
| `[0-9]+` | `\1` | 92 059 | 11 |
| `google` | `\1` | 65 629 | 8 |
| `wikipedia` | `\1` | 95 837 | 11 |
| `^(https?)://([^/]+)(/[^?]*)` | `\1` | 1 029 459 | 120 |
| `http.*` | `\1` | 258 771 | 30 |
| `google[^?]*` | `\1` | 319 190 | 37 |
| `^http.*yandex` | `\1` | 178 999 | 21 |
| `a.*[@#]` | `\1` | 206 731 | 24 |
| `^(.*)a*ba*$` | `\1` | 118 677 | 14 |
| `[./][a-z]+[0-9]` | `\1` | 49 251 | 6 |

Query 29's first compiling, the one that warms up, took 594 825
cycles. The costliest pattern, of three groups, compiles in 1.03
million cycles, an eighth of the 8.8 million of 1 024 rows.

## A run that counted nothing

Before the counts, `cargo ab measure --base 6ae45e4d --family regexp
--cases '^nothing$'` (`ab-JFVzN1`, its runs `pg-regexp-FGHPHo`,
`pg-regexp-LkD9gj`, `pg-regexp-XRjziV` and `pg-regexp-wDV5ZE`) built
the release libraries of both sides and made the family's tables, so
that no build fell within the deadline of five minutes of a count; its
cases matched none of the family's, by intent, so it measured nothing
and its summaries are empty. It is not kept here.

## Verdict

Every hypothesis holds and every threshold is met: query 29 at 0.66 of
pg_duckdb's cycles; the family's four cases at 0.04 to 0.45 of the
base's cycles and the guard within its spread; every compiling under
1.1 million cycles; the check passed. The change is kept.

Two findings go to the maintainer: the default of 1 024 rows stands
far above what compiling costs, some 6 to 120 rows of the core's
function, so a lower default would let the crate take a pattern sooner;
and the check row by row ran over 10 of the 100 partitioned files.

The counts are of the M5 Pro alone; Linux x86-64 is the target
platform.
