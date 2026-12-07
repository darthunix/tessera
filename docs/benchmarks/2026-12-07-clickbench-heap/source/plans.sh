#!/bin/sh
# EXPLAIN (COSTS OFF) of every query in every mode, into <out>/plans-<mode>.txt.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/modes.sh"
OUT=$1
for m in core tessera; do
    : > "$OUT/plans-$m.txt"
    i=0
    while IFS= read -r q; do
        { echo "@@ Q$i $m"; { mode_settings $m; echo "EXPLAIN (COSTS OFF) $q"; } | $PSQL -X -q 2>&1; } >> "$OUT/plans-$m.txt"
        i=$((i + 1))
    done < "$HERE/queries.sql"
done
