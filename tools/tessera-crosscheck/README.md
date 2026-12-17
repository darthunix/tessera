# tessera-crosscheck

Random queries with Tessera on and off, compared (plan 9.8).

The SQL suites compare about a thousand queries in both modes, each
written by hand for what someone thought of. This tool draws queries from a
seed over three tables of edge-leaning data, runs each with
`tessera.enable` on and off in one connection, and compares the results.
A query whose modes disagree is shrunk to a small one that still does and
written out as a ready case for a suite.

```sh
make crosscheck                                  # 200 queries of a new seed
make crosscheck SEED=101 QUERIES=1000            # a given seed
cargo run --release -p tessera-crosscheck -- --help
cargo run --release -p tessera-crosscheck -- stop
```

The tool builds and installs the release build of Tessera into the
PostgreSQL build of `PG_CONFIG`, as `cargo tpch` does (`--no-install` keeps
what is installed), and runs its own cluster on port 5435 under
`target/bench-runs/pgdata-crosscheck`: `UTF8`, made by `initdb
--no-locale`, so that its default collation is `C`, the one a query
gets where it names none, and not a collation of its own. A cluster an
older version made without `UTF8` fails the setup; remove its directory.
The server must be built with ICU.

## What it generates

The data comes from PostgreSQL's `random()` after `setseed`, so a seed gives
the same rows on the same build. There are four tables: `fact` (2000 rows
by default), `dim` (200), `tiny` (5), and `words` (3000), a table of
strings: `t` of a few words, which a Parquet writer keeps through a
dictionary, and `u` of longer strings, most of them apart, one of
about 1 KB among its edges.

- **Types.** int2, int4, int8, numeric at a fixed and at varying scales,
  float8, text, date, timestamp and bool.
- **NULLs.** Every column but the key has them.
- **Edge values.** The ends of the integer types, zero and ±1, the empty
  string, numerics of 19 and more digits, NaN and the infinities, dates
  far from today, and among the longer strings one of about 1 KB in
  which the drawn patterns of regular expressions match many times.
- **Strings.** Characters of two, three and four bytes in UTF-8, a
  combining accent, and pairs that `nd` takes as equal though their bytes
  differ: `é` and `É`, and `é` whole and as `e` with a combining accent.
  The setup checks that it does. Words of both cases, and words of
  each of the letters whose cases differ in Turkish, `i`, `ı`, `I` and
  `İ`. Characters whose classes of regular expressions differ by
  collation: the spaces U+00A0 and U+3000, the digits `٣` and `𝟘`, of
  two and four bytes, and the Roman numeral `Ⅷ`.
- **Collations.** The setup makes `lc` and `tr`, of libc for a language
  and for Turkish (`en_US.UTF-8` and `tr_TR.UTF-8`, or `C.UTF-8` where
  one is missing; in CI, where `GITHUB_ACTIONS` is set, a missing locale
  fails the setup instead), and `nd`, ICU's nondeterministic one that
  ignores case; `C`, the builtin `pg_c_utf8` and ICU's root `und-x-icu`
  are there already.

A query is a typed tree, drawn by proptest:

- **Expressions.** Arithmetic, casts, CASE, COALESCE, comparisons, BETWEEN,
  IN lists, LIKE and NULL tests, nested two levels deep. A text side of a
  comparison, an IN list or a LIKE, the other side of a text key of a
  join or of an EXISTS, a text grouping key and the argument of a text
  aggregate are now and then put under one of the four collations; a
  text output, the argument of lower and upper, and the argument of min
  and max of text, under one of the deterministic three. A text column
  of a set operation is under one deterministic collation in both
  branches, C where none is drawn.
- **Regular expressions.** `regexp_replace` of a text expression, a text
  column of the query half the time, in outputs and conditions as any
  text expression, twice as often as `substr`, with a pattern and a
  replacement from short lists. The patterns are of the forms the crate
  `pg-regex` compiles: they match the strings at the start, inside, at
  the end, empty (`x*`) or not at all, with one group or two, characters
  of two and three bytes, and anchors around a group and a tail, as
  ClickBench's query 29 has; in capitals, as `APPLE`, `CAFÉ` and
  `[A-F]+`; of one letter whose cases differ by collation, `i`, `I`,
  `ı`, `İ` and `ſ`, whose cases are `ſ` and `S` but not `s`; of
  classes, escapes and names, alone, negated and in a bracket
  expression: `\s+`, `\w+`, `\D`, `[[:alpha:]]+`, `[^[:alnum:]]`,
  `[\w.-]+` and `[[:upper:]]`; of constraints: anchors beside a `|`
  outside every group, `^ +| +$` and `^a|e$`, inside a group, `(^|p)p`
  and `e(,|$)`, and in a quantified group, `(?:^a)*p`, and bounds of a
  word, `\yapp` and `\m[a-z]+\M`; and `***:\d+`, whose director `***:`
  the crate refuses, so that the core's function computes it. The
  replacements are plain text, a group (`\1`), the match (`\&`), two
  groups, and a backslash. Its four forms are drawn alike: of three
  arguments; with flags; with a start; and with a start and `N`, the
  match to replace, with flags after them a time in three. The flags
  are empty, `g`, `i`, `gi`, `ig` and `c`, which Tessera computes,
  the last of `i` and `c` deciding whether case matters, and `gx`, which
  it leaves to the core's function, as it leaves every letter but `g`,
  `i` and `c`. The starts are 1, 2, 3 and 6, inside the strings or just
  past the short ones, and 2147483647, past every string; `N` is 0,
  every match, or 1 to 3.
- **Filters and matches.** `~`, `!~`, `~*`, `!~*`, `regexp_like`,
  `SIMILAR TO` and `NOT SIMILAR TO` are conditions, as often as LIKE.
  `regexp_match` is an output now and then, and its subscript and
  `substring` are text expressions, as often as `regexp_replace`; each
  of the three is also drawn under `IS [NOT] NULL`. `regexp_like` and
  `regexp_match` take flags half the time: `i`, `c`, `ic` and `ci`,
  which Tessera computes, the last of `i` and `c` deciding, and, a time
  in nine, `g`, which the core refuses with an error that fails the
  whole query in both modes. The patterns of the filters and of the
  matches are those of `regexp_replace` and four that the crate takes
  for a filter alone, without their groups, as the core compiles a
  filter: quantified groups, as `(caf)?é`, and `|` over a branch with a
  group; a match leaves them to the core's function. The subscripts are
  1 and 2, 0 and -1, which are no element, and 3, past the pieces of
  every pattern. `SIMILAR TO` and `substring(text, text, text)`, the
  function behind `substring(s SIMILAR p ESCAPE e)`, take SIMILAR's
  patterns: without an ESCAPE clause, which the crate takes, `\d`
  among them, and in the form of the standard, with `ESCAPE '#'` and
  the piece to return between `#"`, which the crate leaves to the core.
- **Collations of the regular expressions.** The argument of every
  regular expression above, of `regexp_replace` too, is now and then
  under a collation of a list of their own, whose cases differ: `C`, of
  the cases of ASCII alone; `pg_c_utf8` and `und-x-icu`, of Unicode's
  simple mappings; `lc`; and `tr`, which under glibc's Turkish locale,
  as in CI, pairs `i` with `İ` and `ı` with `I`. macOS's `tr_TR.UTF-8`,
  and `C.UTF-8` where the setup falls back to it, map ASCII as `C`, so
  there `tr` shows no such difference. Where case does not matter,
  Tessera follows the collation's cases, but on PostgreSQL 18 under
  ICU, which it leaves to the core's function. A class takes the
  characters the core's test gives it under the call's collation: of
  ASCII alone under `C`, and beyond it under the others, by their
  provider. Under `pg_c_utf8` the two spaces are in `\s` and `Ⅷ` is a
  letter in upper case, while `٣` and `𝟘` are no digits; under
  `und-x-icu` the spaces are in `\s`, the two digits in `\d`, and `Ⅷ`
  is no letter. The crate can compute each drawn pattern of classes
  under each of the five collations, in a filter, a match and
  `regexp_replace`, with regard to case and without it, where
  Tessera's step reaches the call, as the suites show; on PostgreSQL
  18 under `und-x-icu` the core's function computes them. A run
  compares the crate's answers only for the calls that reach the step,
  about one in eight of the drawn calls of classes. The generator's
  shapes leave the others to the core: a constant it folds, an
  argument of one of its nodes, a call over `tiny`, whose few rows the
  core's function computes before the crate compiles, a call under a
  parent that is no batch function, and an output of a query compared
  without its order, which the wrapper (below) puts inside the core's
  `q::text`. The crate computes the drawn anchors under each of the
  five collations, as an anchor reads no fact of a collation, but a
  call without regard to case on PostgreSQL 18 under `und-x-icu`,
  which the core's function computes, as every such call there. A
  bound of a word reads the collation's `alnum`: under `C`, whose
  `alnum` is of ASCII alone, the crate computes every row; under the
  four others Tessera gives it `alnum` over ASCII alone, and the crate
  computes the strings of ASCII and gives a string with a character
  past ASCII up to the core's function where its search would walk it,
  as `\yapp` over `apple café`. On PostgreSQL 18 under `und-x-icu` the
  core's function computes the bounds, as it computes the classes
  there. The draws of LIKE, of the comparisons and of the keys keep
  their own collations, the nondeterministic `nd` among them, which the
  core refuses for a regular expression. A result of a regular
  expression carries the collation of its argument into what uses it,
  as PostgreSQL derives it: `upper`, a grouping, an order, min and max
  or LIKE over `regexp_replace(t COLLATE "tr", 'a', '#')` run under
  `tr`, and so under `und-x-icu` too, which the tool keeps as more
  cover.
- **FROM.** One to three tables, joined inner, left, right or full on
  integer or text keys, with an extra join condition at times.
- **Conditions.** An expression, a semi or anti join (`[NOT] EXISTS`), or
  both.
- **Outputs.** Expressions, DISTINCT, or a grouping (none to two keys) with
  count, sum, avg, min, max, bool_and and bool_or, DISTINCT inside some of
  them, and a HAVING on a count.
- **Ordering and limits.** ORDER BY every output column, with a LIMIT
  or without one; a grouping under a LIMIT, half the time, by a count
  first and descending, then the other outputs, as a top-N by count
  sorts the largest groups first.
- **Partitions.** A SELECT without a grouping, DISTINCT or a LIMIT gets
  one more condition, an expression or now and then a semi or anti join,
  by which its rows split (below).
- **Set operations.** UNION, INTERSECT or EXCEPT, with or without ALL, of
  two queries of one row type.
- **Settings.** Serial or with two workers (parallel plans made cheap:
  a start of workers costs 10, and the planner prices a nested loop
  that starts a gather's workers again for each outer row),
  work_mem of 4MB, 256kB or 64kB, so that hash tables and sorts spill,
  and, half the time, `tessera.regexp_call_budget` of 1 or 2, the work
  of a call of `pg-regex` over a word of 64 rows in thousands of its
  steps, where the default is 125 506. At 1 a word of the table of
  strings takes several calls for most patterns, at 2 fewer words do,
  and their calls end at other rows. A string that a whole budget does
  not finish alone goes to the core's function: the string of about 1 KB
  among the edges of `u`, in `regexp_replace` of the column, at 1 for
  most patterns and at 2 for most of those that replace every match.
  Over a join of strings by `||`, which is no batch function, the core
  computes the whole call. Both modes run the settings; with Tessera off
  the budget changes nothing.

## How it decides

Both modes run as `SELECT array_agg(q::text ORDER BY q::text) FROM (query)
q`, as the suites' `agg_same` does, so their rows compare as multisets. A
query ordered by every output column runs as `SELECT array_agg(q::text)
FROM (query) q`, so that its rows compare in their order too: a subquery
with ORDER BY is not pulled up, and the aggregate over it is not
parallel.

The runs with Tessera on, and the files of findings, set
`tessera.regexp_compile_rows` to 1: the crate `pg-regex` compiles a
pattern of a filter, a match or `regexp_replace` once the core's
function has computed its first call, and computes its rows from the
second, where the default of 1 024 rows would leave most of them to the
core. The runs with Tessera off set only `tessera.enable`.

- **Over the Parquet twin.** `words` has a twin, `words_pq`, a foreign
  table of `tessera_parquet`: its rows, read back from the heap table, are
  written by the reader's crate into
  `target/bench-runs/crosscheck-twin`, in a file of chunks through a
  dictionary, one of plain chunks, and one of chunks whose dictionary
  fills up and falls back to plain pages, which the setup checks in the
  footer; a group of the first and of the last file is longer than a
  window of the reader, 1024 rows. A query that reads `words`, and
  whose modes agree, runs once more over the twin with Tessera on, and
  is decided against the heap table with Tessera off, as two modes are:
  a fault of the reader, which both modes over the twin would share,
  shows there. A finding over the twin shrinks to one over the twin, and
  its file keeps the seed's files of the twin beside it, with the SQL
  that reads them.
- **Agree.** The same rows. Or both modes fail with SQLSTATEs of one
  class, the first two characters, unless one is an internal error (class
  XX). A batch evaluates a condition for its 64 rows before it computes
  their outputs, so of two rows that would each raise an error, the batch
  can meet the other first.
- **Agree: errors of two classes, both the data's.** Two rows can raise
  errors of two classes, such as an overflow (22003) and a NaN cast to an
  integer (0A000), and which a mode meets first is its order of the rows.
  So the relaxed query and the probes (below) run with Tessera off until
  one raises an error of the class Tessera raised: then that error is the
  data's too. Otherwise the error is Tessera's own.
- **Agree: an error of a row one plan skips.** A data exception (class 22,
  such as an overflow or a division by zero) in one mode while the other
  returns rows. Plans differ in which rows they evaluate. A batch of 64
  rows or a parallel worker runs past a LIMIT, the core's sorted grouping
  stops at the limit, and a join may hash on a condition the other plan
  checks only after a match, or skip a side whose other side is empty. To
  tell this from a wrong overflow, the mode that returned rows runs the
  relaxed query: no LIMIT, no DISTINCT, every aggregate filtered (the core
  plans min and max of a constant as a subquery with LIMIT 1), joins
  hashed so that they read every row, and with Tessera on the core's join
  over Tessera's scans. Then it runs a probe of each table: every row that
  passes the table's own WHERE conditions and the constant ones, through
  each largest part of the query's expressions that reads that table
  alone. A part of the condition inside EXISTS that reads one of the
  query's tables is one of them: the planner may test it at the scan of
  that table, which one plan reads whole and another skips when the
  other side of its join is empty. An inner join whose condition holds
  a constant false leaves no row, and its constants filter the probes
  too.
- **Agree: a condition over two tables that one join order tests
  first.** The planner tests a condition over several tables, of the
  WHERE condition or of a join, as soon as its join order has joined
  them, and a hash join computes each side of its key over the join of
  that side's tables alone; the two modes' orders differ by their costs.
  An output over several tables is computed early too: a sort below a
  later join, as under a gather merge, computes the outputs it sorts by
  over the join of their tables. So a probe evaluates each such
  condition, each side of an equality between two sets of tables, and
  each part of an output or a grouping key over several tables, over
  every row of the join of its tables by the query's other conditions
  over them, the constant ones too. A part of an output gets one only
  when those conditions join all its tables: a plan joins two tables by
  a condition between them, and a product of tables that none joins
  holds pairs no plan computes. It does so only for a SELECT whose
  plan in the core keeps all its joins, as inner and semi joins alone:
  the planner makes an outer join inner when a condition above rejects
  its NULLs. An outer join keeps the rows of its preserved side that
  fail its conditions, and joins its nullable side to no table before
  the tables it is joined to. The plan of a SELECT with no outer join
  may have anti joins too. The planner makes one of an outer join whose
  nullable side a condition above tests for NULL, so without an outer
  join each is one of a NOT EXISTS, which removes rows of its outer
  side only, before or after the other joins. A SELECT the planner
  proved empty keeps no join and tests no condition. A condition inside
  EXISTS gets no such probe.
- **The probes.** The probes of one table run first. One that times out
  or fails otherwise tells nothing, and the next one runs; an internal
  error or a crash ends them, a finding of its own. If any of them
  raises an error of the class sought too, a data exception after an
  error in one mode only, the error is the data's. The first error of a
  probe ends it, so an error of another class can hide the one sought
  in the same probe.
- **The rows split by a condition.** A query whose modes return the same
  rows, and which has a partition (above), runs once more with Tessera
  on as `(Q WHERE c AND (p IS TRUE)) UNION ALL (… (p IS FALSE)) UNION
  ALL (… (p IS UNKNOWN))`, ordered as the query when it is ordered. Every
  row is in one part, so the union has the query's rows; a row that
  Tessera's `IS TRUE`, `IS FALSE` or `IS UNKNOWN` over its batches, or
  its plan of the parts, loses or doubles shows against the rows the
  core gave. An error or a timeout of the union decides nothing: the
  partition runs over rows the query never evaluated it for. A finding's
  file then holds the union too.
- **Disagree.** Different rows, in the modes or in the union of the
  parts. An error in one mode only that neither the relaxed query nor a
  probe confirms, and an error of another class with Tessera that the
  core raises on neither. An internal error, in the union too. A timeout
  with Tessera only (5 s, or `--statement-timeout`, which the nightly
  run under the sanitizers sets to 30 s), the limit of the query alone;
  a query whose limit fires while its rows go out has timed out. Rows
  the other mode returned, or a data exception it raised, after half
  the limit count as timed out too: both modes ran near it, and which
  ends first is the machine's. A lost connection, which means the
  backend crashed, in the union too.
- **Not judged.** A timeout without Tessera only. The core is the
  oracle, and it gave no answer to compare with, so the query is
  counted apart and is no finding, unless the mode with Tessera raised
  an internal error or crashed.

Outputs that stand for equal values take no stand on which value shows:
a group's key, a distinct or set-operation row, min and max, and every
output of a query with a LIMIT, where rows tied in the order may stay
either way, or of an order without one. For these, numerics go through
`trim_scale` and float8 gets `+ 0`, because 0 and 0.0, or 0 and -0, are
equal and either may show, in the core too. Under `nd` equal strings
differ in their bytes, so no output stands for them: a grouping key under
it is not an output, and the groups compare by their aggregates, and
min and max of text take no collation but a deterministic one.

A disagreement is shrunk by proptest for about twelve times the limit
of a query, a minute by default, keeping its class: a
crash stays a crash, different rows stay different rows. The run then
goes on from the next query, the one it would have drawn without the
finding, to the count of queries or the time limit, so that a run
reports every finding among its queries and not the first alone. Each
is written to `target/bench-runs/crosscheck/finding-<seed>-<n>.sql`,
the n-th finding of its seed, as soon as it is shrunk, so that an error
later in the run loses none; when the server stays down after a crash,
the query first found stands for the shrunk one. The file holds the
query first found and what its modes did, the data's SQL, the settings
and the shrunk query in both modes. The shrunk query runs once more on its
own, and the file's first line says when it then agrees: a parallel plan
can raise an error, or not, by which participant reaches a row first. Its
seed goes into
`seeds.txt`, whose seeds run first in every run, so that a fixed finding
stays fixed. A seed draws the same queries only from the same generator:
every new choice changes the random stream, as the calls without regard
to case and their collations did, then the patterns of classes and the
characters of the edges of text they tell apart, and then the patterns
of constraints, and a kept seed then draws other queries than those
that found its finding. So a change to the generator rechecks those
seeds by hand, and the lasting record of a fixed finding is its shrunk
query, added as a case to a suite.

## What ran

Each seed's line counts its queries by how their modes ended, those over
the Parquet twin and those split by a condition, and a second line counts what ran of their plans with Tessera on, read from `EXPLAIN
(ANALYZE, FORMAT JSON)` after the query: each node of Tessera by its name,
and again as `spilled` where it shows a Disk Usage, `past a floor` where
it shows a Count Floor, `in workers` below a Gather that launched any, and
`rescanned` where it ran more loops than the
processes that ran it, each counted once a query. A node of no loop never
ran and counts for nothing, though the nodes below it may have; a query
whose Tessera mode did not give rows counts only whether its plan has a
node of Tessera. The analysis runs the query a third time, so a run under a
time limit draws fewer queries, and a crash in it is a finding, as one of
the query's run with Tessera: it shrinks with the analysis, and its file
analyzes the query with Tessera on.

With `--reach` the run fails, exit 1, when its seeds together missed one of
the list `REACH` in `src/main.rs`: the nodes and ways of running that 3000
queries of one seed ran eight times or more, all but rescans, which they ran
two to six times a node. The nightly run against the core passes it. The
generator draws `work_mem` of 64 kB half the time and UNION three times as
often as each other set operation, since under them alone the groupings and
sorts spilled, and Tessera's Append ran, more than a few times in 3000.
