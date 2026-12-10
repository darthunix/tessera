#!/bin/sh
# Profile one ClickBench query on the build installed: the query run again
# and again on one connection, its backend sampled 6 s at 1 ms.
# Arguments: QUERY-NUMBER OUT-FILE.
P=$HOME/git/tessera-duckdb/target/pg19/bin
D=/Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
SQL=$(sed -n "${1}p" $HOME/git/tessera-rb-count/target/bench-runs/clickbench-nD6ug3/queries.sql)
{
  echo "${PRE:-} SET search_path = fdw, public; SET work_mem = '2GB'; SET max_parallel_workers_per_gather = 0;"
  for i in $(seq 1 200); do echo "$SQL"; done
} > $D/loop.sql
$P/psql -h /tmp -p 5439 -q -X clickbench -f $D/loop.sql > /dev/null 2>&1 &
sleep 2
PID=$($P/psql -h /tmp -p 5439 -X -At clickbench -c "SELECT pid FROM pg_stat_activity WHERE datname = 'clickbench' AND state = 'active' AND pid <> pg_backend_pid() LIMIT 1")
sample $PID 6 1 -file $2 > /dev/null 2>&1
pkill -f "$D/loop.sql"
$P/psql -h /tmp -p 5439 -X -At clickbench -c "SELECT pg_terminate_backend($PID)" > /dev/null
echo "sampled $PID into $2"
