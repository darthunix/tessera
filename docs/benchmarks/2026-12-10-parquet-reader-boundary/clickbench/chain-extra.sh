#!/bin/sh
# The plan's other runs after way A6 (b77caedf): Q2 counted again in two
# pairs, its base's last run an outlier; Q3 and Q21 with Tessera off, two
# pairs; Q3 and Q13 with four workers, one pair; pg_duckdb's counts of
# the set; the answers of the set, on and pg_duckdb against off.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
B=0b4eb09c; E=b77caedf
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
sh ./extra.sh $B $E q2a 2 "base end" || exit 1
sh ./extra.sh $B $E q2b 2 "base end" || exit 1
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off1 "3 21" "base end" || exit 1
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off2 "3 21" "base end" || exit 1
WORKERS=4 sh ./extra.sh $B $E w4 "3 13" "base end" || exit 1
MODE=duckdb sh ./extra.sh $B $E duck "$SET" end || exit 1
cd $HOME/git/tessera-rb-count && git switch -q --detach $E || exit 1
PG_SYSROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk \
PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config \
cargo clickbench check --work-mem 2GB --files $HOME/git/tessera-duckdb/target/clickbench-one/hits.parquet \
    --queries 1,2,3,4,6,7,8,11,12,13,20,21,22,23,24,25,26,27,34,37,38,39,40,41,42,43 \
    > /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc/check-a6.log 2>&1
echo "check rc=$? -> rbc/check-a6.log" | tee -a /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc/runs.txt
