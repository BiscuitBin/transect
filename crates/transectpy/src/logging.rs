use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use pyo3::prelude::*;
use transect::{LogLevel, LogRecord, LogSink};

struct Sender {
    records: mpsc::SyncSender<LogRecord>,
    wake: mpsc::SyncSender<()>,
}

impl LogSink for Sender {
    fn record(&self, record: LogRecord) {
        if self.records.send(record).is_ok() {
            let _ = self.wake.try_send(());
        }
    }
}

type WireRecord = (u8, &'static str, String, BTreeMap<String, String>);

/// One process's bounded inbox. Closing the receiver releases blocked senders.
#[pyclass(name = "_LogChannel", module = "transectpy._bridge", frozen)]
pub(crate) struct LogChannel {
    sender: Arc<Sender>,
    records: Mutex<Option<mpsc::Receiver<LogRecord>>>,
    wake: Mutex<mpsc::Receiver<()>>,
}

impl LogChannel {
    pub(crate) fn sink(&self) -> Arc<dyn LogSink> {
        self.sender.clone()
    }
}

#[pymethods]
impl LogChannel {
    #[new]
    fn new() -> Self {
        let (records, inbox) = mpsc::sync_channel(1024);
        let (wake, signals) = mpsc::sync_channel(1);
        Self {
            sender: Arc::new(Sender { records, wake }),
            records: Mutex::new(Some(inbox)),
            wake: Mutex::new(signals),
        }
    }

    // Waiting takes no record out of the queue. Dispatch and the caller's
    // end-of-establish drain serialize in Python, so neither hides an in-flight
    // record from the other.
    fn wait(&self, py: Python<'_>) {
        py.detach(|| {
            let _ = self
                .wake
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
        });
    }

    fn take(&self) -> Option<WireRecord> {
        let record = self
            .records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()?
            .try_recv()
            .ok()?;
        let severity = if matches!(record.level, LogLevel::Warning) {
            30
        } else {
            20
        };
        let fields = record
            .fields
            .into_iter()
            .map(|(key, value)| (key, value.to_string()))
            .collect();
        Some((severity, record.event, record.message, fields))
    }

    fn stop(&self) {
        self.records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let _ = self.sender.wake.try_send(());
    }
}

#[pyfunction]
fn _after_fork_in_child() {
    transect::after_fork_in_child();
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<LogChannel>()?;
    module.add_function(wrap_pyfunction!(_after_fork_in_child, module)?)
}
