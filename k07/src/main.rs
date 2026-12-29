use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::types::{Decimal128Type, Float64Type, Int32Type};
use arrow_array::{Array, Decimal128Array, Int32Array, RecordBatch};
use arrow_buffer::Buffer;
use arrow_data::ArrayData;
use arrow_ipc::MetadataVersion;
use arrow_ipc::reader::StreamDecoder;
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_schema::{DataType, Field, Schema};

const ROW_COUNTS: [usize; 9] = [1, 2, 3, 4, 5, 7, 9, 16, 17];
const ALIGNMENTS: [usize; 3] = [0, 8, 1];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    S1Dec,
    S2I32Dec,
    S3Utf8Dec,
    NoDecimal,
}

impl Shape {
    fn label(self) -> &'static str {
        match self {
            Shape::S1Dec => "shape1_dec",
            Shape::S2I32Dec => "shape2_i32_dec",
            Shape::S3Utf8Dec => "shape3_utf8_dec",
            Shape::NoDecimal => "no_decimal",
        }
    }
}

struct TableSpec {
    filename: String,
    shape: Shape,
    rows: usize,
}

struct BufferRangeCheck {
    total_buffers: usize,
    non_empty_buffers: usize,
    all_inside: bool,
    all_non_empty_inside: bool,
    outside_details: Vec<String>,
    buffer_offsets: Vec<String>,
}

fn inspect_array_data(
    col_name: &str,
    data: &ArrayData,
    orig_start: usize,
    orig_end: usize,
    out: &mut BufferRangeCheck,
) {
    if let Some(nulls) = data.nulls() {
        let buf = nulls.inner().inner();
        check_one_buffer(
            &format!("{col_name}.nulls"),
            buf,
            orig_start,
            orig_end,
            out,
        );
    }
    for (idx, buf) in data.buffers().iter().enumerate() {
        check_one_buffer(
            &format!("{col_name}.buf{idx}"),
            buf,
            orig_start,
            orig_end,
            out,
        );
    }
    for (c_idx, child) in data.child_data().iter().enumerate() {
        inspect_array_data(&format!("{col_name}.child{c_idx}"), child, orig_start, orig_end, out);
    }
}

fn check_one_buffer(
    label: &str,
    buf: &Buffer,
    orig_start: usize,
    orig_end: usize,
    out: &mut BufferRangeCheck,
) {
    let ptr = buf.as_ptr() as usize;
    let len = buf.len();
    let end = ptr + len;
    out.total_buffers += 1;
    if len > 0 {
        out.non_empty_buffers += 1;
    }
    let inside = ptr >= orig_start && end <= orig_end;
    if !inside {
        out.all_inside = false;
        if len > 0 {
            out.all_non_empty_inside = false;
        }
        out.outside_details.push(format!(
            "{label}(ptr=0x{ptr:x}, len={len}, mod64={}, orig=0x{orig_start:x}..0x{orig_end:x})",
            ptr % 64
        ));
    } else {
        out.buffer_offsets.push(format!(
            "{label}(+{}, len={}, mod16={}, mod64={})",
            ptr - orig_start,
            len,
            ptr % 16,
            ptr % 64
        ));
    }
}

fn check_batch_buffers(batch: &RecordBatch, orig_start: usize, orig_end: usize) -> BufferRangeCheck {
    let mut out = BufferRangeCheck {
        total_buffers: 0,
        non_empty_buffers: 0,
        all_inside: true,
        all_non_empty_inside: true,
        outside_details: Vec::new(),
        buffer_offsets: Vec::new(),
    };
    let schema = batch.schema();
    for (i, col) in batch.columns().iter().enumerate() {
        let name = schema.field(i).name();
        inspect_array_data(name, &col.to_data(), orig_start, orig_end, &mut out);
    }
    out
}

fn place_at_alignment(bytes: &[u8], offset_mod_64: usize) -> (Buffer, usize, usize) {
    assert!(offset_mod_64 < 64);
    let mut backing = vec![0u8; bytes.len() + 128];
    let base_addr = backing.as_ptr() as usize;
    let pad = (64 - (base_addr % 64)) % 64;
    let start = pad + offset_mod_64;
    backing[start..start + bytes.len()].copy_from_slice(bytes);

    let full = Buffer::from_vec(backing);
    assert_eq!(
        full.as_ptr() as usize,
        base_addr,
        "Buffer::from_vec must not reallocate"
    );
    let sliced = full.slice_with_length(start, bytes.len());
    let orig_start = sliced.as_ptr() as usize;
    assert_eq!(orig_start, base_addr + start);
    assert_eq!(orig_start % 64, offset_mod_64);
    (sliced, orig_start, orig_start + bytes.len())
}

fn decode_stream(
    bytes: &[u8],
    offset_mod_64: usize,
    require_alignment: bool,
) -> Result<(Vec<RecordBatch>, usize, usize), String> {
    let (mut buf, orig_start, orig_end) = place_at_alignment(bytes, offset_mod_64);
    let mut decoder = StreamDecoder::new().with_require_alignment(require_alignment);
    let mut batches = Vec::new();
    while !buf.is_empty() {
        match decoder.decode(&mut buf) {
            Ok(Some(batch)) => batches.push(batch),
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    decoder.finish().map_err(|e| e.to_string())?;
    Ok((batches, orig_start, orig_end))
}

fn verify_decoded_values(spec: &TableSpec, batch: &RecordBatch) -> Result<(), String> {
    if batch.num_rows() != spec.rows {
        return Err(format!(
            "row count mismatch: got {}, expected {}",
            batch.num_rows(),
            spec.rows
        ));
    }
    match spec.shape {
        Shape::S1Dec => {
            verify_decimal_col(batch.column(0), spec.rows)?;
        }
        Shape::S2I32Dec => {
            let col0 = batch.column(0).as_primitive::<Int32Type>();
            for i in 0..spec.rows {
                if col0.is_null(i) || col0.value(i) != i as i32 {
                    return Err(format!("i32 mismatch at row {i}"));
                }
            }
            verify_decimal_col(batch.column(1), spec.rows)?;
        }
        Shape::S3Utf8Dec => {
            let col0 = batch.column(0).as_string::<i32>();
            for i in 0..spec.rows {
                if col0.is_null(i) || col0.value(i) != format!("row-{i}") {
                    return Err(format!("utf8 mismatch at row {i}"));
                }
            }
            verify_decimal_col(batch.column(1), spec.rows)?;
        }
        Shape::NoDecimal => {
            let c0 = batch.column(0).as_string::<i32>();
            let exp_s = [Some("a"), None, Some("cc"), Some("ddd"), None, Some("fffff")];
            let c1 = batch.column(1).as_primitive::<Float64Type>();
            let exp_f = [Some(1.5), Some(2.5), None, Some(4.5), Some(5.5), None];
            let c2 = batch.column(2).as_primitive::<Int32Type>();
            let exp_i = [Some(10), Some(20), Some(30), None, Some(50), Some(60)];
            for i in 0..6 {
                let got_s = if c0.is_null(i) { None } else { Some(c0.value(i)) };
                if got_s != exp_s[i] {
                    return Err(format!("no_decimal utf8 mismatch at row {i}"));
                }
                let got_f = if c1.is_null(i) { None } else { Some(c1.value(i)) };
                if got_f != exp_f[i] {
                    return Err(format!("no_decimal f64 mismatch at row {i}"));
                }
                let got_i = if c2.is_null(i) { None } else { Some(c2.value(i)) };
                if got_i != exp_i[i] {
                    return Err(format!("no_decimal i32 mismatch at row {i}"));
                }
            }
        }
    }
    Ok(())
}

fn verify_decimal_col(col: &Arc<dyn Array>, n: usize) -> Result<(), String> {
    let dec = col.as_primitive::<Decimal128Type>();
    for i in 0..n {
        if (i + 1) % 4 == 0 {
            if !dec.is_null(i) {
                return Err(format!("decimal row {i} expected null"));
            }
        } else {
            let expected = (100 * i + 25) as i128;
            if dec.is_null(i) || dec.value(i) != expected {
                return Err(format!(
                    "decimal row {i} mismatch: got {:?}, expected {expected}",
                    if dec.is_null(i) {
                        None
                    } else {
                        Some(dec.value(i))
                    }
                ));
            }
        }
    }
    Ok(())
}

fn build_arrow_rs_control_stream() -> Vec<u8> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("i32", DataType::Int32, true),
        Field::new("dec", DataType::Decimal128(20, 2), true),
    ]));
    let i32_arr: Int32Array = (0..9).map(Some).collect();
    let dec_arr = (0..9)
        .map(|i| {
            if (i + 1) % 4 == 0 {
                None
            } else {
                Some((100 * i + 25) as i128)
            }
        })
        .collect::<Decimal128Array>()
        .with_precision_and_scale(20, 2)
        .expect("decimal precision/scale");

    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(i32_arr), Arc::new(dec_arr)])
        .expect("control record batch");

    let opts = IpcWriteOptions::try_new(64, false, MetadataVersion::V5).expect("ipc write options");
    let mut out = Vec::new();
    {
        let mut writer =
            StreamWriter::try_new_with_options(&mut out, &schema, opts).expect("stream writer");
        writer.write(&batch).expect("write control batch");
        writer.finish().expect("finish control stream");
    }
    out
}

fn run_controls() {
    println!("=== K07 PARTS A/B CONTROLS ===");
    let control_bytes = build_arrow_rs_control_stream();
    println!(
        "  arrow-rs 64-byte-aligned control stream: len={} bytes (i32 + Decimal128(20,2), 9 rows)",
        control_bytes.len()
    );

    // Control 1: must-accept at mod64=0 with require_alignment=true
    match decode_stream(&control_bytes, 0, true) {
        Ok((batches, orig_start, orig_end)) => {
            assert_eq!(batches.len(), 1);
            let chk = check_batch_buffers(&batches[0], orig_start, orig_end);
            let pass = chk.all_inside && chk.non_empty_buffers > 0;
            println!(
                "  SUMMARY ctrl1_must_accept_mod0_req_true: accepted=true buffers={} non_empty={} all_inside={} pass={} offsets=[{}]",
                chk.total_buffers,
                chk.non_empty_buffers,
                chk.all_inside,
                pass,
                chk.buffer_offsets.join(", ")
            );
            assert!(pass, "Control 1 failed");
        }
        Err(e) => panic!("Control 1 unexpectedly rejected: {e}"),
    }

    // Control 2: must-reject at mod64=1 with require_alignment=true
    match decode_stream(&control_bytes, 1, true) {
        Ok(_) => panic!("Control 2 unexpectedly accepted misaligned mod64=1 buffer"),
        Err(e) => {
            println!("  SUMMARY ctrl2_must_reject_mod1_req_true: accepted=false pass=true error=\"{e}\"");
        }
    }

    // Control 3: zero-copy detector at mod64=1 with require_alignment=false
    match decode_stream(&control_bytes, 1, false) {
        Ok((batches, orig_start, orig_end)) => {
            assert_eq!(batches.len(), 1);
            let chk = check_batch_buffers(&batches[0], orig_start, orig_end);
            let pass = !chk.all_non_empty_inside && !chk.outside_details.is_empty();
            println!(
                "  SUMMARY ctrl3_zerocopy_detector_mod1_req_false: accepted=true all_inside={} all_non_empty_inside={} pass={} outside=[{}]",
                chk.all_inside,
                chk.all_non_empty_inside,
                pass,
                chk.outside_details.join("; ")
            );
            assert!(pass, "Control 3 failed: expected copied buffers outside original memory");
        }
        Err(e) => panic!("Control 3 unexpectedly failed with require_alignment=false: {e}"),
    }
}

fn all_table_specs() -> Vec<TableSpec> {
    let mut specs = Vec::new();
    for n in ROW_COUNTS {
        specs.push(TableSpec {
            filename: format!("s1_rows{n:02}.arrow"),
            shape: Shape::S1Dec,
            rows: n,
        });
        specs.push(TableSpec {
            filename: format!("s2_rows{n:02}.arrow"),
            shape: Shape::S2I32Dec,
            rows: n,
        });
        specs.push(TableSpec {
            filename: format!("s3_rows{n:02}.arrow"),
            shape: Shape::S3Utf8Dec,
            rows: n,
        });
    }
    specs.push(TableSpec {
        filename: "no_decimal_rows06.arrow".to_string(),
        shape: Shape::NoDecimal,
        rows: 6,
    });
    specs
}

fn run_parts_ab(streams_dir: &Path) {
    let specs = all_table_specs();
    let mut file_bytes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for spec in &specs {
        let p = streams_dir.join(&spec.filename);
        let bytes = fs::read(&p).unwrap_or_else(|e| panic!("failed to read {}: {e}", p.display()));
        file_bytes.insert(spec.filename.clone(), bytes);
    }

    // Run 3 passes with fresh heap allocations to verify determinism beyond addr % 64
    println!("=== K07 PARTS A & B (27 decimal tables + 1 non-decimal table, 3 passes) ===");
    let mut first_pass_outcomes: BTreeMap<(usize, String), (bool, String, bool)> = BTreeMap::new();

    for pass in 1..=3 {
        println!("--- PASS {pass} ---");
        for &align in &ALIGNMENTS {
            let part_label = if align == 0 { "PartA" } else { "PartB" };
            println!("-- {part_label} addr_mod_64={align} --");

            let mut dec27_accepted = 0usize;
            let mut dec27_rejected = 0usize;
            let mut by_shape: BTreeMap<Shape, (usize, usize, usize)> = BTreeMap::new(); // (acc, rej, acc_all_inside)
            let mut rejected_list = Vec::new();
            let mut all_accepted_inside = true;

            for spec in &specs {
                let bytes = &file_bytes[&spec.filename];
                let entry = by_shape.entry(spec.shape).or_insert((0, 0, 0));
                match decode_stream(bytes, align, true) {
                    Ok((batches, orig_start, orig_end)) => {
                        assert_eq!(batches.len(), 1, "expected 1 batch for {}", spec.filename);
                        verify_decoded_values(spec, &batches[0]).unwrap_or_else(|e| {
                            panic!("value verification failed for {}: {e}", spec.filename)
                        });
                        let chk = check_batch_buffers(&batches[0], orig_start, orig_end);
                        entry.0 += 1;
                        if chk.all_inside {
                            entry.2 += 1;
                        } else {
                            all_accepted_inside = false;
                        }
                        if spec.shape != Shape::NoDecimal {
                            dec27_accepted += 1;
                        }
                        if pass == 1 {
                            println!(
                                "  ACCEPT mod64={align} file={} shape={} rows={} bytes={} all_inside={} non_empty_inside={} buffers={}/{} offsets=[{}]",
                                spec.filename,
                                spec.shape.label(),
                                spec.rows,
                                bytes.len(),
                                chk.all_inside,
                                chk.all_non_empty_inside,
                                chk.non_empty_buffers,
                                chk.total_buffers,
                                chk.buffer_offsets.join(", ")
                            );
                            first_pass_outcomes.insert(
                                (align, spec.filename.clone()),
                                (true, String::new(), chk.all_inside),
                            );
                        } else {
                            let prev = &first_pass_outcomes[&(align, spec.filename.clone())];
                            assert!(
                                prev.0 && prev.2 == chk.all_inside,
                                "Non-deterministic outcome on pass {pass} for {} mod64={align}",
                                spec.filename
                            );
                        }
                    }
                    Err(e) => {
                        entry.1 += 1;
                        if spec.shape != Shape::NoDecimal {
                            dec27_rejected += 1;
                        }
                        rejected_list.push(spec.filename.clone());
                        if pass == 1 {
                            println!(
                                "  REJECT mod64={align} file={} shape={} rows={} bytes={} error=\"{e}\"",
                                spec.filename,
                                spec.shape.label(),
                                spec.rows,
                                bytes.len()
                            );
                            first_pass_outcomes.insert(
                                (align, spec.filename.clone()),
                                (false, e.clone(), false),
                            );
                        } else {
                            let prev = &first_pass_outcomes[&(align, spec.filename.clone())];
                            assert!(
                                !prev.0 && prev.1 == e,
                                "Non-deterministic error on pass {pass} for {} mod64={align}",
                                spec.filename
                            );
                        }
                    }
                }
            }

            if pass == 1 {
                println!(
                    "SUMMARY {part_label} mod64={align} dec27_accepted={dec27_accepted}/27 dec27_rejected={dec27_rejected}/27 all_accepted_inside_orig={all_accepted_inside}"
                );
                for (shape, (acc, rej, inside)) in &by_shape {
                    println!(
                        "  SHAPE_SUMMARY mod64={align} shape={} accepted={} rejected={} all_inside={}/{}",
                        shape.label(),
                        acc,
                        rej,
                        inside,
                        acc
                    );
                }
                println!(
                    "  REJECTED_LIST mod64={align} count={} files=[{}]",
                    rejected_list.len(),
                    rejected_list.join(", ")
                );
            } else {
                println!("  PASS {pass} mod64={align}: 28/28 identical to pass 1");
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let streams_dir = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("k07/fixtures"));

    run_controls();
    run_parts_ab(&streams_dir);
}
