## Why

The jobs of the sanitizers run the 49 suites and the installed set on
every push, and 20,000 random queries each night, under ASan and UBSan:
PostgreSQL's chunks poisoned, a `malloc()` block for each chunk in the
second run and in the nightly queries, the Rust libraries instrumented.
Whether they reach the code where memory goes wrong, nobody can say. No
job measures what they run, and a run that never spilled, never met a
worker, or never raised an error in the middle of a batch passes like
any other.

The faults of memory found so far were found by wrong answers and
crashes, after they were merged: an expanded value copied as a pointer
into memory freed with its batch (a5f5ac6e), a spilled key kept as its
address (24222429), a planner path read after `add_path` freed it
(6abe638c, the first finding of the poisoning). Each is a meeting of
events, a value by reference, the reset of a batch, a spill, that no
count of lines shows. And nothing shows that a run which reaches such a
place would report the fault there: the checks are trusted, not tried.

This change makes the reach of the sanitizers' runs measured, gated and
tried, and raises it where it is low.

## What Changes

- **Measurement.** The sanitizers' runs are measured: the C by gcov in
  the build of the first run (PostgreSQL's `--enable-coverage`, whose
  flags PGXS hands to Tessera's modules), the Rust by
  `-Cinstrument-coverage` beside `-Zsanitizer=address`, or, if the two
  do not work together, by a build of its own over the same suites,
  since Rust's control flow does not depend on ASan. Each source, the
  suites under each flavour and the nightly queries, gives a report, an
  artifact of its job; the list of sites joins them.
- **The dangerous sites, listed and gated.** A script lists them from
  the code, as `check-entry-points.sh` lists the entry points: each
  entry point of the Rust libraries but those of the class `constant`;
  each `unsafe` block of `tessera-capi` and `relhash` that makes a
  slice or a reference from a pointer C gave; each reset or delete of
  a memory context in the C of the nodes, the runtime and the reader of
  Parquet files; each function of the nodes that can raise an error
  while a batch holds memory or files of Rust. A site is named by its
  file, its function and its ordinal there, not by its line. A file
  beside lists the sites no run reaches, each with its reason. CI fails
  when a site is not reached and not listed, and when a listed site is
  reached, so that the list only shrinks.
- **The past faults, tried.** The faults above come back as patches
  that make them again in the code of today, each with the suite that
  must catch it: 6abe638c as it was; the class of a5f5ac6e and 24222429,
  a value by reference kept past its batch, where the code still allows
  it, since both faults themselves it now refuses by construction; and
  a read of one byte past a value in `datum_bytes`, which only the
  instrumented Rust sees. A nightly job applies each patch, runs its
  suite under the sanitizers, and fails unless ASan reports the fault.
- **Stress runs.** Each night the suites run again, judged by the
  sanitizers' reports alone: under a `work_mem` of 64 kB, so that every
  node that can spill does; under `debug_parallel_query=regress`, so
  that plans go through workers; and a part of them under
  `debug_discard_caches=1`, so that a pointer kept into a cache the
  core drops is read after it is freed.
- **Errors in the middle of a batch.** An injection point at the
  boundary of a batch, in the runtime's pull of a child's batch and its
  publish of a node's own, raises an error at its Nth pass. A
  suite of its own runs queries over every kind of node, spilling and
  in workers, with N from 1 up to where the query ends, under the
  sanitizers, so that every node's cleanup after an error runs while
  Rust's memory and files are held. A cancel at a loop's turn is the
  suite `interrupt_loops`' already.
- **The random queries count what ran.** The runner records, from
  `EXPLAIN ANALYZE`, each node with its path (native or Datum), its
  spills, its workers and its rescans; draws more of what a night drew
  least; and fails a night in which a combination of its list never
  ran. The new forms of `crosscheck-draws` (zones, units, cursors) stay
  that entry's.

Not in this change:

- Reads of bytes nothing wrote, which ASan does not see
  (`unwritten-bytes-and-c-coverage`).
- Races, which loom models.
- A threshold of lines covered: the gate is the list of sites.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. The injection points are compiled in only with
`USE_INJECTION_POINTS`, as those of the spill are, and change nothing
else; no behavior seen from SQL, no C API, no format and no public API
of a crate changes. The change declares `skip_specs: true`.

## Impact

- CI and the night: `.github/workflows/ci.yml` and `nightly.yml`,
  `rust.mk` and a script of the reports (the coverage), a
  new script and its two lists under `.github/`, the patches of the
  past faults under `.github/sanitizer-faults/`.
- The nodes: an injection point at the boundary of a batch in each,
  and the test module that arms it, with the suite that drives it.
- `tools/tessera-crosscheck`: the counts of what ran, the weights, the
  list of combinations.
- The roadmap: the per-release coverage of
  `unwritten-bytes-and-c-coverage` and the runner's record of what ran
  of `crosscheck-draws` move into this change.
