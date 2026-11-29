## 1. The proposal

- [x] 1.1 The proposal, the design and the tasks, approved by the
      maintainer. Check: `openspec validate parquet-forward-gaps
      --strict`; `.github/scripts/check-specs.sh`

## 2. The reader

- [x] 2.1 The forward reader goes on past a gap with no selected row;
      the module's documentation and the design of `parquet-fdw` say
      what a gap is; the tests of the design's "The count of
      decompressions in a test", the first failing on the base. Check:
      `make rust-check`; the suites; mutants of the changed lines

## 3. The count

- [ ] 3.1 Count as the design's measurement plan says, against 1.1.
      Keep the report under `docs/benchmarks/`. Check:
      `.github/scripts/check-specs.sh`

## 4. The close

- [ ] 4.1 The roadmap loses `agg-q23-grouping`, and what the design
      leaves out becomes findings of "Not placed". The change's folder
      is deleted. Check: `openspec validate --specs --strict`;
      `.github/scripts/check-specs.sh`
- [ ] 4.2 The pull request's description, as CONTRIBUTING.md asks of a
      pull request that closes a change.
