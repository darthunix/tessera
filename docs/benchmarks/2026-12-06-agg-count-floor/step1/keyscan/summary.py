import re, sys, glob, os, statistics, json
S = sys.argv[1]
def med(xs): return statistics.median(xs) if xs else None
proxy = {}
for f in sorted(glob.glob(os.path.join(S, 'proxy-*.json'))):
    label = os.path.basename(f)[6:-5]
    text = open(f).read()
    cyc = [int(x) for x in re.findall(r'"Execution Cycles":\s*(\d+)', text)]
    ins = [int(x) for x in re.findall(r'"Execution Instructions":\s*(\d+)', text)]
    proxy[label] = (med(cyc[1:]), med(ins[1:]), len(cyc), (max(cyc[1:]) - min(cyc[1:])) / med(cyc[1:]) if len(cyc) > 2 else None)
# queries: from the run dir named in queries.log
log = open(os.path.join(S, 'queries.log')).read() if os.path.exists(os.path.join(S, 'queries.log')) else ''
m = re.findall(r'results: (\S+)', log)
query = {}
if m:
    for line in open(os.path.join(m[-1], 'times.csv')).read().splitlines()[1:]:
        q, t, sec, ins, cyc, out = line.split(',')
        if cyc and out == 'ok':
            query.setdefault('Q' + q, []).append(int(cyc))
print(f"{'query':6} {'scan Gc':>8} {'spread':>7} {'query Gc':>9} {'2 scans/query':>14}")
for label, (c, i, n, spread) in proxy.items():
    qc = med(query.get(label, []))
    ratio = 2 * c / qc if c and qc else None
    print(f"{label:6} {c/1e9 if c else float('nan'):8.2f} {spread*100 if spread is not None else float('nan'):6.1f}% {qc/1e9 if qc else float('nan'):9.2f} {ratio if ratio else float('nan'):14.2f}")
