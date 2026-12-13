# Design

## Context

See proposal.md for why. The facts the design rests on:

- **The module.** `tessera_parquet` holds a foreign data wrapper, whose
  scan the batch source `TessParquetScan` takes with Tessera on, and a
  hook of utility statements that takes `COPY ... (FORMAT parquet)`.
  The serial copy plans its query, runs it into a receiver of rows that
  encodes them into a temporary file beside the target, and renames the
  file over the target at the end. A copy in parallel puts the module's
  node `TessParquetWrite` under the core's `Gather`. The reading and
  writing of the format is Rust (`tessera-parquet`, `datum-arrow`),
  which knows nothing of PostgreSQL.
- **The build on Greengage.** Compiled against Greengage 7 with the
  family's flags, the module's C code fails in some 70 places. About
  half are interfaces PostgreSQL 13 to 18 added: `PG_FINALLY`, external
  file descriptors, `ExplainPropertyUInteger`, `strtou64`, `pg_prng`,
  `errorConflictingDefElem`, the analysis of a query with fixed
  parameters, the range table's permissions, the arguments of
  `create_foreignscan_path`, and PostgreSQL 17's resource owners. The
  rest, on macOS only, are `uint64`, which PostgreSQL 12 declares
  `unsigned long`, passed where the Rust headers take `uint64_t`,
  `unsigned long long`.
- **Greengage's placement of a foreign table.** The core strips the
  options `mpp_execute` and `num_segments` before it calls a wrapper's
  validator (`commands/foreigncmds.c`), keeps the placement in the
  table's `exec_location`, and gives the wrapper's path its **locus**,
  the spread of its rows over the segments, by it
  (`create_foreignscan_path` in `optimizer/util/pathnode.c`): the
  coordinator for `coordinator`, every segment for `all segments`, and,
  for `any`, a locus that lets every segment read the whole table.
- **Greengage's `COPY ... ON SEGMENT`.** The option `on_segment` (`ON
  SEGMENT` in the old syntax, `on_segment` in parentheses) makes each
  segment write its own file, its path's `<SEGID>` replaced by the
  segment's number and `<SEG_DATA_DIR>` by its data directory
  (`commands/copy.c`). For a query, the core marks the query as a
  copy's, and its planner then runs the plan's top slice on every
  segment, with no Motion to the coordinator and no dispatch to one
  segment (`cdb/cdbllize.c`); each segment's executor writes the rows
  through the core's receiver of a copy (`executor/execMain.c`), and
  the coordinator sums the segments' counts.
- **What the core writes where.** A probe on a cluster of three
  segments, `COPY ... ON SEGMENT` with `FORMAT csv`, found:
  - a distributed table, or a query over it: each segment its rows;
  - a query that names one value of the key: every segment writes a
    file, two of them empty;
  - a replicated table, and a function's rows: every segment writes all
    the rows;
  - an aggregate without groups: one segment writes the total, the
    others a row of zero;
  - a query with `LIMIT`: one segment writes the rows, the others empty
    files;
  - without `on_segment`, `<SEGID>` stays in the file's name as it is
    written.

## Goals / Non-Goals

**Goals:**

- The module and its suites on Greengage with no copy of its code: the
  differences of PostgreSQL 12 in the seam of cores, the differences of
  the family under `TESS_MPP`.
- Greengage's convention of a segment's files, unchanged, so that one
  path serves the core's `COPY`, `file_fdw`, the module's `COPY` and
  its wrapper.
- No Motion, and no choice of where rows go, of the module's own.

**Non-Goals:**

- A list of files shared by the segments and split among them; GPORCA's
  plans, which the roadmap's `greengage-gporca` takes; the module's
  counters on the segments in `EXPLAIN ANALYZE`, which
  `greengage-segment-counters` takes; a measurement of speed, since no
  path of reading or writing changes.

## Decisions

### The build: PostgreSQL 12 in the seam of cores

The `Makefile` builds `parquet` on the family too, and
`parquet/Makefile` takes the family's flags from `host.mk`, as the other
modules do. Each interface that PostgreSQL 12 lacks gets its form of
PostgreSQL 12 in `compat.h` or a header of `include/compat`, under the
release that added it, not under `TESS_MPP`: PostgreSQL 12 lacks them,
not Greengage. Four need more than a name:

- **Resource owners.** From PostgreSQL 17 the module has the resource
  owner remember each temporary file of a copy, and forget it once the
  file is renamed; an error releases the owner, which removes the file.
  Before 17 `compat.h` gives the same calls a form of the runtime's
  (`runtime/resowner.c`): a list of the module's resources and one
  callback of resource release (`RegisterResourceReleaseCallback`),
  which the core calls with each owner it releases as the current one,
  and which releases that owner's resources. The module's code stays
  that of 17.
- **The hook of utility statements.** Before 14 it takes no
  `read_only_tree`, and before 13 a buffer for the command's tag in
  place of its completion: the module copies the statement always
  there, and writes the tag.
- **Widths of integers.** The module's 64-bit integers are declared
  `uint64_t`, as its Rust headers declare them; on macOS PostgreSQL 12
  declares `uint64` `unsigned long`, `uint64_t` being `unsigned long
  long`. The values that cross Tessera's own C API, a batch's mask and
  the shared counters, keep its `uint64`. From 17 the two are one type.
- **Headers of text.** The reader writes the header of each text value
  it gives, in the layout of the core: Greengage writes varlena headers
  in network byte order, as the kernels read them with their feature
  `network-varlena`. The reader takes a feature of that name too and
  writes the headers itself, as before, since it links the kernels for
  the pattern of `LIKE` alone; `rust.mk` builds it beside the kernels,
  with their features.

Refused: a module of its own for the family, a second copy of 6000
lines; leaving `COPY` out on the family, which would leave a cluster no
way to write the format.

### Where a table is read

The wrapper reads the placement from the table (`GetForeignTable`), as
`file_fdw` does, since its validator never sees `mpp_execute`. With
`coordinator` it does what it does on PostgreSQL. With `all segments`
the core's path already has the locus of every segment, and the
source's path, a copy of the wrapper's, keeps it. `any` is refused when
the table is planned, `22023`: its locus lets every segment read the
whole table, so a join would read each file's rows once a segment, or,
where the hosts see different files, give rows that differ silently.

Refused: splitting one shared list of files among the segments. Each
segment would expand the patterns alone, so a file added meanwhile
could be read twice or never; it needs one list made on the coordinator
and shipped with the plan, and a file given whole to one segment, which
the wrapper's design refuses for its parallel scan. It is a change of
its own.

### The tokens of a path

On a table read on every segment, each item names one file of each
segment. A segment replaces `<SEGID>` by its number, then puts its
data directory in place of a leading `<SEG_DATA_DIR>`, so that the
directory's characters stay as they are; it expands no pattern. The
tokens are the core's own, so that one path serves the core's `COPY`
and `file_fdw` as well; a table on the coordinator, like the core's
`COPY` without `on_segment`, takes them as written.

```
item        /data/t_<SEGID>.parquet    <SEG_DATA_DIR>/t_<SEGID>.parquet
segment 1   /data/t_1.parquet          <its data directory>/t_1.parquet
segment 11  /data/t_11.parquet         <its data directory>/t_11.parquet
```

The rules of an item, checked on the coordinator when the table is
planned, keep its paths apart where the segments share one host or
one store. An item holds `<SEGID>`, no character of a pattern (`*`,
`?`, `[`, `\`), no part `.` or `..`, and `<SEG_DATA_DIR>` only as its
first directory. With no pattern an item is a fixed text around the
segment's number, so two segments' paths of it differ. Two items that
name one file, or a link, are the owner's to avoid, as they are on
PostgreSQL. The rules are the module's: the core asks only for
`<SEGID>`. Since an item is one file, a copy that adds files to a
table adds its items by `ALTER FOREIGN TABLE ... OPTIONS (SET files
...)`, and its rows appear on every segment at once. A missing file
raises `58P01` with its path, as a pattern that matches no file does on
PostgreSQL.

The validator, which does not know the placement, takes an item that
begins with `<SEG_DATA_DIR>/` as absolute; on the coordinator such an
item is refused when planned, `22023`, since it is relative there.

Refused:

- **Patterns on the segments, kept apart by a rule around `<SEGID>`**,
  such as no pattern before it and neither a pattern nor a digit right
  after it. Such a rule is easy to get wrong: through `\`,
  `t_<SEGID>\1*` let segments 1 and 11 both match `t_111`, and the rule
  refused the plain `t_<SEGID>1.parquet`. Each segment would also
  expand its patterns alone, so a file added meanwhile could be read on
  one segment and not on another. A later change can allow patterns in
  the directories below the one that holds `<SEGID>`, without breaking
  a table.
- **Items taken literally**, `*` as a character of a name: one option
  would then mean two things by the table's placement.
- **Tokens of the module's own**, which would split one path into two
  dialects.
- **Reading a missing file as a segment of no rows**, which would show
  a lost disk as fewer rows.
- **Replacing the tokens on the coordinator**, which knows neither the
  segments' data directories nor their files.

### Planning without the files

On the coordinator a table on every segment keeps its items and opens
no file. Its rows are the core's: those `ANALYZE` stored, and before
the first `ANALYZE` the core's guess of a table it cannot see, a
thousand pages of rows of the table's width. The core counts a
relation's rows on all its segments and a path's on one, so the
wrapper's path and the source's take a segment's share of the rows and
of the costs, as the core's scans of its tables do. The bytes the
costs count, which only the files know, are taken as the rows times
the columns' widths. The plan carries the items and a mark that every
segment reads them; each segment's scan finds its files when it
begins. The coordinator initializes the nodes of every slice of a
plan, and begins no scan of such a table. `EXPLAIN` shows the items,
`Parquet Paths`.

A scan begins only where its table is read: a table of every segment
on a segment, a table of the coordinator on the coordinator. The core
can place a scan elsewhere: its plan of a copy on every segment runs
the whole query there, a coordinator table too. Such a scan raises
`0A000`, rather than read the coordinator's files on every segment, or
on none. A segment past the server's `num_segments`, which the core
gives no part of the table, reads no file: the core still runs the
plan there. A backend in utility mode, alone with its own number, `-1`
on the coordinator, reads the files of that number, as the core's
`COPY` there names its file.

`ANALYZE` on the coordinator hands the sampling to the core's
`gp_acquire_sample_rows_func`, which runs the module's sampler on each
segment over its own files and merges the samples and the counts, as
for a distributed table.

Refused: asking the segments for their files' footers at every
planning, which would give exact rows at the cost of a dispatch in
every plan; a sample of each segment in proportion to its rows, which
costs a second dispatch, where the core samples its own tables in
equal shares.

### COPY on every segment: the module's node on the core's plan

With `on_segment` the hook checks the rights and `<SEGID>` on the
coordinator, then plans the query as the core plans its own
`COPY ... ON SEGMENT`: it marks the query as a copy's, so the planner
runs the top slice on every segment, with no Motion to the coordinator
and no dispatch to one segment. On top of the finished plan it puts
`TessParquetWrite`, in the top slice, in place of the core's receiver
of a copy. On each segment the node replaces the tokens, checks its
path, writes its input's rows into a temporary file through the writer
of the serial copy, renames the file over the target when its input
ends, and adds its rows to the executor's count. `COPY table_name`
becomes the query of its columns, as it does on PostgreSQL. Each
segment's file holds what the core's would, in the cases of the probe
too: the core's planner places every row.

The coordinator learns a segment's rows from the segment's reply to
the dispatched plan. It sums the counts those replies name, as for the
core's copy and for an insert. A segment runs the plan in a portal
whose tag names the role of the command, `MPPEXEC SELECT`, and its
reply names a count only when the tag is `SELECT`: the core gets its
counts by a different run of the portal, which also puts its own
receiver of a copy in place. So the node, once it has written its
file, sets the tag of the segment's active portal to `SELECT`, and the
reply names its rows. This happens only in a segment's process, and
only to the portal that runs the node's plan: a function that copies on
a segment runs its plan in no portal of its own. A backend in utility
mode, alone, writes its file as a segment and keeps its tag.

The hook takes the shapes the core's planner places as it places a
query that only reads. A query that changes rows, or whose `WITH`
query does, is refused, `0A000`: the core gathers the rows of a change
to the coordinator, which would write one file numbered `-1`, and
counts the change of a `WITH` query apart from the rows written. The
option is taken by its presence, and `COPY table_name` copies a
partitioned table with its partitions and refuses a materialized view,
as Greengage's `COPY` does. A path holds no comma and no space at its
end, so that it is one item of `files` as written.

```
coordinator                      each segment
-----------                      ------------
COPY ... (FORMAT parquet,        TessParquetWrite      top slice
          on_segment)              └ the core's plan,
  check rights, <SEGID>              its Motions as they are
  plan as the core's copy
  put the node on top     ───►   write t_<n>.parquet.tmp,
  sum the counts          ◄───   rename, count the rows
```

Each file is replaced whole, but the set is not: a segment that fails
after another renamed its file leaves both a new file and an old one.
`docs/greengage.md` says so, and shows the way to switch a set at once:
copy to a new directory, then `ALTER FOREIGN TABLE ... OPTIONS (SET
files ...)`.

Refused:

- **The node under the top `Gather Motion`, its counts sent up through
  it.** It changes the Motion's target list and its keys of merge,
  which the rule "No Motion of Tessera's own" forbids, and it writes
  differently from the core where the core gathers the rows to one
  segment or reads them on each.
- **The core's receiver of a copy** (`copyIntoClause`): it writes the
  core's text formats only. Set beside the node, to get the counts by
  the core's run of the portal, it still opens and empties the target
  on each segment before the node writes.
- **A plan marked as holding a modifying CTE**, which also gets that
  run: the executor then takes a command id and keeps the triggers on
  every segment, and a transaction that only reads refuses the copy.
- **Reading the segments' replies on the coordinator** before the
  executor frees them: it needs the dispatcher's own structures and
  still finds no count in the replies.
- **Refusing the shapes where the core writes the same rows on every
  segment**, a replicated table or a function: the module writes what
  the core writes, and a user who copies such a table on every segment
  gets the core's answer.
- **Renaming the set once every segment wrote**, by a second dispatch:
  it narrows the window in which a failure leaves a mixed set, but
  needs names without the process's number and cleanup across
  processes. It becomes an entry of the roadmap.
- **Fragments written in parallel and merged**: the segments already
  write in parallel, each its own file.
- **Reading a table of the coordinator on every segment**, as the
  core's plan of a copy asks: each segment would read the whole table,
  and a file named `-1` or a host without it would answer differently
  on each.
- **A copy of a query that changes rows**, its rows written on the
  coordinator as the core does: one file numbered `-1` would be the
  only file of a set named for the segments.

### Tests

A new suite of the family, `parquet`, in its schedule, as superuser, on
the demo cluster, whose three segments share one host. It writes its
files with the module's own `COPY`, into a directory of the build, and
reads them back on the coordinator and on every segment. Greengage's
psql has no `\getenv`, so the suite's SQL comes from
`test/greengage/input/parquet.source`, into which pg_regress writes that
directory. The cases of the probe compare each segment's Parquet file
with the file the core's `COPY` writes in CSV for the same statement.
The refusals show their codes, and the reads under GPORCA trace a fall
back to the core's planner. The PostgreSQL suites stay as they are and
pass: on PostgreSQL the module changes in the names the seam of cores
gives, in the serial copy's receiver, which the node shares, and in one
walk of a plan for its largest node id.

### Measurement

None. The reading and writing of files is the code PostgreSQL runs; on
the coordinator it runs as on PostgreSQL, and on a segment over that
segment's files.

## Risks / Trade-offs

- [The tag of a segment's portal] The count reaches the coordinator
  through a tag the core reads in its own run of a portal. A core that
  reads the count apart from that tag reports `COPY 0` while the files
  are whole. → The suite checks the count of every copy on every
  segment.

- [A mirror takes over a segment] Its files are not in the write-ahead
  log, so after the takeover that segment's scan raises `58P01` unless
  both hosts see the path. → `docs/greengage.md` says so; the suites
  run without mirrors.
- [The cluster grows] New segments find no files and raise `58P01`
  until the copy runs again or the server's `num_segments` keeps the
  old count; a smaller `num_segments` than the copy's leaves some files
  unread, as for `file_fdw`. → `docs/greengage.md` says so.
- [Estimates before `ANALYZE`] The planner's rows are a guess until the
  first `ANALYZE`, so the core may choose its Motions on it. →
  `docs/parquet.md` asks for `ANALYZE` after the files change.
- [A mixed set of files after a failure] → the documented switch to a
  new directory; the roadmap's entry for one replacement of a set.
- [An item is one file of each segment] A table of many files a
  segment lists them item by item, and a copy that adds files adds
  items. → `docs/greengage.md` shows the copy and the `ALTER` that
  adds its files.
- [The marked query is not what the core plans for its copy] The mark
  is the core's field, and the suite compares the files of every shape
  of the probe with the core's.
