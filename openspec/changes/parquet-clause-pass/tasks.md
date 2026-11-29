## 1. The proposal

- [x] 1.1 The proposal, the design and the tasks, approved by the
      maintainer. Check: `openspec validate parquet-clause-pass
      --strict`; `.github/scripts/check-specs.sh`

## 2. The pass

- [x] 2.1 A case of `test/sql/parquet.sql`: clauses on several columns
      over groups of several windows, the first leaving rows in some
      windows only, a later one on the same column as an earlier, a
      group where a later column leaves no row, `NULL`s; against the
      same query over a heap table. Check: the suite on the base
- [x] 2.2 The first pass a column at a time, as the design says: the
      readers of the later columns for the selection left, each in a
      context of its own, the tests' bits put back in the window's
      places; the design of `parquet-fdw` and its contract's forecast
      say so. The suite gains two clauses on a later column whose first
      clears a row early in a window's array, survivors that cross a
      word of 64 rows, and a group that its footer keeps and a later
      column leaves no row in. Check: `make rust-check`; the suites

- [x] 2.3 Way C of the design, after way A broke the third
      hypothesis: a later column of short runs read through a reader of
      every row, for the windows that hold a selected row. Check: `make
      rust-check`; the suites
- [x] 2.4 Way D, after way C's count: the pass kept out of line, so
      that `next_batch`'s machine code is the base's. Check: its
      disassembly against the base's; the suites
- [x] 2.5 Way E, after way D's count and the selections' shapes: the
      runs set against the rows of the windows read. Check: the suites

## 3. The count

- [x] 3.1 Count ways A, C, D and E as the design's measurement plan
      says, against the base, and way B only if way E breaks a
      hypothesis.
      Keep the report under `docs/benchmarks/`. Check:
      `.github/scripts/check-specs.sh`

## 4. The close

- [ ] 4.1 The roadmap loses the finding of the clause pass, and what is
      left becomes findings of "Not placed". The change's folder is
      deleted. Check: `openspec validate --specs --strict`;
      `.github/scripts/check-specs.sh`
- [ ] 4.2 The pull request's description, as CONTRIBUTING.md asks of a
      pull request that closes a change.
