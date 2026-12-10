use crate::{
    Config, Error, LogLevel, LogRecord, LogSink, Producer, Production,
    claim::Claim,
    push::{Answer, Endpoint},
    queue::{Queue, Shutdown, lock},
    store::{self, Store},
};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum FileState {
    Absent,
    Open,
    Closed,
    Pushing,
    Deleted,
}

pub(crate) struct Writer {
    pub(crate) claim: Arc<Claim>,
    producer: Producer,
    endpoint: Endpoint,
    final_push: bool,
    config: Config,
    sink: Arc<dyn LogSink>,
    file_state: Mutex<FileState>,
}

impl Writer {
    pub(crate) fn new(
        settings: &Production,
        config: Config,
        sink: Arc<dyn LogSink>,
    ) -> Result<Self, Error> {
        let endpoint = Endpoint::parse(&settings.endpoint).map_err(Error::Endpoint)?;
        let producer = settings.producer.resolve()?;
        let claim = Arc::new(Claim::create(&settings.root)?);
        Ok(Self {
            claim,
            producer,
            endpoint,
            final_push: settings.final_push.unwrap_or(settings.sweep),
            config,
            sink,
            file_state: Mutex::new(FileState::Absent),
        })
    }

    pub(crate) fn work(&self, queue: &Queue) -> io::Result<()> {
        let file = self.claim.path.join("00000001.duckdb");
        let mut db = None;
        let mut has_rows = false;
        loop {
            let batch = queue.batch();
            if batch.is_empty() {
                break;
            }
            let store = if let Some(open) = &mut db {
                open
            } else {
                let open = Store::open(&file, &self.claim.id, 1, &self.producer)?;
                *lock(&self.file_state) = FileState::Open;
                db.insert(open)
            };
            if let Err(error) = store.write(&batch) {
                self.warn(
                    "transect.store.failed",
                    "Could not store batch",
                    [
                        ("reason", error.to_string().into()),
                        ("rows_lost", batch.len().into()),
                    ],
                );
            } else {
                has_rows = true;
            }
        }
        if let Some(db) = db {
            db.close()?;
            *lock(&self.file_state) = FileState::Closed;
            if let Some(limit) = queue.shutdown() {
                self.finish_file(&file, limit, has_rows)?;
            }
        }
        if queue
            .shutdown()
            .is_some_and(|limit| limit.remaining().is_zero())
        {
            return Ok(());
        }
        self.claim.remove_empty()
    }

    fn finish_file(&self, file: &Path, limit: Shutdown, has_rows: bool) -> io::Result<()> {
        if limit.remaining().is_zero() || (has_rows && !self.final_push) {
            return Ok(());
        }
        if !self.reserve_closed_file() {
            return Ok(());
        }
        let result = self.hand_over(file, limit, has_rows);
        *lock(&self.file_state) = if matches!(result, Ok(true)) {
            FileState::Deleted
        } else {
            FileState::Closed
        };
        result.map(|_| ())
    }

    // Reserve inspection, the network attempt and deletion as one operation.
    // Neither the queue mutex nor the file-state mutex is held across I/O.
    fn reserve_closed_file(&self) -> bool {
        let mut state = lock(&self.file_state);
        if *state != FileState::Closed {
            return false;
        }
        *state = FileState::Pushing;
        true
    }

    fn hand_over(&self, file: &Path, limit: Shutdown, has_rows: bool) -> io::Result<bool> {
        let rows = if has_rows {
            store::count_rows(file)?
        } else {
            0
        };
        if limit.remaining().is_zero() {
            return Ok(false);
        }
        let answer = if rows == 0 {
            Answer::Confirmed
        } else {
            let Some(answer) = self.offer(file, limit) else {
                return Ok(false);
            };
            answer
        };
        if limit.remaining().is_zero() {
            return Ok(false);
        }
        store::remove_files(file)?;
        if let Answer::Refused(reason) = answer {
            self.warn(
                "transect.push.refused",
                "Receiver refused file",
                [
                    (
                        "reason",
                        reason.chars().take(200).collect::<String>().into(),
                    ),
                    ("rows_lost", rows.into()),
                ],
            );
        }
        Ok(true)
    }

    fn offer(&self, path: &Path, limit: Shutdown) -> Option<Answer> {
        let result = self.endpoint.push(
            path,
            (&self.claim.id, 1),
            self.config.push_timeout,
            limit.deadline(),
        );
        if limit.remaining().is_zero() {
            return None;
        }
        match result {
            Ok(answer) => Some(answer),
            Err(error) => {
                self.warn(
                    "transect.push.failed",
                    "Could not push closed file",
                    [("reason", error.to_string().into())],
                );
                None
            }
        }
    }

    fn warn<const N: usize>(
        &self,
        event: &'static str,
        message: &str,
        extra: [(&str, serde_json::Value); N],
    ) {
        let mut fields = BTreeMap::from([
            ("source_run_id".into(), self.claim.id.clone().into()),
            ("file_number".into(), 1.into()),
        ]);
        fields.extend(extra.into_iter().map(|(k, v)| (k.into(), v)));
        self.sink.record(LogRecord {
            level: LogLevel::Warning,
            event,
            message: message.into(),
            fields,
        });
    }
}
