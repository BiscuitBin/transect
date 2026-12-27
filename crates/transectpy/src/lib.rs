//! The native module of the `transectpy` Python package.
//!
//! The public API is written in Python, in `transectpy._api`, on private handles that are
//! written here, in `transectpy._bridge`. This module makes those handles, loads that API
//! and gives its names on as its own, so that the stub beside it describes all of it.

mod bridge;
mod input;
mod output;

use pyo3::prelude::*;

/// The native module, loaded by Python as `transectpy._transectpy`.
#[pymodule]
fn _transectpy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    let handles = PyModule::new(py, "transectpy._bridge")?;
    bridge::register(&handles)?;
    py.import("sys")?
        .getattr("modules")?
        .set_item("transectpy._bridge", handles)?;

    let api = py.import("transectpy._api")?;
    let mut names: Vec<String> = api.getattr("__all__")?.extract()?;
    for name in &names {
        module.add(name.as_str(), api.getattr(name.as_str())?)?;
    }
    module.add("__version__", transect::version())?;
    names.push("__version__".to_owned());
    module.add("__all__", names)
}
