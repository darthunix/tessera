#!/bin/zsh
# crate.sh <steps|cycles>: the crate alone over the family's columns,
# task 3.1 of regexp-constraints. The patterns of the new cases of
# constraints and of their twins, each under the classes of its case's
# collation that `pg-regex-check classes` wrote to
# crate/classes-<collation>.txt, as the step gives them: none to a
# pattern that names no class and reads no bound, and `alnum` of
# pg_c_utf8 over ASCII alone to one whose bounds alone read it, which
# the tool picks by itself; and \Y beside a{0} under C over two files of
# characters of two to four bytes, one drawn at random, one repeated.
# steps: a build with --features steps, the default budget, no counters.
# cycles: the release build without the feature, under sudo (his); the
# script builds it first as the user, then counts the same calls at the
# same budget and, with --compile, the compiling of each pattern by its
# case's classes, taken or refused, the step's first try before it.
mode=$1
R=~/git/tessera-regexp-constraints
D=$R/target/rcon31/crate
cd $R || exit 1
export PG_CONFIG=$R/target/pg19/bin/pg_config PG_SYSROOT=$(xcrun --show-sdk-path)
if [[ $mode == steps ]]; then
  cargo build --release --locked -q -p pg-regex-check --features steps || exit 1
  T=($R/target/release/pg-regex-check count --steps)
elif [[ $mode == cycles ]]; then
  # A build with the feature steps counts no cycles: build without it.
  cargo build --release --locked -q -p pg-regex-check || exit 1
  T=(sudo -n $R/target/release/pg-regex-check count)
else
  echo "usage: crate.sh steps|cycles" >&2; exit 2
fi
run() { echo "== $*"; $T "$@" 2>&1; echo "exit $?"; }
# The calls at the setting's default, tessera.regexp_call_budget, in the
# tool's unit; --compile takes no budget.
calls() { run --budget 125506000 "$@"; }
C=(--classes $D/classes-C.txt)
U=(--classes $D/classes-pg_c_utf8.txt)
TRIM='^\s+|\s+$'
Q29='^https?://(?:www\.)?([^/]+)/.*$'
Q29_AZ='\Ahttps?://(?:www\.)?([^/]+)/.*\Z'

# regexp_trim_g and regexp_trim_utf8_g: every match over p; their twin
# regexp_trim_twice, two first matches, each over p as it is.
calls --lines --every $C --pattern "$TRIM" --replacement '' $D/p.txt
calls --lines --every $U --pattern "$TRIM" --replacement '' $D/p.txt
calls --lines $C --pattern '^\s+' --pattern '\s+$' --replacement '' $D/p.txt
# regexp_trim_url_g and its twin regexp_trim_url_twice over v.
calls --lines --every $C --pattern "$TRIM" --replacement '' $D/v.txt
calls --lines $C --pattern '^\s+' --pattern '\s+$' --replacement '' $D/v.txt
# regexp_word_bound, regexp_word_bound_utf8 and their twin regexp_word:
# filters over u.
calls --lines --filter $C --pattern '\yphoto\y' $D/u.txt
calls --lines --filter $U --pattern '\yphoto\y' $D/u.txt
calls --lines --filter --pattern 'photo' $D/u.txt
# regexp_word_bound_scripts, regexp_word_bound_absent and the twin
# regexp_word_absent: filters over s.
calls --lines --filter $U --pattern '\y[0-9]+\y' $D/s.txt
calls --lines --filter $U --pattern '\yphoto\y' $D/s.txt
calls --lines --filter --pattern 'photo' $D/s.txt
# regexp_anchor_branch and its twin regexp_slash_www: the first match
# over u.
calls --lines --pattern '(^|/)www\.' --replacement '\1' $D/u.txt
calls --lines --pattern '/www\.' --replacement '/' $D/u.txt
# regexp_q29_az and its twin regexp_q29, which name no collation: the
# first match over u.
calls --lines --pattern "$Q29_AZ" --pattern "$Q29" --replacement '\1' $D/u.txt
# \Y beside a{0} under C, every match, over the random file, whose
# threshold is read, and the repeated one.
calls --lines --every $C --pattern '\Y' --pattern 'a{0}' --replacement '' $D/random.txt
calls --lines --every $C --pattern '\Y' --pattern 'a{0}' --replacement '' $D/repeated.txt

if [[ $mode == cycles ]]; then
  # Compiling, each pattern by its case's classes, taken or refused,
  # after the step's first try with no class; those that name no class
  # and read no bound alone.
  run --compile $C --pattern "$TRIM" --pattern '^\s+' --pattern '\s+$' --replacement ''
  run --compile $U --pattern "$TRIM" --replacement ''
  run --compile --filter $C --pattern '\yphoto\y'
  run --compile --filter $U --pattern '\yphoto\y' --pattern '\y[0-9]+\y'
  run --compile --filter --pattern 'photo'
  run --compile --pattern '(^|/)www\.' --replacement '\1'
  run --compile --pattern '/www\.' --replacement '/'
  run --compile --pattern "$Q29_AZ" --pattern "$Q29" --replacement '\1'
  run --compile $C --pattern '\Y' --pattern 'a{0}' --replacement ''
fi
