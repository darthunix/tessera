#!/bin/sh
# Whether the commits from a base to a head change anything but
# documents, printed as true or false:
#   code-changed.sh <base> <head>
# Documents are the Markdown files, docs/ and openspec/, which the job
# specs checks. A base the clone does not hold, such as the zeros of a
# new branch's first push or the commit a forced push replaced, counts
# as a change of code. Run inside the repository, with its history.
set -eu
base=$1
head=$2
if ! git cat-file -e "$base^{commit}" 2>/dev/null; then
	echo true
	exit 0
fi
if git diff --name-only "$base...$head" | grep -v -E '\.md$|^docs/|^openspec/' | grep -q .; then
	echo true
else
	echo false
fi
