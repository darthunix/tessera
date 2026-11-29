#!/bin/sh
# ClickBench, every query, Tessera (work_mem 2GB: hash_mem 4GB, no
# workers) against pg_duckdb (max_memory 4GB, one thread), by pg_pmu
# counters, one query a run, after a quiet minute (no process but Claude
# or Miri above 60 % of a core). Q23, Q29, Q34 and Q35 one try each.
S=$SCRATCH
W=tessera-cb-prof
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$S/pg19-count/bin/pg_config
HITS=tessera-duckdb/target/clickbench-one/hits.parquet
RUNS=$S/cb-full-4gb-runs.txt
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 120 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|miri|codex/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    [ $n -ge 2 ] || echo "never quiet: $busy" | tee -a $RUNS
}
pmset -g batt | head -1 | tee -a $RUNS
for q in $(seq 8 43); do
    case $q in 23|29|34|35) tries=1 ;; *) tries=5 ;; esac
    for m in on duckdb; do
        if [ $q = 8 ] && [ $m = on ]; then continue; fi
        quiet
        log=$S/cb-full-4gb-$m-Q$q.log
        (cd $W && cargo clickbench run --mode $m --counters --tries $tries --workers 0 \
            --work-mem 2GB --queries $q --files $HITS) > $log 2>&1
        rc=$?
        dir=$(grep -o 'clickbench-[A-Za-z0-9]\{6\}' $log | tail -1)
        echo "$m Q$q -> $W/target/bench-runs/$dir rc=$rc" | tee -a $RUNS
    done
done
echo done | tee -a $RUNS
