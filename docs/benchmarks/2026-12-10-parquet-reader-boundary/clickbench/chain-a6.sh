#!/bin/sh
# Way A6: the way, the base, the way again: two pairs, both against the
# base's run of this round. Run only on the user's word.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
sh ./count.sh 0b4eb09c b77caedf 6a "$SET" end || exit 1
sh ./count.sh 0b4eb09c b77caedf 6 "$SET" "base end"
