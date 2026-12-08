#!/bin/zsh
# crate.sh <steps|cycles>: the crate alone over the family's columns,
# task 3.1 of regexp-class-escapes. The patterns of the new cases of
# classes and of their twins, each under the classes of its collation
# that `pg-regex-check classes` wrote to crate/classes-<collation>.txt.
# steps: a build with --features steps, the default budget, no counters.
# cycles: the release build without the feature, under sudo (his); the
# script builds it first as the user, then counts the calls and, with
# --compile, the compiling of each pattern under each collation's
# classes, taken or refused, the step's first try before it.
mode=$1
R=~/git/tessera-roadmap-regexp
D=$R/target/rce31/crate
cd $R || exit 1
export PG_CONFIG=$HOME/git/tessera-duckdb/target/pg19/bin/pg_config PG_SYSROOT=$(xcrun --show-sdk-path)
if [[ $mode == steps ]]; then
  cargo build --release --locked -q -p pg-regex-check --features steps || exit 1
  T=($R/target/release/pg-regex-check count --steps --budget 125506000)
elif [[ $mode == cycles ]]; then
  # A build with the feature steps counts no cycles: build without it.
  cargo build --release --locked -q -p pg-regex-check || exit 1
  T=(sudo -n $R/target/release/pg-regex-check count)
else
  echo "usage: crate.sh steps|cycles" >&2; exit 2
fi
run() { echo "== $*"; $T "$@" 2>&1; echo "exit $?"; }
C=(--classes $D/classes-C.txt)
U=(--classes $D/classes-pg_c_utf8.txt)
I=(--classes $D/classes-und-x-icu.txt)
# Six characters of \s under C written out, as regexp_space_g writes them.
SPACES=$'[ \t\n\x0B\f\r]+'
WORD='^(\w+)://(?:www\.)?[^/]+/(\w+)'
PIECE='^(https?)://(?:www\.)?[^/]+/([a-z]+)'
ALPHA='^(https?)://(?:www\.)?[^/]+/([:alpha:]+)'
ALPH='^(https?)://(?:www\.)?[^/]+/([:alph]+)'

# regexp_class_digits and its twin regexp_digits: the first match over x.
run --lines $C --pattern '\d+' --replacement '#' $D/x.txt
run --lines --pattern '[0-9]+' --replacement '#' $D/x.txt
# regexp_class_not_digits and its twin regexp_filter_not_digits: filters.
run --lines --filter $C --pattern '[[:digit:]]{3}' $D/x.txt
run --lines --filter --pattern '[0-9]{3}' $D/x.txt
# regexp_class_space_g, its twin regexp_space_g, regexp_class_space_utf8_g:
# every match over w.
run --lines --every $C --pattern '\s+' --replacement ' ' $D/w.txt
run --lines --every --pattern "$SPACES" --replacement ' ' $D/w.txt
run --lines --every $U --pattern '\s+' --replacement ' ' $D/w.txt
# regexp_class_word_piece, _utf8, _icu and the twin regexp_match_piece:
# the match of regexp_match's pieces, an empty replacement, over u.
run --lines $C --pattern "$WORD" --replacement '' $D/u.txt
run --lines $U --pattern "$WORD" --replacement '' $D/u.txt
run --lines $I --pattern "$WORD" --replacement '' $D/u.txt
run --lines --pattern "$PIECE" --replacement '' $D/u.txt
# regexp_class_alpha_g, regexp_class_alpha_utf8_g and the twin
# regexp_g_path: every match over u.
run --lines --every $C --pattern '[^[:alpha:]]+' --replacement ' ' $D/u.txt
run --lines --every $U --pattern '[^[:alpha:]]+' --replacement ' ' $D/u.txt
run --lines --every --pattern '[^a-z]+' --replacement ' ' $D/u.txt
# regexp_class_word_scripts and its twin regexp_class_word_scripts_c:
# substring's match over the strings of many scripts.
run --lines $U --pattern '^\W*(\w+)' --replacement '' $D/s.txt
run --lines $C --pattern '^\W*(\w+)' --replacement '' $D/s.txt
# The pair of the probe: [:alpha:] outside a bracket expression and
# [:alph], the same set, under pg_c_utf8, over u.
run --lines $U --pattern "$ALPHA" --pattern "$ALPH" --replacement '' $D/u.txt

if [[ $mode == cycles ]]; then
  # Compiling, each pattern under each collation's classes, taken or
  # refused, after the step's first try with no class; the twins alone.
  for k in C pg_c_utf8 pg_unicode_fast und-x-icu; do
    K=(--classes $D/classes-$k.txt)
    run --compile $K --pattern '\d+' --replacement '#'
    run --compile --filter $K --pattern '[[:digit:]]{3}'
    run --compile $K --pattern '\s+' --replacement ' '
    run --compile $K --pattern "$WORD" --replacement ''
    run --compile $K --pattern '[^[:alpha:]]+' --replacement ' '
    run --compile $K --pattern '^\W*(\w+)' --replacement ''
    run --compile $K --pattern "$ALPHA" --pattern "$ALPH" --replacement ''
  done
  run --compile --pattern '[0-9]+' --replacement '#'
  run --compile --filter --pattern '[0-9]{3}'
  run --compile --pattern "$SPACES" --replacement ' '
  run --compile --pattern "$PIECE" --replacement ''
  run --compile --pattern '[^a-z]+' --replacement ' '
fi
