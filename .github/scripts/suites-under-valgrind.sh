#!/bin/sh
# The regression suites under Valgrind's Memcheck:
#   suites-under-valgrind.sh <work directory>
# Run from the root of the repository, Tessera installed into a
# PostgreSQL built with build-postgres.sh's valgrind flavour, which
# PG_CONFIG or the first pg_config in PATH names. Linux only.
#
# Memcheck sees what ASan does not: a byte nothing wrote, where it
# decides a branch, makes an address or leaves by a system call, such
# as the write of a spill file. Two clusters run the suites side by
# side, each postmaster under Memcheck, which its backends inherit;
# initdb runs natively. A report names where the unwritten memory was
# allocated. The run passes when every suite passes and no process
# reported anything that PostgreSQL's suppressions and
# .github/valgrind.supp do not cover.
#
# Memcheck runs a suite 30 to 250 times slower, so some suites stay out:
# - batch_errors, interrupt_loops, interrupts, parquet_cancel: what a
#   cleanup after an error or a cancel frees, which the runs of ASan
#   check;
# - agg, index_join, join, parallel, sort, source_scan, types: 94% of
#   the time of all the suites, about four hours on a runner, and they
#   reach no write of a spill file the others leave unreached; parallel
#   also passes its statement_timeout.
# A suite added later runs here by itself.
set -eu

work=$1
excluded="agg batch_errors index_join interrupt_loops interrupts join parallel
parquet_cancel sort source_scan types"
pg_config=${PG_CONFIG:-pg_config}
bindir=$("$pg_config" --bindir)
pgsupp=$bindir/../valgrind.supp
supp=$(pwd)/.github/valgrind.supp
slots="0 1"

suites=$(printf 'print-regress:\n\t@echo $(REGRESS)\n' |
	make -s -C test -f Makefile -f - print-regress PG_CONFIG="$pg_config" |
	tr ' ' '\n' | grep -v -x -F "$(echo "$excluded" | tr ' ' '\n')")
echo "suites-under-valgrind: $(echo $suites)"

mkdir -p "$work/out"
for slot in $slots; do
	dir=$work/$slot
	mkdir -p "$dir"
	if ! "$bindir/initdb" -N -D "$dir/data" > "$dir/initdb.log" 2>&1; then
		cat "$dir/initdb.log"
		exit 1
	fi
	cat >> "$dir/data/postgresql.conf" <<EOF
port = 5432
listen_addresses = ''
unix_socket_directories = '$dir'
fsync = off
EOF
	# The settings of the suites' temporary instance: no autovacuum.
	cat test/regress.conf >> "$dir/data/postgresql.conf"
	valgrind --quiet --leak-check=no --track-origins=yes --num-callers=30 \
		--error-limit=no --gen-suppressions=all \
		--suppressions="$pgsupp" --suppressions="$supp" \
		--error-markers=VALGRINDERROR-BEGIN,VALGRINDERROR-END \
		--log-file="$dir/valgrind.%p.log" \
		"$bindir/postgres" -D "$dir/data" > "$dir/server.log" 2>&1 &
	echo $! > "$dir/valgrind.pid"
done
for slot in $slots; do
	dir=$work/$slot
	waited=0
	until "$bindir/pg_isready" -q -h "$dir" -p 5432; do
		if ! kill -0 "$(cat "$dir/valgrind.pid")" 2>/dev/null || [ $waited -ge 600 ]; then
			echo "suites-under-valgrind: the server of $dir did not start"
			tail -20 "$dir/server.log"
			exit 1
		fi
		sleep 1
		waited=$((waited + 1))
	done
done

# One suite at a time in each cluster, the next to the first one free.
: > "$work/failed"
export PG_CONFIG="$pg_config"
echo "$suites" | xargs -n 1 -P 2 --process-slot-var=SLOT sh -c '
	work=$0 suite=$1 dir=$0/$SLOT
	start=$(date +%s)
	mkdir -p "$work/out/$suite"
	if PGHOST=$dir PGPORT=5432 make -s -C test installcheck REGRESS="$suite" \
		EXTRA_REGRESS_OPTS="--outputdir=$work/out/$suite" \
		> "$work/out/$suite.log" 2>&1; then
		echo "ok $suite $(($(date +%s) - start)) s"
	else
		echo "FAILED $suite $(($(date +%s) - start)) s"
		echo "$suite" >> "$work/failed"
	fi' "$work"

for slot in $slots; do
	"$bindir/pg_ctl" -D "$work/$slot/data" stop -m fast -w -t 600 > /dev/null || true
done

status=0
for suite in $(cat "$work/failed"); do
	echo "suites-under-valgrind: $suite failed"
	cat "$work/out/$suite.log"
	head -200 "$work/out/$suite/regression.diffs" 2>/dev/null || true
	status=1
done
reports=$(grep -l VALGRINDERROR-BEGIN "$work"/*/valgrind.*.log || true)
for log in $reports; do
	echo "suites-under-valgrind: a report of Memcheck in $log"
	sed -n '/VALGRINDERROR-BEGIN/,/VALGRINDERROR-END/p' "$log" | head -300
	status=1
done
if grep -E 'TRAP:|terminated by signal|was terminated' "$work"/*/server.log; then
	echo "suites-under-valgrind: a failed assertion or a crash in a server's log"
	status=1
fi
exit $status
