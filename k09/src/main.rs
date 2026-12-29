use std::collections::HashSet;
use std::env;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use arrow_array::{Array, Float64Array, Int64Array, RecordBatch, StringArray};
use arrow_ipc::MetadataVersion;
use arrow_ipc::reader::StreamReader;
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_schema::{DataType, Field, Schema};
use iceoryx2::prelude::*;

mod alloc_counter {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub struct CountingAlloc;

    thread_local! {
        static ENABLED: Cell<bool> = const { Cell::new(false) };
    }

    static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
    static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
    static ALLOC_ZEROED_CALLS: AtomicUsize = AtomicUsize::new(0);
    static ALLOC_ZEROED_BYTES: AtomicUsize = AtomicUsize::new(0);
    static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
    static REALLOC_NEW_BYTES: AtomicUsize = AtomicUsize::new(0);
    static REALLOC_OLD_BYTES: AtomicUsize = AtomicUsize::new(0);
    static DEALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
    static DEALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, Clone, Copy)]
    pub struct AllocStats {
        pub alloc_calls: usize,
        pub alloc_bytes: usize,
        pub alloc_zeroed_calls: usize,
        pub alloc_zeroed_bytes: usize,
        pub realloc_calls: usize,
        pub realloc_new_bytes: usize,
        pub realloc_old_bytes: usize,
        pub dealloc_calls: usize,
        pub dealloc_bytes: usize,
    }

    impl AllocStats {
        pub fn total_alloc_calls(&self) -> usize {
            self.alloc_calls + self.alloc_zeroed_calls + self.realloc_calls
        }
        pub fn total_alloc_bytes(&self) -> usize {
            self.alloc_bytes + self.alloc_zeroed_bytes + self.realloc_new_bytes
        }
        pub fn net_live_bytes(&self) -> isize {
            let added = (self.alloc_bytes + self.alloc_zeroed_bytes + self.realloc_new_bytes) as isize;
            let freed = (self.dealloc_bytes + self.realloc_old_bytes) as isize;
            added - freed
        }
    }

    pub fn measure<T, F: FnOnce() -> T>(f: F) -> (T, AllocStats) {
        ALLOC_CALLS.store(0, Ordering::SeqCst);
        ALLOC_BYTES.store(0, Ordering::SeqCst);
        ALLOC_ZEROED_CALLS.store(0, Ordering::SeqCst);
        ALLOC_ZEROED_BYTES.store(0, Ordering::SeqCst);
        REALLOC_CALLS.store(0, Ordering::SeqCst);
        REALLOC_NEW_BYTES.store(0, Ordering::SeqCst);
        REALLOC_OLD_BYTES.store(0, Ordering::SeqCst);
        DEALLOC_CALLS.store(0, Ordering::SeqCst);
        DEALLOC_BYTES.store(0, Ordering::SeqCst);

        ENABLED.with(|e| e.set(true));
        let res = f();
        ENABLED.with(|e| e.set(false));

        let stats = AllocStats {
            alloc_calls: ALLOC_CALLS.load(Ordering::SeqCst),
            alloc_bytes: ALLOC_BYTES.load(Ordering::SeqCst),
            alloc_zeroed_calls: ALLOC_ZEROED_CALLS.load(Ordering::SeqCst),
            alloc_zeroed_bytes: ALLOC_ZEROED_BYTES.load(Ordering::SeqCst),
            realloc_calls: REALLOC_CALLS.load(Ordering::SeqCst),
            realloc_new_bytes: REALLOC_NEW_BYTES.load(Ordering::SeqCst),
            realloc_old_bytes: REALLOC_OLD_BYTES.load(Ordering::SeqCst),
            dealloc_calls: DEALLOC_CALLS.load(Ordering::SeqCst),
            dealloc_bytes: DEALLOC_BYTES.load(Ordering::SeqCst),
        };
        (res, stats)
    }

    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            let _ = ENABLED.try_with(|e| {
                if e.get() {
                    ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
                    ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
                }
            });
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            let _ = ENABLED.try_with(|e| {
                if e.get() {
                    DEALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
                    DEALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
                }
            });
            unsafe { System.dealloc(ptr, layout) };
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc_zeroed(layout) };
            let _ = ENABLED.try_with(|e| {
                if e.get() {
                    ALLOC_ZEROED_CALLS.fetch_add(1, Ordering::Relaxed);
                    ALLOC_ZEROED_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
                }
            });
            ptr
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
            let _ = ENABLED.try_with(|e| {
                if e.get() {
                    REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
                    REALLOC_OLD_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
                    REALLOC_NEW_BYTES.fetch_add(new_size, Ordering::Relaxed);
                }
            });
            new_ptr
        }
    }
}

#[global_allocator]
static GLOBAL: alloc_counter::CountingAlloc = alloc_counter::CountingAlloc;

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, ZeroCopySend)]
#[type_name("k09_UserHeader")]
pub struct UserHeader {
    pub magic: u32,
    pub stream_offset: u32,
    pub stream_len: u32,
    pub seq: u32,
}

#[forbid(unsafe_code)]
mod safe_decode {
    use arrow_array::RecordBatch;
    use arrow_buffer::Buffer;
    use arrow_ipc::reader::StreamDecoder;
    use bytes::Bytes;
    use iceoryx2::prelude::*;
    use iceoryx2::sample::Sample;

    use crate::UserHeader;

    struct SampleOwner(Sample<ipc_threadsafe::Service, [u8], UserHeader>);

    impl AsRef<[u8]> for SampleOwner {
        fn as_ref(&self) -> &[u8] {
            self.0.payload()
        }
    }

    pub fn decode_sample_zero_unsafe(
        sample: Sample<ipc_threadsafe::Service, [u8], UserHeader>,
        stream_start: usize,
        stream_len: usize,
    ) -> Result<RecordBatch, arrow_schema::ArrowError> {
        let bytes = Bytes::from_owner(SampleOwner(sample));
        let ipc_bytes = bytes.slice(stream_start..stream_start + stream_len);
        let mut buf = Buffer::from(ipc_bytes);
        let mut decoder = StreamDecoder::new().with_require_alignment(true);
        let batch = decoder
            .decode(&mut buf)?
            .expect("expected one RecordBatch in IPC stream");
        let next = decoder.decode(&mut buf)?;
        assert!(next.is_none(), "expected EOS after single RecordBatch");
        decoder.finish()?;
        Ok(batch)
    }

    pub fn decode_sample_with_existing_decoder(
        sample: Sample<ipc_threadsafe::Service, [u8], UserHeader>,
        stream_start: usize,
        stream_len: usize,
        decoder: &mut StreamDecoder,
    ) -> Result<RecordBatch, arrow_schema::ArrowError> {
        let bytes = Bytes::from_owner(SampleOwner(sample));
        let ipc_bytes = bytes.slice(stream_start..stream_start + stream_len);
        let mut buf = Buffer::from(ipc_bytes);
        let batch = decoder
            .decode(&mut buf)?
            .expect("expected one RecordBatch in IPC stream");
        let next = decoder.decode(&mut buf)?;
        assert!(next.is_none(), "expected EOS after single RecordBatch");
        Ok(batch)
    }
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_config(tmp_dir: &std::path::Path) -> Config {
    let mut cfg = Config::default();
    let s = tmp_dir.to_str().expect("utf8 temp dir");
    let p = Path::new(s.as_bytes()).expect("iox2 Path");
    cfg.global.set_root_path(&p);
    cfg
}

fn build_batch() -> RecordBatch {
    const ROWS: usize = 32_768;
    let schema = Arc::new(Schema::new(vec![
        Field::new("i", DataType::Int64, false),
        Field::new("f", DataType::Float64, false),
        Field::new("s", DataType::Utf8, false),
    ]));
    let ints: Vec<i64> = (0..ROWS).map(|i| (i as i64) * 31 - 7).collect();
    let floats: Vec<f64> = (0..ROWS).map(|i| (i as f64) * 0.75 + 1.125).collect();
    let strings: Vec<String> = (0..ROWS).map(|i| format!("row_{i:016}")).collect();
    assert_eq!(strings[0].len(), 20);
    assert_eq!(strings[ROWS - 1].len(), 20);
    let str_refs: Vec<&str> = strings.iter().map(|s| s.as_str()).collect();
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(ints)),
            Arc::new(Float64Array::from(floats)),
            Arc::new(StringArray::from(str_refs)),
        ],
    )
    .expect("build batch")
}

fn encode_batch(batch: &RecordBatch) -> Vec<u8> {
    let mut out = Vec::new();
    let opts = IpcWriteOptions::try_new(64, false, MetadataVersion::V5).expect("ipc opts");
    let mut writer =
        StreamWriter::try_new_with_options(&mut out, batch.schema_ref(), opts).expect("writer");
    writer.write(batch).expect("write");
    writer.finish().expect("finish");
    out
}

fn verify_batch_equal(expected: &RecordBatch, actual: &RecordBatch) {
    assert_eq!(expected.num_rows(), actual.num_rows());
    assert_eq!(expected.num_columns(), actual.num_columns());
    assert_eq!(expected.schema(), actual.schema());

    let e0 = expected.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
    let a0 = actual.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
    assert_eq!(e0.values(), a0.values());

    let e1 = expected.column(1).as_any().downcast_ref::<Float64Array>().unwrap();
    let a1 = actual.column(1).as_any().downcast_ref::<Float64Array>().unwrap();
    assert_eq!(e1.values(), a1.values());

    let e2 = expected.column(2).as_any().downcast_ref::<StringArray>().unwrap();
    let a2 = actual.column(2).as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(e2.len(), a2.len());
    for i in 0..e2.len() {
        assert_eq!(e2.value(i), a2.value(i));
    }
}

fn write_payload_into_sample(
    mut sample: iceoryx2::sample_mut_uninit::SampleMutUninit<
        ipc_threadsafe::Service,
        [std::mem::MaybeUninit<u8>],
        UserHeader,
    >,
    ipc_bytes: &[u8],
    seq: u32,
    align_target: usize,
) -> (
    iceoryx2::sample_mut::SampleMut<ipc_threadsafe::Service, [u8], UserHeader>,
    usize,
    usize,
) {
    const META_LEN: usize = 13;
    let payload_addr = sample.payload_mut().as_ptr() as usize;
    let pad = if align_target == 0 {
        0
    } else {
        (align_target - ((payload_addr + META_LEN) % align_target)) % align_target
    };
    let stream_offset = META_LEN + pad;
    let total_len = stream_offset + ipc_bytes.len();
    assert!(
        total_len <= sample.payload_mut().len(),
        "payload slice too small: need {total_len}, have {}",
        sample.payload_mut().len()
    );

    let meta: [u8; META_LEN] = [
        b'K',
        b'0',
        b'9',
        1,
        (pad as u8),
        (stream_offset as u32).to_le_bytes()[0],
        (stream_offset as u32).to_le_bytes()[1],
        (stream_offset as u32).to_le_bytes()[2],
        (stream_offset as u32).to_le_bytes()[3],
        (ipc_bytes.len() as u32).to_le_bytes()[0],
        (ipc_bytes.len() as u32).to_le_bytes()[1],
        (ipc_bytes.len() as u32).to_le_bytes()[2],
        (ipc_bytes.len() as u32).to_le_bytes()[3],
    ];

    {
        let hdr = sample.user_header_mut();
        hdr.magic = 0x4B30_3901;
        hdr.stream_offset = stream_offset as u32;
        hdr.stream_len = ipc_bytes.len() as u32;
        hdr.seq = seq;
    }

    let initialized = sample.write_from_fn(|idx| {
        if idx < META_LEN {
            meta[idx]
        } else if idx < stream_offset {
            0u8
        } else if idx < total_len {
            ipc_bytes[idx - stream_offset]
        } else {
            0u8
        }
    });
    (initialized, pad, stream_offset)
}

fn inspect_buffers(
    label: &str,
    batch: &RecordBatch,
    sample_start: usize,
    sample_end: usize,
) -> (usize, usize) {
    let mut inside = 0usize;
    let mut total = 0usize;
    for (col_idx, col) in batch.columns().iter().enumerate() {
        let field = batch.schema_ref().field(col_idx);
        let data = col.to_data();
        if let Some(nulls) = data.nulls() {
            total += 1;
            let p = nulls.buffer().as_ptr() as usize;
            let len = nulls.buffer().len();
            let is_in = p >= sample_start && (p + len) <= sample_end;
            if is_in {
                inside += 1;
            }
            println!(
                "{label} col={col_idx}({}) buf=nulls ptr={p:#x} len={len} mod64={} mod8={} inside={is_in}",
                field.name(),
                p % 64,
                p % 8
            );
        }
        for (buf_idx, b) in data.buffers().iter().enumerate() {
            total += 1;
            let p = b.as_ptr() as usize;
            let len = b.len();
            let is_in = p >= sample_start && (p + len) <= sample_end;
            if is_in {
                inside += 1;
            }
            println!(
                "{label} col={col_idx}({}) buf={buf_idx} ptr={p:#x} len={len} mod64={} mod8={} offset_in_sample={} inside={is_in}",
                field.name(),
                p % 64,
                p % 8,
                if is_in {
                    (p - sample_start).to_string()
                } else {
                    "outside".to_string()
                }
            );
        }
    }
    (inside, total)
}

fn unique_service_name(tag: &str) -> ServiceName {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let s = format!("k09/{tag}/{}_{}", std::process::id(), ts);
    ServiceName::new(&s).expect("service name")
}

fn run_part_a(cfg: &Config, expected_batch: &RecordBatch, ipc_bytes: &[u8]) {
    println!("=== PART A: ALLOCATIONS & BUFFER LOCATIONS ===");
    println!(
        "BATCH_INFO rows={} cols={} ipc_stream_len={} expected_col_bytes={}",
        expected_batch.num_rows(),
        expected_batch.num_columns(),
        ipc_bytes.len(),
        32_768 * 8 + 32_768 * 8 + 32_769 * 4 + 32_768 * 20
    );

    // Control A1: Negative control (empty window -> 0 calls, 0 bytes)
    let (_, empty_stats) = alloc_counter::measure(|| {
        std::hint::black_box(42usize);
    });
    assert_eq!(empty_stats.total_alloc_calls(), 0);
    assert_eq!(empty_stats.total_alloc_bytes(), 0);
    println!(
        "CONTROL_A1_EMPTY calls={} bytes={} PASS",
        empty_stats.total_alloc_calls(),
        empty_stats.total_alloc_bytes()
    );

    // Control A2: Positive control (deliberate 1 MiB allocation)
    let (v, pos_stats) = alloc_counter::measure(|| {
        let mut v = Vec::<u8>::with_capacity(1_048_576);
        v.push(7);
        std::hint::black_box(v)
    });
    drop(v);
    assert!(pos_stats.total_alloc_calls() >= 1);
    assert!(pos_stats.total_alloc_bytes() >= 1_048_576);
    println!(
        "CONTROL_A2_DELIBERATE_1MIB calls={} bytes={} net_live={} PASS",
        pos_stats.total_alloc_calls(),
        pos_stats.total_alloc_bytes(),
        pos_stats.net_live_bytes()
    );

    let max_slice = 13 + 64 + ipc_bytes.len();
    let node = NodeBuilder::new()
        .config(cfg)
        .create::<ipc_threadsafe::Service>()
        .expect("node");
    let service = node
        .service_builder(&unique_service_name("part_a"))
        .publish_subscribe::<[u8]>()
        .user_header::<UserHeader>()
        .max_publishers(1)
        .max_subscribers(1)
        .history_size(0)
        .subscriber_max_buffer_size(8)
        .subscriber_max_borrowed_samples(8)
        .create()
        .expect("service");
    let publisher = service
        .publisher_builder()
        .initial_max_slice_len(max_slice)
        .allocation_strategy(AllocationStrategy::Static)
        .max_loaned_samples(1)
        .create()
        .expect("publisher");
    let subscriber = service.subscriber_builder().create().expect("subscriber");

    // Control A3: Copying decode positive control (StreamReader over sample slice)
    {
        let raw = publisher.loan_slice_uninit(max_slice).expect("loan");
        let (sent, _pad, stream_offset) = write_payload_into_sample(raw, ipc_bytes, 0, 64);
        sent.send().expect("send");
        let sample = subscriber.receive().expect("recv").expect("sample");
        let s_start = sample.payload().as_ptr() as usize;
        let s_end = s_start + sample.payload().len();
        let slice = &sample.payload()[stream_offset..stream_offset + ipc_bytes.len()];
        let (copied_batch, stats) = alloc_counter::measure(|| {
            let mut reader = StreamReader::try_new(Cursor::new(slice), None).unwrap();
            reader.next().unwrap().unwrap()
        });
        let (inside, total) = inspect_buffers("CONTROL_A3_COPY_BUF", &copied_batch, s_start, s_end);
        assert_eq!(inside, 0, "copying decode must place buffers outside sample");
        assert!(
            stats.total_alloc_bytes() >= ipc_bytes.len(),
            "copying decode must allocate >= stream len"
        );
        verify_batch_equal(expected_batch, &copied_batch);
        println!(
            "CONTROL_A3_COPY_DECODE calls={} bytes={} net_live={} stream_len={} inside={}/{} PASS",
            stats.total_alloc_calls(),
            stats.total_alloc_bytes(),
            stats.net_live_bytes(),
            ipc_bytes.len(),
            inside,
            total
        );
    }

    // Control A4: Misaligned offset (13 bytes, 0 padding -> odd address) must fail with_require_alignment(true)
    {
        let raw = publisher.loan_slice_uninit(max_slice).expect("loan");
        let (sent, pad, stream_offset) = write_payload_into_sample(raw, ipc_bytes, 99, 0);
        assert_eq!(pad, 0);
        assert_eq!(stream_offset, 13);
        sent.send().expect("send");
        let sample = subscriber.receive().expect("recv").expect("sample");
        let stream_addr = sample.payload().as_ptr() as usize + stream_offset;
        let res = safe_decode::decode_sample_zero_unsafe(sample, stream_offset, ipc_bytes.len());
        match res {
            Ok(_) => panic!("expected misalignment error at offset 13 (addr={stream_addr:#x})"),
            Err(e) => {
                println!(
                    "CONTROL_A4_MISALIGNED offset=13 stream_addr={stream_addr:#x} mod8={} err={:?} PASS",
                    stream_addr % 8,
                    e.to_string()
                );
            }
        }
    }

    // Part A main trials: 5 fresh samples decoded with zero unsafe of our own.
    for trial in 0..5u32 {
        let raw = publisher.loan_slice_uninit(max_slice).expect("loan");
        let (sent, pad, stream_offset) = write_payload_into_sample(raw, ipc_bytes, trial + 1, 64);
        sent.send().expect("send");
        let sample = subscriber.receive().expect("recv").expect("sample");
        let s_start = sample.payload().as_ptr() as usize;
        let s_len = sample.payload().len();
        let s_end = s_start + s_len;
        let stream_addr = s_start + stream_offset;

        let (batch_res, stats) = alloc_counter::measure(|| {
            safe_decode::decode_sample_zero_unsafe(sample, stream_offset, ipc_bytes.len())
        });
        let batch = batch_res.expect("zero-unsafe decode");
        let (inside, total) = inspect_buffers(&format!("PART_A_TRIAL_{trial}_BUF"), &batch, s_start, s_end);
        verify_batch_equal(expected_batch, &batch);
        println!(
            "PART_A trial={trial} sample_start={s_start:#x} sample_mod64={} pad={pad} stream_offset={stream_offset} stream_addr={stream_addr:#x} stream_mod64={} stream_len={} total_alloc_calls={} alloc_calls={} alloc_zeroed_calls={} realloc_calls={} total_alloc_bytes={} alloc_bytes={} alloc_zeroed_bytes={} realloc_new_bytes={} dealloc_calls={} dealloc_bytes={} net_live_bytes={} buffers_inside={inside}/{total} ratio_pct={:.4}",
            s_start % 64,
            stream_addr % 64,
            ipc_bytes.len(),
            stats.total_alloc_calls(),
            stats.alloc_calls,
            stats.alloc_zeroed_calls,
            stats.realloc_calls,
            stats.total_alloc_bytes(),
            stats.alloc_bytes,
            stats.alloc_zeroed_bytes,
            stats.realloc_new_bytes,
            stats.dealloc_calls,
            stats.dealloc_bytes,
            stats.net_live_bytes(),
            (stats.total_alloc_bytes() as f64) * 100.0 / (ipc_bytes.len() as f64)
        );
        drop(batch);
    }

    // Doubt check A5: Test minimum 8-byte alignment padding (instead of 64-byte) and reused StreamDecoder.
    {
        let raw = publisher.loan_slice_uninit(max_slice).expect("loan");
        let (sent, pad, stream_offset) = write_payload_into_sample(raw, ipc_bytes, 100, 8);
        sent.send().expect("send");
        let sample = subscriber.receive().expect("recv").expect("sample");
        let s_start = sample.payload().as_ptr() as usize;
        let s_end = s_start + sample.payload().len();
        let stream_addr = s_start + stream_offset;
        let (batch_res, stats) = alloc_counter::measure(|| {
            safe_decode::decode_sample_zero_unsafe(sample, stream_offset, ipc_bytes.len())
        });
        let batch = batch_res.expect("8-byte aligned decode");
        let (inside, total) = inspect_buffers("DOUBT_A5_ALIGN8_BUF", &batch, s_start, s_end);
        verify_batch_equal(expected_batch, &batch);
        println!(
            "DOUBT_A5_ALIGN8 pad={pad} stream_offset={stream_offset} stream_mod64={} stream_mod8={} calls={} bytes={} net_live={} inside={inside}/{total}",
            stream_addr % 64,
            stream_addr % 8,
            stats.total_alloc_calls(),
            stats.total_alloc_bytes(),
            stats.net_live_bytes()
        );
    }

    // Doubt check A6: Reused StreamDecoder across a fresh sample vs fresh StreamDecoder
    {
        let mut decoder = arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true);
        let raw = publisher.loan_slice_uninit(max_slice).expect("loan");
        let (sent, _pad, stream_offset) = write_payload_into_sample(raw, ipc_bytes, 101, 64);
        sent.send().expect("send");
        let sample = subscriber.receive().expect("recv").expect("sample");
        let (batch_res, stats) = alloc_counter::measure(|| {
            safe_decode::decode_sample_with_existing_decoder(
                sample,
                stream_offset,
                ipc_bytes.len(),
                &mut decoder,
            )
        });
        let batch = batch_res.expect("existing decoder");
        verify_batch_equal(expected_batch, &batch);
        println!(
            "DOUBT_A6_PREBUILT_DECODER calls={} bytes={} net_live={}",
            stats.total_alloc_calls(),
            stats.total_alloc_bytes(),
            stats.net_live_bytes()
        );
    }
}

fn run_part_b_case(
    cfg: &Config,
    label: &str,
    max_slice_len: usize,
    payload_alignment: Option<usize>,
    num_slots: usize,
    service_instance: usize,
) {
    let node = NodeBuilder::new()
        .config(cfg)
        .create::<ipc_threadsafe::Service>()
        .expect("node");
    let mut svc_builder = node
        .service_builder(&unique_service_name(&format!("part_b_{label}_{service_instance}")))
        .publish_subscribe::<[u8]>()
        .user_header::<UserHeader>()
        .max_publishers(1)
        .max_subscribers(1)
        .history_size(0)
        .subscriber_max_buffer_size(num_slots)
        .subscriber_max_borrowed_samples(num_slots);
    if let Some(a) = payload_alignment {
        svc_builder = svc_builder.payload_alignment(Alignment::new(a).unwrap());
    }
    let service = svc_builder.create().expect("service");
    let publisher = service
        .publisher_builder()
        .initial_max_slice_len(max_slice_len)
        .allocation_strategy(AllocationStrategy::Static)
        .max_loaned_samples(1)
        .create()
        .expect("publisher");
    let subscriber = service.subscriber_builder().create().expect("subscriber");

    let mut held = Vec::with_capacity(num_slots);
    let mut addrs = Vec::with_capacity(num_slots);
    let mut remainders = Vec::with_capacity(num_slots);

    for slot in 0..num_slots {
        let mut s = publisher.loan_slice_uninit(max_slice_len).expect("loan");
        s.user_header_mut().seq = slot as u32;
        let initialized = s.write_from_fn(|i| (i & 0xff) as u8);
        initialized.send().expect("send");
        let rec = subscriber.receive().expect("recv").expect("sample");
        let addr = rec.payload().as_ptr() as usize;
        let rem64 = addr % 64;
        let rem8 = addr % 8;
        addrs.push(addr);
        remainders.push(rem64);
        println!(
            "PART_B case={label} inst={service_instance} max_payload={max_slice_len} align_opt={:?} slot={slot} addr={addr:#x} mod64={rem64} mod8={rem8}",
            payload_alignment
        );
        held.push(rec);
    }

    let unique: HashSet<usize> = addrs.iter().copied().collect();
    assert_eq!(
        unique.len(),
        num_slots,
        "expected {num_slots} distinct slots, got {}",
        unique.len()
    );
    let mut sorted = addrs.clone();
    sorted.sort_unstable();
    let diffs: Vec<usize> = sorted.windows(2).map(|w| w[1] - w[0]).collect();
    let unique_rems: Vec<usize> = {
        let mut u: Vec<usize> = remainders.clone();
        u.sort_unstable();
        u.dedup();
        u
    };
    println!(
        "PART_B_SUMMARY case={label} inst={service_instance} max_payload={max_slice_len} align_opt={:?} distinct_slots={}/{} remainders_mod64={:?} unique_mod64={:?} sorted_slot_strides={:?}",
        payload_alignment,
        unique.len(),
        num_slots,
        remainders,
        unique_rems,
        diffs
    );
    drop(held);
}

fn run_part_b(cfg: &Config, ipc_bytes: &[u8]) {
    println!("=== PART B: SLOT PAYLOAD ADDRESSES MOD 64 ===");
    let batch_needed = 13 + 64 + ipc_bytes.len();
    let batch_2mib = 2 * 1024 * 1024;
    for inst in 0..2 {
        run_part_b_case(cfg, "max_4096_default", 4_096, None, 16, inst);
        run_part_b_case(cfg, "max_batch_exact_default", batch_needed, None, 16, inst);
        run_part_b_case(cfg, "max_2mib_default", batch_2mib, None, 16, inst);
    }
    // Follow-up check: explicit payload_alignment(64) on [u8] aligns each u8 element to 64 bytes
    // (64x stride), so test small slice lengths to verify without allocating >1 GiB of SHM.
    run_part_b_case(cfg, "max_4096_align64", 4_096, Some(64), 16, 0);
    run_part_b_case(cfg, "max_128_align64", 128, Some(64), 16, 0);
}

fn run_part_c_single(
    cfg: &Config,
    expected_batch: &RecordBatch,
    ipc_bytes: &[u8],
    run_idx: usize,
    mode: &str,
    alloc_strategy: AllocationStrategy,
) {
    let max_slice = 13 + 64 + ipc_bytes.len();
    let pool_override = 3usize;
    let history_size = 0usize;
    let sub_buf = 2usize;
    let sub_borrowed = 4usize;
    let max_loaned = 1usize;

    let node = NodeBuilder::new()
        .config(cfg)
        .create::<ipc_threadsafe::Service>()
        .expect("node");
    let service = node
        .service_builder(&unique_service_name(&format!("part_c_{mode}_{run_idx}")))
        .publish_subscribe::<[u8]>()
        .user_header::<UserHeader>()
        .max_publishers(1)
        .max_subscribers(1)
        .history_size(history_size)
        .subscriber_max_buffer_size(sub_buf)
        .subscriber_max_borrowed_samples(sub_borrowed)
        .enable_safe_overflow(false)
        .create()
        .expect("service");

    let worst_case_ptr = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wc_clone = worst_case_ptr.clone();
    let publisher = service
        .publisher_builder()
        .initial_max_slice_len(max_slice)
        .allocation_strategy(alloc_strategy)
        .max_loaned_samples(max_loaned)
        .override_sample_preallocation(move |worst| {
            wc_clone.store(worst, std::sync::atomic::Ordering::SeqCst);
            pool_override
        })
        .create()
        .expect("publisher");
    let worst_case_seen = worst_case_ptr.load(std::sync::atomic::Ordering::SeqCst);
    let subscriber = service.subscriber_builder().create().expect("subscriber");

    println!(
        "PART_C_CONFIG mode={mode} run={run_idx} pool_override={pool_override} worst_case_pool={worst_case_seen} history_size={history_size} sub_max_buffer={sub_buf} sub_max_borrowed={sub_borrowed} pub_max_loaned={max_loaned} safe_overflow=false allocation_strategy={alloc_strategy:?} max_slice={max_slice}"
    );

    if mode == "control_raw_samples" {
        let mut held_samples = Vec::new();
        let mut step = 0usize;
        let fail_err = loop {
            match publisher.loan_slice_uninit(max_slice) {
                Ok(raw) => {
                    let (sent, _, _) = write_payload_into_sample(raw, ipc_bytes, step as u32, 64);
                    sent.send().expect("send");
                    let s = subscriber.receive().expect("recv").expect("sample");
                    held_samples.push(s);
                    step += 1;
                    assert!(step <= 10, "pool never exhausted");
                }
                Err(e) => break e,
            }
        };
        println!(
            "PART_C_CONTROL_RAW run={run_idx} held_before_fail={} loan_err_debug={fail_err:?} loan_err_display=\"{fail_err}\"",
            held_samples.len()
        );
        drop(held_samples.remove(0));
        let next_res = publisher.loan_slice_uninit(max_slice);
        println!(
            "PART_C_CONTROL_RAW_AFTER_DROP run={run_idx} next_loan_ok={} err={:?}",
            next_res.is_ok(),
            next_res.as_ref().err()
        );
        assert!(next_res.is_ok(), "raw control must succeed after dropping 1 sample");
        drop(next_res);
        drop(held_samples);
        return;
    }

    let mut held_batches: Vec<RecordBatch> = Vec::new();
    let mut step = 0usize;
    let fail_err = loop {
        match publisher.loan_slice_uninit(max_slice) {
            Ok(raw) => {
                let (sent, _, stream_offset) =
                    write_payload_into_sample(raw, ipc_bytes, step as u32, 64);
                sent.send().expect("send");
                let sample = match subscriber.receive() {
                    Ok(Some(s)) => s,
                    Ok(None) => panic!("expected sample after send"),
                    Err(recv_err) => {
                        println!(
                            "PART_C_SUBSCRIBER_LIMIT mode={mode} run={run_idx} loans_succeeded={} held_batches={} recv_err_debug={recv_err:?} recv_err_display=\"{recv_err}\"",
                            step + 1,
                            held_batches.len()
                        );
                        drop(held_batches);
                        return;
                    }
                };
                let batch = safe_decode::decode_sample_zero_unsafe(
                    sample,
                    stream_offset,
                    ipc_bytes.len(),
                )
                .expect("decode");
                held_batches.push(batch);
                step += 1;
                assert!(step <= 10, "pool never exhausted");
            }
            Err(e) => break e,
        }
    };
    println!(
        "PART_C_EXHAUST mode={mode} run={run_idx} held_batches={} loan_err_debug={fail_err:?} loan_err_display=\"{fail_err}\"",
        held_batches.len()
    );

    // Control C2: hold an extra clone of batch 0 while dropping held_batches[0] -> loan MUST still fail!
    let extra_clone = held_batches[0].clone();
    let removed = held_batches.remove(0);
    drop(removed);
    let while_clone_alive = publisher.loan_slice_uninit(max_slice);
    println!(
        "PART_C_CLONE_CONTROL mode={mode} run={run_idx} loan_while_clone_held_ok={} err={:?}",
        while_clone_alive.is_ok(),
        while_clone_alive.as_ref().err()
    );
    assert!(
        while_clone_alive.is_err(),
        "loan must still fail while cloned RecordBatch keeps Buffer/Sample alive"
    );

    // Now drop the last reference to that batch's sample!
    drop(extra_clone);

    let after_drop = publisher.loan_slice_uninit(max_slice);
    match after_drop {
        Ok(raw) => {
            let (sent, _, stream_offset) =
                write_payload_into_sample(raw, ipc_bytes, 999, 64);
            sent.send().expect("send after recovery");
            let sample = subscriber.receive().expect("recv after recovery").expect("sample");
            let reused_batch = safe_decode::decode_sample_zero_unsafe(
                sample,
                stream_offset,
                ipc_bytes.len(),
            )
            .expect("decode after recovery");
            verify_batch_equal(expected_batch, &reused_batch);
            println!(
                "PART_C_RECOVERY mode={mode} run={run_idx} next_loan_ok=true end_to_end_reused_verified=true"
            );
            drop(reused_batch);
        }
        Err(e) => {
            println!(
                "PART_C_RECOVERY mode={mode} run={run_idx} next_loan_ok=false err={e:?}"
            );
        }
    }
    drop(held_batches);
}

fn run_part_c(cfg: &Config, expected_batch: &RecordBatch, ipc_bytes: &[u8]) {
    println!("=== PART C: POOL EXHAUSTION & SLOT RETURN ===");
    // Control C1: raw samples without Arrow decode
    run_part_c_single(
        cfg,
        expected_batch,
        ipc_bytes,
        0,
        "control_raw_samples",
        AllocationStrategy::Static,
    );
    // Main Part C: 3 independent runs with decoded RecordBatches and Static pool
    for run in 0..3 {
        run_part_c_single(
            cfg,
            expected_batch,
            ipc_bytes,
            run,
            "decoded_batches_static",
            AllocationStrategy::Static,
        );
    }
    // Doubt check C3: decoded RecordBatches with AllocationStrategy::PowerOfTwo
    run_part_c_single(
        cfg,
        expected_batch,
        ipc_bytes,
        0,
        "doubt_decoded_batches_power_of_two",
        AllocationStrategy::PowerOfTwo,
    );
}

fn main() {
    set_log_level(LogLevel::Error);
    let tmp_path = env::temp_dir().join(format!("k09_iox2_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_path).expect("create temp dir");
    let _guard = TempDirGuard(tmp_path.clone());
    let cfg = make_config(&tmp_path);

    let batch = build_batch();
    let ipc_bytes = encode_batch(&batch);

    run_part_a(&cfg, &batch, &ipc_bytes);
    run_part_b(&cfg, &ipc_bytes);
    run_part_c(&cfg, &batch, &ipc_bytes);
}
