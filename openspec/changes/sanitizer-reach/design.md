## Context

See proposal.md, "Why", for the motivation. This section gives the
state of the checks that shapes the design.

- The job `sanitizers` of `ci.yml` builds PostgreSQL by
  `build-postgres.sh` in the flavour `asan` (the memory contexts'
  annotations made ASan's poisoning) and `asan-every-chunk` (a
  `malloc()` block for each chunk of an AllocSet), the Rust libraries
  with `RUST_SANITIZER=address`, and runs the suites: the first run
  judged by their output and the server's log, the second, whose count
  of memory changes what spills, by the log alone. The nightly random
  queries run over `asan-every-chunk`. A job runs the Rust tests of the
  workspace under ASan.
- Nothing measures what those runs execute. `test/sql/coverage.sql`
  measures something else: the level at which an expression runs.
- `.github/scripts/check-entry-points.sh` lists the entry points of the
  Rust libraries against `.github/entry-points.txt`, each with a class;
  223 lines, 144 of them not of the class `constant`.
- The C of the nodes, the runtime and the reader holds 69 resets or
  deletes of memory contexts, 15 in `parquet/scan.c` and 14 in
  `nodes/hashjoin_spill.c`; about 530 calls raise an error, and 11
  places hold a `PG_TRY` or a callback of resources.
- Injection points exist in the spill (`tessera-spill-header`,
  `tessera-spill-body`) and in the reader of Parquet files; test
  modules (`test/tessera_spill_test.c`) arm them, and the builds of CI
  have `--enable-injection-points`.

## Goals / Non-Goals

Goals:

- Say, for each dangerous site, whether a run under the sanitizers
  reached it, and fail CI when a site falls out of reach unseen.
- Show, by faults made on purpose, that a run that reaches a site
  reports the fault there.
- Reach the paths the suites reach rarely: spills everywhere, workers,
  caches dropped, errors in the middle of a batch.

Non-goals:

- A percentage of lines as a goal or a gate.
- Reads of bytes nothing wrote, races, and the coverage of PostgreSQL's
  own code.

## Decisions

### Measure the runs that the sanitizers judge

Coverage is taken in the builds of the sanitizers' runs, not in a build
of its own: the second run spills where the first does not, and a site
reached only without ASan is not a site the sanitizers saw. The C of
Tessera alone is measured, by gcov (`--coverage` through `PG_CFLAGS` and
the link of the modules): PostgreSQL's own code is not this change's,
and instrumenting it would cost every run. GCC writes a process's counts
when it exits and merges the counts of processes under a lock, so the
backends, the workers and the postmaster all count, if the cluster is
stopped in the fast mode; a process ASan stops writes nothing, which
matters only for a run that failed anyway.

The Rust is measured by `-Cinstrument-coverage` beside
`-Zsanitizer=address`, merged by the `llvm-profdata` of the pinned
nightly. A static library of Rust does not carry the profiler's
runtime, so each module links the toolchain's own,
`libprofiler_builtins-*.rlib`, an archive the linker takes as it is,
ahead of any other: a profiler's runtime of another LLVM reads the
counts of this one wrong. The processes write into a pool of four files
for each module (`LLVM_PROFILE_FILE=…/%4m.profraw`), merged under a
lock; a file for each process wrote 655 MB over two suites.

The local pilot of 2026-12-05, on macOS arm64 against the flavour
`asan`, the suites `parallel` and `spill`, with no report:

- the Rust alone: 45.6 % of the lines of Tessera's crates reached;
- a scan with `parallel_leader_participation = off`: the files of the
  two workers hold the counts of the filter's kernel
  (`tessera-kernels/src/int/filter.rs`), the leader's do not, so a
  worker's counts are written when it exits;
- the C by gcov and the Rust together: Apple clang's `--coverage` links
  Apple's profiler's runtime, which, alone, crashed each process at its
  exit on the counts of Rust; with Rust's runtime first both wrote,
  60 files of gcov and the pool of Rust.

On Linux the C is GCC's, whose gcov runtime is `libgcov` and shares no
symbol with Rust's; the job's first run is the check of that (task
2.2). Should the two not work together in a module, the Rust is
measured by a build of its own without ASan over the same suites in the
same flavour: Rust's branches do not depend on ASan, and the build's
memory accounting is PostgreSQL's, which the flavour sets.

The switches are PGXS's `PG_CFLAGS=--coverage` for the C and
`RUST_COVERAGE=1` of `rust.mk` for the Rust, which links the runtime
into each module; `.github/scripts/coverage-report.sh` writes a file of
lcov for each, the lines and functions reached, and their HTML. The two
runs on x86-64 and the nightly queries are measured; the run on
AArch64 is not, since its C is clang's, whose gcov the report does not
read, and what it adds, the kernels' NEON code, is no site of this
change. The reports of the runs are joined by the list of sites (task
3.1).

### A site is named by its function, not its line

A site's name is its file, its function and its ordinal among the
sites of its kind in that function, as the script finds them. Lines
move with every edit above them; a function's sites move only when it
changes, which is when its reach should be looked at again.

### A ratchet, not a threshold

The script writes every site with whether a run reached it. The file of
unreached sites, each with its reason, is the gate: a site unreached and
not listed fails the job, and so does a listed site that a run reached,
whose line must go. A threshold would let one new reach pay for one new
loss; the list does not.

### The kinds of sites

- **Entry points**: each line of `entry-points.txt` but the class
  `constant`, 144 today, reached when its function ran, by the count
  of the function in the Rust's report: a macro makes some of them,
  whose names no line holds whole.
- **Slices from a pointer**: each call of `from_raw_parts` or
  `from_raw_parts_mut` in the crates' code, 70 today, the tests, the
  loom model and the writer of Parquet's test files aside, reached when
  its line ran. A reference made by `&*` from a pointer is not one:
  four lines, each reached by the code around it.
- **Resets**: each call that resets or deletes a memory context in
  `nodes/`, `runtime/` and `parquet/`, 69 today, reached when its line
  ran.
- **Errors in a batch**: each node's boundary of a batch, where the
  injection point of this change stands, reached when the suite of
  errors raised an error there; the suite's expected output names
  them, so this kind needs no coverage.

The two measured runs of CI reached together, on 2026-12-05, 140 of
the 144 entry points, the 69 resets and 57 of the 70 slices. The 17
left are listed with their reasons, in three families: the four entry
points that pack and unpack a spill's chunks, which the spill set does
inside relspill, so that no C calls them, and their eight slices; the
records of `tess_table_spill_evict`, which only a test calls, and with
none, as the nodes evict through `tess_table_spill_evictions`; and four
slices of relhash's owned table and of the table's methods `mark` and
`scan_unmarked`, which serve the crate's tests, as Tessera calls the
free functions over its own chunks. A job of CI after the two runs
takes their reports and runs the check; the nightly queries reach
fewer: 120 entry points, 63 resets and 53 slices.

### The past faults as patches

Each fault is a patch under `.github/sanitizer-faults/`, with the
suite that must catch it and the kind of report expected in its
header. A patch makes the fault again at the code of today, not at its
commit: it is written against `main`, and when a later change makes it
stop applying the job fails, and the patch is refreshed with that
change. The job runs at night: each patch costs a build of Tessera and
one suite.

Two of the three faults cannot come back as they were. Made again,
a5f5ac6e's expanded value in a spilled row fails the reader's check of
a value read back ("runs past its chunk of values") before any read of
memory, and 24222429's key of text no longer goes to disk as a word:
a hashed key goes as its hash. Their class, a value by reference kept
past the batch that holds it, is tried where the code still allows it:
the grouping's dictionary of keys keeps a key of text as its pointer,
and `agg` reports the read after the batch's reset. 6abe638c comes
back where it was found, the parallel stack of a set operation added
in the middle of the walk, in `union_parallel`. The read past a value
in `datum_bytes` is reported in `join`. Each was tried locally on
2026-12-05, each report a use-after-poison.

### Stress runs judged by their reports

The stress settings go in a `--temp-config` of pg_regress. They change
plans and the counts of spills, so the runs are judged as the second run
of CI is, by the sanitizers' reports and pg_regress's last line
(`suites-by-reports.sh`, which that run now calls too). A suite that
sets `work_mem` itself keeps its own value; the setting reaches the
rest.

Locally on 2026-12-05, under `asan` with use after return reported, on
macOS arm64: all the suites under `work_mem` of 64 kB in 374 seconds,
12 of them with other output, and under `debug_parallel_query=regress`
in 557, 13 with other output, neither with a report. Under
`debug_discard_caches=1` the suites under ten seconds without it took
from one second to four minutes (`filter` 252 seconds, `coverage` 156),
about eleven minutes the 37 measured, with no report; `expr`, whose
loop over expressions up to 2000 levels deep had not ended after four
minutes, is left out.

### An injection point at the boundary of a batch

Every node with children takes its child's batches through
`tess_input_next`, and every node hands its own out through
`tess_output_publish`, so one injection point, `tessera-batch`, in
both, stands at every boundary of every plan, from either side: in the
pull, once the parent is done with the last batch and before the child
gives the next; in the publish, once a node has made its next batch
and before its parent, of Tessera or of the core, takes it. The second
reaches a node's output after its input is done, as a sort's or a
spilled grouping's, and the root's output to the core. The hash join
serves its rows to a parent of the core without publishing them, so
the point stands at each of those rounds too, which its spilled
partitions and unmatched inner rows give after both children are done.
The point's argument names the place, `pull`, `publish` or `rows`, and
the suite tells at which places a query failed. The children
hold their state, the spill its files and Rust its tables when it
fires. The callback, in the test module of interrupts, counts the
passes of its process, or of every process for a plan with workers,
and raises an error at the Nth. The suite `batch_errors` runs each of
its queries in a loop of N from 1, each step in a subtransaction, until
the query ends with no pass left to fail, and gives the count of passes
that failed and
whether the run that ended gave the rows of a run with no error; the
next query runs in the same session, so a resource left behind is
found by the next. A cancel, which `interrupt_loops` already marks at
the turns of loops through `tessera-loop`, is not repeated here.

The queries: a filter over a scan; a grouping in memory and one that
spills; a join whose table spills, with text on both sides, under a
grouping of Tessera, and an inner and a full join that spill under a
parent of the core, which takes their rows; a sort whose runs go to
disk and a limit over it; the branches of a union; and in workers, a
grouping and a join over a shared table. Each pass of each failed in
turn, locally on 2026-12-05, under both flavours of the sanitizers,
with no report: the suite in 74 seconds under `asan` and 141 under
`asan-every-chunk`. The sort that spills failed at 992 passes, 652 of
them in its output after its input is done, which the point in the
publish alone reaches. The expected output tells, for each query in
one process, at which places of the point its passes failed: a change
that loses one shows there.

### The runner counts what ran

`tessera-crosscheck` reads the plan of each query it runs with Tessera
on through `EXPLAIN (ANALYZE, FORMAT JSON)`, and counts each node of
Tessera by its name, and again when it spilled (its Disk Usage shown),
ran in workers (below a Gather that launched any) or was rescanned (more
loops than the processes that ran it). A node of no loop never ran and
counts for nothing, though the nodes below it may have, as below a send
when no worker launched; a query whose Tessera mode gave no rows counts
only whether its plan has a node of Tessera, from `EXPLAIN` without
`ANALYZE`. The analysis runs the query once more, so a night under its
time limit draws fewer queries, and a crash in it is a finding, as one
of the query's run with Tessera, shrunk with the analysis. A list in the
tool names the combinations a night must reach; with `--reach`, which
the nightly run against the core passes, a night that misses one fails,
after its last query.

The list holds what 3000 queries of seed 20261205 ran eight times or
more: every node the queries ran, each in workers where it ran there,
and the grouping, the join and the sort spilled. A rescan is not in
it: the queries rescanned the scans, the filters, the gather and the
send two to six times each, the grouping, the join and the sort never;
the suites keep rescans. The weights the generator draws by are fixed,
not raised within a seed by what it drew so far, as the proposal had
it: a fixed weight keeps a seed's queries a function of the seed alone,
and two raised by the counts sufficed. `work_mem` of 64 kB is drawn half
the time, not a third, and UNION three times as often as each other set
operation, since it takes Tessera's Append most often: of 3000 queries,
the grouping spilled in 35 against 17, the sort in 36 against 22, and
Tessera's Append was in the plans of 24 against 9, and ran in 12 of
them. Seeds 20261206 and 20261207 then reached the list too, the fewest
a node packing in workers, 12 and 5 times, and Append, 6 and 13.

## Risks / Trade-offs

- The patches of past faults rot with the code they break; each refresh
  is work that falls on the change that broke it.
- A run with `debug_discard_caches=1` is slow; only a part of the suites
  takes it, chosen by their time.
- The injection point adds a call at each batch's boundary in builds
  with injection points, which CI's builds of release do not have.

## Steps

The work goes in the order of the tasks: the measurement first, since
its numbers decide what the list of unreached sites holds; then the
gate; then the faults tried; then the runs that raise the reach.

## Files

- `rust.mk`: `RUST_COVERAGE`; `.github/scripts/coverage-report.sh`.
- `.github/scripts/sanitizer-sites.sh`, `.github/sanitizer-sites.txt`
  (the unreached sites and their reasons).
- `.github/sanitizer-faults/*.patch`.
- `.github/workflows/ci.yml`, `nightly.yml`.
- `runtime/input.c`, `runtime/output.c` and `nodes/hashjoin.c` (the
  injection point),
  `docs/runtime.md`,
  `test/tessera_interrupt_test.c` (its callback),
  `test/sql/batch_errors.sql` and its expected output.
- `tools/tessera-crosscheck/src`.

## Tests

- A call made only in a worker shows in the report (done for the Rust
  in the local pilot; the C and Linux in the job's).
- The script's lists over a tree with a site added and one removed.
- Each patch of a past fault caught by its suite, and the suite clean
  without it.
- The suite of errors, its expected output naming each node.
- The runner's counts over a seed whose plans are known.
