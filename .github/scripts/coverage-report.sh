#!/bin/sh
# The coverage of a run of the sanitizers, for the OpenSpec change
# sanitizer-reach:
#   coverage-report.sh <dir>
# Tessera built with PG_CFLAGS=--coverage and RUST_COVERAGE=1 and its
# cluster stopped, so that each process wrote its counts: the C's by
# gcov beside the objects, the Rust's into the files of
# LLVM_PROFILE_FILE. Writes into <dir> c.lcov and rust.lcov, the lines
# and functions each reached, html/ for both, and prints their totals.
set -eu
OUT=$1
mkdir -p "$OUT"
LLVM=$(rustc --print target-libdir)/../bin

lcov --quiet --capture --directory . \
	--exclude '*/target/*' --exclude '*/installed-work*' \
	--ignore-errors mismatch,negative,unused \
	--output-file "$OUT/c.lcov"

"$LLVM/llvm-profdata" merge -sparse \
	"$(dirname "$LLVM_PROFILE_FILE")"/*.profraw -o "$OUT/rust.profdata"
# The modules whose Rust was instrumented; the first is named alone.
set --
for so in $(find . -name '*.so' -not -path './target/*' | sort); do
	if readelf -S "$so" | grep -q __llvm_covfun; then
		if [ $# -eq 0 ]; then
			set -- "$so"
		else
			set -- "$@" -object "$so"
		fi
	fi
done
"$LLVM/llvm-cov" export -format=lcov "$@" \
	-instr-profile="$OUT/rust.profdata" \
	-ignore-filename-regex='/\.cargo/|/rustc/|/library/' > "$OUT/rust.lcov"

# lcov before 2.1, Ubuntu 24.04's, has no errors of range to ignore.
genhtml --quiet --ignore-errors inconsistent,range,source \
	--output-directory "$OUT/html" "$OUT/c.lcov" "$OUT/rust.lcov" 2>/dev/null ||
	genhtml --quiet --ignore-errors inconsistent,source \
		--output-directory "$OUT/html" "$OUT/c.lcov" "$OUT/rust.lcov"
for f in c rust; do
	echo "== $f"
	lcov --summary "$OUT/$f.lcov" 2>&1 | grep -E 'lines|functions'
done
