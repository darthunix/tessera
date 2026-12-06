## 0. How the work goes

Every task is one commit on the branch `agg-count-floor`. Each commit
passes `make rust-check`, `make installcheck` on PostgreSQL master
with assertions, and `.github/scripts/check-specs.sh` with the version
of OpenSpec that `ci.yml` names; the check named in a task comes on
top. "The counts" are cycles by pg_pmu in the method of the design's
measurement plan; the agent asks the maintainer before each run and
checks that the machine is idle. Codex and Fable review the pull
request before it is ready.

## 1. The proposal

- [x] 1.1 Write the proposal, the design, the specs and the tasks of
      this change, and the roadmap's entries and order. Check:
      `openspec validate agg-count-floor --strict`;
      `.github/scripts/check-specs.sh`

## 2. The cost of a pass, before code of the node

- [x] 2.1 `relhash::table::counts`: the filter of counters and the
      filter of keys met twice over the caller's blocks, their add,
      estimate and probe under a floor, their sizing within a limit,
      with the crate's documentation of each item; tests of the
      counters, the bits, the probe and the sizes; Kani harnesses of
      "never below the adds" and "a key added twice is marked"; the
      snapshot of the public API; the requirement's link to the
      module; a benchmark of the add and the probe
      a row on one thread, with and without the asks of a batch.
      Check: `cargo test --locked -p relhash`; `cargo kani -p relhash
      --harness <each harness>`; `.github/scripts/check-trust.sh`
- [x] 2.2 Count, at the method of the plan, step 1 of the measurement
      plan: the scans of the keys made into values, and the filters'
      benchmark at the sizes of Q33, Q19 and Q34; write the counts and
      the queries that can gain into the design. If none can, stop
      and report. Check: the runs' ids in the design

## 3. The C calls

- [x] 3.1 The C calls of both filters in `tessera-capi`,
      `include/tessera/table.h` and `kernel_ops_list.h`, with the test
      of sizing, filling and probing through C. Check: `cargo test
      --locked -p tessera-capi`; the check of installed headers

## 4. The grouping

- [x] 4.1 The hashes of the keys' values: with keys of words alone
      (design, "Keys of words alone"), the table's own hash of a row's
      keys is the hash of their values, and no dictionary takes part.
      Check: none of its own, folded into 4.4
- [x] 4.2 The planner writes the columns of `count(*)` a floor may
      bound where the requirement's conditions hold. Check: `make
      installcheck`
- [x] 4.3 `TessSort` asks its child `TessAgg` at begin and hands it its
      bound and whether the count is its only key each time it reads
      the child: the first time, after a rescan and after a bound grown.
      Check: `make installcheck`
- [x] 4.4 The switch, the first pass with its sample and floor, the
      fillers, and the second pass that drops rows below the floor;
      `EXPLAIN` and `Memory Usage`. Check: `make installcheck`

## 5. The tests

- [x] 5.1 The scenarios of the requirement "The groups of a top-N by
      count" in `test/sql/agg.sql`, each with its mark. Check: `make
      installcheck`; `.github/scripts/check-specs.sh`
- [x] 5.2 The random queries draw groupings ordered by their count
      first, descending, under `LIMIT`, with the other outputs after
      it, and their record of what ran names a `TessAgg` that read its
      input twice. They reach it only with keys of bare columns over
      some 10^5 rows: none of 3000 queries at 2000 rows, nor of 1000 at
      200 000, so a night's `--reach` does not ask it, and
      `crosscheck-limit-ties` takes what would. Check: `make crosscheck`
      with `QUERIES=3000`; the tool with `--rows 200000`
- [ ] 5.3 The mutants of the diff in `relhash` and `tessera-capi`,
      survivors killed or named. Check: `cargo mutants --in-diff`

## 6. The count

- [ ] 6.1 Count step 2 of the measurement plan; set R and the bar from
      the counts, with every value tried named in the design. Check:
      the runs' ids in the design

## 7. The close

- [ ] 7.1 The design of `aggregate` and `docs/nodes.md` say how the
      floor is built; the forecast of `relhash`'s contract names the
      filter; the record of the count in `docs/benchmarks`; the specs
      archived, the change's folder deleted, its entry out of the
      roadmap, what is left back in it. Check:
      `.github/scripts/check-specs.sh`
