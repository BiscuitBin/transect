//! From Python's values to the client's. Nothing is converted from one type to another: a
//! value that does not fit its column makes the whole write invalid.

use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    sync::PyOnceLock,
    types::{
        PyBool, PyBytes, PyDateTime, PyDelta, PyDict, PyFloat, PyInt, PyList, PyMapping, PyString,
        PyTuple, PyTzInfo,
    },
};
use std::{collections::BTreeMap, time::Duration};
use transect::{
    Column, ColumnType, Component, Config, Host, JsonText, JsonWriter, Producer, RowValues,
    TableDefinition, Tenant, TenantValue, Value, WriteValues,
};

/// Reads the limits from the attributes of the package's `Config`, which has checked their
/// types. An integer or a time that is negative or has no end here is outside its bounds too.
pub(crate) fn config(settings: &Bound<'_, PyAny>) -> PyResult<Config> {
    fn outside(name: &str) -> PyErr {
        PyValueError::new_err(format!("the setting {name} is outside its bounds"))
    }
    fn limit<T: TryFrom<u64>>(settings: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
        let number = settings.getattr(name)?.extract::<u64>().ok();
        number
            .and_then(|number| T::try_from(number).ok())
            .ok_or_else(|| outside(name))
    }
    let time = |name| {
        let time = settings.getattr(name)?.extract::<Duration>();
        time.map_err(|_| outside(name))
    };
    let mut config = Config::default();
    config.queue_capacity = limit(settings, "queue_capacity")?;
    config.queue_byte_limit = limit(settings, "queue_byte_limit")?;
    config.max_row_size = limit(settings, "max_row_size")?;
    config.file_max_age = time("file_max_age")?;
    config.file_max_size = limit(settings, "file_max_size")?;
    config.push_timeout = time("push_timeout")?;
    config.retry_initial_wait = time("retry_initial_wait")?;
    config.retry_max_wait = time("retry_max_wait")?;
    config.shutdown_timeout = time("shutdown_timeout")?;
    config.run_disk_limit = limit(settings, "run_disk_limit")?;
    config.root_disk_limit = limit(settings, "root_disk_limit")?;
    Ok(config)
}

/// The settings of a producer, given in this order.
#[derive(FromPyObject)]
pub(crate) struct ProducerArgs(
    String,
    /// Whether to detect the host name, and otherwise the one to send.
    (bool, Option<String>),
    Option<String>,
    bool,
    Option<String>,
);

impl ProducerArgs {
    pub(crate) fn producer(self) -> Producer {
        let Self(service, (detect, host), process, include_pid, parent_run_id) = self;
        let mut producer = Producer::new(service);
        if !detect {
            producer.host = host.map_or(Host::Omit, Host::Named);
        }
        producer.process = process;
        producer.include_pid = include_pid;
        producer.parent_run_id = parent_run_id;
        producer
    }
}

/// A column's name and type, and whether it is required.
type ColumnArgs = (String, String, bool);

/// A table as it is declared, given in this order.
#[derive(FromPyObject)]
pub(crate) struct TableArgs(
    /// The namespace and the name.
    (String, String),
    /// The columns of the key; `None` for a time series table.
    Option<Vec<ColumnArgs>>,
    /// The other columns.
    Vec<ColumnArgs>,
    /// The tenant levels; `None` for a tenant-free table.
    Option<Vec<String>>,
    /// The component's name and version.
    Option<(String, Option<String>)>,
);

impl TableArgs {
    pub(crate) fn definition(self) -> PyResult<TableDefinition> {
        let Self((namespace, name), key, values, levels, component) = self;
        let values = columns(values)?;
        let mut definition = match key {
            None => TableDefinition::time_series(namespace, name, values),
            Some(key) => TableDefinition::keyed_state(namespace, name, columns(key)?, values),
        };
        definition.tenant_levels = levels;
        definition.component = component.map(|(name, version)| Component::new(name, version));
        Ok(definition)
    }
}

fn columns(given: Vec<ColumnArgs>) -> PyResult<Vec<Column>> {
    given
        .into_iter()
        .map(|(name, column_type, required)| {
            let column_type = match column_type.as_str() {
                "boolean" => ColumnType::Boolean,
                "integer" => ColumnType::Integer,
                "float" => ColumnType::Float,
                "text" => ColumnType::Text,
                "bytes" => ColumnType::Bytes,
                "timestamp" => ColumnType::Timestamp,
                "json" => ColumnType::Json,
                other => return Err(PyValueError::new_err(format!("no column type {other}"))),
            };
            Ok(Column::new(name, column_type, required))
        })
        .collect()
}

/// A tenant as a host gives it: `None`, or a mapping of levels.
pub(crate) fn tenant(given: &Bound<'_, PyAny>) -> Option<Tenant> {
    let levels = |given: &Bound<'_, PyAny>| -> PyResult<_> {
        let mut levels = BTreeMap::new();
        for item in given.cast::<PyMapping>()?.items()? {
            let (name, value) = item.extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>)>()?;
            let level = if value.is_none() {
                TenantValue::Missing
            } else {
                text(&value).map_or(TenantValue::Invalid, TenantValue::Text)
            };
            // No table declares the empty name, which stands for every key that is no text.
            match text(&name) {
                Some(name) => _ = levels.insert(name, level),
                None if level != TenantValue::Missing => {
                    levels.insert(String::new(), TenantValue::Invalid);
                }
                None => {}
            }
        }
        Ok(levels)
    };
    (!given.is_none()).then(|| levels(given).map_or(Tenant::Invalid, Tenant::Levels))
}

/// The `dict`s of one write, converted for their table. `limit` is the most values that a
/// json value can hold.
pub(crate) fn write_values(
    table: &TableDefinition,
    parts: &Bound<'_, PyTuple>,
    limit: usize,
) -> WriteValues {
    let part = |index| row(table, &parts.get_item(index).ok()?, limit);
    let values = match parts.len() {
        1 => part(0).map(WriteValues::Row),
        2 => part(0)
            .zip(part(1))
            .map(|(key, values)| WriteValues::Keyed { key, values }),
        _ => None,
    };
    values.unwrap_or(WriteValues::Invalid)
}

fn row(table: &TableDefinition, given: &Bound<'_, PyAny>, limit: usize) -> Option<RowValues> {
    let mut row = RowValues::new();
    // A copy, because a time zone of the host's own can run code that changes the `dict`.
    for item in given.cast::<PyDict>().ok()?.items() {
        let (name, given) = item
            .extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>)>()
            .ok()?;
        let name = text(&name)?;
        let column = table.columns.iter().find(|column| column.name == name)?;
        if !given.is_none() {
            row.insert(name, value(column.column_type, &given, limit)?);
        }
    }
    Some(row)
}

fn value(column: ColumnType, given: &Bound<'_, PyAny>, limit: usize) -> Option<Value> {
    match column {
        ColumnType::Boolean => given
            .cast::<PyBool>()
            .ok()
            .map(|v| Value::Boolean(v.is_true())),
        ColumnType::Integer => integer(given).map(Value::Integer),
        ColumnType::Float => given
            .cast::<PyFloat>()
            .ok()
            .map(|v| Value::Float(v.value())),
        ColumnType::Text => text(given).map(Value::Text),
        ColumnType::Bytes => {
            let bytes = given.cast::<PyBytes>().ok()?;
            Some(Value::Bytes(bytes.as_bytes().to_vec()))
        }
        ColumnType::Timestamp => micros(given).map(Value::Timestamp),
        ColumnType::Json => json(given, limit).map(Value::Json),
        _ => None,
    }
}

/// Text that is valid UTF-8, which a `str` with a lone surrogate is not.
fn text(given: &Bound<'_, PyAny>) -> Option<String> {
    utf8(given).map(str::to_owned)
}

/// The same, as the `str` holds it.
fn utf8<'a>(given: &'a Bound<'_, PyAny>) -> Option<&'a str> {
    given.cast::<PyString>().ok()?.to_str().ok()
}

/// A signed 64-bit integer. In Python a `bool` is an `int`; here it is not.
fn integer(given: &Bound<'_, PyAny>) -> Option<i64> {
    let is_integer = given.is_instance_of::<PyInt>() && !given.is_instance_of::<PyBool>();
    is_integer.then(|| given.extract().ok()).flatten()
}

/// The UTC microseconds since the Unix epoch of an aware `datetime`. A naive one cannot be
/// subtracted from an aware one, and so has none.
fn micros(given: &Bound<'_, PyAny>) -> Option<i64> {
    static UNITS: PyOnceLock<(Py<PyDateTime>, Py<PyDelta>)> = PyOnceLock::new();
    let py = given.py();
    let units = UNITS.get_or_try_init(py, || -> PyResult<_> {
        let epoch = PyDateTime::from_timestamp(py, 0.0, Some(&*PyTzInfo::utc(py)?))?;
        let microsecond = PyDelta::new(py, 0, 0, 1, false)?;
        Ok((epoch.unbind(), microsecond.unbind()))
    });
    let (epoch, microsecond) = units.ok()?;
    let since = given.cast::<PyDateTime>().ok()?.sub(epoch).ok()?;
    since.floor_div(microsecond).ok()?.extract().ok()
}

/// What is left to do for a json value, on a stack because a `list` can hold itself.
enum Step<'py> {
    Read(Bound<'py, PyAny>),
    /// Reads the value of a key.
    Member(Bound<'py, PyAny>, Bound<'py, PyAny>),
    End,
}

/// The reading of one json value, whose text is written on the way. A part that is no json
/// is refused, and the count goes on, so that the outcome does not hang on the order of the
/// parts.
struct JsonReader<'py, 'a, 'text> {
    to: &'a mut JsonWriter<'text>,
    /// What to do, the next last.
    steps: Vec<Step<'py>>,
    /// How many more values and characters of text it may hold, all together: each takes a
    /// byte at least.
    left: usize,
}

impl<'py> JsonReader<'py, '_, '_> {
    /// Reads all of it, or `None` if it holds too much.
    fn run(mut self) -> Option<()> {
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Read(given) => self.read(&given)?,
                Step::Member(key, given) => self.member(&key, &given)?,
                Step::End => self.to.end(),
            }
        }
        Some(())
    }

    fn member(&mut self, key: &Bound<'py, PyAny>, given: &Bound<'py, PyAny>) -> Option<()> {
        // One that is no text was refused with its `dict`.
        if let Some(key) = utf8(key) {
            self.to.key(key);
        }
        self.read(given)
    }

    fn read(&mut self, given: &Bound<'py, PyAny>) -> Option<()> {
        // Each part is counted before it is copied, which takes time and memory.
        if let Ok(list) = given.cast::<PyList>() {
            self.count(list.len())?;
            if self.to.start_array() {
                self.steps.push(Step::End);
                self.steps.extend(list.iter().rev().map(Step::Read));
            }
        } else if let Ok(dict) = given.cast::<PyDict>() {
            self.count(dict.len())?;
            let members: Vec<_> = dict.iter().collect();
            members
                .iter()
                .try_for_each(|(key, _)| self.count_text(key))?;
            if self.to.start_object() {
                self.steps.push(Step::End);
                self.members(&members);
            }
        } else {
            self.count_text(given)?;
            self.scalar(given);
        }
        Some(())
    }

    /// Leaves the members of a `dict` to be read in the order of their keys, the first on top.
    fn members(&mut self, members: &[(Bound<'py, PyAny>, Bound<'py, PyAny>)]) {
        let mut sorted: Vec<_> = members
            .iter()
            .map(|(key, given)| (utf8(key), key, given))
            .collect();
        sorted.sort_unstable_by(|(one, ..), (other, ..)| other.cmp(one));
        // Two keys of a host's own type can be unequal and yet have one text.
        let same = |pair: &[(Option<&str>, _, _)]| matches!(pair, [one, other] if one.0 == other.0);
        if sorted.iter().any(|(name, ..)| name.is_none()) || sorted.windows(2).any(same) {
            self.to.refuse();
        }
        let steps = sorted.into_iter();
        self.steps
            .extend(steps.map(|(_, key, given)| Step::Member(key.clone(), given.clone())));
    }

    fn scalar(&mut self, given: &Bound<'py, PyAny>) {
        if given.is_none() {
            return self.to.null();
        }
        if let Ok(value) = given.cast::<PyBool>() {
            return self.to.boolean(value.is_true());
        }
        if let Ok(value) = given.cast::<PyFloat>() {
            return self.to.float(value.value());
        }
        if let Some(value) = integer(given) {
            return self.to.integer(value);
        }
        match utf8(given) {
            Some(value) => self.to.text(value),
            None => self.to.refuse(),
        }
    }

    fn count_text(&mut self, given: &Bound<'py, PyAny>) -> Option<()> {
        let length = given
            .cast::<PyString>()
            .ok()
            .and_then(|text| text.len().ok());
        self.count(length.unwrap_or_default())
    }

    fn count(&mut self, held: usize) -> Option<()> {
        self.left = self.left.checked_sub(held)?;
        Some(())
    }
}

/// The text of a json value. One that holds more than `limit` values and characters of text is
/// not read to its end.
fn json(given: &Bound<'_, PyAny>, limit: usize) -> Option<JsonText> {
    let mut read = None;
    let text = JsonText::write(|to| {
        let reader = JsonReader {
            to,
            steps: vec![Step::Read(given.clone())],
            left: limit,
        };
        read = reader.run();
    });
    match read {
        Some(()) => text,
        None => Some(JsonText::longer_than(limit)),
    }
}
