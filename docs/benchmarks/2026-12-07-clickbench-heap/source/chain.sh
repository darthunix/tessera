#!/bin/sh
# The run, as protocol.md fixes it: try 1 of every query in both modes,
# then tries 2..6 alternating by query, in three runs by query range.
# Before each run: power and the top of the processes, into power.txt.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$(dirname "$HERE")
note() {
    { echo "== $(date '+%H:%M:%S') $1"; pmset -g batt | head -1;
      ps -A -o pcpu,comm -r | head -5; } >> "$OUT/power.txt"
}
note "try 1, core"
sh "$HERE/run.sh" "$OUT" core 1 1 $(seq 0 42)
note "try 1, tessera"
sh "$HERE/run.sh" "$OUT" tessera 1 1 $(seq 0 42)
for range in "0 15" "16 31" "32 42"; do
    set -- $range
    note "tries 2..6, queries $1..$2"
    for q in $(seq "$1" "$2"); do
        sh "$HERE/run.sh" "$OUT" core 2 6 "$q"
        sh "$HERE/run.sh" "$OUT" tessera 2 6 "$q"
    done
done
note "end"
