#!/bin/sh
# Round 3 resumed after two stops for another session: the base's queries
# left and its Q27 again, then the way's second run.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
sh ./count.sh 0b4eb09c 22f0763d 3 "27 34 37 38 39 40 41 42 43" base || exit 1
sh ./count.sh 0b4eb09c 22f0763d 3 "1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43" end
