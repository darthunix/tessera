#!/bin/sh
# Way A2: its first pair against the base's first, then a second pair.
cd /Users/darthunix/.claude/jobs/b2ad9dba/tmp/rbc
SET="1 2 3 4 6 7 8 11 12 13 20 21 22 23 24 25 26 27 34 37 38 39 40 41 42 43"
sh ./count.sh 0b4eb09c 4deea5b8 1a "$SET" end || exit 1
sh ./count.sh 0b4eb09c 4deea5b8 2 "$SET" "base end"
