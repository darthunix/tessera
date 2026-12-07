# Checks that a Tessera answer that differs from the core's under ORDER BY
# ... LIMIT is a valid one: every row of Tessera's is a row of the core's
# full answer (the query without LIMIT and OFFSET), no row twice, and the
# sort key runs through the same values as in the core's answer.
#   ties.py <run dir> <file number> <sort key column>
import json, re, subprocess, sys
run, q, key = sys.argv[1], int(sys.argv[2]), sys.argv[3]
PSQL = ['/Users/darthunix/git/tessera-cbheap/target/pg19/bin/psql', '-X', '-At', '-p', '55492', '-U', 'postgres', 'test']
query = open(run + '/source/queries.sql').read().splitlines()[q].rstrip(';')
full = re.sub(r'\s+LIMIT \d+( OFFSET \d+)?$', '', query)
def rows(mode, sql):
    out = subprocess.run(PSQL, input=f"SET statement_timeout = '120s'; SET tessera.enable = {mode}; SET duckdb.force_execution = off;\n"
                         f"SELECT row_to_json(x)::text FROM ({sql}) x;\n", capture_output=True, text=True, check=True).stdout
    return [l for l in out.splitlines() if l.startswith('{')]
core, tess = rows('off', query), rows('on', query)
allcore = set(rows('off', full))
k = lambda r: json.loads(r)[key]
print(f'q{q:02d}: core {len(core)} rows, tessera {len(tess)}, full answer {len(allcore)};',
      'same keys' if [k(r) for r in core] == [k(r) for r in tess] else 'KEYS DIFFER',
      '| tessera rows in full answer:', sum(r in allcore for r in tess), 'of', len(tess),
      '| distinct:', len(set(tess)) == len(tess))
