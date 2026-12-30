//! From the client's reports to the `dict`s that the Python package makes its objects of.

use pyo3::{prelude::*, types::PyDict};
use std::time::{Duration, SystemTime};
use transect::{
    Attribution, Diagnostics, FailureKind, LogRecord, ProductionDiagnostics, PushStatus,
    RecordedWrite, Role, RunDiagnostics, TableDiagnostics, WriterStatus,
};

/// The message of a log record, and its fields.
pub(crate) type Record<'py> = (String, Bound<'py, PyDict>);

/// A `dict` with these entries.
macro_rules! dict {
    ($py:expr, $($name:literal: $value:expr,)+) => {{
        let dict = PyDict::new($py);
        $(dict.set_item($name, $value)?;)+
        dict
    }};
}

pub(crate) fn diagnostics<'py>(
    py: Python<'py>,
    snapshot: &Diagnostics,
) -> PyResult<Bound<'py, PyDict>> {
    let discards = &snapshot.discards;
    let latest = snapshot.run.as_ref().map(|latest| run(py, latest));
    Ok(dict!(py,
        "discarded_not_established": discards.not_established,
        "discarded_closing": discards.closing,
        "discarded_client_closed": discards.client_closed,
        "discarded_foreign_table": discards.foreign_table,
        "run": latest.transpose()?,
    ))
}

/// An instant given in UTC microseconds, which Python gets as an aware `datetime`.
fn instant(micros: i64) -> Option<SystemTime> {
    let since = Duration::from_micros(u64::try_from(micros).ok()?);
    SystemTime::UNIX_EPOCH.checked_add(since)
}

fn run<'py>(py: Python<'py>, run: &RunDiagnostics) -> PyResult<Bound<'py, PyDict>> {
    let tables = PyDict::new(py);
    for (name, counts) in &run.tables {
        tables.set_item(name, table(py, counts)?)?;
    }
    let production = run.production.as_ref();
    let files = production.and_then(|production| production.files.as_ref());
    let queue = |get: fn(&ProductionDiagnostics) -> usize| production.map(get);
    Ok(dict!(py,
        "id": run.id.to_string(),
        "role": production.map(|production| Role::name(production.role)),
        "last_position": run.last_position,
        "stored_position": run.stored_position,
        "confirmed_position": run.confirmed_position,
        "oldest_queued_age": run.oldest_queued_age,
        "last_store_at": run.last_store_at.and_then(instant),
        "last_push_at": files.and_then(|files| files.last_push_at).and_then(instant),
        "push_status": files.map(|files| PushStatus::name(files.push_status)),
        "push_failures": files.map(|files| files.push_failures),
        "queued_now": production.map(|production| production.queued_now),
        "queue_capacity": queue(|production| production.queue_capacity),
        "queued_bytes": queue(|production| production.queued_bytes),
        "queue_byte_limit": queue(|production| production.queue_byte_limit),
        "data_writer_status":
            production.map(|production| WriterStatus::name(production.writer_status)),
        "local_database_size": files.map(|files| files.local_database_size),
        "unreadable_databases": files.map(|files| files.unreadable_databases),
        "swept_rows_lost": files.map(|files| files.swept_rows_lost),
        "tables": tables,
    ))
}

fn table<'py>(py: Python<'py>, counts: &TableDiagnostics) -> PyResult<Bound<'py, PyDict>> {
    Ok(dict!(py,
        "accepted": counts.accepted,
        "stored": counts.stored,
        "unattributed": counts.unattributed,
        "tenant_dropped": counts.failed(FailureKind::TenantDropped),
        "rejected_queue_full": counts.failed(FailureKind::QueueFull),
        "rejected_oversize": counts.failed(FailureKind::Oversize),
        "rejected_invalid": counts.failed(FailureKind::Invalid),
        "discarded_writer_stopped": counts.failed(FailureKind::WriterStopped),
        "lost_store_failed": counts.failed(FailureKind::StoreFailed),
        "lost_shutdown": counts.failed(FailureKind::Shutdown),
        "lost_after_store": counts.failed(FailureKind::AfterStore),
        "purged": counts.purged,
        "queued_now": counts.queued_now,
    ))
}

/// A write that a fake run kept, without its values: the package keeps those as the host
/// gave them.
pub(crate) fn write<'py>(py: Python<'py>, write: &RecordedWrite) -> PyResult<Bound<'py, PyDict>> {
    let table = &write.table;
    let component = table.component.as_ref();
    let tenant = PyDict::new(py);
    for (level, value) in &write.tenant {
        tenant.set_item(level, value)?;
    }
    Ok(dict!(py,
        "namespace": &table.namespace,
        "name": &table.name,
        "component": component.map(|component| (&component.name, &component.version)),
        "outcome": write.outcome.name(),
        "attribution": write.attribution.map(Attribution::name),
        "tenant": tenant,
        "tenant_dropped": write.tenant_dropped,
    ))
}

pub(crate) fn records<'py>(py: Python<'py>, taken: &[LogRecord]) -> PyResult<Vec<Record<'py>>> {
    let record = |record| Ok((LogRecord::to_string(record), fields(py, record)?));
    taken.iter().map(record).collect()
}

/// The fields of a log record, by the names that the public API gives them.
fn fields<'py>(py: Python<'py>, record: &LogRecord) -> PyResult<Bound<'py, PyDict>> {
    let fields = match record {
        LogRecord::TableFailure {
            run_id,
            namespace,
            table,
            kind,
            phase,
            count,
        } => dict!(py,
            "transect_run_id": run_id.to_string(),
            "transect_namespace": namespace,
            "transect_table": table,
            "transect_kind": kind.name(),
            "transect_phase": phase.name(),
            "transect_count": count,
        ),
        LogRecord::FailedPush {
            run_id,
            phase,
            count,
        }
        | LogRecord::FailedDelete {
            run_id,
            phase,
            count,
        } => dict!(py,
            "transect_run_id": run_id.to_string(),
            "transect_phase": phase.name(),
            "transect_count": count,
        ),
        LogRecord::BrokenConnection { run_id, reason } => dict!(py,
            "transect_run_id": run_id.to_string(),
            "transect_reason": reason,
        ),
        _ => file_fields(py, record)?,
    };
    fields.set_item("transect_event", record.event())?;
    Ok(fields)
}

/// The fields of a record about one file.
fn file_fields<'py>(py: Python<'py>, record: &LogRecord) -> PyResult<Bound<'py, PyDict>> {
    Ok(match record {
        LogRecord::SweptFileLost {
            run_id,
            source_run_id,
            tables,
            rows_lost,
        } => dict!(py,
            "transect_run_id": run_id.to_string(),
            "transect_source_run_id": source_run_id.to_string(),
            "transect_tables": tables,
            "transect_rows_lost": rows_lost,
        ),
        LogRecord::UnreadableFile {
            run_id,
            source_run_id,
            file_number,
            reason,
        }
        | LogRecord::RefusedFile {
            run_id,
            source_run_id,
            file_number,
            reason,
        } => dict!(py,
            "transect_run_id": run_id.to_string(),
            "transect_source_run_id": source_run_id.to_string(),
            "transect_file_number": file_number,
            "transect_reason": reason,
        ),
        _ => PyDict::new(py),
    })
}
