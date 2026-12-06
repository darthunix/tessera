#!/bin/sh
# Key-only scans counted by pg_pmu as cargo clickbench counts a query:
# one connection, one warm-up, five readings, Tessera on, no workers,
# work_mem 2GB; then the queries themselves by cargo clickbench.
S=$1
P=$HOME/git/tessera-duckdb/target/pg19/bin/psql
W=$HOME/git/tessera-agg-count-floor
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 60 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|miri|codex/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    [ $n -ge 2 ] || echo "never quiet: $busy" | tee -a $S/runs.txt
}
date | tee -a $S/runs.txt
while IFS='|' read -r label query; do
    quiet
    stmt="EXPLAIN (ANALYZE, PMU, VERBOSE, TIMING off, BUFFERS off, SUMMARY off, FORMAT JSON) SELECT public.bench_exec(\$q\$$query\$q\$)"
    {
        echo "SET search_path = fdw; SET tessera.enable = on; SET max_parallel_workers_per_gather = 0; SET work_mem = '2GB'; SET statement_timeout = 120000;"
        for i in 1 2 3 4 5 6; do echo "$stmt;"; done
    } | $P -X -q -At -h /tmp -p 5439 -d clickbench > $S/proxy-$label.json 2> $S/proxy-$label.err
    echo "$(date +%T) proxy $label rc=$?" | tee -a $S/runs.txt
done < $S/proxies.txt
quiet
(cd $W && PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config cargo clickbench run --mode on --counters --tries 5 --workers 0 --work-mem 2GB --no-install --keep-running --queries 10,13,15,16,17,19,31,32,33,34,36 --files $HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet) > $S/queries.log 2>&1
echo "$(date +%T) queries rc=$?" | tee -a $S/runs.txt
date | tee -a $S/runs.txt
echo done | tee -a $S/runs.txt
