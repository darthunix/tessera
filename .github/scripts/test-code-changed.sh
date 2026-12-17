#!/bin/sh
# The cases of code-changed.sh, over a repository of its own in a
# temporary folder. Since a base: a change of docs/, of openspec/ and of
# a Markdown file at the root, its name in any letters, is one of
# documents alone, also when the base has moved on with code; a change
# of code, of a file whose path holds docs/ or openspec/ below the root
# or .md inside its name, of a crate's list of its public API, of a
# crate's or a tool's Markdown file, a file of code moved under docs/,
# or code beside a document, is not. After a tip: a change of documents
# alone is one; a tip the new one does not descend from is not. A base
# or a head the clone does not hold, and a head with no history in
# common with its base, count as a change of code; an unknown mode
# fails.
#   test-code-changed.sh
# Run from the root of the repository.
set -eu

script=$(pwd)/.github/scripts/code-changed.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
failures=0
cd "$root"
git init -q
git config user.name test
git config user.email test@example.com
git config commit.gpgsign false
mkdir -p docs openspec/specs/x crates/x/src tools/t nodes/docs nodes/openspec
for f in README.md docs/a.md docs/b.csv docs/café.md openspec/specs/x/spec.md \
	openspec/specs/x/notes.yaml openspec/specs/x/public-api.txt \
	crates/x/README.md crates/x/src/lib.rs tools/t/README.md \
	nodes/docs/a.c nodes/openspec/a.c nodes/a.md.c; do
	echo one > "$f"
done
git add -A
git commit -q -m base
base=$(git rev-parse HEAD)

# expect <name> <expected> <mode> <base> <head>: asks the script.
expect() {
	got=$(sh "$script" "$3" "$4" "$5" 2>/dev/null) || got="exit $?"
	if [ "$got" != "$2" ]; then
		echo "test-code-changed: $1: $got, expected $2" >&2
		failures=$((failures + 1))
	fi
}

# change <name> <expected> <file>...: changes the files on a branch
# from the base and asks the script since the base.
change() {
	name=$1
	expected=$2
	shift 2
	git checkout -q -B "$name" "$base"
	for f in "$@"; do
		echo two >> "$f"
	done
	git commit -q -a -m "$name"
	expect "$name" "$expected" since "$base" HEAD
}

change documents false README.md docs/a.md docs/b.csv docs/café.md \
	openspec/specs/x/spec.md openspec/specs/x/notes.yaml
documents=$(git rev-parse HEAD)
change code true crates/x/src/lib.rs
moved_on=$(git rev-parse HEAD)
change code-and-documents true docs/a.md crates/x/src/lib.rs
change docs-below-root true nodes/docs/a.c
change openspec-below-root true nodes/openspec/a.c
change md-inside-name true nodes/a.md.c
change public-api true openspec/specs/x/public-api.txt
change crate-readme true crates/x/README.md
change tool-readme true tools/t/README.md

git checkout -q -B moved "$base"
git mv crates/x/src/lib.rs docs/lib.rs
git commit -q -m moved
expect moved true since "$base" HEAD

expect base-moved-on false since "$moved_on" "$documents"
expect after-documents false after "$base" "$documents"
expect after-forced true after "$documents" "$base"

git checkout -q --orphan alone
git commit -q -m alone
expect no-history true since "$base" HEAD

zeros=0000000000000000000000000000000000000000
expect unknown-base true since "$zeros" "$base"
expect unknown-head true since "$base" 1111111111111111111111111111111111111111
expect after-unknown-base true after "$zeros" "$base"
# A run by hand of the default branch has no tip it moved from.
expect after-empty-base true after "" "$base"
expect unknown-mode "exit 2" between "$base" "$documents"

if [ "$failures" -ne 0 ]; then
	echo "test-code-changed: $failures failed" >&2
	exit 1
fi
echo "test-code-changed: all cases pass"
