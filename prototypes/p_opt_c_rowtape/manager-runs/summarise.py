import re, sys, glob, collections
# usage: summarise.py <glob> ...  -> per labelled line: n runs, min of mins, median range, max of maxes; throughput ranges
files = sorted(f for g in sys.argv[1:] for f in glob.glob(g))
trip = collections.OrderedDict(); thr = collections.OrderedDict(); misc = collections.OrderedDict()
pat = re.compile(r'min=\s*([\d.]+)(?: ns)?,\s*median=\s*([\d.]+)(?: ns)?,\s*max=\s*([\d.]+)')
for f in files:
    for line in open(f, errors='replace'):
        line = line.rstrip('\n')
        m = re.search(r'End-to-end \((\d+) rows\): wall=([\d.]+) s \| Throughput: (\d+) rows/sec', line)
        if m:
            thr.setdefault(m.group(1), []).append((float(m.group(2)), int(m.group(3)))); continue
        ms = list(pat.finditer(line))
        if ms:
            head = line[:ms[0].start()].strip()
            head = re.sub(r'\s+', ' ', head)
            if len(ms) == 1:
                trip.setdefault(head, []).append(tuple(float(x) for x in ms[0].groups()))
            else:
                # two triples on a line (parse_validated | parse_strict)
                parts = re.split(r'\|', line)
                for p in parts:
                    mm = pat.search(p)
                    if mm:
                        h = re.sub(r'\s+', ' ', p[:mm.start()].strip())
                        trip.setdefault(h, []).append(tuple(float(x) for x in mm.groups()))
            continue
        m = re.search(r'(Aliased UTF-8 \(\d+ cols[^:]*\)).* in ([\d.]+) ms \| validate_strict rejected in ([\d.]+) us', line)
        if m:
            misc.setdefault(m.group(1)+' validate_all ms', []).append(float(m.group(2)))
            misc.setdefault(m.group(1)+' validate_strict us', []).append(float(m.group(3)))
print(f"files: {len(files)}")
for h, v in trip.items():
    mins=[a for a,_,_ in v]; meds=[b for _,b,_ in v]; maxs=[c for _,_,c in v]
    print(f"{h} | n={len(v)} | min {min(mins):.2f} | medians {min(meds):.2f}-{max(meds):.2f} | max {max(maxs):.2f}")
for k, v in thr.items():
    r=[x for _,x in v]; w=[x for x,_ in v]
    print(f"End-to-end {k} rows | n={len(v)} | {min(r)}-{max(r)} rows/s | wall {min(w):.3f}-{max(w):.3f} s | sorted {sorted(r)}")
for k, v in misc.items():
    print(f"{k} | n={len(v)} | {min(v):.2f}-{max(v):.2f}")
