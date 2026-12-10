#!/bin/sh
# parquet-reader-boundary 2.8: ClickBench by pg_pmu counters, Tessera
# serial, work_mem 2GB, the base (main's code, the branch point) against
# the end of stage 1. One round: the set on the base, then on the end.
# Before each run a quiet check: two checks 10 s apart with no process
# above 60 % of a core but this agent's and Codex's; each run waits up
# to two hours for one, since another session's Miri holds a core for
# most of an hour at a time. Five readings a run after one that warms
# up. Arguments: BASE END ROUND [QUERIES [SIDES]]; MODE, WORKERS and
# TRIES from the environment, on, 0 and 5 by default.
BASE=$1
END=$2
ROUND=$3
QUERIES=${4:-"1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"}
SIDES=${5:-"base end"}
S=/Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
W=$HOME/git/tessera-rb-count
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
HITS=$HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet
RUNS=$S/runs.txt
LIMIT=720
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge $LIMIT ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|codex/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    if [ $n -lt 2 ]; then echo "never quiet, not run: $busy" | tee -a $RUNS; exit 1; fi
}
pmset -g batt | head -1 | tee -a $RUNS
for side in $SIDES; do
    if [ $side = base ]; then rev=$BASE; else rev=$END; fi
    git -C $W switch -q --detach $rev || exit 1
    [ "$(git -C $W rev-parse HEAD)" = "$(git -C $W rev-parse $rev)" ] || exit 1
    for q in $QUERIES; do
        quiet
        log=$S/$side-$ROUND-Q$q.log
        (cd $W && cargo clickbench run --mode ${MODE:-on} --counters --tries ${TRIES:-5} --workers ${WORKERS:-0} --timeout ${TIMEOUT:-300} \
            --work-mem 2GB --queries $q --files $HITS) > $log 2>&1
        rc=$?
        dir=$(grep '^results:' $log | grep -o 'clickbench-[A-Za-z0-9]\{6\}' | tail -1)
        echo "$side $ROUND Q$q ${MODE:-on} w${WORKERS:-0} $(git -C $W rev-parse --short=8 HEAD) -> $W/target/bench-runs/$dir rc=$rc" | tee -a $RUNS
    done
done
echo "round $ROUND done" | tee -a $RUNS
