#!/bin/sh
# Tries of the ClickBench queries in one mode, appended to
# <out>/times.csv as "mode,query,try,seconds" (seconds "null" on an
# error or a timeout). The result of try 1 goes to <out>/<mode>/qNN.txt.
#   run.sh <out> <mode> <first try> <last try> <query numbers...>
# Queries are numbered from 0, as lines of queries.sql.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$1 MODE=$2 FIRST=$3 LAST=$4
shift 4
mkdir -p "$OUT/$MODE"
for q in "$@"; do
    query=$(sed -n "$((q + 1))p" "$HERE/queries.sql")
    t=$FIRST
    while [ "$t" -le "$LAST" ]; do
        res=$OUT/$MODE/q$(printf %02d "$q").try$t
        printf '%s\n' "$query" | "$HERE/query.sh" "$MODE" > "$res.txt" 2> "$res.err"
        echo "$MODE,$q,$t,$(tail -n 1 "$res.err")" >> "$OUT/times.csv"
        [ "$t" -eq 1 ] || rm -f "$res.txt"
        t=$((t + 1))
    done
done
