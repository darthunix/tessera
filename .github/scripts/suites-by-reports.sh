#!/bin/sh
# The suites run for the sanitizers' reports alone:
#   suites-by-reports.sh [MAKE-ARGUMENT...]
# Runs make -C test installcheck with the arguments, such as REGRESS or
# EXTRA_REGRESS_OPTS, and passes when the suites ran to their end, which
# pg_regress's last line says, and the server's log holds no report of
# a sanitizer, no failed assertion and no crash, whatever the suites'
# output: a run whose settings change plans, or the memory a node
# counts, differs from the expected output by design. Run from the root
# of the repository.
set -eu

log=$(mktemp)
trap 'rm -f "$log"' EXIT
make -C test installcheck "$@" 2>&1 | tee "$log" || true
if ! grep -q -E '^# (All [0-9]+ tests passed|[0-9]+ of [0-9]+ tests failed)\.$' "$log"; then
    echo "suites-by-reports: the suites did not run to their end"
    exit 1
fi
if ! test -s test/log/postmaster.log; then
    echo "suites-by-reports: no server's log"
    exit 1
fi
if grep -q -E 'AddressSanitizer|runtime error:|TRAP:|terminated by signal' test/log/postmaster.log; then
    echo "suites-by-reports: a report, a failed assertion or a crash in the server's log"
    exit 1
fi
