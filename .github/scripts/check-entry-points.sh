#!/bin/sh
# The check of the rule "Every entry point is listed" of the contract of
# bounded-calls: the C entry points that the built Rust libraries
# define, every global name that starts with tess_, against the list
# .github/entry-points.txt, a line for each with its class:
#   check-entry-points.sh [LIBRARY...]
# The libraries are those of the release build when none is named. Each
# line of the list is an entry point's name, its class of the spec of
# bounded-calls, and the accepted bounds it rests on, A1 to A13 of the
# map of its design. The class `whole`, of a call over a whole input
# that is not yet cut into pieces, is accepted for now. The check fails
# when a library defines an entry point the list does not name, when
# the list names one that no library defines, and on a line whose class
# or bound is not one of these.
# It fails too on a function of an object of a crate of the workspace
# whose name is neither mangled by Rust nor starts with tess_: a C entry
# point the list's names would not show. And it fails on a volatile
# read in a source file of crates/ other than the one of tessera-capi
# that reads the flag of a pending interrupt, which the contract's rule
# "Rust looks, C checks" keeps there.
# NM names the nm to run, `nm` by default: one that reads the objects of
# rustc's LLVM, as Xcode's may not; a library it cannot read fails the
# check, since an entry point there would go unseen. Run from the root
# of the repository.
set -eu

list=.github/entry-points.txt
if [ $# -eq 0 ]; then
    set -- target/release/libtessera_capi.a target/release/libtessera_parquet.a \
        target/release/libtessera_parquet_testing.a
fi
# The crates of the workspace, by the names rustc gives their objects.
crates=$(for manifest in crates/*/Cargo.toml tools/*/Cargo.toml; do
    [ -f "$manifest" ] && sed -n 's/^name = "\(.*\)"/\1/p' "$manifest" | head -n 1
done | tr - _ | tr '\n' ' ')
# macOS puts an underscore before every C name; Linux does not.
underscore=0
[ "$(uname -s)" = Darwin ] && underscore=1

# A volatile read outside the file of the flag, comments aside.
flag_file=crates/tessera-capi/src/c/pieces.rs
failed=0
volatile=$(find crates -name target -prune -o -name '*.rs' \
        -exec grep -nE 'read_volatile|volatile_load' /dev/null {} + |
    grep -v "^$flag_file:" | grep -vE '^[^:]*:[0-9]+:[[:space:]]*//' || true)
if [ -n "$volatile" ]; then
    echo "$volatile" |
        sed "s|^\([^:]*:[0-9]*\):.*|check-entry-points: \1: a volatile read outside $flag_file|" >&2
    failed=1
fi

defined=$(mktemp)
trap 'rm -f "$defined" "$defined.nm" "$defined.err"' EXIT
for library; do
    if [ ! -f "$library" ]; then
        echo "check-entry-points: no library $library" >&2
        exit 1
    fi
    # Its notes of objects without symbols are shown only when it fails.
    if ! "${NM:-nm}" -g --defined-only "$library" > "$defined.nm" 2> "$defined.err"; then
        cat "$defined.err" >&2
        echo "check-entry-points: ${NM:-nm} cannot read $library; set NM" >&2
        exit 1
    fi
    # An archive's members head their names; a function of a crate of
    # the workspace not named tess_ and not mangled is marked with a !.
    awk -v underscore=$underscore -v crates="$crates" '
        BEGIN { n = split(crates, list, " "); for (i = 1; i <= n; i++) ours[list[i]] = 1 }
        NF == 1 && /:$/ { member = $1; sub(/-.*/, "", member); next }
        NF == 3 {
            name = $3
            if (underscore) sub(/^_/, "", name)
            if (name ~ /^tess_/) print name
            else if ($2 == "T" && (member in ours) && name !~ /^_ZN/ && name !~ /^_R/)
                print "!" name " " member
        }
    ' "$defined.nm" >> "$defined"
done

awk -v list="$list" '
    function error(message) {
        print "check-entry-points: " message > "/dev/stderr"
        failed = 1
    }
    FNR == NR && /^!/ {
        error(substr($1, 2) ": a C function of the crate " $2 ", not named tess_")
        next
    }
    FNR == NR { defined[$1] = 1; next }
    /^#/ || NF == 0 { next }
    {
        where = list ":" FNR ": " $1
        if ($1 in listed) error(where ": listed twice")
        listed[$1] = 1
        if (!($1 in defined)) error(where ": no library defines it")
        if ($2 !~ /^(constant|batch|chunk|capacity|pieces|accepted|whole)$/)
            error(where ": the class \"" $2 "\" is not one the spec names")
        for (i = 3; i <= NF; i++)
            if ($i !~ /^A([1-9]|1[0-3])$/)
                error(where ": \"" $i "\" is no accepted bound of the map")
        if ($2 == "accepted" && NF < 3)
            error(where ": of the class accepted, on no accepted bound")
    }
    END {
        for (name in defined)
            if (!(name in listed))
                error(name ": defined by a library, not in " list)
        exit failed
    }
' "$defined" "$list"
[ "$failed" -eq 0 ] || exit 1
echo "check-entry-points: $(sort -u "$defined" | wc -l | tr -d ' ') entry points listed"
