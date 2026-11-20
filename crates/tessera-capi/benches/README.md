# Column benchmarks

The benchmark programs:

- [column_reader](column_reader.rs) reads and sums selected, non-NULL values
  from dense and PostgreSQL Datum storage through the reader API.
- [filter_int32](filter_int32.rs) filters values from the same representations.
- [compare_int32](compare_int32.rs) keeps the rows where one int4 column
  is less than another, both dense or both Datum, with NULLs in each,
  against an independent scalar loop.
- [aggregate_int32](aggregate_int32.rs) runs the `sum`, `min` and `count`
  kernels over the reading cases.
- [arith_int32](arith_int32.rs) computes `x + 7`, `x * 7`, `x / 7` and
  `x + x` into a result column over the reading cases, and `x + 7`,
  `x * 7`, `x / 7` and `x + x` of the smallint kernels over the same
  cases, their values brought into the smallint range (`smallint/`).
- [hash_int32](hash_int32.rs) hashes one and two keys into a hash column
  and a valid mask over the reading cases.
- [filter_int64](filter_int64.rs), [arith_int64](arith_int64.rs) and
  [aggregate_int64](aggregate_int64.rs) mirror the int32 targets for the
  int8 kernels over values past the int4 range (`min`, `max` and `count`
  for the aggregates: there is no int8 sum), and
  [hash_int64](hash_int64.rs) the hash target with PostgreSQL's
  `hashint8` fold.
- [cast_int32](cast_int32.rs) widens int4 values into int8 Datums over the
  reading cases.
- [set_int32](set_int32.rs) answers `x IN (…)` of int4 and of int8 values
  over the reading cases, against sets of 4, 16, 17, 64 and 65 keys, on
  either side of the bounds of the sets: a row compares up to 16 keys
  all, and a whole word up to 64 int4 keys or 16 int8 ones. Two cases
  are its own: 16 selected rows a word, and every row with its values in
  random order.
- [table_int32](table_int32.rs) builds the hash table of section 5 over
  the reading cases as one int4 key per row: insertion into a fresh
  region, probes that hit and probes that miss, and grouping's
  find-or-insert, against a chained table with plain stores.
- [table_large](table_large.rs) probes a table of 4 Mi records, far
  larger than the caches, with batches of distinct keys taken in turn
  from a ring, so that buckets and records come from memory: probes that
  hit, probes that miss and find-or-insert against the same plain chained
  table. Every key has a bucket of its own, so every call does the same
  work and the instruction counts are exact. The operations
  `bloom_probe` and `bloom_then_probe` check a batch against the Bloom
  filter of the table's keys, alone and followed by the probe of the rows
  it passes. About 0.5 % of absent keys pass, and every batch holds as
  many of them, at the same rows, so the second one too does the same
  work in every call.
- [count_filters](count_filters.rs) adds batches of 1024 random hashes
  to the filters of counts of `relhash` and probes them under a floor
  of 2: a filter of counters of 32 MiB, and filters of keys met twice
  sized for the keys of ClickBench's Q33, Q19 and Q34, 512, 256 and 128
  MiB. The hashes come from a ring of 4 Mi, so that every block comes
  from memory. Each group's `reference` adds the same hashes row by row
  with no block asked of memory first. A run takes it only when
  `--bench` names it.
- [spill](spill.rs) measures the kernels of a spill: a chunk of records
  packed and unpacked (a join's record of int4 values, and a wider one
  of words of 20 bits), a chunk of columns packed and unpacked (4 words,
  and 70, whose NULL bits take two lanes), a batch of 1024 rows appended
  by partition to 8 chunks of columns of 4 and of 70 words, and a
  block's header written and read. The reference of a chunk is the copy
  that writing it unpacked takes; that of the rows a plain loop that
  lays them out in each partition's lanes; that of the header its fields
  laid out with no check. The packing of records allocates three small
  vectors a call, which its counts include and which make its
  instructions differ a little from block to block.
- [sort](sort.rs) sorts items of 1, 2, 4 and 17 words, as `tess_sort`
  does, 1 thousand, 1 million and 16 million of them in random order,
  sorted, reversed, with keys of 16 values and in Musser's order against
  a median of three; and 25 million of 1, 2 and 4 words in random order,
  the sort of a `work_mem` of 1 GB, against `sort_unstable` over the
  same items. Each call sorts a fresh copy of its case's items, made
  outside the counters. It writes the items of a sort's table of 25
  million records too, as `tess_sort_items` does, against a plain loop
  over the keys' columns.
- [table_passes](table_passes.rs) makes the passes over a whole hash
  table that one call does today: the regrowth of its index, the
  clearing of a key, a join's Bloom filter, the build of a shared one,
  each call over a filter cleared outside the counters, and the walk of
  the marks of a RIGHT or FULL join when every record is marked, over
  tables of 1, 4 and 16 million records and of 2 GiB, against plain
  loops over a chained table. Its `table_pieces` time one piece of the
  passes in pieces at a time over the table of 2 GiB: a piece of the
  records of each pass, among the last of its pass, the clearing of the
  regrowth's index and of a join's filter, and over a table of 4096
  empty chunks of 64 KiB a piece of the check of the chunks' headers,
  the caches emptied before it; against plain loops over as many
  records, words or blocks.

These two take minutes and gigabytes for their largest cases, and a run
of tessera-bench takes them only when `--bench` names them. A case of
theirs makes its inputs only when it is measured or checked, so a
listing of their operations is quick.

Neither measures SQL latency or requires PostgreSQL. They measure PMU
counters, not time: retired instructions, core cycles, mispredicted branches
and retired branches per call, through [pmu](../../../tools/pmu).
The separate [tessera-bench utility](../../../tools/tessera-bench/src/main.rs)
builds and runs them to compare revisions.

## Why counters and not time

Instructions retired are deterministic for a fixed input. They do not depend
on the core a thread runs on, on its frequency, or on branch predictor
state, which is where the wall-time noise of these benchmarks came from:
threads hop between cores about 70 times per second, and a loop's cost then
depends on the predictor state each core has accumulated. Nanosecond-scale
operations have no wall-time resolution at all: 3% of 3 ns is a fraction of
a cycle. Cycles are core clock periods spent on the thread in user space:
the same work costs the same cycles at any core frequency as long as it
stays in the core and L1 (memory latency is fixed in nanoseconds, not
cycles), and they exclude time off the core and in the kernel. Branch misses
explain most cycle-only differences.

## Running

The benchmarks run locally on macOS, on Apple silicon and on Intel: the
counters come from kperf and need root. On Linux `pmu` already counts, and
runs of the benchmarks there are planned. CI checks correctness, not speed.
Run from the repository root:

```sh
# Correctness checks of every case without counters or root.
cargo test -p tessera-capi --benches --locked
# Operation ids, without root.
cargo bench -p tessera-capi --bench column_reader --locked -- --list
# Measure everything (or `--only ID` for selected operations) as root.
cargo bench -p tessera-capi --bench column_reader --no-run --locked
sudo target/release/deps/column_reader-<hash> --output results.jsonl
```

To check changes against a compatible Git revision:

```sh
sudo -v
cargo run --locked -p tessera-bench -- --base REF
# Repeatability with identical sources on both sides.
cargo run --locked -p tessera-bench -- --base WORKTREE
# One process per side when only instructions matter (about 35 seconds).
cargo run --locked -p tessera-bench -- --base REF --repeats 1
```

The utility itself does not run as root. It starts every benchmark process
through `sudo -n`, which never prompts, so the credentials must already be
cached by `sudo -v`. The cache lasts five minutes by default and every
benchmark process refreshes it, so a run of any length needs one `sudo -v`
shortly before it starts. The utility checks `sudo -n -l` before building
and lists the operations of each built executable through `sudo -n` before
measuring, so a missing credential stops the run before the first
measurement. If a run stopped anyway, its `report.txt` and the logs of the
finished cases are in the run directory, and the failing case can be
repeated with `--filter` (see below).

### Without `sudo -v`

Optionally, `sudoers` can allow the benchmark executables without a password.
This is a local choice for one user on one machine; the repository ships no
sudoers files. Note that anything placed at these paths then runs as root
without a password, which is the same trust as a cached `sudo -v` on a
single-user machine and more than that on a shared one. Wildcards in sudoers
do not match `/`, so every directory level is spelled out:

```sh
sudo visudo -f /etc/sudoers.d/tessera-bench
```

```text
# Benchmarks built by tessera-bench from source snapshots and by cargo bench.
USER ALL=(root) NOPASSWD: /path/to/tessera/target/bench-runs/*/*/target/release/deps/column_reader-*, \
  /path/to/tessera/target/bench-runs/*/*/target/release/deps/filter_int32-*, \
  /path/to/tessera/target/release/deps/column_reader-*, \
  /path/to/tessera/target/release/deps/filter_int32-*
```

With such an entry `sudo -n -l` succeeds without a password and the utility
runs without `sudo -v`.

### What the unprivileged tests cover

`cargo test -p tessera-bench` runs the measurement pipeline against a
stand-in benchmark script: interleaving of the processes, the run
directories and logs, the statuses and exit codes for instruction and cycle
regressions and for zero readings, and a failing benchmark process. The
benchmark programs' own tests cover `--list`, the check mode and the block
bookkeeping. Calibration, warm-up and the repetition of zero readings in
the runner run only with counters, that is, only as root.

## Cases and operations

A case is one input configuration in one storage representation. For example,
this case uses a dense column of 1024 rows, word-based masks, half the rows
selected, a mix of NULL and non-NULL values, and all rows ready to read:

```text
column_reader/dense/words/1024/half/nulls-mixed/ready
```

An operation is the function measured on those inputs. Reading measures a
`fold` sum through `try_fold_selected`, a `words` sum through mask words, and
an independent `reference` sum. Filtering measures the library's `scalar`
filter and a `reference` filter. Aggregating measures the `sum`, `min` and
`count` kernels and the same `reference` sum as reading. Arithmetic measures
`add_scalar`, `mul_scalar`, `div_scalar`, `mod_scalar` and `add_column`
writing a result column, and a `reference` scalar loop computing `x + 7` with
checked arithmetic. Hashing measures `hash` (one key, NULL rows rejected),
`hash_group` (NULL as a group key), `two_keys` (`hash` then `hash_next` with
the same column) and a `reference` scalar loop hashing one key. Sets
measure `keys4`, `keys16`, `keys17`, `keys64` and `keys65`, membership in
a set of that many keys, and a `reference` scalar loop that searches 16
keys by binary search. The reference is a simple separate implementation
of the same task, not another source revision.

The `cases()` functions and measured operations are in
[reading.rs](support/reading.rs) and [filtering.rs](support/filtering.rs).
Their shared [Fixture](support/fixture.rs) creates values and masks. Each input
configuration is used with both `dense` and `datum` storage; these count as
separate cases.

Regular patterns such as `half`, `sparse` and `nulls-mixed` are periodic, and
a branch predictor learns them perfectly: they show a call whose branches the
predictor knows. It learns more than patterns. One input met call after call
is learned too, even the 7000 steps of a search by halving over values in
random order. So a case drawn at random takes a ring of 64 inputs
([`RING`](support/fixture.rs)), and every call takes the next one: the same
words of the case in another order, with the rows of each word permuted, so
that a call does the same work, but neither where its rows lie nor how many
the n-th word holds repeats. The predictor learns none of them. The fold of
`column_reader` over `random/nulls-random` misses about 17 branches a call
on an Intel Core i5-1038NG7 and 15 on Apple's M5 Pro, where one input
repeated missed none in some processes and 17 in others on the Intel, and
one on the M5 Pro. The cases drawn at random are:

- `random` (every second row on average) and `nulls-random` (30% NULL) of
  the reading cases and of the filters' cases, of both widths;
- the pairs of `compare_int32` whose selection is `random` or that of a
  density case below, both sides permuted alike; the other pairs keep
  one input, though the NULL flags of their right side are drawn at
  random;
- `shuffled` of `set_int32`, every row selected and its values in random
  order;
- the density cases, `density-8`, `density-12`, `density-16`,
  `density-24` and `density-32`, of the reading cases, and so of
  `set_int32`, of the filters' cases and of the pairs of
  `compare_int32`: that many rows selected a word on average, on either
  side of the bounds from which the kernels take a word whole. A word
  holds up to two rows more or fewer
  ([`SPREAD`](support/fixture.rs)), the counts in an order drawn at
  random, so that a loop over a word's rows ends at another count from
  word to word, as over data. With exactly as many rows in every word
  the predictor learned where such a loop ends: at 8 rows a word the
  row paths missed 0 to 4 times a call on the Intel Core, where the
  fold over `random` misses 17. A density case takes no ring of 64 but
  4096 selections drawn anew over one set of values
  ([`SELECTIONS`](support/fixture.rs)), as below. `set_int32` takes
  them over the values of `shuffled`: on x86-64 a step of its search by
  halving is a branch, and over values that grow with the row the
  predictor learned the steps of the rows a selection takes. At 8 rows
  a word over 64 and 65 keys the Intel Core missed 58 to 75 times a
  call there, where the model says about 144
  ([`halving_misses`](support/fixture.rs) and
  [`exit_misses`](support/fixture.rs)); over `shuffled` it misses 183
  to 196, where the model says about 135.

The two kinds of cases are meant to be read together: a branch is judged
against a choice made as data on the cases drawn at random, where the
predictor cannot help it.

A pilot on both machines chose the ring and its size against a model of
the misses that a predictor which has not seen the inputs makes, and
refused two other forms. A fresh input before every call, permuted
between two calls, keeps the footprint of one input, but its control,
the same schedule over one input, cost 37% more cycles than the plain
case on the Intel Core and 24% on the M5 Pro: the reads of the counters
around every call and the permutation, past the warning of 3%. One input
64 times longer needs no ring, but a call then does 64 times the work,
the cases of 0 to 65 rows cannot be made long, and on the Intel Core its
control, one input repeated within the call, missed as much as the form,
so the form showed nothing new. A ring of 16 was enough on the Intel
Core; on the M5 Pro the fold's misses still grew by 5% from a ring of 32
to one of 64, so the ring holds 64.

The density cases need more. A loop over the few rows of a word takes a
few branches, so the history that tells the predictor where it is spans
many words, and it held the exits of the 1024 words of a ring of 64: at
8 rows a word the fold missed 0.4 times a call on the Intel Core and
none on the M5 Pro, where a predictor that has not seen the input misses
12 ([`exit_misses`](support/fixture.rs)). Two probes measured
`density-8` and `density-12` of `column_reader` over longer rings. A
ring of 1024 whole inputs reached the model on the Intel Core but not on
the M5 Pro, the fold a third of it at 8 rows, and took 13 MB, past the
Intel Core's L3, so its cycles measured the memory. Selections drawn
anew over one set of values missed, at 64, about as the ring of 64
inputs, so the values play no part; at 4096 every operation missed 11.5
to 14.1 times a call on both machines, past 80% of the model, the rule
of the pilot. The cycles followed the misses: a miss cost about 26
cycles on the Intel Core and 22 on the M5 Pro. Every process builds and
checks the 4096 selections of each case it takes before it measures, so
a process run with `--only` takes only the cases its ids name
([`Runner::takes`](support/runner.rs)).

A ring takes more memory than one input. The inputs that a dense int4 read
touches in a turn take about 280 KiB, inside the Intel Core's L2 of 512 KiB;
those of an int8 read or of a Datum read, about 540 and 590 KiB, pass it.
`table_int32` builds one table for a ring, which the inputs share, as they
hold the same keys: the table stays in the cache as for one input, and only
the buffers of the rows go round, about 1 MiB. The selections of a density case
share their values, which stay in L1, and only their masks go round, 128 bytes
an input, 512 KiB a turn. The table that the probes of `table_int32` take holds
the keys of every selection, all the rows of the values, as the table of a
join's inner side serves batches of any selection; `insert` builds it from each
selection. A reference, a scalar loop with a branch a row, may be learned over
one input and not over a ring, so the ratio of the library to the reference of
a case drawn at random is not that of one input.

### Adding an operation

An operation is registered on a case's group in the `measure_*` function of
its module with `Group::op_each(name, &inputs, closure)`, which gives the
closure each input of the case in turn; over a case of one input it is
`Group::op(name, closure)`. The closure must return a value, which the
runner black-boxes, and must not allocate or check results (do that once
for every input before registering, as `measure_column` does). Names are
free:
tessera-bench treats every operation as a library path except `reference`,
and every group must register a `reference`. A new operation, like any
change under `benches/`, makes the benchmark incompatible with earlier
revisions: commit it first, then compare later changes against that commit.

Library operations and references within a case use the same input buffers.
Setup, allocation and correctness checks are outside the counted regions.
Each filter invocation starts with a fresh selection mask.

An operation that changes what it measures, such as a step of a machine
or a piece of a call in pieces, is registered with
`Group::op_steps(name, &mut machine, setup, step)`: each counted call
takes `setup` outside the counters, which puts the machine where the
step starts, and counts `step` alone, the two reads of the counters
around it included; a step that returns `false`, having done no work,
stops the run. Its record also holds `step_cycles_max`, the cycles of
the longest step of each block, so that a bound on every step, such as
the longest piece of a call, is read from it rather than from the mean
of a block. The check mode runs `setup` and `step` once, so `cargo
test --benches` shows a case whose machine cannot step.

## How an operation is measured

The [runner](support/runner.rs) calibrates the number of calls per block so
that a block takes about 20 million cycles, warms up with one block, and
then counts ten blocks. A call that alone takes 20 million cycles, such
as a sort of millions of items, is calibrated by that one call, and a
block is then one call. A calibration that reads zero cycles is a failed
read, repeated up to three times, and the run stops if it stays zero:
taken for a call of one cycle, it would choose ten million calls a block.
Over a ring, the calibration and every block are whole turns of it, so that
a block takes every input as often. The output file has one JSON line per
operation with the raw readings of every block:

```json
{"id":"column_reader/dense/words/1024/all/nulls-none/ready/fold","iters":50000,
 "instructions":[...10 values...],"cycles":[...],"branch_misses":[...],"branches":[...],
 "cpus":[[12,12],[12,15],...],"retries":0}
```

Per-call values are the block readings divided by `iters`; they include the
call loop and the `black_box` that keeps each result alive. `cpus` records
the CPU a block started and ended on, which explains cycle modes: the
scheduler moves the thread between cores, and each core keeps its own
predictor state. A block whose counters read zero is a failed counter read;
it is repeated up to three times per operation and `retries` counts that.
Statistics and limits are computed by tessera-bench, not by the benchmark
programs.

## How revision comparison works

A is the revision selected by `--base`. B is selected by `--candidate`, which
defaults to `WORKTREE`: the current working tree, including uncommitted changes
and new nonignored files. The utility does not change your branch or index.

For each benchmark program, the utility builds an A executable and a B
executable from isolated source copies. Both revisions must have matching
benchmarks, dependencies and build settings. Each case is measured by
`--repeats` (default 3) pairs of processes, interleaved as A1 B1 A2 B2 A3 B3,
so that drift in core state is shared by both sides. Instructions are
deterministic and would need one process; cycles are not: a process inherits
the predictor state of the cores it runs on, and identical binaries have
shown whole processes 30% apart in cycles at identical instruction counts.
Several processes give several states, and the minimum over all their
blocks is the operation's cost in the best state seen. The full set runs
in about a hundred seconds.

### Machine code instead of counters

A change meant to leave the hot loops alone (a refactoring, a panic path
removed, code moved between files) is checked first by its machine code,
which needs no root and no quiet machine:

```sh
cargo run --release --locked -p tessera-bench -- --base REF --disasm
cargo run --release --locked -p tessera-bench -- --base REF --disasm --bench filter_int32
```

Both revisions are built with one codegen unit, in a target directory of
their own, so that a change in one function does not move others between
units. objdump lists each benchmark program; every function whose name
mentions Tessera is compared with its counterpart, after the addresses that
differ between two builds of the same code are normalized: an instruction's
own address, a branch's absolute target (kept as the symbol and offset
objdump names) and a legacy symbol hash. Registers, immediates and the order
of the instructions are compared as they are. `report.txt` counts the same,
changed and missing functions per program; the bodies of changed functions
go to `disasm/<program>/` of the run directory. Exit 0 means the same code,
1 different code: a difference in a hot loop is then measured on counters
as above. A program takes about forty seconds.

`--target TRIPLE` builds both sides for another target instead of this
machine, so that the code of another architecture is compared where
nothing built for it can run: on an Intel Mac, `--target
aarch64-apple-darwin` compares the NEON code. The code made for a target
does not depend on the machine that builds it. The option needs
`--disasm`; a C module (`--module`, below) is built for this machine
only.

```sh
cargo run --release --locked -p tessera-bench -- --base REF --disasm --target aarch64-apple-darwin
```

A changed function whose instructions match one for one once the
registers of one side are renamed to those of the other, one to one, is
marked `(registers only)`. A register and its narrower views count as one
(`x3` and `w3`, `v1` and `q1`, `rax` and `eax`, `ymm1` and `xmm1`), and
the registers with a fixed meaning are never renamed: the stack and frame
pointers, the link and zero registers, the registers of arguments and
results, and on AArch64 x16 to x18. A processor renames registers itself,
so on AArch64, where every instruction is four bytes, such a function
does the same work at the same cost. On x86-64 a register past the first
eight lengthens an instruction and can move a loop within its line (see
"Where the code lies"), so there the mark is no evidence of the same
cost.

Pieces the compiler cuts out of functions, `OUTLINED_FUNCTION_12` and
`f.cold.3`, lose their numbers (`OUTLINED_FUNCTION_N`, `f.cold.N`), which
move whenever other code does; the bodies under such a name are compared as
a set. Data at the start of a page, which objdump prints without an offset,
counts as at any other offset.

#### The C modules

The same comparison for a C module of the extension, the code PostgreSQL
runs:

```sh
PG_CONFIG=/path/to/bin/pg_config \
cargo run --release --locked -p tessera-bench -- --base REF --disasm --module nodes
```

A changed function whose instructions are the same but for their
immediates is marked `(immediates only)`: a field that moved within a
struct changes every offset after it, and the work is the same. A new
field goes at the end of a struct, so that the others keep their offsets
and the comparison shows what really changed.

`--module` is `nodes` (`tessera_nodes`), `kernels` (`tessera_kernels`, the
Rust kernels linked in, built with one codegen unit as above) or `bridge`
(`tessera`). Both snapshots are built by the module's own make against the
build `PG_CONFIG` names, in release; every function of the library is
compared, whatever its name. `--make-var NAME=VALUE` passes a variable to
both makes, such as `COPT=-falign-functions=64`. A node's module takes about
ten seconds.

#### Where the code lies

The same instructions at another address can take another number of
cycles. A loop is fetched by lines of 64 bytes: a loop whose head lies in
the last bytes of a line starts every pass with a fetch that brings one
useful instruction. This has cost a scalar division of int64 a cycle a row
(plan 9.2) and a sum without GROUP BY 5 % of its time (plan 9.12), both with code
identical instruction for instruction. The report therefore gives the place
of every changed function and of those `--function SUBSTRING` names, changed
or not:

```
  _agg_generic_accumulate
    before entry 24; loops 28:5 24:8 24:11 48:12
    after  entry 8; loops 12:5 8:8 8:11 32:12
```

`entry` is the offset of the function's first instruction in its line,
each loop the offset of its head and its instructions, from the head to the
branch back to it, innermost first. A time that moves with the same code is
checked by building both sides with `--make-var COPT=-falign-functions=64`
(the C modules) and measuring again: if the difference goes, it was the
place. Places in a benchmark program are not those in the installed
library; for the C modules they are.

## Reading the report

Each library operation gets its own status. The limits are constants at the
top of [report.rs](../../../tools/tessera-bench/src/report.rs):

- Instructions per call are the median over all blocks of a side. Blocks of
  one process and processes of one side must agree within 0.1%, and no block
  may read zero; otherwise the operation is `UNSTABLE`, which means counting
  itself is broken, not that the code is noisy.
- `FAIL` when B needs more than 1% more instructions per call than A.
- `FAIL cycles` when the minimum cycles per call grow by more than 10% on an
  operation of at least 500 cycles, and the median confirms it by growing
  more than 3%. This catches slowdowns that instructions cannot see, such as
  a longer dependency chain on the accumulator. The minimum over the blocks
  of three processes stayed within 3% between identical binaries on long
  operations of one input, bistable ones included, on Apple's M5 Pro. On an
  Intel Core i5-1038NG7 many operations have two costs, often about 10%
  apart, and a process settles at one of them when it starts and keeps it
  on every core it moves to. Over 690 long operations of identical binaries
  there, the minimum moved by more than 3% on 22 and by more than 10% on 2.
  One of them failed: all three processes of one side settled at the lower
  cost and all three of the other at the higher one. Over a ring of inputs
  the M5 Pro behaves so too, Datum operations most: a process runs at one
  of two costs about 10% apart, or steps from one to the other, a ring of
  4 inputs inside L1 as a ring of 64, and the minimum of identical
  binaries has moved by 7%, the median with it. On Intel, and on a case
  drawn at random on the M5 Pro, a `FAIL cycles` counts when a second run
  of its program confirms it.
- `WARNING cycles` when the minimum cycles per call grow by more than 3%, or
  by more than 4 cycles for operations under 200 cycles, where a percentage
  is a fraction of a cycle, and the median grows by as much. A real slowdown
  moves the whole distribution; the minimum alone is one lucky block, and
  identical binaries have shown it 3-17% apart with medians within 1.5%.
  Printed with the branch-miss change; layout, predictor behaviour and
  dependency chains need a manual look.
- `MODES` when the medians of the processes, or the blocks of one process,
  differ by more than 1.10x and by more than 10 cycles: the operation has
  more than one cost depending on core state. That is a property of the code
  worth fixing; the minimum still compares its best mode. A few cycles
  between modes of a 25-cycle operation are not worth a flag.
- `SLOWER-WITH-FEWER-INSTRUCTIONS` marks the class of changes that save
  instructions and lose cycles.
- `CORES` on a Mac whose cores are of several kinds, such as the M5 Pro's
  six fastest and twelve slower ones. A slower core takes more cycles for
  the same work: on the M5 Pro a block of `add_column` over Datum took 1162
  cycles a call at the median on a slower core and 913 on a fastest one.
  macOS cannot keep a process on one kind: in one run there, 16 022 of
  38 400 blocks did not start and end on the fastest cores. A block counts
  as on the fastest cores when it started and ended on one; the report
  header names them, the last `hw.perflevel0.logicalcpu` CPUs. A side is
  marked when its other blocks move its median past the warning threshold
  above, or when none ran on the fastest cores; a few such blocks, which
  leave the median where it was, are no reason. The operation's run is
  `UNSTABLE`, and it is measured again.
- `PASS` otherwise.

Every line also shows the median cycles, the modes ratio, branch misses per
call and the cores the blocks ran on. References show library overhead as
instruction and cycle ratios and do not affect statuses. `PER ROW` divides
instructions and minimum cycles by the case's row count (the first numeric
segment of the id) and shows instructions per cycle in the best mode; for
cases without rows only the IPC is shown. These rates are for judging the
code, not the change. Exit status is 0 when every selected operation passes
(warnings included), 1 for any regression, and 2 for inconsistent counting,
a side off the fastest cores, or an invalid/incomplete run.

Reports, raw readings, logs and source snapshots are saved in a new
`target/bench-runs/compare-*` directory for each comparison.

## Shorter runs

Use `--bench` to select one program and `--filter SUBSTRING` (repeatable; any
match keeps an operation) to select cases:

```sh
cargo run --locked -p tessera-bench -- --base HEAD \
  --bench column_reader --filter '/1024/half/nulls-mixed/ready/'
```

A filter must retain a library operation and its reference in every selected
case. See `cargo run -p tessera-bench -- --help` for options.
