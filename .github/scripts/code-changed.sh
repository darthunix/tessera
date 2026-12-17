#!/bin/sh
# Whether a push or a pull request changes anything but documents,
# printed as true or false:
#   code-changed.sh after <before> <after>
#   code-changed.sh since <base> <head>
# after: what a commit changes over one it descends from; for a pull
# request, its merge, which CI tests, over its base, and for a push of
# the default branch, the new tip over the one it moved from. since:
# what a branch changes from where it left the default branch, for a run
# by hand of any other branch.
# Documents are docs/, openspec/ and the Markdown files: no job reads
# them but the check of the specs, except three kinds, which count as
# code: the lists of a crate's public API in openspec/, which the
# crate's job compares with its build, and the Markdown files under
# crates/ and tools/, which a crate takes in as its documentation and
# whose examples run as its tests. A file moved counts at both its old
# and its new place. What the script cannot see whole counts as a
# change of code: a commit the clone does not hold, such as the zeros
# of a first push or the empty base of a run by hand of the default
# branch; a head that shares no history with its base; and,
# after, a commit that does not descend from the other, as after a
# forced push. Run inside the repository, with its history.
set -eu
mode=$1
base=$2
head=$3
code() {
	echo true
	exit 0
}
case $mode in
after)
	git merge-base --is-ancestor "$base" "$head" || code
	from=$base
	;;
since)
	from=$(git merge-base "$base" "$head") || code
	;;
*)
	echo "code-changed: unknown mode $mode" >&2
	exit 2
	;;
esac
files=$(git -c core.quotePath=false diff --no-renames --name-only "$from" "$head")
while IFS= read -r file; do
	case $file in
	openspec/*public-api.txt | crates/*.md | tools/*.md) code ;;
	docs/* | openspec/* | *.md | '') ;;
	*) code ;;
	esac
done <<FILES
$files
FILES
echo false
