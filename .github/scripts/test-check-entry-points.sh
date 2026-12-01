#!/bin/sh
# The cases of check-entry-points.sh, over a copy of the list in a
# temporary folder and a library that defines a function for each name
# of the list, built by the C compiler, so that nm reads the names as it
# reads those of the Rust libraries: the copy as it is passes, and each
# fault put into the list fails the check with a message that names the
# entry point; so do a C function of a crate under another name and a
# volatile read in a crate's source outside the file of the flag.
#   test-check-entry-points.sh
# CC names the compiler, cc by default; NM as for the check. Run from
# the root of the repository.
set -eu

script=$(pwd)/.github/scripts/check-entry-points.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
failures=0

mkdir -p "$root/.github" "$root/crates/relhash"
cp .github/entry-points.txt "$root/.github/"
printf 'name = "relhash"\n' > "$root/crates/relhash/Cargo.toml"
awk '!/^#/ && NF { print "void " $1 "(void);\nvoid " $1 "(void) {}" }' \
    .github/entry-points.txt > "$root/entry_points.c"
"${CC:-cc}" -c -o "$root/entry_points.o" "$root/entry_points.c"
ar rcs "$root/libentry_points.a" "$root/entry_points.o"

# The check over the copy, its messages in $root/out.
check() {
    (cd "$root" && sh "$script" libentry_points.a > out 2>&1)
}

# Run the check with the fault of a Perl expression put into the list,
# and expect it to fail with a message holding the text.
fault() {
    name=$1 edit=$2 message=$3
    cp "$root/.github/entry-points.txt" "$root/saved"
    perl -pi -e "$edit" "$root/.github/entry-points.txt"
    if cmp -s "$root/.github/entry-points.txt" "$root/saved"; then
        echo "test-check-entry-points: $name: the fault changed nothing"
        failures=$((failures + 1))
    elif check; then
        echo "test-check-entry-points: $name: the check passed"
        failures=$((failures + 1))
    elif ! grep -q "$message" "$root/out"; then
        echo "test-check-entry-points: $name: no \"$message\" in:"
        cat "$root/out"
        failures=$((failures + 1))
    fi
    cp "$root/saved" "$root/.github/entry-points.txt"
}

if ! check; then
    echo "test-check-entry-points: the copy as it is fails:"
    cat "$root/out"
    exit 1
fi

fault "a line removed" 's/^tess_table_probe .*\n//' \
    "tess_table_probe: defined by a library, not in"
fault "a name no library defines" 's/^(tess_table_probe .*)$/$1\ntess_no_such_call batch/' \
    "tess_no_such_call: no library defines it"
fault "a class misspelled" 's/^(tess_table_probe\s+)batch\b/$1bach/' \
    "tess_table_probe: the class \"bach\" is not one the spec names"
# A macro of c/int.rs makes this name: no source names it whole.
fault "the line of an entry point a macro makes" 's/^tess_int4_filter .*\n//' \
    "tess_int4_filter: defined by a library, not in"

# A C function of a crate of the workspace under another name, in an
# object named as rustc names a crate's: the list's names do not show it.
printf 'void other_entry(void);\nvoid other_entry(void) {}\n' > "$root/other.c"
"${CC:-cc}" -c -o "$root/relhash-0.relhash.0-cgu.0.rcgu.o" "$root/other.c"
cp "$root/libentry_points.a" "$root/libwith_other.a"
ar rcs "$root/libwith_other.a" "$root/relhash-0.relhash.0-cgu.0.rcgu.o"
if (cd "$root" && sh "$script" libwith_other.a > out 2>&1); then
    echo "test-check-entry-points: a function not named tess_: the check passed"
    failures=$((failures + 1))
elif ! grep -q "other_entry: a C function of the crate relhash, not named tess_" "$root/out"; then
    echo "test-check-entry-points: a function not named tess_: no message in:"
    cat "$root/out"
    failures=$((failures + 1))
fi

# A volatile read in a crate's file fails the check, and passes in the
# file of tessera-capi that reads the flag of a pending interrupt.
mkdir -p "$root/crates/relhash/src" "$root/crates/tessera-capi/src/c"
read='    unsafe { core::ptr::read_volatile(pending) }'
printf '%s\n' "$read" > "$root/crates/relhash/src/lib.rs"
if check; then
    echo "test-check-entry-points: a volatile read elsewhere: the check passed"
    failures=$((failures + 1))
elif ! grep -q "crates/relhash/src/lib.rs:1: a volatile read outside" "$root/out"; then
    echo "test-check-entry-points: a volatile read elsewhere: no message in:"
    cat "$root/out"
    failures=$((failures + 1))
fi
mv "$root/crates/relhash/src/lib.rs" "$root/crates/tessera-capi/src/c/pieces.rs"
if ! check; then
    echo "test-check-entry-points: a volatile read in the file of the flag fails:"
    cat "$root/out"
    failures=$((failures + 1))
fi

if [ "$failures" -ne 0 ]; then
    echo "test-check-entry-points: $failures case(s) failed"
    exit 1
fi
echo "test-check-entry-points: every case passed"
