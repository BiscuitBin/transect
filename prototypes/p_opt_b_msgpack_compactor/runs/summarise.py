#!/usr/bin/env python3
"""Recompute min / median / max from saved test logs. Usage: summarise.py <label> <log>..."""
import re, statistics, sys
label, files = sys.argv[1], sys.argv[2:]
def mmm(v, fmt="{:,.0f}"):
    if not v: return "n/a"
    return " / ".join(fmt.format(x) for x in (min(v), statistics.median(v), max(v))) + f"  (n={len(v)})"
pool = {k: [] for k in ("atomic_rps","atomic_ns","stream_rps","stream_ns","e2e_rps","e2e_ms","app_rps","app_ms","alter_dbl","alter_var","overhead_pct","busy_ms")}
scal = {}   # cols -> name -> [values]
ratios = {}
passed = []
heads = None
for f in files:
    t = open(f, errors="replace").read()
    passed.append(re.findall(r"test result: (\w+)\. (\d+) passed; (\d+) failed", t))
    for a_ms, a_rps, a_ns, s_ms, s_rps, s_ns in re.findall(r"compaction-only run \d/5: atomic=([\d.]+) ms \((\d+) rows/s, ([\d.]+) ns/row\) \| unchecked-streaming=([\d.]+) ms \((\d+) rows/s, ([\d.]+) ns/row\)", t):
        pool["atomic_rps"].append(float(a_rps)); pool["atomic_ns"].append(float(a_ns)); pool["stream_rps"].append(float(s_rps)); pool["stream_ns"].append(float(s_ns))
    for pct in re.findall(r"atomic overhead = \+?(-?[\d.]+) ns/row \(\+?(-?[\d.]+)%\)", t): pool["overhead_pct"].append(float(pct[1]))
    for ms, rps in re.findall(r"end-to-end run \d/5[^:]*: ([\d.]+) ms \((\d+) rows/s\)", t): pool["e2e_ms"].append(float(ms)); pool["e2e_rps"].append(float(rps))
    for ms, rps in re.findall(r"appender run \d/5[^:]*: ([\d.]+) ms \((\d+) rows/s\)", t): pool["app_ms"].append(float(ms)); pool["app_rps"].append(float(rps))
    for d, v in re.findall(r"BIGINT->DOUBLE = ([\d.]+) ms \| BIGINT->VARCHAR = ([\d.]+) ms", t): pool["alter_dbl"].append(float(d)); pool["alter_var"].append(float(v))
    for ms in re.findall(r"valid row flushed in ([\d.]+)ms", t): pool["busy_ms"].append(float(ms))
    m = re.search(r"^\s*cols \|(.*)$", t, re.M)
    if m:
        heads = [h.strip() for h in m.group(1).split("|")]
        for line in re.findall(r"^\s*(\d+) \|(.*)$", t, re.M):
            cols = int(line[0]); cells = [c.strip() for c in line[1].split("|")]
            for h, c in zip(heads, cells):
                num = re.match(r"([\d.]+)", c)
                if num: scal.setdefault(cols, {}).setdefault(h, []).append(float(num.group(1)))
    m = re.search(r"Scaling ratios[^:]*: (.*)$", t, re.M)
    if m:
        for name, val in re.findall(r"([\w\- *]+?)=([\d.]+)x", m.group(1)): ratios.setdefault(name.strip(), []).append(float(val))
        m2 = re.search(r"speedup at 10k cols = ([\d.]+)x", m.group(1))
        if m2: ratios.setdefault("like-for-like spread speedup at 10k", []).append(float(m2.group(1)))
print(f"== {label}: {len(files)} logs ==")
print("test results per log:", ["+".join(f"{p}/{int(p)+int(fl)}" for _, p, fl in x if int(p)+int(fl) > 0) for x in passed])
print("compaction-only atomic rows/s      min/med/max:", mmm(pool["atomic_rps"]), "| ns/row:", mmm(pool["atomic_ns"], "{:.1f}"))
print("compaction-only streaming rows/s   min/med/max:", mmm(pool["stream_rps"]), "| ns/row:", mmm(pool["stream_ns"], "{:.1f}"))
print("atomic overhead % (per log)        min/med/max:", mmm(pool["overhead_pct"], "{:.1f}"))
print("end-to-end ArrowVTab rows/s        min/med/max:", mmm(pool["e2e_rps"]), "| ms:", mmm(pool["e2e_ms"], "{:.1f}"))
print("end-to-end Appender rows/s         min/med/max:", mmm(pool["app_rps"]), "| ms:", mmm(pool["app_ms"], "{:.1f}"))
print("ALTER 1M BIGINT->DOUBLE ms         min/med/max:", mmm(pool["alter_dbl"], "{:.1f}"))
print("ALTER 1M BIGINT->VARCHAR ms        min/med/max:", mmm(pool["alter_var"], "{:.1f}"))
print("busy-channel timeout flush latency ms         :", mmm(pool["busy_ms"], "{:.1f}"))
if heads:
    for cols in sorted(scal):
        print(f"cols={cols}")
        for h in heads:
            if h in scal[cols]: print(f"   {h:<14} {mmm(scal[cols][h], '{:.1f}')}")
for k, v in ratios.items(): print(f"ratio {k:<40} {mmm(v, '{:.2f}')}")
