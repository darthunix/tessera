#!/bin/sh
# PostgreSQL-level benchmarks: a temporary cluster with the Tessera modules
# preloaded into the postmaster, a data set, and one family of queries
# measured with Tessera on and off, serially or with parallel workers in
# both modes, over the data set at its base size or a multiple of it.
# measure restarts the server first, so that it runs the modules installed
# last: the postmaster holds the ones it loaded, and every backend is
# forked from it. See README.md. Run from the repository root:
#   bench/pg/run.sh setup [scale] | measure <family> [workers] | stop
# measure keeps the PGOPTIONS it is given, such as a statement_timeout
# that bounds every statement of a run, and takes CASES, a regular
# expression of the case names to time
# (every case by default; the plans are written for those timed), and
# REPETITIONS, the runs of each case in each mode (the family's own, 31,
# by default): a development A/B times the cases a change touches, fewer
# times, to stay within minutes; and CORE_FORMAT, the format of the core's
# COPY in the copy family's mode off, csv by default or binary; and
# WRITER, the copy family's writer of Parquet in mode on, tessera by
# default or duckdb. EXTRA_PRELOAD lists modules the server preloads after
# Tessera's, such as pg_duckdb: setup and measure take the same list.
# METRIC=instructions, or cycles, makes every command count instead of
# time: a reading is then the instructions, or the cycles, pg_pmu counts
# in a case's execution, the server preloads pg_pmu besides Tessera, and
# REPETITIONS is 3 by default.
# ATTACH=<port> works on a server that runs already, such as a cluster of
# Greengage, with the build it was made from: setup loads the data set
# into a database of the tool's own there, marked as its own by a
# comment; measure neither restarts the server nor checks its data
# directory, as the caller restarts it after an install, but refuses a
# server of another build or one that started before the modules were
# installed; restart and stop refuse.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/bench/pg
PG_CONFIG=${PG_CONFIG:-pg_config}
BIN=$("$PG_CONFIG" --bindir)
LIB=$("$PG_CONFIG" --pkglibdir)
# The suffix of loadable modules, by platform, and a SHA-256 tool.
# Greengage names its modules .so on macOS too, as its installed bridge
# shows.
case $(uname) in
Darwin) DLSUFFIX=.dylib ;;
*) DLSUFFIX=.so ;;
esac
if [ ! -f "$LIB/tessera$DLSUFFIX" ] && [ -f "$LIB/tessera.so" ]; then DLSUFFIX=.so; fi
if command -v sha256sum > /dev/null; then SHA256=sha256sum; else SHA256="shasum -a 256"; fi
RUNS=$ROOT/target/bench-runs
DATA=$RUNS/pgdata-bench
export PGPORT=${PGPORT:-5433} PGHOST=/tmp PGDATABASE=postgres
if [ -n "${ATTACH:-}" ]; then
    # A service or an address of the environment would take precedence
    # over the port and the database named here.
    unset PGSERVICE PGHOSTADDR
    export PGPORT=$ATTACH PGDATABASE=tessera_bench
fi
# Every start names the port the queries go to: a restart without it
# takes the options of the last start (postmaster.opts), whatever port
# they named, and the queries would reach another cluster on PGPORT.
SERVER_OPTIONS="-p $PGPORT -k $PGHOST"
# The modules the server preloads: postgresql.conf lists them, and a run
# that counts lists them on the command line with pg_pmu.
PRELOAD="tessera, tessera_nodes, tessera_kernels${EXTRA_PRELOAD:+, $EXTRA_PRELOAD}"
METRIC=${METRIC:-time}
case $METRIC in
time) ;;
instructions | cycles)
    if [ "$1" != stop ] && [ ! -f "$LIB/pg_pmu$DLSUFFIX" ]; then
        echo "METRIC=$METRIC needs pg_pmu in $LIB:" \
            "https://github.com/darthunix/pg_pmu" >&2
        exit 1
    fi
    # Over the list of postgresql.conf: a run that times loads no pg_pmu.
    SERVER_OPTIONS="$SERVER_OPTIONS -c shared_preload_libraries='$PRELOAD, pg_pmu'"
    ;;
*)
    echo "METRIC is time, instructions or cycles, not $METRIC" >&2
    exit 2
    ;;
esac

# Stops unless the server on PGPORT runs this cluster.
check_server() {
    reached=$("$BIN/psql" -X -tAc 'SHOW data_directory') || exit 1
    if [ "$(cd "$reached" 2>/dev/null && pwd -P)" != "$(cd "$DATA" && pwd -P)" ]; then
        echo "the server on port $PGPORT runs $reached, not $DATA" >&2
        exit 1
    fi
}

# The attached server's database: absent, the tool's, which its comment
# marks, or another's, which the tool neither changes nor reads.
attached_database() {
    owner=$("$BIN/psql" -X -d postgres -tAc "SELECT coalesce((SELECT coalesce(
        shobj_description(oid, 'pg_database'), '') FROM pg_database
        WHERE datname = '$PGDATABASE'), 'absent')")
    case $owner in
    absent | bench/pg) ;;
    *)
        echo "the database $PGDATABASE on port $PGPORT is not bench/pg's" >&2
        exit 1
        ;;
    esac
}

case "$1" in
setup)
    SCALE=${2:-1}
    if [ -n "${ATTACH:-}" ]; then
        attached_database
        if [ "$owner" = absent ]; then
            "$BIN/createdb" "$PGDATABASE"
            "$BIN/psql" -X -c "COMMENT ON DATABASE $PGDATABASE IS 'bench/pg'"
        fi
        "$BIN/psql" -X -c "CREATE EXTENSION IF NOT EXISTS tessera"
        "$BIN/psql" -X -v scale="$SCALE" -f "$HERE/setup.sql"
        exit 0
    fi
    mkdir -p "$RUNS"
    rm -rf "$DATA"
    "$BIN/initdb" -D "$DATA" -A trust > "$RUNS/initdb.log" 2>&1
    cat >> "$DATA/postgresql.conf" <<CONF
shared_preload_libraries = '$PRELOAD'
shared_buffers = ${SHARED_BUFFERS:-2GB}
jit = off
max_parallel_workers_per_gather = 0
autovacuum = off
track_io_timing = off
CONF
    "$BIN/pg_ctl" -D "$DATA" -l "$RUNS/server.log" -o "$SERVER_OPTIONS" -w start
    check_server
    "$BIN/psql" -X -c "CREATE EXTENSION IF NOT EXISTS tessera"
    "$BIN/psql" -X -v scale="$SCALE" -f "$HERE/setup.sql"
    ;;
restart)
    if [ -n "${ATTACH:-}" ]; then
        echo "the caller restarts the server of ATTACH=$ATTACH" >&2
        exit 2
    fi
    # A bound of its own, whatever PGCTLTIMEOUT says: 30 seconds a wait.
    "$BIN/pg_ctl" -D "$DATA" -l "$RUNS/server.log" -o "$SERVER_OPTIONS" -m fast -w -t 30 \
        restart > /dev/null
    ;;
measure)
    FAMILY=$2
    WORKERS=${3:-0}
    if [ ! -f "$HERE/$FAMILY.sql" ]; then
        echo "bench/pg has no family $FAMILY" >&2
        exit 2
    fi
    if [ "$METRIC" != time ]; then
        if ! grep -q 'pg_temp\.\(plan_\)\{0,1\}reading' "$HERE/$FAMILY.sql"; then
            echo "the family $FAMILY takes times of its own: it cannot count" >&2
            exit 2
        fi
        REPETITIONS=${REPETITIONS:-3}
    fi
    ID=$(LC_ALL=C tr -dc 'A-Za-z0-9' < /dev/urandom | head -c 6)
    if [ "$WORKERS" -gt 0 ]; then
        OUT=$RUNS/pg-$FAMILY-w$WORKERS-$ID
    else
        OUT=$RUNS/pg-$FAMILY-$ID
    fi
    # A caller that restarted the server itself, outside its deadline, says
    # so; a deadline must not stop a restart halfway, the server stopped.
    if [ -z "${BENCH_RESTARTED:-}" ] && [ -z "${ATTACH:-}" ]; then
        "$BIN/pg_ctl" -D "$DATA" -l "$RUNS/server.log" -o "$SERVER_OPTIONS" -m fast -w \
            restart > /dev/null
    fi
    if [ -n "${ATTACH:-}" ]; then
        attached_database
        if [ "$owner" = absent ]; then
            echo "no database $PGDATABASE on port $PGPORT: run setup first" >&2
            exit 1
        fi
        # The server of PG_CONFIG's build, each of its processes started
        # after the modules were installed: on Greengage the segments too.
        server_bin=$("$BIN/psql" -X -tAc "SELECT setting FROM pg_config WHERE name = 'BINDIR'")
        if [ "$(cd "$server_bin" && pwd -P)" != "$(cd "$BIN" && pwd -P)" ]; then
            echo "the server on port $PGPORT runs $server_bin, not $BIN" >&2
            exit 1
        fi
        # Each postmaster's start, the third line of its postmaster.pid, as
        # tessera-pgtool reads it; an install within that second counts as
        # later. A directory the tool cannot read, as on another host, is
        # not checked.
        greengage=$("$BIN/psql" -X -tAc \
            "SELECT to_regclass('pg_catalog.gp_segment_configuration') IS NOT NULL") || exit 1
        if [ "$greengage" = t ]; then
            directories=$("$BIN/psql" -X -tAc \
                "SELECT datadir FROM gp_segment_configuration WHERE role = 'p'") || exit 1
        else
            directories=$("$BIN/psql" -X -tAc 'SHOW data_directory') || exit 1
        fi
        installed=0
        for module in tessera tessera_nodes tessera_kernels; do
            at=$(date -r "$LIB/$module$DLSUFFIX" +%s)
            if [ "$at" -gt "$installed" ]; then installed=$at; fi
        done
        # A line a directory, as a path may hold a space.
        while IFS= read -r directory; do
            started=$(sed -n 3p "$directory/postmaster.pid" 2> /dev/null || true)
            if [ -z "$started" ]; then
                echo "warning: cannot read $directory/postmaster.pid; not checked" >&2
            elif [ "$installed" -ge "$started" ]; then
                echo "the postmaster of $directory started before Tessera was installed: restart it" >&2
                exit 1
            fi
        done <<DIRECTORIES || exit 1
$directories
DIRECTORIES
    else
        check_server
    fi
    # A query whose psql is gone, stopped by a deadline, ends within a
    # second instead of running on, where the server has the setting
    # (PostgreSQL 14 and later, and Greengage 7).
    CHECK_INTERVAL=
    has_check=$("$BIN/psql" -X -tAc \
        "SELECT count(*) FROM pg_settings WHERE name = 'client_connection_check_interval'")
    if [ "$has_check" -gt 0 ]; then
        CHECK_INTERVAL="-c client_connection_check_interval=1000"
    fi
    # A server restarted by the caller must load pg_pmu for counts, and
    # nothing more for times.
    preloaded=$("$BIN/psql" -X -tAc 'SHOW shared_preload_libraries')
    for module in tessera tessera_nodes tessera_kernels; do
        case ",$(echo "$preloaded" | tr -d ' ')," in
        *",$module,"*) ;;
        *)
            echo "the server on port $PGPORT does not preload $module: $preloaded" >&2
            exit 1
            ;;
        esac
    done
    case "$METRIC $preloaded" in
    "instructions "*pg_pmu* | "cycles "*pg_pmu*) ;;
    instructions* | cycles*)
        echo "the server preloads no pg_pmu: restart it with METRIC=$METRIC" >&2
        exit 1
        ;;
    *pg_pmu*)
        echo "the server preloads pg_pmu: restart it without METRIC to time" >&2
        exit 1
        ;;
    esac
    server=$("$BIN/psql" -X -tAc 'SELECT version()')
    mkdir -p "$OUT/source"
    cp "$HERE/README.md" "$OUT/protocol.md"
    cp "$HERE/setup.sql" "$HERE/reading.sql" "$HERE/$FAMILY.sql" "$OUT/source/"
    {
        echo "HEAD $(git -C "$ROOT" rev-parse HEAD)"
        echo "metric $METRIC"
        echo "server $server"
        echo "attach ${ATTACH:-no}"
        # printf: the echo of sh reads a backslash in the settings.
        printf 'pgoptions %s\n' "${PGOPTIONS:-}"
        echo "workers $WORKERS"
        printf 'cases %s\n' "${CASES:-all}"
        echo "repetitions ${REPETITIONS:-default}"
        echo "core_format ${CORE_FORMAT:-default}"
        echo "writer ${WRITER:-default}"
        echo "preload $preloaded"
        echo "scale $("$BIN/psql" -X -tAc 'SELECT scale FROM bench_scale')"
        echo "shared_buffers $("$BIN/psql" -X -tAc 'SHOW shared_buffers')"
        echo "status:"; git -C "$ROOT" status --short --untracked-files=no
        echo "sha256:"
        $SHA256 "$LIB/tessera$DLSUFFIX" "$LIB/tessera_nodes$DLSUFFIX" \
            "$LIB/tessera_kernels$DLSUFFIX" "$LIB/tessera_parquet$DLSUFFIX" \
            "$LIB/libtessera_runtime.a" "$BIN/postgres"
        for module in $(echo "${EXTRA_PRELOAD:-}" | tr ',' ' '); do
            $SHA256 "$LIB/$module$DLSUFFIX"
        done
    } > "$OUT/source.txt"
    { pmset -g batt 2>/dev/null | head -2; date; } > "$OUT/power.txt"
    (cd "$OUT" && PGOPTIONS="${PGOPTIONS:-} -c bench.cases=${CASES:-} -c bench.metric=$METRIC \
        $CHECK_INTERVAL" "$BIN/psql" -X \
        -v workers="$WORKERS" ${REPETITIONS:+-v repetitions="$REPETITIONS"} \
        ${CORE_FORMAT:+-v core_format="$CORE_FORMAT"} ${WRITER:+-v writer="$WRITER"} \
        -f "$HERE/$FAMILY.sql" > run.log 2>&1) || {
        # Such as a system that cannot count: pg_pmu's error and its hint.
        grep -E '(ERROR|DETAIL|HINT):' "$OUT/run.log" | head -5 >&2
        echo "the family $FAMILY failed: $OUT/run.log" >&2
        exit 1
    }
    cat "$OUT/summary.txt"
    echo "results: $OUT"
    ;;
stop)
    if [ -n "${ATTACH:-}" ]; then
        echo "the caller stops the server of ATTACH=$ATTACH" >&2
        exit 2
    fi
    "$BIN/pg_ctl" -D "$DATA" -m fast stop
    rm -rf "$DATA"
    ;;
*)
    echo "usage: $0 setup [scale] | restart | measure <family> [workers] | stop" >&2
    exit 2
    ;;
esac
