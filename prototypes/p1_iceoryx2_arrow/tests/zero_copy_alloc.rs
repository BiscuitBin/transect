//! Integration test proving zero read-side payload heap allocation during `decode_envelope`
//! using a test-only counting `#[global_allocator]` on a >1 MiB `RecordBatch`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use arrow_array::{Array, Float64Array, Int64Array, RecordBatch, StringArray};
use arrow_schema::{DataType, Field, Schema};
use iceoryx2::prelude::*;
use p1_iceoryx2_arrow::{
    ARROW_ALIGNMENT, EnvelopeHeader, decode_envelope, measure_arrow_ipc_len, publish_envelope,
    unique_service_name,
};

struct CountingAllocator;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOC: CountingAllocator = CountingAllocator;

// Test-only `unsafe impl GlobalAlloc` delegating to `std::alloc::System` while recording
// heap allocation counts and bytes whenever `COUNTING` is enabled.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            REALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[derive(Debug, Clone, Copy)]
struct AllocSnapshot {
    alloc_calls: usize,
    alloc_bytes: usize,
    realloc_calls: usize,
    realloc_bytes: usize,
}

impl AllocSnapshot {
    fn total_bytes(self) -> usize {
        self.alloc_bytes + self.realloc_bytes
    }
}

fn measure_allocations<R>(f: impl FnOnce() -> R) -> (R, AllocSnapshot) {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_BYTES.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    let out = f();
    COUNTING.store(false, Ordering::SeqCst);
    let snap = AllocSnapshot {
        alloc_calls: ALLOC_CALLS.load(Ordering::SeqCst),
        alloc_bytes: ALLOC_BYTES.load(Ordering::SeqCst),
        realloc_calls: REALLOC_CALLS.load(Ordering::SeqCst),
        realloc_bytes: REALLOC_BYTES.load(Ordering::SeqCst),
    };
    (out, snap)
}

#[test]
fn test_decode_one_mib_batch_allocates_no_payload_copy() {
    // Sanity-check that the counting allocator genuinely observes heap allocations.
    let (_buf, control_snap) =
        measure_allocations(|| black_box(Vec::<u8>::with_capacity(128 * 1024)));
    assert!(
        control_snap.total_bytes() >= 128 * 1024,
        "counting allocator control failed: expected >= 131072 bytes, observed {control_snap:?}"
    );

    // Construct a ~1.2 MiB RecordBatch (Int64 + Float64 + Utf8).
    let rows = 32_768usize;
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("score", DataType::Float64, false),
        Field::new("label", DataType::Utf8, false),
    ]));
    let ids: Int64Array = (0..rows as i64).collect();
    let scores: Float64Array = (0..rows).map(|i| i as f64 * 0.25).collect();
    let labels: StringArray = (0..rows)
        .map(|i| Some(format!("zero-copy-row-{i:06}")))
        .collect();
    let batch = RecordBatch::try_new(
        schema,
        vec![Arc::new(ids), Arc::new(scores), Arc::new(labels)],
    )
    .expect("1 MiB RecordBatch must be valid");

    let metadata = br#"{"id":123456}"#;
    assert_eq!(metadata.len(), 13);
    let arrow_ipc_len = measure_arrow_ipc_len(&batch).expect("measure Arrow IPC length");
    assert!(
        arrow_ipc_len >= 1_000_000,
        "expected >= 1 MB Arrow IPC payload, got {arrow_ipc_len} bytes"
    );

    let config = Config::default();
    let node = NodeBuilder::new()
        .config(&config)
        .signal_handling_mode(SignalHandlingMode::Disabled)
        .create::<ipc_threadsafe::Service>()
        .expect("create node");

    let service = node
        .service_builder(&unique_service_name("one_mib_alloc"))
        .publish_subscribe::<[u8]>()
        .user_header::<EnvelopeHeader>()
        .max_publishers(1)
        .max_subscribers(1)
        .subscriber_max_borrowed_samples(2)
        .subscriber_max_buffer_size(2)
        .enable_safe_overflow(false)
        .create()
        .expect("create service");

    let publisher = service
        .publisher_builder()
        .initial_max_slice_len(metadata.len() + (ARROW_ALIGNMENT - 1) + arrow_ipc_len)
        .allocation_strategy(AllocationStrategy::Static)
        .create()
        .expect("create publisher");
    let subscriber = service
        .subscriber_builder()
        .create()
        .expect("create subscriber");

    let rep = publish_envelope(&publisher, 42, 1, metadata, &batch).expect("publish 1 MiB batch");
    assert_eq!(rep.recipients, 1);

    let sample = subscriber
        .receive()
        .expect("receive call must succeed")
        .expect("1 MiB sample must be available");

    // Measure ONLY `decode_envelope(sample)` heap allocations.
    let (decoded_res, decode_snap) = measure_allocations(|| decode_envelope(sample));
    let received = decoded_res.expect("decode_envelope must succeed");

    // Only tiny metadata/control-structure allocations (Schema, Vec<ArrayRef>, SampleOwner box,
    // Bytes/Buffer wrappers) should occur — orders of magnitude below the >1 MiB Arrow payload.
    const MAX_ALLOWED_DECODE_ALLOC_BYTES: usize = 64 * 1024;
    assert!(
        decode_snap.total_bytes() < MAX_ALLOWED_DECODE_ALLOC_BYTES,
        "decode_envelope allocated {} bytes for a {arrow_ipc_len}-byte payload (limit {MAX_ALLOWED_DECODE_ALLOC_BYTES} bytes): {decode_snap:?}",
        decode_snap.total_bytes()
    );

    // Verify full data equality, metadata, and 64-byte-aligned SHM buffer aliasing.
    assert_eq!(received.metadata.as_ref(), metadata);
    assert_eq!(received.batch, batch);
    assert_eq!(
        (received.shm_start + received.header.arrow_offset as usize) % ARROW_ALIGNMENT,
        0
    );
    for (col_idx, col) in received.batch.columns().iter().enumerate() {
        for (buf_idx, buf) in col.to_data().buffers().iter().enumerate() {
            let ptr = buf.as_ptr() as usize;
            assert!(
                received.shm_start <= ptr && ptr < received.shm_end,
                "col {col_idx} buf {buf_idx} ptr {ptr:#x} outside SHM [{:#x}, {:#x})",
                received.shm_start,
                received.shm_end
            );
            assert_eq!(ptr % ARROW_ALIGNMENT, 0);
        }
    }

    println!(
        "[test_decode_one_mib_batch_allocates_no_payload_copy] profile={} rows={rows} arrow_ipc_bytes={arrow_ipc_len} decode_alloc_calls={} decode_alloc_bytes={} decode_realloc_calls={} decode_realloc_bytes={} decode_total_bytes={} (control_128k_bytes={})",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        decode_snap.alloc_calls,
        decode_snap.alloc_bytes,
        decode_snap.realloc_calls,
        decode_snap.realloc_bytes,
        decode_snap.total_bytes(),
        control_snap.total_bytes(),
    );
}
