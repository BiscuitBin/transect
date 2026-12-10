//! `DuckDB` layout version 1. The caller owns the location claim throughout each operation.

#[path = "store_files.rs"]
mod files;
#[path = "store_layout.rs"]
mod layout;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use duckdb::{AccessMode, Connection, appender_params_from_iter};

use crate::{Producer, TableDefinition, Value};
use files::checkpoint_and_close;
pub(crate) use files::{connection, count_rows, remove_files};
use layout::{create_table, init_file, stored_values};

pub(crate) struct StoredRow {
    pub(crate) table: Arc<TableDefinition>,
    pub(crate) position: i64,
    pub(crate) observed_time: i64,
    pub(crate) tenant: Option<Vec<String>>,
    pub(crate) values: Vec<Option<Value>>,
}

pub(crate) struct Store {
    db: Connection,
    path: PathBuf,
    run_id: String,
    tables: BTreeSet<(String, String)>,
}

impl Store {
    pub(crate) fn open(
        path: &Path,
        run_id: &str,
        number: i64,
        producer: &Producer,
    ) -> io::Result<Self> {
        let mut db = connection(path, AccessMode::ReadWrite)?;
        init_file(&mut db, run_id, number, producer).map_err(io::Error::other)?;
        Ok(Self {
            db,
            path: path.into(),
            run_id: run_id.into(),
            tables: BTreeSet::new(),
        })
    }

    pub(crate) fn write(&mut self, batch: &[StoredRow]) -> io::Result<()> {
        self.write_batch(batch).map_err(io::Error::other)
    }

    fn write_batch(&mut self, batch: &[StoredRow]) -> duckdb::Result<()> {
        let mut groups = BTreeMap::<_, Vec<&StoredRow>>::new();
        for row in batch {
            let name = (&row.table.namespace, &row.table.name);
            groups.entry(name).or_default().push(row);
        }
        let mut added = Vec::new();
        let tx = self.db.transaction()?;
        for ((namespace, name), rows) in groups {
            let key = (namespace.clone(), name.clone());
            if !self.tables.contains(&key)
                && let Some(first) = rows.first()
            {
                create_table(&tx, &first.table)?;
                added.push(key);
            }
            let mut appender = tx.appender_to_db(name, namespace)?;
            for row in rows {
                let values = stored_values(row, &self.run_id);
                appender.append_row(appender_params_from_iter(values))?;
            }
            appender.flush()?;
        }
        tx.commit()?;
        self.tables.extend(added);
        Ok(())
    }

    pub(crate) fn close(self) -> io::Result<()> {
        checkpoint_and_close(self.db, &self.path)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::{Column, ColumnType};
    use std::fs;
    use uuid::Uuid;

    fn producer() -> Producer {
        Producer {
            service: "svc".into(),
            host: None,
            process: None,
            pid: Some(17),
            parent_run_id: None,
        }
    }

    fn row(name: &str, position: i64) -> StoredRow {
        StoredRow {
            table: Arc::new(TableDefinition::time_series(
                "order",
                name,
                vec![Column::new("value", ColumnType::Integer, true)],
            )),
            position,
            observed_time: 42,
            tenant: None,
            values: vec![Some(Value::Integer(position))],
        }
    }

    #[test]
    fn producer_precedes_data_and_table_manifest_commits_with_batch() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("{}.duckdb", Uuid::now_v7()));
        let mut file = Store::open(&path, "run", 1, &producer())?;
        let header: (i32, String, i64) = file
            .db
            .query_row("SELECT * FROM transect.file", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(header, (1, "run".into(), 1));
        let metadata: (String, i64) = file
            .db
            .query_row("SELECT service, pid FROM transect.producers", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(metadata, ("svc".into(), 17));
        let mut broken = row("z_broken", 2);
        broken.values.push(None);
        assert!(file.write(&[row("events", 1), broken]).is_err());
        let tables: i64 = file
            .db
            .query_row("SELECT count(*) FROM transect.tables", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 0);
        file.write(&[row("events", 3), row("other", 4), row("events", 5)])?;
        file.write(&[row("events", 6)])?;
        let tables: i64 = file
            .db
            .query_row("SELECT count(*) FROM transect.tables", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 2);
        file.close()?;
        assert_eq!(count_rows(&path)?, 4);
        assert!(!path.with_added_extension("wal").exists());
        remove_files(&path)?;
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn empty_file_and_companions() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("{}.duckdb", Uuid::now_v7()));
        let db = connection(&path, AccessMode::ReadWrite)?;
        drop(db);
        assert_eq!(count_rows(&path)?, 0);
        let wal = path.with_added_extension("wal");
        let spill = path.with_added_extension("tmp");
        let checkpoint = path.with_added_extension("wal.checkpoint");
        let recovery = path.with_added_extension("wal.recovery");
        fs::write(&wal, b"incomplete")?;
        fs::write(&checkpoint, [])?;
        fs::write(&recovery, [])?;
        fs::create_dir(&spill)?;
        fs::write(spill.join("duckdb_temp_storage_DEFAULT-0.tmp"), b"spill")?;
        remove_files(&path)?;
        remove_files(&path)?;
        assert!(!wal.exists());
        assert!(!checkpoint.exists());
        assert!(!recovery.exists());
        assert!(!spill.exists());
        Ok(())
    }

    #[test]
    fn every_connection_uses_the_bundled_store_limits() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("{}.duckdb", Uuid::now_v7()));
        for mode in [AccessMode::ReadWrite, AccessMode::ReadOnly] {
            let db = connection(&path, mode)?;
            for (name, expected) in [
                ("threads", "1"),
                ("async_threads", "0"),
                ("memory_limit", "128.0 MiB"),
                ("autoinstall_known_extensions", "false"),
                ("autoload_known_extensions", "false"),
                ("enable_external_access", "false"),
                ("allow_persistent_secrets", "false"),
            ] {
                let value: String = db
                    .query_row(
                        "SELECT value FROM duckdb_settings() WHERE name = ?",
                        [name],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(value, expected, "{name}");
            }
        }
        remove_files(&path)
    }
}
