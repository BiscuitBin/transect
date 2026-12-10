//! Check keyed winners on disk, including rollback of a replacement.
use super::*;
use crate::{Column, ColumnType, TableKind, TenantScope};
use uuid::Uuid;

fn table() -> Arc<TableDefinition> {
    let mut table = TableDefinition::time_series(
        "ops",
        "settings",
        vec![
            Column::new("key", ColumnType::Text, true),
            Column::new("value", ColumnType::Integer, true),
        ],
    );
    table.kind = TableKind::KeyedState;
    table.key = vec!["key".into()];
    table.tenant_scope = TenantScope::TenantScoped;
    table.tenant_levels = vec!["org".into(), "region".into()];
    Arc::new(table)
}

fn row(
    table: &Arc<TableDefinition>,
    path: Option<[&str; 2]>,
    key: &str,
    position: i64,
) -> StoredRow {
    StoredRow {
        table: Arc::clone(table),
        position,
        observed_time: 0,
        tenant: path.map(|p| p.into_iter().map(String::from).collect()),
        values: vec![
            Some(Value::Text(key.into())),
            Some(Value::Integer(position)),
        ],
    }
}

fn store() -> Store {
    let path = std::env::temp_dir().join(format!("{}.duckdb", Uuid::now_v7()));
    Store::open(
        &path,
        "run",
        1,
        &Producer {
            service: "test".into(),
            host: None,
            process: None,
            pid: None,
            parent_run_id: None,
        },
    )
    .unwrap()
}

fn winners(store: &Store) -> Vec<i64> {
    store
        .db
        .prepare("SELECT value FROM ops.settings ORDER BY value")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn store_superseded_keyed_row_and_replace_keyed_value() {
    let table = table();
    let path = Some(["a", "b"]);
    let mut file = store();
    file.write(&[
        row(&table, path, "k", 8),
        row(&table, path, "k", 1),
        row(&table, None, "k", 2),
        row(&table, Some(["b", "a"]), "k", 3),
        row(&table, path, "other", 4),
    ])
    .unwrap();
    assert_eq!(winners(&file), [2, 3, 4, 8]);
    file.write(&[row(&table, path, "k", 5), row(&table, None, "k", 9)])
        .unwrap();
    assert_eq!(winners(&file), [3, 4, 8, 9]);
    let mut second = store();
    second.write(&[row(&table, path, "k", 6)]).unwrap();
    assert_eq!(winners(&second), [6]);
    for db in [file, second] {
        let path = db.path.clone();
        db.close().unwrap();
        remove_files(&path).unwrap();
    }
}

#[test]
fn failed_replace_rolls_back_delete_insert_and_slot_position() {
    let table = table();
    let mut file = store();
    file.write(&[row(&table, None, "k", 1)]).unwrap();
    let mut broken = row(&table, None, "k", 3);
    broken.values.push(None);
    assert!(file.write(&[broken]).is_err());
    assert_eq!(winners(&file), [1]);
    file.write(&[row(&table, None, "k", 2)]).unwrap();
    assert_eq!(winners(&file), [2]);
    let path = file.path.clone();
    file.close().unwrap();
    remove_files(&path).unwrap();
}

#[test]
fn composite_slots_preserve_key_types_exact_values_and_all_key_columns() {
    let mut t = TableDefinition::time_series(
        "ops",
        "settings",
        vec![
            Column::new("flag", ColumnType::Boolean, true),
            Column::new("number", ColumnType::Integer, true),
            Column::new("time", ColumnType::Timestamp, true),
            Column::new("bytes", ColumnType::Bytes, true),
            Column::new("text", ColumnType::Text, true),
            Column::new("value", ColumnType::Integer, true),
        ],
    );
    t.kind = TableKind::KeyedState;
    t.key = ["flag", "number", "time", "bytes", "text"]
        .map(str::to_owned)
        .to_vec();
    let t = Arc::new(t);
    let make = |position: i64| StoredRow {
        table: Arc::clone(&t),
        position,
        observed_time: 0,
        tenant: None,
        values: vec![
            Some(Value::Boolean(true)),
            Some(Value::Integer(i64::MIN)),
            Some(Value::Timestamp(-500)),
            Some(Value::Bytes(vec![0, 255])),
            Some(Value::Text("é\0K".into())),
            Some(Value::Integer(position)),
        ],
    };
    let mut file = store();
    let mut other = make(3);
    other.values[3] = Some(Value::Bytes(vec![255, 0]));
    file.write(&[make(2), other, make(1)]).unwrap();
    assert_eq!(winners(&file), [2, 3]);
    let mut invalid = make(4);
    invalid.values[0] = None;
    assert!(file.write(&[invalid]).is_err());
    assert_eq!(file.inventory().highest, 3);
    file.write(&[make(5)]).unwrap();
    assert_eq!(winners(&file), [3, 5]);
    assert_eq!(file.inventory().tables.values().sum::<u64>(), 2);
    let path = file.path.clone();
    file.close().unwrap();
    remove_files(&path).unwrap();
}

#[test]
fn explicit_checkpoint_reports_a_live_uncommitted_transaction() {
    let file = store();
    let path = file.path.clone();
    file.db
        .execute_batch("BEGIN TRANSACTION; CREATE TABLE pending_close (n BIGINT)")
        .unwrap();
    assert!(file.close().is_err());
    assert_eq!(count_rows(&path).unwrap(), 0);
    remove_files(&path).unwrap();
}
