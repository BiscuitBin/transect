from __future__ import annotations

import multiprocessing
import os
import platform
import statistics
import sys
import sysconfig
import tempfile
import threading
import time
from contextlib import contextmanager
from typing import Any, Iterator

import polars as pl
import pyarrow as pa
import pytest

from p3_python_ffi import (
    MockCollectorServer,
    RustPublisher,
    extract_py_record_batch_strict,
    inspect_arrow_input,
)

# ---------------------------------------------------------------------------
# Globals used by multiprocessing "fork" tests so children inherit the live
# parent publisher and barrier directly across os.fork().
# ---------------------------------------------------------------------------
_FORK_PUBLISHER: RustPublisher | None = None
_FORK_BARRIER: Any = None
_FORK_BATCH: pa.RecordBatch | None = None


@contextmanager
def short_socket_path(filename: str = "s.sock") -> Iterator[str]:
    """Create a short Unix socket path safe for macOS's 104-byte sun_path limit."""
    with tempfile.TemporaryDirectory(prefix="p3_", dir="/tmp") as tmpdir:
        yield os.path.join(tmpdir, filename)


def _join_pool_with_timeout(pool: Any, timeout: float = 15.0) -> None:
    """Join a multiprocessing.Pool with a hard timeout so no test can hang."""
    joiner = threading.Thread(target=pool.join, daemon=True)
    joiner.start()
    joiner.join(timeout=timeout)
    if joiner.is_alive():
        pool.terminate()
        joiner.join(timeout=5.0)
        raise TimeoutError(f"multiprocessing.Pool.join() timed out after {timeout}s")


def _pyarrow_buffer_addrs(array: pa.Array) -> list[int | None]:
    return [buf.address if buf is not None else None for buf in array.buffers()]


@pytest.fixture(scope="session", autouse=True)
def _print_runtime_environment() -> None:
    gil_disabled = sysconfig.get_config_var("Py_GIL_DISABLED")
    gil_enabled = getattr(sys, "_is_gil_enabled", lambda: True)()
    print("\n=== Prototype 3 Runtime Environment ===")
    print(f"Platform:        {platform.platform()} ({platform.machine()})")
    print(f"Python:          {sys.version.splitlines()[0]}")
    print(f"Py_GIL_DISABLED: {gil_disabled!r} (_is_gil_enabled={gil_enabled})")
    print(f"pyarrow:         {pa.__version__}")
    print(f"polars:          {pl.__version__}")
    print(f"pytest:          {pytest.__version__}")
    print("=====================================\n")


# ---------------------------------------------------------------------------
# Test 1: Zero-copy PyCapsule interop (PyArrow + Polars) & O(1) timing
# ---------------------------------------------------------------------------


def test_pycapsule_zero_copy_interop() -> None:
    """Verify zero-copy PyCapsule transfer for both pyarrow.RecordBatch and polars.DataFrame.

    Asserts:
    - Exact schema (names, exact Arrow types, nullability, schema metadata), row count,
      and frame metadata fidelity after Arrow IPC roundtrip through MockCollectorServer.
    - Exact memory-address equality between Python-side data buffers (buffers()[1].address,
      plus validity bitmap and string/view buffers) and Rust-observed buffer pointers after
      pyo3-arrow extraction.
    - Transparent capsule method reporting: PyArrow uses __arrow_c_array__ (PyRecordBatch),
      whereas Polars DataFrame exposes __arrow_c_stream__ only (and fails strict PyRecordBatch).
    """
    with short_socket_path("p3_zc.sock") as sock_path:
        with MockCollectorServer(sock_path) as server:
            pub = RustPublisher(sock_path)
            try:
                # ---------------------------------------------------------------
                # Leg A: pyarrow.RecordBatch (__arrow_c_array__ via PyRecordBatch)
                # ---------------------------------------------------------------
                pa_schema = pa.schema(
                    [
                        pa.field("id", pa.int64(), nullable=False),
                        pa.field("score", pa.float64(), nullable=True),
                        pa.field("label", pa.string(), nullable=True),
                        pa.field("flag", pa.bool_(), nullable=False),
                    ],
                    metadata={b"origin": b"pyarrow", b"schema_ver": b"3"},
                )
                pa_batch = pa.record_batch(
                    [
                        pa.array([101, 102, 103, 104], type=pa.int64()),
                        pa.array([1.25, None, 3.75, 4.5], type=pa.float64()),
                        pa.array(["alpha", "beta", None, "delta"], type=pa.string()),
                        pa.array([True, False, True, False], type=pa.bool_()),
                    ],
                    schema=pa_schema,
                )

                assert hasattr(pa_batch, "__arrow_c_array__") is True
                assert hasattr(pa_batch, "__arrow_c_stream__") is True

                pa_py_addrs = {
                    name: _pyarrow_buffer_addrs(pa_batch.column(name))
                    for name in pa_batch.schema.names
                }

                # Strict PyRecordBatch (__arrow_c_array__ only) must succeed and match addresses.
                strict_pa = extract_py_record_batch_strict(pa_batch)
                assert strict_pa["used_protocol"] == "__arrow_c_array__"
                assert strict_pa["num_batches"] == 1
                assert strict_pa["num_rows"] == pa_batch.num_rows
                for col_info in strict_pa["batches"][0]["columns"]:
                    name = col_info["name"]
                    assert col_info["all_buffer_addrs"] == pa_py_addrs[name], (
                        f"PyArrow strict PyRecordBatch buffer address mismatch on column {name!r}: "
                        f"rust={col_info['all_buffer_addrs']} vs python={pa_py_addrs[name]}"
                    )

                # Publish via RustPublisher and verify zero-copy on the publish() path too.
                meta_pa = b'{"source":"pyarrow","seq":1}'
                pub.publish(meta_pa, pa_batch)
                pub_pa_info = pub.last_publish_info()
                assert pub_pa_info is not None
                assert pub_pa_info["used_protocol"] == "__arrow_c_array__"
                assert pub_pa_info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == (
                    pa_batch.column("id").buffers()[1].address
                )
                for col_info in pub_pa_info["batches"][0]["columns"]:
                    assert col_info["all_buffer_addrs"] == pa_py_addrs[col_info["name"]]

                assert server.wait_for_records(1, timeout_secs=5.0), "Timed out waiting for PyArrow record"
                pa_records = server.drain_records()
                assert len(pa_records) == 1
                rec_pa = pa_records[0]
                assert rec_pa.pid == os.getpid()
                assert rec_pa.metadata == meta_pa
                assert rec_pa.num_rows == 4
                assert rec_pa.num_batches == 1
                assert pa.schema(rec_pa.schema) == pa_schema
                assert rec_pa.schema_fields == [
                    ("id", "Int64", False),
                    ("score", "Float64", True),
                    ("label", "Utf8", True),
                    ("flag", "Boolean", False),
                ]
                assert rec_pa.schema_metadata == {"origin": "pyarrow", "schema_ver": "3"}

                print(
                    f"[zero-copy pyarrow] protocol={pub_pa_info['used_protocol']} "
                    f"id_addr={hex(pa_py_addrs['id'][1])} "
                    f"rust_addr={hex(pub_pa_info['batches'][0]['columns'][0]['data_buffer_addrs'][0])} "
                    f"schema={rec_pa.schema_fields}"
                )

                # ---------------------------------------------------------------
                # Leg B: polars.DataFrame passed directly (NOT df.to_arrow())
                # ---------------------------------------------------------------
                pl_df = pl.DataFrame(
                    {
                        "id": pl.Series([201, 202, 203, 204], dtype=pl.Int64),
                        "score": pl.Series([10.5, None, 30.5, 40.5], dtype=pl.Float64),
                        "label": pl.Series(
                            [
                                "polars_long_string_0001",
                                "polars_long_string_0002",
                                None,
                                "polars_long_string_0004",
                            ],
                            dtype=pl.String,
                        ),
                        "flag": pl.Series([False, True, False, True], dtype=pl.Boolean),
                    }
                )
                assert pl_df.n_chunks() == 1

                # Record exact capsule protocol surface of polars.DataFrame.
                pl_has_array = hasattr(pl_df, "__arrow_c_array__")
                pl_has_stream = hasattr(pl_df, "__arrow_c_stream__")
                assert pl_has_array is False, (
                    "Unexpected: polars.DataFrame now exposes __arrow_c_array__"
                )
                assert pl_has_stream is True

                # Prove strict PyRecordBatch (__arrow_c_array__ only) rejects polars.DataFrame.
                with pytest.raises((AttributeError, TypeError, ValueError)):
                    extract_py_record_batch_strict(pl_df)

                # Obtain Polars' live backing buffer addresses via two independent zero-copy
                # Arrow views (newest compat_level and __arrow_c_stream__) to confirm Polars
                # holds stable in-place buffers rather than allocating fresh copies per export.
                pl_ref_table = pl_df.to_arrow(compat_level=pl.CompatLevel.newest())
                pl_stream_ref = pa.RecordBatchReader.from_stream(pl_df).read_next_batch()
                pl_py_addrs: dict[str, list[int | None]] = {}
                for name in pl_df.columns:
                    tbl_addrs = _pyarrow_buffer_addrs(pl_ref_table.column(name).chunk(0))
                    stm_addrs = _pyarrow_buffer_addrs(pl_stream_ref.column(name))
                    assert tbl_addrs == stm_addrs, (
                        f"Polars export addresses were unstable on column {name!r}: "
                        f"to_arrow(newest)={tbl_addrs} vs from_stream={stm_addrs}"
                    )
                    pl_py_addrs[name] = stm_addrs

                # Publish the Polars DataFrame itself (NOT df.to_arrow())!
                meta_pl = b'{"source":"polars","seq":2}'
                pub.publish(meta_pl, pl_df)
                pub_pl_info = pub.last_publish_info()
                assert pub_pl_info is not None
                assert pub_pl_info["has_arrow_c_array"] is False
                assert pub_pl_info["has_arrow_c_stream"] is True
                assert pub_pl_info["used_protocol"] == "__arrow_c_stream__"
                assert pub_pl_info["num_batches"] == 1
                assert pub_pl_info["num_rows"] == 4

                # Verify bit-for-bit buffer address equality for EVERY column (including
                # int64 values, float64 validity+values, Utf8View views+variadic data, bool).
                for col_info in pub_pl_info["batches"][0]["columns"]:
                    name = col_info["name"]
                    assert col_info["all_buffer_addrs"] == pl_py_addrs[name], (
                        f"Polars single-chunk buffer address mismatch on column {name!r}: "
                        f"rust={col_info['all_buffer_addrs']} vs polars={pl_py_addrs[name]}"
                    )

                assert server.wait_for_records(2, timeout_secs=5.0), "Timed out waiting for Polars record"
                pl_records = server.drain_records()
                assert len(pl_records) == 1
                rec_pl = pl_records[0]
                assert rec_pl.pid == os.getpid()
                assert rec_pl.metadata == meta_pl
                assert rec_pl.num_rows == 4
                assert rec_pl.num_batches == 1

                # Assert the EXACT schema that really arrives (Polars exports String as Utf8View /
                # string_view, NOT Utf8 or LargeUtf8, and marks all columns nullable=True).
                expected_pl_schema = pa.schema(
                    [
                        pa.field("id", pa.int64(), nullable=True),
                        pa.field("score", pa.float64(), nullable=True),
                        pa.field("label", pa.string_view(), nullable=True),
                        pa.field("flag", pa.bool_(), nullable=True),
                    ]
                )
                assert pa.schema(rec_pl.schema) == expected_pl_schema
                assert rec_pl.schema_fields == [
                    ("id", "Int64", True),
                    ("score", "Float64", True),
                    ("label", "Utf8View", True),
                    ("flag", "Boolean", True),
                ]
                assert server.errors() == []

                print(
                    f"[zero-copy polars single-chunk] protocol={pub_pl_info['used_protocol']} "
                    f"id_addr={hex(pl_py_addrs['id'][1])} "
                    f"rust_addr={hex(pub_pl_info['batches'][0]['columns'][0]['data_buffer_addrs'][0])} "
                    f"schema={rec_pl.schema_fields}"
                )
            finally:
                pub.close()


def test_polars_multichunk_rechunks_on_arrow_c_stream() -> None:
    """Document and prove what Polars actually does when exporting a multi-chunk DataFrame.

    Polars 2.2.0 rechunks a multi-chunk DataFrame in place during `__arrow_c_stream__()`,
    allocating a new contiguous buffer (O(N) copy) on the first export; subsequent exports
    of the now single-chunk DataFrame are zero-copy.
    """
    df1 = pl.DataFrame({"id": pl.int_range(0, 100_000, eager=True)})
    df2 = pl.DataFrame({"id": pl.int_range(100_000, 200_000, eager=True)})
    df_multi = pl.concat([df1, df2], rechunk=False)
    assert df_multi.n_chunks() == 2

    addr1 = df1.to_arrow(compat_level=pl.CompatLevel.newest()).column("id").chunk(0).buffers()[1].address
    addr2 = df2.to_arrow(compat_level=pl.CompatLevel.newest()).column("id").chunk(0).buffers()[1].address

    first_export = inspect_arrow_input(df_multi)
    assert first_export["used_protocol"] == "__arrow_c_stream__"
    assert first_export["num_rows"] == 200_000
    assert first_export["num_batches"] == 1
    first_rust_addr = first_export["batches"][0]["columns"][0]["data_buffer_addrs"][0]

    # Prove Polars mutated df_multi in place to 1 chunk and copied into a new address.
    assert df_multi.n_chunks() == 1
    assert first_rust_addr != addr1 and first_rust_addr != addr2

    # Second export of the now-rechunked DataFrame IS zero-copy (same address).
    second_export = inspect_arrow_input(df_multi)
    second_rust_addr = second_export["batches"][0]["columns"][0]["data_buffer_addrs"][0]
    assert second_rust_addr == first_rust_addr

    print(
        f"[polars multi-chunk] before_addrs=({hex(addr1)}, {hex(addr2)}) -> "
        f"first_export_addr={hex(first_rust_addr)} (rechunked/copied, "
        f"{first_export['extract_ns'] / 1000.0:.1f} us) -> "
        f"second_export_addr={hex(second_rust_addr)} (zero-copy, "
        f"{second_export['extract_ns'] / 1000.0:.1f} us)"
    )


def test_pycapsule_o1_extraction_timing() -> None:
    """Time pure Rust PyCapsule extraction for small (100 rows) vs large (10M rows, 160 MB)
    batches for both PyArrow and Polars to verify O(1) transfer time.
    """
    small_rows = 100
    large_rows = 10_000_000  # 2 * int64/float64 = 16 bytes/row -> 160 MB (~152.6 MiB)

    pa_small = pa.record_batch(
        [
            pa.array(range(small_rows), type=pa.int64()),
            pa.array([float(i) for i in range(small_rows)], type=pa.float64()),
        ],
        names=["a", "b"],
    )
    # Construct large Arrow buffers quickly via Polars int_range -> zero-copy PyArrow batch.
    pl_large = pl.DataFrame(
        {
            "a": pl.int_range(0, large_rows, eager=True),
            "b": pl.int_range(0, large_rows, eager=True).cast(pl.Float64),
        }
    )
    assert pl_large.n_chunks() == 1
    pa_large = pa.RecordBatchReader.from_stream(pl_large).read_next_batch()
    assert pa_large.num_rows == large_rows
    assert pa_large.nbytes == large_rows * 16

    pl_small = pl.DataFrame(
        {
            "a": pl.int_range(0, small_rows, eager=True),
            "b": pl.int_range(0, small_rows, eager=True).cast(pl.Float64),
        }
    )

    def _bench_extract(obj: Any, expected_addr: int, iterations: int = 30) -> list[float]:
        # Warmup
        for _ in range(5):
            info = inspect_arrow_input(obj)
            assert info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == expected_addr
        times_us: list[float] = []
        for _ in range(iterations):
            info = inspect_arrow_input(obj)
            assert info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == expected_addr
            times_us.append(info["extract_ns"] / 1000.0)
        return times_us

    pa_small_addr = pa_small.column("a").buffers()[1].address
    pa_large_addr = pa_large.column("a").buffers()[1].address
    pl_small_addr = pl_small.to_arrow(compat_level=pl.CompatLevel.newest()).column("a").chunk(0).buffers()[1].address
    pl_large_addr = pl_large.to_arrow(compat_level=pl.CompatLevel.newest()).column("a").chunk(0).buffers()[1].address

    pa_small_us = _bench_extract(pa_small, pa_small_addr)
    pa_large_us = _bench_extract(pa_large, pa_large_addr)
    pl_small_us = _bench_extract(pl_small, pl_small_addr)
    pl_large_us = _bench_extract(pl_large, pl_large_addr)

    # Also measure first-export copy time of an equivalent 160 MB 2-chunk Polars DataFrame
    # to contrast O(N) rechunking against O(1) zero-copy extraction.
    pl_half1 = pl.DataFrame(
        {
            "a": pl.int_range(0, large_rows // 2, eager=True),
            "b": pl.int_range(0, large_rows // 2, eager=True).cast(pl.Float64),
        }
    )
    pl_half2 = pl.DataFrame(
        {
            "a": pl.int_range(large_rows // 2, large_rows, eager=True),
            "b": pl.int_range(large_rows // 2, large_rows, eager=True).cast(pl.Float64),
        }
    )
    pl_large_multi = pl.concat([pl_half1, pl_half2], rechunk=False)
    assert pl_large_multi.n_chunks() == 2
    multi_first = inspect_arrow_input(pl_large_multi)
    multi_first_us = multi_first["extract_ns"] / 1000.0

    pa_small_med = statistics.median(pa_small_us)
    pa_large_med = statistics.median(pa_large_us)
    pl_small_med = statistics.median(pl_small_us)
    pl_large_med = statistics.median(pl_large_us)

    print("\n=== O(1) PyCapsule Extraction Timing (30 runs, after 5 warmups) ===")
    print(
        f"PyArrow small (100 rows, 1.6 KB):      median={pa_small_med:.2f} us  "
        f"min={min(pa_small_us):.2f} us  max={max(pa_small_us):.2f} us"
    )
    print(
        f"PyArrow large (10M rows, 160 MB):      median={pa_large_med:.2f} us  "
        f"min={min(pa_large_us):.2f} us  max={max(pa_large_us):.2f} us  "
        f"ratio={pa_large_med / max(pa_small_med, 0.01):.2f}x"
    )
    print(
        f"Polars  small (100 rows, 1.6 KB):      median={pl_small_med:.2f} us  "
        f"min={min(pl_small_us):.2f} us  max={max(pl_small_us):.2f} us"
    )
    print(
        f"Polars  large (10M rows, 160 MB, 1ch): median={pl_large_med:.2f} us  "
        f"min={min(pl_large_us):.2f} us  max={max(pl_large_us):.2f} us  "
        f"ratio={pl_large_med / max(pl_small_med, 0.01):.2f}x"
    )
    print(
        f"Polars  large (10M rows, 160 MB, 2ch): first_export={multi_first_us:.2f} us "
        f"({multi_first_us / 1000.0:.2f} ms, includes in-place rechunk copy)"
    )

    # A 100,000x increase in row count (1.6 KB -> 160 MB) must stay sub-millisecond
    # (an O(N) memcpy of 160 MB takes multiple milliseconds even on fast RAM).
    assert pa_large_med < 1000.0, f"PyArrow 160 MB extraction too slow for O(1): {pa_large_med:.2f} us"
    assert pl_large_med < 1000.0, f"Polars 160 MB single-chunk extraction too slow for O(1): {pl_large_med:.2f} us"


# ---------------------------------------------------------------------------
# Test 2: multiprocessing fork() safety + negative control (check_pid=False)
# ---------------------------------------------------------------------------


def _fork_worker(worker_idx: int, n_batches: int) -> tuple[int, int, int, int]:
    """Worker executed inside a forked multiprocessing.Pool child."""
    assert _FORK_PUBLISHER is not None
    assert _FORK_BARRIER is not None
    assert _FORK_BATCH is not None

    # Barrier guarantees all 4 pool workers are active simultaneously and each
    # runs exactly one task (no single worker can steal multiple tasks).
    _FORK_BARRIER.wait(timeout=15.0)

    pid = os.getpid()
    sent = 0
    for seq in range(n_batches):
        meta = f"worker={worker_idx};seq={seq};pid={pid}".encode("ascii")
        _FORK_PUBLISHER.publish(meta, _FORK_BATCH)
        sent += 1

    return (
        pid,
        _FORK_PUBLISHER.connected_pid(),
        _FORK_PUBLISHER.reconnect_count(),
        sent,
    )


def _run_fork_scenario(*, check_pid: bool) -> None:
    global _FORK_PUBLISHER, _FORK_BARRIER, _FORK_BATCH

    parent_pid = os.getpid()
    n_workers = 4
    batches_per_worker = 50
    expected_after_pool = 1 + n_workers * batches_per_worker  # 201

    # Make the batch large enough (~16 KB) that concurrent writes from 4 processes
    # sharing a single Unix socket fd in the control case can even reveal interleaving,
    # while staying fast for 201 messages (~3.2 MB total).
    _FORK_BATCH = pa.record_batch(
        [
            pa.array(range(1024), type=pa.int64()),
            pa.array([float(i) * 0.5 for i in range(1024)], type=pa.float64()),
        ],
        names=["idx", "val"],
    )

    with short_socket_path("p3_fork.sock") as sock_path:
        server = MockCollectorServer(sock_path)
        pub = RustPublisher(sock_path, check_pid=check_pid)
        _FORK_PUBLISHER = pub
        ctx = multiprocessing.get_context("fork")
        _FORK_BARRIER = ctx.Barrier(n_workers)
        pool = None
        try:
            # 1. Parent publishes once pre-fork so its Unix socket connection is live.
            pub.publish(f"parent-prefork;pid={parent_pid}".encode("ascii"), _FORK_BATCH)
            assert server.wait_for_records(1, timeout_secs=5.0), (
                "Timed out waiting for parent pre-fork publish"
            )
            pre_stats = server.connection_stats()
            assert len(pre_stats) == 1
            parent_conn_id = pre_stats[0].connection_id
            assert pre_stats[0].pids == [parent_pid]
            assert pre_stats[0].frame_count == 1
            assert pub.connected_pid() == parent_pid

            # 2. Fork 4 worker processes inheriting the live global RustPublisher.
            pool = ctx.Pool(processes=n_workers)
            async_results = [
                pool.apply_async(_fork_worker, (worker_idx, batches_per_worker))
                for worker_idx in range(n_workers)
            ]

            worker_outputs: list[tuple[int, int, int, int]] = []
            worker_errors: list[BaseException] = []
            for res in async_results:
                try:
                    worker_outputs.append(res.get(timeout=20.0))
                except BaseException as exc:  # noqa: BLE001
                    worker_errors.append(exc)

            pool.close()
            _join_pool_with_timeout(pool, timeout=15.0)
            pool = None

            # Wait briefly for server threads to finish draining child connections.
            got_all = server.wait_for_records(expected_after_pool, timeout_secs=5.0)
            # Give exited child sockets a short window to report EOF on the server.
            if server.accepted_connections() > 1:
                deadline = time.monotonic() + 3.0
                while time.monotonic() < deadline:
                    stats_now = server.connection_stats()
                    child_conns = [c for c in stats_now if c.connection_id != parent_conn_id]
                    if len(child_conns) == n_workers and all(c.saw_eof for c in child_conns):
                        break
                    time.sleep(0.02)

            records = server.drain_records()
            stats = server.connection_stats()
            errors = server.errors()
            accepted = server.accepted_connections()

            print(f"\n=== Fork Test Summary (check_pid={check_pid}) ===")
            print(f"parent_pid={parent_pid} parent_conn_id={parent_conn_id}")
            print(f"worker_outputs={worker_outputs} worker_errors={worker_errors}")
            print(
                f"accepted_connections={accepted} records={len(records)} "
                f"got_all={got_all} server_errors={errors[:5]}"
            )
            for c in stats:
                print(f"  {c}")

            # 3. Discriminating assertions (must hold for check_pid=True and fail for check_pid=False).
            assert worker_errors == [], f"Forked workers raised errors: {worker_errors}"
            assert errors == [], f"Server recorded protocol/decode errors: {errors}"
            assert len(records) == expected_after_pool, (
                f"Expected {expected_after_pool} records, received {len(records)}"
            )

            child_pids = {out[0] for out in worker_outputs}
            assert len(child_pids) == n_workers, (
                f"Expected {n_workers} distinct child PIDs, got {child_pids}"
            )
            assert parent_pid not in child_pids

            seen_pids = {r.pid for r in records}
            assert seen_pids == {parent_pid, *child_pids}, (
                f"Expected 5 distinct PIDs, got {seen_pids}"
            )

            # Connection-level isolation assertions (Manager Addition #2).
            assert accepted == 5, f"Expected exactly 5 accepted connections, got {accepted}"
            assert len(stats) == 5, f"Expected 5 ConnectionInfo entries, got {len(stats)}"
            for c in stats:
                assert len(c.pids) == 1, (
                    f"Connection {c.connection_id} carried multiple PIDs: {c.pids}"
                )
                assert c.error is None, f"Connection {c.connection_id} errored: {c.error}"

            conn_by_id = {c.connection_id: c for c in stats}
            parent_conn = conn_by_id[parent_conn_id]
            assert parent_conn.pids == [parent_pid], (
                f"Parent connection {parent_conn_id} carried non-parent PIDs: {parent_conn.pids}"
            )
            assert parent_conn.frame_count == 1, (
                f"Parent connection {parent_conn_id} expected 1 pre-fork frame, got {parent_conn.frame_count}"
            )
            assert parent_conn.saw_eof is False, (
                "Parent connection saw unexpected EOF/shutdown after child workers exited"
            )
            assert parent_conn.closed is False, (
                "Parent connection was unexpectedly closed after child workers exited"
            )

            # Verify every record on parent_conn_id belongs to parent_pid and each child
            # connection received exactly 50 frames from its single child PID.
            parent_records = [r for r in records if r.connection_id == parent_conn_id]
            assert len(parent_records) == 1 and parent_records[0].pid == parent_pid
            for cid, c in conn_by_id.items():
                if cid == parent_conn_id:
                    continue
                assert c.frame_count == batches_per_worker
                assert c.saw_eof is True
                assert c.pids[0] in child_pids

            # Verify every worker reconnected exactly once under check_pid=True.
            for w_pid, w_conn_pid, w_reconnects, w_sent in worker_outputs:
                assert w_sent == batches_per_worker
                assert w_conn_pid == w_pid
                assert w_reconnects == 1

            # 4. Parent's original connection must STILL be usable after the pool finishes.
            pub.publish(f"parent-postfork;pid={parent_pid}".encode("ascii"), _FORK_BATCH)
            assert server.wait_for_records(expected_after_pool + 1, timeout_secs=5.0), (
                "Timed out waiting for post-fork parent publish"
            )
            post_records = server.drain_records()
            assert len(post_records) == 1
            assert post_records[0].pid == parent_pid
            assert post_records[0].connection_id == parent_conn_id, (
                f"Post-fork parent frame arrived on connection {post_records[0].connection_id} "
                f"instead of original parent connection {parent_conn_id}"
            )
            assert server.accepted_connections() == 5
            assert server.errors() == []
            assert pub.reconnect_count() == 0
            print(
                f"[post-fork parent publish] arrived on original connection_id="
                f"{post_records[0].connection_id} (accepted_connections={server.accepted_connections()})"
            )
        finally:
            if pool is not None:
                pool.terminate()
                _join_pool_with_timeout(pool, timeout=10.0)
            pub.close()
            server.close()
            _FORK_PUBLISHER = None
            _FORK_BARRIER = None
            _FORK_BATCH = None


def test_multiprocessing_fork_safety() -> None:
    """Verify PID-checked fork safety: 5 connections, 1 PID per connection, 201+1 frames,
    and parent connection remains open & usable after forked pool exits.
    """
    _run_fork_scenario(check_pid=True)


@pytest.mark.xfail(
    strict=True,
    reason="Negative control: with check_pid=False, forked children write down the inherited parent socket",
)
def test_multiprocessing_fork_safety_control_without_pid_check() -> None:
    """Negative control proving the fork assertions discriminate real FD isolation:
    disabling the PID check causes children to reuse the parent socket (accepted_connections=1,
    multi-PID frames on conn 1, and/or interleaved frame corruption), failing the assertions.
    """
    _run_fork_scenario(check_pid=False)


# ---------------------------------------------------------------------------
# Test 3: GIL release during 250 MB Arrow IPC publish + GIL-held control
# ---------------------------------------------------------------------------

# Numeric bound for GIL release: while Rust is encoding & writing 250 MiB of Arrow IPC
# inside py.detach(), the pure-Python counter thread must sustain at least 15% of its
# no-publisher single-core baseline rate strictly during in-flight publish() calls.
# (Under GIL held, the in-flight rate is 0.0 inc/s — 0.0% of baseline.)
MIN_IN_FLIGHT_RATE_RATIO = 0.15


def _run_counter_worker(
    check_fn: Any,
    stop_event: threading.Event,
    ready_event: threading.Event,
    out: dict[str, Any],
) -> None:
    ready_event.set()
    in_flight_increments = 0
    total_increments = 0
    t0 = time.perf_counter()
    while not stop_event.is_set():
        before = check_fn()
        local = 0
        for _ in range(64):
            local += 1
        total_increments += local
        if before and check_fn():
            in_flight_increments += local
    elapsed = time.perf_counter() - t0
    out["in_flight_increments"] = in_flight_increments
    out["total_increments"] = total_increments
    out["elapsed_s"] = elapsed


def _measure_baseline_counter_rate(pub: RustPublisher, duration_s: float = 0.3) -> float:
    stop = threading.Event()
    ready = threading.Event()
    out: dict[str, Any] = {}
    t = threading.Thread(
        target=_run_counter_worker,
        args=(pub.always_true, stop, ready, out),
        daemon=True,
    )
    t.start()
    assert ready.wait(timeout=5.0)
    time.sleep(duration_s)
    stop.set()
    t.join(timeout=10.0)
    assert not t.is_alive(), "Baseline counter thread hung"
    return out["in_flight_increments"] / out["elapsed_s"]


@pytest.fixture(scope="module")
def gil_25mib_batch() -> pa.RecordBatch:
    # 10 batches * 25 MiB = 250 MiB (262,144,000 bytes > 250 MB) of Arrow int64 data.
    rows_per_batch = 3_276_800  # 3,276,800 * 8 bytes = 26,214,400 bytes = 25 MiB
    batch = pa.record_batch(
        [pa.array(range(rows_per_batch), type=pa.int64())],
        names=["payload"],
    )
    assert batch.nbytes == 25 * 1024 * 1024
    return batch


def _run_gil_publish_benchmark(
    batch: pa.RecordBatch,
    *,
    release_gil: bool,
    simulated_delay_ms: int = 0,
) -> dict[str, Any]:
    n_batches = 10
    rows_per_batch = batch.num_rows
    assert batch.nbytes * n_batches == 250 * 1024 * 1024

    with short_socket_path("p3_gil.sock") as sock_path:
        with MockCollectorServer(sock_path) as server:
            pub = RustPublisher(
                sock_path,
                release_gil=release_gil,
                simulated_delay_ms=simulated_delay_ms,
            )
            try:
                baseline_rate = _measure_baseline_counter_rate(pub, duration_s=0.3)

                stop_counter = threading.Event()
                counter_ready = threading.Event()
                counter_out: dict[str, Any] = {}
                pub_out: dict[str, Any] = {}

                counter_thread = threading.Thread(
                    target=_run_counter_worker,
                    args=(pub.is_in_flight, stop_counter, counter_ready, counter_out),
                    daemon=True,
                )

                def _publisher_worker() -> None:
                    wall_t0 = time.perf_counter()
                    in_flight_wall = 0.0
                    per_call_ms: list[float] = []
                    for idx in range(n_batches):
                        meta = f"gil-batch-{idx}".encode("ascii")
                        c0 = time.perf_counter()
                        pub.publish(meta, batch)
                        dt = time.perf_counter() - c0
                        in_flight_wall += dt
                        per_call_ms.append(dt * 1000.0)
                    pub_out["wall_s"] = time.perf_counter() - wall_t0
                    pub_out["in_flight_wall_s"] = in_flight_wall
                    pub_out["per_call_ms"] = per_call_ms

                pub_thread = threading.Thread(target=_publisher_worker, daemon=True)

                counter_thread.start()
                assert counter_ready.wait(timeout=5.0)
                pub_thread.start()
                pub_thread.join(timeout=60.0)
                assert not pub_thread.is_alive(), "Publisher thread timed out"
                stop_counter.set()
                counter_thread.join(timeout=10.0)
                assert not counter_thread.is_alive(), "Counter thread timed out"

                assert server.wait_for_records(n_batches, timeout_secs=15.0), (
                    f"Server did not receive all {n_batches} batches"
                )
                records = server.drain_records()
                assert len(records) == n_batches
                assert sum(r.num_rows for r in records) == rows_per_batch * n_batches
                assert server.errors() == []

                in_flight_wall_s = pub_out["in_flight_wall_s"]
                wall_s = pub_out["wall_s"]
                in_flight_inc = counter_out["in_flight_increments"]
                total_inc = counter_out["total_increments"]
                in_flight_rate = in_flight_inc / in_flight_wall_s if in_flight_wall_s > 0 else 0.0
                overall_rate = total_inc / counter_out["elapsed_s"]
                ratio = in_flight_rate / baseline_rate if baseline_rate > 0 else 0.0

                wire_bytes = pub.bytes_written()
                ipc_bytes = pub.ipc_bytes_written()
                assert wire_bytes == server.total_wire_bytes()
                assert ipc_bytes == server.total_ipc_bytes()
                assert ipc_bytes >= 250 * 1024 * 1024

                result = {
                    "release_gil": release_gil,
                    "simulated_delay_ms": simulated_delay_ms,
                    "wall_s": wall_s,
                    "in_flight_wall_s": in_flight_wall_s,
                    "wire_bytes": wire_bytes,
                    "ipc_bytes": ipc_bytes,
                    "baseline_rate": baseline_rate,
                    "in_flight_increments": in_flight_inc,
                    "in_flight_rate": in_flight_rate,
                    "overall_rate": overall_rate,
                    "ratio": ratio,
                    "per_call_ms": pub_out["per_call_ms"],
                }
                print(
                    f"\n=== GIL Benchmark (release_gil={release_gil}, delay_ms={simulated_delay_ms}) ===\n"
                    f"  250 MiB wall time:     {wall_s:.4f} s (in-flight sum: {in_flight_wall_s:.4f} s)\n"
                    f"  Bytes written (wire):  {wire_bytes:,} bytes ({wire_bytes / (1024**2):.2f} MiB)\n"
                    f"  Bytes written (IPC):   {ipc_bytes:,} bytes ({ipc_bytes / (1024**2):.2f} MiB)\n"
                    f"  Baseline counter rate: {baseline_rate:,.0f} inc/s\n"
                    f"  In-flight increments:  {in_flight_inc:,}\n"
                    f"  In-flight rate:        {in_flight_rate:,.0f} inc/s ({ratio * 100:.1f}% of baseline)\n"
                    f"  Overall counter rate:  {overall_rate:,.0f} inc/s\n"
                    f"  Per-call ms (min/med/max): "
                    f"{min(pub_out['per_call_ms']):.1f} / "
                    f"{statistics.median(pub_out['per_call_ms']):.1f} / "
                    f"{max(pub_out['per_call_ms']):.1f} ms"
                )
                return result
            finally:
                pub.close()


def test_gil_release_concurrency(gil_25mib_batch: pa.RecordBatch) -> None:
    """Verify pure-Python counter thread advances at high rate strictly while Rust
    publishes 250 MiB of Arrow IPC batches inside py.detach().
    """
    released = _run_gil_publish_benchmark(
        gil_25mib_batch, release_gil=True, simulated_delay_ms=0
    )

    assert released["in_flight_increments"] > 0
    assert released["ratio"] >= MIN_IN_FLIGHT_RATE_RATIO, (
        f"In-flight Python counter rate ratio {released['ratio']:.3f} fell below bound "
        f"{MIN_IN_FLIGHT_RATE_RATIO:.2f} (in_flight_rate={released['in_flight_rate']:,.0f} inc/s, "
        f"baseline={released['baseline_rate']:,.0f} inc/s)"
    )


def test_gil_release_control_gil_held(gil_25mib_batch: pa.RecordBatch) -> None:
    """Control test: performing the exact same 250 MiB Arrow IPC publish with the GIL
    held (release_gil=False) completely stalls the Python counter while publish() is in flight.
    """
    held = _run_gil_publish_benchmark(
        gil_25mib_batch, release_gil=False, simulated_delay_ms=0
    )

    assert held["in_flight_increments"] == 0, (
        f"Control failed: counter advanced by {held['in_flight_increments']} while GIL was held!"
    )
    assert held["in_flight_rate"] == 0.0
    assert held["ratio"] == 0.0
    assert held["overall_rate"] < held["baseline_rate"] * 0.65, (
        f"Control failed: overall rate under GIL held ({held['overall_rate']:,.0f} inc/s) "
        f"was not visibly stalled relative to baseline ({held['baseline_rate']:,.0f} inc/s)"
    )
