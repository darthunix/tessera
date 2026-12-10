#!/bin/sh
# Way A7: Tessera off on Q3 and Q21 in two pairs, then the set in two
# pairs, both against the base's run of the last round. Run only after
# the other sessions' "старт".
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
B=0b4eb09c; E=610dc0ca
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off7c "3 21" "base end" || exit 1
MODE=off TIMEOUT=45 sh ./extra.sh $B $E off7d "3 21" "base end" || exit 1
sh ./count.sh $B $E 7a "$SET" end || exit 1
sh ./count.sh $B $E 7 "$SET" "base end"
# Q2's control: macOS malloc without its deferred reclaim, whose clock
# reads Q2's profile of the way showed in the frees of Arrow's buffers.
MallocDeferredReclaim=0 sh ./count.sh $B $E q2r1 2 "base end" || exit 1
MallocDeferredReclaim=0 sh ./count.sh $B $E q2r2 2 "base end"
