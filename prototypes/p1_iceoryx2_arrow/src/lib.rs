//! Prototype 1: Zero-Copy Arrow `RecordBatch` + variable metadata over `iceoryx2` shared memory.
//!
//! This standalone spike tests:
//! 1. Dynamic 64-byte alignment padding inside a loaned `iceoryx2` `[u8]` payload with a
//!    `#[repr(C)]` `EnvelopeHeader` user header.
//! 2. Zero-copy Arrow IPC decoding via `arrow_buffer::Buffer::from(bytes::Bytes::from_owner(..))`
//!    and `arrow_ipc::reader::StreamDecoder::with_require_alignment(true)`.
//! 3. Automatic `iceoryx2` shared-memory loan reclamation when the decoded `RecordBatch` drops,
//!    including across threads (`ipc_threadsafe::Service`) and OS processes.

#![forbid(unsafe_code)]

use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use arrow_array::RecordBatch;
use arrow_buffer::Buffer;
use arrow_ipc::MetadataVersion;
use arrow_ipc::reader::StreamDecoder;
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_schema::ArrowError;
use bytes::Bytes;
use iceoryx2::port::publisher::Publisher;
use iceoryx2::port::{LoanError, ReceiveError, SendError};
use iceoryx2::prelude::*;
use iceoryx2::sample::Sample;

/// Target memory alignment (bytes) for the Arrow IPC stream start and internal buffers.
pub const ARROW_ALIGNMENT: usize = 64;

/// Fixed-size `iceoryx2` `user_header` describing the framing inside the dynamic `[u8]` payload.
///
/// Note: `#[derive(ZeroCopySend)]` from `iceoryx2` expands to an `unsafe impl ZeroCopySend`
/// and `unsafe fn type_name()` at the call site.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ZeroCopySend)]
#[type_name("p1_iceoryx2_arrow::EnvelopeHeader")]
pub struct EnvelopeHeader {
    pub producer_id: u32,
    pub schema_id: u32,
    pub meta_len: u32,
    pub arrow_offset: u32,
}

/// Concrete `iceoryx2` sample type for this prototype (`Send + 'static` via `ipc_threadsafe`).
pub type EnvelopeSample = Sample<ipc_threadsafe::Service, [u8], EnvelopeHeader>;

/// Concrete `iceoryx2` publisher type for this prototype.
pub type EnvelopePublisher = Publisher<ipc_threadsafe::Service, [u8], EnvelopeHeader>;

/// Owning wrapper around an `iceoryx2` `Sample` so `bytes::Bytes::from_owner` keeps the
/// shared-memory loan alive until every `Buffer` / `RecordBatch` referencing it is dropped.
pub struct SampleOwner(EnvelopeSample);

impl SampleOwner {
    /// Wraps a received `iceoryx2` `Sample`.
    pub fn new(sample: EnvelopeSample) -> Self {
        Self(sample)
    }
}

impl AsRef<[u8]> for SampleOwner {
    fn as_ref(&self) -> &[u8] {
        self.0.payload()
    }
}

// Compile-time verification that `SampleOwner` satisfies `bytes::Bytes::from_owner` bounds
// and `RecordBatch` can be sent across threads.
const _: fn() = || {
    fn assert_bytes_owner<T: AsRef<[u8]> + Send + 'static>() {}
    fn assert_send_static<T: Send + 'static>() {}
    assert_bytes_owner::<SampleOwner>();
    assert_send_static::<RecordBatch>();
};

/// Errors produced by framing, publishing, or decoding an envelope.
#[derive(Debug)]
pub enum PrototypeError {
    Arrow(ArrowError),
    Loan(LoanError),
    Send(SendError),
    Receive(ReceiveError),
    LengthOverflow(&'static str),
    InvalidHeader {
        meta_len: usize,
        arrow_offset: usize,
        payload_len: usize,
    },
    UnalignedArrowStart {
        shm_start: usize,
        arrow_offset: usize,
        remainder: usize,
    },
    WriteLengthMismatch {
        expected: usize,
        remaining: usize,
    },
    MissingRecordBatch,
    MissingEosMarker,
    UnexpectedExtraBatch,
}

impl fmt::Display for PrototypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arrow(e) => write!(f, "arrow error: {e}"),
            Self::Loan(e) => write!(f, "iceoryx2 loan error: {e}"),
            Self::Send(e) => write!(f, "iceoryx2 send error: {e}"),
            Self::Receive(e) => write!(f, "iceoryx2 receive error: {e}"),
            Self::LengthOverflow(field) => write!(f, "length overflow for {field}"),
            Self::InvalidHeader {
                meta_len,
                arrow_offset,
                payload_len,
            } => write!(
                f,
                "invalid envelope header: meta_len={meta_len}, arrow_offset={arrow_offset}, payload_len={payload_len}"
            ),
            Self::UnalignedArrowStart {
                shm_start,
                arrow_offset,
                remainder,
            } => write!(
                f,
                "unaligned Arrow IPC start: shm_start={shm_start:#x} + arrow_offset={arrow_offset} has mod 64 == {remainder}"
            ),
            Self::WriteLengthMismatch {
                expected,
                remaining,
            } => write!(
                f,
                "Arrow IPC direct write length mismatch: expected {expected} bytes, {remaining} remaining"
            ),
            Self::MissingRecordBatch => write!(f, "Arrow IPC stream contained no RecordBatch"),
            Self::MissingEosMarker => write!(f, "Arrow IPC stream missing 8-byte EOS marker"),
            Self::UnexpectedExtraBatch => {
                write!(
                    f,
                    "Arrow IPC stream unexpectedly contained more than one RecordBatch"
                )
            }
        }
    }
}

impl std::error::Error for PrototypeError {}

impl From<ArrowError> for PrototypeError {
    fn from(value: ArrowError) -> Self {
        Self::Arrow(value)
    }
}

impl From<LoanError> for PrototypeError {
    fn from(value: LoanError) -> Self {
        Self::Loan(value)
    }
}

impl From<SendError> for PrototypeError {
    fn from(value: SendError) -> Self {
        Self::Send(value)
    }
}

impl From<ReceiveError> for PrototypeError {
    fn from(value: ReceiveError) -> Self {
        Self::Receive(value)
    }
}

/// Diagnostic metadata captured when publishing an envelope.
#[derive(Debug, Clone, Copy)]
pub struct PublishReport {
    pub recipients: usize,
    pub shm_base_addr: usize,
    pub loan_len: usize,
    pub meta_len: usize,
    pub padding: usize,
    pub arrow_offset: usize,
    pub arrow_ipc_len: usize,
}

/// Decoded subscriber-side envelope together with raw SHM slice bounds recorded prior to wrapping.
#[derive(Debug)]
pub struct ReceivedEnvelope {
    pub header: EnvelopeHeader,
    /// Zero-copy slice of `[0..meta_len]` sharing ownership of the underlying `Sample`.
    pub metadata: Bytes,
    pub batch: RecordBatch,
    pub shm_start: usize,
    pub shm_end: usize,
}

/// Generates a service name unique per test, process, and run (portable across Linux and macOS).
pub fn unique_service_name(tag: &str) -> ServiceName {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = format!("p1/{tag}/{pid}/{nanos}/{seq}");
    ServiceName::new(&name).expect("generated service name must satisfy iceoryx2 constraints")
}

/// Computes `arrow_offset` against the actual loaned SHM slice base address so that
/// `(shm_base_addr + arrow_offset) % 64 == 0` with `0 <= arrow_offset - meta_len < 64`.
pub fn compute_arrow_offset(shm_base_addr: usize, meta_len: usize) -> usize {
    let after_meta = shm_base_addr + meta_len;
    let padding = (ARROW_ALIGNMENT - (after_meta % ARROW_ALIGNMENT)) % ARROW_ALIGNMENT;
    meta_len + padding
}

fn arrow_ipc_write_options() -> Result<IpcWriteOptions, ArrowError> {
    IpcWriteOptions::try_new(ARROW_ALIGNMENT, false, MetadataVersion::V5)
}

struct CountingWriter(usize);

impl Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Computes the exact serialized uncompressed Arrow IPC stream byte length for `batch`
/// without allocating a contiguous copy of the column buffers.
pub fn measure_arrow_ipc_len(batch: &RecordBatch) -> Result<usize, ArrowError> {
    let options = arrow_ipc_write_options()?;
    let mut counter = CountingWriter(0);
    let mut writer =
        StreamWriter::try_new_with_options(&mut counter, batch.schema().as_ref(), options)?;
    writer.write(batch)?;
    writer.finish()?;
    Ok(counter.0)
}

/// Publishes `metadata` + uncompressed Arrow IPC bytes for `batch` directly into a loaned
/// `iceoryx2` shared-memory `[u8]` slice with dynamic 64-byte alignment padding.
pub fn publish_envelope(
    publisher: &EnvelopePublisher,
    producer_id: u32,
    schema_id: u32,
    metadata: &[u8],
    batch: &RecordBatch,
) -> Result<PublishReport, PrototypeError> {
    let meta_len = metadata.len();
    let arrow_ipc_len = measure_arrow_ipc_len(batch)?;

    // Because `shm_base_addr % 64` is only known after loaning the chunk (and iceoryx2 does not
    // provide a shrink API on `SampleMut`), reserve worst-case 63 bytes of alignment headroom.
    let loan_len = meta_len
        .checked_add(ARROW_ALIGNMENT - 1)
        .and_then(|v| v.checked_add(arrow_ipc_len))
        .ok_or(PrototypeError::LengthOverflow("loan_len"))?;

    let mut sample = publisher.loan_slice(loan_len)?;
    let shm_base_addr = sample.payload().as_ptr() as usize;
    let arrow_offset = compute_arrow_offset(shm_base_addr, meta_len);
    let padding = arrow_offset - meta_len;

    let remainder = (shm_base_addr + arrow_offset) % ARROW_ALIGNMENT;
    if padding >= ARROW_ALIGNMENT || remainder != 0 {
        return Err(PrototypeError::UnalignedArrowStart {
            shm_start: shm_base_addr,
            arrow_offset,
            remainder,
        });
    }

    let meta_len_u32 =
        u32::try_from(meta_len).map_err(|_| PrototypeError::LengthOverflow("meta_len"))?;
    let arrow_offset_u32 =
        u32::try_from(arrow_offset).map_err(|_| PrototypeError::LengthOverflow("arrow_offset"))?;

    {
        let payload = sample.payload_mut();
        payload[..meta_len].copy_from_slice(metadata);
        // `loan_slice` already zero-initializes padding and trailing slack bytes.
        let mut arrow_dst: &mut [u8] = &mut payload[arrow_offset..arrow_offset + arrow_ipc_len];
        let options = arrow_ipc_write_options()?;
        let mut writer =
            StreamWriter::try_new_with_options(&mut arrow_dst, batch.schema().as_ref(), options)?;
        writer.write(batch)?;
        writer.finish()?;
        if !arrow_dst.is_empty() {
            return Err(PrototypeError::WriteLengthMismatch {
                expected: arrow_ipc_len,
                remaining: arrow_dst.len(),
            });
        }
    }

    *sample.user_header_mut() = EnvelopeHeader {
        producer_id,
        schema_id,
        meta_len: meta_len_u32,
        arrow_offset: arrow_offset_u32,
    };

    let recipients = sample.send()?;

    Ok(PublishReport {
        recipients,
        shm_base_addr,
        loan_len,
        meta_len,
        padding,
        arrow_offset,
        arrow_ipc_len,
    })
}

/// Decodes a received `iceoryx2` `Sample` zero-copy into a `RecordBatch` backed by
/// `bytes::Bytes::from_owner`, enforcing alignment on both the 64-byte frame boundary and
/// Arrow's `StreamDecoder::with_require_alignment(true)`.
pub fn decode_envelope(sample: EnvelopeSample) -> Result<ReceivedEnvelope, PrototypeError> {
    let payload = sample.payload();
    let shm_start = payload.as_ptr() as usize;
    let shm_end = shm_start + payload.len();
    let header = *sample.user_header();

    let meta_len = header.meta_len as usize;
    let arrow_offset = header.arrow_offset as usize;
    if meta_len > arrow_offset || arrow_offset > payload.len() {
        return Err(PrototypeError::InvalidHeader {
            meta_len,
            arrow_offset,
            payload_len: payload.len(),
        });
    }

    let remainder = (shm_start + arrow_offset) % ARROW_ALIGNMENT;
    if remainder != 0 {
        return Err(PrototypeError::UnalignedArrowStart {
            shm_start,
            arrow_offset,
            remainder,
        });
    }

    let raw_bytes = Bytes::from_owner(SampleOwner::new(sample));
    let metadata = raw_bytes.slice(..meta_len);
    let full_buffer = Buffer::from(raw_bytes);
    let mut arrow_buffer = full_buffer.slice(arrow_offset);

    let mut decoder = StreamDecoder::new().with_require_alignment(true);
    let batch = decoder
        .decode(&mut arrow_buffer)?
        .ok_or(PrototypeError::MissingRecordBatch)?;

    // Consume only the 8-byte Arrow IPC EOS marker so any `0..=63` trailing slack bytes from
    // worst-case alignment over-loaning do not trigger `StreamDecoder`'s "Unexpected EOS" error.
    if arrow_buffer.len() < 8 {
        return Err(PrototypeError::MissingEosMarker);
    }
    let mut eos = arrow_buffer.slice_with_length(0, 8);
    if decoder.decode(&mut eos)?.is_some() {
        return Err(PrototypeError::UnexpectedExtraBatch);
    }
    decoder.finish()?;

    // Drop `eos`, `arrow_buffer`, `full_buffer`, and `decoder` here so only `metadata` and `batch`
    // hold references to `SampleOwner`.
    Ok(ReceivedEnvelope {
        header,
        metadata,
        batch,
        shm_start,
        shm_end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    use arrow_array::{Array, Float64Array, Int64Array, StringArray};
    use arrow_schema::{DataType, Field, Schema};

    const CHILD_SERVICE_ENV: &str = "P1_CROSS_PROC_SERVICE";

    fn sample_batch(seed: i64) -> RecordBatch {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("score", DataType::Float64, false),
            Field::new("label", DataType::Utf8, false),
        ]));

        let ids = Int64Array::from(vec![seed, seed + 1, seed + 2, seed + 3]);
        let scores = Float64Array::from(vec![
            seed as f64 + 0.25,
            seed as f64 + 1.5,
            seed as f64 + 2.75,
            seed as f64 + 3.125,
        ]);
        let labels = StringArray::from(vec![
            format!("row-{seed}-alpha"),
            format!("row-{seed}-beta"),
            format!("row-{seed}-gamma"),
            format!("row-{seed}-delta"),
        ]);

        RecordBatch::try_new(
            schema,
            vec![Arc::new(ids), Arc::new(scores), Arc::new(labels)],
        )
        .expect("sample RecordBatch must be valid")
    }

    fn nullable_batch(seed: i64) -> RecordBatch {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, true),
            Field::new("score", DataType::Float64, true),
            Field::new("label", DataType::Utf8, true),
        ]));

        let ids = Int64Array::from(vec![Some(seed), None, Some(seed + 2), Some(seed + 3)]);
        let scores = Float64Array::from(vec![Some(1.5), Some(2.5), None, Some(4.5)]);
        let labels = StringArray::from(vec![Some("one"), Some("two"), Some("three"), None]);

        RecordBatch::try_new(
            schema,
            vec![Arc::new(ids), Arc::new(scores), Arc::new(labels)],
        )
        .expect("nullable RecordBatch must be valid")
    }

    fn create_node() -> Node<ipc_threadsafe::Service> {
        let config = Config::default();
        NodeBuilder::new()
            .config(&config)
            .signal_handling_mode(SignalHandlingMode::Disabled)
            .create::<ipc_threadsafe::Service>()
            .expect("creating iceoryx2 ipc_threadsafe node must succeed")
    }

    fn assert_all_column_buffers_zero_copy_and_64b_aligned(
        batch: &RecordBatch,
        shm_start: usize,
        shm_end: usize,
        label: &str,
    ) {
        for (col_idx, col) in batch.columns().iter().enumerate() {
            let data = col.to_data();
            if let Some(nulls) = data.nulls() {
                let null_ptr = nulls.buffer().as_ptr() as usize;
                assert!(
                    shm_start <= null_ptr && null_ptr < shm_end,
                    "[{label}] column {col_idx} null bitmap ptr {null_ptr:#x} outside SHM [{shm_start:#x}, {shm_end:#x})"
                );
                assert_eq!(
                    null_ptr % ARROW_ALIGNMENT,
                    0,
                    "[{label}] column {col_idx} null bitmap ptr {null_ptr:#x} not 64-byte aligned"
                );
            }
            for (buf_idx, buf) in data.buffers().iter().enumerate() {
                let col_ptr = buf.as_ptr() as usize;
                assert!(
                    shm_start <= col_ptr && col_ptr < shm_end,
                    "[{label}] column {col_idx} buffer[{buf_idx}] ptr {col_ptr:#x} outside SHM [{shm_start:#x}, {shm_end:#x})"
                );
                assert_eq!(
                    col_ptr % ARROW_ALIGNMENT,
                    0,
                    "[{label}] column {col_idx} buffer[{buf_idx}] ptr {col_ptr:#x} not 64-byte aligned"
                );
            }
        }
    }

    #[test]
    fn test_zero_copy_pointer_and_alignment() {
        let node = create_node();
        let service_name = unique_service_name("zero_copy_align");

        let service = node
            .service_builder(&service_name)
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
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let original_batch = sample_batch(100);
        // 13-byte odd-length UTF-8 JSON metadata to force non-trivial alignment padding.
        let metadata = br#"{"id":123456}"#;
        assert_eq!(metadata.len(), 13);

        let report =
            publish_envelope(&publisher, 7, 42, metadata, &original_batch).expect("publish");
        assert_eq!(report.recipients, 1);

        let sample = subscriber
            .receive()
            .expect("receive call must succeed")
            .expect("published sample must be available");

        // Record the raw virtual address range from the subscriber's received sample BEFORE wrapping.
        let raw_slice = sample.payload();
        let raw_shm_start = raw_slice.as_ptr() as usize;
        let raw_shm_end = raw_shm_start + raw_slice.len();
        let raw_header = *sample.user_header();
        assert_eq!(
            (raw_shm_start + raw_header.arrow_offset as usize) % ARROW_ALIGNMENT,
            0,
            "subscriber-observed shm_start + arrow_offset must be 64-byte aligned"
        );

        let received = decode_envelope(sample).expect("decode_envelope must succeed");
        assert_eq!(received.shm_start, raw_shm_start);
        assert_eq!(received.shm_end, raw_shm_end);
        assert_eq!(received.header.producer_id, 7);
        assert_eq!(received.header.schema_id, 42);
        assert_eq!(received.header.meta_len as usize, metadata.len());
        assert_eq!(received.metadata.as_ref(), metadata);
        assert_eq!(received.batch, original_batch);

        // Explicit check from the prompt on column(0) plus all other columns/buffers.
        let col0_ptr = received.batch.column(0).to_data().buffers()[0].as_ptr() as usize;
        assert!(
            received.shm_start <= col0_ptr && col0_ptr < received.shm_end,
            "col0_ptr {col0_ptr:#x} must lie within SHM [{:#x}, {:#x})",
            received.shm_start,
            received.shm_end
        );
        assert_eq!(col0_ptr % ARROW_ALIGNMENT, 0);

        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &received.batch,
            received.shm_start,
            received.shm_end,
            "test_zero_copy_pointer_and_alignment",
        );

        // Metadata slice must also point directly to shm_start.
        assert_eq!(received.metadata.as_ptr() as usize, received.shm_start);

        println!(
            "[test_zero_copy_pointer_and_alignment] pub_shm_base={:#x} (mod 64={}), sub_shm=[{:#x}..{:#x}) (len={}, mod 64={}), meta_len={}, padding={}, arrow_offset={}, arrow_ipc_len={}, col0_ptr={:#x} (offset={}, mod 64={})",
            report.shm_base_addr,
            report.shm_base_addr % ARROW_ALIGNMENT,
            received.shm_start,
            received.shm_end,
            received.shm_end - received.shm_start,
            received.shm_start % ARROW_ALIGNMENT,
            report.meta_len,
            report.padding,
            report.arrow_offset,
            report.arrow_ipc_len,
            col0_ptr,
            col0_ptr - received.shm_start,
            col0_ptr % ARROW_ALIGNMENT,
        );
    }

    #[test]
    fn test_sample_lifetime_reclamation() {
        let node = create_node();
        let service_name = unique_service_name("lifetime_reclamation");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(4)
            .enable_safe_overflow(false)
            .create()
            .expect("create service");

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let batch1 = sample_batch(10);
        let batch2 = sample_batch(20);
        let batch3 = sample_batch(30);
        let batch4 = sample_batch(40);

        let mut held_batches: Vec<RecordBatch> = Vec::new();
        let mut held_ranges: Vec<(usize, usize)> = Vec::new();

        // Publish and receive batch 1; drop `ReceivedEnvelope.metadata` so only `RecordBatch` holds the loan.
        publish_envelope(&publisher, 1, 1, br#"{"seq":1}"#, &batch1).expect("publish 1");
        let env1 = decode_envelope(subscriber.receive().expect("recv 1").expect("sample 1"))
            .expect("decode 1");
        assert_eq!(env1.batch, batch1);
        held_ranges.push((env1.shm_start, env1.shm_end));
        held_batches.push(env1.batch);
        drop(env1.metadata);

        // Publish and receive batch 2; again keep ONLY the RecordBatch alive.
        publish_envelope(&publisher, 1, 1, br#"{"seq":2}"#, &batch2).expect("publish 2");
        let env2 = decode_envelope(subscriber.receive().expect("recv 2").expect("sample 2"))
            .expect("decode 2");
        assert_eq!(env2.batch, batch2);
        held_ranges.push((env2.shm_start, env2.shm_end));
        held_batches.push(env2.batch);
        drop(env2.metadata);

        // Publish the 3rd sample BEFORE attempting the 3rd receive so the queue is non-empty
        // and iceoryx2 must enforce `subscriber_max_borrowed_samples = 2`.
        let rep3 = publish_envelope(&publisher, 1, 1, br#"{"seq":3}"#, &batch3).expect("publish 3");
        assert_eq!(rep3.recipients, 1);

        let third_attempt = subscriber.receive();
        assert_eq!(
            third_attempt.unwrap_err(),
            ReceiveError::ExceedsMaxBorrows,
            "3rd receive must fail with ReceiveError::ExceedsMaxBorrows while 2 RecordBatches are held"
        );

        // Both held RecordBatches must still be intact and pointing into SHM.
        assert_eq!(held_batches[0], batch1);
        assert_eq!(held_batches[1], batch2);
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &held_batches[0],
            held_ranges[0].0,
            held_ranges[0].1,
            "held_batch_0",
        );
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &held_batches[1],
            held_ranges[1].0,
            held_ranges[1].1,
            "held_batch_1",
        );

        // Drop 1 RecordBatch -> immediately releases its SampleOwner loan back to iceoryx2.
        held_batches.remove(0);

        let env3 = decode_envelope(
            subscriber
                .receive()
                .expect("recv 3 after dropping 1 batch must succeed")
                .expect("3rd sample must still be queued"),
        )
        .expect("decode 3");
        assert_eq!(env3.batch, batch3);
        assert_eq!(env3.metadata.as_ref(), br#"{"seq":3}"#);
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &env3.batch,
            env3.shm_start,
            env3.shm_end,
            "reclaimed_batch_3",
        );
        held_batches.push(env3.batch);
        drop(env3.metadata);

        // Holding batch2 + batch3 puts us back at 2/2 borrows; a 4th published sample must block again.
        publish_envelope(&publisher, 1, 1, br#"{"seq":4}"#, &batch4).expect("publish 4");
        assert_eq!(
            subscriber.receive().unwrap_err(),
            ReceiveError::ExceedsMaxBorrows
        );

        // Dropping all remaining RecordBatches frees both slots so batch4 can be received.
        held_batches.clear();
        let env4 = decode_envelope(
            subscriber
                .receive()
                .expect("recv 4 after clearing batches")
                .expect("sample 4"),
        )
        .expect("decode 4");
        assert_eq!(env4.batch, batch4);

        println!(
            "[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4"
        );
    }

    #[test]
    fn test_cross_thread_send_and_async_reclamation() {
        let node = create_node();
        let service_name = unique_service_name("cross_thread_reclaim");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(4)
            .enable_safe_overflow(false)
            .create()
            .expect("create service");

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let batch1 = sample_batch(1000);
        let batch2 = sample_batch(2000);
        let batch3 = sample_batch(3000);

        let (batch_tx, batch_rx) = mpsc::channel::<RecordBatch>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (released_tx, released_rx) = mpsc::channel::<()>();

        let expected1 = batch1.clone();
        let expected2 = batch2.clone();
        let worker = thread::spawn(move || {
            let b1 = batch_rx.recv().expect("worker recv batch 1");
            let b2 = batch_rx.recv().expect("worker recv batch 2");
            assert_eq!(b1, expected1);
            assert_eq!(b2, expected2);
            // Wait until subscriber thread confirms borrow limit is hit.
            release_rx.recv().expect("worker wait for release signal");
            drop(b1);
            released_tx.send(()).expect("worker notify dropped b1");
            // Keep b2 alive until second signal.
            release_rx.recv().expect("worker wait for final release");
            assert_eq!(b2, expected2);
            drop(b2);
        });

        publish_envelope(&publisher, 9, 1, br#"{"t":1}"#, &batch1).expect("pub 1");
        let env1 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        drop(env1.metadata);
        batch_tx.send(env1.batch).expect("send batch 1 to worker");

        publish_envelope(&publisher, 9, 1, br#"{"t":2}"#, &batch2).expect("pub 2");
        let env2 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        drop(env2.metadata);
        batch_tx.send(env2.batch).expect("send batch 2 to worker");

        publish_envelope(&publisher, 9, 1, br#"{"t":3}"#, &batch3).expect("pub 3");
        assert_eq!(
            subscriber.receive().unwrap_err(),
            ReceiveError::ExceedsMaxBorrows
        );

        // Signal worker thread to drop batch 1 and confirm the SHM slot returns across threads.
        release_tx.send(()).unwrap();
        released_rx.recv().unwrap();

        let env3 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        assert_eq!(env3.batch, batch3);
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &env3.batch,
            env3.shm_start,
            env3.shm_end,
            "cross_thread_batch_3",
        );

        release_tx.send(()).unwrap();
        worker.join().expect("worker thread must exit cleanly");

        println!(
            "[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop"
        );
    }

    #[test]
    fn test_misaligned_offset_rejected_by_require_alignment() {
        let node = create_node();
        let service_name = unique_service_name("misaligned_reject");

        let service = node
            .service_builder(&service_name)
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
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let original_batch = sample_batch(77);
        let arrow_ipc_len = measure_arrow_ipc_len(&original_batch).unwrap();

        // Publish TWO identical unaligned envelopes (deliberately misaligned by +1 byte relative
        // to an 8-byte / 64-byte boundary) to compare require_alignment(true) vs false.
        for seq in 0..2u32 {
            let mut sample = publisher.loan_slice(64 + arrow_ipc_len).unwrap();
            let shm_base = sample.payload().as_ptr() as usize;
            let aligned = compute_arrow_offset(shm_base, 1);
            // Force a guaranteed non-8-byte-aligned offset (`(shm_base + bad_offset) % 8 == 1`).
            let bad_offset = aligned - 1;
            assert_ne!((shm_base + bad_offset) % 8, 0);
            {
                let mut dst: &mut [u8] =
                    &mut sample.payload_mut()[bad_offset..bad_offset + arrow_ipc_len];
                let opts = arrow_ipc_write_options().unwrap();
                let mut writer = StreamWriter::try_new_with_options(
                    &mut dst,
                    original_batch.schema().as_ref(),
                    opts,
                )
                .unwrap();
                writer.write(&original_batch).unwrap();
                writer.finish().unwrap();
            }
            *sample.user_header_mut() = EnvelopeHeader {
                producer_id: 1,
                schema_id: seq,
                meta_len: 0,
                arrow_offset: bad_offset as u32,
            };
            sample.send().unwrap();
        }

        // Sample 1: `with_require_alignment(true)` MUST reject the misaligned Int64/Float64 buffer.
        let sample1 = subscriber.receive().unwrap().unwrap();
        let bad_offset1 = sample1.user_header().arrow_offset as usize;
        let buf1 = Buffer::from(Bytes::from_owner(SampleOwner::new(sample1)));
        let mut arrow_buf1 = buf1.slice(bad_offset1);
        let err = StreamDecoder::new()
            .with_require_alignment(true)
            .decode(&mut arrow_buf1)
            .expect_err("require_alignment(true) must reject misaligned buffers");
        let err_msg = err.to_string();
        assert!(
            matches!(err, ArrowError::InvalidArgumentError(_)) && err_msg.contains("Misaligned"),
            "expected Misaligned InvalidArgumentError, got: {err_msg}"
        );

        // Sample 2: `with_require_alignment(false)` silently copies to an aligned heap allocation
        // OUTSIDE the SHM address range.
        let sample2 = subscriber.receive().unwrap().unwrap();
        let shm_start2 = sample2.payload().as_ptr() as usize;
        let shm_end2 = shm_start2 + sample2.payload().len();
        let bad_offset2 = sample2.user_header().arrow_offset as usize;
        let buf2 = Buffer::from(Bytes::from_owner(SampleOwner::new(sample2)));
        let mut arrow_buf2 = buf2.slice(bad_offset2);
        let copied_batch = StreamDecoder::new()
            .with_require_alignment(false)
            .decode(&mut arrow_buf2)
            .expect("require_alignment(false) copies misaligned buffers")
            .expect("batch present");
        assert_eq!(copied_batch, original_batch);
        let copied_col0_ptr = copied_batch.column(0).to_data().buffers()[0].as_ptr() as usize;
        assert!(
            !(shm_start2 <= copied_col0_ptr && copied_col0_ptr < shm_end2),
            "require_alignment(false) should have allocated a heap copy outside SHM [{shm_start2:#x}, {shm_end2:#x}), got {copied_col0_ptr:#x}"
        );

        println!(
            "[test_misaligned_offset_rejected_by_require_alignment] require_alignment(true) rejected with: {err_msg}; require_alignment(false) heap-copied to {copied_col0_ptr:#x} outside SHM [{shm_start2:#x}..{shm_end2:#x})"
        );
    }

    #[test]
    fn test_varying_metadata_lengths_0_to_127() {
        let node = create_node();
        let service_name = unique_service_name("varying_meta_lens");

        let service = node
            .service_builder(&service_name)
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
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let batch = nullable_batch(555);
        let mut observed_base_mod64 = [false; ARROW_ALIGNMENT];
        let mut observed_padding = [false; ARROW_ALIGNMENT];

        for meta_len in 0..128usize {
            let meta: Vec<u8> = (0..meta_len).map(|i| b'a' + (i % 26) as u8).collect();
            let report = publish_envelope(&publisher, 3, meta_len as u32, &meta, &batch)
                .expect("publish varying meta");
            assert!(report.padding < ARROW_ALIGNMENT);
            observed_padding[report.padding] = true;

            let sample = subscriber.receive().unwrap().unwrap();
            let env = decode_envelope(sample).expect("decode varying meta");
            observed_base_mod64[env.shm_start % ARROW_ALIGNMENT] = true;
            assert_eq!(env.metadata.as_ref(), meta.as_slice());
            assert_eq!(env.batch, batch);
            assert_eq!(
                (env.shm_start + env.header.arrow_offset as usize) % ARROW_ALIGNMENT,
                0
            );
            assert_all_column_buffers_zero_copy_and_64b_aligned(
                &env.batch,
                env.shm_start,
                env.shm_end,
                "varying_meta_lens",
            );
        }

        // Sweeping 128 consecutive metadata lengths must exercise every possible padding 0..=63.
        assert!(
            observed_padding.iter().all(|seen| *seen),
            "expected all 64 padding values 0..=63 to be exercised"
        );
        let base_mods: Vec<usize> = observed_base_mod64
            .iter()
            .enumerate()
            .filter_map(|(m, seen)| seen.then_some(m))
            .collect();
        println!(
            "[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: {base_mods:?}"
        );
    }

    #[test]
    fn test_stream_decoder_trailing_slack_quirk() {
        // Documents an arrow-ipc StreamDecoder behavior directly relevant to over-loaning by 63 bytes:
        // if trailing zero bytes remain after the 8-byte EOS marker, calling `decode()` in a
        // drain-to-empty loop fails with `ArrowError::IpcError("Unexpected EOS")`.
        let node = create_node();
        let service_name = unique_service_name("trailing_slack_quirk");

        let service = node
            .service_builder(&service_name)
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
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let batch = sample_batch(99);
        // Find a meta_len that leaves non-zero trailing slack (`63 - padding > 0`).
        let mut chosen_report = None;
        for meta_len in 0..2usize {
            let meta = vec![b'x'; meta_len];
            let report = publish_envelope(&publisher, 1, 1, &meta, &batch).unwrap();
            let sample = subscriber.receive().unwrap().unwrap();
            let trailing = report.loan_len - (report.arrow_offset + report.arrow_ipc_len);
            if trailing > 0 {
                let offset = sample.user_header().arrow_offset as usize;
                let buf = Buffer::from(Bytes::from_owner(SampleOwner::new(sample)));
                let mut arrow_buf = buf.slice(offset);
                let mut decoder = StreamDecoder::new().with_require_alignment(true);
                let decoded = decoder.decode(&mut arrow_buf).unwrap().unwrap();
                assert_eq!(decoded, batch);
                // Continuing to drain the unsliced buffer hits the 8-byte EOS marker and then
                // errors on the remaining trailing zero bytes.
                let err = decoder
                    .decode(&mut arrow_buf)
                    .expect_err("draining trailing slack after EOS must fail");
                assert!(
                    matches!(err, ArrowError::IpcError(ref s) if s == "Unexpected EOS"),
                    "expected ArrowError::IpcError(\"Unexpected EOS\"), got {err:?}"
                );
                chosen_report = Some((report, trailing));
                break;
            }
        }
        let (report, trailing) = chosen_report.expect("at least one of meta_len 0..2 leaves slack");
        println!(
            "[test_stream_decoder_trailing_slack_quirk] confirmed: with padding={} and trailing_slack={} bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError(\"Unexpected EOS\")",
            report.padding, trailing
        );
    }

    #[test]
    fn test_cross_process_zero_copy_alignment_and_reclamation() {
        let node = create_node();
        let service_name = unique_service_name("cross_process");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(4)
            .enable_safe_overflow(false)
            .create()
            .expect("create cross-process service");

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create cross-process publisher");

        let exe = std::env::current_exe().expect("current test binary path");
        let mut child = Command::new(exe)
            .args([
                "--exact",
                "tests::cross_process_subscriber_helper",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD_SERVICE_ENV, service_name.as_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn child subscriber process");

        let child_stdout = child.stdout.take().expect("child stdout");
        let mut reader = BufReader::new(child_stdout);

        // Wait until child has opened the service and created its subscriber.
        let mut ready = false;
        let mut line = String::new();
        while reader.read_line(&mut line).expect("read child stdout") > 0 {
            if line.trim() == "CHILD_READY" {
                ready = true;
                break;
            }
            line.clear();
        }
        if !ready {
            let _ = child.wait();
            panic!("child subscriber did not signal CHILD_READY");
        }

        let batch1 = sample_batch(501);
        let batch2 = sample_batch(502);
        let batch3 = sample_batch(503);

        let rep1 = publish_envelope(&publisher, 11, 1, br#"{"proc":1234}"#, &batch1).unwrap();
        let rep2 = publish_envelope(&publisher, 11, 2, br#"{"proc":2345}"#, &batch2).unwrap();
        let rep3 = publish_envelope(&publisher, 11, 3, br#"{"proc":3456}"#, &batch3).unwrap();
        assert_eq!(rep1.recipients, 1);
        assert_eq!(rep2.recipients, 1);
        assert_eq!(rep3.recipients, 1);

        // Tell child that all 3 samples are published.
        let mut child_stdin = child.stdin.take().expect("child stdin");
        writeln!(child_stdin, "PUBLISHED").expect("notify child");
        drop(child_stdin);

        let mut child_summary = String::new();
        let mut buf = String::new();
        while reader.read_line(&mut buf).expect("read child output") > 0 {
            if buf.starts_with("CHILD_OK ") {
                child_summary = buf.trim().to_string();
            }
            buf.clear();
        }

        let status = child.wait().expect("wait for child");
        assert!(
            status.success(),
            "child subscriber process failed: {status}"
        );
        assert!(
            !child_summary.is_empty(),
            "child did not emit CHILD_OK summary"
        );

        println!(
            "[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base={:#x} (mod 64={}), {child_summary}",
            rep1.shm_base_addr,
            rep1.shm_base_addr % ARROW_ALIGNMENT
        );
    }

    #[test]
    #[ignore = "invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation"]
    fn cross_process_subscriber_helper() {
        let Ok(raw_name) = std::env::var(CHILD_SERVICE_ENV) else {
            return;
        };
        let service_name = ServiceName::new(&raw_name).expect("valid child service name");
        let node = create_node();

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(4)
            .enable_safe_overflow(false)
            .open()
            .expect("child open service");

        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("child create subscriber");

        println!("CHILD_READY");
        std::io::stdout().flush().expect("flush CHILD_READY");

        let mut signal = String::new();
        std::io::stdin()
            .read_line(&mut signal)
            .expect("child read parent signal");
        assert_eq!(signal.trim(), "PUBLISHED");

        let deadline = Instant::now() + Duration::from_secs(5);
        let recv_wait = |sub: &iceoryx2::port::subscriber::Subscriber<
            ipc_threadsafe::Service,
            [u8],
            EnvelopeHeader,
        >| {
            loop {
                match sub.receive() {
                    Ok(Some(s)) => return Ok(s),
                    Ok(None) => {
                        assert!(Instant::now() < deadline, "timed out waiting for sample");
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) => return Err(e),
                }
            }
        };

        let env1 = decode_envelope(recv_wait(&subscriber).expect("child recv 1")).unwrap();
        let env2 = decode_envelope(recv_wait(&subscriber).expect("child recv 2")).unwrap();
        assert_eq!(env1.batch, sample_batch(501));
        assert_eq!(env2.batch, sample_batch(502));
        assert_eq!(env1.metadata.as_ref(), br#"{"proc":1234}"#);
        assert_eq!(env2.metadata.as_ref(), br#"{"proc":2345}"#);
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &env1.batch,
            env1.shm_start,
            env1.shm_end,
            "child_batch_1",
        );
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &env2.batch,
            env2.shm_start,
            env2.shm_end,
            "child_batch_2",
        );

        let sub_shm_start = env1.shm_start;
        let sub_col0 = env1.batch.column(0).to_data().buffers()[0].as_ptr() as usize;

        let mut held = vec![env1.batch, env2.batch];
        drop(env1.metadata);
        drop(env2.metadata);

        // 3rd sample is already published by parent -> must hit ExceedsMaxBorrows across processes.
        assert_eq!(
            subscriber.receive().unwrap_err(),
            ReceiveError::ExceedsMaxBorrows
        );

        // Drop 1 RecordBatch -> 3rd sample is reclaimed and decoded cleanly.
        held.remove(0);
        let env3 = decode_envelope(recv_wait(&subscriber).expect("child recv 3")).unwrap();
        assert_eq!(env3.batch, sample_batch(503));
        assert_eq!(env3.metadata.as_ref(), br#"{"proc":3456}"#);
        assert_all_column_buffers_zero_copy_and_64b_aligned(
            &env3.batch,
            env3.shm_start,
            env3.shm_end,
            "child_batch_3",
        );

        println!(
            "CHILD_OK child_pid={} child_sub_shm_base={:#x} (mod 64={}) child_col0={:#x} (mod 64={})",
            std::process::id(),
            sub_shm_start,
            sub_shm_start % ARROW_ALIGNMENT,
            sub_col0,
            sub_col0 % ARROW_ALIGNMENT
        );
        std::io::stdout().flush().expect("flush CHILD_OK");
    }

    #[test]
    fn test_pool_slots_with_non_64b_stride_alignment() {
        // Choose an intentionally non-64-byte-multiple `initial_max_slice_len` with Static pool
        // allocation and hold 8 slots concurrently so PoolAllocator hands out slots with multiple
        // distinct `shm_start % 64` remainders.
        let node = create_node();
        let service_name = unique_service_name("pool_stride_align");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(8)
            .subscriber_max_buffer_size(8)
            .enable_safe_overflow(false)
            .create()
            .expect("create service");

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(1001)
            .allocation_strategy(AllocationStrategy::Static)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let metadata = br#"{"id":123456}"#;
        let mut held = Vec::new();
        let mut base_mods = Vec::new();
        let mut paddings = Vec::new();

        for i in 0..8i64 {
            let batch = sample_batch(i);
            let rep = publish_envelope(&publisher, 5, i as u32, metadata, &batch).unwrap();
            let env = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
            assert_eq!(env.batch, batch);
            assert_eq!(env.metadata.as_ref(), metadata);
            assert_eq!(
                (env.shm_start + env.header.arrow_offset as usize) % ARROW_ALIGNMENT,
                0
            );
            assert_all_column_buffers_zero_copy_and_64b_aligned(
                &env.batch,
                env.shm_start,
                env.shm_end,
                "pool_stride",
            );
            base_mods.push(env.shm_start % ARROW_ALIGNMENT);
            paddings.push(rep.padding);
            held.push(env);
        }

        // Verify that multiple distinct chunk-base alignments mod 64 occurred and were all handled.
        let mut unique_mods = base_mods.clone();
        unique_mods.sort_unstable();
        unique_mods.dedup();
        assert!(
            unique_mods.len() > 1,
            "expected multiple distinct shm_start % 64 values across non-64B-stride slots, got {base_mods:?}"
        );

        println!(
            "[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64={base_mods:?}, paddings={paddings:?}; all decoded zero-copy on 64B boundaries"
        );
    }

    #[test]
    fn test_record_batch_clone_and_metadata_retain_loan() {
        let node = create_node();
        let service_name = unique_service_name("clone_meta_retain");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(4)
            .enable_safe_overflow(false)
            .create()
            .expect("create service");

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(4096)
            .allocation_strategy(AllocationStrategy::PowerOfTwo)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let b1 = sample_batch(1);
        let b2 = sample_batch(2);
        let b3 = sample_batch(3);
        let b4 = sample_batch(4);

        publish_envelope(&publisher, 1, 1, br#"{"k":1}"#, &b1).unwrap();
        let env1 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        let b1_clone = env1.batch.clone();
        drop(env1.batch);
        drop(env1.metadata);

        publish_envelope(&publisher, 1, 2, br#"{"k":2}"#, &b2).unwrap();
        let env2 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        // Drop `batch` from env2, keeping ONLY its zero-copy `metadata: Bytes` slice alive.
        let meta2_only = env2.metadata;
        drop(env2.batch);

        // Both loans are still held: slot 1 by `b1_clone`, slot 2 by `meta2_only`.
        publish_envelope(&publisher, 1, 3, br#"{"k":3}"#, &b3).unwrap();
        assert_eq!(
            subscriber.receive().unwrap_err(),
            ReceiveError::ExceedsMaxBorrows,
            "cloned RecordBatch and zero-copy metadata Bytes must both keep SHM loans alive"
        );

        // Drop the cloned RecordBatch -> frees slot 1.
        drop(b1_clone);
        let env3 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        assert_eq!(env3.batch, b3);
        drop(env3.metadata);

        // Now slot 2 is still held by `meta2_only` and slot 3 by `env3.batch`.
        publish_envelope(&publisher, 1, 4, br#"{"k":4}"#, &b4).unwrap();
        assert_eq!(
            subscriber.receive().unwrap_err(),
            ReceiveError::ExceedsMaxBorrows,
            "zero-copy metadata Bytes alone must still hold its SHM loan"
        );

        // Dropping `meta2_only` immediately frees slot 2 so batch 4 can be received.
        drop(meta2_only);
        let env4 = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
        assert_eq!(env4.batch, b4);

        println!(
            "[test_record_batch_clone_and_metadata_retain_loan] verified Arc refcount retention across RecordBatch::clone() and zero-copy metadata Bytes slice"
        );
    }

    #[test]
    fn test_roundtrip_smoke_metrics() {
        let node = create_node();
        let service_name = unique_service_name("roundtrip_metrics");

        let service = node
            .service_builder(&service_name)
            .publish_subscribe::<[u8]>()
            .user_header::<EnvelopeHeader>()
            .max_publishers(1)
            .max_subscribers(1)
            .subscriber_max_borrowed_samples(2)
            .subscriber_max_buffer_size(2)
            .enable_safe_overflow(false)
            .create()
            .expect("create service");

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("score", DataType::Float64, false),
            Field::new("label", DataType::Utf8, false),
        ]));
        let rows = 1_000usize;
        let ids: Int64Array = (0..rows as i64).collect();
        let scores: Float64Array = (0..rows).map(|i| i as f64 * 0.5).collect();
        let labels: StringArray = (0..rows)
            .map(|i| Some(format!("metric-row-{i:05}")))
            .collect();
        let batch = RecordBatch::try_new(
            schema,
            vec![Arc::new(ids), Arc::new(scores), Arc::new(labels)],
        )
        .unwrap();

        let metadata = br#"{"batch":123}"#;
        let ipc_len = measure_arrow_ipc_len(&batch).unwrap();

        let publisher = service
            .publisher_builder()
            .initial_max_slice_len(metadata.len() + 63 + ipc_len)
            .allocation_strategy(AllocationStrategy::Static)
            .create()
            .expect("create publisher");
        let subscriber = service
            .subscriber_builder()
            .create()
            .expect("create subscriber");

        let iters = 200usize;
        let start = Instant::now();
        for i in 0..iters {
            publish_envelope(&publisher, 1, i as u32, metadata, &batch).unwrap();
            let env = decode_envelope(subscriber.receive().unwrap().unwrap()).unwrap();
            assert_eq!(env.batch.num_rows(), rows);
            assert_all_column_buffers_zero_copy_and_64b_aligned(
                &env.batch,
                env.shm_start,
                env.shm_end,
                "metrics",
            );
        }
        let elapsed = start.elapsed();
        let avg_us = elapsed.as_secs_f64() * 1_000_000.0 / iters as f64;
        let mib_s = (ipc_len * iters) as f64 / (1024.0 * 1024.0) / elapsed.as_secs_f64();

        println!(
            "[test_roundtrip_smoke_metrics] profile={} iters={iters} rows_per_batch={rows} arrow_ipc_bytes={ipc_len} total_ms={:.2} avg_us_per_roundtrip={avg_us:.1} ipc_throughput_mib_s={mib_s:.1}",
            if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            elapsed.as_secs_f64() * 1_000.0,
        );
    }
}
