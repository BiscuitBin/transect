//! Translate a diagnostics snapshot after the core has released its locks.

use pyo3::{prelude::*, types::PyDict};
use transect::{
    Diagnostics, ProductionDiagnostics, PushStatus, RunSnapshot, TableCounters, WriterStatus,
};

// Use the Rust field names verbatim as Python keys.
macro_rules! copy_fields {
    ($dict:ident, $source:expr, $($field:ident),+ $(,)?) => {
        $( $dict.set_item(stringify!($field), &$source.$field)?; )+
    };
}

pub(super) fn diagnostics<'py>(py: Python<'py>, d: &Diagnostics) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let discards = PyDict::new(py);
    copy_fields!(
        discards,
        d.discards,
        discarded_not_established,
        discarded_closing,
        discarded_client_closed,
        discarded_foreign_table
    );
    result.set_item("discards", discards)?;
    result.set_item("run", d.run.as_ref().map(|s| run(py, s)).transpose()?)?;
    Ok(result)
}

fn run<'py>(py: Python<'py>, s: &RunSnapshot) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    copy_fields!(
        result,
        s,
        run_id,
        last_position,
        stored_position,
        confirmed_position,
        last_store_at
    );
    result.set_item(
        "oldest_queued_age",
        s.oldest_queued_age.map(|age| age.as_secs_f64()),
    )?;
    result.set_item(
        "production",
        s.production
            .as_ref()
            .map(|p| production(py, p))
            .transpose()?,
    )?;
    let tables = PyDict::new(py);
    for ((namespace, name), counts) in &s.tables {
        tables.set_item((namespace, name), table(py, counts)?)?;
    }
    result.set_item("tables", tables)?;
    Ok(result)
}

fn table<'py>(py: Python<'py>, t: &TableCounters) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    copy_fields!(
        result,
        t,
        accepted,
        stored,
        unattributed,
        purged,
        queued_now
    );
    let failures = PyDict::new(py);
    copy_fields!(
        failures,
        t.failures,
        rejected_queue_full,
        rejected_oversize,
        rejected_invalid,
        lost_store_failed,
        lost_shutdown,
        lost_evicted,
        discarded_writer_stopped,
        lost_after_store,
        tenant_dropped
    );
    result.set_item("failures", failures)?;
    Ok(result)
}

fn production<'py>(py: Python<'py>, p: &ProductionDiagnostics) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    copy_fields!(
        result,
        p,
        queued_now,
        queue_capacity,
        local_database_size,
        last_push_at,
        push_failures,
        unreadable_databases,
        swept_rows_lost
    );
    result.set_item(
        "writer_status",
        match p.writer_status {
            WriterStatus::Running => "running",
            WriterStatus::Failing => "failing",
            WriterStatus::Stopped => "stopped",
            _ => "unknown",
        },
    )?;
    result.set_item(
        "push_status",
        match p.push_status {
            PushStatus::Ok => "ok",
            PushStatus::Failing => "failing",
            _ => "unknown",
        },
    )?;
    Ok(result)
}
