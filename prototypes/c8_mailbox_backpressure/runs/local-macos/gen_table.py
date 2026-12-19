"""Markdown comparison rows: remote Linux (builder's committed logs) beside local macOS, from the raw logs."""
import statistics as st, sys
sys.path.insert(0, __import__("os").path.dirname(__file__))
from spread import collect

remote_ser, local_ser, local_par = sys.argv[1], sys.argv[2], sys.argv[3]
SRC = [collect(remote_ser)[0], collect(local_ser)[0], collect(local_par)[0]]

def cell(vals, key):
    v = vals.get(key)
    if not v:
        return "-"
    if all(isinstance(x, int) for x in v):
        d = {x: v.count(x) for x in sorted(set(v))}
        if len(d) == 1:
            return f"{v[0]} ({len(v)}/{len(v)})"
        return ", ".join(f"{k} ({n}/{len(v)})" for k, n in d.items())
    return f"{min(v):.3f} / {st.median(v):.3f} / {max(v):.3f}"

ROWS = [
    ("Gate: `Unbounded` accepted p99 (= max), ms", ("gate", "Unbounded", "p99")),
    ("Gate: `BoundedBackpressure` accepted p99 (= max), ms", ("gate", "BoundedBackpressure", "p99")),
    ("Gate: `BoundedLoadShed` accepted count", ("gate", "BoundedLoadShed", "accepted")),
    ("Gate: `BoundedLoadShed` accepted max, ms (limit 160)", ("gate", "BoundedLoadShed", "max")),
    ("Gate: `BoundedLoadShed` shed max, ms (limit 10)", ("gate", "BoundedLoadShed", "shed_max")),
    ("Gate: `BoundedReserveWithTimeout` accepted count", ("gate", "BoundedReserveWithTimeout", "accepted")),
    ("Gate: `BoundedReserveWithTimeout` accepted max, ms", ("gate", "BoundedReserveWithTimeout", "max")),
    ("Gate: `BoundedReserveWithTimeout` shed max, ms (limit 60)", ("gate", "BoundedReserveWithTimeout", "shed_max")),
    ("R1: `Unbounded` max admission wait, ms", ("R1", "Unbounded", "max_admit")),
    ("R1: `BoundedBackpressure` max admission wait, ms", ("R1", "BoundedBackpressure", "max_admit")),
    ("R1: `BoundedLoadShed` max admission wait, ms", ("R1", "BoundedLoadShed", "max_admit")),
    ("R1: reserve, accepted max admission wait, ms", ("R1", "BoundedReserveWithTimeout", "acc_max")),
    ("R1: reserve, rejected min admission wait, ms", ("R1", "BoundedReserveWithTimeout", "rej_min")),
    ("R2: `Unbounded` peak live requests", ("R2", "Unbounded", "peak_alive")),
    ("R2: `BoundedBackpressure` peak live requests", ("R2", "BoundedBackpressure", "peak_alive")),
    ("R2: `BoundedLoadShed` peak live requests", ("R2", "BoundedLoadShed", "peak_alive")),
    ("R2: `BoundedLoadShed` requests constructed", ("R2", "BoundedLoadShed", "constructed")),
    ("R2: reserve (25 ms) peak live requests", ("R2", "BoundedReserveWithTimeout", "peak_alive")),
    ("R2: reserve (25 ms) requests constructed", ("R2", "BoundedReserveWithTimeout", "constructed")),
    ("R2: `Unbounded` sampled mailbox depth", ("R2", "Unbounded", "sampled_peak_waiting")),
    ("R2: `BoundedBackpressure` sampled mailbox depth", ("R2", "BoundedBackpressure", "sampled_peak_waiting")),
    ("R4: `Reserve(25ms)` accepted", ("R4", "Reserve(25ms)", "accepted")),
    ("R4: `Reserve(55ms)` accepted", ("R4", "Reserve(55ms)", "accepted")),
    ("R4: `Reserve(105ms)` accepted", ("R4", "Reserve(105ms)", "accepted")),
    ("R4: `Reserve(1000ms)` accepted", ("R4", "Reserve(1000ms)", "accepted")),
    ("R4: `Reserve(25ms)` accepted max, ms", ("R4", "Reserve(25ms)", "accepted_max")),
    ("R4: `Reserve(55ms)` accepted max, ms", ("R4", "Reserve(55ms)", "accepted_max")),
    ("R4: `Reserve(105ms)` accepted max, ms", ("R4", "Reserve(105ms)", "accepted_max")),
    ("R4: `Reserve(1000ms)` accepted max, ms", ("R4", "Reserve(1000ms)", "accepted_max")),
    ("R4: `BoundedBackpressure` accepted max, ms", ("R4", "BoundedBackpressure", "accepted_max")),
    ("R4: `Reserve(1000ms)` peak live requests", ("R4", "Reserve(1000ms)", "peak_live")),
    ("R4: `BoundedBackpressure` peak live requests", ("R4", "BoundedBackpressure", "peak_live")),
    ("R5: `BoundedLoadShed` entry spread of the 50 callers, ms", ("R5", "BoundedLoadShed", "entry_spread")),
    ("R5: reserve, 10th admission offset, ms", ("R5", "BoundedReserveWithTimeout", "admit_offset[09]")),
    ("R5: reserve, 11th admission offset, ms", ("R5", "BoundedReserveWithTimeout", "admit_offset[10]")),
    ("R6: `Unbounded` mean service time per run, ms", ("R6", "Unbounded", "mean")),
    ("R6: `Unbounded` longest single sleep per run, ms", ("R6", "Unbounded", "max")),
    ("R6: `Unbounded` shortest single sleep per run, ms", ("R6", "Unbounded", "min")),
    ("R7: `Unbounded` callers over 200 ms, of 50", ("R7", "Unbounded", "over_200ms")),
    ("R7: `BoundedBackpressure` callers over 200 ms, of 50", ("R7", "BoundedBackpressure", "over_200ms")),
    ("R7: `BoundedLoadShed` callers over 200 ms, of 50", ("R7", "BoundedLoadShed", "over_200ms")),
    ("R7: reserve (25 ms) callers over 200 ms, of 50", ("R7", "BoundedReserveWithTimeout", "over_200ms")),
    ("R8: `BoundedLoadShed` caller-observed rejection max, ms", ("R8", "BoundedLoadShed", "caller_observed_rejected_max")),
    ("R8: reserve caller-observed rejection max, ms", ("R8", "BoundedReserveWithTimeout", "caller_observed_rejected_max")),
]
print("| Quantity | Remote Linux, serial, 12 runs | Local macOS, serial, 12 runs | Local macOS, parallel, 20 runs |")
print("| :--- | :--- | :--- | :--- |")
for label, key in ROWS:
    print(f"| {label} | " + " | ".join(cell(s, key) for s in SRC) + " |")
