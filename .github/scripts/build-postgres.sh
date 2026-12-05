#!/bin/sh
# Build PostgreSQL at a revision and install it into a prefix, for CI:
#   build-postgres.sh <revision> <prefix> [asan]
# With assertions, as in development, with ICU, which the default
# configuration takes, and with injection points, by which the suite
# spill_damage damages what a node reads back. With asan, also with
# AddressSanitizer and UndefinedBehaviorSanitizer, which then stop at the
# first error; the extensions built against it take the flags from its
# pg_config.
#
# ASan sees only the blocks the memory contexts take from malloc(), not
# the chunks palloc hands out of them, so asan first applies the patches
# of .github/postgres-asan: the memory contexts' Valgrind annotations
# become ASan's poisoning, so that a read past a chunk's end, of a
# pfree'd chunk, of a reset context or of an unpinned buffer's page is
# reported. The patches are cut for POSTGRES_MASTER of postgres.env and
# are refreshed with it when they stop applying. The patched build then
# checks with deliberate errors that ASan reports them
# (test_mem_poison/check.sh).
set -eu
REVISION=$1
PREFIX=$2
FLAVOUR=${3:-assert}
PATCHES=$(cd "$(dirname "$0")/../postgres-asan" && pwd)
SOURCE=$(mktemp -d)
git -C "$SOURCE" init -q
git -C "$SOURCE" fetch -q --depth 1 https://github.com/postgres/postgres.git "$REVISION"
git -C "$SOURCE" checkout -q FETCH_HEAD
cd "$SOURCE"
case "$FLAVOUR" in
assert)
	./configure -q --prefix="$PREFIX" --enable-cassert --enable-debug \
		--enable-injection-points
	;;
asan)
	git apply "$PATCHES"/*.patch
	./configure -q --prefix="$PREFIX" --enable-cassert --enable-debug \
		--enable-injection-points \
		CFLAGS="-O1 -g -fno-omit-frame-pointer -fsanitize=address,undefined -fno-sanitize-recover=all" \
		LDFLAGS="-fsanitize=address,undefined"
	;;
*)
	echo "unknown flavour $FLAVOUR" >&2
	exit 1
	;;
esac
make -s -j"$(getconf _NPROCESSORS_ONLN)"
make -s install
case "$FLAVOUR" in
asan)
	PG_CONFIG="$PREFIX/bin/pg_config" src/test/modules/test_mem_poison/check.sh
	;;
esac
