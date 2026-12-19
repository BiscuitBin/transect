#!/usr/bin/env python3
"""Reproduce the spread statistics reported in FINDINGS.md from the raw remote-Linux logs."""

from pathlib import Path
import re
import statistics

RUNS_DIR = Path(__file__).resolve().parent
POLICIES = [
    "Unbounded",
    "BoundedBackpressure",
    "BoundedLoadShed",
    "BoundedReserveWithTimeout",
]


def parse_baseline_log(path: Path) -> None:
    text = path.read_text()
    print(f"================ BASELINE 20 RUNS ({path.name}) ================")
    row_re = re.compile(
        r"^(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*([0-9.]+)ms\s*\|\s*([0-9.]+)ms\s*\|\s*([0-9.]+)ms\s*\|\s*(?:([0-9.]+)ms|-)\s*$",
        re.M,
    )
    obs_re = re.compile(
        r"^\s*(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*accepted_p95=([0-9.]+)ms,\s*max_queue_wait=([0-9.]+)ms,\s*peak_queued_waiting=(\d+)\s*$",
        re.M,
    )
    data = {
        p: {
            "accepted": [],
            "shed": [],
            "p50": [],
            "p95": [],
            "p99": [],
            "max": [],
            "shed_max": [],
            "qwait": [],
            "peak_q": [],
        }
        for p in POLICIES
    }
    for m in row_re.finditer(text):
        p, acc, shed, p50, p99, mx, smx = m.groups()
        data[p]["accepted"].append(int(acc))
        data[p]["shed"].append(int(shed))
        data[p]["p50"].append(float(p50))
        data[p]["p99"].append(float(p99))
        data[p]["max"].append(float(mx))
        if smx is not None:
            data[p]["shed_max"].append(float(smx))
    for m in obs_re.finditer(text):
        p, p95, qw, pq = m.groups()
        data[p]["p95"].append(float(p95))
        data[p]["qwait"].append(float(qw))
        data[p]["peak_q"].append(int(pq))

    for p in POLICIES:
        d = data[p]
        print(f"--- {p} (n={len(d['accepted'])}) ---")
        for k in ["accepted", "shed", "peak_q"]:
            vals = d[k]
            print(
                f"  {k:10s}: min={min(vals)} median={statistics.median(vals)} max={max(vals)} unique={sorted(set(vals))}"
            )
        for k in ["p50", "p95", "p99", "max", "qwait", "shed_max"]:
            vals = d[k]
            if not vals:
                print(f"  {k:10s}: -")
            else:
                print(
                    f"  {k:10s}: min={min(vals):.3f}ms median={statistics.median(vals):.3f}ms max={max(vals):.3f}ms"
                )


def parse_r1_r8_log(path: Path, label: str) -> None:
    text = path.read_text()
    print(f"\n================ {label} ({path.name}) ================")

    # Gate test table rows
    gate_re = re.compile(
        r"^(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*([0-9.]+)ms\s*\|\s*([0-9.]+)ms\s*\|\s*([0-9.]+)ms\s*\|\s*(?:([0-9.]+)ms|-)\s*$",
        re.M,
    )
    gate = {
        p: {k: [] for k in ["acc", "shed", "p50", "p99", "max", "smax"]}
        for p in POLICIES
    }
    for m in gate_re.finditer(text):
        p, acc, shed, p50, p99, mx, smx = m.groups()
        gate[p]["acc"].append(int(acc))
        gate[p]["shed"].append(int(shed))
        gate[p]["p50"].append(float(p50))
        gate[p]["p99"].append(float(p99))
        gate[p]["max"].append(float(mx))
        if smx is not None:
            gate[p]["smax"].append(float(smx))

    print("--- Gate test spread ---")
    for p in POLICIES:
        g = gate[p]
        smax = (
            "-"
            if not g["smax"]
            else f"{min(g['smax']):.3f}/{statistics.median(g['smax']):.3f}/{max(g['smax']):.3f}ms"
        )
        print(
            f"  {p:25s} (n={len(g['acc'])}): "
            f"acc={min(g['acc'])}/{max(g['acc'])}, shed={min(g['shed'])}/{max(g['shed'])}, "
            f"p50={min(g['p50']):.3f}/{statistics.median(g['p50']):.3f}/{max(g['p50']):.3f}ms, "
            f"p99={min(g['p99']):.3f}/{statistics.median(g['p99']):.3f}/{max(g['p99']):.3f}ms, "
            f"max={min(g['max']):.3f}/{statistics.median(g['max']):.3f}/{max(g['max']):.3f}ms, "
            f"smax={smax}"
        )
    diff_med = statistics.median(gate["BoundedBackpressure"]["p99"]) - statistics.median(
        gate["Unbounded"]["p99"]
    )
    print(f"  median p99 diff (BoundedBackpressure - Unbounded): {diff_med:+.3f}ms")

    # R1
    r1_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*max_admit=([0-9.]+)ms \(acc_max=([0-9.]+)ms, rej_min=(?:([0-9.]+)ms|-), "
        r"rej_max=(?:([0-9.]+)ms|-)\), max_queue_wait=([0-9.]+)ms, max_mailbox_residence=([0-9.]+)ms$",
        re.M,
    )
    r1 = {
        p: {k: [] for k in ["admit", "acc_admit", "rej_min", "rej_max", "qwait", "res"]}
        for p in POLICIES
    }
    for m in r1_re.finditer(text):
        p, a, aa, rmin, rmax, qw, res = m.groups()
        r1[p]["admit"].append(float(a))
        r1[p]["acc_admit"].append(float(aa))
        if rmin is not None:
            r1[p]["rej_min"].append(float(rmin))
        if rmax is not None:
            r1[p]["rej_max"].append(float(rmax))
        r1[p]["qwait"].append(float(qw))
        r1[p]["res"].append(float(res))
    print("--- R1 spread ---")
    for p in POLICIES:
        d = r1[p]
        rmin = (
            "-"
            if not d["rej_min"]
            else f"{min(d['rej_min']):.3f}/{statistics.median(d['rej_min']):.3f}/{max(d['rej_min']):.3f}ms"
        )
        rmax = (
            "-"
            if not d["rej_max"]
            else f"{min(d['rej_max']):.3f}/{statistics.median(d['rej_max']):.3f}/{max(d['rej_max']):.3f}ms"
        )
        print(
            f"  {p:25s}: admit={min(d['admit']):.3f}/{statistics.median(d['admit']):.3f}/{max(d['admit']):.3f}ms, "
            f"acc_admit={min(d['acc_admit']):.3f}/{statistics.median(d['acc_admit']):.3f}/{max(d['acc_admit']):.3f}ms, "
            f"rej_min={rmin}, rej_max={rmax}, "
            f"qwait={min(d['qwait']):.3f}/{statistics.median(d['qwait']):.3f}/{max(d['qwait']):.3f}ms, "
            f"mailbox_res={min(d['res']):.3f}/{statistics.median(d['res']):.3f}/{max(d['res']):.3f}ms"
        )

    # R2
    r2_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*constructed=(\d+), shed_dropped=(\d+), peak_alive=(\d+), alive_end=(\d+), "
        r"sampled_peak_waiting=(\d+), max_capacity=(None|Some\(\d+\))$",
        re.M,
    )
    r2 = {p: {k: [] for k in ["con", "sdrop", "palive", "pq"]} for p in POLICIES}
    for m in r2_re.finditer(text):
        p, con, sd, pa, _ae, pq, _mc = m.groups()
        r2[p]["con"].append(int(con))
        r2[p]["sdrop"].append(int(sd))
        r2[p]["palive"].append(int(pa))
        r2[p]["pq"].append(int(pq))
    print("--- R2 spread ---")
    for p in POLICIES:
        d = r2[p]
        print(
            f"  {p:25s}: constructed={min(d['con'])}/{max(d['con'])}, "
            f"shed_dropped={min(d['sdrop'])}/{max(d['sdrop'])}, "
            f"peak_alive={min(d['palive'])}/{statistics.median(d['palive'])}/{max(d['palive'])}, "
            f"sampled_peak_waiting={min(d['pq'])}/{max(d['pq'])}"
        )

    # R4
    r4_modes = [
        "Reserve(25ms)",
        "Reserve(55ms)",
        "Reserve(105ms)",
        "Reserve(1000ms)",
        "BoundedBackpressure",
    ]
    r4_re = re.compile(
        r"^(Reserve\(\d+ms\)|BoundedBackpressure)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*([0-9.]+)ms\s*\|\s*(?:([0-9.]+)ms|-)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*([0-9.]+)ms$",
        re.M,
    )
    r4 = {
        mode: {k: [] for k in ["acc", "shed", "amax", "smax", "palive", "con", "admit"]}
        for mode in r4_modes
    }
    for m in r4_re.finditer(text):
        mode, acc, shed, amax, smax, pa, con, adm = m.groups()
        r4[mode]["acc"].append(int(acc))
        r4[mode]["shed"].append(int(shed))
        r4[mode]["amax"].append(float(amax))
        if smax is not None:
            r4[mode]["smax"].append(float(smax))
        r4[mode]["palive"].append(int(pa))
        r4[mode]["con"].append(int(con))
        r4[mode]["admit"].append(float(adm))
    print("--- R4 spread ---")
    for mode in r4_modes:
        d = r4[mode]
        sm = (
            "-"
            if not d["smax"]
            else f"{min(d['smax']):.3f}/{statistics.median(d['smax']):.3f}/{max(d['smax']):.3f}ms"
        )
        print(
            f"  {mode:20s} (n={len(d['acc'])}): "
            f"acc={min(d['acc'])}/{statistics.median(d['acc'])}/{max(d['acc'])}, "
            f"shed={min(d['shed'])}/{max(d['shed'])}, "
            f"amax={min(d['amax']):.3f}/{statistics.median(d['amax']):.3f}/{max(d['amax']):.3f}ms, "
            f"smax={sm}, peak_alive={min(d['palive'])}/{max(d['palive'])}, "
            f"con={min(d['con'])}/{max(d['con'])}, "
            f"max_admit={min(d['admit']):.3f}/{statistics.median(d['admit']):.3f}/{max(d['admit']):.3f}ms"
        )

    # R5 entry spread + timeline offsets
    r5_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*entry_spread=([0-9.]+)ms$",
        re.M,
    )
    r5 = {p: [] for p in POLICIES}
    for m in r5_re.finditer(text):
        r5[m.group(1)].append(float(m.group(2)))
    print("--- R5 entry_spread ---")
    for p in POLICIES:
        v = r5[p]
        print(
            f"  {p:25s}: min={min(v):.3f}ms med={statistics.median(v):.3f}ms max={max(v):.3f}ms"
        )

    ls_admit = re.findall(
        r"BoundedLoadShed accepted admission offsets \((\d+)\): \[([^\]]+)\]", text
    )
    ls_deq = re.findall(
        r"BoundedLoadShed actor dequeue offsets\s+\((\d+)\): \[([^\]]+)\]", text
    )
    rt_admit = re.findall(
        r"BoundedReserveWithTimeout admission offsets\((\d+)\): \[([^\]]+)\]", text
    )
    if ls_admit and ls_deq and len(ls_admit) == len(ls_deq):
        deq0_before_admit8 = sum(
            1
            for i in range(len(ls_admit))
            if float(ls_deq[i][1].split(", ")[0].replace("ms", ""))
            < float(ls_admit[i][1].split(", ")[-1].replace("ms", ""))
        )
        max_admit8 = max(
            float(x[1].split(", ")[-1].replace("ms", "")) for x in ls_admit
        )
        min_deq1 = min(float(x[1].split(", ")[1].replace("ms", "")) for x in ls_deq)
        print(
            f"  LoadShed timeline: deq[0] < admit[8] in {deq0_before_admit8}/{len(ls_admit)} runs; "
            f"max(admit[8])={max_admit8:.3f}ms; min(deq[1])={min_deq1:.3f}ms"
        )
    if rt_admit:
        for slot in (8, 9, 10):
            vals = [float(x[1].split(", ")[slot].replace("ms", "")) for x in rt_admit]
            print(
                f"  Reserve timeline admit[{slot}]: {min(vals):.3f}..{max(vals):.3f}ms"
            )

    # R6 service time
    r6_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*min=([0-9.]+)ms, mean=([0-9.]+)ms, max=([0-9.]+)ms$",
        re.M,
    )
    r6 = {p: {k: [] for k in ["min", "mean", "max"]} for p in POLICIES}
    for m in r6_re.finditer(text):
        p, mn, me, mx = m.groups()
        r6[p]["min"].append(float(mn))
        r6[p]["mean"].append(float(me))
        r6[p]["max"].append(float(mx))
    print("--- R6 service time ---")
    for p in POLICIES:
        d = r6[p]
        print(
            f"  {p:25s}: min_across={min(d['min']):.3f}ms, "
            f"mean_med={statistics.median(d['mean']):.3f}ms (range {min(d['mean']):.3f}..{max(d['mean']):.3f}ms), "
            f"max_across={max(d['max']):.3f}ms"
        )

    # R7 derived >200ms
    r7_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*(\d+)/50 callers > 200ms$",
        re.M,
    )
    r7 = {p: [] for p in POLICIES}
    for m in r7_re.finditer(text):
        r7[m.group(1)].append(int(m.group(2)))
    print("--- R7 derived >200ms ---")
    for p in POLICIES:
        v = r7[p]
        print(
            f"  {p:25s}: min={min(v)} med={statistics.median(v)} max={max(v)} unique={sorted(set(v))}"
        )

    # R8 inner vs outer rejected max
    r8_re = re.compile(
        r"^\s+(Unbounded|BoundedBackpressure|BoundedLoadShed|BoundedReserveWithTimeout)"
        r"\s*:\s*inner_rejected_max=(?:([0-9.]+)ms|-), caller_observed_rejected_max=(?:([0-9.]+)ms|-)$",
        re.M,
    )
    r8 = {p: {"inner": [], "outer": []} for p in POLICIES}
    for m in r8_re.finditer(text):
        p, inn, out = m.groups()
        if inn is not None:
            r8[p]["inner"].append(float(inn))
        if out is not None:
            r8[p]["outer"].append(float(out))
    print("--- R8 inner vs outer rejected max ---")
    for p in POLICIES:
        d = r8[p]
        if not d["inner"]:
            print(f"  {p:25s}: -")
        else:
            print(
                f"  {p:25s}: inner={min(d['inner']):.3f}/{statistics.median(d['inner']):.3f}/{max(d['inner']):.3f}ms, "
                f"outer={min(d['outer']):.3f}/{statistics.median(d['outer']):.3f}/{max(d['outer']):.3f}ms"
            )


def main() -> None:
    parse_baseline_log(RUNS_DIR / "baseline_20_runs.log")
    parse_r1_r8_log(
        RUNS_DIR / "r1_r8_parallel_15_runs.log",
        "15 PARALLEL RUNS (cargo test -- --nocapture)",
    )
    parse_r1_r8_log(
        RUNS_DIR / "r1_r8_serial_12_runs.log",
        "12 SERIAL RUNS (cargo test -- --nocapture --test-threads=1)",
    )


if __name__ == "__main__":
    main()
