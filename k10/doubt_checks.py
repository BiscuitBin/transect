import gc
import statistics
import struct
import time

import polars as pl
import pyarrow as pa
import k10_ext


def run_warm_path_vs_cold_path() -> None:
    """Test whether the ~60-100 us first-export time vs ~3.5 us repeat time is
    per-batch lazy work or cold-code/cache eviction after batch creation + gc.collect()."""
    print("=== DOUBT_CHECK_1: FIRST EXPORT WITH WARM CODE PATH IMMEDIATELY BEFORE ===")
    dummy_pa = pa.RecordBatch.from_arrays(
        [pa.array([1, 2], type=pa.int64()), pa.array([1.0, 2.0], type=pa.float64())],
        names=["a", "b"],
    )
    dummy_pl = pl.DataFrame({"a": pl.Series([1, 2], dtype=pl.Int64), "b": pl.Series([1.0, 2.0], dtype=pl.Float64)})

    for n in (100, 1_000_000, 10_000_000):
        pa_first_cold = []
        pa_first_warm_path = []
        pa_rep = []

        for b_idx in range(10):
            raw_a = bytearray(n * 8)
            raw_b = bytearray(n * 8)
            raw_a[0:8] = struct.pack("<q", b_idx + 1)
            raw_b[0:8] = struct.pack("<d", float(b_idx + 1))
            rb_cold = pa.RecordBatch.from_arrays(
                [
                    pa.Array.from_buffers(pa.int64(), n, [None, pa.py_buffer(raw_a)]),
                    pa.Array.from_buffers(pa.float64(), n, [None, pa.py_buffer(raw_b)]),
                ],
                names=["a", "b"],
            )
            # Measure cold (no warm call in between)
            t0 = time.perf_counter_ns()
            k10_ext.extract_record_batch_only(rb_cold)
            t1 = time.perf_counter_ns()
            pa_first_cold.append((t1 - t0) / 1000.0)
            del rb_cold, raw_a, raw_b
            gc.collect()

            raw_a2 = bytearray(n * 8)
            raw_b2 = bytearray(n * 8)
            raw_a2[0:8] = struct.pack("<q", b_idx + 101)
            raw_b2[0:8] = struct.pack("<d", float(b_idx + 101))
            rb_warm = pa.RecordBatch.from_arrays(
                [
                    pa.Array.from_buffers(pa.int64(), n, [None, pa.py_buffer(raw_a2)]),
                    pa.Array.from_buffers(pa.float64(), n, [None, pa.py_buffer(raw_b2)]),
                ],
                names=["a", "b"],
            )
            # Warm PyO3/Arrow export code path on unrelated dummy_pa right before timing brand-new rb_warm!
            for _ in range(5):
                k10_ext.extract_record_batch_only(dummy_pa)
            t0 = time.perf_counter_ns()
            k10_ext.extract_record_batch_only(rb_warm)
            t1 = time.perf_counter_ns()
            pa_first_warm_path.append((t1 - t0) / 1000.0)

            t0 = time.perf_counter_ns()
            k10_ext.extract_record_batch_only(rb_warm)
            t1 = time.perf_counter_ns()
            pa_rep.append((t1 - t0) / 1000.0)
            del rb_warm, raw_a2, raw_b2
            gc.collect()

        print(
            f"DOUBT_PA rows={n} first_cold_med_us={statistics.median(pa_first_cold):.3f} "
            f"first_warm_path_med_us={statistics.median(pa_first_warm_path):.3f} "
            f"second_call_med_us={statistics.median(pa_rep):.3f}"
        )

        # Same check for Polars 1-chunk
        pl_first_cold = []
        pl_first_warm_path = []
        pl_rep = []
        for b_idx in range(10):
            idx = pl.int_range(b_idx, b_idx + n, eager=True)
            df_cold = pl.DataFrame({"a": idx.cast(pl.Int64), "b": idx.cast(pl.Float64)})
            t0 = time.perf_counter_ns()
            k10_ext.extract_stream_only(df_cold)
            t1 = time.perf_counter_ns()
            pl_first_cold.append((t1 - t0) / 1000.0)
            del df_cold, idx
            gc.collect()

            idx2 = pl.int_range(b_idx + 100, b_idx + 100 + n, eager=True)
            df_warm = pl.DataFrame({"a": idx2.cast(pl.Int64), "b": idx2.cast(pl.Float64)})
            for _ in range(5):
                k10_ext.extract_stream_only(dummy_pl)
            t0 = time.perf_counter_ns()
            k10_ext.extract_stream_only(df_warm)
            t1 = time.perf_counter_ns()
            pl_first_warm_path.append((t1 - t0) / 1000.0)

            t0 = time.perf_counter_ns()
            k10_ext.extract_stream_only(df_warm)
            t1 = time.perf_counter_ns()
            pl_rep.append((t1 - t0) / 1000.0)
            del df_warm, idx2
            gc.collect()

        print(
            f"DOUBT_PL1 rows={n} first_cold_med_us={statistics.median(pl_first_cold):.3f} "
            f"first_warm_path_med_us={statistics.median(pl_first_warm_path):.3f} "
            f"second_call_med_us={statistics.median(pl_rep):.3f}"
        )


def run_polars_2chunk_different_chunk_layout() -> None:
    """Verify whether Polars 2-chunk rechunk happens when chunks are misaligned vs aligned,
    and when passing a 2-chunk frame with only numeric columns (no Utf8View)."""
    print("=== DOUBT_CHECK_2: POLARS 2-CHUNK NUMERIC-ONLY RECHUNK CHECK ===")
    n = 1_000_000
    half = n // 2
    df_a = pl.DataFrame({"a": pl.int_range(0, half, eager=True), "b": pl.int_range(0, half, eager=True).cast(pl.Float64)})
    df_b = pl.DataFrame({"a": pl.int_range(half, n, eager=True), "b": pl.int_range(half, n, eager=True).cast(pl.Float64)})
    df2 = pl.concat([df_a, df_b], rechunk=False)
    before = df2.n_chunks()
    t0 = time.perf_counter_ns()
    reps2, held2 = k10_ext.inspect_stream_and_hold(df2, include_checksum=False)
    t1 = time.perf_counter_ns()
    after = df2.n_chunks()
    reps_a, held_a = k10_ext.inspect_stream_and_hold(df_a, include_checksum=False)
    reps_b, held_b = k10_ext.inspect_stream_and_hold(df_b, include_checksum=False)
    src_ptrs = {b["ptr"] for r in (reps_a[0], reps_b[0]) for c in r["columns"] for b in c["buffers"] if b is not None}
    out_ptrs = [b["ptr"] for c in reps2[0]["columns"] for b in c["buffers"] if b is not None]
    matches = sum(1 for p in out_ptrs if p in src_ptrs)
    print(
        f"DOUBT_PL2_NUM rows={n} chunks_before={before} chunks_after={after} "
        f"stream_batches={len(reps2)} first_export_us={(t1 - t0) / 1000.0:.3f} "
        f"matched_src_ptrs={matches}/{len(out_ptrs)}"
    )
    del held_b, held_a, held2, df2, df_b, df_a


if __name__ == "__main__":
    run_warm_path_vs_cold_path()
    run_polars_2chunk_different_chunk_layout()
