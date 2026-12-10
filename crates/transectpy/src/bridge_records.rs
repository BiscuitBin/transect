//! Turn owned fake observations into independent Python dictionaries.

use pyo3::{
    prelude::*,
    types::{PyBytes, PyDict},
};
use transect::{Attribution, RecordedWrite, RowValues, Value, WriteOutcome, WriteValues};

pub(super) const fn outcome(result: WriteOutcome) -> &'static str {
    match result {
        WriteOutcome::Accepted => "accepted",
        WriteOutcome::RejectedInvalid => "rejected_invalid",
        WriteOutcome::RejectedOversize => "rejected_oversize",
        WriteOutcome::RejectedQueueFull => "rejected_queue_full",
        WriteOutcome::DiscardedClosing => "discarded_closing",
        WriteOutcome::DiscardedNotEstablished => "discarded_not_established",
        WriteOutcome::DiscardedClientClosed => "discarded_client_closed",
        WriteOutcome::DiscardedForeignTable => "discarded_foreign_table",
        WriteOutcome::DiscardedWriterStopped => "discarded_writer_stopped",
        _ => "unknown",
    }
}

fn fields<'py>(py: Python<'py>, values: &RowValues) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    for (name, v) in values {
        match v {
            Value::Integer(i) | Value::Timestamp(i) => result.set_item(name, i)?,
            Value::Boolean(v) => result.set_item(name, v)?,
            Value::Float(f) => result.set_item(name, f)?,
            Value::Text(text) => result.set_item(name, text)?,
            Value::Bytes(bytes) => result.set_item(name, PyBytes::new(py, bytes))?,
            // The fake archive supplies the original host input for this write.
            Value::OversizeJson => (),
            Value::Json(json) => {
                let decoded = py.import("json")?.call_method1("loads", (json.as_str(),))?;
                result.set_item(name, decoded)?;
            }
            _ => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "unknown core value",
                ));
            }
        }
    }
    Ok(result)
}

pub(super) fn record<'py>(py: Python<'py>, write: &RecordedWrite) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let table = write.table.as_deref();
    result.set_item("namespace", table.map(|t| &t.namespace))?;
    result.set_item("table", table.map(|t| &t.name))?;
    let component = table
        .and_then(|t| t.component.as_ref())
        .map(|c| -> PyResult<_> {
            let component = PyDict::new(py);
            component.set_item("name", &c.name)?;
            component.set_item("version", &c.version)?;
            Ok(component)
        })
        .transpose()?;
    result.set_item("component", component)?;
    let (key, values) = match &write.values {
        WriteValues::TimeSeries(values) => (None, Some(fields(py, values)?)),
        WriteValues::Keyed { key, values } => (Some(fields(py, key)?), Some(fields(py, values)?)),
        _ => (None, None),
    };
    result.set_item("key", key)?;
    result.set_item("values", values)?;
    let tenant = PyDict::new(py);
    for (name, value) in &write.tenant {
        tenant.set_item(name, value)?;
    }
    result.set_item("tenant", tenant)?;
    result.set_item("tenant_dropped", write.tenant_dropped)?;
    let attribution = write.attribution.and_then(|a| match a {
        Attribution::Attributed => Some("attributed"),
        Attribution::Unattributed => Some("unattributed"),
        Attribution::Untenanted => Some("untenanted"),
        _ => None,
    });
    result.set_item("attribution", attribution)?;
    result.set_item("outcome", outcome(write.outcome))?;
    Ok(result)
}
