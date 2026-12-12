//! `DuckDB` layout version 1. The caller owns the location claim throughout each operation.

#[path = "store_files.rs"]
mod files;
#[path = "store_layout.rs"]
mod layout;
#[path = "store_slots.rs"]
mod slots;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use duckdb::{AccessMode, Connection};

use crate::{Producer, TableDefinition, Value};
use files::checkpoint_and_close;
pub(crate) use files::{
    connection, database_size, inspect_with, recover_file, remove_files, remove_unreplayed_log,
    rotation_size,
};
#[cfg(test)]
pub(crate) use files::{count_rows, inspect_file};
use layout::{create_table, init_file};
use slots::{Changes, StoredTable};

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
    tables: BTreeMap<(String, String), StoredTable>,
    highest: i64,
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
            tables: BTreeMap::new(),
            highest: 0,
        })
    }

    pub(crate) fn write(&mut self, batch: &[StoredRow]) -> io::Result<()> {
        let tables = self.plan(batch)?;
        let tx = self.db.transaction().map_err(io::Error::other)?;
        for table in &tables {
            table.write(&tx, &self.run_id).map_err(io::Error::other)?;
        }
        tx.commit().map_err(io::Error::other)?;
        for table in tables {
            table
                .changes
                .commit(self.tables.entry(table.name).or_default());
        }
        self.highest = batch
            .iter()
            .map(|r| r.position)
            .fold(self.highest, i64::max);
        Ok(())
    }

    fn plan<'a>(&self, batch: &'a [StoredRow]) -> io::Result<Vec<TableBatch<'a>>> {
        group_tables(batch)
            .into_iter()
            .map(|((namespace, name), (table, rows))| {
                let name = (namespace.to_owned(), name.to_owned());
                let prior = self.tables.get(&name);
                let changes = Changes::plan(rows, prior)?;
                Ok(TableBatch {
                    table,
                    name,
                    changes,
                    create: prior.is_none(),
                })
            })
            .collect()
    }

    pub(crate) fn inventory(&self) -> FileRows {
        FileRows {
            tables: self
                .tables
                .iter()
                .map(|(key, table)| (key.clone(), table.count))
                .collect(),
            highest: self.highest,
        }
    }

    #[cfg(test)]
    pub(crate) const fn test_connection(&self) -> &Connection {
        &self.db
    }

    pub(crate) fn close(self) -> io::Result<()> {
        checkpoint_and_close(self.db, &self.path)
    }
}

struct TableBatch<'a> {
    table: &'a TableDefinition,
    name: (String, String),
    changes: Changes<'a>,
    create: bool,
}

impl TableBatch<'_> {
    fn write(&self, db: &Connection, run_id: &str) -> duckdb::Result<()> {
        if self.create {
            create_table(db, self.table)?;
        }
        self.changes.write(db, self.table, run_id)
    }
}

type Groups<'a> = BTreeMap<(&'a str, &'a str), (&'a TableDefinition, Vec<&'a StoredRow>)>;

fn group_tables(batch: &[StoredRow]) -> Groups<'_> {
    let mut tables = Groups::new();
    for row in batch {
        tables
            .entry((&row.table.namespace, &row.table.name))
            .or_insert_with(|| (&row.table, Vec::new()))
            .1
            .push(row);
    }
    tables
}

/// Counts the physically retained rows, excluding superseded keyed writes.
#[derive(Default, Debug)]
pub(crate) struct FileRows {
    pub(crate) tables: BTreeMap<(String, String), u64>,
    pub(crate) highest: i64,
}

impl FileRows {
    pub(crate) fn total(&self) -> u64 {
        self.tables.values().copied().fold(0, u64::saturating_add)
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
    fn local_database_size_includes_the_main_file_and_its_companions() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("{}.duckdb", Uuid::now_v7()));
        assert_eq!(database_size(&path), 0);
        fs::write(&path, [0; 12])?;
        fs::write(path.with_added_extension("wal"), [0; 7])?;
        fs::write(path.with_added_extension("wal.checkpoint"), [0; 4])?;
        fs::write(path.with_added_extension("wal.recovery"), [0; 2])?;
        let spill = path.with_added_extension("tmp");
        fs::create_dir(&spill)?;
        fs::write(spill.join("duckdb_temp_storage_DEFAULT-0.tmp"), [0; 16])?;
        assert_eq!(database_size(&path), 41);
        remove_files(&path)?;
        assert_eq!(database_size(&path), 0);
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

#[cfg(test)]
#[path = "store_key_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod key_tests;
