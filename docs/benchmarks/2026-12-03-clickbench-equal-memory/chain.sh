#!/bin/sh
# ClickBench, every query, Tessera (work_mem 2GB: hash_mem 4GB, no
# workers) against pg_duckdb (max_memory 4GB, one thread), by pg_pmu
# counters, one query a run, the two modes in turns, after a quiet
# check (no process but Claude, Codex or Miri above 60 % of a core,
# two checks 10 s apart). Q23, Q29, Q34 and Q35 one try each, as the
# count of 2026-11-29.
S=$SCRATCH/cbf
W=$HOME/git/tessera-cb-full
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
HITS=$HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet
RUNS=$S/runs.txt
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 120 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|miri|codex/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    [ $n -ge 2 ] || echo "never quiet: $busy" | tee -a $RUNS
}
date | tee -a $RUNS
pmset -g batt | head -1 | tee -a $RUNS
(cd $W && make clean PG_CONFIG=$PG_CONFIG > /dev/null 2>&1)
for q in $(seq 1 43); do
    case $q in 23|29|34|35) tries=1 ;; *) tries=5 ;; esac
    for m in on duckdb; do
        quiet
        log=$S/cb-$m-Q$q.log
        (cd $W && cargo clickbench run --mode $m --counters --tries $tries --workers 0 \
            --work-mem 2GB --queries $q --files $HITS) > $log 2>&1
        rc=$?
        dir=$(grep -o 'clickbench-[A-Za-z0-9]\{6\}' $log | tail -1)
        echo "$(date +%T) $m Q$q -> $W/target/bench-runs/$dir rc=$rc" | tee -a $RUNS
    done
done
date | tee -a $RUNS
echo done | tee -a $RUNS
