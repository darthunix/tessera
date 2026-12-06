#!/bin/sh
# Build PostgreSQL at a revision and install it into a prefix, for CI:
#   build-postgres.sh <revision> <prefix> [asan|asan-every-chunk|valgrind]
# With assertions, as in development, with ICU, which the default
# configuration takes, and with injection points, by which the suite
# spill_damage damages what a node reads back. With asan, also with
# AddressSanitizer and UndefinedBehaviorSanitizer, which then stop at the
# first error; the extensions built against it take the flags from its
# pg_config.
#
# ASan sees only the blocks the memory contexts take from malloc(), not
# the chunks palloc hands out of them, so the asan flavours first apply
# the patches of .github/postgres-asan: the memory contexts' Valgrind
# annotations become ASan's poisoning, so that a read past a chunk's
# end, of a pfree'd chunk, of a reset context or of an unpinned buffer's
# page is reported; asan-every-chunk also gives each chunk of an
# AllocSet a malloc() block of its own, so that ASan's quarantine
# catches a read of freed memory that was palloc'd again. The patches
# are cut for POSTGRES_MASTER of postgres.env and are refreshed with it
# when they stop applying. The patched build then checks with deliberate
# errors that ASan reports them (test_mem_poison/check.sh).
#
# The valgrind flavour keeps the memory contexts' Valgrind annotations
# for Memcheck (USE_VALGRIND): a chunk is unwritten when palloc hands it
# out and inaccessible once freed. It installs PostgreSQL's own
# suppressions beside the build, as valgrind.supp in the prefix, which
# suites-under-valgrind.sh reads.
#
# The compiler is configure's, or CC. Under clang, UBSan leaves out the
# check of a function's type at an indirect call, which GCC does not
# have, so that both compilers check the same; and its check of a
# multiplication of 128 bits calls compiler-rt's __muloti4, which libgcc
# lacks, so the link takes compiler-rt's builtins, or configure finds no
# 128-bit integer and the core's aggregates keep other states. The
# builtins are hidden in the server, so the link of a shared library,
# Tessera's modules too through PGXS, takes them as well (LDFLAGS_SL,
# which comes after the objects).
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
asan | asan-every-chunk)
	git apply "$PATCHES"/*.patch
	CPPFLAGS=
	if [ "$FLAVOUR" = asan-every-chunk ]; then
		CPPFLAGS=-DALLOCSET_MALLOC_EVERY_CHUNK
	fi
	CFLAGS="-O1 -g -fno-omit-frame-pointer -fsanitize=address,undefined -fno-sanitize-recover=all"
	LIBS=
	case "${CC:-}" in
	*clang*)
		CFLAGS="$CFLAGS -fno-sanitize=function"
		LIBS=$("$CC" -print-libgcc-file-name -rtlib=compiler-rt)
		;;
	esac
	./configure -q --prefix="$PREFIX" --enable-cassert --enable-debug \
		--enable-injection-points \
		CPPFLAGS="$CPPFLAGS" CFLAGS="$CFLAGS" \
		LDFLAGS="-fsanitize=address,undefined" LIBS="$LIBS" LDFLAGS_SL="$LIBS"
	# The suites' plans of aggregates assume one.
	if ! grep -q '^#define PG_INT128_TYPE' src/include/pg_config.h; then
		echo "configure found no 128-bit integer" >&2
		exit 1
	fi
	;;
valgrind)
	./configure -q --prefix="$PREFIX" --enable-cassert --enable-debug \
		--enable-injection-points CPPFLAGS=-DUSE_VALGRIND
	;;
*)
	echo "unknown flavour $FLAVOUR" >&2
	exit 1
	;;
esac
make -s -j"$(getconf _NPROCESSORS_ONLN)"
make -s install
case "$FLAVOUR" in
asan*)
	PG_CONFIG="$PREFIX/bin/pg_config" src/test/modules/test_mem_poison/check.sh
	;;
valgrind)
	cp src/tools/valgrind.supp "$PREFIX/valgrind.supp"
	;;
esac
