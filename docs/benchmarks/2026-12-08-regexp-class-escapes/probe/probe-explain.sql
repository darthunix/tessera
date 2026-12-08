\set ON_ERROR_STOP on
EXPLAIN (ANALYZE, PMU, BUFFERS off, COSTS off) SELECT rce31_probe.class_ranges(:'coll', :'class');
