#!/bin/sh
# agg-count-floor 6.1: ClickBench queries of the top-N form and the
# ones that sort by a distinct count, base (origin/main) against the
# branch, Tessera on, and pg_duckdb beside, by pg_pmu counters, one
# query a run, the three in turns, after a quiet check (no process but
# Claude, Codex, Miri or audiomxd above 60 % of a core, two checks
# 10 s apart). Q34 and Q35 one try each, as the count of 2026-12-03.
S=/private/tmp/claude-501/-Users-darthunix-git-tessera/51dce43d-7914-466f-941b-3951ee6f6fd7/scratchpad/acfc
B=$HOME/git/tessera-acf-base
W=$HOME/git/tessera-agg-count-floor
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
HITS=$HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet
RUNS=$S/runs.txt
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 120 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|miri|codex|audiomxd/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    [ $n -ge 2 ] || echo "never quiet: $busy" | tee -a $RUNS
}
date | tee -a $RUNS
pmset -g batt | head -1 | tee -a $RUNS
echo "base $(git -C $B rev-parse --short HEAD) branch $(git -C $W rev-parse --short HEAD)" | tee -a $RUNS
for q in 9 10 11 12 13 14 15 16 17 19 31 32 33 34 35 36 37 38 39 40 41; do
    case $q in 34|35) tries=1 ;; *) tries=5 ;; esac
    for side in base branch duckdb; do
        case $side in base) dir=$B; m=on ;; branch) dir=$W; m=on ;; duckdb) dir=$W; m=duckdb ;; esac
        quiet
        log=$S/cb-$side-Q$q.log
        (cd $dir && cargo clickbench run --mode $m --counters --tries $tries --workers 0 \
            --work-mem 2GB --queries $q --files $HITS) > $log 2>&1
        rc=$?
        id=$(grep -o 'clickbench-[A-Za-z0-9]\{6\}' $log | tail -1)
        echo "$(date +%T) $side Q$q -> $dir/target/bench-runs/$id rc=$rc" | tee -a $RUNS
    done
done
date | tee -a $RUNS
echo done | tee -a $RUNS
