//! The private handles that the Python package is written on.
//!
//! Python values are converted while the interpreter's lock is held. It is let go around
//! every call of the client, and the client's own threads never take it.

use crate::{input, output};
use pyo3::{
    create_exception,
    exceptions::{PyException, PyRuntimeError, PyValueError},
    prelude::*,
    types::{PyDict, PyTuple},
};
use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::Duration,
};
use transect::{Error, FakeRecords, Production, WriteValues, after_fork_in_child, wait_for_disk};

create_exception!(
    transectpy,
    DeclarationError,
    PyException,
    "A table declaration was refused, and nothing changed."
);
create_exception!(
    transectpy,
    EstablishError,
    PyException,
    "An establish was refused and made no run."
);
create_exception!(
    transectpy,
    ClientClosedError,
    PyRuntimeError,
    "A write was made through a handle whose block has ended."
);

/// How long the thread that delivers log records waits before it looks again. It is woken
/// for each record and at the end of its run, so this only has to be long.
const LOG_WAIT: Duration = Duration::from_hours(1);

/// How long the exit of the process may wait for a store call that a run gave up at its limit.
/// One batch or one file is left by then, which takes a fraction of a second. A disk that hangs
/// for ever must not keep the process.
const EXIT_WAIT: Duration = Duration::from_secs(5);

fn exception(error: &Error) -> PyErr {
    let message = error.to_string();
    match *error {
        Error::Config(_) => PyValueError::new_err(message),
        Error::Declaration(_) => DeclarationError::new_err(message),
        _ => EstablishError::new_err(message),
    }
}

/// Raises for a limit that is outside its bounds.
#[pyfunction]
fn check_config(config: &Bound<'_, PyAny>) -> PyResult<()> {
    input::config(config)?
        .validate()
        .map_err(|error| exception(&error))
}

#[pyfunction(name = "after_fork_in_child")]
fn forked() {
    after_fork_in_child();
}

/// For the exit of the interpreter, once every run has ended: the process must not go while
/// a thread is still inside `DuckDB`.
#[pyfunction]
fn before_exit(py: Python<'_>) {
    // Past the limit the process ends all the same.
    let _ = py.detach(|| wait_for_disk(EXIT_WAIT));
}

#[pyclass(frozen, module = "transectpy._bridge")]
struct Confluence(transect::Confluence);

#[pymethods]
impl Confluence {
    #[new]
    fn new(config: &Bound<'_, PyAny>) -> PyResult<Self> {
        transect::Confluence::new(input::config(config)?)
            .map(Self)
            .map_err(|error| exception(&error))
    }

    fn declare(&self, py: Python<'_>, table: input::TableArgs) -> PyResult<Table> {
        let definition = table.definition()?;
        py.detach(|| self.0.declare(definition))
            .map(Table)
            .map_err(|error| exception(&error))
    }

    fn get_client(&self, tenant: &Bound<'_, PyAny>) -> Client {
        Client(self.0.get_client(input::tenant(tenant)))
    }

    fn establish_fake(&self, py: Python<'_>) -> PyResult<Run> {
        py.detach(|| self.0.establish_fake())
            .map(Run::new)
            .map_err(|error| exception(&error))
    }

    fn establish_production(
        &self,
        py: Python<'_>,
        place: (PathBuf, String),
        producer: input::ProducerArgs,
        final_push: bool,
    ) -> PyResult<Run> {
        let (root, endpoint) = place;
        let mut settings = Production::new(root, endpoint, producer.producer());
        settings.final_push = final_push;
        py.detach(|| self.0.establish_production(&settings))
            .map(Run::new)
            .map_err(|error| exception(&error))
    }

    fn diagnostics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let snapshot = py.detach(|| self.0.diagnostics());
        output::diagnostics(py, &snapshot)
    }

    fn host_log(&self) -> HostLog {
        HostLog(self.0.host_log())
    }
}

#[pyclass(frozen, module = "transectpy._bridge")]
struct Table(transect::Table);

#[pyclass(frozen, module = "transectpy._bridge")]
struct Client(transect::Client);

#[pymethods]
impl Client {
    /// Gives the outcome and, on a fake run, its run id and the write's index there.
    fn write(
        &self,
        table: Option<&Table>,
        parts: &Bound<'_, PyTuple>,
        tenant: &Bound<'_, PyAny>,
    ) -> (&'static str, Option<(String, usize)>) {
        let table = table.map(|table| &table.0);
        let values = table.map_or(WriteValues::Invalid, |table| {
            input::write_values(table.definition(), parts, self.0.max_row_size())
        });
        let tenant = input::tenant(tenant);
        let (outcome, place) = parts
            .py()
            .detach(|| self.0.write_recorded(table, values, tenant.as_ref()));
        let place = place.map(|(run, index)| (run.to_string(), index));
        (outcome.name(), place)
    }

    fn close(&self) {
        self.0.close();
    }
}

/// One establish, until it is ended.
#[pyclass(frozen, module = "transectpy._bridge")]
struct Run {
    #[pyo3(get)]
    id: String,
    records: Option<FakeRecords>,
    active: Mutex<Option<transect::Run>>,
}

impl Run {
    fn new(run: transect::Run) -> Self {
        Self {
            id: run.id().to_string(),
            records: run.fake_records().cloned(),
            active: Mutex::new(Some(run)),
        }
    }

    fn take(&self) -> Option<transect::Run> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        active.take()
    }
}

#[pymethods]
impl Run {
    fn end(&self, py: Python<'_>) {
        let run = self.take();
        py.detach(|| drop(run));
    }

    /// The writes of a fake run so far, without their values.
    fn writes<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let records = self.records.as_ref();
        let writes = py.detach(|| records.map(FakeRecords::writes));
        writes
            .iter()
            .flatten()
            .map(|write| output::write(py, write))
            .collect()
    }
}

impl Drop for Run {
    /// A host that never left its block still lets its other threads go on while the run
    /// ends. Once the interpreter is gone, the run ends without it.
    fn drop(&mut self) {
        if let Some(run) = self.take() {
            Python::try_attach(move |py| py.detach(move || drop(run)));
        }
    }
}

#[pyclass(frozen, module = "transectpy._bridge")]
struct HostLog(transect::HostLog);

#[pymethods]
impl HostLog {
    fn take<'py>(&self, py: Python<'py>) -> PyResult<Vec<output::Record<'py>>> {
        output::records(py, &py.detach(|| self.0.take()))
    }

    fn wait<'py>(&self, py: Python<'py>) -> PyResult<Vec<output::Record<'py>>> {
        output::records(py, &py.detach(|| self.0.wait(LOG_WAIT)))
    }

    fn wake(&self, py: Python<'_>) {
        py.detach(|| self.0.wake());
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add("DeclarationError", py.get_type::<DeclarationError>())?;
    module.add("EstablishError", py.get_type::<EstablishError>())?;
    module.add("ClientClosedError", py.get_type::<ClientClosedError>())?;
    module.add_class::<Confluence>()?;
    module.add_class::<Table>()?;
    module.add_class::<Client>()?;
    module.add_class::<Run>()?;
    module.add_class::<HostLog>()?;
    module.add_function(wrap_pyfunction!(check_config, module)?)?;
    module.add_function(wrap_pyfunction!(before_exit, module)?)?;
    module.add_function(wrap_pyfunction!(forked, module)?)
}
