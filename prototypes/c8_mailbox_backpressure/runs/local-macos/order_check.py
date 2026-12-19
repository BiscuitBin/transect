"""Per run: was the first dequeue stamped before the 9th admission (load-shed), and how close are admissions 10 and 11 to dequeues 2 and 3 (reserve)?"""
import glob, re, sys
adm = re.compile(r"\s+(BoundedLoadShed|BoundedReserveWithTimeout) (accepted admission offsets|admission offsets)\s*\((\d+)\): \[(.*)\]")
deq = re.compile(r"\s+(BoundedLoadShed|BoundedReserveWithTimeout) (actor dequeue offsets|dequeue offsets)\s*\((\d+)\): \[(.*)\]")
f = lambda s: [float(x.strip()[:-2]) for x in s.split(",")]
A = {"BoundedLoadShed": [], "BoundedReserveWithTimeout": []}
D = {"BoundedLoadShed": [], "BoundedReserveWithTimeout": []}
for path in sorted(glob.glob(sys.argv[1])):
    for line in open(path):
        m = adm.match(line)
        if m: A[m[1]].append(f(m[4]))
        m = deq.match(line)
        if m: D[m[1]].append(f(m[4]))
ls = list(zip(A["BoundedLoadShed"], D["BoundedLoadShed"]))
print("load-shed runs:", len(ls), "accepted counts:", sorted({len(a) for a, _ in ls}))
print("  first dequeue stamped before 9th admission:", sum(d[0] < a[8] for a, d in ls if len(a) >= 9), "of", len(ls))
print("  first dequeue stamped before 1st admission:", sum(d[0] < a[0] for a, d in ls), "of", len(ls))
print("  second dequeue min:", min(d[1] for _, d in ls), "ms; 9th admission max:", max(a[8] for a, _ in ls if len(a) >= 9), "ms")
rs = list(zip(A["BoundedReserveWithTimeout"], D["BoundedReserveWithTimeout"]))
print("reserve runs:", len(rs), "accepted counts:", sorted({len(a) for a, _ in rs}))
g10 = [a[9] - d[1] for a, d in rs if len(a) >= 10]
g11 = [a[10] - d[2] for a, d in rs if len(a) >= 11]
print(f"  admission 10 minus dequeue 2: min={min(g10)*1000:.0f} max={max(g10)*1000:.0f} us")
print(f"  admission 11 minus dequeue 3: min={min(g11)*1000:.0f} max={max(g11)*1000:.0f} us")
print(f"  admission 11 offset: min={min(a[10] for a,_ in rs if len(a)>=11):.3f} max={max(a[10] for a,_ in rs if len(a)>=11):.3f} ms")
