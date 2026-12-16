# PostgreSQL-level benchmarks

These benchmarks measure whole queries on a temporary PostgreSQL cluster
with the Tessera modules preloaded into the server, with `tessera.enable` on and off in one
session, so that the batch plan and the core plan run on the same data in
the same backend. They answer one question at a time: does Tessera slow a
query down, and where it can, does it speed one up.

## Families

- **tax** (`tax.sql`): queries where a batch plan cannot win, such as LIMIT
  above a scan, a count without a filter, a sorted limit. The ratio of
  Tessera on to off measures the cost of the batch boundary itself; it
  should stay close to one.
- **win** (`win.sql`): filters over large tables with aggregates above
  them, through `TessAgg` above `TessFilter` above `TessHeapScan`, two
  aggregate cases without a filter or with four aggregates over one
  column, three cases of the float functions (`float_*`), two of
  smallint arithmetic (`int2_*`), a date against a timestamp
  (`date_ts_filter`), and three of `timestamptz` in `Europe/Berlin`
  (`tstz_*`), the last of which misses the time zone's cache in every
  batch. A ratio below one is the win; each run is compared with the
  previous one.
- **join** (`join.sql`): equi-joins over one integer key between a fact
  table of 2 M rows and a dimension of 100 k, or a table with four rows
  per key (also with a text outer column): a count, a column of either side, int8 keys past the int4
  range and an int4 key against an int8 one, two keys and a residual join
  clause over columns of both sides, a dimension filtered to one key in a
  hundred, one filtered to two keys in five under a clause on the fact
  table that keeps one row in a hundred (`filter_first`, the order the
  key filter is checked in), and a key that matches nothing, a top-N sort above the
  join and a join over a join; semi, anti and left joins, and a right
  anti join that keeps the dimension (`right_anti`, every key of it
  found); then where the core may merge: a full and
  a right join, which the batch hash join does not do, a join with hash
  joins disabled (`measure_setting`), and sides already in the order of
  their keys through their indexes (`bench_mj_outer`, `bench_mj_inner`);
  the partitioned `bench_part` keyed by the join key against every key of
  the dimension and a thousand of them, which reach one partition of
  four. With Tessera on, `TessHashJoin` builds the
  inner side and probes it with batches of the outer side, under `TessAgg`
  where the query aggregates; with it off, the core's `Hash Join`. A ratio
  below one is the win. `plan_time` plans a join of four relations
  without running it, 100 plans per sample, and reports the mean: the
  cost of the join hook, which must stay close to one.
- **probe** (`probe.sql`): where the time of a parallel query goes. A
  table of 28 pages under a `Gather`, serially and with one and two
  workers, with and without the leader taking part: all its time is the
  fixed cost of launching and finishing the workers, and any difference
  between the modes is the batch nodes' own. Then `count_all` and `dense`
  of the win family with one, two and four workers, `mixed` and `wide`
  with two, and the plans of both modes with `EXPLAIN VERBOSE`, which
  shows every worker's time and rows under each node. Run with
  `measure probe 2`; the workers of each case are set in the file.
- **spill** (`spill.sql`): joins and groupings whose table outgrows
  `hash_mem` at the data multiplier 10 (`SHARED_BUFFERS=4GB run.sh setup
  10`), each at a `work_mem` of 4, 16 and 64 MB, set while both modes plan
  and run it: the fact table's key into the dimension as an inner join
  with a dimension column, a left join and `NOT EXISTS`; the dimension's
  keys against `bench_mixed` with its text column on the inner side; the
  fact table grouped by its key (1 M groups) and `bench_mixed` by its
  unique one (5 M). A case runs for seconds, so it is warmed up twice
  and timed 11 times (`-v warmups=`, `-v repetitions=` change that); the
  plans record the partitions and disk of both modes. Run serially and
  with `measure spill 2`. Five cases more show how a table in memory
  grows, each at its own `hash_mem`: serial builds of 250 000, 300 000
  and 420 000 keys at 16 MiB (`build_*`), the grouping by the fact
  table's key at 3 MiB (`group_fk_1536kb`), a `count(DISTINCT)` of
  3000 pairs at 256 kB (`distinct_128kb`), and a grouping whose
  partitions regrow their index while they merge (`regrow_128kb`); their
  tables are made by the family, so they mean the same at any data
  multiplier. Six cases more group with `count(DISTINCT)` of a `bigint`
  whose pairs of group and value pass `hash_mem`, at each `work_mem`,
  over tables of their own: 2 M pairs of 1000 groups (`distinct_big`),
  the same with `sum` and `avg` of a `smallint` beside it
  (`distinct_generic`), with a second set (`distinct_two`) and by two
  keys (`distinct_keys`); 300 000 groups near half of `hash_mem` at
  16 MB, in the order of the key (`distinct_half`); and 550 groups the
  planner thinks 250 000, whose pairs fit, at 16 and 64 MB alone
  (`distinct_thought`). The family sets `hash_mem_multiplier` to 2 for
  every case.
- **sort** (`sort.sql`): `ORDER BY` over `bench_sort` (2 M rows per
  multiplier, keys in no order of the rows): a unique int4 key, an int8 one
  past the int4 range, a key of 1000 values, two keys, a descending key with
  NULLs last, a key already in the order of the rows, a text column carried
  along, and a sort over a filter keeping one row in ten; each skips every
  row with `OFFSET`, so the sort's whole output is read and nothing is
  returned. Two more count an int and a text column of the sorted rows
  above them, so that the sort's columns are read too; four take the first
  rows under `LIMIT` (top-N): 10 and 100000 rows of keys in no order, 10
  rows of keys in the reverse of the rows' order, where every row beats
  the ones kept so far, and 10 rows after an offset of 1000; four count
  distinct values: `SELECT DISTINCT` of a key of 1000 values and of a
  unique one, `count(DISTINCT)` over the table and per group of 1000;
  five sort by keys of other types: numeric, text under `"C"` (their
  words are their abbreviated keys), both also as the first 10 rows
  under `LIMIT`, and text of the default collation after the key of 1000
  values. `work_mem` is 512 MB in both modes, so the
  core sorts in memory. A ratio below one is the win.
- **setop** (`setop.sql`): `UNION ALL` and `UNION` over batch scans: an
  aggregate over two filtered scans, a hash join whose outer side is a
  `UNION ALL`, an aggregate over the four range partitions of
  `bench_part`, a `UNION ALL` returned as rows and skipped with `OFFSET`,
  and `UNION` of 1000 and of 2 M distinct values, and of 1000 values the
  planner's statistics know (`setop_known`, which workers split where
  the others stay serial by their estimates), and a `UNION` as the left
  side of `EXCEPT` (`setop_nested`). With the core's
  `Append` a batch parent packs the rows of batch children again. Four
  more group both sides of `INTERSECT` and `EXCEPT`: `EXCEPT` of 500 000
  integers and a third of them, `EXCEPT ALL` of 1000 values with many
  copies, `INTERSECT` of texts through a dictionary, `INTERSECT ALL` of
  integers. A ratio below one is the win.
- **indexjoin** (`indexjoin.sql`): joins of `bench_lookup_outer` to
  `bench_lookup` (2 M rows) through an index of the larger, which the
  core plans as index nested loops: 5000 outer rows by a key unique and
  in the table's order, shuffled, scattered over the pages, text, date
  and bigint against int, four rows a key and a LEFT join with half the
  keys missing; outer rows spread over every batch, ten rows, 1000 keys
  repeated over 20 000 rows (Memoize), 5000 rows of `bench_four` in the
  order of their key, every 160th key four times, which repeat within a
  batch as a foreign key of a table kept in that order, 20 000 rows
  where the planner takes a hash join, and a key one row in 100 holds;
  semi and anti joins by a unique key, with half the keys missing, and
  over `bench_four` (four rows a key, a column `r` each row takes apart
  of its key's others, no index on it) with clauses on `r` that pass
  none, a fifth, three fifths and all of a key's rows, the keys in order
  and shuffled, and a clause over both sides.
- **index** (`index.sql`): reads through the indexes of `bench_idx` (2 M
  rows per multiplier, `k` scattered over the pages, `w` of 97 values,
  a btree of `id` and a BRIN index of the day `d`, both in the order of the
  rows): bitmaps of `k` at 1,
  5, 15 and 30 % of the rows, BitmapAnd of `k` and `w`, BitmapOr of them,
  and the rows of a bitmap skipped by a limit's offset; index scans of the
  ordered `id`: 10, 3 and 50 % of the rows aggregated, 5 % skipped by an
  offset, a range in the index's order, a range with a clause on another
  column; index-only scans of `k` and `w`: 10, 1, 20 and 50 % counted, summed,
  skipped by an offset, in the index's order to a limit, grouped; BRIN
  bitmaps of the day: a week, a month and five months aggregated, 20 days
  skipped by an offset. With Tessera the rows come in batches and a filter
  rechecks every clause, dates too. At 30 and 50 % the full scan is the
  faster, which the planner's choice shows. On Greengage, groupings of
  `bench_idx` append-optimized by column and by row, whose `k` keeps 1,
  5 and 25 rows in a thousand, under PostgreSQL's planner: as it
  chooses (`aoc_1`, `aor_1`), read by the core's bitmap scan
  (`aoc_bm_`, `aor_bm_`) and, with scans by an index off, read whole
  (`aoc_scan_`, `aor_scan_`): where the whole table in batches beats the
  bitmap at a share the planner reads by a bitmap, a reader of the table
  fed by a bitmap has room to win. A ratio below one is the win.
- **scancost** (`scancost.sql`): not a comparison but the calibration of
  the planner's model of the node's scans: the full scan with a filter
  over six tables of 30 to 140 rows a page, the index-only scan, the
  index mode and bitmaps of the ordered `id` and the scattered `k` of
  `bench_idx` at 1 to 50 % of its rows, and the core's scans with Tessera
  off. The summary fits the times (a page and a row of the full scan, a
  row of either index scan, a page, a row and a scattered row of a
  bitmap, the core's time per unit of its cost), prints the parameters
  `tessera.scan_page_cost` and the rest they give, a full scan's page
  being 1, and each sample against its prediction. Full scans of
  `bench_mixed` and `bench_narrow` with clauses past the first (in
  batches and by rows, on a column past a varlena, on every row and on
  half) fit the model of the filter and print
  `tessera.filter_clause_cost` and the rest. The full scans run
  again with two workers, without the leader and with it, and a count of
  `bench_tiny` times the workers' start and finish: they fit the model of
  a partial scan (the start, a worker's toll a page, the leader's head
  start) and print `tessera.scan_parallel_setup_cost` and
  `tessera.scan_worker_page_cost`. Run it on another machine to set the
  parameters there; the model is described in
  [docs/costs.md](../../docs/costs.md).
- **joincost** (`joincost.sql`): not a comparison but the calibration of
  the planner's model of TessHashJoin (`tessera.join_build_cost` and the
  rest, docs/nodes.md). Every sample is a hash join of `bench_fact`, or
  `bench_tfact` for text and numeric keys, against an inner side of
  10 000 to 2 000 000 rows, run over every outer row and over the half
  with `f1 <= 1000000`, so that the rows of the two sides and the pairs
  vary apart; the node's own time is the query's less its children's,
  the same scans timed alone with the same columns read. The samples vary
  the inner side's size, the keys' types, the inner columns kept
  (integers and a text), four records a key, a residual clause, semi,
  anti and left joins, the Bloom filter (the selective joins with it and
  without), spilling at a `work_mem` of 4 and 16 MB and a shared table
  with two workers. The summary fits the base (a row built, a row probed,
  a pair, a batch published) over the samples with integer keys and
  nothing kept, then each other kind of work from its samples' excess
  over the base (a gathered integer, a text value, a hashed key, a pair of
  a compact batch, a Bloom test, a spilled row), prints the parameters in
  the units of the scan model, every sample against the whole model with
  its error, and the parallel samples against one participant's share.
  The base's queries run again with Tessera off: the core's hash join's
  own time per unit of its own cost, sample by sample and over all, is
  `tessera.join_cost_unit`, the rate the planner converts the node's time
  at. Run it on another machine to set the parameters there; the model is described in
  [docs/costs.md](../../docs/costs.md).
- **lookupcost** (`lookupcost.sql`): not a comparison but the
  calibration of the planner's model of TessHashJoin's index lookups and
  of the core's nested loop it is weighed against
  (`tessera.join_lookup_batch_cost` and the rest). Every sample joins
  `bench_lookup_outer` to `bench_lookup` of the indexjoin family through
  an index of it, and varies the keys of a batch (in the index's order
  and shuffled), their stride, the rows a batch holds, the rows a key
  and the key's type. Each runs with the node, its lookup forced by its
  prices set to nothing and the nested loop's key priced past the
  margin, for the plan, and with the core's nested loop over the same
  index; each own time is the query's less its outer side's alone. Semi
  and anti samples over `bench_four` check the model and are not
  fitted: their nested loop's rows to the first match and the pairs its
  join filter checks come from a query that walks each key's rows in
  the index's order, the probe's pairs from the join's `Matches`. The
  summary prints both times, the planner's counts of batches, keys,
  descents and rows against the plan's, and of the semi and anti
  samples the rows read, built, to the first match and checked, the
  fitted prices, and every sample against the model with its error, the
  choice the model makes between the two times, the one it makes from
  the planner's counts within the margin at the prices fitted, the
  planner's own ratio at the prices set, and of a semi or anti sample
  whether the planner takes a lookup that runs slower (`TAKEN SLOWER`)
  or leaves to the loop one that runs faster (`missed`). The model is described in
  [docs/costs.md](../../docs/costs.md).
- **rowwise** (`rowwise.sql`): tables without clauses read under a parent
  of the core that takes rows one at a time: `bit_or` of a column and of
  an expression, one column of sixty, `max` of a text column, a window
  function over every row, and the first row under `LIMIT 1`. With
  Tessera on, the native scan serves the rows; with it off, the core's
  sequential scan. A ratio below one is the win.
- **wordkey** (`wordkey.sql`): keys of types the hash table and the sort
  keep in a word besides int4 and int8, over `bench_dates` (2 M rows): a
  grouping by a date, by a timestamp and by an int2 and a boolean, a join
  on the date with the 1826 days of `bench_days`, `DISTINCT` of the
  timestamp and a sort by the date skipped with `OFFSET`; over
  `bench_clock` (2 M rows), a grouping by a time and by a money, `DISTINCT`
  of the time, a join on it with the 1440 minutes of `bench_minutes`, a
  filter by both and a sort by the money. A ratio below one is the win.
- **aggfold** (`aggfold.sql`): aggregates of one expression under
  constants, which `TessAgg` folds into states of the expression it
  shares, over the family's own table `bench_fold` of 2 M rows of a
  smallint, an integer, a bigint and a numeric(12,2), each case
  (`fold_*`) beside a twin (`twin_*`) that keeps the states the fold
  keeps and derives nothing: two sums and ten of a column under
  constants, of each type, every kind of aggregate over one column, ten
  sums of `abs(i) + k`; ten sums with 37 groups and with a million, of
  two rows each, the outer query reading every sum, and spilled past a
  `work_mem` of 4 MB; `DISTINCT` with 37 groups; folded and unfolded
  aggregates together; and guards that fold nothing (`guard_*`): a form
  alone, `sum`, `avg` and `count` of a column alone, forms of double
  precision and a parallel plan; and 65 and 200 sums that no form folds
  (`many_*`), without groups, in 37 groups and 65 in 100 000 groups past
  `work_mem`, which only a node past 64 aggregates takes. A ratio below
  one is the win.
- **like** (`like.sql`): patterns of `LIKE` whose pieces between `%`
  signs the kernels search for in each string, over the family's own
  table `bench_like` of 2 M rows: comments of four to twelve words of
  TPC-H's kind, 19 to 78 bytes, as `o_comment`; URLs of a host, three
  words and a hash, 40 to 95 bytes, one in a hundred of Google's; and
  strings of 8 to 16 hexadecimal digits. Cases (`like_*`): TPC-H query
  13's `NOT LIKE '%special%requests%'`, `'%google%'` over the URLs, a
  piece found near the start of every URL, a piece of one byte, and a
  piece over the short strings, where making a search once a call
  shows most; guards (`guard_*`) that search nothing: a prefix, an
  exact pattern, a suffix, and a pattern with `_`, which the core
  matches. A ratio below one is the win.
- **regexp** (`regexp.sql`): regular expressions whose pattern, and
  replacement, are not columns, over the family's own table
  `bench_regexp` of 200 000 rows, few enough that a run of a group of
  cases where the core's function computes every row stays within five
  minutes: URLs of 60 to 100 bytes, 73 on average, as ClickBench's
  `Referer`, http or https, with `www.` or without, and strings of 8 to
  16 characters. A whole run at the default 31 repetitions passes five
  minutes: a count runs the family by groups of cases (`CASES`), each
  within five minutes, and a whole run needs `REPETITIONS` lowered.
  Cases of `regexp_replace(text, text, text)` (`regexp_*`): query 29's
  key by `\1`, grouped; the host by `\1` in an output; digits without
  a literal over the short strings; and 40 patterns that take turns,
  given by the outer side of a nested loop as a parameter of the inner,
  128 rows a turn, twenty turns each. The forms of `regexp_replace`
  with flags, a start and `N`: by the flag `g` (`regexp_g_*`), digits
  without a literal over the short strings, several matches a string,
  each run of what is not a small letter over the URLs, a dozen
  matches and more a string, and the literal `/photo/`, which one URL
  in twenty holds; the first word from the ninth character, the first
  after `https://`, by a start (`regexp_start`); and the second run of
  digits by `N` (`regexp_nth`). Filters, each counting the rows it
  keeps (`regexp_filter_*`, `regexp_like_q29`): a host by `^` and a
  literal start, some 2 per cent of the rows kept, by `~`; the same
  with `(www\.)?`, a quantified group that captures; a word of the
  path without an anchor, some 10 per cent kept; three digits running,
  negated by `!~`, over the short strings; and `regexp_like` by query
  29's pattern, which keeps every row. Matches as a grouping's key
  (`regexp_match_*`, `regexp_substring_host`): the array of
  `regexp_match` of the scheme and the first word of the path, its
  piece 2 by a subscript, and the host by `substring(u FROM pattern)`.
  Matching without regard to case (`regexp_ci_*`), each case naming
  its collation, as the cases of a letter follow it, beside a twin:
  read with case, or under another collation or pattern. Under
  `COLLATE "C"`: a word of the path by `~*`, `regexp_like` by query
  29's pattern with `i`, each run of what is not a letter by
  `regexp_replace` with `gi`, piece 2 of `regexp_match` with `i`, and
  the literal `PHOTO` by `~*`, 32 literals once folded, beside
  `regexp_word`, `photo` by `~`; their twins `regexp_filter_path`,
  `regexp_like_q29`, `regexp_g_path` and `regexp_match_piece` read
  their column under `COLLATE "C"` too, so that each pair differs by
  case alone. The word of the path under the builtin provider's
  `pg_c_utf8`, beside the same under `C`. And over the family's table
  `bench_regexp_cases`, the URLs with the host's `site` written in turn
  as `ſite`, `Site`, `SITE` and `site`, under `pg_c_utf8`: a pattern
  beyond ASCII, `ſite1`, whose `ſ` folds to `ſ` and `S`, of two bytes
  and one, beside `Site1`, each keeping three spellings of four of the
  hosts that begin so. Classes of characters (`regexp_class_*`), each
  case naming its collation, as the characters of a class follow it,
  beside a twin: the same characters written out, or the same case
  under `C`. Under `COLLATE "C"`: `\d+` by `regexp_replace` over the
  short strings, beside `regexp_digits`, `[0-9]+`; `[[:digit:]]{3}`
  negated by `!~`, beside `regexp_filter_not_digits`, `[0-9]{3}`, the
  two twins reading their column under `COLLATE "C"` too; piece 2 of
  `regexp_match` by `^(\w+)://(?:www\.)?[^/]+/(\w+)`, beside
  `regexp_match_piece`, whose pieces are the same over the family's
  URLs; and each run of what is not a letter by `[^[:alpha:]]+` with
  `g`, beside `regexp_g_path`, `[^a-z]+`, the same over URLs without
  capitals. Over the family's table `bench_regexp_spaces`, the URLs
  with each `/` written as two spaces and each `-` as three, some five
  runs of white space a string and no tab, so that `\copy` writes the
  strings with no escape: each run of white space by `\s+` with `g`,
  beside `regexp_space_g`, the six characters of `\s` under `C` written
  out in a bracket expression. Under the builtin provider's
  `pg_c_utf8`, whose classes hold Unicode's characters, the run of white
  space, the word of the path and the run of what is not a letter, and
  the word of the path under ICU's root `und-x-icu` too, each beside the
  same case under `C`. And over the family's table
  `bench_regexp_scripts`, strings of five to eight words of Latin with
  accents, Greek, Cyrillic, Arabic, Devanagari and Han, and numbers in
  the digits of five scripts, between spaces and signs: the groups by
  the first word, `substring(s FROM '^\W*(\w+)')`, under `pg_c_utf8`,
  whose walks cross Unicode's letters, beside the same under `C`, whose
  `\w` is of ASCII and whose walk runs further, to the first letter of
  ASCII. Constraints, which match no character but look at a place
  between two (`regexp_trim_*`, `regexp_word_bound*`,
  `regexp_word_absent`, `regexp_anchor_branch`, `regexp_slash_www`,
  `regexp_q29_az`), each case naming its collation but `regexp_q29_az`,
  beside a twin: the same work by patterns `pg-regex` takes, or the
  same case under `C`. Over the family's table `bench_regexp_padded`,
  `bench_regexp`'s short strings as `p` and its URLs as `v`, each with
  none to three spaces before it and none to three after by its row's
  number, so that 15 strings in 16 have a run to trim, and no tab: the
  trim by `'^\s+|\s+$'` with `g` under `C`, over the short strings
  (`regexp_trim_g`) and over the URLs (`regexp_trim_url_g`), each
  beside the same strings by two calls each tied to an end, `'^\s+'`
  and then `'\s+$'` (`regexp_trim_twice`, `regexp_trim_url_twice`);
  and the trim of the short strings under `pg_c_utf8`, whose `\s` holds
  Unicode's white space (`regexp_trim_utf8_g`), beside the same under
  `C`. The bounds of a word: `\yphoto\y` by `~` over the URLs under `C`
  (`regexp_word_bound`), beside `regexp_word`, `photo`, and under
  `pg_c_utf8` (`regexp_word_bound_utf8`), whose `alnum` goes past
  ASCII, beside the same under `C`; and over `bench_regexp_scripts`,
  whose strings each hold a character past ASCII, under `pg_c_utf8`:
  `\y[0-9]+\y` (`regexp_word_bound_scripts`), a pattern with no literal
  the crate searches, and `\yphoto\y` (`regexp_word_bound_absent`),
  which no string holds, beside `photo` by `~` over the same strings
  (`regexp_word_absent`). An anchor in a group,
  `regexp_replace(u, '(^|/)www\.', '\1')` under `C`
  (`regexp_anchor_branch`), beside `'/www\.'` written as `'/'`
  (`regexp_slash_www`), the same strings, as no URL begins with
  `www.`. And query 29's key by `\A` and `\Z`, the anchors of the
  string whatever the flags (`regexp_q29_az`), beside `regexp_q29`,
  the same pattern parsed. The family needs a PostgreSQL built with
  ICU: each case's statements are prepared before the choice of cases,
  so a run of any group reads `und-x-icu`. Guards of a pattern the
  crate `pg-regex` refuses, which the core's function computes in
  every mode: the director `***:`, which says the rest is an advanced
  expression, as it is by default,
  before `[0-9]+` in `regexp_replace` (`guard_refused`) and before
  `[0-9]{3}` in a filter by `~` (`guard_filter_refused`), so that the
  core does the work of the same pattern; no entry of the roadmap takes
  a director. They held `\d+` and `\d{3}` before the crate took
  classes. And guards of flags Tessera leaves to the core's function:
  `gx` in `regexp_replace` (`guard_flags_refused`) and `ix` in
  `regexp_like` (`guard_ci_flags`), `x`, the expanded syntax, changing
  nothing of patterns without a space. A ratio below one is the win.
- **copy** (`copy.sql`): `COPY ... TO` a file, in mode on to a Parquet
  file by `tessera_parquet`, which the family loads by `LOAD`, and in
  mode off by the core's `COPY` of the same rows in the CSV format, or
  the binary one with `CORE_FORMAT=binary`. Tessera is on in both modes,
  so that a pair differs only in the format. Each table is copied by its
  name (`*_table`) and as `COPY (SELECT * FROM t)` (`*_query`): the core
  reads a table without its executor and the module through a query, so
  the two cases of a table tell the executor's cost from the writer's.
  The tables: `bench_narrow`, eight integer columns of 2 M rows, with
  Snappy and uncompressed (`narrow_plain_*`); `bench_wide`, 60 integer
  columns of 250 000 rows; `bench_mixed`, strings and integers with
  NULLs, 500 000 rows; and the family's own `bench_copy_urls`, the URLs
  of the regexp family's table, 200 000 rows, with Snappy and
  uncompressed (`urls_plain_*`); the family's own `bench_copy_codes`, a
  million rows of 10, 1 000 and 100 000 integers in turn and 1 000
  strings, whose dictionaries pay (`codes_table`); and `narrow_half`,
  the half of `bench_narrow`'s rows a filter keeps, which Tessera's
  nodes run. A statement runs through a function, `bench_exec`, so that
  a count of `pg_pmu`, which `EXPLAIN` gives a call of and no utility
  statement, counts it whole: its planning, the reading of the rows, the
  writing of the file and, for Parquet, its syncs. The files are written
  in the data directory, each run over the last; `sizes.txt` holds their
  sizes and `plans.txt` the plans of the queries. One warm-up and five
  repetitions by default (`-v warmups=`, `REPETITIONS`), so that a run
  of both modes stays within five minutes. With workers, `measure copy
  N`, both modes write Parquet: mode on with `N` workers a `Gather`, the
  copy written in parallel, and mode off by the backend alone. The
  cases are then the tables `bench_narrow`, `bench_wide`, `bench_mixed`
  and `bench_copy_urls`, whose rows grow with the data set's scale, so
  that a scale of 8 gives the core's scans of the first three four
  workers and of the last three; and `floor_core`, with Tessera off,
  the family's own `bench_copy_floor`, eight integer columns of 280 000
  rows, about 17 MB, the fewest rows by 40 000 that the core's default
  costs copy in parallel, with one worker, and that Tessera's scan
  keeps serial. `groups.txt` holds the groups of
  rows of each file, more in mode on when the participants wrote them,
  and `plans.txt` the plans of the tables' queries as a copy plans them.
  A ratio below one is the win.
  With `WRITER=duckdb`, pg_duckdb writes mode on's files instead, one
  thread and no workers, so that its counts stand beside the module's:
  the cluster is made and measured by a PostgreSQL that has pg_duckdb
  installed (`PG_CONFIG`), with `EXTRA_PRELOAD=pg_duckdb` in both steps,
  so that the server preloads it after Tessera's modules.
- **anyagg** (`anyagg.sql`): aggregates that `TessAgg` computes through
  the core's transition and final functions over the batches, or folds
  itself: without `GROUP BY`, `max` of text, `sum` and `avg` of int8,
  `sum` and `max` of numeric (`max` of an expression's decimals and of a
  numeric column of 2 M rows), `avg` of float8, `bit_or` over 2 M rows,
  `max` of text over a filter and three aggregates together; with it, 100
  and 50 000 groups of text extremes (their int8 sums reach no result,
  and the planner drops them), 100 groups of numeric extremes (both
  kinds) and of `sum` of smallint, and 100 groups of `sum` and `avg` of
  int8 and of `sum` of numeric, whose results the query reads; and over
  the family's own table `bench_digits` of 1 M rows, `sum` and `avg` of
  int8 values of 19 digits, each beside a twin of 18 digits
  (`g_*_digits19`, `g_*_digits18`): without groups, by 100 groups whose
  keys come in runs of 64 rows (`runs`) and by 100 groups whose keys
  follow one another (`spread`); and `min` and `max` of the types the node
  holds as integers, each beside the twin `g_minmax_int4` over the same
  table (`g_minmax_*`): of a date, a timestamp and an int2 of
  `bench_dates`, `bool_and` and `bool_or` of its boolean, of a time and a
  money of `bench_clock`; by the 1000 groups of the int2
  (`g_group_minmax_*`), the date and the timestamp beside the twin
  `g_group_minmax_ints` over `bench_dates_int`, the same table with
  both as the integers PostgreSQL holds them as; and the twins with
  `DISTINCT` in each extreme (`*_distinct`). A ratio below one is the
  win.
- **anykey** (`anykey.sql`): groupings, `DISTINCT` and `UNION` keyed by
  text and numeric over `bench_mixed`: a text expression of 99 values, a
  text column of 450 000, with aggregates, numeric of 1000 values, and
  `DISTINCT` and `UNION` of text prefixes. Their values get numbers
  through a dictionary by the type's hash and equality. Hash joins of
  `bench_tfact` (2 000 000 rows) with `bench_tdim` (100 000) by text, by
  numeric, by text and an integer, and a semi-join by text: the table
  keeps the 64-bit hashes of the values, and the equality decides each
  pair. A ratio below one is the win.
- **exec** (`exec.sql`): the execution costs of plan item 4.27 (review
  section G), at 11 repetitions: rows a sort (eight columns) and a
  grouping serve one at a time to a window function of the core; ORDER BY
  text whose first nine bytes are the same, under an ICU collation and
  under "C", and an ICU control whose abbreviated keys tell rows apart
  (`bench_prefix`, 1 000 000 rows, made by the family); a join at a
  work_mem of 1 MB whose outer keys are half one key (`bench_skew`, made
  by the family) and a control without the skew; at a work_mem of 4 MB,
  a sort of `bench_sort` whose runs carry its text column, read back by
  a parent, and `bench_mixed` grouped by a text key, whose rows wait on
  disk for their partition; and the planning alone of thirty aggregates
  of expressions (EXPLAIN, unprepared). A ratio below one is the win.
- **oltp**: short prepared-statement queries, `pgbench -S`, where the
  planner hooks and the loaded modules must not slow down queries that
  never use a batch node. Arrives when more than one hook is installed.

## Rules

Wall time is the metric unless counts are asked for (below). The
families `index` and `indexjoin` first run each case once in each mode,
without a trailing `OFFSET`, and stop if the modes return other rows.
To make time trustworthy, every case is
executed five times as a warm-up and then 31 times, each timed with
`clock_timestamp()` around `EXECUTE`; the report gives the minimum, the
median and the 10th and 90th percentiles, and the on/off ratio of the
minimum and of the median. Each statement is prepared twice, once per
mode, because a prepared statement is planned at its first execution and
cached. `jit` is off, autovacuum is off, the tables are warm in
`shared_buffers`. Parallel query is off unless a number of workers per
`Gather` is given; then both modes run with it, and the on plan must show
the batch nodes under the `Gather` with that many workers launched. The machine is idle and the power source is
recorded; nothing is retried or discarded, and a bad run is kept and
explained. The plans of both modes are recorded with `EXPLAIN (ANALYZE,
VERBOSE)`, which the batch nodes' counters need, and checked by eye: the
on plan must contain the batch nodes, the off plan must not.

**Counts instead of times.** With `METRIC=instructions` a reading is the
number of instructions the processor spent on a case's execution, which
[pg_pmu](https://github.com/darthunix/pg_pmu) counts in
`EXPLAIN (ANALYZE, PMU, TIMING off, BUFFERS off)`, parallel workers
included. A planning case reads the instructions of its planning, and its
query then runs once as well. With `METRIC=cycles` a reading is the
processor's cycles of the same execution instead: they see the stalls
on memory and the mispredicted branches that a count of instructions
misses, and move with the machine as a time does. Every kind of reading
is taken by `reading.sql`, which every family that times includes.

- pg_pmu must be installed in the PostgreSQL build. The server preloads it
  only for such a run: `run.sh` puts `shared_preload_libraries` on the
  command line of every start and restart, so a run that times loads
  nothing more. `measure` refuses to count on a server without pg_pmu,
  and to time on one with it, which a caller's restart may leave.
- A count pg_pmu did not print is an error, and so is a system that
  cannot count: `run.sh` then prints the error and pg_pmu's hint, such
  as the setting `kernel.perf_event_paranoid` of Linux.
- Linux counts the user space of the backend and its workers. Once the
  tables are in the buffers, the count of a serial case repeats to the
  instruction, and with parallel workers within a fraction of a percent.
  macOS counts the kernel too: right after a restart its counts move by
  up to a few percent, and with parallel workers by several percent, so
  there it counts serial cases of a settled server.
- After the five warm-ups, three runs are enough: `REPETITIONS` is 3 by
  default.
- Counts tell whether a change made the work larger, not whether it made
  it slower. Stalls on memory, SIMD and the I/O of a spill are seen by
  time only.
- Each count also records, from the same EXPLAIN, the kB its plan's
  nodes report written to disk (`Disk Usage`, which the batch nodes and
  the core's hash aggregate print, the core's sort and hash join do
  not) and the shape of its plan: the type of each node, or the batch
  node's name, with its strategy, partial mode, join type and planned
  workers, the relation it scans and the index it uses. A spill's
  change is read by the pair: the instructions of its work and the
  volume it writes. With parallel workers the volume moves from run to
  run, as the rows reach the workers in another way. A comparison of
  two revisions by counts holds only where their plans have one shape,
  since the count of rows per node costs a row-wise node more than a
  batch node.
- A ratio of Tessera on to off means nothing by counts. EXPLAIN ANALYZE
  counts the rows of every node, which the core pays a row and the batch
  nodes a batch.
- The calibrations (`scancost`, `joincost`, `lookupcost`) take times of
  their own and refuse to count.

## Running

From the repository root, with the modules installed into the PostgreSQL
of `pg_config` (`make install`):

```sh
bench/pg/run.sh setup          # temporary cluster on port 5433 with data
bench/pg/run.sh measure tax    # one family; writes target/bench-runs/pg-tax-<id>/
bench/pg/run.sh measure win 2  # the same with two parallel workers per Gather
                               # in both modes; writes pg-win-w2-<id>/
CASES='^ix_' REPETITIONS=11 bench/pg/run.sh measure index
                               # only the cases the pattern matches, 11 runs each
bench/pg/run.sh stop           # stop and delete the cluster
SHARED_BUFFERS=4GB bench/pg/run.sh setup 10   # ten times the rows, larger buffers
METRIC=instructions bench/pg/run.sh measure tax
                               # counts of instructions instead of times
```

`CASES`, a regular expression of case names, times only the cases it
matches (most families write the plans of those alone), and
`REPETITIONS` the runs of each case in each mode, 31 by default: a
development A/B times
the cases a change touches, fewer times, so that a run takes minutes at
most. `PGOPTIONS` passes on to the family's session, so that
`PGOPTIONS='-c statement_timeout=30s'` bounds every statement of a run,
the warm-ups and the plans included; `run.sh` adds
`client_connection_check_interval` where the server has it, so that a
query whose `psql` was stopped ends within a second.
[`cargo ab measure`](../../tools/tessera-ab/README.md) runs such an
A/B of two revisions, installing each in turn and comparing every case
with the control without Tessera. `PG_CONFIG` selects the PostgreSQL build; `PGPORT` the port. The cluster's
`postgresql.conf` preloads `tessera, tessera_nodes, tessera_kernels`
into the postmaster (`shared_preload_libraries`, so that
parallel workers do not load them again in every query) and sets
`shared_buffers` to `SHARED_BUFFERS`, 2GB by default; `measure` restarts
the server before it runs, so that the modules installed last are the ones
measured (unless `BENCH_RESTARTED` says its caller did, as `cargo ab` does
with `run.sh restart`), and every case's warm-up runs bring its tables back into
the buffers. Every start and restart puts the server on `PGPORT`, and
`measure` stops unless the server it reaches there reports the cluster's
data directory. `setup` takes a multiplier of the base row counts (2 M
narrow, 250 k wide, 500 k mixed, 100 k dimension, 2 M fact, 100 k with
duplicate keys), stored in the table `bench_scale`; the win and join
families multiply their selection constants and key ranges by it, so
that every case keeps its selectivity, while the tax family's LIMIT
constants are the cases themselves and it runs at the base size only.

**A server that runs already.** `ATTACH=<port>` works on the server that
runs on that port, such as a cluster of Greengage, with the build it was
made from: `setup` loads the data set into the database `tessera_bench`
there, which it marks as its own by a comment; `setup` and `measure`
refuse a database another made. `measure` neither restarts the server
nor checks its data directory, but refuses a server that does not
preload Tessera's three modules, that runs another build than
`PG_CONFIG`'s, or one of whose processes, on Greengage the segments too,
started before Tessera was installed; `restart` and `stop` refuse, and
`PGSERVICE` and `PGHOSTADDR` are ignored. The caller installs Tessera
into the server's build and restarts it, and sets the server's memory
itself. The data set's setup leaves out the statistics on expressions on
a server before PostgreSQL 14, and on Greengage spreads the tables of
the index families by their key, which keeps their rows' order only
roughly but for `bench_four`'s, put back in its key's order, and adds
the append-optimized tables of the family `index`. On Greengage both
modes plan with GPORCA unless `PGOPTIONS` sets `optimizer = off`, and
Greengage's `enable_nestloop = off` leaves PostgreSQL's planner no index
nested loop unless it is set on.

```sh
export PG_CONFIG=<greengage>/bin/pg_config
ATTACH=7400 bench/pg/run.sh setup
PGOPTIONS='-c optimizer=off' ATTACH=7400 bench/pg/run.sh measure indexjoin
```

## Results

Each measurement gets a directory under `target/bench-runs/` (ignored by
git) with `protocol.md` (this file's rules at the time), `source/` (the SQL
that ran), `source.txt` (the revision, the metric, the number of
workers, the server's version, the port of `ATTACH`, `PGOPTIONS`,
`CASES`, the libraries the server preloads, the data multiplier and
`shared_buffers`, the working tree's status and the hashes of the
installed libraries and `postgres`),
`power.txt`,
`timings.csv` (every reading; with counts also its disk and plan shape),
`summary.txt` (the table) and `plans.txt`. On Greengage the disk and
the plan shape of a count stay empty in `timings.csv`.
Write `comparison.md` by hand: what was measured, the table with ratios,
observations, and what the numbers mean for the tolerance of the family;
the tolerance itself is set from data, never in advance.
