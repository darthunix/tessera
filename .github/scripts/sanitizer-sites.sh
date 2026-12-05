#!/bin/sh
# The dangerous sites of Tessera's code and whether the runs of the
# sanitizers reached them, for the OpenSpec change sanitizer-reach:
#   sanitizer-sites.sh [LCOV...]
# A site is a line where a fault of memory would be:
#   entry  an entry point of the Rust libraries but those of the class
#          constant (.github/entry-points.txt), reached when it ran;
#   slice  a slice made from a pointer, each from_raw_parts in the
#          crates' code but their tests;
#   reset  a reset or a delete of a memory context in the C of the
#          nodes, the runtime and the reader of Parquet files.
# A site is named by its kind, its file, its function and its ordinal
# there, an entry by its own name, so that a site keeps its name when
# the lines above it move.
# Without a file of lcov it prints every site, its name and its line or
# function.
# With the files of lcov of the runs (coverage-report.sh), it prints the
# count of each kind reached and fails on a site no run reached that
# .github/sanitizer-sites.txt does not list with its reason, and on a
# listed one that a run reached or that is no longer a site, so that the
# list only shrinks; a report missing, or one that reached nothing,
# fails too. Run from the root of the repository.
set -eu

list=.github/sanitizer-sites.txt
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Every site: its name, then its file and line, or the function whose
# run reaches it; a macro makes some entry points, whose names no line
# holds whole.
awk '!/^#/ && NF >= 2 && $2 != "constant" { print "entry:" $1, "fn:" $1 }' \
    .github/entry-points.txt > "$tmp/sites"

# The test modules at the end of a file are left out with what follows.
find crates -name '*.rs' -path '*/src/*' ! -path '*/tests/*' \
    ! -name tests.rs ! -path '*/loom/*' \
    ! -path 'crates/tessera-parquet-testing/*' | sort |
    while read -r file; do
        awk '
            /^[[:space:]]*\/\// { next }
            /^[[:space:]]*#\[cfg\(test\)\]/ { test = 1; next }
            test && /^[[:space:]]*(pub(\([a-z]+\))? )?mod [a-z_]+ *\{/ { exit }
            test && !/^[[:space:]]*#\[/ { test = 0 }
            match($0, /fn [A-Za-z_][A-Za-z0-9_]*/) {
                fn = substr($0, RSTART + 3, RLENGTH - 3)
            }
            /from_raw_parts/ {
                n[fn]++
                printf "slice:%s:%s#%d %s:%d\n", FILENAME, fn, n[fn], FILENAME, FNR
            }' "$file"
    done >> "$tmp/sites"

for file in nodes/*.c runtime/*.c parquet/*.c; do
    [ -f "$file" ] || continue
    awk '
        /^[A-Za-z_][A-Za-z0-9_]*\(/ { fn = $0; sub(/\(.*/, "", fn) }
        /^[[:space:]]*(\/\*|\*)/ { next }
        /MemoryContext(Reset|Delete)\(/ {
            n[fn]++
            printf "reset:%s:%s#%d %s:%d\n", FILENAME, fn, n[fn], FILENAME, FNR
        }' "$file"
done >> "$tmp/sites"

if [ $# -eq 0 ]; then
    cat "$tmp/sites"
    exit 0
fi

# The lines a run reached, as file:line under the root, and the
# functions, as fn:name. A report missing, or one that reached nothing,
# would leave every site unreached and fail on the list; it fails here.
for report in "$@"; do
    if ! [ -s "$report" ]; then
        echo "sanitizer-sites: $report: no such report of coverage"
        exit 1
    fi
done
awk -v root="$(pwd)/" '
    /^SF:/ {
        file = substr($0, 4)
        if (index(file, root) == 1)
            file = substr(file, length(root) + 1)
        next
    }
    /^DA:/ {
        split(substr($0, 4), field, ",")
        if (field[2] + 0 > 0)
            print file ":" field[1]
    }
    /^FNDA:/ {
        split(substr($0, 6), field, ",")
        if (field[1] + 0 > 0)
            print "fn:" field[2]
    }' "$@" | sort -u > "$tmp/reached"
if ! [ -s "$tmp/reached" ]; then
    echo "sanitizer-sites: the reports reached no line and no function"
    exit 1
fi

awk -v unreached="$tmp/unreached" -v reached_file="$tmp/reached" '
    FILENAME == reached_file { reached[$0] = 1; next }
    { split($1, part, ":"); total[part[1]]++ }
    $2 in reached { hit[part[1]]++; next }
    { print $1 > unreached }
    END {
        for (kind in total)
            printf "%s: %d of %d reached\n", kind, hit[kind], total[kind]
    }' "$tmp/reached" "$tmp/sites" | sort
touch "$tmp/unreached"
sort -o "$tmp/unreached" "$tmp/unreached"
cut -d' ' -f1 "$tmp/sites" | sort > "$tmp/names"

failures=0
awk '!/^#/ && NF == 1 { print $1 }' "$list" > "$tmp/bare"
while read -r name; do
    echo "sanitizer-sites: $name: listed without its reason"
    failures=$((failures + 1))
done < "$tmp/bare"
awk '!/^#/ && NF { print $1 }' "$list" | sort > "$tmp/listed"
comm -23 "$tmp/unreached" "$tmp/listed" > "$tmp/new"
while read -r name; do
    echo "sanitizer-sites: $name: no run reached it, and $list does not list it with its reason"
    failures=$((failures + 1))
done < "$tmp/new"
comm -12 "$tmp/listed" "$tmp/names" | comm -23 - "$tmp/unreached" > "$tmp/now"
while read -r name; do
    echo "sanitizer-sites: $name: a run reached it; take its line out of $list"
    failures=$((failures + 1))
done < "$tmp/now"
comm -23 "$tmp/listed" "$tmp/names" > "$tmp/gone"
while read -r name; do
    echo "sanitizer-sites: $name: listed in $list, but no longer a site"
    failures=$((failures + 1))
done < "$tmp/gone"
[ "$failures" -eq 0 ]
