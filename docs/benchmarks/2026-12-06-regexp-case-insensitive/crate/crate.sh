#!/bin/zsh
# rci31-crate.sh <steps|cycles>: the crate alone over the family's columns, task 3.1.
# steps: build with --features steps, the default budget; cycles: the release build under sudo (his).
mode=$1
R=~/git/tessera-roadmap-regexp
D=$R/target/rci31/crate
cd $R || exit 1
if [[ $mode == steps ]]; then
  T=(cargo run --release --locked -q -p pg-regex-check --features steps -- count --steps --budget 125506000)
else
  T=(sudo -n $R/target/release/pg-regex-check count)
fi
run() { echo "== $*"; $T "$@" 2>&1; echo "exit $?"; }
C=(--cases $D/c.txt); U=(--cases $D/cutf8.txt)
# Filters over u: without case and the twin with case.
run --lines --filter $C --pattern '/(?:PHOTO|VIDEO)/' --pattern '^HTTPS?://(?:WWW\.)?([^/]+)/.*$' --pattern 'PHOTO' $D/u.txt
run --lines --filter --pattern '/(?:photo|video)/' --pattern '^https?://(?:www\.)?([^/]+)/.*$' --pattern 'photo' $D/u.txt
run --lines --filter $U --pattern '/(?:PHOTO|VIDEO)/' $D/u.txt
# Beyond ASCII over v.
run --lines --filter $U --pattern 'ſite1' --pattern 'Site1' $D/v.txt
# g: every match.
run --lines --every $C --pattern '[^A-Z]+' --replacement ' ' $D/u.txt
run --lines --every --pattern '[^a-z]+' --replacement ' ' $D/u.txt
# The match of regexp_match's piece, an empty replacement.
run --lines $C --pattern '^(HTTPS?)://(?:WWW\.)?[^/]+/([A-Z]+)' --replacement '' $D/u.txt
run --lines --pattern '^(https?)://(?:www\.)?[^/]+/([a-z]+)' --replacement '' $D/u.txt
if [[ $mode == cycles ]]; then
  run --compile --filter $C --pattern '/(?:PHOTO|VIDEO)/' --pattern 'PHOTO' --pattern '^HTTPS?://(?:WWW\.)?([^/]+)/.*$'
  run --compile --filter --pattern '/(?:photo|video)/' --pattern 'photo' --pattern '^https?://(?:www\.)?([^/]+)/.*$'
  run --compile --filter $U --pattern 'ſite1' --pattern 'Site1'
  run --compile $C --pattern '^(HTTPS?)://(?:WWW\.)?[^/]+/([A-Z]+)' --replacement ''
  run --compile --pattern '^(https?)://(?:www\.)?[^/]+/([a-z]+)' --replacement ''
fi
