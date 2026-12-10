#!/bin/sh
# Way A4: the way, the base, the way again: two pairs, the first against
# the base's run of this round.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
sh ./count.sh 0b4eb09c 5b834968 4a "$SET" end || exit 1
sh ./count.sh 0b4eb09c 5b834968 4 "$SET" "base end"
