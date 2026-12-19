//! Integration test for Hypothesis 1, alignment invariants, bytecheck
//! corruption/truncation sweeps, measured Rust-side heap allocations via a
//! counting global allocator (including `drain_validated` and a raw `duckdb::ffi`
//! comparison window), and validated vs. unchecked ns/row benchmarks across
//! small and large payload corpora.
//!
//! This file is its own test binary with a single `#[test]` entry point so no
//! sibling test threads can perturb the `#[global_allocator]` counter while a
//! measurement window is armed.

use crossbeam_channel::bounded;
use duckdb::ffi;
use duckdb::types::{TimeUnit, ToSqlOutput, Value, ValueRef};
use duckdb::{Connection, ToSql, appender_params_from_iter};
use p_opt_a_rkyv::consumer::{DuckDbConsumer, append_archived_row};
use p_opt_a_rkyv::schema::{ColumnDef, SchemaDef, SchemaRegistry};
use p_opt_a_rkyv::wire::{
    ArchivedWireMessage, ArchivedWireValue, BorrowedField, WireMessage, WireValue, access_trusted,
    access_validated, archived_value_to_ref, encode_message,
};
use rkyv::util::AlignedVec;
use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::{CString, c_char, c_void};
use std::hint::black_box;
use std::mem::{align_of, size_of, size_of_val};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering, compiler_fence};
use std::time::Instant;
use tempfile::TempDir;

struct CountingAlloc {
    enabled: AtomicBool,
    alloc_calls: AtomicUsize,
    alloc_bytes: AtomicUsize,
    realloc_calls: AtomicUsize,
    realloc_bytes: AtomicUsize,
    dealloc_calls: AtomicUsize,
}

#[derive(Copy, Clone, Debug, Default)]
struct AllocSnapshot {
    alloc_calls: usize,
    alloc_bytes: usize,
    realloc_calls: usize,
    realloc_bytes: usize,
    dealloc_calls: usize,
}

impl AllocSnapshot {
    fn total_alloc_ops(&self) -> usize {
        self.alloc_calls + self.realloc_calls
    }
}

impl CountingAlloc {
    const fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            alloc_calls: AtomicUsize::new(0),
            alloc_bytes: AtomicUsize::new(0),
            realloc_calls: AtomicUsize::new(0),
            realloc_bytes: AtomicUsize::new(0),
            dealloc_calls: AtomicUsize::new(0),
        }
    }

    fn reset(&self) {
        self.alloc_calls.store(0, Ordering::SeqCst);
        self.alloc_bytes.store(0, Ordering::SeqCst);
        self.realloc_calls.store(0, Ordering::SeqCst);
        self.realloc_bytes.store(0, Ordering::SeqCst);
        self.dealloc_calls.store(0, Ordering::SeqCst);
    }

    fn start(&self) {
        self.reset();
        compiler_fence(Ordering::SeqCst);
        self.enabled.store(true, Ordering::SeqCst);
        compiler_fence(Ordering::SeqCst);
    }

    fn stop(&self) -> AllocSnapshot {
        compiler_fence(Ordering::SeqCst);
        self.enabled.store(false, Ordering::SeqCst);
        compiler_fence(Ordering::SeqCst);
        AllocSnapshot {
            alloc_calls: self.alloc_calls.load(Ordering::SeqCst),
            alloc_bytes: self.alloc_bytes.load(Ordering::SeqCst),
            realloc_calls: self.realloc_calls.load(Ordering::SeqCst),
            realloc_bytes: self.realloc_bytes.load(Ordering::SeqCst),
            dealloc_calls: self.dealloc_calls.load(Ordering::SeqCst),
        }
    }
}

// SAFETY: Delegates directly to `std::alloc::System` while updating lock-free
// atomic counters when armed.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Forwarded to `System::alloc` with identical `layout`.
        let ptr = unsafe { System.alloc(layout) };
        if self.enabled.load(Ordering::Relaxed) {
            self.alloc_calls.fetch_add(1, Ordering::Relaxed);
            self.alloc_bytes.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Forwarded to `System::alloc_zeroed` with identical `layout`.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if self.enabled.load(Ordering::Relaxed) {
            self.alloc_calls.fetch_add(1, Ordering::Relaxed);
            self.alloc_bytes.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: Forwarded to `System::realloc` with identical arguments.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if self.enabled.load(Ordering::Relaxed) {
            self.realloc_calls.fetch_add(1, Ordering::Relaxed);
            self.realloc_bytes.fetch_add(new_size, Ordering::Relaxed);
        }
        new_ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if self.enabled.load(Ordering::Relaxed) {
            self.dealloc_calls.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded to `System::dealloc` with identical arguments.
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc::new();

fn sample_schema_all_types() -> SchemaDef {
    SchemaDef {
        schema_id: 1,
        columns: vec![
            ColumnDef::new("row_id", "BIGINT"),
            ColumnDef::new("is_active", "BOOLEAN"),
            ColumnDef::new("score", "DOUBLE"),
            ColumnDef::new("event_ts", "TIMESTAMP"),
            ColumnDef::new("label", "VARCHAR"),
            ColumnDef::new("payload", "BLOB"),
            ColumnDef::new("optional_note", "VARCHAR"),
        ],
    }
}

fn make_sample_message(seq: i64) -> WireMessage {
    WireMessage {
        producer_id: 7,
        schema_id: 1,
        timestamp_us: 1_735_000_000_000_000 + seq,
        routing_meta: vec![
            ("topic".to_owned(), "telemetry.events".to_owned()),
            ("region".to_owned(), "us-west-2".to_owned()),
        ],
        values: vec![
            WireValue::Int64(seq),
            WireValue::Bool(seq % 2 == 0),
            WireValue::Float64((seq as f64) * 0.25 + 1.5),
            WireValue::TimestampMicros(1_735_000_000_000_000 + seq * 10),
            WireValue::Str(format!("event_marker_{seq:06}")),
            WireValue::Bytes(vec![
                0xDE,
                0xAD,
                (seq & 0xFF) as u8,
                ((seq >> 8) & 0xFF) as u8,
                0xBE,
                0xEF,
            ]),
            if seq % 3 == 0 {
                WireValue::Null
            } else {
                WireValue::Str("non_null_note".to_owned())
            },
        ],
    }
}

/// Large-payload message: 1 KiB UTF-8 string + 4 KiB binary blob per row.
fn make_large_message(seq: i64) -> WireMessage {
    let mut big_str = String::with_capacity(1024);
    let prefix = format!("large_event_{seq:06}_");
    big_str.push_str(&prefix);
    while big_str.len() < 1024 {
        big_str.push('x');
    }
    big_str.truncate(1024);

    let mut big_blob = vec![(seq & 0xFF) as u8; 4096];
    big_blob[0] = 0xCA;
    big_blob[4095] = 0xFE;

    WireMessage {
        producer_id: 7,
        schema_id: 1,
        timestamp_us: 1_735_000_000_000_000 + seq,
        routing_meta: vec![
            ("topic".to_owned(), "telemetry.large".to_owned()),
            ("region".to_owned(), "us-west-2".to_owned()),
        ],
        values: vec![
            WireValue::Int64(seq),
            WireValue::Bool(seq % 2 == 0),
            WireValue::Float64((seq as f64) * 0.25 + 1.5),
            WireValue::TimestampMicros(1_735_000_000_000_000 + seq * 10),
            WireValue::Str(big_str),
            WireValue::Bytes(big_blob),
            WireValue::Null,
        ],
    }
}

/// Compare an accessed [`ArchivedWireMessage`] against an original [`WireMessage`]
/// field-by-field (bitwise float comparison so NaN/sign-bit flips are caught).
fn archived_matches_original(arch: &ArchivedWireMessage, orig: &WireMessage) -> bool {
    if arch.producer_id.to_native() != orig.producer_id
        || arch.schema_id.to_native() != orig.schema_id
        || arch.timestamp_us.to_native() != orig.timestamp_us
    {
        return false;
    }

    if arch.routing_meta.len() != orig.routing_meta.len() {
        return false;
    }
    for (ap, (ok, ov)) in arch.routing_meta.iter().zip(orig.routing_meta.iter()) {
        if ap.0.as_str() != ok.as_str() || ap.1.as_str() != ov.as_str() {
            return false;
        }
    }

    if arch.values.len() != orig.values.len() {
        return false;
    }
    for (av, ov) in arch.values.iter().zip(orig.values.iter()) {
        let same = match (av, ov) {
            (ArchivedWireValue::Null, WireValue::Null) => true,
            (ArchivedWireValue::Bool(a), WireValue::Bool(b)) => a == b,
            (ArchivedWireValue::Int64(a), WireValue::Int64(b)) => a.to_native() == *b,
            (ArchivedWireValue::Float64(a), WireValue::Float64(b)) => {
                a.to_native().to_bits() == b.to_bits()
            }
            (ArchivedWireValue::Str(a), WireValue::Str(b)) => a.as_str() == b.as_str(),
            (ArchivedWireValue::Bytes(a), WireValue::Bytes(b)) => a.as_slice() == b.as_slice(),
            (ArchivedWireValue::TimestampMicros(a), WireValue::TimestampMicros(b)) => {
                a.to_native() == *b
            }
            _ => false,
        };
        if !same {
            return false;
        }
    }
    true
}

/// Touch every field of an [`ArchivedWireMessage`] through `black_box` so
/// neither validated nor unchecked benchmark loops can elide field reads.
#[inline]
fn read_all_fields_black_box(msg: &ArchivedWireMessage) -> u64 {
    let mut acc: u64 = 0;
    acc = acc.wrapping_add(black_box(msg.producer_id.to_native()) as u64);
    acc = acc.wrapping_add(black_box(msg.schema_id.to_native()) as u64);
    acc = acc.wrapping_add(black_box(msg.timestamp_us.to_native()) as u64);

    for pair in msg.routing_meta.iter() {
        let k: &str = black_box(pair.0.as_str());
        let v: &str = black_box(pair.1.as_str());
        acc = acc.wrapping_add(k.len() as u64 ^ v.len() as u64);
        if let Some(&b) = k.as_bytes().first() {
            acc = acc.wrapping_add(black_box(b) as u64);
        }
        if let Some(&b) = v.as_bytes().first() {
            acc = acc.wrapping_add(black_box(b) as u64);
        }
    }

    for val in msg.values.iter() {
        match archived_value_to_ref(val) {
            ValueRef::Null => acc = acc.wrapping_add(black_box(1)),
            ValueRef::Boolean(b) => acc = acc.wrapping_add(black_box(b) as u64),
            ValueRef::BigInt(n) => acc = acc.wrapping_add(black_box(n) as u64),
            ValueRef::Double(x) => acc = acc.wrapping_add(black_box(x).to_bits()),
            ValueRef::Timestamp(_, us) => acc = acc.wrapping_add(black_box(us) as u64),
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                let s = black_box(bytes);
                acc = acc.wrapping_add(s.len() as u64);
                if let Some(&b) = s.first() {
                    acc = acc.wrapping_add(black_box(b) as u64);
                }
                if let Some(&b) = s.last() {
                    acc = acc.wrapping_add(black_box(b) as u64);
                }
            }
            _ => unreachable!("unexpected ValueRef variant"),
        }
    }

    black_box(acc)
}

fn summarize_ns_per_row(samples: &[f64]) -> (f64, f64, f64, f64, f64) {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let min = sorted[0];
    let max = *sorted.last().unwrap();
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        0.5 * (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2])
    };
    let mean = sorted.iter().sum::<f64>() / (sorted.len() as f64);
    let variance = sorted
        .iter()
        .map(|x| {
            let d = x - mean;
            d * d
        })
        .sum::<f64>()
        / (sorted.len() as f64);
    let stddev = variance.sqrt();
    (min, median, mean, max, stddev)
}

/// Append a single `ValueRef` directly to a raw `duckdb::ffi::duckdb_appender`.
///
/// # Safety
///
/// `app` must be a valid, open `ffi::duckdb_appender` created by `duckdb_appender_create`.
#[inline]
unsafe fn raw_ffi_append_value(app: ffi::duckdb_appender, vref: ValueRef<'_>) -> ffi::duckdb_state {
    // SAFETY: Caller guarantees `app` is a valid DuckDB appender handle; slices
    // borrowed from `AlignedVec` remain valid for the duration of the FFI call.
    unsafe {
        match vref {
            ValueRef::Null => ffi::duckdb_append_null(app),
            ValueRef::Boolean(b) => ffi::duckdb_append_bool(app, b),
            ValueRef::BigInt(n) => ffi::duckdb_append_int64(app, n),
            ValueRef::Double(x) => ffi::duckdb_append_double(app, x),
            ValueRef::Timestamp(unit, ts) => ffi::duckdb_append_timestamp(
                app,
                ffi::duckdb_timestamp {
                    micros: unit.to_micros(ts),
                },
            ),
            ValueRef::Text(bytes) => ffi::duckdb_append_varchar_length(
                app,
                bytes.as_ptr() as *const c_char,
                bytes.len() as u64,
            ),
            ValueRef::Blob(bytes) => {
                ffi::duckdb_append_blob(app, bytes.as_ptr() as *const c_void, bytes.len() as u64)
            }
            _ => unreachable!("unexpected ValueRef variant in raw FFI window"),
        }
    }
}

/// Measure `access plus reading every field` over `corpus` for both validated
/// (`rkyv::access`) and trusted (`rkyv::access_unchecked`) paths, alternating
/// which path runs first on each measured iteration.
fn run_access_benchmark(label: &str, corpus: &[AlignedVec], warmups: usize, measured_runs: usize) {
    let rows = corpus.len();
    let total_payload_bytes: usize = corpus.iter().map(|b| b.len()).sum();
    let avg_row_bytes = (total_payload_bytes as f64) / (rows as f64);
    println!(
        "  [{label}] corpus: {rows} distinct AlignedVec messages, total={total_payload_bytes} B (avg {avg_row_bytes:.1} B/row), alternating order"
    );

    let mut validated_runs = Vec::with_capacity(measured_runs);
    let mut unchecked_runs = Vec::with_capacity(measured_runs);

    for run in 0..(warmups + measured_runs) {
        let run_validated = || {
            let t0 = Instant::now();
            let mut sum: u64 = 0;
            for buf in corpus {
                let msg =
                    access_validated(black_box(buf.as_slice())).expect("bench validated access");
                sum = sum.wrapping_add(read_all_fields_black_box(msg));
            }
            let elapsed = t0.elapsed();
            (black_box(sum), elapsed)
        };

        let run_unchecked = || {
            let t0 = Instant::now();
            let mut sum: u64 = 0;
            for buf in corpus {
                // SAFETY: Every buffer in `corpus` was produced by `encode_message` into `AlignedVec`.
                let msg = unsafe { access_trusted(black_box(buf.as_slice())) };
                sum = sum.wrapping_add(read_all_fields_black_box(msg));
            }
            let elapsed = t0.elapsed();
            (black_box(sum), elapsed)
        };

        let ((sum_val, elapsed_val), (sum_unc, elapsed_unc)) = if run % 2 == 0 {
            let v = run_validated();
            let u = run_unchecked();
            (v, u)
        } else {
            let u = run_unchecked();
            let v = run_validated();
            (v, u)
        };

        assert_eq!(
            sum_val, sum_unc,
            "[{label}] validated and unchecked reads produced different field checksums"
        );

        if run >= warmups {
            validated_runs.push(elapsed_val.as_secs_f64() * 1e9 / (rows as f64));
            unchecked_runs.push(elapsed_unc.as_secs_f64() * 1e9 / (rows as f64));
        }
    }

    let (v_min, v_med, v_mean, v_max, v_sd) = summarize_ns_per_row(&validated_runs);
    let (u_min, u_med, u_mean, u_max, u_sd) = summarize_ns_per_row(&unchecked_runs);
    println!(
        "  [{label}] rkyv::access + read all fields ({measured_runs} runs x {rows} rows): min={v_min:.2}, median={v_med:.2}, mean={v_mean:.2}, max={v_max:.2}, stddev={v_sd:.2} ns/row"
    );
    println!(
        "    per-run ns/row: {:?}",
        validated_runs
            .iter()
            .map(|x| format!("{x:.2}"))
            .collect::<Vec<_>>()
    );
    println!(
        "  [{label}] rkyv::access_unchecked + read all fields ({measured_runs} runs x {rows} rows): min={u_min:.2}, median={u_med:.2}, mean={u_mean:.2}, max={u_max:.2}, stddev={u_sd:.2} ns/row"
    );
    println!(
        "    per-run ns/row: {:?}",
        unchecked_runs
            .iter()
            .map(|x| format!("{x:.2}"))
            .collect::<Vec<_>>()
    );
    println!(
        "  [{label}] validation overhead (median delta): +{:.2} ns/row ({:.2}x)",
        v_med - u_med,
        v_med / u_med
    );
}

#[test]
fn test_zero_allocation_archived_read_and_validation() {
    println!("=== 1. CountingAlloc Positive & Negative Controls (Rust GlobalAlloc only) ===");
    ALLOC.start();
    let noop = black_box(123_usize.wrapping_add(456));
    let neg_ctrl = ALLOC.stop();
    black_box(noop);
    println!("  negative control (no heap alloc): {neg_ctrl:?}");
    assert_eq!(neg_ctrl.alloc_calls, 0);
    assert_eq!(neg_ctrl.alloc_bytes, 0);

    ALLOC.start();
    let boxed: Box<[u8; 256]> = black_box(Box::new([0x5A; 256]));
    let pos_ctrl = ALLOC.stop();
    drop(boxed);
    println!("  positive control (Box<[u8; 256]>): {pos_ctrl:?}");
    assert!(
        pos_ctrl.alloc_calls >= 1 && pos_ctrl.alloc_bytes >= 256,
        "CountingAlloc positive control failed to observe Box allocation: {pos_ctrl:?}"
    );

    println!("\n=== 2. Alignment & Zero-Copy Pointer Provenance Across Queue ===");
    let sample_msg = make_sample_message(42);
    let required_align = align_of::<ArchivedWireMessage>();
    let (tx, rx) = bounded::<(AlignedVec, usize, usize)>(4);

    let msg_for_producer = sample_msg.clone();
    let producer = std::thread::spawn(move || {
        let buf = encode_message(&msg_for_producer).expect("encode sample message");
        let ptr = buf.as_ptr() as usize;
        let len = buf.len();
        tx.send((buf, ptr, len)).expect("send aligned buffer");
    });

    let (recv_buf, sent_ptr, sent_len) = rx.recv().expect("recv aligned buffer");
    producer.join().expect("producer join");

    let recv_ptr = recv_buf.as_ptr() as usize;
    let recv_end = recv_ptr + recv_buf.len();
    println!(
        "  align_of::<ArchivedWireMessage>() = {required_align}, sent_ptr = 0x{sent_ptr:x}, recv_ptr = 0x{recv_ptr:x}, len = {sent_len}"
    );
    assert_eq!(
        recv_ptr, sent_ptr,
        "AlignedVec pointer changed across crossbeam_channel boundary"
    );
    assert_eq!(recv_buf.len(), sent_len);
    assert_eq!(
        recv_ptr % required_align,
        0,
        "received AlignedVec is not aligned to ArchivedWireMessage ({required_align})"
    );

    let archived =
        access_validated(&recv_buf).expect("valid aligned buffer must pass rkyv::access");
    assert!(archived_matches_original(archived, &sample_msg));

    for pair in archived.routing_meta.iter() {
        let k = pair.0.as_str();
        let v = pair.1.as_str();
        let kp = k.as_ptr() as usize;
        let vp = v.as_ptr() as usize;
        assert!(
            recv_ptr <= kp && kp + k.len() <= recv_end,
            "routing_meta key pointer outside buffer"
        );
        assert!(
            recv_ptr <= vp && vp + v.len() <= recv_end,
            "routing_meta value pointer outside buffer"
        );
    }

    let mut checked_str = false;
    let mut checked_bytes = false;
    for val in archived.values.iter() {
        match val {
            ArchivedWireValue::Str(s) => {
                let slice = s.as_str();
                let sp = slice.as_ptr() as usize;
                assert!(
                    recv_ptr <= sp && sp + slice.len() <= recv_end,
                    "ArchivedWireValue::Str pointer outside received AlignedVec"
                );
                if let ValueRef::Text(text_bytes) = archived_value_to_ref(val) {
                    assert_eq!(text_bytes.as_ptr() as usize, sp);
                    assert_eq!(text_bytes.len(), slice.len());
                    checked_str = true;
                } else {
                    panic!("expected ValueRef::Text");
                }
            }
            ArchivedWireValue::Bytes(b) => {
                let slice = b.as_slice();
                let bp = slice.as_ptr() as usize;
                assert!(
                    recv_ptr <= bp && bp + slice.len() <= recv_end,
                    "ArchivedWireValue::Bytes pointer outside received AlignedVec"
                );
                if let ValueRef::Blob(blob_bytes) = archived_value_to_ref(val) {
                    assert_eq!(blob_bytes.as_ptr() as usize, bp);
                    assert_eq!(blob_bytes.len(), slice.len());
                    checked_bytes = true;
                } else {
                    panic!("expected ValueRef::Blob");
                }
            }
            _ => {}
        }
    }
    assert!(checked_str && checked_bytes);
    println!(
        "  verified: all borrowed &str and &[u8] (and ValueRef::Text/Blob) pointers lie within [0x{recv_ptr:x}, 0x{recv_end:x}]"
    );

    // Deliberately misaligned slice (+1 byte offset inside an AlignedVec).
    let mut shifted = AlignedVec::<16>::with_capacity(recv_buf.len() + 1);
    shifted.push(0xAA);
    shifted.extend_from_slice(&recv_buf);
    let misaligned_slice = &shifted[1..];
    let misaligned_ptr = misaligned_slice.as_ptr() as usize;
    assert_ne!(
        misaligned_ptr % required_align,
        0,
        "expected deliberately shifted slice to be misaligned"
    );
    assert!(
        access_validated(misaligned_slice).is_err(),
        "rkyv::access::<_, rancor::Error> must reject a misaligned slice"
    );
    let misalign_diag =
        rkyv::access::<ArchivedWireMessage, rkyv::rancor::BoxedError>(misaligned_slice)
            .expect_err("rkyv::access::<_, rancor::BoxedError> must reject a misaligned slice");
    println!(
        "  misaligned slice (ptr=0x{misaligned_ptr:x}, mod {required_align} = {}) rejected: {misalign_diag}",
        misaligned_ptr % required_align
    );

    println!(
        "\n=== 3. Corruption, Aligned Truncations & Exhaustive Sweeps (No access_unchecked) ==="
    );
    let check_rejected = |label: &str, bytes: &[u8]| {
        assert!(
            access_validated(bytes).is_err(),
            "{label}: expected rkyv::access::<_, rancor::Error> to fail"
        );
        let diag = rkyv::access::<ArchivedWireMessage, rkyv::rancor::BoxedError>(bytes)
            .expect_err("{label}: expected rkyv::access::<_, rancor::BoxedError> to fail");
        println!("  {label} rejected: {diag}");
    };

    // Unaligned / short truncations
    check_rejected("empty slice", &[]);
    check_rejected("1-byte slice", &recv_buf[..1]);
    check_rejected(
        "half-truncated slice (len/2)",
        &recv_buf[..recv_buf.len() / 2],
    );
    check_rejected("len-1 truncated slice", &recv_buf[..recv_buf.len() - 1]);

    // Item 6: Aligned truncations from the end (keep root 8-byte aligned)
    assert_eq!(recv_buf.len() % required_align, 0);
    for drop_bytes in [8_usize, 16, 24, 32, 64, 128] {
        let end_slice = &recv_buf[..recv_buf.len() - drop_bytes];
        assert_eq!(end_slice.len() % required_align, 0);
        check_rejected(
            &format!("aligned end-truncation (-{drop_bytes} B)"),
            end_slice,
        );
    }

    // Item 6: Aligned truncations from the front (keep slice start & root 8-byte aligned)
    for drop_bytes in [8_usize, 16, 24, 32, 64, 128] {
        let front_slice = &recv_buf[drop_bytes..];
        assert_eq!((front_slice.as_ptr() as usize) % required_align, 0);
        assert_eq!(front_slice.len() % required_align, 0);
        check_rejected(
            &format!("aligned front-truncation (+{drop_bytes} B)"),
            front_slice,
        );
    }

    // Invalid UTF-8 bytes injected into the archived Str payload.
    let marker = b"event_marker_000042";
    let marker_pos = recv_buf
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("find string marker in archived bytes");
    let mut bad_utf8 = AlignedVec::<16>::new();
    bad_utf8.extend_from_slice(&recv_buf);
    bad_utf8[marker_pos..marker_pos + 4].copy_from_slice(&[0xFF, 0xFE, 0xFF, 0xFE]);
    check_rejected("invalid UTF-8 inside ArchivedString", &bad_utf8);

    // Item 9: Mutate individual fields of root ArchivedWireMessage.values (ArchivedVec)
    let values_field_offset = (&raw const archived.values as usize) - recv_ptr;
    assert_eq!(
        size_of_val(&archived.values),
        8,
        "expected 8-byte ArchivedVec (4B RelPtr + 4B ArchivedUsize)"
    );
    let orig_values_len = u32::from_le_bytes(
        recv_buf[values_field_offset + 4..values_field_offset + 8]
            .try_into()
            .expect("4-byte len slice"),
    );
    assert_eq!(
        orig_values_len as usize,
        sample_msg.values.len(),
        "verify ArchivedVec.len offset inside root struct"
    );

    // 9a. Corrupt `values.len` alone
    let mut bad_values_len = AlignedVec::<16>::new();
    bad_values_len.extend_from_slice(&recv_buf);
    bad_values_len[values_field_offset + 4..values_field_offset + 8]
        .copy_from_slice(&10_000_u32.to_le_bytes());
    check_rejected(
        "root values.len mutated alone (7 -> 10000)",
        &bad_values_len,
    );

    // 9b. Corrupt `values.ptr` (relative pointer) alone
    let mut bad_values_ptr = AlignedVec::<16>::new();
    bad_values_ptr.extend_from_slice(&recv_buf);
    let orig_rel_ptr = i32::from_le_bytes(
        bad_values_ptr[values_field_offset..values_field_offset + 4]
            .try_into()
            .expect("4-byte relptr slice"),
    );
    bad_values_ptr[values_field_offset..values_field_offset + 4]
        .copy_from_slice(&(orig_rel_ptr.wrapping_sub(65_536)).to_le_bytes());
    check_rejected(
        "root values.ptr (RelPtr) mutated alone (-65536)",
        &bad_values_ptr,
    );

    // Corrupted ArchivedWireValue enum tag (discriminant) inside the values slice.
    let values_slice_ptr = archived.values.as_slice().as_ptr() as usize;
    let values_offset = values_slice_ptr - recv_ptr;
    let mut bad_tag = AlignedVec::<16>::new();
    bad_tag.extend_from_slice(&recv_buf);
    bad_tag[values_offset] = 0xFE;
    check_rejected("corrupted ArchivedWireValue enum discriminant", &bad_tag);

    // Item 7a: Exhaustive prefix sweep (0..len) into fresh AlignedVec
    let mut prefix_rejected = 0_usize;
    let mut prefix_accepted = 0_usize;
    let mut prefix_accepted_changed = 0_usize;
    for prefix_len in 0..recv_buf.len() {
        let mut copy = AlignedVec::<16>::with_capacity(prefix_len);
        copy.extend_from_slice(&recv_buf[..prefix_len]);
        match access_validated(&copy) {
            Err(_) => prefix_rejected += 1,
            Ok(acc) => {
                prefix_accepted += 1;
                let _ = read_all_fields_black_box(acc);
                if !archived_matches_original(acc, &sample_msg) {
                    prefix_accepted_changed += 1;
                }
            }
        }
    }
    println!(
        "  sweep 7a (every prefix 0..{}): total={}, rejected={}, accepted={}, accepted_with_changed_value={}",
        recv_buf.len(),
        recv_buf.len(),
        prefix_rejected,
        prefix_accepted,
        prefix_accepted_changed
    );
    assert_eq!(recv_buf.len(), 232);
    assert_eq!(prefix_rejected, 232);
    assert_eq!(prefix_accepted, 0);
    assert_eq!(prefix_accepted_changed, 0);

    // Item 7b: Exhaustive single-bit flip sweep (every byte x every bit)
    let mut bit_rejected = 0_usize;
    let mut bit_accepted_unchanged = 0_usize;
    let mut bit_accepted_changed = 0_usize;
    for byte_idx in 0..recv_buf.len() {
        for bit in 0..8_u8 {
            let mut copy = AlignedVec::<16>::with_capacity(recv_buf.len());
            copy.extend_from_slice(&recv_buf);
            copy[byte_idx] ^= 1_u8 << bit;
            match access_validated(&copy) {
                Err(_) => bit_rejected += 1,
                Ok(acc) => {
                    let _ = read_all_fields_black_box(acc);
                    if archived_matches_original(acc, &sample_msg) {
                        bit_accepted_unchanged += 1;
                    } else {
                        bit_accepted_changed += 1;
                    }
                }
            }
        }
    }
    let total_bit_flips = recv_buf.len() * 8;
    println!(
        "  sweep 7b (single-bit flips): total={}, rejected={}, accepted={} (changed_value={}, no_field_value_changed={})",
        total_bit_flips,
        bit_rejected,
        bit_accepted_changed + bit_accepted_unchanged,
        bit_accepted_changed,
        bit_accepted_unchanged
    );
    assert_eq!(
        bit_rejected + bit_accepted_changed + bit_accepted_unchanged,
        total_bit_flips
    );
    assert_eq!(bit_rejected, 490);
    assert_eq!(bit_accepted_changed, 782);
    assert_eq!(bit_accepted_unchanged, 584);

    // Item 7c: Exhaustive whole-byte flip sweep (`^= 0xFF`)
    let mut byte_rejected = 0_usize;
    let mut byte_accepted_unchanged = 0_usize;
    let mut byte_accepted_changed = 0_usize;
    for byte_idx in 0..recv_buf.len() {
        let mut copy = AlignedVec::<16>::with_capacity(recv_buf.len());
        copy.extend_from_slice(&recv_buf);
        copy[byte_idx] ^= 0xFF;
        match access_validated(&copy) {
            Err(_) => byte_rejected += 1,
            Ok(acc) => {
                let _ = read_all_fields_black_box(acc);
                if archived_matches_original(acc, &sample_msg) {
                    byte_accepted_unchanged += 1;
                } else {
                    byte_accepted_changed += 1;
                }
            }
        }
    }
    println!(
        "  sweep 7c (whole-byte flips ^= 0xFF): total={}, rejected={}, accepted={} (changed_value={}, no_field_value_changed={})",
        recv_buf.len(),
        byte_rejected,
        byte_accepted_changed + byte_accepted_unchanged,
        byte_accepted_changed,
        byte_accepted_unchanged
    );
    assert_eq!(
        byte_rejected + byte_accepted_changed + byte_accepted_unchanged,
        recv_buf.len()
    );
    assert_eq!(byte_rejected, 111);
    assert_eq!(byte_accepted_changed, 48);
    assert_eq!(byte_accepted_unchanged, 73);

    println!("\n=== 4. Measured Consumer-Side Rust Heap Allocations Per Row ===");
    println!(
        "  (NOTE: Rust GlobalAlloc only; bundled DuckDB C++ malloc/new, including its copy of strings/blobs into DataChunks, is NOT visible to Rust GlobalAlloc.)"
    );
    const ALLOC_ROWS: usize = 1_000;
    const WARMUP_ROWS: usize = 16;

    // Pre-encode all messages on a producer thread and join BEFORE consumer windows start.
    let (alloc_tx, alloc_rx) = bounded::<AlignedVec>(ALLOC_ROWS + WARMUP_ROWS);
    let alloc_producer = std::thread::spawn(move || {
        for i in 0..(ALLOC_ROWS + WARMUP_ROWS) {
            let msg = make_sample_message(i as i64);
            let buf = encode_message(&msg).expect("encode alloc test message");
            alloc_tx.send(buf).expect("send alloc test message");
        }
    });
    alloc_producer.join().expect("alloc producer join");

    let mut warmup_bufs = Vec::with_capacity(WARMUP_ROWS);
    for _ in 0..WARMUP_ROWS {
        warmup_bufs.push(alloc_rx.recv().expect("recv warmup buf"));
    }
    let mut test_bufs = Vec::with_capacity(ALLOC_ROWS);

    let registry = SchemaRegistry::new(sample_schema_all_types()).expect("init schema registry");
    let tmp_dir = TempDir::new().expect("temp dir");
    let db_path = tmp_dir.path().join("alloc_measure.duckdb");
    let conn = Connection::open(&db_path).expect("open temp duckdb");
    let mut consumer =
        DuckDbConsumer::create(conn, "events", registry).expect("create consumer table");

    // Window A: crossbeam rx.recv() + rkyv::access + SchemaPlan::row_iter + ToSql::to_sql()
    {
        let plan = consumer.registry().plan_for(1).expect("plan for schema 1");
        ALLOC.start();
        let mut checksum_a: u64 = 0;
        for _ in 0..ALLOC_ROWS {
            let buf = alloc_rx.recv().expect("recv test buf");
            let msg = access_validated(&buf).expect("validated access");
            let iter = plan.row_iter(msg.values.as_slice()).expect("row_iter");
            for field in iter {
                let out = field.to_sql().expect("to_sql");
                match out {
                    ToSqlOutput::Borrowed(ValueRef::Text(b))
                    | ToSqlOutput::Borrowed(ValueRef::Blob(b)) => {
                        checksum_a = checksum_a.wrapping_add(black_box(b.len()) as u64);
                    }
                    ToSqlOutput::Borrowed(v) => {
                        checksum_a = checksum_a.wrapping_add(1);
                        black_box(v);
                    }
                    other => {
                        black_box(other);
                    }
                }
            }
            test_bufs.push(buf);
        }
        let snap_a = ALLOC.stop();
        black_box(checksum_a);
        println!(
            "  Window A (rx.recv + rkyv::access + SchemaPlan::row_iter + BorrowedField::to_sql, {ALLOC_ROWS} rows, Rust GlobalAlloc only): alloc_calls={}, alloc_bytes={}, realloc_calls={}, dealloc_calls={}",
            snap_a.alloc_calls, snap_a.alloc_bytes, snap_a.realloc_calls, snap_a.dealloc_calls
        );
        assert_eq!(
            snap_a.total_alloc_ops(),
            0,
            "expected strictly 0 Rust heap allocations in Window A, got {snap_a:?}"
        );

        // Window B: Trusted access_unchecked + SchemaPlan::row_iter + ToSql::to_sql()
        ALLOC.start();
        for buf in &test_bufs {
            // SAFETY: `buf` was produced by `encode_message` into `AlignedVec`.
            let msg = unsafe { access_trusted(buf) };
            let iter = plan.row_iter(msg.values.as_slice()).expect("row_iter");
            for field in iter {
                let out = field.to_sql().expect("to_sql");
                black_box(out);
            }
        }
        let snap_b = ALLOC.stop();
        println!(
            "  Window B (rkyv::access_unchecked + SchemaPlan::row_iter + BorrowedField::to_sql, {ALLOC_ROWS} rows, Rust GlobalAlloc only): alloc_calls={}, alloc_bytes={}, realloc_calls={}, dealloc_calls={}",
            snap_b.alloc_calls, snap_b.alloc_bytes, snap_b.realloc_calls, snap_b.dealloc_calls
        );
        assert_eq!(
            snap_b.total_alloc_ops(),
            0,
            "expected strictly 0 Rust heap allocations in Window B, got {snap_b:?}"
        );

        println!(
            "  type sizes for Window C accounting: size_of::<BorrowedField>()={}, size_of::<ToSqlOutput>()={}",
            size_of::<BorrowedField<'_>>(),
            size_of::<ToSqlOutput<'_>>()
        );

        // Window C1: Full consumer per-row path INCLUDING duckdb::Appender::append_row(appender_params_from_iter).
        let mut appender = consumer
            .connection()
            .appender(consumer.table_name())
            .expect("open appender");
        for buf in &warmup_bufs {
            let msg = access_validated(buf).expect("warmup validated access");
            append_archived_row(&mut appender, plan, msg).expect("warmup append_row");
        }

        ALLOC.start();
        for buf in &test_bufs {
            let msg = access_validated(buf).expect("validated access");
            append_archived_row(&mut appender, plan, msg).expect("append_row");
        }
        let snap_c1 = ALLOC.stop();
        appender.flush().expect("flush appender C1");
        drop(appender);

        println!(
            "  Window C1 (rkyv::access -> duckdb::Appender::append_row(appender_params_from_iter), {ALLOC_ROWS} rows, Rust GlobalAlloc only):"
        );
        println!(
            "    alloc_calls={} ({:.2}/row), realloc_calls={} ({:.2}/row), alloc_bytes={} ({:.1} B/row), realloc_bytes={} ({:.1} B/row), dealloc_calls={}",
            snap_c1.alloc_calls,
            snap_c1.alloc_calls as f64 / ALLOC_ROWS as f64,
            snap_c1.realloc_calls,
            snap_c1.realloc_calls as f64 / ALLOC_ROWS as f64,
            snap_c1.alloc_bytes,
            snap_c1.alloc_bytes as f64 / ALLOC_ROWS as f64,
            snap_c1.realloc_bytes,
            snap_c1.realloc_bytes as f64 / ALLOC_ROWS as f64,
            snap_c1.dealloc_calls
        );
        // Item 1: Pin exact measured Rust allocations per row for duckdb 1.20001.0 (7 columns).
        assert_eq!(snap_c1.alloc_calls, ALLOC_ROWS * 3);
        assert_eq!(snap_c1.realloc_calls, ALLOC_ROWS);
        assert_eq!(snap_c1.alloc_bytes, ALLOC_ROWS * 424);
        assert_eq!(snap_c1.realloc_bytes, ALLOC_ROWS * 512);

        // Window C2: Control comparison passing stack array `[BorrowedField; 7]` to `append_row`.
        let mut appender2 = consumer
            .connection()
            .appender(consumer.table_name())
            .expect("open appender2");
        for buf in &warmup_bufs {
            let msg = access_validated(buf).expect("warmup2 access");
            append_archived_row(&mut appender2, plan, msg).expect("warmup2 append_row");
        }

        ALLOC.start();
        for buf in &test_bufs {
            let msg = access_validated(buf).expect("validated access");
            let vals = msg.values.as_slice();
            let row_arr: [BorrowedField<'_>; 7] = [
                BorrowedField::Value(&vals[0]),
                BorrowedField::Value(&vals[1]),
                BorrowedField::Value(&vals[2]),
                BorrowedField::Value(&vals[3]),
                BorrowedField::Value(&vals[4]),
                BorrowedField::Value(&vals[5]),
                BorrowedField::Value(&vals[6]),
            ];
            appender2
                .append_row(row_arr)
                .expect("append_row fixed array");
        }
        let snap_c2 = ALLOC.stop();
        appender2.flush().expect("flush appender2");
        drop(appender2);

        println!(
            "  Window C2 (comparison: rkyv::access -> duckdb::Appender::append_row([BorrowedField; 7]), {ALLOC_ROWS} rows, Rust GlobalAlloc only):"
        );
        println!(
            "    alloc_calls={} ({:.2}/row), realloc_calls={} ({:.2}/row), alloc_bytes={} ({:.1} B/row), realloc_bytes={} ({:.1} B/row), dealloc_calls={}",
            snap_c2.alloc_calls,
            snap_c2.alloc_calls as f64 / ALLOC_ROWS as f64,
            snap_c2.realloc_calls,
            snap_c2.realloc_calls as f64 / ALLOC_ROWS as f64,
            snap_c2.alloc_bytes,
            snap_c2.alloc_bytes as f64 / ALLOC_ROWS as f64,
            snap_c2.realloc_bytes,
            snap_c2.realloc_bytes as f64 / ALLOC_ROWS as f64,
            snap_c2.dealloc_calls
        );
        assert_eq!(snap_c2.alloc_calls, ALLOC_ROWS * 3);
        assert_eq!(snap_c2.realloc_calls, ALLOC_ROWS);
        assert_eq!(snap_c2.alloc_bytes, ALLOC_ROWS * 424);
        assert_eq!(snap_c2.realloc_bytes, ALLOC_ROWS * 512);
        println!(
            "  HYPOTHESIS 1 VERDICT: FALSE as stated through duckdb::Appender::append_row (3 alloc + 1 realloc Rust ops/row); HELD for the rkyv zero-copy read + ValueRef borrow path only (0 Rust allocs/row)."
        );
    }

    // Item 2 (Window C3): Real consumer loop `drain_validated` on pre-filled channels
    // (producers joined, senders dropped). Measure N1=100 and N2=1000 to separate
    // once-per-drain allocations from per-row allocations.
    let measure_drain = |consumer: &mut DuckDbConsumer, n_rows: usize| -> AllocSnapshot {
        let (d_tx, d_rx) = bounded::<AlignedVec>(n_rows);
        let p = std::thread::spawn(move || {
            for i in 0..n_rows {
                d_tx.send(encode_message(&make_sample_message(i as i64)).expect("encode drain"))
                    .expect("send drain");
            }
            drop(d_tx);
        });
        p.join().expect("drain producer join");

        ALLOC.start();
        let stats = consumer
            .drain_validated(&d_rx, None)
            .expect("drain_validated");
        let snap = ALLOC.stop();
        assert_eq!(stats.rows_appended, n_rows);
        snap
    };

    const DRAIN_N1: usize = 100;
    const DRAIN_N2: usize = 1_000;
    let snap_drain_100 = measure_drain(&mut consumer, DRAIN_N1);
    let snap_drain_1000 = measure_drain(&mut consumer, DRAIN_N2);

    let delta_rows = DRAIN_N2 - DRAIN_N1;
    let per_row_alloc_calls =
        (snap_drain_1000.alloc_calls - snap_drain_100.alloc_calls) / delta_rows;
    let per_row_realloc_calls =
        (snap_drain_1000.realloc_calls - snap_drain_100.realloc_calls) / delta_rows;
    let per_row_dealloc_calls =
        (snap_drain_1000.dealloc_calls - snap_drain_100.dealloc_calls) / delta_rows;
    let once_alloc_calls = snap_drain_100.alloc_calls - DRAIN_N1 * per_row_alloc_calls;
    let once_alloc_bytes = snap_drain_100.alloc_bytes
        - DRAIN_N1 * ((snap_drain_1000.alloc_bytes - snap_drain_100.alloc_bytes) / delta_rows);
    let once_dealloc_calls = snap_drain_100.dealloc_calls - DRAIN_N1 * per_row_dealloc_calls;

    println!(
        "  Window C3 (full DuckDbConsumer::drain_validated incl. appender open, rx.recv, schema_id lookup, append_row, AlignedVec drop, flush; Rust GlobalAlloc only):"
    );
    println!(
        "    N={DRAIN_N1}:  alloc_calls={}, realloc_calls={}, alloc_bytes={}, realloc_bytes={}, dealloc_calls={}",
        snap_drain_100.alloc_calls,
        snap_drain_100.realloc_calls,
        snap_drain_100.alloc_bytes,
        snap_drain_100.realloc_bytes,
        snap_drain_100.dealloc_calls
    );
    println!(
        "    N={DRAIN_N2}: alloc_calls={}, realloc_calls={}, alloc_bytes={}, realloc_bytes={}, dealloc_calls={}",
        snap_drain_1000.alloc_calls,
        snap_drain_1000.realloc_calls,
        snap_drain_1000.alloc_bytes,
        snap_drain_1000.realloc_bytes,
        snap_drain_1000.dealloc_calls
    );
    println!(
        "    decomposed: once-per-drain = {once_alloc_calls} alloc ({once_alloc_bytes} B), {once_dealloc_calls} dealloc; per-row = {per_row_alloc_calls} alloc + {per_row_realloc_calls} realloc, {per_row_dealloc_calls} dealloc (3 append_row Vecs + 1 producer AlignedVec drop)"
    );
    // Review 2 Item 1: Assert both Window C3 snapshots against the exact whole formulas.
    let assert_drain_formula = |n: usize, snap: AllocSnapshot| {
        assert_eq!(snap.alloc_calls, 3 * n + 3, "N={n} alloc_calls");
        assert_eq!(snap.alloc_bytes, 424 * n + 20, "N={n} alloc_bytes");
        assert_eq!(snap.realloc_calls, n, "N={n} realloc_calls");
        assert_eq!(snap.realloc_bytes, 512 * n, "N={n} realloc_bytes");
        assert_eq!(snap.dealloc_calls, 4 * n + 3, "N={n} dealloc_calls");
    };
    assert_drain_formula(DRAIN_N1, snap_drain_100);
    assert_drain_formula(DRAIN_N2, snap_drain_1000);

    // Item 3 (Window D — labelled deviation beside `append_row`): Raw `duckdb::ffi` C appender.
    // `duckdb::Connection` does not expose its raw `ffi::duckdb_connection`, so we open a
    // separate temp DB directly via `ffi::duckdb_open` + `ffi::duckdb_connect` + `ffi::duckdb_appender_create`.
    {
        let plan = consumer.registry().plan_for(1).expect("plan for schema 1");
        let raw_db_path = tmp_dir.path().join("raw_ffi_alloc.duckdb");
        let c_path = CString::new(raw_db_path.to_str().expect("utf8 temp path")).expect("c_path");
        let c_table = CString::new("events").expect("c_table");
        let c_create = CString::new(consumer.registry().create_table_sql("events")).expect("ddl");

        let mut raw_db: ffi::duckdb_database = ptr::null_mut();
        let mut raw_conn: ffi::duckdb_connection = ptr::null_mut();
        let mut raw_app: ffi::duckdb_appender = ptr::null_mut();

        // SAFETY: Valid null-terminated C strings and output pointers to DuckDB C API.
        unsafe {
            assert_eq!(
                ffi::duckdb_open(c_path.as_ptr(), &mut raw_db),
                ffi::DuckDBSuccess,
                "ffi::duckdb_open failed"
            );
            assert_eq!(
                ffi::duckdb_connect(raw_db, &mut raw_conn),
                ffi::DuckDBSuccess,
                "ffi::duckdb_connect failed"
            );
            assert_eq!(
                ffi::duckdb_query(raw_conn, c_create.as_ptr(), ptr::null_mut()),
                ffi::DuckDBSuccess,
                "ffi::duckdb_query CREATE TABLE failed"
            );
            assert_eq!(
                ffi::duckdb_appender_create(raw_conn, ptr::null(), c_table.as_ptr(), &mut raw_app),
                ffi::DuckDBSuccess,
                "ffi::duckdb_appender_create failed"
            );
        }

        // Warm up 16 rows outside the counting window.
        for buf in &warmup_bufs {
            let msg = access_validated(buf).expect("raw warmup access");
            let iter = plan.row_iter(msg.values.as_slice()).expect("row_iter");
            // SAFETY: `raw_app` is an open appender created above.
            unsafe {
                for field in iter {
                    let vref = match field {
                        BorrowedField::Null => ValueRef::Null,
                        BorrowedField::Value(v) => archived_value_to_ref(v),
                    };
                    assert_eq!(raw_ffi_append_value(raw_app, vref), ffi::DuckDBSuccess);
                }
                assert_eq!(ffi::duckdb_appender_end_row(raw_app), ffi::DuckDBSuccess);
            }
        }

        ALLOC.start();
        for buf in &test_bufs {
            let msg = access_validated(buf).expect("raw ffi access");
            let iter = plan.row_iter(msg.values.as_slice()).expect("row_iter");
            // SAFETY: `raw_app` is open and borrowed slices from `buf` live through each call.
            unsafe {
                for field in iter {
                    let vref = match field {
                        BorrowedField::Null => ValueRef::Null,
                        BorrowedField::Value(v) => archived_value_to_ref(v),
                    };
                    assert_eq!(raw_ffi_append_value(raw_app, vref), ffi::DuckDBSuccess);
                }
                assert_eq!(ffi::duckdb_appender_end_row(raw_app), ffi::DuckDBSuccess);
            }
        }
        let snap_d = ALLOC.stop();

        // SAFETY: Flush and cleanly release raw C handles in reverse order.
        unsafe {
            assert_eq!(ffi::duckdb_appender_flush(raw_app), ffi::DuckDBSuccess);
            ffi::duckdb_appender_destroy(&mut raw_app);
            ffi::duckdb_disconnect(&mut raw_conn);
            ffi::duckdb_close(&mut raw_db);
        }

        println!(
            "  Window D (DEVIATION — raw duckdb::ffi C appender bypassing duckdb-rs wrapper, {ALLOC_ROWS} rows, Rust GlobalAlloc only — C++ allocations invisible):"
        );
        println!(
            "    alloc_calls={}, realloc_calls={}, alloc_bytes={}, realloc_bytes={}, dealloc_calls={}",
            snap_d.alloc_calls,
            snap_d.realloc_calls,
            snap_d.alloc_bytes,
            snap_d.realloc_bytes,
            snap_d.dealloc_calls
        );
        assert_eq!(
            snap_d.total_alloc_ops(),
            0,
            "expected strictly 0 Rust heap allocations via raw duckdb::ffi C appender, got {snap_d:?}"
        );

        // Review 2 Item 2: Verify EVERY row and EVERY column committed via raw FFI,
        // including exact row_id sequence and explicit WireValue::Null landing as SQL NULL.
        let verify_conn = Connection::open(&raw_db_path).expect("reopen raw_ffi db");
        let total_expected = ALLOC_ROWS + WARMUP_ROWS;
        let mut stmt = verify_conn
            .prepare(
                "SELECT row_id, is_active, score, event_ts, label, payload, optional_note FROM events ORDER BY row_id",
            )
            .expect("prepare raw ffi read-back");
        let mut rows = stmt.query([]).expect("query raw ffi read-back");
        let mut actual_ids = Vec::with_capacity(total_expected);
        let mut explicit_null_count = 0_usize;

        while let Some(row) = rows.next().expect("next raw ffi row") {
            let seq: i64 = row.get(0).expect("row_id");
            let is_active: bool = row.get(1).expect("is_active");
            let score: f64 = row.get(2).expect("score");
            let event_ts: Value = row.get(3).expect("event_ts");
            let label: String = row.get(4).expect("label");
            let payload: Vec<u8> = row.get(5).expect("payload");
            let optional_note: Option<String> = row.get(6).expect("optional_note");
            actual_ids.push(seq);

            assert_eq!(is_active, seq % 2 == 0);
            assert_eq!(score.to_bits(), ((seq as f64) * 0.25 + 1.5).to_bits());
            assert_eq!(
                event_ts,
                Value::Timestamp(TimeUnit::Microsecond, 1_735_000_000_000_000 + seq * 10)
            );
            assert_eq!(label, format!("event_marker_{seq:06}"));
            assert_eq!(
                payload,
                vec![
                    0xDE,
                    0xAD,
                    (seq & 0xFF) as u8,
                    ((seq >> 8) & 0xFF) as u8,
                    0xBE,
                    0xEF
                ]
            );
            if seq % 3 == 0 {
                assert_eq!(
                    optional_note, None,
                    "explicit WireValue::Null at seq={seq} must read back as SQL NULL"
                );
                explicit_null_count += 1;
            } else {
                assert_eq!(optional_note.as_deref(), Some("non_null_note"));
            }
        }
        let expected_ids: Vec<i64> = (0..total_expected as i64).collect();
        assert_eq!(actual_ids, expected_ids);
        let expected_nulls = (0..total_expected).filter(|s| s % 3 == 0).count();
        assert_eq!(explicit_null_count, expected_nulls);
        println!(
            "    Window D read-back verified: all {total_expected} rows (row_id 0..{}), all 7 columns exact, {explicit_null_count} explicit WireValue::Null rows read back as SQL NULL",
            total_expected - 1
        );
    }

    // Confirm rows landed in the main `alloc_measure.duckdb` table (C1 + C2 + C3_100 + C3_1000).
    let db_count: i64 = consumer
        .connection()
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("query count");
    assert_eq!(
        db_count,
        (2 * (ALLOC_ROWS + WARMUP_ROWS) + DRAIN_N1 + DRAIN_N2) as i64
    );

    println!("\n=== 5. Benchmark: Access Plus Reading Every Field (Alternating Order) ===");
    const SMALL_BENCH_ROWS: usize = 100_000;
    const LARGE_BENCH_ROWS: usize = 10_000;
    const WARMUP_RUNS: usize = 2;
    const MEASURED_RUNS: usize = 10;

    let small_corpus: Vec<AlignedVec> = (0..SMALL_BENCH_ROWS)
        .map(|i| encode_message(&make_sample_message(i as i64)).expect("encode small bench row"))
        .collect();
    run_access_benchmark(
        "small (~243 B/row)",
        &small_corpus,
        WARMUP_RUNS,
        MEASURED_RUNS,
    );

    let large_corpus: Vec<AlignedVec> = (0..LARGE_BENCH_ROWS)
        .map(|i| encode_message(&make_large_message(i as i64)).expect("encode large bench row"))
        .collect();
    run_access_benchmark(
        "large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)",
        &large_corpus,
        WARMUP_RUNS,
        MEASURED_RUNS,
    );

    println!("\n=== 6. Context: 100,000-Row End-to-End DuckDB Appender Throughput ===");
    let bench_db_path = tmp_dir.path().join("bench_100k.duckdb");
    let bench_conn = Connection::open(&bench_db_path).expect("open bench duckdb");
    let bench_reg = SchemaRegistry::new(sample_schema_all_types()).expect("bench schema");
    let bench_consumer =
        DuckDbConsumer::create(bench_conn, "events", bench_reg).expect("bench table");
    let bench_plan = bench_consumer.registry().plan_for(1).expect("bench plan");

    let t_db = Instant::now();
    let mut bench_app = bench_consumer
        .connection()
        .appender("events")
        .expect("bench appender");
    for buf in &small_corpus {
        let msg = access_validated(buf).expect("e2e validated access");
        let iter = bench_plan
            .row_iter(msg.values.as_slice())
            .expect("row_iter");
        bench_app
            .append_row(appender_params_from_iter(iter))
            .expect("e2e append_row");
    }
    bench_app.flush().expect("e2e flush");
    let db_elapsed = t_db.elapsed();
    let db_ns_per_row = db_elapsed.as_secs_f64() * 1e9 / (SMALL_BENCH_ROWS as f64);
    let db_rows_per_sec = (SMALL_BENCH_ROWS as f64) / db_elapsed.as_secs_f64();
    let e2e_count: i64 = bench_consumer
        .connection()
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("e2e count");
    assert_eq!(e2e_count, SMALL_BENCH_ROWS as i64);
    println!(
        "  100,000 rows (rkyv::access + DuckDB Appender::append_row + flush, file-backed): {:.2} ms ({:.1} ns/row, {:.0} rows/sec)",
        db_elapsed.as_secs_f64() * 1e3,
        db_ns_per_row,
        db_rows_per_sec
    );
}
