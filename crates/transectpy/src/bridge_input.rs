//! Convert Python's normalized arguments to the core's value and settings types.

use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt},
};
use std::{path::PathBuf, time::Duration};
use transect::{
    Column, ColumnType, CompactJson, Component, Config, Host, ProducerSettings, Production,
    RowValues, Table, TableDefinition, TenantPath, TenantScope, TenantValue, Value, WriteValues,
};

fn integer(obj: &Bound<'_, PyAny>, name: &str) -> PyResult<u64> {
    if !obj.is_instance_of::<PyInt>() || obj.is_instance_of::<PyBool>() {
        return Err(PyTypeError::new_err(format!("{name} requires an integer")));
    }
    obj.extract().map_err(|_| {
        PyValueError::new_err(format!("{name} is outside the supported integer range"))
    })
}

fn size(obj: &Bound<'_, PyAny>, name: &str) -> PyResult<usize> {
    usize::try_from(integer(&obj.getattr(name)?, name)?)
        .map_err(|_| PyValueError::new_err(format!("{name} exceeds the platform size limit")))
}

fn seconds(obj: &Bound<'_, PyAny>, name: &str) -> PyResult<Duration> {
    let number = obj.getattr(name)?;
    if number.is_instance_of::<PyFloat>() {
        return Duration::try_from_secs_f64(number.extract()?)
            .map_err(|_| PyValueError::new_err(format!("invalid duration {name}")));
    }
    integer(&number, name).map(Duration::from_secs)
}

pub(super) fn config(obj: &Bound<'_, PyAny>) -> PyResult<Config> {
    let mut config = Config::default();
    config.queue_capacity = size(obj, "queue_capacity")?;
    config.queue_byte_limit = size(obj, "queue_byte_limit")?;
    config.max_row_size = size(obj, "max_row_size")?;
    config.file_max_age = seconds(obj, "file_max_age")?;
    config.file_max_size = size(obj, "file_max_size")?;
    config.sweep_interval = seconds(obj, "sweep_interval")?;
    config.push_timeout = seconds(obj, "push_timeout")?;
    config.retry_initial_wait = seconds(obj, "retry_initial_wait")?;
    config.retry_max_wait = seconds(obj, "retry_max_wait")?;
    config.shutdown_timeout = seconds(obj, "shutdown_timeout")?;
    config.run_disk_limit = integer(&obj.getattr("run_disk_limit")?, "run_disk_limit")?;
    config.root_disk_limit = integer(&obj.getattr("root_disk_limit")?, "root_disk_limit")?;
    Ok(config)
}

type ProducerArgs = (
    String,
    bool,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
);
type ProductionArgs = (
    PathBuf,
    String,
    ProducerArgs,
    Py<PyBool>,
    Option<Py<PyBool>>,
);

pub(super) fn production(obj: &Bound<'_, PyAny>) -> PyResult<Option<Production>> {
    let Some((root, endpoint, producer, sweep, final_push)) =
        obj.extract::<Option<ProductionArgs>>()?
    else {
        return Ok(None);
    };
    let (service, detect_host, host, process, include_pid, parent) = producer;
    let mut settings = ProducerSettings::new(service);
    settings.host = if detect_host {
        Host::Detect
    } else {
        host.map_or(Host::Omit, Host::Custom)
    };
    settings.process = process;
    settings.include_pid = include_pid;
    settings.parent_run_id = parent;
    let mut production = Production::new(root, endpoint, settings);
    production.sweep = sweep.bind(obj.py()).is_true();
    production.final_push = final_push.map(|flag| flag.bind(obj.py()).is_true());
    Ok(Some(production))
}

fn column((name, kind, required): (String, String, bool)) -> PyResult<Column> {
    let kind = match kind.as_str() {
        "boolean" => ColumnType::Boolean,
        "integer" => ColumnType::Integer,
        "float" => ColumnType::Float,
        "text" => ColumnType::Text,
        "bytes" => ColumnType::Bytes,
        "timestamp" => ColumnType::Timestamp,
        "json" => ColumnType::Json,
        _ => return Err(PyValueError::new_err(format!("unknown column type {kind}"))),
    };
    Ok(Column::new(name, kind, required))
}

type DefinitionMetadata = (Option<Vec<String>>, Option<(String, Option<String>)>);

pub(super) fn definition(
    (namespace, name): (String, String),
    columns: Vec<(String, String, bool)>,
    key: Option<Vec<String>>,
    (levels, component): DefinitionMetadata,
) -> PyResult<TableDefinition> {
    let columns = columns.into_iter().map(column).collect::<PyResult<_>>()?;
    let mut table = match key {
        Some(key) => TableDefinition::keyed_state(namespace, name, columns, key),
        None => TableDefinition::time_series(namespace, name, columns),
    };
    if let Some(levels) = levels {
        table.tenant_scope = TenantScope::TenantScoped;
        table.tenant_levels = levels;
    }
    table.component = component.map(|(name, version)| Component::new(name, version));
    Ok(table)
}

pub(super) fn tenant(obj: &Bound<'_, PyAny>) -> Option<TenantPath> {
    if obj.is_none() {
        return None;
    }
    let levels = obj.cast::<PyDict>().ok().and_then(|d| {
        d.iter()
            .map(|(k, v)| {
                let value = if v.is_none() {
                    TenantValue::Missing
                } else {
                    v.extract::<String>()
                        .map_or(TenantValue::Invalid, TenantValue::Text)
                };
                Some((k.extract().ok()?, value))
            })
            .collect()
    });
    Some(levels.map_or(TenantPath::Invalid, TenantPath::Levels))
}

fn value(kind: ColumnType, obj: &Bound<'_, PyAny>) -> Option<Value> {
    Some(match kind {
        ColumnType::Boolean => Value::Boolean(obj.extract().ok()?),
        ColumnType::Integer => Value::Integer(obj.extract().ok()?),
        ColumnType::Timestamp => Value::Timestamp(obj.extract().ok()?),
        ColumnType::Float => Value::Float(obj.extract().ok()?),
        ColumnType::Text => Value::Text(obj.extract().ok()?),
        ColumnType::Bytes => Value::Bytes(obj.extract().ok()?),
        // The binding omits absent columns. A retained None marks measured JSON.
        ColumnType::Json if obj.is_none() => Value::OversizeJson,
        ColumnType::Json => Value::Json(CompactJson::parse(obj.extract().ok()?).ok()?),
        _ => return None,
    })
}

fn row(table: &Table, fields: &Bound<'_, PyDict>) -> Option<RowValues> {
    // Declarations sort columns by name. Looking up only the supplied fields
    // also avoids translating an optional value that the host left out.
    let columns = &table.definition().columns;
    fields
        .iter()
        .map(|(k, v)| {
            let name = k.extract::<String>().ok()?;
            let index = columns.binary_search_by(|col| col.name.cmp(&name)).ok()?;
            Some((name, value(columns.get(index)?.column_type, &v)?))
        })
        .collect()
}

pub(super) fn write_values(
    table: &Table,
    keys: Option<&Bound<'_, PyDict>>,
    values: Option<&Bound<'_, PyDict>>,
) -> WriteValues {
    let Some(values) = values.and_then(|fields| row(table, fields)) else {
        return WriteValues::Invalid;
    };
    match keys {
        None => WriteValues::TimeSeries(values),
        Some(fields) => row(table, fields).map_or(WriteValues::Invalid, |key| WriteValues::Keyed {
            key,
            values,
        }),
    }
}
