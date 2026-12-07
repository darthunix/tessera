#!/bin/sh
# One try of one query, as ClickBench's postgresql/query runs it: a new
# psql (a new backend) for every try, the time from psql's \timing, the
# result sent to the client. Reads the query on stdin.
#   query.sh <mode>     mode: core | tessera | duckdb
# Stdout: the result. Stderr, last line: the time in seconds, or "null"
# on an error or a timeout (the error goes to stderr before it).
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/modes.sh"
settings=$(mode_settings "$1") || exit 1
query=$(cat)
out=$(printf '%s\n\\timing on\n%s\n' "$settings" "$query" |
    $PSQL -X -q -t 2>&1)
if printf '%s\n' "$out" | grep -q -E '^(psql:.*)?ERROR|psql: error'; then
    printf '%s\n' "$out" | grep -E 'ERROR|error' >&2
    echo null >&2
    exit 0
fi
printf '%s\n' "$out" | grep -v '^Time:'
ms=$(printf '%s\n' "$out" | sed -n 's/^Time: \([0-9.]*\) ms.*/\1/p' | tail -n 1)
if [ -z "$ms" ]; then
    echo "no timing in psql output" >&2
    echo null >&2
    exit 0
fi
awk -v ms="$ms" 'BEGIN { printf "%.3f\n", ms / 1000 }' >&2
