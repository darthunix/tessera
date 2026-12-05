#!/bin/sh
# The past faults of memory made again on purpose, for the OpenSpec
# change sanitizer-reach: each must be reported by the sanitizers.
#   sanitizer-faults.sh [PATCH...]
# Each patch of .github/sanitizer-faults, or each one named, holds a
# fault in the code of today, after a header: "Suite:" names the suite
# that reaches it and "Report:" the kind of ASan's report it must cause.
# For each, the script applies it to the tree, builds and installs
# Tessera into PG_CONFIG's PostgreSQL, built with the sanitizers, runs
# the suite alone, takes the patch out again, and fails unless the
# server's log holds that report. A patch that no longer applies fails
# too: the change that broke it refreshes it. Tessera is built and
# installed again from the tree as it is at the end. The make variables
# of the build, RUST_SANITIZER among them, come from the environment.
# Run from the root of the repository, in a tree without changes to the
# files the patches touch.
set -eu

if [ $# -eq 0 ]; then
    set -- .github/sanitizer-faults/*.patch
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

for patch in "$@"; do
    name=$(basename "$patch" .patch)
    suite=$(sed -n 's/^Suite: //p' "$patch" | head -n 1)
    report=$(sed -n 's/^Report: //p' "$patch" | head -n 1)
    if [ -z "$suite" ] || [ -z "$report" ]; then
        echo "sanitizer-faults: $name: no Suite: or Report: line"
        failures=$((failures + 1))
        continue
    fi
    if ! git apply "$patch"; then
        echo "sanitizer-faults: $name: the patch no longer applies; refresh it"
        failures=$((failures + 1))
        continue
    fi
    rm -rf test/results test/log "$tmp/cluster"
    if make -s > "$tmp/$name.build" 2>&1 && make -s install >> "$tmp/$name.build" 2>&1; then
        make -C test installcheck REGRESS="$suite" \
            EXTRA_REGRESS_OPTS="--temp-instance=$tmp/cluster" > "$tmp/$name.suite" 2>&1 || true
        if grep -q "ERROR: AddressSanitizer: $report" test/log/postmaster.log 2>/dev/null; then
            echo "sanitizer-faults: $name: reported in $suite"
        else
            echo "sanitizer-faults: $name: $suite ran with no report of $report"
            tail -n 20 "$tmp/$name.suite"
            failures=$((failures + 1))
        fi
    else
        echo "sanitizer-faults: $name: the build failed"
        tail -n 30 "$tmp/$name.build"
        failures=$((failures + 1))
    fi
    git apply -R "$patch"
done

make -s
make -s install
[ "$failures" -eq 0 ]
