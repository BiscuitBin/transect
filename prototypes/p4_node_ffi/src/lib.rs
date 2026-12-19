use std::mem::{align_of, size_of};
use std::ops::Deref;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use arrow_array::types::Int32Type;
use arrow_array::{Array, DictionaryArray, Float64Array, Int32Array, RecordBatch, StringArray};
use arrow_buffer::{Buffer, IntervalMonthDayNano, MutableBuffer};
use arrow_ipc::reader::StreamDecoder;
use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, TrySendError};
use napi::bindgen_prelude::{FromNapiValue, TypeName, Uint8Array, ValidateNapiValue};
use napi::{Error, Result, Status, ValueType, sys};
use napi_derive::napi;

const FRAME_MAGIC: [u8; 4] = *b"TRN4";
const HEADER_LEN: usize = 16;
const TARGET_ALIGNMENT: usize = 64;

/// Borrowed `Uint8Array` view verified to be backed by an unshared, non-detached `ArrayBuffer`
/// before any Rust `&[u8]` slice is created.
///
/// Upstream `napi 3.17.0`'s `FromNapiValue for &[u8]` only checks `napi_is_typedarray` and
/// `TypedarrayType::uint8_array`, which allows a `SharedArrayBuffer`-backed `Uint8Array` to be
/// borrowed as `&[u8]` (a potential data race if a JS worker thread mutates the backing store
/// concurrently). Checking `napi_is_arraybuffer` and `napi_is_detached_arraybuffer` on the
/// underlying buffer closes that hole before `slice::from_raw_parts` runs.
pub struct UnsharedUint8Slice<'env>(&'env [u8]);

impl Deref for UnsharedUint8Slice<'_> {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl TypeName for UnsharedUint8Slice<'_> {
    fn type_name() -> &'static str {
        "Uint8Array"
    }

    fn value_type() -> ValueType {
        ValueType::Object
    }
}

impl ValidateNapiValue for UnsharedUint8Slice<'_> {
    unsafe fn validate(env: sys::napi_env, napi_val: sys::napi_value) -> Result<sys::napi_value> {
        let mut is_typed_array = false;
        let status = unsafe { sys::napi_is_typedarray(env, napi_val, &mut is_typed_array) };
        if status != sys::Status::napi_ok {
            return Err(Error::new(
                Status::from(status),
                "Failed to validate napi typed array",
            ));
        }
        if !is_typed_array {
            return Err(Error::new(
                Status::InvalidArg,
                "Expected a Uint8Array value",
            ));
        }
        Ok(ptr::null_mut())
    }
}

impl FromNapiValue for UnsharedUint8Slice<'_> {
    unsafe fn from_napi_value(env: sys::napi_env, napi_val: sys::napi_value) -> Result<Self> {
        let mut typed_array_type = 0;
        let mut length = 0;
        let mut data = ptr::null_mut();
        let mut array_buffer = ptr::null_mut();
        let mut byte_offset = 0;

        let status = unsafe {
            sys::napi_get_typedarray_info(
                env,
                napi_val,
                &mut typed_array_type,
                &mut length,
                &mut data,
                &mut array_buffer,
                &mut byte_offset,
            )
        };
        if status != sys::Status::napi_ok {
            return Err(Error::new(
                Status::from(status),
                "Failed to read Uint8Array info",
            ));
        }
        if typed_array_type != sys::TypedarrayType::uint8_array {
            return Err(Error::new(
                Status::InvalidArg,
                format!("Expected Uint8Array, got typedarray type {typed_array_type}"),
            ));
        }

        // `napi_is_arraybuffer` returns false for `SharedArrayBuffer`, rejecting shared
        // backing stores before constructing any Rust `&[u8]` slice.
        let mut is_array_buffer = false;
        let ab_status = unsafe { sys::napi_is_arraybuffer(env, array_buffer, &mut is_array_buffer) };
        if ab_status != sys::Status::napi_ok {
            return Err(Error::new(
                Status::from(ab_status),
                "Failed to inspect Uint8Array backing buffer",
            ));
        }
        if !is_array_buffer {
            return Err(Error::new(
                Status::InvalidArg,
                "SharedArrayBuffer-backed Uint8Array is not allowed",
            ));
        }

        let mut is_detached = false;
        let det_status =
            unsafe { sys::napi_is_detached_arraybuffer(env, array_buffer, &mut is_detached) };
        if det_status != sys::Status::napi_ok {
            return Err(Error::new(
                Status::from(det_status),
                "Failed to check whether ArrayBuffer is detached",
            ));
        }
        if is_detached {
            return Err(Error::new(
                Status::InvalidArg,
                "Detached ArrayBuffer-backed Uint8Array is not allowed",
            ));
        }

        if length == 0 {
            return Ok(Self(&[]));
        }
        if data.is_null() {
            return Err(Error::new(
                Status::InvalidArg,
                format!("Non-empty Uint8Array (length {length}) has null data pointer"),
            ));
        }

        // SAFETY: `napi_val` is a live `Uint8Array` backed by a non-shared, non-detached
        // `ArrayBuffer` on the single-threaded JS/V8 thread for the duration of this sync call,
        // `data` is non-null and valid for `length` bytes, and we never mutate through it.
        let slice = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) };
        Ok(Self(slice))
    }
}

#[napi(object)]
pub struct TypeLayout {
    pub size: u32,
    pub align: u32,
}

#[napi(object)]
pub struct VerifyBatchResult {
    pub meta_utf8: String,
    pub row_count: u32,
    pub zero_copy_aligned: bool,
    pub arrow_slice_mod64: u32,
    pub all_buffers_in_frame: bool,
    pub all_buffers_mod8: bool,
    pub all_buffers_mod64: bool,
    pub checked_buffer_count: u32,
    pub padding_bytes: u32,
    pub batch_count: u32,
    pub column_names: Vec<String>,
    pub column_types: Vec<String>,
    pub null_counts: Vec<u32>,
    pub column_values: Vec<Vec<Option<String>>>,
    pub buffer_addrs_mod64: Vec<u32>,
}

#[napi(object)]
pub struct VerifyRawMetaResult {
    pub meta_bytes: Uint8Array,
    pub meta_utf8: Option<String>,
    pub row_count: u32,
    pub zero_copy_aligned: bool,
    pub arrow_slice_mod64: u32,
    pub all_buffers_in_frame: bool,
    pub checked_buffer_count: u32,
}

#[napi(object)]
pub struct ConsumerStats {
    pub batches_processed: u32,
    pub total_rows: u32,
    pub zero_copy_aligned_count: u32,
    pub all_buffers_mod8_count: u32,
    pub all_buffers_mod64_count: u32,
    pub error_count: u32,
    pub first_error: Option<String>,
    pub consumer_thread_name: String,
    pub consumer_thread_id: String,
}

struct ConsumerHandle {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<ConsumerStats>>,
}

struct BufferStats {
    checked_buffers: usize,
    all_in_frame: bool,
    all_mod8: bool,
    all_mod64: bool,
    buffer_addrs_mod64: Vec<u32>,
}

impl BufferStats {
    fn new() -> Self {
        Self {
            checked_buffers: 0,
            all_in_frame: true,
            all_mod8: true,
            all_mod64: true,
            buffer_addrs_mod64: Vec::new(),
        }
    }
}

struct DecodedFrame {
    meta_bytes: Vec<u8>,
    row_count: u32,
    zero_copy_aligned: bool,
    arrow_slice_mod64: u32,
    all_buffers_in_frame: bool,
    all_buffers_mod8: bool,
    all_buffers_mod64: bool,
    checked_buffer_count: u32,
    padding_bytes: u32,
    batch_count: u32,
    column_names: Vec<String>,
    column_types: Vec<String>,
    null_counts: Vec<u32>,
    column_values: Vec<Vec<Option<String>>>,
    buffer_addrs_mod64: Vec<u32>,
}

fn inspect_buffer(
    buf: &Buffer,
    arrow_start: usize,
    arrow_end: usize,
    record_mods: bool,
    stats: &mut BufferStats,
) {
    if buf.is_empty() {
        return;
    }
    let ptr = buf.as_ptr() as usize;
    let end = ptr.saturating_add(buf.len());
    stats.checked_buffers += 1;
    if !(ptr >= arrow_start && end <= arrow_end) {
        stats.all_in_frame = false;
    }
    if ptr % 8 != 0 {
        stats.all_mod8 = false;
    }
    if ptr % TARGET_ALIGNMENT != 0 {
        stats.all_mod64 = false;
    }
    if record_mods {
        stats.buffer_addrs_mod64.push((ptr % TARGET_ALIGNMENT) as u32);
    }
}

fn inspect_array_data(
    data: &arrow_data::ArrayData,
    arrow_start: usize,
    arrow_end: usize,
    record_mods: bool,
    stats: &mut BufferStats,
) {
    if let Some(nulls) = data.nulls() {
        inspect_buffer(
            nulls.inner().inner(),
            arrow_start,
            arrow_end,
            record_mods,
            stats,
        );
    }
    for buf in data.buffers() {
        inspect_buffer(buf, arrow_start, arrow_end, record_mods, stats);
    }
    for child in data.child_data() {
        inspect_array_data(child, arrow_start, arrow_end, record_mods, stats);
    }
}

fn frame_ipc_bytes(meta: &[u8], arrow_ipc: &[u8], extra_misalign: usize) -> Result<Bytes> {
    let meta_len_u32 = u32::try_from(meta.len())
        .map_err(|_| Error::new(Status::InvalidArg, "metadata exceeds u32::MAX bytes"))?;
    let arrow_len_u32 = u32::try_from(arrow_ipc.len())
        .map_err(|_| Error::new(Status::InvalidArg, "arrow IPC payload exceeds u32::MAX bytes"))?;

    let unpadded_len = HEADER_LEN
        .checked_add(meta.len())
        .ok_or_else(|| Error::new(Status::InvalidArg, "frame header+meta length overflow"))?;
    let max_total_len = unpadded_len
        .checked_add(TARGET_ALIGNMENT - 1)
        .and_then(|v| v.checked_add(extra_misalign))
        .and_then(|v| v.checked_add(arrow_ipc.len()))
        .ok_or_else(|| Error::new(Status::InvalidArg, "frame total length overflow"))?;

    let mut buf = MutableBuffer::try_with_capacity(max_total_len)
        .map_err(|e| Error::from_reason(format!("failed to allocate aligned MutableBuffer: {e}")))?;

    let base_addr = buf.as_ptr() as usize;
    let align_rem = (base_addr + unpadded_len) % TARGET_ALIGNMENT;
    let pad_to_64 = (TARGET_ALIGNMENT - align_rem) % TARGET_ALIGNMENT;
    let total_pad = pad_to_64
        .checked_add(extra_misalign)
        .ok_or_else(|| Error::new(Status::InvalidArg, "padding length overflow"))?;
    let arrow_offset = unpadded_len
        .checked_add(total_pad)
        .ok_or_else(|| Error::new(Status::InvalidArg, "arrow offset overflow"))?;
    let arrow_offset_u32 = u32::try_from(arrow_offset)
        .map_err(|_| Error::new(Status::InvalidArg, "arrow offset exceeds u32::MAX"))?;

    debug_assert!(arrow_offset + arrow_ipc.len() <= buf.capacity());

    buf.extend_from_slice(&FRAME_MAGIC);
    buf.extend_from_slice(&meta_len_u32.to_le_bytes());
    buf.extend_from_slice(&arrow_offset_u32.to_le_bytes());
    buf.extend_from_slice(&arrow_len_u32.to_le_bytes());
    buf.extend_from_slice(meta);
    buf.extend_zeros(total_pad);
    buf.extend_from_slice(arrow_ipc);

    let final_base_addr = buf.as_ptr() as usize;
    if final_base_addr != base_addr {
        return Err(Error::from_reason(
            "unexpected reallocation moved MutableBuffer base pointer",
        ));
    }
    if extra_misalign == 0 && (final_base_addr + arrow_offset) % TARGET_ALIGNMENT != 0 {
        return Err(Error::from_reason(format!(
            "aligned framing invariant violated: (base + arrow_offset) % 64 = {}",
            (final_base_addr + arrow_offset) % TARGET_ALIGNMENT
        )));
    }

    let immutable: Buffer = buf.into();
    let frame: Bytes = immutable.into();
    if frame.as_ptr() as usize != final_base_addr {
        return Err(Error::from_reason(
            "Buffer -> bytes::Bytes conversion did not preserve backing pointer",
        ));
    }

    Ok(frame)
}

fn extract_column_values(batches: &[RecordBatch]) -> Vec<Vec<Option<String>>> {
    let Some(first) = batches.first() else {
        return Vec::new();
    };
    let num_cols = first.num_columns();
    let mut columns: Vec<Vec<Option<String>>> = (0..num_cols).map(|_| Vec::new()).collect();

    for batch in batches {
        for (col_idx, col) in batch.columns().iter().enumerate() {
            let out = &mut columns[col_idx];
            if let Some(arr) = col.as_any().downcast_ref::<StringArray>() {
                for row in 0..arr.len() {
                    if arr.is_null(row) {
                        out.push(None);
                    } else {
                        out.push(Some(arr.value(row).to_owned()));
                    }
                }
            } else if let Some(arr) = col.as_any().downcast_ref::<Float64Array>() {
                for row in 0..arr.len() {
                    if arr.is_null(row) {
                        out.push(None);
                    } else {
                        out.push(Some(arr.value(row).to_string()));
                    }
                }
            } else if let Some(arr) = col.as_any().downcast_ref::<Int32Array>() {
                for row in 0..arr.len() {
                    if arr.is_null(row) {
                        out.push(None);
                    } else {
                        out.push(Some(arr.value(row).to_string()));
                    }
                }
            } else if let Some(dict) = col.as_any().downcast_ref::<DictionaryArray<Int32Type>>()
                && let Some(values) = dict.values().as_any().downcast_ref::<StringArray>()
            {
                let keys = dict.keys();
                for row in 0..dict.len() {
                    if dict.is_null(row) {
                        out.push(None);
                    } else {
                        let key = keys.value(row) as usize;
                        out.push(Some(values.value(key).to_owned()));
                    }
                }
            } else {
                for row in 0..col.len() {
                    if col.is_null(row) {
                        out.push(None);
                    } else {
                        out.push(Some(format!("<{}>", col.data_type())));
                    }
                }
            }
        }
    }
    columns
}

fn decode_frame_core(
    frame: Bytes,
    require_alignment: bool,
    include_details: bool,
) -> Result<DecodedFrame> {
    if frame.len() < HEADER_LEN {
        return Err(Error::from_reason("framed payload shorter than 16-byte header"));
    }
    if frame[0..4] != FRAME_MAGIC {
        return Err(Error::from_reason("invalid frame magic"));
    }

    let meta_len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
    let arrow_offset = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]) as usize;
    let arrow_len = u32::from_le_bytes([frame[12], frame[13], frame[14], frame[15]]) as usize;

    let meta_end = HEADER_LEN
        .checked_add(meta_len)
        .ok_or_else(|| Error::from_reason("meta_end overflow"))?;
    let arrow_end_offset = arrow_offset
        .checked_add(arrow_len)
        .ok_or_else(|| Error::from_reason("arrow_end_offset overflow"))?;

    if meta_end > arrow_offset || arrow_end_offset > frame.len() {
        return Err(Error::from_reason("corrupt frame offsets"));
    }

    let padding_bytes = arrow_offset - meta_end;
    let meta_bytes = if include_details {
        frame[HEADER_LEN..meta_end].to_vec()
    } else {
        Vec::new()
    };

    let frame_start = frame.as_ptr() as usize;
    let frame_end = frame_start.saturating_add(frame.len());

    let arrow_bytes = frame.slice(arrow_offset..arrow_end_offset);
    let arrow_start = arrow_bytes.as_ptr() as usize;
    let arrow_end = arrow_start.saturating_add(arrow_bytes.len());
    let arrow_slice_mod64 = arrow_start % TARGET_ALIGNMENT;

    let mut arrow_buf: Buffer = arrow_bytes.into();
    let buffer_preserved_ptr =
        arrow_buf.as_ptr() as usize == arrow_start && arrow_start >= frame_start && arrow_end <= frame_end;

    let mut decoder = StreamDecoder::new().with_require_alignment(require_alignment);
    let mut batches = Vec::new();
    while !arrow_buf.is_empty() {
        if let Some(batch) = decoder
            .decode(&mut arrow_buf)
            .map_err(|e| Error::from_reason(format!("arrow-rs StreamDecoder error: {e}")))?
        {
            batches.push(batch);
        }
    }
    decoder
        .finish()
        .map_err(|e| Error::from_reason(format!("arrow-rs StreamDecoder finish error: {e}")))?;

    let mut stats = BufferStats::new();
    let mut total_rows: usize = 0;
    let mut null_counts: Vec<usize> = batches
        .first()
        .map(|b| vec![0; b.num_columns()])
        .unwrap_or_default();

    for batch in &batches {
        total_rows += batch.num_rows();
        for (idx, col) in batch.columns().iter().enumerate() {
            if idx < null_counts.len() {
                null_counts[idx] += col.null_count();
            }
            inspect_array_data(&col.to_data(), arrow_start, arrow_end, include_details, &mut stats);
        }
    }

    let zero_copy_aligned =
        buffer_preserved_ptr && arrow_slice_mod64 == 0 && stats.checked_buffers > 0 && stats.all_in_frame;

    let (column_names, column_types, column_values) = if include_details {
        let names = batches
            .first()
            .map(|b| {
                b.schema()
                    .fields()
                    .iter()
                    .map(|f| f.name().clone())
                    .collect()
            })
            .unwrap_or_default();
        let types = batches
            .first()
            .map(|b| {
                b.schema()
                    .fields()
                    .iter()
                    .map(|f| f.data_type().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let values = extract_column_values(&batches);
        (names, types, values)
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };

    Ok(DecodedFrame {
        meta_bytes,
        row_count: u32::try_from(total_rows).unwrap_or(u32::MAX),
        zero_copy_aligned,
        arrow_slice_mod64: arrow_slice_mod64 as u32,
        all_buffers_in_frame: stats.all_in_frame,
        all_buffers_mod8: stats.all_mod8,
        all_buffers_mod64: stats.all_mod64,
        checked_buffer_count: u32::try_from(stats.checked_buffers).unwrap_or(u32::MAX),
        padding_bytes: u32::try_from(padding_bytes).unwrap_or(u32::MAX),
        batch_count: u32::try_from(batches.len()).unwrap_or(u32::MAX),
        column_names,
        column_types,
        null_counts: null_counts
            .into_iter()
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
            .collect(),
        column_values,
        buffer_addrs_mod64: stats.buffer_addrs_mod64,
    })
}

#[napi]
pub fn arrow_buffer_alignment() -> u32 {
    arrow_buffer::alloc::ALIGNMENT as u32
}

#[napi]
pub fn current_thread_id() -> String {
    format!("{:?}", thread::current().id())
}

#[napi]
pub fn interval_month_day_nano_layout() -> TypeLayout {
    TypeLayout {
        size: size_of::<IntervalMonthDayNano>() as u32,
        align: align_of::<IntervalMonthDayNano>() as u32,
    }
}

#[napi]
pub fn decimal128_layout() -> TypeLayout {
    TypeLayout {
        size: size_of::<i128>() as u32,
        align: align_of::<i128>() as u32,
    }
}

/// Diagnostic probe showing upstream `napi 3.17.0`'s built-in `FromNapiValue for &[u8]` behavior.
/// Only used by the negative-control test in `tests/ipc.test.ts` to verify whether upstream
/// `&[u8]` accepts a `SharedArrayBuffer`-backed `Uint8Array` (whereas `MockQueue` rejects it).
#[napi]
pub fn probe_raw_napi_slice_len(buf: &[u8]) -> u32 {
    buf.len() as u32
}

#[napi]
pub struct MockQueue {
    tx: Sender<Bytes>,
    rx: Receiver<Bytes>,
    cap: usize,
    consumer: Mutex<Option<ConsumerHandle>>,
}

impl Drop for MockQueue {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.consumer.lock()
            && let Some(mut handle) = guard.take()
        {
            handle.stop_flag.store(true, Ordering::Release);
            if let Some(jh) = handle.join_handle.take() {
                let _ = jh.join();
            }
        }
    }
}

#[napi]
impl MockQueue {
    #[napi(constructor)]
    pub fn new(capacity: u32) -> Result<Self> {
        if capacity == 0 {
            return Err(Error::new(
                Status::InvalidArg,
                "MockQueue capacity must be greater than zero",
            ));
        }
        let cap = capacity as usize;
        let (tx, rx) = crossbeam_channel::bounded::<Bytes>(cap);
        Ok(Self {
            tx,
            rx,
            cap,
            consumer: Mutex::new(None),
        })
    }

    #[napi]
    pub fn try_publish_ipc_bytes(
        &self,
        #[napi(ts_arg_type = "Uint8Array")] meta: UnsharedUint8Slice<'_>,
        #[napi(ts_arg_type = "Uint8Array")] arrow_ipc: UnsharedUint8Slice<'_>,
    ) -> Result<bool> {
        if self.tx.is_full() {
            return Ok(false);
        }
        let frame = frame_ipc_bytes(&meta, &arrow_ipc, 0)?;
        match self.tx.try_send(frame) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => {
                Err(Error::from_reason("MockQueue receiver disconnected"))
            }
        }
    }

    /// Negative-control helper: frames the payload with an intentional extra misalignment offset
    /// (`extra_misalign_offset` bytes past the 64-byte boundary) so `verifyNextBatch` exercises the
    /// exact same decode path against a deliberately misaligned Arrow IPC slice.
    #[napi]
    pub fn try_publish_misaligned_ipc_bytes(
        &self,
        #[napi(ts_arg_type = "Uint8Array")] meta: UnsharedUint8Slice<'_>,
        #[napi(ts_arg_type = "Uint8Array")] arrow_ipc: UnsharedUint8Slice<'_>,
        extra_misalign_offset: u32,
    ) -> Result<bool> {
        if self.tx.is_full() {
            return Ok(false);
        }
        let frame = frame_ipc_bytes(&meta, &arrow_ipc, extra_misalign_offset as usize)?;
        match self.tx.try_send(frame) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => {
                Err(Error::from_reason("MockQueue receiver disconnected"))
            }
        }
    }

    #[napi]
    pub fn verify_next_batch(&self, require_alignment: Option<bool>) -> Result<VerifyBatchResult> {
        let frame = match self.rx.try_recv() {
            Ok(f) => f,
            Err(TryRecvError::Empty) => {
                return Err(Error::from_reason("MockQueue is empty"));
            }
            Err(TryRecvError::Disconnected) => {
                return Err(Error::from_reason("MockQueue sender disconnected"));
            }
        };
        let decoded = decode_frame_core(frame, require_alignment.unwrap_or(true), true)?;
        let meta_utf8 = String::from_utf8(decoded.meta_bytes)
            .map_err(|e| Error::from_reason(format!("metadata is not valid UTF-8: {e}")))?;

        Ok(VerifyBatchResult {
            meta_utf8,
            row_count: decoded.row_count,
            zero_copy_aligned: decoded.zero_copy_aligned,
            arrow_slice_mod64: decoded.arrow_slice_mod64,
            all_buffers_in_frame: decoded.all_buffers_in_frame,
            all_buffers_mod8: decoded.all_buffers_mod8,
            all_buffers_mod64: decoded.all_buffers_mod64,
            checked_buffer_count: decoded.checked_buffer_count,
            padding_bytes: decoded.padding_bytes,
            batch_count: decoded.batch_count,
            column_names: decoded.column_names,
            column_types: decoded.column_types,
            null_counts: decoded.null_counts,
            column_values: decoded.column_values,
            buffer_addrs_mod64: decoded.buffer_addrs_mod64,
        })
    }

    /// Pops and verifies the next batch while returning raw metadata bytes without requiring UTF-8.
    #[napi]
    pub fn verify_next_batch_raw_meta(
        &self,
        require_alignment: Option<bool>,
    ) -> Result<VerifyRawMetaResult> {
        let frame = match self.rx.try_recv() {
            Ok(f) => f,
            Err(TryRecvError::Empty) => {
                return Err(Error::from_reason("MockQueue is empty"));
            }
            Err(TryRecvError::Disconnected) => {
                return Err(Error::from_reason("MockQueue sender disconnected"));
            }
        };
        let decoded = decode_frame_core(frame, require_alignment.unwrap_or(true), true)?;
        let meta_utf8 = std::str::from_utf8(&decoded.meta_bytes)
            .ok()
            .map(ToOwned::to_owned);
        Ok(VerifyRawMetaResult {
            meta_bytes: Uint8Array::new(decoded.meta_bytes),
            meta_utf8,
            row_count: decoded.row_count,
            zero_copy_aligned: decoded.zero_copy_aligned,
            arrow_slice_mod64: decoded.arrow_slice_mod64,
            all_buffers_in_frame: decoded.all_buffers_in_frame,
            checked_buffer_count: decoded.checked_buffer_count,
        })
    }

    /// Drains all currently queued frames without decoding them; used by raw payload-size sweeps.
    #[napi]
    pub fn drain_raw(&self) -> u32 {
        let mut count: u32 = 0;
        while self.rx.try_recv().is_ok() {
            count = count.saturating_add(1);
        }
        count
    }

    /// Starts a dedicated Rust OS background thread (`std::thread::spawn`) that drains and
    /// verifies every framed batch using `StreamDecoder::with_require_alignment(true)`.
    /// Optional `delay_micros` simulates downstream collector work so bounded-queue backpressure
    /// exercises `tryPublishIpcBytes` returning `false`.
    #[napi]
    pub fn start_consumer(&self, delay_micros: Option<u32>) -> Result<()> {
        let mut guard = self
            .consumer
            .lock()
            .map_err(|_| Error::from_reason("consumer mutex poisoned"))?;
        if guard.is_some() {
            return Err(Error::from_reason("background consumer is already running"));
        }

        let rx = self.rx.clone();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let delay = Duration::from_micros(u64::from(delay_micros.unwrap_or(0)));

        let join_handle = thread::Builder::new()
            .name("p4-loopback-consumer".to_owned())
            .spawn(move || {
                let thread_name = thread::current()
                    .name()
                    .unwrap_or("unnamed")
                    .to_owned();
                let thread_id = format!("{:?}", thread::current().id());

                let mut batches_processed: u32 = 0;
                let mut total_rows: u32 = 0;
                let mut zero_copy_aligned_count: u32 = 0;
                let mut all_buffers_mod8_count: u32 = 0;
                let mut all_buffers_mod64_count: u32 = 0;
                let mut error_count: u32 = 0;
                let mut first_error: Option<String> = None;

                loop {
                    match rx.recv_timeout(Duration::from_millis(2)) {
                        Ok(frame) => {
                            match decode_frame_core(frame, true, false) {
                                Ok(res) => {
                                    batches_processed = batches_processed.saturating_add(1);
                                    total_rows = total_rows.saturating_add(res.row_count);
                                    if res.zero_copy_aligned {
                                        zero_copy_aligned_count =
                                            zero_copy_aligned_count.saturating_add(1);
                                    }
                                    if res.all_buffers_mod8 {
                                        all_buffers_mod8_count =
                                            all_buffers_mod8_count.saturating_add(1);
                                    }
                                    if res.all_buffers_mod64 {
                                        all_buffers_mod64_count =
                                            all_buffers_mod64_count.saturating_add(1);
                                    }
                                }
                                Err(err) => {
                                    error_count = error_count.saturating_add(1);
                                    if first_error.is_none() {
                                        first_error = Some(err.reason);
                                    }
                                }
                            }
                            if !delay.is_zero() {
                                thread::sleep(delay);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if stop_clone.load(Ordering::Acquire) {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }

                ConsumerStats {
                    batches_processed,
                    total_rows,
                    zero_copy_aligned_count,
                    all_buffers_mod8_count,
                    all_buffers_mod64_count,
                    error_count,
                    first_error,
                    consumer_thread_name: thread_name,
                    consumer_thread_id: thread_id,
                }
            })
            .map_err(|e| Error::from_reason(format!("failed to spawn consumer thread: {e}")))?;

        *guard = Some(ConsumerHandle {
            stop_flag,
            join_handle: Some(join_handle),
        });
        Ok(())
    }

    #[napi]
    pub fn stop_consumer(&self) -> Result<ConsumerStats> {
        let handle = {
            let mut guard = self
                .consumer
                .lock()
                .map_err(|_| Error::from_reason("consumer mutex poisoned"))?;
            guard
                .take()
                .ok_or_else(|| Error::from_reason("no background consumer is running"))?
        };
        handle.stop_flag.store(true, Ordering::Release);
        let jh = handle
            .join_handle
            .ok_or_else(|| Error::from_reason("consumer join handle missing"))?;
        jh.join()
            .map_err(|_| Error::from_reason("background consumer thread panicked"))
    }

    #[napi]
    pub fn len(&self) -> u32 {
        self.tx.len() as u32
    }

    #[napi]
    pub fn capacity(&self) -> u32 {
        self.cap as u32
    }

    #[napi]
    pub fn is_full(&self) -> bool {
        self.tx.is_full()
    }

    #[napi]
    pub fn is_empty(&self) -> bool {
        self.tx.is_empty()
    }
}
