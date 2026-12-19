use std::io::Write;

use arrow_array::{Array, RecordBatch};
use arrow_buffer::Buffer;
use arrow_ipc::reader::StreamDecoder;
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_ipc::MetadataVersion;

use crate::error::{IpcError, Result};

/// Required Arrow IPC buffer alignment in bytes.
pub const ARROW_ALIGNMENT: usize = 64;

/// Build 64-byte aligned Arrow IPC V5 write options.
pub fn ipc_write_options() -> Result<IpcWriteOptions> {
    Ok(IpcWriteOptions::try_new(
        ARROW_ALIGNMENT,
        false,
        MetadataVersion::V5,
    )?)
}

/// Encode a single `RecordBatch` into a self-contained Arrow IPC stream
/// (schema message + batch message + EOS marker) with 64-byte buffer alignment,
/// writing into `sink`.
pub fn encode_batch_to_writer<W: Write>(sink: W, batch: &RecordBatch) -> Result<()> {
    let options = ipc_write_options()?;
    let mut writer = StreamWriter::try_new_with_options(sink, batch.schema_ref(), options)?;
    writer.write(batch)?;
    writer.finish()?;
    Ok(())
}

/// Encode a single `RecordBatch` into a reusable `Vec<u8>` buffer (clearing
/// existing bytes while retaining capacity).
pub fn encode_batch_into_vec(buf: &mut Vec<u8>, batch: &RecordBatch) -> Result<()> {
    buf.clear();
    encode_batch_to_writer(buf, batch)
}

/// Decode a single `RecordBatch` from an Arrow `Buffer` with strict alignment
/// enforcement (`.with_require_alignment(true)`).
///
/// The input `buffer` base pointer must be 64-byte aligned so that every
/// internal IPC buffer offset (which `StreamWriter` pads to 64-byte multiples)
/// lands on a 64-byte boundary and decodes zero-copy.
pub fn decode_single_batch_aligned(mut buffer: Buffer) -> Result<RecordBatch> {
    let base_ptr = buffer.as_ptr() as usize;
    if base_ptr % ARROW_ALIGNMENT != 0 {
        return Err(IpcError::Protocol(format!(
            "Arrow IPC input buffer is not {ARROW_ALIGNMENT}-byte aligned: ptr={base_ptr:#x}"
        )));
    }

    let mut decoder = StreamDecoder::new().with_require_alignment(true);
    let mut decoded = None;

    while !buffer.is_empty() {
        if let Some(batch) = decoder.decode(&mut buffer)? {
            if decoded.is_some() {
                return Err(IpcError::Protocol(
                    "expected a single RecordBatch per IPC frame, got multiple".to_string(),
                ));
            }
            decoded = Some(batch);
        }
    }
    decoder.finish()?;

    decoded.ok_or_else(|| {
        IpcError::Protocol("Arrow IPC stream ended without a RecordBatch".to_string())
    })
}

/// Inspect every non-empty buffer inside `batch` (including validity bitmaps
/// and nested child arrays) and assert:
/// 1. At least one non-empty buffer was inspected (when the batch has columns/rows).
/// 2. Every buffer pointer is 64-byte aligned.
/// 3. If `expected_range` is `Some((start, end))`, every buffer slice lies
///    strictly inside `[start, end)` — proving zero-copy decoding directly from
///    that mapped memory range.
pub fn verify_batch_buffers(
    batch: &RecordBatch,
    expected_range: Option<(usize, usize)>,
) -> Result<usize> {
    let mut checked_buffers = 0usize;
    for (col_idx, col) in batch.columns().iter().enumerate() {
        let mut stack = vec![col.to_data()];
        while let Some(data) = stack.pop() {
            if let Some(nulls) = data.nulls() {
                check_buffer(
                    nulls.buffer(),
                    col_idx,
                    "null_bitmap",
                    expected_range,
                    &mut checked_buffers,
                )?;
            }
            for (buf_idx, buf) in data.buffers().iter().enumerate() {
                check_buffer(
                    buf,
                    col_idx,
                    &format!("buffer[{buf_idx}]"),
                    expected_range,
                    &mut checked_buffers,
                )?;
            }
            for child in data.child_data() {
                stack.push(child.clone());
            }
        }
    }

    if batch.num_columns() > 0 && batch.num_rows() > 0 && checked_buffers == 0 {
        return Err(IpcError::Protocol(
            "expected at least one non-empty Arrow buffer in non-empty RecordBatch".to_string(),
        ));
    }

    Ok(checked_buffers)
}

fn check_buffer(
    buf: &Buffer,
    col_idx: usize,
    label: &str,
    expected_range: Option<(usize, usize)>,
    checked_buffers: &mut usize,
) -> Result<()> {
    if buf.is_empty() {
        return Ok(());
    }
    let ptr = buf.as_ptr() as usize;
    let end = ptr.checked_add(buf.len()).ok_or_else(|| {
        IpcError::Protocol(format!("buffer pointer overflow on col {col_idx} {label}"))
    })?;

    if ptr % ARROW_ALIGNMENT != 0 {
        return Err(IpcError::Protocol(format!(
            "col {col_idx} {label} pointer {ptr:#x} is not {ARROW_ALIGNMENT}-byte aligned"
        )));
    }

    if let Some((map_start, map_end)) = expected_range {
        if ptr < map_start || end > map_end {
            return Err(IpcError::Protocol(format!(
                "zero-copy violation on col {col_idx} {label}: buffer [{ptr:#x}, {end:#x}) is outside mapped range [{map_start:#x}, {map_end:#x})"
            )));
        }
    }

    *checked_buffers += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow_array::{Float64Array, Int64Array};
    use arrow_buffer::MutableBuffer;
    use arrow_schema::{DataType, Field, Schema};

    use super::*;

    fn sample_batch() -> RecordBatch {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("val", DataType::Float64, false),
        ]));
        let ids = Int64Array::from_iter_values(0..128);
        let vals = Float64Array::from_iter_values((0..128).map(|i| i as f64 * 1.5));
        RecordBatch::try_new(schema, vec![Arc::new(ids), Arc::new(vals)]).unwrap()
    }

    #[test]
    fn require_alignment_rejects_unaligned_stream() {
        let batch = sample_batch();
        let mut raw = Vec::new();
        encode_batch_into_vec(&mut raw, &batch).unwrap();

        // Copy into a 64-byte aligned MutableBuffer with a 1-byte leading shift.
        let mut aligned = MutableBuffer::with_capacity(raw.len() + 1);
        aligned.push(0u8);
        aligned.extend_from_slice(&raw);
        let shifted = Buffer::from(aligned).slice(1);
        assert_eq!(shifted.as_ptr() as usize % ARROW_ALIGNMENT, 1);

        // Verify raw StreamDecoder::with_require_alignment(true) itself rejects
        // the misaligned Int64/Float64 buffers (not just our base_ptr guard).
        let mut decoder = StreamDecoder::new().with_require_alignment(true);
        let mut cursor = shifted.clone();
        let mut err_seen = false;
        while !cursor.is_empty() {
            match decoder.decode(&mut cursor) {
                Ok(_) => {}
                Err(_) => {
                    err_seen = true;
                    break;
                }
            }
        }
        assert!(
            err_seen,
            "StreamDecoder::with_require_alignment(true) must reject 1-byte-shifted IPC buffers"
        );

        // And our wrapper rejects it as well.
        assert!(decode_single_batch_aligned(shifted).is_err());
    }

    #[test]
    fn require_alignment_accepts_8_mod_64_while_crate_rejects_it() {
        let batch = sample_batch();
        let mut raw = Vec::new();
        encode_batch_into_vec(&mut raw, &batch).unwrap();

        // Copy into a 64-byte aligned MutableBuffer with an 8-byte leading shift.
        let mut aligned = MutableBuffer::with_capacity(raw.len() + 8);
        aligned.extend_from_slice(&[0u8; 8]);
        aligned.extend_from_slice(&raw);
        let shifted = Buffer::from(aligned).slice(8);
        assert_eq!(shifted.as_ptr() as usize % ARROW_ALIGNMENT, 8);

        // Passing the 8-mod-64 buffer straight to Arrow's StreamDecoder with
        // `.with_require_alignment(true)` decodes `Int64`/`Float64` without
        // error (enforcing native element alignment rather than 64 bytes).
        let mut decoder = StreamDecoder::new().with_require_alignment(true);
        let mut cursor = shifted.clone();
        let mut decoded = None;
        while !cursor.is_empty() {
            if let Some(b) = decoder
                .decode(&mut cursor)
                .expect("StreamDecoder::with_require_alignment(true) accepts 8-mod-64 Int64/Float64")
            {
                decoded = Some(b);
            }
        }
        decoder.finish().unwrap();
        let decoded = decoded.expect("expected decoded batch from 8-mod-64 buffer");
        assert_eq!(decoded, batch);

        // Our crate's own 64-byte pointer checks reject both the decoded column
        // buffers and the 8-mod-64 input buffer.
        assert!(
            verify_batch_buffers(&decoded, None).is_err(),
            "verify_batch_buffers must reject 8-mod-64 column pointers"
        );
        assert!(
            decode_single_batch_aligned(shifted).is_err(),
            "decode_single_batch_aligned must reject 8-mod-64 input buffer"
        );
    }
}
