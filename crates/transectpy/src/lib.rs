//! Python entry point for Transect. The private extension handles own the Rust
//! resources. The Python classes publish the typed declarations and context managers.

mod bridge;
mod logging;

use pyo3::prelude::*;

/// Load the Python-facing API after installing its private native handles.
#[pymodule]
fn _transectpy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    let native = PyModule::new(py, "transectpy._bridge")?;
    bridge::register(&native)?;
    logging::register(&native)?;
    py.import("sys")?
        .getattr("modules")?
        .set_item("transectpy._bridge", native)?;

    let api = py.import("transectpy._api")?;
    let mut names = api.getattr("__all__")?.extract::<Vec<String>>()?;
    for name in &names {
        module.add(name.as_str(), api.getattr(name.as_str())?)?;
    }
    module.add("__version__", transect::version())?;
    names.push("__version__".to_owned());
    module.add("__all__", names)
}
