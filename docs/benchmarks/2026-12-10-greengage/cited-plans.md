# Plans cited by greengage.md

Taken at 1434d5a7 on 2026-12-11 with `EXPLAIN (COSTS off)`, on the
cluster of the run, with `optimizer` off.
[greengage.md](../../greengage.md) shows them without their keys and
filters.

## Q01 over `lineitem` append-optimized by column

With the run's `statement_mem` of 1 GB and `work_mem` of 256 MB, and
`tessera.enable` on:

```
 Gather Motion 3:1  (slice1; segments: 3)
   Merge Key: l_returnflag, l_linestatus
   ->  Custom Scan (TessSort)
         Sort Key: l_returnflag, l_linestatus
         ->  Custom Scan (TessAgg)
               Group Key: l_returnflag, l_linestatus
               Partial Mode: Finalize
               ->  Custom Scan (TessPack)
                     ->  Redistribute Motion 3:3  (slice2; segments: 3)
                           Hash Key: l_returnflag, l_linestatus
                           ->  Custom Scan (TessAgg)
                                 Group Key: l_returnflag, l_linestatus
                                 Partial Mode: Partial
                                 ->  Custom Scan (TessFilter) on lineitem
                                       Batch Filter: (l_shipdate <= '1998-09-02 00:00:00'::timestamp without time zone)
                                       ->  Custom Scan (TessPack)
                                             ->  Seq Scan on lineitem
 Optimizer: Postgres-based planner
```

With it off:

```
 Gather Motion 3:1  (slice1; segments: 3)
   Merge Key: l_returnflag, l_linestatus
   ->  Sort
         Sort Key: l_returnflag, l_linestatus
         ->  Finalize HashAggregate
               Group Key: l_returnflag, l_linestatus
               ->  Redistribute Motion 3:3  (slice2; segments: 3)
                     Hash Key: l_returnflag, l_linestatus
                     ->  Partial HashAggregate
                           Group Key: l_returnflag, l_linestatus
                           ->  Seq Scan on lineitem
                                 Filter: (l_shipdate <= '1998-09-02 00:00:00'::timestamp without time zone)
 Optimizer: Postgres-based planner
```

## The join of the quick start

The tables `demo` and `dim` as greengage.md makes them, in a new
database, with the server's own memory settings and `tessera.enable`
on:

```
 Gather Motion 3:1  (slice1; segments: 3)
   ->  Custom Scan (TessAgg)
         Group Key: d.name
         Partial Mode: Finalize
         ->  Custom Scan (TessPack)
               ->  Redistribute Motion 3:3  (slice2; segments: 3)
                     Hash Key: d.name
                     ->  Custom Scan (TessAgg)
                           Group Key: d.name
                           Partial Mode: Partial
                           ->  Custom Scan (TessHashJoin)
                                 Hash Cond: (f.x = d.x)
                                 ->  Custom Scan (TessPack)
                                       ->  Seq Scan on demo f
                                 ->  Custom Scan (TessPack)
                                       ->  Broadcast Motion 3:3  (slice3; segments: 3)
                                             ->  Custom Scan (TessHeapScan) on dim d
 Optimizer: Postgres-based planner
```
