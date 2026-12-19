"""Spread of every printed quantity across saved `cargo test -- --nocapture` outputs."""
import glob, re, sys, statistics as st
from collections import defaultdict

POL = ("Unbounded", "BoundedBackpressure", "BoundedLoadShed", "BoundedReserveWithTimeout")

def num(v):
    v = v.strip()
    if v in ("-", ""):
        return None
    if v.endswith("ms"):
        return float(v[:-2])
    if v.startswith("Some("):
        return int(v[5:-1])
    if v == "None":
        return None
    m = re.match(r"(\d+)/50", v)
    if m:
        return int(m[1])
    try:
        return int(v)
    except ValueError:
        return None

def collect(pattern):
    vals = defaultdict(list)  # (section, row, key) -> [values]
    files = sorted(glob.glob(pattern))
    ok = 0
    for f in files:
        t = open(f).read()
        ok += "\nexit 0" in t
        section = None
        for line in t.splitlines():
            m = re.match(r"=== (R\d)", line)
            if m:
                section = m[1]
                continue
            if line.startswith("Policy "):
                section = "gate"
                continue
            if line.startswith("Additional observability"):
                section = "gate-extra"
                continue
            p = [x.strip() for x in line.split("|")]
            if len(p) == 7 and p[0] in POL:
                for k, v in zip(("accepted", "shed", "p50", "p99", "max", "shed_max"), p[1:]):
                    if num(v) is not None:
                        vals[("gate", p[0], k)].append(num(v))
                continue
            if len(p) == 8 and (p[0].startswith("Reserve(") or p[0] in POL):
                for k, v in zip(("accepted", "shed", "accepted_max", "shed_max", "peak_live", "constructed", "max_admit"), p[1:]):
                    if num(v) is not None:
                        vals[("R4", p[0], k)].append(num(v))
                continue
            m = re.match(r"\s+(\w+)\s*: (.*)$", line)
            if m and m[1] in POL:
                body = m[2]
                # Parallel tests interleave their output, so attribute a line by its keys, not by the last header seen.
                for marker, sec in (("inner_rejected_max=", "R8"), ("max_admit=", "R1"), ("constructed=", "R2"),
                                    ("mailbox_full=", "R3"), ("entry_spread=", "R5"), ("mean=", "R6"),
                                    ("accepted_p95=", "gate-extra"), ("callers >", "R7")):
                    if marker in body:
                        section = sec
                        break
                m7 = re.match(r"(\d+)/50 callers", body)
                if m7:
                    vals[(section, m[1], "over_200ms")].append(int(m7[1]))
                    continue
                for k, v in re.findall(r"(\w+)=([^,()\s]+)", body):
                    if num(v) is not None:
                        vals[(section, m[1], k)].append(num(v))
                continue
            m = re.match(r"\s+(BoundedLoadShed|BoundedReserveWithTimeout) (accepted admission offsets|actor dequeue offsets|admission offsets|dequeue offsets)\s*\((\d+)\): \[(.*)\]", line)
            if m:
                offs = [float(x.strip()[:-2]) for x in m[4].split(",") if x.strip()]
                kind = "admit" if "admission" in m[2] else "dequeue"
                for i, o in enumerate(offs):
                    vals[("R5", m[1], f"{kind}_offset[{i:02d}]")].append(o)

    return vals, files, ok


if __name__ == "__main__":
    vals, files, ok = collect(sys.argv[1])
    print(f"files={len(files)} exit0={ok}")
    last = None
    for (sec, row, key), v in sorted(vals.items()):
        if (sec, row) != last:
            print(f"[{sec}] {row}")
            last = (sec, row)
        if all(isinstance(x, int) for x in v):
            print(f"  {key:22} min={min(v)} max={max(v)} dist={ {x: v.count(x) for x in sorted(set(v))} }")
        else:
            print(f"  {key:22} min={min(v):.3f} median={st.median(v):.3f} max={max(v):.3f} ms (n={len(v)})")
