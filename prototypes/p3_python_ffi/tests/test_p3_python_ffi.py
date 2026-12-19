from __future__ import annotations

import multiprocessing
import os
import platform
import socket
import statistics
import sys
import sysconfig
import tempfile
import threading
import time
from collections import defaultdict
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


def _measure_unix_sock_bufs() -> tuple[int, int]:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        sndbuf = sock.getsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF)
        rcvbuf = sock.getsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF)
        return sndbuf, rcvbuf
    finally:
        sock.close()


@pytest.fixture(scope="session", autouse=True)
def _print_runtime_environment() -> None:
    gil_disabled = sysconfig.get_config_var("Py_GIL_DISABLED")
    gil_enabled = getattr(sys, "_is_gil_enabled", lambda: True)()
    sndbuf, rcvbuf = _measure_unix_sock_bufs()
    print("\n=== Prototype 3 Runtime Environment ===")
    print(f"Platform:        {platform.platform()} ({platform.machine()})")
    print(f"Python:          {sys.version.splitlines()[0]}")
    print(f"Py_GIL_DISABLED: {gil_disabled!r} (_is_gil_enabled={gil_enabled})")
    print(f"pyarrow:         {pa.__version__}")
    print(f"polars:          {pl.__version__}")
    print(f"pytest:          {pytest.__version__}")
    print(f"AF_UNIX buffers: SO_SNDBUF={sndbuf} bytes, SO_RCVBUF={rcvbuf} bytes")
    print("=====================================\n")


# ---------------------------------------------------------------------------
# Test 1: Zero-copy PyCapsule interop (PyArrow + Polars), sliced batch,
#         multi-chunk Polars, default to_arrow() check, and O(1) timing
# ---------------------------------------------------------------------------


def test_pycapsule_zero_copy_interop() -> None:
    """Verify zero-copy PyCapsule transfer for both pyarrow.RecordBatch and polars.DataFrame.

    Asserts (covering R2, R7, and Manager Addition #1):
    - Exact schema with `equals(..., check_metadata=True)` including field-level and
      schema-level metadata on PyArrow, and exact Polars schema/metadata (`Utf8View`, no metadata).
    - Arbitrary message metadata bytes: JSON ASCII, empty `b""`, embedded NULs, and invalid UTF-8.
    - Exact memory-address equality between Python and Rust buffers:
      * PyArrow: all buffers on both strict `PyRecordBatch` (`__arrow_c_array__`) and `publish()`.
      * Polars: pre-export native pointer (`df[col]._s.as_single_ptr()`, private Polars 2.2.0 API)
        captured BEFORE ANY Arrow export for numeric columns (`id`, `score`) so the VERY FIRST
        export of that never-exported DataFrame is Rust `publish()`, plus post-export cross-check
        for `label` (`Utf8View`) and `flag` (`Boolean`).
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
                        pa.field(
                            "id",
                            pa.int64(),
                            nullable=False,
                            metadata={b"unit": b"row_id", b"encoding": b"plain"},
                        ),
                        pa.field(
                            "score",
                            pa.float64(),
                            nullable=True,
                            metadata={b"unit": b"points"},
                        ),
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

                assert server.wait_for_records(1, timeout_secs=5.0), (
                    "Timed out waiting for PyArrow record"
                )
                pa_records = server.drain_records()
                assert len(pa_records) == 1
                rec_pa = pa_records[0]
                assert rec_pa.pid == os.getpid()
                assert rec_pa.metadata == meta_pa
                assert rec_pa.num_rows == 4
                assert rec_pa.num_batches == 1
                decoded_pa_schema = pa.schema(rec_pa.schema)
                assert decoded_pa_schema.equals(pa_schema, check_metadata=True), (
                    f"PyArrow schema+metadata mismatch:\n{decoded_pa_schema}\nvs\n{pa_schema}"
                )
                assert decoded_pa_schema.field("id").metadata == {
                    b"unit": b"row_id",
                    b"encoding": b"plain",
                }
                assert decoded_pa_schema.field("score").metadata == {b"unit": b"points"}
                assert decoded_pa_schema.metadata == {b"origin": b"pyarrow", b"schema_ver": b"3"}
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
                    f"schema_eq_with_meta=True schema={rec_pa.schema_fields}"
                )

                # ---------------------------------------------------------------
                # Leg B: polars.DataFrame passed directly (NEVER previously exported!)
                # ---------------------------------------------------------------
                # First prove strict PyRecordBatch rejects polars.DataFrame on a separate frame
                # so `pl_df` below remains completely untouched before `pub.publish()`.
                pl_probe = pl.DataFrame({"x": [1, 2, 3]})
                assert hasattr(pl_probe, "__arrow_c_array__") is False
                assert hasattr(pl_probe, "__arrow_c_stream__") is True
                with pytest.raises((AttributeError, TypeError, ValueError)):
                    extract_py_record_batch_strict(pl_probe)

                # Fresh, never-exported single-chunk Polars DataFrame.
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
                assert hasattr(pl_df, "__arrow_c_array__") is False
                assert hasattr(pl_df, "__arrow_c_stream__") is True

                # Capture Polars' native backing pointers BEFORE ANY Arrow export using the
                # private Polars 2.2.0 API `Series._s.as_single_ptr()` (supported for numeric
                # columns; confirm it is unsupported for `str` and `bool`).
                native_id_ptr = pl_df["id"]._s.as_single_ptr()
                native_score_ptr = pl_df["score"]._s.as_single_ptr()
                with pytest.raises(pl.exceptions.InvalidOperationError):
                    pl_df["label"]._s.as_single_ptr()
                with pytest.raises(pl.exceptions.InvalidOperationError):
                    pl_df["flag"]._s.as_single_ptr()

                # Make the VERY FIRST Arrow export of `pl_df` the Rust `publish()` call!
                meta_pl = b'{"source":"polars","seq":2}'
                pub.publish(meta_pl, pl_df)
                pub_pl_info = pub.last_publish_info()
                assert pub_pl_info is not None
                assert pub_pl_info["has_arrow_c_array"] is False
                assert pub_pl_info["has_arrow_c_stream"] is True
                assert pub_pl_info["used_protocol"] == "__arrow_c_stream__"
                assert pub_pl_info["num_batches"] == 1
                assert pub_pl_info["num_rows"] == 4

                rust_pl_cols = {c["name"]: c for c in pub_pl_info["batches"][0]["columns"]}
                assert rust_pl_cols["id"]["data_buffer_addrs"][0] == native_id_ptr, (
                    f"Polars FIRST-export id buffer mismatch: "
                    f"rust={hex(rust_pl_cols['id']['data_buffer_addrs'][0])} vs "
                    f"native as_single_ptr={hex(native_id_ptr)}"
                )
                assert rust_pl_cols["score"]["data_buffer_addrs"][0] == native_score_ptr, (
                    f"Polars FIRST-export score buffer mismatch: "
                    f"rust={hex(rust_pl_cols['score']['data_buffer_addrs'][0])} vs "
                    f"native as_single_ptr={hex(native_score_ptr)}"
                )

                # Post-export cross-check for all columns (including Utf8View `label` and `flag`).
                pl_ref_table = pl_df.to_arrow(compat_level=pl.CompatLevel.newest())
                pl_stream_ref = pa.RecordBatchReader.from_stream(pl_df).read_next_batch()
                for name in pl_df.columns:
                    tbl_addrs = _pyarrow_buffer_addrs(pl_ref_table.column(name).chunk(0))
                    stm_addrs = _pyarrow_buffer_addrs(pl_stream_ref.column(name))
                    assert tbl_addrs == stm_addrs
                    assert rust_pl_cols[name]["all_buffer_addrs"] == stm_addrs, (
                        f"Polars post-export buffer address mismatch on column {name!r}: "
                        f"rust={rust_pl_cols[name]['all_buffer_addrs']} vs arrow={stm_addrs}"
                    )

                assert server.wait_for_records(2, timeout_secs=5.0), (
                    "Timed out waiting for Polars record"
                )
                pl_records = server.drain_records()
                assert len(pl_records) == 1
                rec_pl = pl_records[0]
                assert rec_pl.pid == os.getpid()
                assert rec_pl.metadata == meta_pl
                assert rec_pl.num_rows == 4
                assert rec_pl.num_batches == 1

                # Assert exact schema AND metadata that really arrive from Polars.
                expected_pl_schema = pa.schema(
                    [
                        pa.field("id", pa.int64(), nullable=True),
                        pa.field("score", pa.float64(), nullable=True),
                        pa.field("label", pa.string_view(), nullable=True),
                        pa.field("flag", pa.bool_(), nullable=True),
                    ]
                )
                decoded_pl_schema = pa.schema(rec_pl.schema)
                assert decoded_pl_schema.equals(expected_pl_schema, check_metadata=True)
                assert decoded_pl_schema.metadata is None
                assert rec_pl.schema_metadata == {}
                for field in decoded_pl_schema:
                    assert field.metadata is None
                assert rec_pl.schema_fields == [
                    ("id", "Int64", True),
                    ("score", "Float64", True),
                    ("label", "Utf8View", True),
                    ("flag", "Boolean", True),
                ]

                print(
                    f"[zero-copy polars first-export] protocol={pub_pl_info['used_protocol']} "
                    f"native_id={hex(native_id_ptr)} "
                    f"rust_id={hex(rust_pl_cols['id']['data_buffer_addrs'][0])} "
                    f"native_score={hex(native_score_ptr)} "
                    f"rust_score={hex(rust_pl_cols['score']['data_buffer_addrs'][0])} "
                    f"schema_meta={decoded_pl_schema.metadata!r} schema={rec_pl.schema_fields}"
                )

                # ---------------------------------------------------------------
                # Leg C: Arbitrary binary message metadata (empty, NUL, invalid UTF-8)
                # ---------------------------------------------------------------
                arbitrary_metas = [
                    b"",
                    b"before\x00middle\x00after",
                    b"\x80\xff\xfe\x00\xc0\xaf\xed\xa0\x80",
                ]
                for m in arbitrary_metas:
                    pub.publish(m, pa_batch)

                assert server.wait_for_records(2 + len(arbitrary_metas), timeout_secs=5.0), (
                    "Timed out waiting for arbitrary-metadata records"
                )
                meta_recs = server.drain_records()
                assert len(meta_recs) == len(arbitrary_metas)
                for expected_meta, rec in zip(arbitrary_metas, meta_recs, strict=True):
                    assert type(rec.metadata) is bytes
                    assert rec.metadata == expected_meta
                    assert rec.num_rows == pa_batch.num_rows
                assert server.errors() == []
                print(
                    f"[arbitrary metadata bytes] verified {len(arbitrary_metas)} payloads "
                    f"(empty, NUL-bearing, invalid UTF-8) byte-for-byte"
                )
            finally:
                pub.close()


def test_pyarrow_sliced_batch_zero_copy() -> None:
    """Verify zero-copy PyCapsule transfer of a sliced pyarrow.RecordBatch (non-zero offset).

    Documents what Rust (`arrow-rs` FFI import) reports for offset and addresses:
    - Byte-aligned offsets are folded directly into the Rust buffer pointers without copying
      (`ArrayData::offset() == 0`, `Int64` data pointer == `base + offset * 8`, `Utf8` offsets
      pointer == `base + offset * 4`, `Utf8` values pointer == `base`).
    - Sub-byte validity bitmap offset is preserved in `NullBuffer::offset() == offset` while
      keeping the exact base validity buffer address.
    """
    base_batch = pa.record_batch(
        [
            pa.array([10, 20, 30, 40, 50], type=pa.int64()),
            pa.array(["aa", "bb", None, "dd", "ee"], type=pa.string()),
        ],
        names=["x", "s"],
    )
    slice_offset = 2
    slice_len = 2
    sliced = base_batch.slice(slice_offset, slice_len)
    assert sliced.num_rows == slice_len
    assert sliced.column("x").offset == slice_offset
    assert sliced.column("s").offset == slice_offset

    py_x_bufs = _pyarrow_buffer_addrs(sliced.column("x"))
    py_s_bufs = _pyarrow_buffer_addrs(sliced.column("s"))
    assert py_x_bufs[1] is not None
    assert py_s_bufs[0] is not None and py_s_bufs[1] is not None and py_s_bufs[2] is not None

    # Hold `base_batch` and `sliced` alive across Rust extraction.
    info = inspect_arrow_input(sliced)
    assert info["used_protocol"] == "__arrow_c_array__"
    assert info["num_rows"] == slice_len
    cols = {c["name"]: c for c in info["batches"][0]["columns"]}

    # Int64 column: offset=2 folded as +16 bytes into data pointer, ArrayData offset=0.
    assert cols["x"]["len"] == slice_len
    assert cols["x"]["offset"] == 0
    assert cols["x"]["null_buffer_addr"] is None
    assert cols["x"]["data_buffer_addrs"] == [py_x_bufs[1] + slice_offset * 8]

    # Utf8 column with null: validity bitmap keeps base ptr + bit offset=2;
    # int32 offsets buffer shifted by +8 bytes; string values buffer stays at base ptr.
    assert cols["s"]["len"] == slice_len
    assert cols["s"]["offset"] == 0
    assert cols["s"]["null_buffer_addr"] == py_s_bufs[0]
    assert cols["s"]["null_buffer_offset"] == slice_offset
    assert cols["s"]["data_buffer_addrs"] == [
        py_s_bufs[1] + slice_offset * 4,
        py_s_bufs[2],
    ]

    # Roundtrip the sliced batch over RustPublisher -> MockCollectorServer.
    with short_socket_path("p3_slice.sock") as sock_path:
        with MockCollectorServer(sock_path) as server:
            pub = RustPublisher(sock_path)
            try:
                pub.publish(b"sliced-batch", sliced)
                assert server.wait_for_records(1, timeout_secs=5.0)
                recs = server.drain_records()
                assert len(recs) == 1
                assert recs[0].num_rows == slice_len
                assert pa.schema(recs[0].schema).equals(sliced.schema, check_metadata=True)
                assert server.errors() == []
            finally:
                pub.close()

    print(
        f"[sliced pyarrow offset={slice_offset}] "
        f"x: py_base={hex(py_x_bufs[1])} rust_ptr={hex(cols['x']['data_buffer_addrs'][0])} "
        f"(+{cols['x']['data_buffer_addrs'][0] - py_x_bufs[1]}B, rust_offset={cols['x']['offset']}); "
        f"s: null_addr={hex(cols['s']['null_buffer_addr'])} (bit_offset={cols['s']['null_buffer_offset']}), "
        f"offsets_ptr={hex(cols['s']['data_buffer_addrs'][0])} "
        f"(+{cols['s']['data_buffer_addrs'][0] - py_s_bufs[1]}B), "
        f"values_ptr={hex(cols['s']['data_buffer_addrs'][1])}"
    )


def test_polars_multichunk_rechunks_on_arrow_c_stream() -> None:
    """Document and prove what Polars does when exporting a multi-chunk DataFrame (R3).

    Polars 2.2.0 rechunks a multi-chunk DataFrame in place during `__arrow_c_stream__()`,
    allocating a new contiguous buffer (O(N) copy) on the first export. On the second export,
    we hold a live Arrow batch reference (plus check `as_single_ptr()`) across the Rust import
    so freed-address reuse cannot produce a false zero-copy match.
    """
    df1 = pl.DataFrame({"id": pl.int_range(0, 100_000, eager=True)})
    df2 = pl.DataFrame({"id": pl.int_range(100_000, 200_000, eager=True)})
    addr1 = df1["id"]._s.as_single_ptr()
    addr2 = df2["id"]._s.as_single_ptr()

    df_multi = pl.concat([df1, df2], rechunk=False)
    assert df_multi.n_chunks() == 2

    first_export = inspect_arrow_input(df_multi)
    assert first_export["used_protocol"] == "__arrow_c_stream__"
    assert first_export["num_rows"] == 200_000
    assert first_export["num_batches"] == 1
    first_rust_addr = first_export["batches"][0]["columns"][0]["data_buffer_addrs"][0]

    # Prove Polars mutated df_multi in place to 1 chunk and copied into a new address.
    assert df_multi.n_chunks() == 1
    assert first_rust_addr != addr1 and first_rust_addr != addr2

    # Hold a LIVE reference to the rechunked storage across the second Rust import so
    # the allocation cannot be freed and reused by a fresh copy.
    live_batch = pa.RecordBatchReader.from_stream(df_multi).read_next_batch()
    live_arrow_addr = live_batch.column("id").buffers()[1].address
    live_native_ptr = df_multi["id"]._s.as_single_ptr()
    assert live_arrow_addr == live_native_ptr == first_rust_addr

    second_export = inspect_arrow_input(df_multi)
    second_rust_addr = second_export["batches"][0]["columns"][0]["data_buffer_addrs"][0]
    assert second_rust_addr == live_arrow_addr == live_native_ptr
    # Keep `live_batch` demonstrably alive past `second_export`.
    assert live_batch.num_rows == 200_000

    print(
        f"[polars multi-chunk] before_ptrs=({hex(addr1)}, {hex(addr2)}) -> "
        f"first_export={hex(first_rust_addr)} (rechunked/copied, "
        f"{first_export['extract_ns'] / 1000.0:.1f} us) -> "
        f"live_ref={hex(live_arrow_addr)} == second_export={hex(second_rust_addr)} "
        f"(zero-copy, {second_export['extract_ns'] / 1000.0:.1f} us)"
    )


def test_polars_default_to_arrow_copies_strings() -> None:
    """Verify R9's claim: default `df.to_arrow()` (compat_level=oldest) converts Polars
    `String` (`Utf8View`) to `large_string` and allocates fresh string buffers on each call,
    whereas `int64` stays zero-copy.
    """
    df = pl.DataFrame(
        {
            "id": pl.Series([1, 2, 3, 4], dtype=pl.Int64),
            "label": pl.Series(
                ["alpha_long_0001", "beta_long_0002", None, "delta_long_0004"],
                dtype=pl.String,
            ),
        }
    )
    native_id_ptr = df["id"]._s.as_single_ptr()
    t1 = df.to_arrow()
    t2 = df.to_arrow()

    assert t1.schema.field("label").type == pa.large_string()
    assert t1.column("id").chunk(0).buffers()[1].address == native_id_ptr
    assert t2.column("id").chunk(0).buffers()[1].address == native_id_ptr

    # Hold t1 and t2 simultaneously so allocator cannot reuse t1's string buffers for t2.
    t1_label_bufs = _pyarrow_buffer_addrs(t1.column("label").chunk(0))
    t2_label_bufs = _pyarrow_buffer_addrs(t2.column("label").chunk(0))
    assert t1_label_bufs[1] != t2_label_bufs[1], "Expected fresh large_string offsets buffer per call"
    assert t1_label_bufs[2] != t2_label_bufs[2], "Expected fresh large_string values buffer per call"
    print(
        f"[polars default to_arrow] label_type={t1.schema.field('label').type} "
        f"t1_bufs={[hex(x) if x else None for x in t1_label_bufs]} "
        f"t2_bufs={[hex(x) if x else None for x in t2_label_bufs]}"
    )


def test_pycapsule_o1_extraction_timing() -> None:
    """Time BOTH first-ever extraction of fresh, never-exported inputs at 3 sizes
    (100, 1M, 10M rows) AND steady-state extraction, contrasting against a real 160 MB
    memcpy baseline (R6).
    """
    sizes = [100, 1_000_000, 10_000_000]  # 1.6 KB, 16 MB, 160 MB (2 cols * 8 B)

    def _make_fresh_pa_batch(n_rows: int) -> tuple[pa.RecordBatch, list[bytearray]]:
        # Construct fresh native buffers without going through Polars so PyArrow leg is
        # 100% independent and never previously exported.
        raw_a = bytearray(n_rows * 8)
        raw_b = bytearray(n_rows * 8)
        arr_a = pa.Array.from_buffers(pa.int64(), n_rows, [None, pa.py_buffer(raw_a)])
        arr_b = pa.Array.from_buffers(pa.float64(), n_rows, [None, pa.py_buffer(raw_b)])
        return pa.record_batch([arr_a, arr_b], names=["a", "b"]), [raw_a, raw_b]

    def _make_fresh_pl_df(n_rows: int) -> pl.DataFrame:
        df = pl.DataFrame(
            {
                "a": pl.int_range(0, n_rows, eager=True),
                "b": pl.int_range(0, n_rows, eager=True).cast(pl.Float64),
            }
        )
        assert df.n_chunks() == 1
        return df

    # One throwaway extraction per engine to absorb one-off per-process init cost.
    throwaway_pa, _ = _make_fresh_pa_batch(16)
    _ = inspect_arrow_input(throwaway_pa)
    _ = inspect_arrow_input(_make_fresh_pl_df(16))

    # Measure FIRST extraction on fresh, never-exported inputs at 100, 1M, 10M rows.
    pa_first_us: dict[int, list[float]] = {}
    pl_first_us: dict[int, list[float]] = {}
    for n_rows in sizes:
        reps = 5 if n_rows <= 1_000_000 else 3
        pa_times: list[float] = []
        pl_times: list[float] = []
        for _ in range(reps):
            batch, _keepalive = _make_fresh_pa_batch(n_rows)
            expected_addr = batch.column("a").buffers()[1].address
            info = inspect_arrow_input(batch)
            assert info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == expected_addr
            pa_times.append(info["extract_ns"] / 1000.0)
            del batch, _keepalive

            df = _make_fresh_pl_df(n_rows)
            native_addr = df["a"]._s.as_single_ptr()
            info_pl = inspect_arrow_input(df)
            assert info_pl["batches"][0]["columns"][0]["data_buffer_addrs"][0] == native_addr
            pl_times.append(info_pl["extract_ns"] / 1000.0)
            del df

        pa_first_us[n_rows] = pa_times
        pl_first_us[n_rows] = pl_times

    # Measure a real 160 MB memcpy baseline on this machine (5 copies of a 160 MB bytearray).
    src_160mb = bytearray(10_000_000 * 16)
    memcpy_us: list[float] = []
    for _ in range(5):
        t0 = time.perf_counter_ns()
        dst = src_160mb.copy()
        dt_ns = time.perf_counter_ns() - t0
        assert len(dst) == len(src_160mb)
        memcpy_us.append(dt_ns / 1000.0)
        del dst
    del src_160mb
    memcpy_160mb_med_us = statistics.median(memcpy_us)

    # Also measure steady-state (30 runs after 5 warmups) on small (100) vs large (10M).
    pa_small, _keep_s = _make_fresh_pa_batch(100)
    pa_large, _keep_l = _make_fresh_pa_batch(10_000_000)
    pl_small = _make_fresh_pl_df(100)
    pl_large = _make_fresh_pl_df(10_000_000)

    def _bench_steady(obj: Any, expected_addr: int, iterations: int = 30) -> list[float]:
        for _ in range(5):
            info = inspect_arrow_input(obj)
            assert info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == expected_addr
        times_us: list[float] = []
        for _ in range(iterations):
            info = inspect_arrow_input(obj)
            assert info["batches"][0]["columns"][0]["data_buffer_addrs"][0] == expected_addr
            times_us.append(info["extract_ns"] / 1000.0)
        return times_us

    pa_small_us = _bench_steady(pa_small, pa_small.column("a").buffers()[1].address)
    pa_large_us = _bench_steady(pa_large, pa_large.column("a").buffers()[1].address)
    pl_small_us = _bench_steady(pl_small, pl_small["a"]._s.as_single_ptr())
    pl_large_us = _bench_steady(pl_large, pl_large["a"]._s.as_single_ptr())

    # Contrast with first-export of a 160 MB 2-chunk Polars DataFrame (O(N) in-place rechunk).
    pl_half1 = _make_fresh_pl_df(5_000_000)
    pl_half2 = _make_fresh_pl_df(5_000_000)
    pl_large_multi = pl.concat([pl_half1, pl_half2], rechunk=False)
    assert pl_large_multi.n_chunks() == 2
    multi_first_us = inspect_arrow_input(pl_large_multi)["extract_ns"] / 1000.0

    pa_f100 = statistics.median(pa_first_us[100])
    pa_f1m = statistics.median(pa_first_us[1_000_000])
    pa_f10m = statistics.median(pa_first_us[10_000_000])
    pl_f100 = statistics.median(pl_first_us[100])
    pl_f1m = statistics.median(pl_first_us[1_000_000])
    pl_f10m = statistics.median(pl_first_us[10_000_000])

    pa_small_med = statistics.median(pa_small_us)
    pa_large_med = statistics.median(pa_large_us)
    pl_small_med = statistics.median(pl_small_us)
    pl_large_med = statistics.median(pl_large_us)

    print("\n=== O(1) PyCapsule Extraction Timing ===")
    print("First-ever export of fresh, never-exported inputs (median of 5/5/3 fresh objects):")
    print(
        f"  PyArrow: 100={pa_f100:.2f} us | 1M={pa_f1m:.2f} us | 10M={pa_f10m:.2f} us "
        f"(10M/100 ratio={pa_f10m / max(pa_f100, 0.01):.2f}x)"
    )
    print(
        f"  Polars:  100={pl_f100:.2f} us | 1M={pl_f1m:.2f} us | 10M={pl_f10m:.2f} us "
        f"(10M/100 ratio={pl_f10m / max(pl_f100, 0.01):.2f}x)"
    )
    print(
        f"  Measured 160 MB bytearray.copy() baseline: median={memcpy_160mb_med_us:.2f} us "
        f"({memcpy_160mb_med_us / 1000.0:.2f} ms)"
    )
    print("Steady-state extraction (30 runs, after 5 warmups):")
    print(
        f"  PyArrow small (100 rows, 1.6 KB):      median={pa_small_med:.2f} us  "
        f"min={min(pa_small_us):.2f} us  max={max(pa_small_us):.2f} us"
    )
    print(
        f"  PyArrow large (10M rows, 160 MB):      median={pa_large_med:.2f} us  "
        f"min={min(pa_large_us):.2f} us  max={max(pa_large_us):.2f} us  "
        f"ratio={pa_large_med / max(pa_small_med, 0.01):.2f}x"
    )
    print(
        f"  Polars  small (100 rows, 1.6 KB):      median={pl_small_med:.2f} us  "
        f"min={min(pl_small_us):.2f} us  max={max(pl_small_us):.2f} us"
    )
    print(
        f"  Polars  large (10M rows, 160 MB, 1ch): median={pl_large_med:.2f} us  "
        f"min={min(pl_large_us):.2f} us  max={max(pl_large_us):.2f} us  "
        f"ratio={pl_large_med / max(pl_small_med, 0.01):.2f}x"
    )
    print(
        f"  Polars  large (10M rows, 160 MB, 2ch): first_export={multi_first_us:.2f} us "
        f"({multi_first_us / 1000.0:.2f} ms, includes in-place rechunk copy)"
    )

    # Relative O(1) bounds on fresh FIRST exports (100,000x byte growth must stay <= 10x time)
    # and far below a real 160 MB memcpy on the same machine.
    assert pa_f10m <= pa_f100 * 10.0, (
        f"PyArrow first-export 10M ({pa_f10m:.2f} us) exceeded 10x small ({pa_f100:.2f} us)"
    )
    assert pl_f10m <= pl_f100 * 10.0, (
        f"Polars first-export 10M ({pl_f10m:.2f} us) exceeded 10x small ({pl_f100:.2f} us)"
    )
    assert pa_f10m < memcpy_160mb_med_us * 0.25, (
        f"PyArrow first-export 10M ({pa_f10m:.2f} us) not far below 160 MB memcpy ({memcpy_160mb_med_us:.2f} us)"
    )
    assert pl_f10m < memcpy_160mb_med_us * 0.25, (
        f"Polars first-export 10M ({pl_f10m:.2f} us) not far below 160 MB memcpy ({memcpy_160mb_med_us:.2f} us)"
    )

    # Keep existing steady-state absolute ceiling and add relative steady-state bound.
    assert pa_large_med < 1000.0
    assert pl_large_med < 1000.0
    assert pa_large_med <= pa_small_med * 5.0
    assert pl_large_med <= pl_small_med * 5.0


# ---------------------------------------------------------------------------
# Test 2: multiprocessing fork() safety (R5) + explicit control test (R4)
# ---------------------------------------------------------------------------


def _fork_worker(worker_idx: int, n_batches: int) -> tuple[int, int, int, int, int]:
    """Worker executed inside a forked multiprocessing.Pool child."""
    assert _FORK_PUBLISHER is not None
    assert _FORK_BARRIER is not None
    assert _FORK_BATCH is not None

    # Barrier guarantees all 4 pool workers are active simultaneously and each
    # runs exactly one task (no single worker can steal multiple tasks).
    _FORK_BARRIER.wait(timeout=10.0)

    pid = os.getpid()
    sent = 0
    for seq in range(n_batches):
        meta = f"worker={worker_idx};seq={seq};pid={pid}".encode("ascii")
        _FORK_PUBLISHER.publish(meta, _FORK_BATCH)
        sent += 1

    return (
        worker_idx,
        pid,
        _FORK_PUBLISHER.connected_pid(),
        _FORK_PUBLISHER.reconnect_count(),
        sent,
    )


def _make_fork_batch() -> pa.RecordBatch:
    # ~16 KB batch (1024 rows of int64 + float64).
    return pa.record_batch(
        [
            pa.array(range(1024), type=pa.int64()),
            pa.array([float(i) * 0.5 for i in range(1024)], type=pa.float64()),
        ],
        names=["idx", "val"],
    )


def test_multiprocessing_fork_safety() -> None:
    """Verify PID-checked fork safety: 5 connections, 1 PID per connection, exact
    metadata set & per-connection sequence order (R5), 201+1 frames, and parent
    connection remains open & usable after forked pool exits.
    """
    global _FORK_PUBLISHER, _FORK_BARRIER, _FORK_BATCH

    parent_pid = os.getpid()
    n_workers = 4
    batches_per_worker = 50
    expected_after_pool = 1 + n_workers * batches_per_worker  # 201
    _FORK_BATCH = _make_fork_batch()
    parent_prefork_meta = f"parent-prefork;pid={parent_pid}".encode("ascii")
    parent_postfork_meta = f"parent-postfork;pid={parent_pid}".encode("ascii")

    with short_socket_path("p3_fork.sock") as sock_path:
        server = MockCollectorServer(sock_path)
        pub = RustPublisher(sock_path, check_pid=True)
        _FORK_PUBLISHER = pub
        ctx = multiprocessing.get_context("fork")
        _FORK_BARRIER = ctx.Barrier(n_workers)
        pool = None
        try:
            # 1. Parent publishes once pre-fork so its Unix socket connection is live.
            pub.publish(parent_prefork_meta, _FORK_BATCH)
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

            worker_outputs: list[tuple[int, int, int, int, int]] = []
            for res in async_results:
                worker_outputs.append(res.get(timeout=20.0))

            pool.close()
            _join_pool_with_timeout(pool, timeout=15.0)
            pool = None

            got_all = server.wait_for_records(expected_after_pool, timeout_secs=5.0)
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

            print("\n=== Fork Test Summary (check_pid=True) ===")
            print(f"parent_pid={parent_pid} parent_conn_id={parent_conn_id}")
            print(f"worker_outputs={worker_outputs}")
            print(
                f"accepted_connections={accepted} records={len(records)} "
                f"got_all={got_all} server_errors={errors}"
            )
            for c in stats:
                print(f"  {c}")

            assert errors == [], f"Server recorded protocol/decode errors: {errors}"
            assert len(records) == expected_after_pool

            child_pids = {out[1] for out in worker_outputs}
            assert len(child_pids) == n_workers
            assert parent_pid not in child_pids

            seen_pids = {r.pid for r in records}
            assert seen_pids == {parent_pid, *child_pids}

            # Connection-level isolation assertions.
            assert accepted == 5
            assert len(stats) == 5
            for c in stats:
                assert len(c.pids) == 1
                assert c.error is None

            conn_by_id = {c.connection_id: c for c in stats}
            parent_conn = conn_by_id[parent_conn_id]
            assert parent_conn.pids == [parent_pid]
            assert parent_conn.frame_count == 1
            assert parent_conn.saw_eof is False
            assert parent_conn.closed is False

            # R5: Exact metadata set, per-record num_rows/num_batches, and per-connection
            # in-sequence delivery order!
            worker_by_pid = {w_pid: w_idx for (w_idx, w_pid, _, _, _) in worker_outputs}
            expected_all_metas = {parent_prefork_meta}
            for w_idx, w_pid, w_conn_pid, w_reconnects, w_sent in worker_outputs:
                assert w_sent == batches_per_worker
                assert w_conn_pid == w_pid
                assert w_reconnects == 1
                for seq in range(batches_per_worker):
                    expected_all_metas.add(
                        f"worker={w_idx};seq={seq};pid={w_pid}".encode("ascii")
                    )

            assert {r.metadata for r in records} == expected_all_metas
            for r in records:
                assert r.num_rows == _FORK_BATCH.num_rows
                assert r.num_batches == 1

            records_by_conn: dict[int, list[Any]] = defaultdict(list)
            for r in records:
                records_by_conn[r.connection_id].append(r)

            assert [r.metadata for r in records_by_conn[parent_conn_id]] == [parent_prefork_meta]
            for cid, c in conn_by_id.items():
                if cid == parent_conn_id:
                    continue
                assert c.frame_count == batches_per_worker
                assert c.saw_eof is True
                c_pid = c.pids[0]
                assert c_pid in child_pids
                w_idx = worker_by_pid[c_pid]
                expected_seq = [
                    f"worker={w_idx};seq={seq};pid={c_pid}".encode("ascii")
                    for seq in range(batches_per_worker)
                ]
                actual_seq = [r.metadata for r in records_by_conn[cid]]
                assert actual_seq == expected_seq, (
                    f"Child connection {cid} (pid={c_pid}) frames out of order or missing"
                )

            # 3. Parent's original connection must STILL be usable after the pool finishes.
            pub.publish(parent_postfork_meta, _FORK_BATCH)
            assert server.wait_for_records(expected_after_pool + 1, timeout_secs=5.0), (
                "Timed out waiting for post-fork parent publish"
            )
            post_records = server.drain_records()
            assert len(post_records) == 1
            assert post_records[0].pid == parent_pid
            assert post_records[0].connection_id == parent_conn_id
            assert post_records[0].metadata == parent_postfork_meta
            assert post_records[0].num_rows == _FORK_BATCH.num_rows
            assert post_records[0].num_batches == 1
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


def test_multiprocessing_fork_safety_control_without_pid_check() -> None:
    """Explicit negative control (R4): with `check_pid=False`, forked children write down
    the inherited parent socket instead of opening fresh connections.

    Replaces blanket `xfail` with exact symptom assertions bounded to a few seconds on both
    Linux (all 5 PIDs multiplexed on connection 1) and macOS (interleaved write corruption
    on connection 1). Any unrelated failure fails the test.
    """
    global _FORK_PUBLISHER, _FORK_BARRIER, _FORK_BATCH

    parent_pid = os.getpid()
    n_workers = 4
    batches_per_worker = 50
    expected_after_pool = 1 + n_workers * batches_per_worker
    _FORK_BATCH = _make_fork_batch()
    t_start = time.monotonic()

    with short_socket_path("p3_fork_ctrl.sock") as sock_path:
        server = MockCollectorServer(sock_path)
        # Short write timeout so blocked writers on macOS fail fast once the server
        # shuts down a corrupted stream.
        pub = RustPublisher(sock_path, check_pid=False, write_timeout_secs=1.5)
        _FORK_PUBLISHER = pub
        ctx = multiprocessing.get_context("fork")
        _FORK_BARRIER = ctx.Barrier(n_workers)
        pool = None
        try:
            pub.publish(f"parent-prefork;pid={parent_pid}".encode("ascii"), _FORK_BATCH)
            assert server.wait_for_records(1, timeout_secs=5.0)
            parent_conn_id = server.connection_stats()[0].connection_id

            pool = ctx.Pool(processes=n_workers)
            async_results = [
                pool.apply_async(_fork_worker, (worker_idx, batches_per_worker))
                for worker_idx in range(n_workers)
            ]

            worker_outputs: list[tuple[int, int, int, int, int]] = []
            worker_errors: list[BaseException] = []
            # Shared 6s wall-clock deadline across all 4 workers so macOS corruption
            # cannot stretch into a 60s sequential timeout cascade.
            collect_deadline = time.monotonic() + 6.0
            for res in async_results:
                remaining = max(0.05, collect_deadline - time.monotonic())
                try:
                    worker_outputs.append(res.get(timeout=remaining))
                except BaseException as exc:  # noqa: BLE001
                    worker_errors.append(exc)

            if worker_errors:
                pool.terminate()
                _join_pool_with_timeout(pool, timeout=5.0)
            else:
                pool.close()
                _join_pool_with_timeout(pool, timeout=5.0)
            pool = None

            if not server.errors():
                server.wait_for_records(expected_after_pool, timeout_secs=1.5)

            records = server.drain_records()
            stats = server.connection_stats()
            errors = server.errors()
            accepted = server.accepted_connections()
            elapsed = time.monotonic() - t_start

            print(f"\n=== Fork Control Summary (check_pid=False, elapsed={elapsed:.2f}s) ===")
            print(f"parent_pid={parent_pid} parent_conn_id={parent_conn_id}")
            print(f"worker_outputs={worker_outputs} worker_errors={worker_errors}")
            print(
                f"accepted_connections={accepted} records={len(records)} server_errors={errors}"
            )
            for c in stats:
                print(f"  {c}")

            # Exact discriminating symptoms required by R4:
            # 1. No forked child opened a new connection.
            assert accepted == 1, f"Expected accepted_connections == 1, got {accepted}"
            assert len(stats) == 1 and stats[0].connection_id == parent_conn_id
            # 2. No child that completed reported a reconnect or updated connected_pid.
            for _w_idx, _w_pid, w_conn_pid, w_reconnects, _w_sent in worker_outputs:
                assert w_reconnects == 0, f"Child unexpectedly reconnected ({w_reconnects})"
                assert w_conn_pid == parent_pid, (
                    f"Child connected_pid changed to {w_conn_pid} despite check_pid=False"
                )
            # 3. Either multiple PIDs shared connection 1 (Linux) OR the server detected
            #    framing/IPC corruption on connection 1 (macOS).
            multi_pid_on_conn1 = len(stats[0].pids) > 1
            server_framing_error = len(errors) > 0
            assert multi_pid_on_conn1 or server_framing_error, (
                f"Control did not exhibit expected FD-sharing symptom: "
                f"conn1_pids={stats[0].pids}, errors={errors}"
            )
            # 4. Bounded runtime (must not regress into a ~60s hang).
            assert elapsed < 15.0, f"Fork control took too long: {elapsed:.2f}s"
        finally:
            if pool is not None:
                pool.terminate()
                _join_pool_with_timeout(pool, timeout=5.0)
            pub.close()
            server.close()
            _FORK_PUBLISHER = None
            _FORK_BARRIER = None
            _FORK_BATCH = None


# ---------------------------------------------------------------------------
# Test 3: GIL release during 250 MiB Arrow IPC publish + GIL-held control (R1)
# ---------------------------------------------------------------------------

# Numeric bounds stated in FINDINGS.md (R1):
# 1. In-flight counter rate during release_gil=True >= 15% of single-core baseline.
# 2. With release_gil=True, longest counter gap during publish < 50% of min encode duration
#    AND < 50% of min write duration (proving progress inside BOTH encode and write phases).
# 3. With release_gil=False, in-flight increments == 0 AND at least one stall gap per publish
#    call is >= 80% of min (encode + write) duration.
MIN_IN_FLIGHT_RATE_RATIO = 0.15
MAX_RELEASED_GAP_PHASE_FRACTION = 0.50
MIN_HELD_STALL_TOTAL_FRACTION = 0.80


def _run_counter_worker(
    check_fn: Any,
    stop_event: threading.Event,
    ready_event: threading.Event,
    out: dict[str, Any],
) -> None:
    ready_event.set()
    in_flight_increments = 0
    total_increments = 0
    # Record every inter-iteration gap > 0.2 ms as (t_prev, t_now, gap_s) so we can
    # filter strictly to gaps overlapping the publish window with negligible hot-loop overhead.
    notable_gaps: list[tuple[float, float, float]] = []
    t0 = time.perf_counter()
    last_t = t0
    while not stop_event.is_set():
        now = time.perf_counter()
        gap = now - last_t
        if gap > 0.0002:
            notable_gaps.append((last_t, now, gap))
        last_t = now

        before = check_fn()
        local = 0
        for _ in range(64):
            local += 1
        total_increments += local
        if before and check_fn():
            in_flight_increments += local

    end_t = time.perf_counter()
    final_gap = end_t - last_t
    if final_gap > 0.0002:
        notable_gaps.append((last_t, end_t, final_gap))

    out["in_flight_increments"] = in_flight_increments
    out["total_increments"] = total_increments
    out["elapsed_s"] = end_t - t0
    out["notable_gaps"] = notable_gaps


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
def gil_125mib_batch() -> pa.RecordBatch:
    # 2 batches * 125 MiB = 250 MiB (262,144,000 bytes > 250 MB) of Arrow int64 data.
    # Large per-call payload ensures both encode and write phases dwarf the 5 ms GIL switch interval.
    rows_per_batch = 16_384_000  # 16,384,000 * 8 bytes = 131,072,000 bytes = 125 MiB
    raw = bytearray(rows_per_batch * 8)
    arr = pa.Array.from_buffers(pa.int64(), rows_per_batch, [None, pa.py_buffer(raw)])
    batch = pa.record_batch([arr], names=["payload"])
    assert batch.nbytes == 125 * 1024 * 1024
    return batch


def _run_gil_publish_benchmark(
    batch: pa.RecordBatch,
    *,
    n_batches: int,
    release_gil: bool,
    simulated_delay_ms: int = 0,
) -> dict[str, Any]:
    rows_per_batch = batch.num_rows
    expected_raw_bytes = batch.nbytes * n_batches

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
                    # Brief pause so counter thread is already spinning steadily before call 0.
                    time.sleep(0.01)
                    wall_t0 = time.perf_counter()
                    calls: list[dict[str, float]] = []
                    for idx in range(n_batches):
                        meta = f"gil-batch-{idx}".encode("ascii")
                        c0 = time.perf_counter()
                        pub.publish(meta, batch)
                        c1 = time.perf_counter()
                        info = pub.last_publish_info()
                        assert info is not None
                        assert info["encode_ns"] is not None and info["write_ns"] is not None
                        calls.append(
                            {
                                "start_t": c0,
                                "end_t": c1,
                                "wall_s": c1 - c0,
                                "encode_s": info["encode_ns"] / 1e9,
                                "write_s": info["write_ns"] / 1e9,
                            }
                        )
                    wall_t1 = time.perf_counter()
                    pub_out["start_t"] = wall_t0
                    pub_out["end_t"] = wall_t1
                    pub_out["wall_s"] = wall_t1 - wall_t0
                    pub_out["calls"] = calls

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

                calls = pub_out["calls"]
                pub_start_t = pub_out["start_t"]
                pub_end_t = pub_out["end_t"]
                wall_s = pub_out["wall_s"]

                rust_encode_sum_s = sum(c["encode_s"] for c in calls)
                rust_write_sum_s = sum(c["write_s"] for c in calls)
                rust_work_sum_s = rust_encode_sum_s + rust_write_sum_s
                min_encode_s = min(c["encode_s"] for c in calls)
                min_write_s = min(c["write_s"] for c in calls)
                min_total_rust_s = min(c["encode_s"] + c["write_s"] for c in calls)

                # Filter counter gaps overlapping the publish window [pub_start_t, pub_end_t].
                overlapping_gaps = [
                    gap
                    for (g0, g1, gap) in counter_out["notable_gaps"]
                    if g1 >= pub_start_t and g0 <= pub_end_t
                ]
                gaps_over_1ms = [g for g in overlapping_gaps if g > 0.001]
                max_gap_s = max(overlapping_gaps) if overlapping_gaps else 0.0

                in_flight_inc = counter_out["in_flight_increments"]
                total_inc = counter_out["total_increments"]
                in_flight_rate = in_flight_inc / rust_work_sum_s if rust_work_sum_s > 0 else 0.0
                overall_rate = total_inc / counter_out["elapsed_s"]
                ratio = in_flight_rate / baseline_rate if baseline_rate > 0 else 0.0

                wire_bytes = pub.bytes_written()
                ipc_bytes = pub.ipc_bytes_written()
                assert wire_bytes == server.total_wire_bytes()
                assert ipc_bytes == server.total_ipc_bytes()
                assert ipc_bytes >= expected_raw_bytes

                result = {
                    "release_gil": release_gil,
                    "n_batches": n_batches,
                    "simulated_delay_ms": simulated_delay_ms,
                    "wall_s": wall_s,
                    "rust_encode_sum_s": rust_encode_sum_s,
                    "rust_write_sum_s": rust_write_sum_s,
                    "rust_work_sum_s": rust_work_sum_s,
                    "min_encode_s": min_encode_s,
                    "min_write_s": min_write_s,
                    "min_total_rust_s": min_total_rust_s,
                    "calls": calls,
                    "wire_bytes": wire_bytes,
                    "ipc_bytes": ipc_bytes,
                    "baseline_rate": baseline_rate,
                    "in_flight_increments": in_flight_inc,
                    "in_flight_rate": in_flight_rate,
                    "overall_rate": overall_rate,
                    "ratio": ratio,
                    "max_gap_s": max_gap_s,
                    "gaps_over_1ms": gaps_over_1ms,
                }
                encode_ms_list = [round(c["encode_s"] * 1000.0, 2) for c in calls]
                write_ms_list = [round(c["write_s"] * 1000.0, 2) for c in calls]
                gaps_ms_list = [round(g * 1000.0, 2) for g in gaps_over_1ms]
                print(
                    f"\n=== GIL Benchmark ({n_batches}x{batch.nbytes // (1024**2)} MiB, "
                    f"release_gil={release_gil}, delay_ms={simulated_delay_ms}) ===\n"
                    f"  Wall time:             {wall_s:.4f} s\n"
                    f"  Rust encode ms/call:   {encode_ms_list} (sum={rust_encode_sum_s * 1000:.2f} ms)\n"
                    f"  Rust write  ms/call:   {write_ms_list} (sum={rust_write_sum_s * 1000:.2f} ms)\n"
                    f"  Bytes written (wire):  {wire_bytes:,} bytes ({wire_bytes / (1024**2):.2f} MiB)\n"
                    f"  Bytes written (IPC):   {ipc_bytes:,} bytes ({ipc_bytes / (1024**2):.2f} MiB)\n"
                    f"  Baseline counter rate: {baseline_rate:,.0f} inc/s\n"
                    f"  In-flight increments:  {in_flight_inc:,}\n"
                    f"  In-flight rate:        {in_flight_rate:,.0f} inc/s ({ratio * 100:.1f}% of baseline)\n"
                    f"  Overall counter rate:  {overall_rate:,.0f} inc/s\n"
                    f"  Max counter gap:       {max_gap_s * 1000.0:.2f} ms "
                    f"(gaps > 1 ms: {gaps_ms_list})"
                )
                return result
            finally:
                pub.close()


def test_gil_release_concurrency(gil_125mib_batch: pa.RecordBatch) -> None:
    """Verify pure-Python counter thread advances steadily through BOTH encode and write
    phases of 250 MiB (2 x 125 MiB) Arrow IPC publishes inside `py.detach()` (R1).
    """
    released = _run_gil_publish_benchmark(
        gil_125mib_batch, n_batches=2, release_gil=True, simulated_delay_ms=0
    )

    # 1. Sustained high in-flight rate during Rust encode + write.
    assert released["in_flight_increments"] > 0
    assert released["ratio"] >= MIN_IN_FLIGHT_RATE_RATIO, (
        f"In-flight counter rate ratio {released['ratio']:.3f} < {MIN_IN_FLIGHT_RATE_RATIO:.2f}"
    )

    # 2. Longest counter gap during publish must be well below BOTH encode and write durations
    #    individually, proving the counter was NOT stalled across either phase!
    assert released["max_gap_s"] < released["min_encode_s"] * MAX_RELEASED_GAP_PHASE_FRACTION, (
        f"Max counter gap ({released['max_gap_s'] * 1000:.2f} ms) was not well below "
        f"min encode duration ({released['min_encode_s'] * 1000:.2f} ms)"
    )
    assert released["max_gap_s"] < released["min_write_s"] * MAX_RELEASED_GAP_PHASE_FRACTION, (
        f"Max counter gap ({released['max_gap_s'] * 1000:.2f} ms) was not well below "
        f"min write duration ({released['min_write_s'] * 1000:.2f} ms)"
    )


def test_gil_release_control_gil_held(gil_125mib_batch: pa.RecordBatch) -> None:
    """Control test (R1): performing the exact same 250 MiB (2 x 125 MiB) Arrow IPC publish
    with `release_gil=False` stalls the counter completely in flight (0 in-flight increments)
    and produces one stall gap per publish call at least 80% as long as encode + write.
    """
    held = _run_gil_publish_benchmark(
        gil_125mib_batch, n_batches=2, release_gil=False, simulated_delay_ms=0
    )

    assert held["in_flight_increments"] == 0, (
        f"Control failed: counter advanced by {held['in_flight_increments']} while GIL was held!"
    )
    assert held["in_flight_rate"] == 0.0
    assert held["ratio"] == 0.0

    stall_floor_s = held["min_total_rust_s"] * MIN_HELD_STALL_TOTAL_FRACTION
    long_stalls = [g for g in held["gaps_over_1ms"] if g >= stall_floor_s]
    assert len(long_stalls) >= held["n_batches"], (
        f"Expected >= {held['n_batches']} counter stalls >= {stall_floor_s * 1000:.2f} ms "
        f"(80% of min encode+write {held['min_total_rust_s'] * 1000:.2f} ms), "
        f"saw gaps > 1 ms = {[round(g * 1000, 2) for g in held['gaps_over_1ms']]}"
    )
