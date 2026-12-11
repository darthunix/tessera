# Tessera on Greengage 7: TPC-H and ClickBench, 2026-12-10

The queries derived from TPC-H at scale factor 1 and the 43 queries of
ClickBench over 10 million rows, on a demo cluster of Greengage 7, the
tables in each of the three storages: heap, append-optimized by row
and by column. Tessera is compared with Greengage's own executor under
the same planner. These are the figures that
[greengage.md](../../greengage.md) and the [README](../../../README.md)
cite.

- **Tessera**: `greengage-7` at d54676eb, release, its libraries
  installed into the cluster's tree ([source.txt](source.txt), with
  their hashes).
- **Greengage**: the branch `tessera-7x` of a fork at 912e4628570.
  That is 7.x at 3ada1e4f82c, with three commits: the scan of
  append-optimized tables as pull request 695 proposed it before its
  merge, the fill of a Datum's empty bytes in `ao_column`, and a build
  fix for platforms without epoll. Built with `-O3`, without
  assertions.
- **Cluster**: a demo cluster of three primaries on one machine,
  without mirrors or a standby. The three segments share the
  machine's cores. `shared_buffers` 125 MB, autovacuum off. The
  interconnect runs over TCP: over UDP, on macOS, about one execution
  in twelve of a query whose slices exchange rows waits 250 ms more
  ([bench/tpch](../../../bench/tpch/README.md)).
- **Both modes** plan with PostgreSQL's planner, `optimizer` off, as
  Tessera needs. The base is Greengage's executor under that planner,
  not GPORCA. Mode `off` is `tessera.enable` off, mode `on` is
  `tessera.enable` on. `statement_mem` is 1 GB in both.
- **Machine**: Apple M5 Pro, 18 cores, 64 GB, on mains; the other
  sessions on the machine paused for the run.

## TPC-H

For each storage, `cargo tpch run --attach 7400 --sf 1 --storage
<storage>` ([bench/tpch](../../../bench/tpch/README.md)). The tool
loads the tables anew for the storage and analyzes them, with
`work_mem` 256 MB. Each answer must match the published one, and the
two modes must match each other. Then comes one warm-up and 11 pairs,
the mode that goes first alternating (ABBA). The time is taken on the
client. The ratio is the median with Tessera over the median without
it: below one, Tessera is faster.

| Storage   | on/off | Medians summed | Least       | Most        |
|-----------|-------:|----------------|-------------|-------------|
| heap      |  0.476 | 5.49 → 2.40 s  | 0.297 (Q17) | 1.016 (Q22) |
| ao-row    |  0.426 | 6.71 → 2.59 s  | 0.272 (Q17) | 0.799 (Q22) |
| ao-column |  0.366 | 4.02 → 1.33 s  | 0.204 (Q17) | 0.915 (Q22) |

The column on/off is the geometric mean of the 22 ratios, least and
most are the extremes among them, and the medians are summed off, then
on.

All 22 answers are the published ones in both modes, for every
storage. Every query is faster by more than 3 %, except Q22 over the
heap, which is even. Tessera's nodes ran in every query: the
participation files list them, with the share of the rows that
Tessera's scans read.

Per storage, the run's files are:

- the table with each query's medians and interval
  ([heap](tpch-heap.txt), [ao-row](tpch-ao-row.txt),
  [ao-column](tpch-ao-column.txt));
- the answers, `*-answers.txt`;
- Tessera's nodes in each plan, `*-participation.txt`;
- every reading, `*-timings.csv`.

Server settings: [pg_settings-tpch.txt](pg_settings-tpch.txt).

## ClickBench

The table `hits` comes from the 10 files `hits_0`, `hits_10`, ...,
`hits_90` of ClickBench's `athena_partitioned`, spread over the
segments at random. For each storage:

- `cargo clickbench check --attach 7400 --storage <storage>` compares
  the two modes' answers and records the plans with Tessera;
- `cargo clickbench run --attach 7400 --storage <storage> --mode off`,
  then the same with `--mode on`, run each query three times;
  `work_mem` is 64 MB.

The hot time is the lesser of tries 2 and 3, as ClickBench takes it.

| Storage   | on/off | Hot times summed | Least       | Most        |
|-----------|-------:|------------------|-------------|-------------|
| heap      |  0.631 | 44.8 → 25.2 s    | 0.117 (Q29) | 0.843 (Q20) |
| ao-row    |  0.322 | 91.9 → 29.6 s    | 0.110 (Q29) | 0.597 (Q24) |
| ao-column |  0.348 | 28.1 → 10.3 s    | 0.068 (Q7)  | 0.742 (Q34) |

The column on/off is the geometric mean of the 43 ratios of the hot
times, and the hot times are summed off, then on.

All 43 queries are faster by more than 3 % on every storage. The two
modes give the same answers. For seven queries, eight on ao-row, the
rows past a `LIMIT` tie: the rows each mode returns are among the
full result's.

Per storage, the run's files are:

- the tries and the hot time of each query in each mode,
  `clickbench-<storage>-off.txt` and `-on.txt`;
- the answers, `*-answers.txt`;
- the plans with Tessera, `*-plans.txt`.

[pg_settings-clickbench.txt](pg_settings-clickbench.txt) holds the
server's own settings. The tool sets `optimizer`, `statement_mem` and
`work_mem` in each query's session.

## Since the run

Two later commits of `greengage-7`, 7215c11d and 1434d5a7, change the
plans of a few small groupings:

- TPC-H Q05 and Q21;
- ClickBench Q22, Q23, Q41 and Q42.

Measured alone, by the medians of five runs before and after each
commit, those queries moved by 3 ms or less, Q05 2 ms slower. A run at
1434d5a7 was stopped after its first storage: its TPC-H over ao-row
gave 0.428, against 0.426 here. Single queries differ more between the
two runs, Q21 by 5 to 7 % in both modes alike, as each run loads and
analyzes the tables anew.

The plans and the times of the quick start in
[greengage.md](../../greengage.md) were taken at 1434d5a7 on
2026-12-11; [cited-plans.md](cited-plans.md) gives the plans in full.
The run keeps each TPC-H plan's nodes in its participation files, as
[the run of 2026-10-02](../2026-10-02-tpch/README.md) does, and the
ClickBench plans whole.
