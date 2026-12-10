#!/bin/sh
# Way A8: Tessera off on Q3 and Q21 in two pairs, then the set in two
# pairs, both against the base's run of the last round. Run only after
# the other sessions' "старт"/"ok".
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
B=0b4eb09c; E=c9cb7470
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off8a "3 21" "base end" || exit 1
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off8b "3 21" "base end" || exit 1
sh ./count.sh $B $E 8a "$SET" end || exit 1
sh ./count.sh $B $E 8 "$SET" "base end"
