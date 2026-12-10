#!/bin/sh
# parquet-reader-boundary 2.8, the paths: each query of the set under
# EXPLAIN (ANALYZE, TIMING off) on one side, Tessera serial, work_mem
# 2GB, so that Row Groups Skipped and Values Decoded can be compared
# base against end. Arguments: REV OUT.
W=$HOME/git/tessera-rb-count
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
P=$HOME/git/tessera-duckdb/target/pg19/bin
HITS=$HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet
Q=$HOME/git/tessera-rb-count/target/bench-runs/clickbench-nD6ug3/queries.sql
git -C $W switch -q --detach $1 || exit 1
[ "$(git -C $W rev-parse HEAD)" = "$(git -C $W rev-parse $1)" ] || exit 1
(cd $W && cargo clickbench setup --files $HITS) > $2.setup.log 2>&1 || exit 1
{
  echo "-- EXPLAIN (ANALYZE, TIMING off) of the set at $(git -C $W rev-parse --short=8 HEAD), work_mem 2GB, no workers"
  for q in 1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43; do
    echo "Q$q"
    sql=$(sed -n "${q}p" $Q)
    $P/psql -h /tmp -p 5439 -X -q clickbench -c "SET search_path = fdw, public" -c "SET work_mem = '2GB'" \
      -c "SET max_parallel_workers_per_gather = 0" -c "EXPLAIN (ANALYZE, TIMING off, SUMMARY off) $sql"
  done
} > $2 2>&1
(cd $W && cargo clickbench stop) >> $2.setup.log 2>&1
