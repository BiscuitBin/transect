use std::hint::black_box;

use arrow_array::{
    Array, BooleanArray, Float64Array, Int64Array, LargeStringArray, RecordBatch, StringArray,
    StringViewArray,
};
use arrow_schema::DataType;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use pyo3_arrow::{PyRecordBatch, PyRecordBatchReader};

#[pyclass]
struct HeldBatches {
    #[allow(dead_code)]
    batches: Vec<RecordBatch>,
}

#[pymethods]
impl HeldBatches {
    fn num_batches(&self) -> usize {
        self.batches.len()
    }
}

fn column_checksum(col: &dyn Array) -> (u64, String) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let fnv_mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };

    match col.data_type() {
        DataType::Int64 => {
            let arr = col.as_any().downcast_ref::<Int64Array>().unwrap();
            let mut sum: i64 = 0;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 0xFFFF_FFFF_FFFF_FFFE);
                } else {
                    let v = arr.value(i);
                    sum = sum.wrapping_add(v);
                    fnv_mix(&mut hash, v as u64);
                }
            }
            (hash, format!("i64_sum={sum}"))
        }
        DataType::Float64 => {
            let arr = col.as_any().downcast_ref::<Float64Array>().unwrap();
            let mut non_null = 0usize;
            let mut bits_sum: u64 = 0;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 0xDEAD_BEEF_CAFE_0000);
                } else {
                    non_null += 1;
                    let b = arr.value(i).to_bits();
                    bits_sum = bits_sum.wrapping_add(b);
                    fnv_mix(&mut hash, b);
                }
            }
            (hash, format!("f64_non_null={non_null} bits_sum={bits_sum}"))
        }
        DataType::Utf8 => {
            let arr = col.as_any().downcast_ref::<StringArray>().unwrap();
            let mut total_bytes = 0usize;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 0xDEAD_0001);
                } else {
                    let s = arr.value(i).as_bytes();
                    total_bytes += s.len();
                    for &b in s {
                        fnv_mix(&mut hash, b as u64);
                    }
                    fnv_mix(&mut hash, 0xFF);
                }
            }
            (hash, format!("utf8_bytes={total_bytes}"))
        }
        DataType::LargeUtf8 => {
            let arr = col.as_any().downcast_ref::<LargeStringArray>().unwrap();
            let mut total_bytes = 0usize;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 0xDEAD_0001);
                } else {
                    let s = arr.value(i).as_bytes();
                    total_bytes += s.len();
                    for &b in s {
                        fnv_mix(&mut hash, b as u64);
                    }
                    fnv_mix(&mut hash, 0xFF);
                }
            }
            (hash, format!("large_utf8_bytes={total_bytes}"))
        }
        DataType::Utf8View => {
            let arr = col.as_any().downcast_ref::<StringViewArray>().unwrap();
            let mut total_bytes = 0usize;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 0xDEAD_0001);
                } else {
                    let s = arr.value(i).as_bytes();
                    total_bytes += s.len();
                    for &b in s {
                        fnv_mix(&mut hash, b as u64);
                    }
                    fnv_mix(&mut hash, 0xFF);
                }
            }
            (hash, format!("utf8view_bytes={total_bytes}"))
        }
        DataType::Boolean => {
            let arr = col.as_any().downcast_ref::<BooleanArray>().unwrap();
            let mut trues = 0usize;
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    fnv_mix(&mut hash, 2);
                } else if arr.value(i) {
                    trues += 1;
                    fnv_mix(&mut hash, 1);
                } else {
                    fnv_mix(&mut hash, 0);
                }
            }
            (hash, format!("bool_true={trues}"))
        }
        other => (0, format!("unsupported_type={other:?}")),
    }
}

fn small_values_py<'py>(py: Python<'py>, col: &dyn Array) -> PyResult<Bound<'py, PyList>> {
    let out = PyList::empty(py);
    if col.len() > 32 {
        return Ok(out);
    }
    match col.data_type() {
        DataType::Int64 => {
            let arr = col.as_any().downcast_ref::<Int64Array>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        DataType::Float64 => {
            let arr = col.as_any().downcast_ref::<Float64Array>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        DataType::Utf8 => {
            let arr = col.as_any().downcast_ref::<StringArray>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        DataType::LargeUtf8 => {
            let arr = col.as_any().downcast_ref::<LargeStringArray>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        DataType::Utf8View => {
            let arr = col.as_any().downcast_ref::<StringViewArray>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        DataType::Boolean => {
            let arr = col.as_any().downcast_ref::<BooleanArray>().unwrap();
            for i in 0..arr.len() {
                if arr.is_null(i) {
                    out.append(py.None())?;
                } else {
                    out.append(arr.value(i))?;
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

fn describe_batch<'py>(
    py: Python<'py>,
    batch: &RecordBatch,
    include_checksum: bool,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("num_rows", batch.num_rows())?;
    d.set_item("num_columns", batch.num_columns())?;
    let cols = PyList::empty(py);
    for (idx, col) in batch.columns().iter().enumerate() {
        let field = batch.schema_ref().field(idx);
        let data = col.to_data();
        let cd = PyDict::new(py);
        cd.set_item("name", field.name())?;
        cd.set_item("dtype", format!("{:?}", col.data_type()))?;
        cd.set_item("len", col.len())?;
        cd.set_item("offset", data.offset())?;
        cd.set_item("null_count", col.null_count())?;

        // Match Arrow C Data / pyarrow buffer ordering: [validity_or_None, data_buf_0, ...]
        let bufs = PyList::empty(py);
        if let Some(nulls) = data.nulls() {
            let b = nulls.buffer();
            let bd = PyDict::new(py);
            bd.set_item("kind", "validity")?;
            bd.set_item("ptr", b.as_ptr() as usize)?;
            bd.set_item("len", b.len())?;
            bd.set_item("bit_offset", nulls.offset())?;
            bufs.append(bd)?;
        } else {
            bufs.append(py.None())?;
        }
        for (bi, b) in data.buffers().iter().enumerate() {
            let bd = PyDict::new(py);
            bd.set_item("kind", format!("data_{bi}"))?;
            bd.set_item("ptr", b.as_ptr() as usize)?;
            bd.set_item("len", b.len())?;
            bufs.append(bd)?;
        }
        cd.set_item("buffers", bufs)?;

        if include_checksum {
            let (h, summary) = column_checksum(col.as_ref());
            cd.set_item("checksum_fnv64", h)?;
            cd.set_item("checksum_summary", summary)?;
            if col.len() <= 32 {
                cd.set_item("values", small_values_py(py, col.as_ref())?)?;
            }
        }
        cols.append(cd)?;
    }
    d.set_item("columns", cols)?;
    Ok(d)
}

#[pyfunction]
fn inspect_record_batch<'py>(
    py: Python<'py>,
    batch: PyRecordBatch,
    include_checksum: bool,
) -> PyResult<Bound<'py, PyDict>> {
    let rb = batch.into_inner();
    describe_batch(py, &rb, include_checksum)
}

#[pyfunction]
fn inspect_record_batch_and_hold<'py>(
    py: Python<'py>,
    batch: PyRecordBatch,
    include_checksum: bool,
) -> PyResult<(Bound<'py, PyDict>, HeldBatches)> {
    let rb = batch.into_inner();
    let desc = describe_batch(py, &rb, include_checksum)?;
    Ok((desc, HeldBatches { batches: vec![rb] }))
}

/// Positive control for address comparison: explicitly copies every buffer into a fresh Vec<u8>
/// and returns the copied addresses (must differ from Python buffer addresses).
#[pyfunction]
fn copy_record_batch_inspect<'py>(
    py: Python<'py>,
    batch: PyRecordBatch,
) -> PyResult<Bound<'py, PyList>> {
    let rb = batch.into_inner();
    let mut kept_copies: Vec<Vec<u8>> = Vec::new();
    let cols = PyList::empty(py);
    for (idx, col) in rb.columns().iter().enumerate() {
        let field = rb.schema_ref().field(idx);
        let data = col.to_data();
        let cd = PyDict::new(py);
        cd.set_item("name", field.name())?;
        let bufs = PyList::empty(py);
        if let Some(nulls) = data.nulls() {
            let copy = nulls.buffer().as_slice().to_vec();
            let ptr = copy.as_ptr() as usize;
            let len = copy.len();
            kept_copies.push(copy);
            let bd = PyDict::new(py);
            bd.set_item("kind", "validity")?;
            bd.set_item("ptr", ptr)?;
            bd.set_item("len", len)?;
            bufs.append(bd)?;
        } else {
            bufs.append(py.None())?;
        }
        for (bi, b) in data.buffers().iter().enumerate() {
            let copy = b.as_slice().to_vec();
            let ptr = copy.as_ptr() as usize;
            let len = copy.len();
            kept_copies.push(copy);
            let bd = PyDict::new(py);
            bd.set_item("kind", format!("data_{bi}"))?;
            bd.set_item("ptr", ptr)?;
            bd.set_item("len", len)?;
            bufs.append(bd)?;
        }
        cd.set_item("buffers", bufs)?;
        cols.append(cd)?;
    }
    black_box(&kept_copies);
    Ok(cols)
}

#[pyfunction]
fn inspect_stream_and_hold<'py>(
    py: Python<'py>,
    reader: PyRecordBatchReader,
    include_checksum: bool,
) -> PyResult<(Bound<'py, PyList>, HeldBatches)> {
    let iter = reader.into_reader()?;
    let reports = PyList::empty(py);
    let mut batches = Vec::new();
    for item in iter {
        let rb = item.map_err(|e| PyValueError::new_err(e.to_string()))?;
        let desc = describe_batch(py, &rb, include_checksum)?;
        reports.append(desc)?;
        batches.push(rb);
    }
    Ok((reports, HeldBatches { batches }))
}

#[pyfunction]
fn extract_record_batch_only(batch: PyRecordBatch) -> usize {
    let rb = batch.into_inner();
    black_box(rb.num_rows())
}

#[pyfunction]
fn extract_stream_only(reader: PyRecordBatchReader) -> PyResult<usize> {
    let iter = reader.into_reader()?;
    let mut rows = 0usize;
    for item in iter {
        let rb = item.map_err(|e| PyValueError::new_err(e.to_string()))?;
        rows += rb.num_rows();
    }
    Ok(black_box(rows))
}

fn copy_batch_buffers(rb: &RecordBatch) -> usize {
    let mut total_bytes = 0usize;
    for col in rb.columns() {
        let data = col.to_data();
        if let Some(nulls) = data.nulls() {
            let v = nulls.buffer().as_slice().to_vec();
            total_bytes += v.len();
            black_box(v);
        }
        for b in data.buffers() {
            let v = b.as_slice().to_vec();
            total_bytes += v.len();
            black_box(v);
        }
    }
    black_box(total_bytes)
}

#[pyfunction]
fn copy_record_batch_bytes(batch: PyRecordBatch) -> usize {
    let rb = batch.into_inner();
    copy_batch_buffers(&rb)
}

#[pyfunction]
fn copy_stream_bytes(reader: PyRecordBatchReader) -> PyResult<usize> {
    let iter = reader.into_reader()?;
    let mut total_bytes = 0usize;
    for item in iter {
        let rb = item.map_err(|e| PyValueError::new_err(e.to_string()))?;
        total_bytes += copy_batch_buffers(&rb);
    }
    Ok(black_box(total_bytes))
}

#[pyfunction]
fn noop_pyany(obj: &Bound<'_, PyAny>) -> usize {
    black_box(obj.as_ptr() as usize)
}

#[pymodule]
fn k10_ext(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<HeldBatches>()?;
    m.add_function(wrap_pyfunction!(inspect_record_batch, m)?)?;
    m.add_function(wrap_pyfunction!(inspect_record_batch_and_hold, m)?)?;
    m.add_function(wrap_pyfunction!(copy_record_batch_inspect, m)?)?;
    m.add_function(wrap_pyfunction!(inspect_stream_and_hold, m)?)?;
    m.add_function(wrap_pyfunction!(extract_record_batch_only, m)?)?;
    m.add_function(wrap_pyfunction!(extract_stream_only, m)?)?;
    m.add_function(wrap_pyfunction!(copy_record_batch_bytes, m)?)?;
    m.add_function(wrap_pyfunction!(copy_stream_bytes, m)?)?;
    m.add_function(wrap_pyfunction!(noop_pyany, m)?)?;
    Ok(())
}
