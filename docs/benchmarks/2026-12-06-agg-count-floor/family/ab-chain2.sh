#!/bin/sh
# agg-count-floor 6.1, the families again: anyagg by instructions and by
# cycles once more, aggfold by cycles, anykey by cycles once more; the
# candidate the branch's commit b5d4af4e, so that edits of the worktree's
# documents build nothing; one family a run under a deadline of 300 s,
# after a quiet check (no process but Claude, Codex, Miri or audiomxd
# above 60 % of a core, two checks 10 s apart).
S=/private/tmp/claude-501/-Users-darthunix-git-tessera/51dce43d-7914-466f-941b-3951ee6f6fd7/scratchpad/acfc
W=$HOME/git/tessera-agg-count-floor
export PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config
export PGPORT=5491
RUNS=$S/runs-ab2.txt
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
for spec in anyagg:instructions anyagg:cycles aggfold:cycles anykey:cycles; do
    f=${spec%%:*}
    m=${spec#*:}
    if [ "$m" = cycles ]; then metric=--cycles; else metric=; fi
    quiet
    cargo ab measure --base $B --candidate b5d4af4e --family $f --counters $metric \
        --deadline 300 > $S/ab2-$f-$m.log 2>&1
    rc=$?
    id=$(grep -o 'ab-[A-Za-z0-9]\{6\}' $S/ab2-$f-$m.log | head -1)
    echo "$(date +%T) $f $m -> $W/target/bench-runs/$id rc=$rc" | tee -a $RUNS
done
date | tee -a $RUNS
echo done | tee -a $RUNS
