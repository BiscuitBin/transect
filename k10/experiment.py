import gc
import math
import resource
import statistics
import struct
import sys
import time

import polars as pl
import pyarrow as pa
import k10_ext


def rss_bytes() -> int:
    # ru_maxrss is KiB on Linux, bytes on macOS
    v = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    if sys.platform == "darwin":
        return int(v)
    return int(v) * 1024


def current_rss_bytes() -> int:
    # Live RSS on Linux via /proc/self/statm; fallback to ru_maxrss on macOS
    if sys.platform.startswith("linux"):
        try:
            with open("/proc/self/statm", "r", encoding="utf-8") as f:
                pages = int(f.read().split()[1])
            return pages * 4096
        except OSError:
            pass
    return rss_bytes()


def py_col_checksum(col: pa.Array) -> tuple[int, str]:
    mask64 = (1 << 64) - 1
    h = 0xCBF29CE484222325
    prime = 0x00000100000001B3

    def mix(val: int) -> None:
        nonlocal h
        h = ((h ^ (val & mask64)) * prime) & mask64

    t = col.type
    if pa.types.is_int64(t):
        s = 0
        for v in col.to_pylist():
            if v is None:
                mix(0xFFFFFFFFFFFFFFFE)
            else:
                s = (s + v) & mask64
                mix(v)
        if s >= (1 << 63):
            s -= 1 << 64
        return h, f"i64_sum={s}"
    if pa.types.is_float64(t):
        non_null = 0
        bits_sum = 0
        for v in col.to_pylist():
            if v is None:
                mix(0xDEADBEEFCAFE0000)
            else:
                non_null += 1
                b = struct.unpack("<Q", struct.pack("<d", v))[0]
                bits_sum = (bits_sum + b) & mask64
                mix(b)
        return h, f"f64_non_null={non_null} bits_sum={bits_sum}"
    if pa.types.is_string(t) or pa.types.is_large_string(t) or pa.types.is_string_view(t):
        total_bytes = 0
        for v in col.to_pylist():
            if v is None:
                mix(0xDEAD0001)
            else:
                bs = v.encode("utf-8")
                total_bytes += len(bs)
                for b in bs:
                    mix(b)
                mix(0xFF)
        prefix = (
            "utf8_bytes"
            if pa.types.is_string(t)
            else ("large_utf8_bytes" if pa.types.is_large_string(t) else "utf8view_bytes")
        )
        return h, f"{prefix}={total_bytes}"
    if pa.types.is_boolean(t):
        trues = 0
        for v in col.to_pylist():
            if v is None:
                mix(2)
            elif v:
                trues += 1
                mix(1)
            else:
                mix(0)
        return h, f"bool_true={trues}"
    return 0, f"unsupported={t}"


def build_pa_batch(n: int) -> pa.RecordBatch:
    ints = pa.array([i * 13 - 5 for i in range(n)], type=pa.int64())
    floats = pa.array(
        [None if (i % 5 == 0) else (i * 0.5 + 0.25) for i in range(n)],
        type=pa.float64(),
    )
    if n <= 32:
        strs = pa.array([f"str_val_{i:04d}_long_enough_for_view" for i in range(n)], type=pa.string())
    else:
        # Fast construction for 1M rows with varying strings (longer than 12 bytes to exercise Utf8View data buffers too)
        base = [f"str_val_{i:06d}_payload_data" for i in range(1000)]
        strs = pa.array(base * (n // 1000), type=pa.string())
    bools = pa.array([(i % 3) == 0 for i in range(n)], type=pa.bool_())
    return pa.RecordBatch.from_arrays([ints, floats, strs, bools], names=["i", "f", "s", "b"])


def build_pl_frame(n: int, seed_offset: int = 0) -> pl.DataFrame:
    if n <= 32:
        ints = [i * 13 - 5 + seed_offset for i in range(n)]
        floats = [None if (i % 5 == 0) else (i * 0.5 + 0.25 + seed_offset) for i in range(n)]
        strs = [f"str_val_{i + seed_offset:04d}_long_enough_for_view" for i in range(n)]
        bools = [((i + seed_offset) % 3) == 0 for i in range(n)]
        return pl.DataFrame(
            {
                "i": pl.Series("i", ints, dtype=pl.Int64),
                "f": pl.Series("f", floats, dtype=pl.Float64),
                "s": pl.Series("s", strs, dtype=pl.String),
                "b": pl.Series("b", bools, dtype=pl.Boolean),
            }
        )
    # Build natively inside Polars (no pyarrow involved!)
    idx = pl.int_range(seed_offset, seed_offset + n, eager=True)
    return pl.DataFrame({"idx": idx}).select(
        (pl.col("idx") * 13 - 5).cast(pl.Int64).alias("i"),
        pl.when((pl.col("idx") % 5) == 0)
        .then(None)
        .otherwise(pl.col("idx").cast(pl.Float64) * 0.5 + 0.25)
        .alias("f"),
        pl.format("str_val_{}_payload_data", pl.col("idx")).alias("s"),
        ((pl.col("idx") % 3) == 0).alias("b"),
    )


def compare_pa_batch(label: str, batch: pa.RecordBatch, check_values_full: bool) -> None:
    # Keep batch alive throughout Rust inspection!
    rust_desc, held = k10_ext.inspect_record_batch_and_hold(batch, include_checksum=True)
    assert rust_desc["num_rows"] == batch.num_rows
    assert rust_desc["num_columns"] == batch.num_columns

    exact_matches = 0
    in_range_matches = 0
    differs = 0
    total_non_none = 0

    for ci in range(batch.num_columns):
        py_col = batch.column(ci)
        py_bufs = py_col.buffers()
        r_col = rust_desc["columns"][ci]
        r_bufs = r_col["buffers"]
        col_name = batch.schema.field(ci).name

        assert len(py_bufs) == len(r_bufs), f"{label} col={col_name} buf count mismatch: py={len(py_bufs)} rust={len(r_bufs)}"

        for bi, (pb, rb) in enumerate(zip(py_bufs, r_bufs)):
            if pb is None and rb is None:
                print(
                    f"PART_A_BUF case={label} col={col_name}({r_col['dtype']}) buf_idx={bi} py_ptr=None rust_ptr=None status=both_none"
                )
                continue
            if pb is None or rb is None:
                differs += 1
                total_non_none += 1
                print(
                    f"PART_A_BUF case={label} col={col_name}({r_col['dtype']}) buf_idx={bi} py_ptr={None if pb is None else hex(pb.address)} rust_ptr={None if rb is None else hex(rb['ptr'])} status=ONE_NONE_DIFFERS"
                )
                continue

            total_non_none += 1
            py_addr = pb.address
            py_size = pb.size
            r_ptr = rb["ptr"]
            r_len = rb["len"]
            exact = r_ptr == py_addr
            in_range = (py_addr <= r_ptr) and (r_ptr + r_len <= py_addr + py_size)
            delta = r_ptr - py_addr
            if exact:
                exact_matches += 1
                status = "EXACT_MATCH"
            elif in_range:
                in_range_matches += 1
                status = f"SAME_MEM_SHIFTED_BY_{delta}"
            else:
                differs += 1
                status = "DIFFERS_OUTSIDE"
            bit_off = rb.get("bit_offset", None)
            bit_off_str = f" rust_bit_offset={bit_off}" if bit_off is not None else ""
            print(
                f"PART_A_BUF case={label} col={col_name}({r_col['dtype']}) buf_idx={bi} kind={rb['kind']} "
                f"py_offset={py_col.offset} rust_offset={r_col['offset']}{bit_off_str} "
                f"py_ptr={hex(py_addr)} py_size={py_size} rust_ptr={hex(r_ptr)} rust_len={r_len} delta={delta} status={status}"
            )

        # Value comparison
        if batch.num_rows <= 32:
            py_vals = py_col.to_pylist()
            r_vals = r_col["values"]
            assert py_vals == r_vals, f"{label} col={col_name} values mismatch: py={py_vals} rust={r_vals}"
            print(f"PART_A_VALS case={label} col={col_name} exact_list_equal=True rows={batch.num_rows}")
        elif check_values_full:
            py_h, py_sum = py_col_checksum(py_col)
            assert py_h == r_col["checksum_fnv64"], (
                f"{label} col={col_name} checksum mismatch: py={py_h} ({py_sum}) vs rust={r_col['checksum_fnv64']} ({r_col['checksum_summary']})"
            )
            print(
                f"PART_A_VALS case={label} col={col_name} checksum_match=True fnv64={py_h} summary=\"{py_sum}\""
            )

    print(
        f"PART_A_SUMMARY case={label} rows={batch.num_rows} total_non_none_bufs={total_non_none} "
        f"exact_matches={exact_matches} shifted_same_mem={in_range_matches} differs={differs}"
    )
    del held


def run_controls() -> None:
    print("=== CONTROLS ===")
    b = build_pa_batch(16)

    # Control 1: Address-mismatch positive control (Rust explicitly copies every buffer)
    copied_cols = k10_ext.copy_record_batch_inspect(b)
    matched = 0
    total = 0
    for ci in range(b.num_columns):
        py_bufs = b.column(ci).buffers()
        c_bufs = copied_cols[ci]["buffers"]
        for pb, cb in zip(py_bufs, c_bufs):
            if pb is not None and cb is not None:
                total += 1
                if pb.address == cb["ptr"]:
                    matched += 1
    assert matched == 0 and total > 0, f"Copy control expected 0 matches, got {matched}/{total}"
    print(f"CONTROL_1_COPY_ADDRS matched={matched}/{total} PASS")

    # Control 2: Address-match negative control (Python zero-copy view / slice base address)
    b_view = b.slice(0, b.num_rows)
    view_matched = 0
    view_total = 0
    for ci in range(b.num_columns):
        for pb1, pb2 in zip(b.column(ci).buffers(), b_view.column(ci).buffers()):
            if pb1 is not None and pb2 is not None:
                view_total += 1
                if pb1.address == pb2.address:
                    view_matched += 1
    assert view_matched == view_total and view_total > 0
    print(f"CONTROL_2_VIEW_ADDRS matched={view_matched}/{view_total} PASS")

    # Control 3 & 4: Timing negative control (noop O(1)) vs positive control (copy O(N))
    for n in (100, 1_000_000, 10_000_000):
        rb = pa.RecordBatch.from_arrays(
            [pa.array(range(n), type=pa.int64()), pa.array([float(i) for i in range(n)], type=pa.float64())],
            names=["a", "b"],
        )
        # Warmup
        k10_ext.noop_pyany(rb)
        noop_us = []
        for _ in range(10):
            t0 = time.perf_counter_ns()
            k10_ext.noop_pyany(rb)
            t1 = time.perf_counter_ns()
            noop_us.append((t1 - t0) / 1000.0)
        copy_us = []
        for _ in range(5):
            t0 = time.perf_counter_ns()
            copied_bytes = k10_ext.copy_record_batch_bytes(rb)
            t1 = time.perf_counter_ns()
            copy_us.append((t1 - t0) / 1000.0)
        print(
            f"CONTROL_3_4_TIMING rows={n} copied_bytes={copied_bytes} "
            f"noop_med_us={statistics.median(noop_us):.3f} copy_med_us={statistics.median(copy_us):.3f}"
        )
        del rb
        gc.collect()


def run_part_a() -> None:
    print("=== PART A: PYARROW RECORD BATCH ===")
    for run in range(3):
        b_small = build_pa_batch(8)
        compare_pa_batch(f"small_unsliced_run{run}", b_small, check_values_full=True)
        b_small_sliced = b_small.slice(2, 4)
        compare_pa_batch(f"small_sliced_2_4_run{run}", b_small_sliced, check_values_full=True)

        b_large = build_pa_batch(1_000_000)
        # Full Python checksum on run 0 to prove values match across 1M rows; runs 1-2 verify addresses + Rust checksum
        compare_pa_batch(f"large_1m_unsliced_run{run}", b_large, check_values_full=(run == 0))
        b_large_sliced = b_large.slice(100_000, 500_000)
        compare_pa_batch(f"large_1m_sliced_100k_500k_run{run}", b_large_sliced, check_values_full=(run == 0))
        del b_large_sliced, b_large, b_small_sliced, b_small
        gc.collect()


def extract_buf_map(chunk_desc: dict) -> list[tuple[str, str, int, int | None, int | None]]:
    out = []
    for c in chunk_desc["columns"]:
        for bi, b in enumerate(c["buffers"]):
            if b is None:
                out.append((c["name"], c["dtype"], bi, None, None))
            else:
                out.append((c["name"], c["dtype"], bi, b["ptr"], b["len"]))
    return out


def compare_buf_maps(label: str, m1: list, m2: list) -> tuple[int, int]:
    same = 0
    total = 0
    assert len(m1) == len(m2), f"{label} buffer count mismatch: {len(m1)} vs {len(m2)}"
    for (n1, dt1, bi1, p1, l1), (n2, dt2, bi2, p2, l2) in zip(m1, m2):
        assert n1 == n2 and bi1 == bi2
        if p1 is None and p2 is None:
            continue
        total += 1
        eq = (p1 == p2) and (l1 == l2)
        if eq:
            same += 1
        print(
            f"PART_B_CMP case={label} col={n1}({dt1}) buf_idx={bi1} "
            f"ptr1={None if p1 is None else hex(p1)} len1={l1} "
            f"ptr2={None if p2 is None else hex(p2)} len2={l2} equal={eq}"
        )
    return same, total


def run_part_b() -> None:
    print("=== PART B: POLARS DATAFRAME ===")
    df_probe = build_pl_frame(8)
    has_arr = hasattr(df_probe, "__arrow_c_array__")
    has_stream = hasattr(df_probe, "__arrow_c_stream__")
    print(f"PART_B_ATTRS has___arrow_c_array__={has_arr} has___arrow_c_stream__={has_stream}")

    # Does Part A's function (taking PyRecordBatch) accept a polars.DataFrame?
    try:
        res = k10_ext.inspect_record_batch(df_probe, True)
        print(f"PART_B_PYRECORDBATCH_ON_DF accepted=True result={res}")
    except Exception as exc:
        print(
            f"PART_B_PYRECORDBATCH_ON_DF accepted=False exc_type={type(exc).__name__} exc_msg={exc!r}"
        )

    # Diagnostic: polars frame built from pyarrow (pre-known buffer addresses)
    pa_src = build_pa_batch(8)
    df_from_pa = pl.from_arrow(pa_src)
    chunks_before = df_from_pa.n_chunks()
    reps_fpa, held_fpa = k10_ext.inspect_stream_and_hold(df_from_pa, include_checksum=True)
    chunks_after = df_from_pa.n_chunks()
    print(
        f"PART_B_FROM_ARROW_DIAG chunks_before={chunks_before} chunks_after={chunks_after} stream_batches={len(reps_fpa)}"
    )
    for ci in range(pa_src.num_columns):
        py_bufs = pa_src.column(ci).buffers()
        r_col = reps_fpa[0]["columns"][ci]
        r_bufs = r_col["buffers"]
        print(
            f"PART_B_FROM_ARROW_COL col={r_col['name']} pa_type={pa_src.column(ci).type} rust_type={r_col['dtype']} "
            f"pa_ptrs={[None if b is None else hex(b.address) for b in py_bufs]} "
            f"rust_ptrs={[None if b is None else hex(b['ptr']) for b in r_bufs]}"
        )
    del held_fpa, df_from_pa, pa_src

    # Main Part B tests: 1-chunk and 2-chunk frames at 8 rows and 1,000,000 rows, 3 runs each.
    for size_label, n_rows in [("small_8", 8), ("large_1m", 1_000_000)]:
        for run in range(3):
            # --- 1-chunk native Polars DataFrame ---
            df1 = build_pl_frame(n_rows, seed_offset=run * 10)
            c_before = df1.n_chunks()
            col_c_before = [s.n_chunks() for s in df1]
            rss_before = current_rss_bytes()
            t0 = time.perf_counter_ns()
            reps1_first, held1_first = k10_ext.inspect_stream_and_hold(df1, include_checksum=(run == 0))
            t1 = time.perf_counter_ns()
            rss_after_first = current_rss_bytes()
            c_after = df1.n_chunks()
            col_c_after = [s.n_chunks() for s in df1]

            # While held1_first is STILL ALIVE, export a second time!
            t2 = time.perf_counter_ns()
            reps1_second, held1_second = k10_ext.inspect_stream_and_hold(df1, include_checksum=False)
            t3 = time.perf_counter_ns()

            # Compare against df1.to_arrow() while both Rust exports are still alive
            pa1 = df1.to_arrow()
            pa1_ptrs = {
                pa1.schema.field(i).name: [
                    [None if b is None else b.address for b in chunk.buffers()]
                    for chunk in pa1.column(i).chunks
                ]
                for i in range(pa1.num_columns)
            }

            print(
                f"PART_B_1CHUNK size={size_label} run={run} rows={n_rows} "
                f"chunks_before={c_before} col_chunks_before={col_c_before} "
                f"chunks_after={c_after} col_chunks_after={col_c_after} "
                f"stream_batches_first={len(reps1_first)} stream_batches_second={len(reps1_second)} "
                f"first_export_us={(t1 - t0) / 1000.0:.3f} second_export_us={(t3 - t2) / 1000.0:.3f} "
                f"rss_delta_bytes={rss_after_first - rss_before}"
            )
            same12, tot12 = compare_buf_maps(
                f"1chunk_{size_label}_run{run}_first_vs_second",
                extract_buf_map(reps1_first[0]),
                extract_buf_map(reps1_second[0]),
            )
            # Also check first export against df1.to_arrow() chunk 0
            pa_same = 0
            pa_tot = 0
            for c in reps1_first[0]["columns"]:
                pa_c_ptrs = pa1_ptrs[c["name"]][0]
                for bi, rb in enumerate(c["buffers"]):
                    pp = pa_c_ptrs[bi] if bi < len(pa_c_ptrs) else None
                    rp = None if rb is None else rb["ptr"]
                    if pp is None and rp is None:
                        continue
                    pa_tot += 1
                    if pp == rp:
                        pa_same += 1
            pa_types = {f.name: str(f.type) for f in pa1.schema}
            print(
                f"PART_B_1CHUNK_SUMMARY size={size_label} run={run} first_vs_second_same={same12}/{tot12} first_vs_to_arrow_same={pa_same}/{pa_tot} to_arrow_types={pa_types}"
            )
            del pa1, held1_second, held1_first, df1
            gc.collect()

            # --- 2-chunk native Polars DataFrame via pl.concat([...], rechunk=False) ---
            half = n_rows // 2
            df_a = build_pl_frame(half, seed_offset=run * 100 + 1)
            df_b = build_pl_frame(half, seed_offset=run * 100 + 1 + half)
            df2 = pl.concat([df_a, df_b], rechunk=False)
            c2_before = df2.n_chunks()
            col_c2_before = [s.n_chunks() for s in df2]
            rss2_before = current_rss_bytes()

            # Export df2 FIRST (df_a and df_b have NEVER been exported!)
            t0 = time.perf_counter_ns()
            reps2_first, held2_first = k10_ext.inspect_stream_and_hold(df2, include_checksum=(run == 0))
            t1 = time.perf_counter_ns()
            rss2_after = current_rss_bytes()
            c2_after = df2.n_chunks()
            col_c2_after = [s.n_chunks() for s in df2]

            # Export df2 a SECOND time while held2_first is alive
            t2 = time.perf_counter_ns()
            reps2_second, held2_second = k10_ext.inspect_stream_and_hold(df2, include_checksum=False)
            t3 = time.perf_counter_ns()

            # Now export untouched df_a and df_b while held2_first is STILL ALIVE!
            reps_a, held_a = k10_ext.inspect_stream_and_hold(df_a, include_checksum=False)
            reps_b, held_b = k10_ext.inspect_stream_and_hold(df_b, include_checksum=False)

            batch_rows_first = [r["num_rows"] for r in reps2_first]
            batch_rows_second = [r["num_rows"] for r in reps2_second]
            print(
                f"PART_B_2CHUNK size={size_label} run={run} rows={n_rows} "
                f"chunks_before={c2_before} col_chunks_before={col_c2_before} "
                f"chunks_after={c2_after} col_chunks_after={col_c2_after} "
                f"stream_batches_first={len(reps2_first)} batch_rows_first={batch_rows_first} "
                f"stream_batches_second={len(reps2_second)} batch_rows_second={batch_rows_second} "
                f"first_export_us={(t1 - t0) / 1000.0:.3f} second_export_us={(t3 - t2) / 1000.0:.3f} "
                f"rss_delta_bytes={rss2_after - rss2_before}"
            )
            if len(reps2_first) == len(reps2_second):
                for ch_idx in range(len(reps2_first)):
                    s_12, t_12 = compare_buf_maps(
                        f"2chunk_{size_label}_run{run}_ch{ch_idx}_first_vs_second",
                        extract_buf_map(reps2_first[ch_idx]),
                        extract_buf_map(reps2_second[ch_idx]),
                    )
                    print(
                        f"PART_B_2CHUNK_FIRST_VS_SECOND size={size_label} run={run} ch={ch_idx} same={s_12}/{t_12}"
                    )
            if len(reps2_first) == 2:
                sa, ta = compare_buf_maps(
                    f"2chunk_{size_label}_run{run}_ch0_vs_df_a",
                    extract_buf_map(reps2_first[0]),
                    extract_buf_map(reps_a[0]),
                )
                sb, tb = compare_buf_maps(
                    f"2chunk_{size_label}_run{run}_ch1_vs_df_b",
                    extract_buf_map(reps2_first[1]),
                    extract_buf_map(reps_b[0]),
                )
                print(
                    f"PART_B_2CHUNK_VS_SOURCES size={size_label} run={run} ch0_vs_df_a={sa}/{ta} ch1_vs_df_b={sb}/{tb}"
                )
            else:
                # Stream combined/rechunked into 1 batch! Check every buffer against df_a and df_b pointers.
                a_ptrs_by_col = {
                    c["name"]: {b["ptr"] for b in c["buffers"] if b is not None}
                    for c in reps_a[0]["columns"]
                }
                b_ptrs_by_col = {
                    c["name"]: {b["ptr"] for b in c["buffers"] if b is not None}
                    for c in reps_b[0]["columns"]
                }
                matched_src = 0
                new_alloc = 0
                for c in reps2_first[0]["columns"]:
                    cname = c["name"]
                    for bi, rb in enumerate(c["buffers"]):
                        if rb is None:
                            continue
                        p = rb["ptr"]
                        in_a = p in a_ptrs_by_col[cname]
                        in_b = p in b_ptrs_by_col[cname]
                        if in_a or in_b:
                            matched_src += 1
                            src_tag = "MATCHES_df_a" if in_a else "MATCHES_df_b"
                        else:
                            new_alloc += 1
                            src_tag = "NEW_ALLOC_COPIED"
                        print(
                            f"PART_B_2CHUNK_COMBINED_BUF size={size_label} run={run} col={cname}({c['dtype']}) "
                            f"buf_idx={bi} kind={rb['kind']} ptr={hex(p)} len={rb['len']} origin={src_tag}"
                        )
                print(
                    f"PART_B_2CHUNK_COMBINED_SUMMARY size={size_label} run={run} "
                    f"matched_source_bufs={matched_src} new_copied_bufs={new_alloc}"
                )
            del held_b, held_a, held2_second, held2_first, df2, df_b, df_a
            gc.collect()


def summarize_us(vals: list[float]) -> tuple[float, float, float, float, float]:
    s = sorted(vals)
    n = len(s)
    med = statistics.median(s)
    q1 = s[n // 4]
    q3 = s[(3 * n) // 4]
    return med, q3 - q1, s[0], s[-1], q1


def run_part_c() -> None:
    print("=== PART C: EXTRACTION TIMING (TWO 8-BYTE COLUMNS) ===")
    sizes = [100, 1_000_000, 10_000_000]
    n_new_batches = 10
    n_repeats = 10

    # Warm up JIT/imports/allocator caches
    warm_pa = pa.RecordBatch.from_arrays(
        [pa.array([1, 2], type=pa.int64()), pa.array([1.0, 2.0], type=pa.float64())],
        names=["a", "b"],
    )
    k10_ext.extract_record_batch_only(warm_pa)
    warm_pl = pl.DataFrame({"a": pl.Series([1, 2], dtype=pl.Int64), "b": pl.Series([1.0, 2.0], dtype=pl.Float64)})
    k10_ext.extract_stream_only(warm_pl)
    del warm_pa, warm_pl
    gc.collect()

    for n in sizes:
        # 1. pyarrow.RecordBatch via PyRecordBatch
        pa_first = []
        pa_rep_all = []
        pa_rep_per_batch_med = []
        pa_copy_rust = []
        pa_copy_py = []

        for b_idx in range(n_new_batches):
            # Build directly in pyarrow from fresh bytearray buffers (commits every physical page, no polars coupling)
            raw_a = bytearray(n * 8)
            raw_b = bytearray(n * 8)
            raw_a[0:8] = struct.pack("<q", b_idx + 1)
            raw_b[0:8] = struct.pack("<d", float(b_idx + 1))
            pa_a = pa.Array.from_buffers(pa.int64(), n, [None, pa.py_buffer(raw_a)])
            pa_b = pa.Array.from_buffers(pa.float64(), n, [None, pa.py_buffer(raw_b)])
            rb = pa.RecordBatch.from_arrays([pa_a, pa_b], names=["a", "b"])

            t0 = time.perf_counter_ns()
            got_rows = k10_ext.extract_record_batch_only(rb)
            t1 = time.perf_counter_ns()
            assert got_rows == n
            pa_first.append((t1 - t0) / 1000.0)

            rep_batch = []
            for _ in range(n_repeats):
                t0 = time.perf_counter_ns()
                got_rows = k10_ext.extract_record_batch_only(rb)
                t1 = time.perf_counter_ns()
                assert got_rows == n
                us = (t1 - t0) / 1000.0
                rep_batch.append(us)
                pa_rep_all.append(us)
            pa_rep_per_batch_med.append(statistics.median(rep_batch))

            # Rust copy of same batch data
            t0 = time.perf_counter_ns()
            cbytes = k10_ext.copy_record_batch_bytes(rb)
            t1 = time.perf_counter_ns()
            assert cbytes == n * 16
            pa_copy_rust.append((t1 - t0) / 1000.0)

            # Python copy of same two buffers
            t0 = time.perf_counter_ns()
            c1 = bytes(rb.column(0).buffers()[1])
            c2 = bytes(rb.column(1).buffers()[1])
            t1 = time.perf_counter_ns()
            assert len(c1) + len(c2) == n * 16
            pa_copy_py.append((t1 - t0) / 1000.0)
            del c1, c2, rb, pa_a, pa_b, raw_a, raw_b
            gc.collect()

        for kind, vals in [
            ("pyarrow_first", pa_first),
            ("pyarrow_repeat_all", pa_rep_all),
            ("pyarrow_repeat_batch_meds", pa_rep_per_batch_med),
            ("pyarrow_copy_rust", pa_copy_rust),
            ("pyarrow_copy_python", pa_copy_py),
        ]:
            med, iqr, lo, hi, _ = summarize_us(vals)
            print(
                f"PART_C kind={kind} rows={n} n={len(vals)} med_us={med:.3f} iqr_us={iqr:.3f} min_us={lo:.3f} max_us={hi:.3f} raw_us={[round(x, 3) for x in vals[:10]]}"
            )

        # 2. polars 1-chunk DataFrame via PyRecordBatchReader
        pl1_first = []
        pl1_rep_all = []
        pl1_rep_batch_meds = []
        pl1_copy_rust = []

        for b_idx in range(n_new_batches):
            idx = pl.int_range(b_idx, b_idx + n, eager=True)
            df = pl.DataFrame({"a": idx.cast(pl.Int64), "b": idx.cast(pl.Float64)})
            assert df.n_chunks() == 1

            t0 = time.perf_counter_ns()
            got_rows = k10_ext.extract_stream_only(df)
            t1 = time.perf_counter_ns()
            assert got_rows == n
            pl1_first.append((t1 - t0) / 1000.0)

            rep_batch = []
            for _ in range(n_repeats):
                t0 = time.perf_counter_ns()
                got_rows = k10_ext.extract_stream_only(df)
                t1 = time.perf_counter_ns()
                assert got_rows == n
                us = (t1 - t0) / 1000.0
                rep_batch.append(us)
                pl1_rep_all.append(us)
            pl1_rep_batch_meds.append(statistics.median(rep_batch))

            t0 = time.perf_counter_ns()
            cbytes = k10_ext.copy_stream_bytes(df)
            t1 = time.perf_counter_ns()
            assert cbytes == n * 16
            pl1_copy_rust.append((t1 - t0) / 1000.0)
            del df, idx
            gc.collect()

        for kind, vals in [
            ("polars_1chunk_first", pl1_first),
            ("polars_1chunk_repeat_all", pl1_rep_all),
            ("polars_1chunk_repeat_batch_meds", pl1_rep_batch_meds),
            ("polars_1chunk_copy_rust", pl1_copy_rust),
        ]:
            med, iqr, lo, hi, _ = summarize_us(vals)
            print(
                f"PART_C kind={kind} rows={n} n={len(vals)} med_us={med:.3f} iqr_us={iqr:.3f} min_us={lo:.3f} max_us={hi:.3f} raw_us={[round(x, 3) for x in vals[:10]]}"
            )

        # 3. polars 2-chunk DataFrame via pl.concat([a, b], rechunk=False)
        pl2_first = []
        pl2_rep_all = []
        pl2_rep_batch_meds = []
        pl2_chunks_after = []

        half = n // 2
        for b_idx in range(n_new_batches):
            idx_a = pl.int_range(b_idx, b_idx + half, eager=True)
            idx_b = pl.int_range(b_idx + half, b_idx + n, eager=True)
            df_a = pl.DataFrame({"a": idx_a.cast(pl.Int64), "b": idx_a.cast(pl.Float64)})
            df_b = pl.DataFrame({"a": idx_b.cast(pl.Int64), "b": idx_b.cast(pl.Float64)})
            df2 = pl.concat([df_a, df_b], rechunk=False)
            assert df2.n_chunks() == 2

            t0 = time.perf_counter_ns()
            got_rows = k10_ext.extract_stream_only(df2)
            t1 = time.perf_counter_ns()
            assert got_rows == n
            pl2_first.append((t1 - t0) / 1000.0)
            pl2_chunks_after.append(df2.n_chunks())

            rep_batch = []
            for _ in range(n_repeats):
                t0 = time.perf_counter_ns()
                got_rows = k10_ext.extract_stream_only(df2)
                t1 = time.perf_counter_ns()
                assert got_rows == n
                us = (t1 - t0) / 1000.0
                rep_batch.append(us)
                pl2_rep_all.append(us)
            pl2_rep_batch_meds.append(statistics.median(rep_batch))
            del df2, df_a, df_b, idx_a, idx_b
            gc.collect()

        for kind, vals in [
            ("polars_2chunk_first", pl2_first),
            ("polars_2chunk_repeat_all", pl2_rep_all),
            ("polars_2chunk_repeat_batch_meds", pl2_rep_batch_meds),
        ]:
            med, iqr, lo, hi, _ = summarize_us(vals)
            print(
                f"PART_C kind={kind} rows={n} n={len(vals)} med_us={med:.3f} iqr_us={iqr:.3f} min_us={lo:.3f} max_us={hi:.3f} chunks_after={set(pl2_chunks_after)} raw_us={[round(x, 3) for x in vals[:10]]}"
            )


def main() -> None:
    gil = sys._is_gil_enabled() if hasattr(sys, "_is_gil_enabled") else True
    print(
        f"ENV python={sys.version.split()[0]} gil_enabled={gil} platform={sys.platform} "
        f"pyarrow={pa.__version__} polars={pl.__version__}"
    )
    run_controls()
    run_part_a()
    run_part_b()
    run_part_c()


if __name__ == "__main__":
    main()
