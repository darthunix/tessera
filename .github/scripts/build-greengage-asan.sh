#!/bin/bash
# Greengage 7 built with AddressSanitizer, for the job greengage-asan of
# ci.yml: the commit GREENGAGE_ASAN of greengage.env, built in the image
# of Greengage's CI that GREENGAGE_7 names, by the script of Greengage's
# own CI (compile_gpdb.bash), with the flags of its job under ASan:
#   build-greengage-asan.sh <directory> [poison|every-chunk]
# every-chunk gives each chunk of palloc a malloc() block of its own
# (ALLOCSET_MALLOC_EVERY_CHUNK of the pull request), so that ASan's
# quarantine finds a chunk used after pfree even once its memory is
# given out again.
# Leaves <directory>/bin_gpdb.tar.gz, the installed core, which
# greengage-container.sh unpacks in place of the image's own. Run from
# the root of the repository.
set -euo pipefail
out=${1:?}
case ${2:-poison} in
poison) cppflags= ;;
every-chunk) cppflags=' CPPFLAGS=-DALLOCSET_MALLOC_EVERY_CHUNK' ;;
*) echo "unknown flavour $2" >&2; exit 1 ;;
esac
. .github/greengage.env
image=ghcr.io/greengagedb/greengage/ggdb7_ubuntu24.04:$GREENGAGE_7
src=$(mktemp -d)
git -C "$src" init -q
git -C "$src" fetch -q --depth 1 https://github.com/darthunix/greengage.git "$GREENGAGE_ASAN"
git -C "$src" checkout -q FETCH_HEAD
# Without its history the version comes from configure, and the script
# writes no change log from the tags.
rm -rf "$src/.git"
mkdir -p "$out"
docker pull -q "$image"
# src/test mounted too: the image's volume there would hide the
# checkout's.
docker run --rm \
	-v "$src:/home/gpadmin/gpdb_src" \
	-v "$src/src/test:/home/gpadmin/gpdb_src/src/test" \
	-v "$out:/home/gpadmin/bin_gpdb_asan" \
	-e CONFIGURE_FLAGS="--enable-debug-extensions --with-gssapi --enable-cassert --enable-debug --enable-asan$cppflags" \
	-e SKIP_UNITTESTS=1 \
	-e OUTPUT_ARTIFACT_DIR=bin_gpdb_asan \
	-w /home/gpadmin \
	"$image" gpdb_src/concourse/scripts/compile_gpdb.bash
# The build's files are root's; the tree is not kept, for the disk.
sudo rm -rf "$src"
ls -l "$out"
df -h /
