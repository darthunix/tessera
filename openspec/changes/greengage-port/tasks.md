## 0. How the work went

Tasks 1 to 11 were done before this change was written, on the branch
`greengage-7`, rebased onto `main` as `greengage-main`, whose ids the
tasks name. Each is a series of commits, and each commit built on
Greengage 7 and on PostgreSQL. Since the CI job of task 7.2, every
commit passed `make installcheck` on a demo cluster of three primaries
and CI's jobs. Tasks 12 and 13 are this change. A check that names the
cluster runs with Greengage's environment sourced (`greengage_path.sh`,
`gpdemo-env.sh`).

## 1. The build

- [x] 1.1 Build against Greengage 7 beside PostgreSQL: the runtime, the
      kernels and the nodes there, the shims of `compat.h` and
      `heap_deform.h`, the core known by what it has (251adad9,
      07f78201, 0cdda480, f2bc7100, 51e8a19c, 67bc078a, 29b49d47,
      ba9b5f30, 9a245c71, 135b1423, da2b0fcf, 56b3da05, a80950fa,
      9e4b5d09, 03f3fa99). Check: `make
      PG_CONFIG=<greengage>/bin/pg_config`; `make` on PostgreSQL.
- [x] 1.2 The kernels read Greengage's varlena headers, and check the
      byte order at load (5059a587, 9d858406, e5e057e8, c6a55636).
      Check: `cargo test --locked -p tessera-kernels -p tessera-capi
      --features network-varlena`.

## 2. The plan and the settings

- [x] 2.1 Tessera's settings sent to the segments (10bfda0a). Check:
      `make installcheck`, the suite `settings`.
- [x] 2.2 Tessera and GPORCA together refused (af5b7788). Check: the
      suite `orca`.

## 3. The scans

- [x] 3.1 `TessHeapScan` over Greengage's heap, its costs by one
      segment's rows (0d307595, b7030ad2, 4304e83c, b1c81a40). Check:
      the suite `scan`.
- [x] 3.2 `TessPack` reads append-optimized blocks itself, through the
      core's scan primitives (9636fcb2, f9ee5431, 20bf9e7c, c031f668,
      6235bd08, d3a90053, 5f9b13df, f3fe1590, 1ac31319, 42d89197,
      a5410c47, 41fe7653). Check: the suites `ao_reader` and `scan`.
- [x] 3.3 `TessAppend` and pruning on Greengage (2b2a176d, 38488e0f,
      9f3432e1, 675c232f, 6c7c361f). Check: the suites `scan` and
      `join`.

## 4. The grouping

- [x] 4.1 `TessAgg` in both stages, memory by the query's share, the
      core's aggregates in both stages (32c1f0ce, f1bab907, 9152e78a,
      85c06116, d3a4d340). Check: the suite `agg`.
- [x] 4.2 `TessAgg` in Greengage's stages of a `DISTINCT` aggregate,
      alone and beside others, and where the core kept one stage
      (a6e30095, 2fe97952, 05084e81, d2dcc81f, 5293263a). Check: the
      suite `agg`.

## 5. The joins

- [x] 5.1 `TessHashJoin` over the core's Motions: its planner, the
      order of its children, its squelch and its memory (e0984f35,
      4f18c300, 1bb2a199, f15d4ce1, f5cc31d3, e7ab6964, a53655a1,
      822f682d, 57a04ea6, cea8d8d1). Check: the suite `join`.
- [x] 5.2 Greengage's semi join as an inner join under the core's
      `Unique`, a row's id carried (05c79d1a, 6c3c5d0b). Check: the
      suite `join`.

## 6. Sorts and limits

- [x] 6.1 `TessLimit` in place of the preliminary limit, squelching its
      subtree; a top-N's room by its memory; the limit below a
      volatile column's `Result` (7a0f49ea, 038cf127, dd6abf4c,
      e551a848, cd639a32, 36f095c9). Check: the suite `sort_limit`.

## 7. Tests and CI

- [x] 7.1 `make installcheck` runs the suites of `test/greengage` on a
      cluster: settings, scan, aggregation, join, sort and limit,
      nodes read again, temporary files; autovacuum off (5c0b60a3,
      fcd6c37c, 124ec719, dfbe8938, bc4fe570, 12dccfb6, 0c6e2649,
      6499a2d0, 6d1562f2, 7266df9f, 256862a6). Check: `make
      installcheck`.
- [x] 7.2 CI: the kernels with Greengage's headers, the suites on a
      demo cluster, the suites under ASan, a block for each chunk, a
      fault on purpose (e2dde39c, 9a0f3558, 27efadb1, 26704e08,
      e64fc68d). Check: the jobs `greengage` and `greengage-asan`.

## 8. Set operations

- [x] 8.1 `UNION`, `INTERSECT` and `EXCEPT` through `TessAgg`
      (b780cff8, 3ab7423f, a18bca14, 338945a9, 9eeb9070). Check: the
      suite `setop`.

## 9. Kernels

- [x] 9.1 The regular expressions and `EXTRACT` of PostgreSQL 12 on the
      segments (501657dd, aa74731c, 929ca9e0, e43522a2). Check: the
      suites `regexp` and `scan`.

## 10. Memory

- [x] 10.1 Spill files as workfiles (5fc374f8). Check: the suite
      `memory`.

## 11. Tools and the run

- [x] 11.1 `cargo tpch` and `cargo clickbench` attach to a running
      cluster, with Greengage's planner, memory and append-optimized
      storage; the golden plans; the warning of the UDP interconnect
      (d506cef1, f0927b73, 5a4aefe1, 72f4175c, 6fc8036e). Check:
      `cargo tpch check --attach <port> --storage ao-column`.
- [x] 11.2 The guide with a plan and a quick start, and the run of
      2026-12-10 (ac53c992). Check: `.github/scripts/check-specs.sh`.

## 12. The change

- [x] 12.1 The proposal, the design, the tasks and the spec of
      `greengage`. Check: `openspec validate greengage-port --strict`;
      `.github/scripts/check-specs.sh`.

## 13. The close

- [x] 13.1 The design of the capability `greengage`, in
      `openspec/specs/greengage/design.md`, in a commit of its own.
      Check: `.github/scripts/check-specs.sh`.
- [ ] 13.2 The change closed, once the maintainer approves the
      outcome: its spec to `openspec/specs/greengage`, the designs of
      the capabilities it touched, the roadmap's entries of what is
      left, the folder deleted. Check: `openspec validate --strict`;
      `.github/scripts/check-specs.sh`;
      `.github/scripts/check-contracts.sh origin/main`.
