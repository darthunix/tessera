# Per query: the median of tries 2..6 in each mode and their ratio,
# and ClickBench's hot time (the lesser of tries 2 and 3); over the 43
# queries, the geometric mean of the ratios and the sums.
import csv, math, statistics, sys
T = {}
for m, q, t, s in csv.reader(open(sys.argv[1] + '/times.csv')):
    T.setdefault(m, {}).setdefault(int(q), {})[int(t)] = None if s == 'null' else float(s)
modes = ['core', 'tessera']
med = {m: [statistics.median(T[m][q][t] for t in range(2, 7)) for q in range(43)] for m in modes}
hot = {m: [min(T[m][q][2], T[m][q][3]) for q in range(43)] for m in modes}
spread = lambda m, q: (max(T[m][q][t] for t in range(2, 7)) - min(T[m][q][t] for t in range(2, 7))) / med[m][q] * 100
print('q    core_med tess_med  tess/core  hot_ratio  spread%(c,t)')
for q in range(43):
    c, t = med['core'][q], med['tessera'][q]
    print(f'Q{q+1:<3} {c:8.3f} {t:8.3f}  {t/c:9.2f}  {hot["tessera"][q]/hot["core"][q]:9.2f}   {spread("core",q):4.0f} {spread("tessera",q):4.0f}')
for name, V in (('median of 2..6', med), ('lesser of 2, 3', hot)):
    gm = math.exp(sum(math.log(V['tessera'][q] / V['core'][q]) for q in range(43)) / 43)
    print(f'{name}: sums core {sum(V["core"]):.2f} s, tessera {sum(V["tessera"]):.2f} s; '
          f'geomean tessera/core {gm:.3f} ({1/gm:.2f}x); faster: {sum(V["tessera"][q] < V["core"][q] for q in range(43))} of 43; '
          f'range {min(V["core"][q]/V["tessera"][q] for q in range(43)):.2f}x..{max(V["core"][q]/V["tessera"][q] for q in range(43)):.2f}x')
