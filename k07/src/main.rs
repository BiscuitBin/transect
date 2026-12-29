use std::alloc::{self, Layout};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Arc;

use arrow_array::{
    Array, Decimal128Array, Float64Array, Int32Array, RecordBatch, StringArray,
};
use arrow_buffer::{Buffer, MutableBuffer};
use arrow_data::ArrayData;
use arrow_ipc::reader::StreamDecoder;
use arrow_ipc::writer::StreamWriter;
use arrow_schema::{ArrowError, DataType, Field, Schema};

const ROW_COUNTS: [usize; 9] = [1, 2, 3, 4, 5, 7, 9, 16, 17];
const OFFSETS: [usize; 3] = [0, 8, 1];

struct AlignedAlloc {
    ptr: NonNull<u8>,
    layout: Layout,
}

// SAFETY: AlignedAlloc owns its heap allocation exclusively until Drop via Arc.
unsafe impl Send for AlignedAlloc {}
// SAFETY: AlignedAlloc provides immutable read access after construction until Drop.
unsafe impl Sync for AlignedAlloc {}

impl Drop for AlignedAlloc {
    fn drop(&mut self) {
        // SAFETY: self.ptr was allocated with self.layout in AlignedAlloc::new.
        unsafe {
            alloc::dealloc(self.ptr.as_ptr(), self.layout);
        }
    }
}

fn make_custom_aligned_buffer(bytes: &[u8], offset: usize) -> (Buffer, usize, usize) {
    assert!(offset < 64);
    let total = bytes.len() + 64;
    let layout = Layout::from_size_align(total, 64).expect("valid layout");
    // SAFETY: total >= 64 > 0 and layout is valid.
    let raw = unsafe { alloc::alloc_zeroed(layout) };
    let base = NonNull::new(raw).expect("allocation failed");
    assert_eq!((base.as_ptr() as usize) % 64, 0, "base not 64-byte aligned");

    // SAFETY: offset + bytes.len() <= total.
    let dst = unsafe { base.as_ptr().add(offset) };
    // SAFETY: src and dst do not overlap and dst has bytes.len() writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
    }

    let owner = Arc::new(AlignedAlloc { ptr: base, layout });
    let start_nonnull = NonNull::new(dst).expect("non-null");
    // SAFETY: start_nonnull is valid for bytes.len() bytes for the lifetime of owner.
    let buf = unsafe { Buffer::from_custom_allocation(start_nonnull, bytes.len(), owner) };
    let start_addr = buf.as_ptr() as usize;
    assert_eq!(
        start_addr % 64,
        offset,
        "buffer start address mod 64 mismatch"
    );
    assert_eq!(buf.len(), bytes.len());
    (buf, start_addr, bytes.len())
}

fn make_sliced_aligned_buffer(bytes: &[u8], offset: usize) -> (Buffer, usize, usize) {
    assert!(offset < 64);
    let mut mb = MutableBuffer::new(bytes.len() + 64);
    mb.extend_from_slice(&vec![0u8; offset]);
    mb.extend_from_slice(bytes);
    let full = Buffer::from(mb);
    assert_eq!(
        (full.as_ptr() as usize) % 64,
        0,
        "MutableBuffer base not 64-byte aligned"
    );
    let sliced = full.slice_with_length(offset, bytes.len());
    let start_addr = sliced.as_ptr() as usize;
    assert_eq!(
        start_addr % 64,
        offset,
        "sliced buffer start address mod 64 mismatch"
    );
    (sliced, start_addr, bytes.len())
}

fn decode_stream(
    mut buf: Buffer,
    require_alignment: bool,
) -> Result<Vec<RecordBatch>, ArrowError> {
    let mut decoder = StreamDecoder::new().with_require_alignment(require_alignment);
    let mut batches = Vec::new();
    while let Some(batch) = decoder.decode(&mut buf)? {
        batches.push(batch);
    }
    decoder.finish()?;
    Ok(batches)
}

#[derive(Debug, Default)]
struct ZeroCopyReport {
    non_empty_in_range: usize,
    non_empty_out_of_range: usize,
    zero_len_total: usize,
    zero_len_in_range: usize,
    out_of_range_details: Vec<String>,
}

fn walk_array_data(
    col_name: &str,
    data: &ArrayData,
    start_addr: usize,
    ipc_len: usize,
    report: &mut ZeroCopyReport,
) {
    let end_addr = start_addr + ipc_len;
    if let Some(nulls) = data.nulls() {
        let buf = nulls.inner().inner();
        check_one_buffer(
            &format!("{col_name}.nulls"),
            buf,
            start_addr,
            end_addr,
            report,
        );
    }
    for (idx, buf) in data.buffers().iter().enumerate() {
        check_one_buffer(
            &format!("{col_name}.buf[{idx}]"),
            buf,
            start_addr,
            end_addr,
            report,
        );
    }
    for (idx, child) in data.child_data().iter().enumerate() {
        walk_array_data(
            &format!("{col_name}.child[{idx}]"),
            child,
            start_addr,
            ipc_len,
            report,
        );
    }
}

fn check_one_buffer(
    label: &str,
    buf: &Buffer,
    start_addr: usize,
    end_addr: usize,
    report: &mut ZeroCopyReport,
) {
    let ptr = buf.as_ptr() as usize;
    let len = buf.len();
    if len == 0 {
        report.zero_len_total += 1;
        if ptr >= start_addr && ptr <= end_addr {
            report.zero_len_in_range += 1;
        }
    } else if ptr >= start_addr && ptr.saturating_add(len) <= end_addr {
        report.non_empty_in_range += 1;
    } else {
        report.non_empty_out_of_range += 1;
        report.out_of_range_details.push(format!(
            "{label}: ptr=0x{ptr:x} len={len} outside [0x{start_addr:x}, 0x{end_addr:x})"
        ));
    }
}

fn check_zero_copy(batch: &RecordBatch, start_addr: usize, ipc_len: usize) -> ZeroCopyReport {
    let mut report = ZeroCopyReport::default();
    let schema = batch.schema();
    for (i, col) in batch.columns().iter().enumerate() {
        let name = schema.field(i).name();
        walk_array_data(name, &col.to_data(), start_addr, ipc_len, &mut report);
    }
    report
}

fn verify_batch_values(name: &str, shape: usize, expected_rows: usize, batches: &[RecordBatch]) {
    assert_eq!(
        batches.len(),
        1,
        "{name}: expected 1 batch, got {}",
        batches.len()
    );
    let batch = &batches[0];
    assert_eq!(
        batch.num_rows(),
        expected_rows,
        "{name}: row count mismatch"
    );

    if shape == 0 {
        assert_eq!(batch.num_columns(), 3, "{name}: expected 3 cols");
        let s = batch
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("col 0 Utf8");
        let f = batch
            .column(1)
            .as_any()
            .downcast_ref::<Float64Array>()
            .expect("col 1 Float64");
        let i_col = batch
            .column(2)
            .as_any()
            .downcast_ref::<Int32Array>()
            .expect("col 2 Int32");
        let exp_s = [Some("row-0"), None, Some("row-2"), Some("row-3"), None];
        let exp_f = [Some(1.5), Some(2.5), None, Some(4.5), Some(5.5)];
        let exp_i = [Some(10), None, Some(30), Some(40), Some(50)];
        for r in 0..5 {
            assert_eq!(if s.is_null(r) { None } else { Some(s.value(r)) }, exp_s[r]);
            assert_eq!(if f.is_null(r) { None } else { Some(f.value(r)) }, exp_f[r]);
            assert_eq!(
                if i_col.is_null(r) {
                    None
                } else {
                    Some(i_col.value(r))
                },
                exp_i[r]
            );
        }
        return;
    }

    match shape {
        1 => {
            assert_eq!(batch.num_columns(), 1);
        }
        2 => {
            assert_eq!(batch.num_columns(), 2);
            let idx = batch
                .column(0)
                .as_any()
                .downcast_ref::<Int32Array>()
                .expect("shape 2 col 0 Int32");
            assert_eq!(idx.null_count(), 0);
            for r in 0..expected_rows {
                assert_eq!(idx.value(r), r as i32);
            }
        }
        3 => {
            assert_eq!(batch.num_columns(), 2);
            let lbl = batch
                .column(0)
                .as_any()
                .downcast_ref::<StringArray>()
                .expect("shape 3 col 0 Utf8");
            assert_eq!(lbl.null_count(), 0);
            for r in 0..expected_rows {
                assert_eq!(lbl.value(r), format!("row-{r}"));
            }
        }
        _ => unreachable!(),
    }

    let dec = batch
        .column(batch.num_columns() - 1)
        .as_any()
        .downcast_ref::<Decimal128Array>()
        .expect("last col Decimal128");
    assert_eq!(
        dec.data_type(),
        &DataType::Decimal128(20, 2),
        "{name}: decimal type mismatch"
    );
    for r in 0..expected_rows {
        if (r + 1) % 4 == 0 {
            assert!(dec.is_null(r), "{name}: row {r} should be null");
        } else {
            assert!(!dec.is_null(r), "{name}: row {r} should be non-null");
            let expected = (100 * r + 25) as i128;
            assert_eq!(
                dec.value(r),
                expected,
                "{name}: row {r} decimal value mismatch"
            );
        }
    }
}

fn build_rust_control_stream() -> Vec<u8> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("idx", DataType::Int32, true),
        Field::new("dec", DataType::Decimal128(20, 2), true),
    ]));
    let idx = Arc::new(Int32Array::from(vec![0, 1, 2, 3, 4]));
    let dec_vals: Vec<Option<i128>> = (0..5)
        .map(|i| {
            if (i + 1) % 4 == 0 {
                None
            } else {
                Some((100 * i + 25) as i128)
            }
        })
        .collect();
    let dec = Arc::new(
        Decimal128Array::from(dec_vals)
            .with_precision_and_scale(20, 2)
            .expect("valid decimal"),
    );
    let batch = RecordBatch::try_new(schema.clone(), vec![idx, dec]).expect("valid batch");
    let mut out = Vec::new();
    {
        let mut writer = StreamWriter::try_new(&mut out, &schema).expect("writer");
        writer.write(&batch).expect("write");
        writer.finish().expect("finish");
    }
    out
}

fn inspect_ipc_stream_layout(name: &str, bytes: &[u8]) {
    let mut pos = 0usize;
    let mut msg_idx = 0usize;
    while pos + 4 <= bytes.len() {
        let word = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
        let meta_len = if word == 0xFFFF_FFFF {
            pos += 4;
            if pos + 4 > bytes.len() {
                break;
            }
            let l = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            l
        } else {
            pos += 4;
            word as usize
        };
        if meta_len == 0 {
            println!("  layout {name}: msg[{msg_idx}] EOS at byte {pos} (stream len={})", bytes.len());
            break;
        }
        let meta_start = pos;
        let meta_slice = &bytes[meta_start..meta_start + meta_len];
        let body_start = meta_start + meta_len;
        let msg = arrow_ipc::root_as_message(meta_slice).expect("valid flatbuffers message");
        let body_len = msg.bodyLength() as usize;
        if let Some(rb) = msg.header_as_record_batch() {
            let mut buf_desc = Vec::new();
            if let Some(bufs) = rb.buffers() {
                for (bi, b) in bufs.iter().enumerate() {
                    let abs_off = body_start + b.offset() as usize;
                    buf_desc.push(format!(
                        "b{bi}(off={},len={},abs={},%8={},%16={},%64={})",
                        b.offset(),
                        b.length(),
                        abs_off,
                        abs_off % 8,
                        abs_off % 16,
                        abs_off % 64
                    ));
                }
            }
            println!(
                "  layout {name}: msg[{msg_idx}] RecordBatch meta_len={meta_len} body_start={body_start}(%8={},%16={},%64={}) body_len={body_len} buffers=[{}]",
                body_start % 8,
                body_start % 16,
                body_start % 64,
                buf_desc.join(", ")
            );
        } else {
            println!(
                "  layout {name}: msg[{msg_idx}] header={:?} meta_len={meta_len} body_start={body_start} body_len={body_len}",
                msg.header_type()
            );
        }
        pos = body_start + body_len;
        msg_idx += 1;
    }
}

struct TableSpec {
    name: String,
    shape: usize,
    rows: usize,
    bytes: Vec<u8>,
}

fn load_tables(streams_dir: &PathBuf) -> Vec<TableSpec> {
    let mut specs = Vec::new();
    for shape in [1usize, 2, 3] {
        for rows in ROW_COUNTS {
            let name = format!("shape{shape}_rows{rows:02}");
            let path = streams_dir.join(format!("{name}.ipc"));
            let bytes = fs::read(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            specs.push(TableSpec {
                name,
                shape,
                rows,
                bytes,
            });
        }
    }
    let no_dec_path = streams_dir.join("no_decimal.ipc");
    let no_dec_bytes = fs::read(&no_dec_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", no_dec_path.display()));
    specs.push(TableSpec {
        name: "no_decimal".to_string(),
        shape: 0,
        rows: 5,
        bytes: no_dec_bytes,
    });
    specs
}

fn main() {
    let streams_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("k07/streams"));
    println!("k07_streams_dir: {}", streams_dir.display());
    let tables = load_tables(&streams_dir);
    println!("loaded_tables: {}", tables.len());

    // === CONTROLS ===
    println!("\n=== SECTION 1: CONTROLS ===");
    // Control 1 (Negative): require_alignment = false on all 28 tables x 3 offsets
    let mut neg_ctrl_ok = 0usize;
    let mut neg_ctrl_total = 0usize;
    for &offset in &OFFSETS {
        for t in &tables {
            neg_ctrl_total += 1;
            let (buf, start_addr, len) = make_custom_aligned_buffer(&t.bytes, offset);
            let batches = decode_stream(buf, false).unwrap_or_else(|e| {
                panic!(
                    "negative control failed for {} at offset {}: {e}",
                    t.name, offset
                )
            });
            verify_batch_values(&t.name, t.shape, t.rows, &batches);
            let _zc = check_zero_copy(&batches[0], start_addr, len);
            neg_ctrl_ok += 1;
        }
    }
    println!("control_negative_require_alignment_false: {neg_ctrl_ok}/{neg_ctrl_total} decoded and verified");

    // Control 2 (Positive): Rust StreamWriter output with require_alignment = true
    let rust_stream = build_rust_control_stream();
    inspect_ipc_stream_layout("rust_control_shape2_rows05", &rust_stream);
    for &offset in &OFFSETS {
        let (buf, start_addr, len) = make_custom_aligned_buffer(&rust_stream, offset);
        match decode_stream(buf, true) {
            Ok(batches) => {
                verify_batch_values("rust_control", 2, 5, &batches);
                let zc = check_zero_copy(&batches[0], start_addr, len);
                println!(
                    "control_positive_rust_stream offset={offset} addr=0x{start_addr:x} mod64={} status=ACCEPTED in_range={} out_of_range={} zero_len={}",
                    start_addr % 64,
                    zc.non_empty_in_range,
                    zc.non_empty_out_of_range,
                    zc.zero_len_total
                );
            }
            Err(e) => {
                println!(
                    "control_positive_rust_stream offset={offset} addr=0x{start_addr:x} mod64={} status=REJECTED err={e}",
                    start_addr % 64
                );
            }
        }
    }

    // === PARTS A & B ===
    println!("\n=== SECTION 2: PARTS A & B (require_alignment = true, Buffer::from_custom_allocation) ===");
    // Track results from round 1 and check round 2 matches identically
    let mut round1_results: BTreeMap<(usize, String), (bool, Option<String>)> = BTreeMap::new();
    let mut round2_mismatches = 0usize;

    for round in [1usize, 2] {
        for &offset in &OFFSETS {
            let part = if offset == 0 { "A" } else { "B" };
            for t in &tables {
                let (buf, start_addr, len) = make_custom_aligned_buffer(&t.bytes, offset);
                let res = decode_stream(buf, true);
                match res {
                    Ok(batches) => {
                        verify_batch_values(&t.name, t.shape, t.rows, &batches);
                        let zc = check_zero_copy(&batches[0], start_addr, len);
                        if round == 1 {
                            println!(
                                "part={part} round={round} offset={offset} table={} shape={} rows={} addr=0x{start_addr:x} mod64={} status=ACCEPTED in_range={} out_of_range={} zero_len={} zero_len_in_range={}",
                                t.name,
                                t.shape,
                                t.rows,
                                start_addr % 64,
                                zc.non_empty_in_range,
                                zc.non_empty_out_of_range,
                                zc.zero_len_total,
                                zc.zero_len_in_range
                            );
                            for d in &zc.out_of_range_details {
                                println!("  OUT_OF_RANGE: {d}");
                            }
                            round1_results.insert((offset, t.name.clone()), (true, None));
                        } else {
                            let prev = &round1_results[&(offset, t.name.clone())];
                            if !prev.0 || zc.non_empty_out_of_range > 0 {
                                round2_mismatches += 1;
                                println!("ROUND2_MISMATCH: offset={offset} table={}", t.name);
                            }
                        }
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if round == 1 {
                            println!(
                                "part={part} round={round} offset={offset} table={} shape={} rows={} addr=0x{start_addr:x} mod64={} status=REJECTED err={msg}",
                                t.name,
                                t.shape,
                                t.rows,
                                start_addr % 64
                            );
                            round1_results.insert((offset, t.name.clone()), (false, Some(msg)));
                        } else {
                            let prev = &round1_results[&(offset, t.name.clone())];
                            if prev.0 || prev.1.as_deref() != Some(msg.as_str()) {
                                round2_mismatches += 1;
                                println!("ROUND2_MISMATCH: offset={offset} table={} err={msg}", t.name);
                            }
                        }
                    }
                }
            }
        }
    }
    println!("round2_replication_mismatches: {round2_mismatches}");

    // Summary tables
    println!("\n=== SUMMARY BY START OFFSET AND SHAPE ===");
    for &offset in &OFFSETS {
        let mut dec_acc = 0usize;
        let mut dec_rej = 0usize;
        let mut rejected_names = Vec::new();
        for shape in [1usize, 2, 3, 0] {
            let mut acc = 0usize;
            let mut rej = 0usize;
            for t in tables.iter().filter(|t| t.shape == shape) {
                let (ok, _) = &round1_results[&(offset, t.name.clone())];
                if *ok {
                    acc += 1;
                    if shape != 0 {
                        dec_acc += 1;
                    }
                } else {
                    rej += 1;
                    if shape != 0 {
                        dec_rej += 1;
                    }
                    rejected_names.push(t.name.clone());
                }
            }
            let shape_label = if shape == 0 {
                "no_decimal".to_string()
            } else {
                format!("shape{shape}")
            };
            println!(
                "summary offset={offset} {shape_label}: accepted={acc} rejected={rej}"
            );
        }
        println!(
            "summary offset={offset} decimal_27_total: accepted={dec_acc} rejected={dec_rej}"
        );
        println!(
            "summary offset={offset} rejected_tables({}): [{}]",
            rejected_names.len(),
            rejected_names.join(", ")
        );
    }

    // === SECTION 3: DOUBT CHECKS ===
    println!("\n=== SECTION 3: DOUBT CHECKS ===");
    let mut slice_diffs = 0usize;
    for &offset in &OFFSETS {
        for t in &tables {
            let (buf, start_addr, len) = make_sliced_aligned_buffer(&t.bytes, offset);
            let res = decode_stream(buf, true);
            let prev = &round1_results[&(offset, t.name.clone())];
            match res {
                Ok(batches) => {
                    let zc = check_zero_copy(&batches[0], start_addr, len);
                    if !prev.0 || zc.non_empty_out_of_range > 0 {
                        slice_diffs += 1;
                        println!(
                            "SLICE_DIFF: offset={offset} table={} slice=ACCEPTED custom=REJECTED",
                            t.name
                        );
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    if prev.0 || prev.1.as_deref() != Some(msg.as_str()) {
                        slice_diffs += 1;
                        println!(
                            "SLICE_DIFF: offset={offset} table={} slice=REJECTED({msg}) custom={:?}",
                            t.name, prev
                        );
                    }
                }
            }
        }
    }
    println!("doubt_check_slice_vs_custom_allocation_diffs: {slice_diffs}");

    println!("\n=== SECTION 4: IPC BYTE LAYOUT OF ALL 28 JS STREAMS ===");
    for t in &tables {
        inspect_ipc_stream_layout(&t.name, &t.bytes);
    }
}
