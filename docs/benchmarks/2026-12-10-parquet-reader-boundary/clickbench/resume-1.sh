#!/bin/sh
# Round 1 resumed after a quiet check ended it: the base's queries left,
# then the end's.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
sh ./count.sh 0b4eb09c 557a961a 1 "4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43" base || exit 1
sh ./count.sh 0b4eb09c 557a961a 1 "1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43" end
