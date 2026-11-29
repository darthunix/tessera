#!/bin/sh
# parquet-forward-gaps 3.1: ClickBench by pg_pmu counters, Tessera serial,
# work_mem 2GB, base (the proposal's commit) against end (the change's
# commit), the set of queries in turns: base, end, base, end. Before each
# run a quiet check: two checks 10 s apart with no process above 60 % of
# a core but this agent's and Codex's, a run not made past 20 minutes
# without one. The third pair of Q22 and Q24, five readings a run. Arguments: BASE END.
BASE=$1
END=$2
S=$SCRATCH
W=tessera-cb-prof
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$S/pg19-count/bin/pg_config
HITS=tessera-duckdb/target/clickbench-one/hits.parquet
RUNS=$S/fg-count-runs.txt
QUERIES="22 24"
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 120 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|codex/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    if [ $n -lt 2 ]; then echo "never quiet, not run: $busy" | tee -a $RUNS; exit 1; fi
}
pmset -g batt | head -1 | tee -a $RUNS
for round in 3; do
    for side in base end; do
        if [ $side = base ]; then rev=$BASE; else rev=$END; fi
        git -C $W switch -q --detach $rev || exit 1
        [ "$(git -C $W rev-parse HEAD)" = "$(git -C $W rev-parse $rev)" ] || exit 1
        for q in $QUERIES; do
            case $q in 23) tries=2 ;; *) tries=5 ;; esac
            quiet
            log=$S/fg-count-$side-$round-Q$q.log
            (cd $W && cargo clickbench run --mode on --counters --tries $tries --workers 0 \
                --work-mem 2GB --queries $q --files $HITS) > $log 2>&1
            rc=$?
            dir=$(grep '^results:' $log | grep -o 'clickbench-[A-Za-z0-9]\{6\}' | tail -1)
            echo "$side $round Q$q $(git -C $W rev-parse --short=8 HEAD) -> $W/target/bench-runs/$dir rc=$rc" | tee -a $RUNS
        done
    done
done
echo done | tee -a $RUNS
