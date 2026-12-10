//! Private Python handles for the thin Rust facade. Each blocking operation
//! runs detached, with all Python arguments translated beforehand.

use pyo3::{
    exceptions::{PyRuntimeError, PyTimeoutError, PyValueError},
    prelude::*,
    types::PyDict,
};
use transect::{Client, Confluence, Error, FakeRecords, Run, Table};

use crate::logging::LogChannel;

#[path = "bridge_input.rs"]
mod input;
#[path = "bridge_records.rs"]
mod records;
#[path = "bridge_snapshot.rs"]
mod snapshot;

fn exception(error: Error) -> PyErr {
    let message = error.to_string();
    match error {
        Error::Config(_) | Error::Declaration(_) | Error::Endpoint(_) | Error::Producer(_) => {
            PyValueError::new_err(message)
        }
        Error::ShutdownTimeout => PyTimeoutError::new_err(message),
        Error::Io(e) => e.into(),
        _ => PyRuntimeError::new_err(message),
    }
}

#[pyfunction(name = "_validate_config")]
fn validate_config(config: &Bound<'_, PyAny>) -> PyResult<()> {
    input::config(config)?.validate().map_err(exception)
}

#[pyclass(name = "_CoreConfluence", module = "transectpy._bridge", frozen)]
struct CoreConfluence(Confluence);

#[pymethods]
impl CoreConfluence {
    #[new]
    fn new(config: &Bound<'_, PyAny>, channel: &LogChannel) -> PyResult<Self> {
        Confluence::with_sink(input::config(config)?, channel.sink())
            .map(Self)
            .map_err(exception)
    }

    fn declare(
        &self,
        identity: (String, String),
        columns: Vec<(String, String, bool)>,
        key: Option<Vec<String>>,
        metadata: &Bound<'_, PyAny>,
    ) -> PyResult<CoreTable> {
        let definition = input::definition(identity, columns, key, metadata.extract()?)?;
        metadata
            .py()
            .detach(|| self.0.declare(definition))
            .map(CoreTable)
            .map_err(exception)
    }

    fn get_client(&self, tenant: &Bound<'_, PyAny>) -> CoreClient {
        let client = input::tenant(tenant).map_or_else(
            || self.0.get_client(),
            |path| self.0.get_client_with_tenant(path),
        );
        CoreClient(client)
    }

    fn establish(&self, production: &Bound<'_, PyAny>) -> PyResult<CoreRun> {
        let settings = input::production(production)?;
        let run = production
            .py()
            .detach(|| match settings {
                None => self.0.establish_fake(None),
                Some(settings) => self.0.establish(&settings),
            })
            .map_err(exception)?;
        Ok(CoreRun {
            id: run.id().to_owned(),
            archive: run
                .fake_records()
                .map(CoreFakeRecords)
                .map(|archive| Py::new(production.py(), archive))
                .transpose()?,
            active: Some(run),
        })
    }

    fn diagnostics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let snapshot = py.detach(|| self.0.diagnostics());
        snapshot::diagnostics(py, &snapshot)
    }
}

#[pyclass(name = "_CoreTable", module = "transectpy._bridge", frozen)]
struct CoreTable(Table);

#[pyclass(name = "_CoreClient", module = "transectpy._bridge")]
struct CoreClient(Client);

#[pymethods]
impl CoreClient {
    fn write(
        &self,
        table: Option<&CoreTable>,
        keys: Option<&Bound<'_, PyDict>>,
        values: Option<&Bound<'_, PyDict>>,
        tenant: &Bound<'_, PyAny>,
    ) -> &'static str {
        let py = tenant.py();
        let Some(table) = table else {
            return records::outcome(py.detach(|| self.0.write_without_table()));
        };
        let values = input::write_values(&table.0, keys, values);
        let tenant = input::tenant(tenant);
        records::outcome(py.detach(|| self.0.write_with(&table.0, values, tenant.as_ref())))
    }

    fn write_invalid(
        &self,
        table: Option<&CoreTable>,
        tenant: &Bound<'_, PyAny>,
    ) -> (&'static str, Option<(String, usize)>) {
        let py = tenant.py();
        let tenant = input::tenant(tenant);
        let (outcome, receipt) = py.detach(|| {
            self.0.write_for_host(
                table.map(|t| &t.0),
                transect::WriteValues::Invalid,
                tenant.as_ref(),
            )
        });
        (records::outcome(outcome), receipt)
    }

    const fn close(&mut self) {
        self.0.close();
    }
}

#[pyclass(name = "_CoreRun", module = "transectpy._bridge")]
struct CoreRun {
    #[pyo3(get)]
    id: String,
    active: Option<Run>,
    #[pyo3(get)]
    archive: Option<Py<CoreFakeRecords>>,
}

#[pymethods]
impl CoreRun {
    fn end(mut slf: PyRefMut<'_, Self>, py: Python<'_>) -> PyResult<()> {
        let run = slf.active.take();
        drop(slf);
        run.map_or(Ok(()), |run| py.detach(|| run.end()).map_err(exception))
    }
}

#[pyclass(name = "_CoreFakeRecords", module = "transectpy._bridge", frozen)]
struct CoreFakeRecords(FakeRecords);

#[pymethods]
impl CoreFakeRecords {
    fn snapshot<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let rows = py.detach(|| self.0.snapshot());
        rows.iter().map(|row| records::record(py, row)).collect()
    }
}

impl Drop for CoreRun {
    fn drop(&mut self) {
        if let Some(run) = self.active.take() {
            // Explicit end is the normal path. A garbage-collected guard must
            // also let other Python threads progress while its writer drains.
            Python::try_attach(move |py| py.detach(move || drop(run)));
        }
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<CoreConfluence>()?;
    module.add_class::<CoreClient>()?;
    module.add_class::<CoreTable>()?;
    module.add_class::<CoreFakeRecords>()?;
    module.add_class::<CoreRun>()?;
    module.add_function(wrap_pyfunction!(validate_config, module)?)
}
