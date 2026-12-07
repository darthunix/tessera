# The settings of each mode, sourced by query.sh and run.sh. The server
# runs with ClickBench's postgresql/install settings scaled to this
# machine (see protocol.md); a mode only switches the engines on and off.
# pg_duckdb keeps its defaults, as ClickBench's pg_duckdb entry does.
PSQL=${PSQL:-"/Users/darthunix/git/tessera-cbheap/target/pg19/bin/psql -p 55492 -U postgres test"}
COMMON="SET statement_timeout = '${TIMEOUT:-60s}';"
mode_settings() {
    case $1 in
    core) echo "$COMMON SET tessera.enable = off; SET duckdb.force_execution = off;" ;;
    tessera) echo "$COMMON SET tessera.enable = on; SET duckdb.force_execution = off;" ;;
    duckdb) echo "$COMMON SET tessera.enable = off; SET duckdb.force_execution = on;" ;;
    *) echo "unknown mode $1" >&2; return 1 ;;
    esac
}
