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
    # The leading underscore of macOS's names taken off.
    awk 'NF == 3 { sub(/^_/, "", $3); if ($3 ~ /^tess_/) print $3 }' \
        "$defined.nm" >> "$defined"
done

awk -v list="$list" '
    function error(message) {
        print "check-entry-points: " message > "/dev/stderr"
        failed = 1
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
echo "check-entry-points: $(sort -u "$defined" | wc -l | tr -d ' ') entry points listed"
