#!/bin/sh
# agg-count-floor 6.1: bench/pg's families of grouping, base (the branch
# point) against the branch, cycles by pg_pmu, one family a run under a
# deadline of 300 s, after a quiet check (no process but Claude, Codex,
# Miri or audiomxd above 60 % of a core, two checks 10 s apart).
S=/private/tmp/claude-501/-Users-darthunix-git-tessera/51dce43d-7914-466f-941b-3951ee6f6fd7/scratchpad/acfc
W=$HOME/git/tessera-agg-count-floor
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
export PGPORT=5491
RUNS=$S/runs-ab.txt
quiet() {
    n=0; t=0
    until [ $n -ge 2 ] || [ $t -ge 60 ]; do
        busy=$(ps -A -o pcpu=,comm= | awk '$1 > 60 && $2 !~ /claude|miri|codex|audiomxd/')
        if [ -z "$busy" ]; then n=$((n+1)); else n=0; fi
        t=$((t+1)); sleep 10
    done
    [ $n -ge 2 ] || echo "never quiet: $busy" | tee -a $RUNS
}
cd $W || exit 1
B=$(git merge-base origin/main HEAD)
date | tee -a $RUNS
pmset -g batt | head -1 | tee -a $RUNS
for f in wordkey anyagg anykey aggfold; do
    quiet
    cargo ab measure --base $B --family $f --counters --cycles --deadline 300 > $S/ab-$f.log 2>&1
    rc=$?
    id=$(grep -o 'ab-[A-Za-z0-9]\{6\}' $S/ab-$f.log | head -1)
    echo "$(date +%T) $f -> $W/target/bench-runs/$id rc=$rc" | tee -a $RUNS
done
date | tee -a $RUNS
echo done | tee -a $RUNS
