## Context

The proposal says why. This is the reading of a group of rows as the
code stands, in the terms of `openspec/specs/parquet-fdw/design.md`:

- A **group of rows** is a part of a Parquet file with a chunk of each
  column. A **window** is 1024 rows of a group. A **selection** is a
  bit for each row of the group, set for the rows a query reads.
- The scan (`parquet/scan.c`) takes the groups in turn, or from a
  counter in shared memory in a parallel plan. When a group starts, its
  memory context is reset; every object of the reader made for it is
  freed by a callback of that context.
- The node (`parquet/node.c`) first rules the group out by the
  footer's statistics, then by the dictionaries, with
  `tess_parquet_group_ruled_out`, a clause and a round a call. It then
  checks its clauses a column at a time over the group: each column
  through a reader of its own (`parquet_scan_pass_reader`), a window a
  call of `tess_parquet_read`, each clause by
  `tess_parquet_window_test`. It chooses for each later column between
  a reader of every row and a reader of the rows left, by a threshold
  of 32 rows a run. The outcome is the selection, which the node keeps
  in the group's memory and each reader made after it copies.
- The node then cuts batches of up to 64 selected rows of one window.
  For a column a consumer asks, it calls `tess_parquet_read` for the
  window where the column's reader does not hold the rows, keeps the
  rows held and whether they are the window's selection, turns the
  batch's rows into places among them, and calls
  `tess_parquet_values`, the pair `tess_parquet_text_size` and
  `tess_parquet_text`, or `tess_parquet_bytes`, into arrays of the
  window kept once a scan, which it copies into the batch's.
- The wrapper's rows (`scan.c`) read every row of each window and make
  every column the query reads; `ANALYZE` (`analyze.c`) gives the scan
  its sample as the group's selection and reads the windows that hold
  sampled rows. Each has its own copy of the steps "read, then make".
- A read behind the forward reader, a window already passed, is
  reached today only through the suites' injection point
  `tessera-parquet-again`: batches advance through a group, a forward
  read holds every selected row of its window, and a sort finishes each
  input batch before it asks for the next (`nodes/sort.c`). The
  capability's design says a top-N sort asks behind; it does not, and
  stage 1 corrects that text.

The rules that stay: the contract of `parquet-fdw` (only the public C
API, the same rows by every path, no text unchecked, no page decoded
outside its buffers, no Rust frame under an error, the reader's memory
is the query's) and the promises of `string-bytes` for the bytes form.

## Goals / Non-Goals

**Goals:**

- Every decision of how a group is read has one owner, the reader: the
  order of the skipping rounds, the pass over the clauses, the choice
  of a reader for a selection, the windows read forward, anew or
  behind, the rows held and their places.
- The node, the wrapper's rows and `ANALYZE` ask for rows of a window
  in their own order and get their values in that order.
- No query of the measurement plan takes more cycles than at the
  base, within its thresholds.
- The next entries of the roadmap for this part touch fewer parts:
  the pass's own changes, such as `parquet-dictionary-clauses`, touch
  the reader alone, and a new form of a column's values, such as
  `parquet-typed-columns`, adds a form to an entry, not an entry and a
  copy of state in the node.

**Non-Goals:**

- No change of what a query returns, of its plan, of `EXPLAIN`, of a
  setting or of an error, the refusal of a group too large to select,
  `54000`, included.
- No new way of reading: the windows, the readers of the `parquet`
  crate, the policy of selectors, the views of strings and the checks
  of UTF-8 stay as they are; their code moves, it does not change.
- No change of the bytes form's references to a window's array, which
  keep a batch's bytes whatever the reader reads after.
- The findings of "Not placed" on the reader (a gap with selected rows
  drops what was read ahead; a later column of short runs rebuilds its
  reader after each gap) stay findings; the move makes each a change of
  the reader alone.

## Decisions

### The whole

```
 the node (C)                              the reading (Rust)
 ───────────────────────────────           ──────────────────────────
 a file's first group read                ─► one object a file, and
                                               its work arrays
 a group taken (parallel: shared counter)
 tess_parquet_group_start(group, a        ─► aimed at the group: the
   selection or the tests)                     last group's readers
                                               dropped
 steps, a turn of the loop before each,   ─► one step a call:
   the injection points between them           statistics, then each
   tess_parquet_group_select                   clause's dictionary,
                                               then each clause column,
                                               a window a step
                                          ◄─  ready: ruled out, no row,
                                               or the selection frozen
 batches of up to 64 rows of one window   ◄─  the selection, borrowed,
   cut from it, or from every row              or none: every row
 a column asked for a batch's rows        ─►  the column's reader: the
   tess_parquet_group_values / text /          window read forward,
   bytes (the rows, in their window)           anew or behind; the
                                               rows' places; the values
                                          ◄─  in the order asked
 the batch's arrays, the arena of text,
 the references of the bytes form
 the file's memory reset or deleted      ─►  the object freed
```

The node keeps what PostgreSQL decides; the reading keeps what the file
decides. Between them pass the group's rows, a window's first row and
length, rows by their places in a window, masks of bits over them, and
the selection, lent once it is frozen.

### One object a file, aimed at each group

Was: a reader of a column of a group, `TessParquetReader`, made by the
scan for each column it reads, freed with the group's memory, with the
selection copied into each; the node's arrays of a window, about 25 kB
a column and 41 kB with the bytes form, made once a scan.

Will be: `TessParquetGroup`, made when the scan first reads a group of
a file and freed by a callback of the file's memory, the callback's
place made before the object, as for every handle today. Every path
that leaves a file resets or deletes that memory: the next file, the
end of the files, a rescan and the scan's end. So the object, its
readers and their references to the file are gone before the file's
descriptor is given back, as each reader is today. It is made with the
file and the file's mapped columns, which live in the same memory, and
its readers keep their own references to them, as each reader does at
its making today.

`tess_parquet_group_start` aims it at a group: the group's number, and
either a selection given whole, the sample of `ANALYZE` or the
selection the node's pass made, which the start copies once into the
group's shared allocation; or the clauses' tests; or neither, for
every row. Aiming it drops the readers, the windows and the selection
of the group before, as the reset of the group's memory drops each
reader today; the work arrays of a window stay, made at a column's
first ask and reused by every window and group of the file. A group of
no rows reads nothing. A query that reads no column and has no clause,
such as `count(*)`, makes no object and reads no page, as now.

A group of more rows than a scan selects, past the limit of one
allocation of PostgreSQL's, is refused where today's code makes its
first reader of the group: at the pass's first window or at the first
ask of a column, the wrapper's and `ANALYZE`'s too. In stage 1 the scan
refuses it before it aims the group, with today's `54000`, message and
path, since the selection it lends is a mask PostgreSQL allocates; the
group refuses it too, with a status of its own, where it makes a mask
of every row itself. A group ruled out before a read is not refused,
as now.

Refused:

- **An object a group, freed with the group's memory.** Each group
  would make its work arrays again: nothing on ClickBench's groups of
  some 440 000 rows, but a file of groups of 1024 rows would allocate
  25 kB a column a window.
- **One object a scan.** Its work arrays would outlive a file too, but
  its readers would hold a file open past the reset that gives its
  descriptor back, unless each path that leaves a file called an entry
  to drop them.
- **The group cutting the batches.** It would cost a call a batch,
  also for a query that reads no column under a clause, and batches are
  the node's to publish.

### The tests, the group's to hold

Was: the node makes a test of each clause once a file, from the values
of the clauses' sides, and gives the reader one test a call; the tests
are freed with the file's memory.

Will be: the node makes the tests as now, and remade at a rescan,
whose parameters may change them, and gives them to
`tess_parquet_group_start`. A test's handle becomes a shared reference
to the Rust test: the group keeps a reference of each test for the
group, and orders them by column itself. The group then rests on no
pointer the C side owns between calls, and on no order in which the
tests and the object are freed.

Refused: **the tests given to each step.** The pass would rest on the
node giving the same tests, in the same order, at every step of a
group; a step could only check that they look the same.

### The pass and the skipping, in steps

Was: the node runs the skipping rounds and the pass, and calls the
reader a clause and a round, or a window and a clause, at a time.

Will be: `tess_parquet_group_select` runs one step a call and says
whether the group is ready. A step is the skipping by the footer's
statistics for every clause; or the skipping by one clause's
dictionary, which reads a dictionary page; or one window of one clause
column: read, and its clauses checked on one read of it, when it holds
a row left, passed without a read when it holds none. The group
chooses each later column's reader by the threshold of 32 rows a
run and stops at the column that leaves no row. The pass keeps one
column's reader at a time and drops it once its clauses are checked;
the tests keep the dictionaries they checked, as they do now.

A step says whether it read a window, whether it began a column
through a reader of every row, and, once the group is ready, whether
it was ruled out by the footer or a dictionary, holds no row, or holds
a selection. The node runs the steps in a loop of its own, with the
turn `tess_loop_turn("pass windows")` before each, as before each
window today: the turn checks a cancel, and the suites cancel the pass
at it. After a step the node fires `tessera-parquet-every-row` if the
step began such a column, then `tessera-parquet-window` if it read a
window; today the first fires before the column's first read and the
second between a read and its clauses' tests, and no suite tells the
orders apart. A step whose tests fail after its read raises its error
and fires no point. The node counts a group ruled out by the footer
or a dictionary in `Row Groups Skipped`, a group the pass empties not,
as now.

The group's states: aimed, selecting, ready, failed. A call that fails
leaves the group failed; only `tess_parquet_group_start` and the free
are allowed after, and any other call fails with `XX000`.

Refused:

- **The pass in one call, run in pieces.** A call that sees the flag
  of a pending cancel could return early on it, but the contract of
  bounded calls runs every call in pieces through one driver of
  `tessera-core`, which the reader may not link. The suites also count
  the windows the pass reads, and cancel it after a given window,
  through the injection point a window. A call a window keeps both,
  costs one call for 1024 rows of a column, and is of the class of
  `tess_parquet_read` today.
- **A callback into C for the injection points.** An injection point
  may raise an error, which must not unwind through a Rust frame.

### The selection: built, frozen, lent

Was: the node allocates the selection in the group's memory, fills it
in the pass and hands it to each reader, which copies it.

Will be: the group allocates the selection at the first step that
reads a window, so that a group the footer rules out allocates
nothing. During the pass the selection changes, so a
later clause column's reader takes a copy of it, one a column, as
today. When the group is ready the selection is frozen in one shared
allocation: the readers of the values share it, and the node borrows a
pointer to its words, never written after, valid until the object is
aimed at the next group or freed. A selection given at the start is
the group's copy, frozen from the start. With no clause and no sample
there is no selection: the pointer is NULL and the node cuts batches
from every row, its fast path of today.

### A column of a batch's rows

Was: the node reads the window into the reader, turns the batch's rows
into places among the rows held, has the reader make them into arrays
of the window, and copies them into the batch's arrays.

Will be: the node gives the group the rows asked: the window's first
row and length, their count, their places in the window or a run from
a place, and which of them to make. The group reads the window where
its reader does not hold those rows (forward, anew after a gap, or
behind, by the reader's rule alone), finds their places among the rows
held, and writes into the node's arrays, in the order asked: `Datum`
words and `NULL` flags; or the size of their text, then the text into
the arena the node allocated; or their bytes form with a new reference
to the window's array, whose place the node made before the call. The
call also says whether it read a window. The check that a forward read
holds every selected row of its window is the reader's alone.

A place among the rows held costs one count of bits: the group keeps,
for the window read, the count of selected rows before each word,
made once a window. A batch whose rows follow each other among the rows
held and are all asked, the dense case of today, is written by a
straight loop.

On a failure the rules of the header today hold: no output of one value
and no mask of `NULL` rows is written, while an array of values or an
arena may hold values of no meaning. The text sized is dropped by a
failure and by any other call on the column; writing text that was not
sized for the same rows fails. A status's row is the place of the value
among the rows asked.

The work arrays of a window are the object's, as above; the vectors the
sizing of text allocates on each call today are reused too. A test of
the group counts the allocations of a call that reads no window: none,
but the reference of the bytes form.

The injection points keep their names, their loops and when they fire,
but for one order: the node fires `tessera-parquet-window` after a call
that read a window returns, where it fires it today between the read
and the making of the values. A call whose making fails raises its
error and fires no point; no suite counts such a window.
`tessera-parquet-again` asks once for each ask of a column to forget the
column's window, through an entry for the suites,
`tess_parquet_group_test_forget`, before the call.
`tessera-parquet-bytes` fires after the call, the reference made. The
check under assertions that each row of the bytes form is its value
stays, over the group's text.

Refused:

- **One call for all the columns of a batch.** Columns are asked
  lazily, a column at a time, and a column no consumer asks is never
  read; the design of the reader refused one reader over every column
  for that reason.
- **The batch's arrays owned by the group.** They are the scan's, made
  once and cleared at each batch, a choice measured on `count(*)` over
  105 columns.
- **A read and a making in two calls,** to keep the order of
  `tessera-parquet-window`. It doubles the calls of a batch's column for
  an order no test needs.
- **Values written straight into the batch's arrays by `datum-arrow`.**
  For a dense batch the plan could read a slice of the window's array
  into the batch's arrays without the group's work arrays. It saves a
  copy of up to 64 words a column and a batch, and needs a slice of an
  Arrow array a call or an offset of `datum-arrow`'s output, a change of
  a crate with `publish = true`. It is way B of the measurement plan;
  taking it stops the work until the proposal names `datum-arrow` among
  the modified capabilities.

### The wrapper's rows and `ANALYZE`

Was: each reads a window through `tess_parquet_read` and makes it with
its own copy of the node's steps.

Will be: the wrapper asks the group, for each column, every row of the
window, up to 1024, into arrays of the window, and fires
`tessera-parquet-window` once a window after its columns, under the
loop `fdw windows`, as now. `ANALYZE` aims the group with its sample as
the selection, so that a forward read decodes the sampled rows alone,
and asks each window's sampled rows by their places, under its loops of
today. No suite counts what `ANALYZE` decodes, so a test of the group
shows it: aimed with a sample, a forward read holds the sampled rows of
its window and no other. The steps "read, then make" exist once, in
the group.

### What stays in C

The clauses found in the plan and the values of their sides, sorted for
`IN`; the tests made from them; the parallel list of groups; the
cutting of batches; the batch's arrays; the arena of a batch's text,
sized by the group and allocated by the node, so no PostgreSQL memory
is allocated under a Rust frame; the list of the bytes form's
references, freed with the batch's memory; the numbering of
dictionaries as Tessera's identities; the counters of `EXPLAIN`;
errors raised after a call returns; cancels, loops and injection
points between calls.

### The entries

Will be added: `tess_parquet_group`, `tess_parquet_group_free`,
`tess_parquet_group_start`, `tess_parquet_group_select`,
`tess_parquet_group_selection`, `tess_parquet_group_values`,
`tess_parquet_group_text_size`, `tess_parquet_group_text`,
`tess_parquet_group_bytes`, `tess_parquet_group_test_forget`, and the
structures of a step and of the rows asked. Each takes in
`.github/entry-points.txt` the class and the bounds of the entry whose
work it does: the steps those of `tess_parquet_read`, the values, the
text and the bytes form those of today's entries of the same names
over a reader. The commit that adds or removes an entry edits that
list, which `check-entry-points.sh` holds to the libraries, and the map
of entries in the design of bounded calls.

Will go: `tess_parquet_reader`, `tess_parquet_reader_free`,
`tess_parquet_read`, `tess_parquet_values`, `tess_parquet_text_size`,
`tess_parquet_text`, `tess_parquet_bytes` over a reader,
`tess_parquet_window_test`, `tess_parquet_group_ruled_out`, and the
scan's `parquet_scan_reader`, `parquet_scan_pass_reader` and
`parquet_scan_select`. The entries of files, columns, tests, patterns,
comparisons, references and the tests' counters stay.

### Three stages

1. **The batches' values.** The code of a window's values moves out of
   the reader's handle, then the object with its readers, windows and
   values; the node's batches, the wrapper's rows and `ANALYZE` over
   it. The pass stays in C and aims the object with its selection, as
   `ANALYZE` does. The node loses its copy of the window. The design of
   `parquet-fdw` and its forecast follow in the same pull request.
2. **The pass and the selection.** The skipping and the pass move into
   the group's steps, the selection becomes the group's, the tests its
   shared references, and the entries nothing calls go. The design and
   the forecast follow.
3. **The close.** The contract gains its rule, the roadmap loses the
   two entries, the change is archived.

Each stage is one pull request and is counted before the next begins.
The first carries this proposal. A commit moves code apart from a
change of behavior; each builds and passes the checks alone, the old
entries living beside the new until their last caller moves.

### The contract

Will be added at the close, as a rule of `parquet-fdw`'s contract:

```
### How a group is read has one owner
How the rows asked of a group are read, forward, anew or behind and by
which reader, which rows a read holds and where they lie, and how the
clauses select rows, is decided by the reader alone, so that a change
of either needs no change of the C side to stay correct.
- **Checked by:** agent review — list every value the C side keeps
  between two calls of the group that a call returned, and every
  branch on it; report each one that repeats or predicts where the
  reader reads, which rows it holds or where they lie: a window, rows
  held, a place among them, or a choice of a reader. The outputs and
  their sizes, the references of the bytes form, the selection lent,
  what a step or a call says for the injection points and the
  counters, a dictionary's number, and the status of an error are not
  such values
```

The C side still gives the rows it asks and the windows' grid; the
rule protects the physical reading and the places of rows, not the
asks. It is the cheapest reusable means for the class of fault found,
a decision kept on both sides of a boundary. A property test of the
group, that any asks of a window in any order give the rows asked,
against a read row by row, keeps the reading right whoever changes it.

## What we do not do

- **Keep the copy and fix it where it is.** A flag of the read that
  says whether the rows held are the window's selection would remove
  the node's copy of the forward rule alone; the copy of the window,
  the places among the rows held, the threshold of the pass and the
  three copies of "read, then make" would stay, and the next form of a
  column's values would add to each.
- **The holds kept by the group until the batch is released.** A
  reference a call of the bytes form costs a box and a call to free
  it. The group could keep the arrays it lent until the node releases
  the batch, but a batch's bytes would then live only as long as the
  group, and the bytes form's promise that they outlive the reader's
  later reads would rest on the order of two resets. Taken only if a
  count shows the references dear.
- **A per-value interface of columns in the group.** The values keep
  the concrete layouts of Arrow and the plans of `datum-arrow`; the
  group dispatches once a call.
- **Lifting the limit of a group's rows.** The selection in Rust's
  memory could hold more rows than the C side's one allocation, but
  that changes an error; it is a change of its own if such groups are
  met.

## Decisions of the maintainer

- 2026-12-07: the boundary is reworked now, before
  `parquet-min-max-statistics`; `datum-arrow`'s API may change, the
  crate not being on crates.io.
- 2026-12-08: the larger way, the reader owning the reading of a whole
  group, with the design and the code discussed with Fable and Codex.
- 2026-12-10: stage 1 is taken with Q3 with Tessera off 4 per cent
  over its base's cycles at the same instructions; the wrapper's rows
  are an entry of the roadmap.

## Measurement plan

- **Counts**: pg_pmu, cycles deciding, instructions beside, and the
  seconds of the same readings, of ClickBench's queries over
  `hits.parquet`, 100 million rows, on PostgreSQL 19 release with
  pg_pmu: `cargo clickbench run --mode on --counters --workers 0
  --work-mem 2GB --queries <n>`, Tessera serial.
- **Sides**: the base is the branch point of the change, `main`'s code.
  Stage 1's end against the base; stage 2's end against the base and
  against stage 1's end. One worktree switched to each side by `git
  switch` before its runs, the runs ending if it fails; each run builds
  and installs the release libraries.
- **Order**: the set of queries on the base, then on the stage, then
  again on each: two pairs a query, each run's medians over its
  readings, five readings a run after one that warms up. At stage 2's
  end, also every one of the 43 queries in one pair, base and end.
- **The set**, each query with what it reads:
  - Q1, `COUNT(*)`: no column and no object, the control.
  - Q3, Q4 and Q7: numbers of every row, a batch's values.
  - Q2, `COUNT(*)` under `AdvEngineID <> 0`: the pass alone, no value
    made.
  - Q8: the pass over a column of numbers through its dictionary, then
    the clause column's values.
  - Q11 and Q12, `MobilePhoneModel <> ''`: the pass over strings
    through a dictionary, then the bytes form.
  - Q6 and Q34: the bytes form of every row, no clause.
  - Q13: the bytes form under a clause, its references, the checks of
    UTF-8.
  - Q20, `UserID =` a value: the pass over every row of a column of
    many values, one row left.
  - Q21, `URL LIKE`: the pass over plain strings.
  - Q22 and Q23: later clause columns over sparse selections.
  - Q24, `SELECT *` under a top-N sort: 105 columns, readers built
    anew after gaps.
  - Q25, Q26 and Q27: text sized and made into values for a sort.
  - Q37 to Q43: groups skipped by `CounterID`'s statistics, then later
    clauses over the rows left.
  - Q3 and Q21 with `--mode off`: the wrapper's rows.
  - Q3 and Q13 with `--workers 4`: a parallel plan, one pair.
- **Paths**: each query's `EXPLAIN (ANALYZE)`, which the runs keep,
  shows the same `Row Groups Skipped` and `Values Decoded` on both
  sides. What `ANALYZE` decodes is shown by the group's test, as
  "The wrapper's rows and `ANALYZE`" says.
- **Machine code**: before the counts, the frames, by
  `tools/binary-stack-usage`, and the loops, by the disassembly of the
  module's library, of the node's `next_batch`, `batch_column` and
  `batch_bytes` and of the group's entries, base against stage; a
  larger frame, more registers saved or a longer loop on a batch's path
  is explained before counting.
- **Machine**: the maintainer is asked before the load; a run is made
  only after two checks 10 s apart find no process but this agent's
  above 60 per cent of a core; on mains.
- **Answers**: after the counts, `cargo clickbench check` of the same
  queries at the stage, Tessera on against off and pg_duckdb.
- **Hypotheses**:
  - No query of the set takes more than 2 per cent more cycles than its
    base in both pairs, beyond the spread of its readings; the control
    stays within its spread. At stage 2's end no query of the 43 does
    in its pair; one that does is counted again in a second pair.
  - Q25 to Q27 take no more cycles, and may take fewer: the sizing of
    text no longer allocates on each call.
  - Instructions that move past 1 per cent where the cycles stay are
    explained.
- **Ways**, each tried only for the cause named, written down before:
  - Way A, the design above.
  - Way B, if the counts show the copy of a batch's values from the
    group's work arrays: the dense batch read straight into the batch's
    arrays, which stops the work first, as "A column of a batch's rows"
    says.
  - Way A2, written after the first pair of stage 1: Q3 took 1.66 of
    its base's cycles and 1.98 of its instructions, Q4 1.65, Q7 1.96,
    and a profile of Q3 put 45 per cent of its samples in the group's
    ask, which walks the rows asked twice, a row at a time, some 100
    instructions a row. The cause named: the places of a run of rows
    all needed are found row by row. The way: such a run is set in the
    masks by words, its first row's place found once and the rest
    following it; the rows asked are checked held by words after a
    read. Expected: Q3, Q4 and Q7 within 2 per cent of their base's
    cycles, the queries whose places are not a run as before.
  - Way A3, written after A2's two pairs: Q4, Q7, Q13, Q26, Q27, Q37,
    Q38, Q40 and Q43 still 2 to 9 per cent over their base's cycles in
    both, and Q11, Q12 and Q43 9 to 12 per cent over in instructions.
    Profiles of Q4, Q12 and Q43 on both sides put the ask's loops over
    rows not a run at some 200 samples of Q43's 1842, where the node's
    loop of the base took 85, and Q4's excess in a copy by memmove, an
    allocation a window read and a mask of 512 bytes zeroed a call. The
    cause named: the ask costs more a call and a row than the C it
    replaced. The way: one loop a kind of places, a row's place in the
    window found once; a mask of the window's own words zeroed; the
    dense rows copied in one loop; the counts before each word kept
    from window to window. Expected: no query of the set over 2 per
    cent of its base's cycles in both pairs.
  - Way A4, written after A3's two pairs: Q3, Q7, Q12, Q20, Q37, Q40
    and Q43 still over 2 per cent of their base's cycles in both, the
    set's sum 3 and 2 per cent over. The node of the base took a row's
    place among the rows held as the batch's first place and the row's
    number when the column held the rows selected; the ask counts the
    bits before every row of places not a run. The way: needed rows
    whose places rise and that are as many as the rows held from the
    first of them to the last take the first's place and those after
    it, and are dense when every row asked is needed. Expected: Q12,
    Q37, Q40 and Q43 within 2 per cent of their base's cycles in both
    pairs. Q3 and Q7 read whole columns, which the way does not touch:
    their cause is looked for apart, by a profile of Q7.
  - Way A5, written after A4's two pairs: Q37, Q40 and Q43 within 2
    per cent in both, the set's sum 1 per cent over and then even; Q3,
    Q4 and Q7 still 4 to 10 per cent over in cycles at 2 per cent more
    instructions. A profile of Q7 on both sides found the copy of a
    batch cheaper than the base's and the excess in what the ask does
    for each batch: the check of the rows held over every word of the
    window, two masks of the window zeroed, bits set through a call
    not inlined, and an order of 64 places filled that the dense copy
    does not read. The way: an ask zeroes and checks only the words
    the last ask and this one set, sets its bits inline, and leaves
    the order of dense rows to the paths of text, of the bytes form
    and of errors that read it. Expected: Q3, Q4 and Q7 within 2 per
    cent of their base's cycles in both pairs, no other query worse.
  - Way A6, written after A5's two pairs: Q3, Q4 and Q7 within 2 per
    cent; the set's sum 1 per cent over; Q43 2 and 3 per cent over
    within the spread of its readings; Q6 6 and 2.4 per cent over
    beyond it, at 6 per cent more instructions since A2. A profile of
    Q6 put the excess in the bytes form of a row: the value of a row
    taken through a call, twice a row, where the base's loops over the
    rows took it inline, and the entries of dense rows copied a row at
    a time. The machine code showed the cause of the call: the loops
    over the rows, apart in the base, inlined into their caller, whose
    size left the value apart. The way: the loops kept apart, which
    inlines the value into them as in the base, and the entries of
    dense rows copied whole, a NULL row's cleared after. Expected: Q6
    and Q34 within 2 per cent of their base's cycles in both pairs, no
    other query worse.
  - Way A7, written after A6's two pairs and the plan's other runs:
    the set's sum within 1 per cent; Q3 and Q21 with Tessera off 5 and
    3 per cent over in cycles in both pairs, at 1.4 to 1.8 per cent
    more instructions. The base's wrapper had a column's values made
    straight into its window's array; the group makes them into the
    reader's own array, and the wrapper's ask copies them out of it a
    second time. The way: an ask of every row held, from the first, as
    the wrapper asks a window, has the values made straight into the
    caller's array. Expected: Q3 and Q21 with Tessera off within 2 per
    cent of their base's cycles in both pairs, no query of the set
    worse. Counted: Q3 and Q21 with Tessera off kept their excess, 4
    to 5 and 2 to 4 per cent of cycles at the same instructions, so the
    second copy was not its cause; Q3, Q4 and Q7 with Tessera on took
    1.3 per cent more instructions and 2.5 to 4 per cent more cycles.
    The way was undone.
  - Way A8, written after A7's pairs. A6's machine code shows the
    wrapper's excess: the loop that copies dense rows out of the
    reader's array spends 15 instructions on a row of a column, a check
    of its bounds and a load of the mask of `NULL` rows each time, where
    the base wrote the values in place and merged the bits of `NULL` a
    word at a time; Q3 reads two columns and takes 25 instructions more
    a row. Text builds an order of places for every row, and follows it
    twice. The way: the values and entries of dense rows copied whole,
    their flags of `NULL` cleared at once, and only the rows whose bit
    is set visited, a word of the mask at a time; dense text sized and
    written by the rows' own places, with no order. Expected: Q3 and Q21
    with Tessera off within 2 per cent of their base's cycles in both
    pairs; Q3, Q4 and Q7 no worse than with A6, and no query of the set
    worse. Counted: Q3, Q4 and Q7 took 0.93 to 0.95 of their base's
    cycles in both pairs and 0.85 to 0.87 of its instructions; the
    set's sum 0.994 and 0.995. Q21 with Tessera off took 1.018 and
    1.004 of its base's cycles, Q3 with Tessera off 1.045 and 1.004,
    then 1.048 and 1.044 in two pairs more, each at its base's
    instructions within 0.2 per cent. Q2 took 1.025 and 1.022 at its
    base's instructions, as "Stage 1's outcome" explains; Q20, Q40 and
    Q42 were over 2 per cent in one pair alone. The way was kept.
- **Stage 1's outcome**: every query of the set within 2 per cent of
  its base's cycles in one pair at least, but two. Q2 takes 1 to 7 per
  cent more cycles at its base's instructions in every pair since A6:
  its profile puts the excess in the frees of Arrow's arrays, which
  macOS's allocator hands to a deferred reclaim, a call of the clock
  and a zeroing of the memory each; with the reclaim turned off,
  `MallocDeferredReclaim=0`, Q2 took 0.987 and 0.993 of its base's
  cycles, and the code it runs is the same on both sides. Q3 with
  Tessera off takes 4 per cent more cycles at the same instructions in
  three pairs of four; the maintainer took it, and the roadmap's
  `parquet-wrapper-rows` holds it.
- **Report**: `docs/benchmarks/<date>-parquet-reader-boundary`, with
  every reading, the plans, the settings and the sources' hashes;
  stage 1's is
  [2026-12-10](../../../docs/benchmarks/2026-12-10-parquet-reader-boundary/README.md).

## Risks / Trade-offs

- [A batch's path pays a call into a larger object, and the places of
  its rows are found in Rust] → the calls a batch and a column stay as
  many as today; the counts of selected rows before each word make a
  place one count of bits; the dense path keeps its straight loop; the
  frames, the loops and the counts judge it.
- [The reader's tests, some 2 900 lines over a reader's entries, move
  to the group's] → each test moves with what it shows, and the test
  the contract names keeps its file and name; the mutants of the diff
  run on the whole pull request before it is pushed, as only Rust tests
  judge a mutant.
- [Two sets of entries live between the commits of a stage] → no
  release comes between; the stage's last commits remove the old set.
- [A step bounds a cancel's wait] → a step reads or passes at most one
  window of one column, with a turn before it, as the node's loop does
  today; the suite of cancels runs at each stage, with its loops'
  names.
- [The group's work arrays live in Rust's memory, not in a context of
  PostgreSQL] → they are freed with the file's memory, and the
  node's, freed with the scan, go; `EXPLAIN` showed neither.
- [Paths the suites cover thinly] → each stage maps the suites' cases
  to prepared statements and rescans with new parameters, a row-wise
  parent, bytes kept past a batch, Tessera off, a file replaced during
  a scan, a parallel plan with and without the leader taking part, a
  group of no rows under clauses, and a count under clauses that makes
  no value, and adds a case where one is missing.
- [The rule of one owner is checked by a review, not by CI] → the
  review's procedure names what fails; a check in CI is a later step if
  a fault of this class comes back.
