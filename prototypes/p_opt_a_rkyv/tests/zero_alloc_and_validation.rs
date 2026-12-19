//! Integration test for Hypothesis 1, alignment invariants, bytecheck
//! corruption rejection, measured Rust-side heap allocations via a counting
//! global allocator, and validated vs. unchecked 100,000-row ns/row benchmarks.
//!
//! This file is its own test binary with a single `#[test]` entry point so no
//! sibling test threads can perturb the `#[global_allocator]` counter while a
//! measurement window is armed.

use crossbeam_channel::bounded;
use duckdb::types::{ToSqlOutput, ValueRef};
use duckdb::{Connection, ToSql, appender_params_from_iter};
use p_opt_a_rkyv::consumer::{DuckDbConsumer, append_archived_row};
use p_opt_a_rkyv::schema::{ColumnDef, SchemaDef, SchemaRegistry};
use p_opt_a_rkyv::wire::{
    ArchivedWireMessage, ArchivedWireValue, BorrowedField, WireMessage, WireValue, access_trusted,
    access_validated, archived_value_to_ref, encode_message,
};
use rkyv::util::AlignedVec;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::mem::align_of;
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

#[test]
fn test_zero_allocation_archived_read_and_validation() {
    println!("=== 1. CountingAlloc Positive & Negative Controls ===");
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

    let producer = std::thread::spawn(move || {
        let buf = encode_message(&sample_msg).expect("encode sample message");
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

    // Check routing_meta borrowed &str pointers lie inside [recv_ptr, recv_end].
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

    // Check Str and Bytes values (both directly and through ValueRef) lie inside [recv_ptr, recv_end].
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
        "\n=== 3. Corruption & Truncation Rejection by rkyv::access (No access_unchecked) ==="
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

    check_rejected("empty slice", &[]);
    check_rejected("1-byte slice", &recv_buf[..1]);
    check_rejected("half-truncated slice", &recv_buf[..recv_buf.len() / 2]);
    check_rejected("len-1 truncated slice", &recv_buf[..recv_buf.len() - 1]);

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

    // Corrupted root Vec relative pointer / length at the tail of the archive.
    let mut bad_root = AlignedVec::<16>::new();
    bad_root.extend_from_slice(&recv_buf);
    let root_start = bad_root.len() - std::mem::size_of::<ArchivedWireMessage>();
    for byte in &mut bad_root[root_start..] {
        *byte ^= 0xFF;
    }
    check_rejected("corrupted root ArchivedWireMessage", &bad_root);

    // Corrupted ArchivedWireValue enum tag (discriminant) inside the values slice.
    let values_slice_ptr = archived.values.as_slice().as_ptr() as usize;
    let values_offset = values_slice_ptr - recv_ptr;
    let mut bad_tag = AlignedVec::<16>::new();
    bad_tag.extend_from_slice(&recv_buf);
    bad_tag[values_offset] = 0xFE;
    check_rejected("corrupted ArchivedWireValue enum discriminant", &bad_tag);

    println!("\n=== 4. Measured Consumer-Side Rust Heap Allocations Per Row ===");
    const ALLOC_ROWS: usize = 1_000;
    const WARMUP_ROWS: usize = 16;

    // Pre-encode all messages on a producer thread and send them through the channel,
    // then join the producer so ZERO producer allocations occur during the consumer windows.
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
    // Pre-reserve a holding Vec so receiving from `alloc_rx` during Window A does not
    // grow the Vec or drop `AlignedVec` inside the counting window.
    let mut test_bufs = Vec::with_capacity(ALLOC_ROWS);

    let registry = SchemaRegistry::new(sample_schema_all_types()).expect("init schema registry");
    let tmp_dir = TempDir::new().expect("temp dir");
    let db_path = tmp_dir.path().join("alloc_measure.duckdb");
    let conn = Connection::open(&db_path).expect("open temp duckdb");
    let consumer = DuckDbConsumer::create(conn, "events", registry).expect("create consumer table");
    let plan = consumer.registry().plan_for(1).expect("plan for schema 1");

    // Window A: crossbeam rx.recv() + rkyv::access + SchemaPlan::row_iter + ToSql::to_sql() (NO DuckDB call).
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
        "  Window A (rx.recv + rkyv::access + SchemaPlan::row_iter + BorrowedField::to_sql, {ALLOC_ROWS} rows): alloc_calls={}, alloc_bytes={}, realloc_calls={}, dealloc_calls={}",
        snap_a.alloc_calls, snap_a.alloc_bytes, snap_a.realloc_calls, snap_a.dealloc_calls
    );
    assert_eq!(
        snap_a.total_alloc_ops(),
        0,
        "expected strictly 0 Rust heap allocations in rx.recv + rkyv::access + row_iter + ToSql path, got {snap_a:?}"
    );

    // Window B: Trusted access_unchecked + SchemaPlan::row_iter + ToSql::to_sql() (NO DuckDB call).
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
        "  Window B (rkyv::access_unchecked + SchemaPlan::row_iter + BorrowedField::to_sql, {ALLOC_ROWS} rows): alloc_calls={}, alloc_bytes={}, realloc_calls={}, dealloc_calls={}",
        snap_b.alloc_calls, snap_b.alloc_bytes, snap_b.realloc_calls, snap_b.dealloc_calls
    );
    assert_eq!(
        snap_b.total_alloc_ops(),
        0,
        "expected strictly 0 Rust heap allocations in access_unchecked + row_iter + ToSql path, got {snap_b:?}"
    );

    println!(
        "  type sizes for Window C accounting: size_of::<BorrowedField>()={}, size_of::<ToSqlOutput>()={}",
        std::mem::size_of::<BorrowedField<'_>>(),
        std::mem::size_of::<ToSqlOutput<'_>>()
    );

    // Window C1: Full consumer per-row path INCLUDING duckdb::Appender::append_row(appender_params_from_iter(...)).
    // Warm up the Appender first so one-time initialization is outside the window.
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

    let c1_ops_per_row = (snap_c1.total_alloc_ops() as f64) / (ALLOC_ROWS as f64);
    let c1_alloc_bytes_per_row = (snap_c1.alloc_bytes as f64) / (ALLOC_ROWS as f64);
    let c1_realloc_bytes_per_row = (snap_c1.realloc_bytes as f64) / (ALLOC_ROWS as f64);
    println!(
        "  Window C1 (full rkyv::access -> duckdb::Appender::append_row(appender_params_from_iter), {ALLOC_ROWS} rows):"
    );
    println!(
        "    Rust GlobalAlloc only (bundled DuckDB C++ malloc/new is NOT visible to Rust GlobalAlloc):"
    );
    println!(
        "    alloc_calls={}, realloc_calls={} ({:.2} ops/row), alloc_bytes={} ({:.1} B/row), realloc_bytes={} ({:.1} B/row), dealloc_calls={}",
        snap_c1.alloc_calls,
        snap_c1.realloc_calls,
        c1_ops_per_row,
        snap_c1.alloc_bytes,
        c1_alloc_bytes_per_row,
        snap_c1.realloc_bytes,
        c1_realloc_bytes_per_row,
        snap_c1.dealloc_calls
    );

    // Window C2: Control comparison passing a fixed stack array `[BorrowedField; 7]` to `append_row`,
    // proving the Rust heap allocations originate inside `duckdb::Appender::append_parameter_row`,
    // not in `appender_params_from_iter`.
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

    let c2_ops_per_row = (snap_c2.total_alloc_ops() as f64) / (ALLOC_ROWS as f64);
    let c2_alloc_bytes_per_row = (snap_c2.alloc_bytes as f64) / (ALLOC_ROWS as f64);
    let c2_realloc_bytes_per_row = (snap_c2.realloc_bytes as f64) / (ALLOC_ROWS as f64);
    println!(
        "  Window C2 (comparison: rkyv::access -> duckdb::Appender::append_row([BorrowedField; 7]), {ALLOC_ROWS} rows):"
    );
    println!(
        "    Rust GlobalAlloc only: alloc_calls={}, realloc_calls={} ({:.2} ops/row), alloc_bytes={} ({:.1} B/row), realloc_bytes={} ({:.1} B/row), dealloc_calls={}",
        snap_c2.alloc_calls,
        snap_c2.realloc_calls,
        c2_ops_per_row,
        snap_c2.alloc_bytes,
        c2_alloc_bytes_per_row,
        snap_c2.realloc_bytes,
        c2_realloc_bytes_per_row,
        snap_c2.dealloc_calls
    );

    // Confirm rows actually landed in DuckDB.
    let db_count: i64 = consumer
        .connection()
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("query count");
    assert_eq!(db_count, (2 * (ALLOC_ROWS + WARMUP_ROWS)) as i64);

    println!("\n=== 5. 100,000-Row Benchmark: rkyv::access vs. rkyv::access_unchecked ===");
    const BENCH_ROWS: usize = 100_000;
    const WARMUP_RUNS: usize = 2;
    const MEASURED_RUNS: usize = 9;

    let bench_bufs: Vec<AlignedVec> = (0..BENCH_ROWS)
        .map(|i| encode_message(&make_sample_message(i as i64)).expect("encode bench row"))
        .collect();
    let total_payload_bytes: usize = bench_bufs.iter().map(|b| b.len()).sum();
    let avg_row_bytes = (total_payload_bytes as f64) / (BENCH_ROWS as f64);
    println!(
        "  corpus: {BENCH_ROWS} distinct AlignedVec messages, total={total_payload_bytes} B (avg {avg_row_bytes:.1} B/row)"
    );

    let mut validated_runs = Vec::with_capacity(MEASURED_RUNS);
    let mut unchecked_runs = Vec::with_capacity(MEASURED_RUNS);
    let mut last_val_checksum = 0_u64;
    let mut last_unc_checksum = 0_u64;

    for run in 0..(WARMUP_RUNS + MEASURED_RUNS) {
        let t0 = Instant::now();
        let mut sum_val: u64 = 0;
        for buf in &bench_bufs {
            let msg = access_validated(black_box(buf.as_slice())).expect("bench validated access");
            sum_val = sum_val.wrapping_add(read_all_fields_black_box(msg));
        }
        let elapsed_val = t0.elapsed();
        black_box(sum_val);

        let t1 = Instant::now();
        let mut sum_unc: u64 = 0;
        for buf in &bench_bufs {
            // SAFETY: Every buffer in `bench_bufs` was produced by `encode_message` into `AlignedVec`.
            let msg = unsafe { access_trusted(black_box(buf.as_slice())) };
            sum_unc = sum_unc.wrapping_add(read_all_fields_black_box(msg));
        }
        let elapsed_unc = t1.elapsed();
        black_box(sum_unc);

        assert_eq!(
            sum_val, sum_unc,
            "validated and unchecked reads produced different field checksums"
        );
        last_val_checksum = sum_val;
        last_unc_checksum = sum_unc;

        if run >= WARMUP_RUNS {
            validated_runs.push(elapsed_val.as_secs_f64() * 1e9 / (BENCH_ROWS as f64));
            unchecked_runs.push(elapsed_unc.as_secs_f64() * 1e9 / (BENCH_ROWS as f64));
        }
    }
    assert_eq!(last_val_checksum, last_unc_checksum);

    let (v_min, v_med, v_mean, v_max, v_sd) = summarize_ns_per_row(&validated_runs);
    let (u_min, u_med, u_mean, u_max, u_sd) = summarize_ns_per_row(&unchecked_runs);
    println!(
        "  rkyv::access (validated, {MEASURED_RUNS} runs x {BENCH_ROWS} rows): min={v_min:.2}, median={v_med:.2}, mean={v_mean:.2}, max={v_max:.2}, stddev={v_sd:.2} ns/row"
    );
    println!(
        "    per-run ns/row: {:?}",
        validated_runs
            .iter()
            .map(|x| format!("{x:.2}"))
            .collect::<Vec<_>>()
    );
    println!(
        "  rkyv::access_unchecked (trusted, {MEASURED_RUNS} runs x {BENCH_ROWS} rows): min={u_min:.2}, median={u_med:.2}, mean={u_mean:.2}, max={u_max:.2}, stddev={u_sd:.2} ns/row"
    );
    println!(
        "    per-run ns/row: {:?}",
        unchecked_runs
            .iter()
            .map(|x| format!("{x:.2}"))
            .collect::<Vec<_>>()
    );
    println!(
        "  validation overhead (median delta): +{:.2} ns/row ({:.2}x)",
        v_med - u_med,
        v_med / u_med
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
    for buf in &bench_bufs {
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
    let db_ns_per_row = db_elapsed.as_secs_f64() * 1e9 / (BENCH_ROWS as f64);
    let db_rows_per_sec = (BENCH_ROWS as f64) / db_elapsed.as_secs_f64();
    let e2e_count: i64 = bench_consumer
        .connection()
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("e2e count");
    assert_eq!(e2e_count, BENCH_ROWS as i64);
    println!(
        "  100,000 rows (rkyv::access + DuckDB Appender::append_row + flush, file-backed): {:.2} ms ({:.1} ns/row, {:.0} rows/sec)",
        db_elapsed.as_secs_f64() * 1e3,
        db_ns_per_row,
        db_rows_per_sec
    );
}
