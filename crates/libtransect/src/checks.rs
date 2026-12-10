//! Observations against the bundled `DuckDB`, using layout-v1 files from the data writer.
#![expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]

use std::{
    env, fs,
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use duckdb::{
    AccessMode, Connection, params,
    types::{TimeUnit, Value as SqlValue},
};
use uuid::Uuid;

use crate::{
    Column, ColumnType, Producer, TableDefinition, TenantScope, Value,
    store::{self, Store, StoredRow},
};

#[path = "checks_corruption_tests.rs"]
mod corruption_tests;

struct Location(PathBuf);

impl Location {
    fn new() -> Self {
        let path = env::temp_dir().join(format!("transect-check-{}", Uuid::now_v7()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, number: i64) -> PathBuf {
        self.0.join(format!("{number:08}.duckdb"))
    }
}

fn claim(dir: &Path) -> fs::File {
    let file = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("claim"))
        .unwrap();
    file.try_lock().unwrap();
    file
}

impl Drop for Location {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn definition(
    namespace: &str,
    name: &str,
    columns: Vec<Column>,
    levels: &[&str],
) -> TableDefinition {
    let mut table = TableDefinition::time_series(namespace, name, columns);
    table.tenant_levels = levels.iter().map(|s| (*s).to_owned()).collect();
    if !levels.is_empty() {
        table.tenant_scope = TenantScope::TenantScoped;
    }
    table
}

fn row(
    table: &Arc<TableDefinition>,
    n: i64,
    tenant: Option<Vec<String>>,
    values: Vec<Option<Value>>,
) -> StoredRow {
    StoredRow {
        table: Arc::clone(table),
        position: n,
        observed_time: n,
        tenant,
        values,
    }
}

fn open_file(path: &Path, number: i64) -> Store {
    let producer = Producer {
        service: "checks".into(),
        host: None,
        process: None,
        pid: None,
        parent_run_id: None,
    };
    Store::open(path, &Uuid::now_v7().to_string(), number, &producer).unwrap()
}

fn read_only(path: &Path) -> Connection {
    store::connection(path, AccessMode::ReadOnly).unwrap()
}

fn store_one(
    path: &Path,
    number: i64,
    table: TableDefinition,
    tenant: Option<Vec<String>>,
    values: Vec<Option<Value>>,
) {
    let mut db = open_file(path, number);
    db.write(&[row(&Arc::new(table), number, tenant, values)])
        .unwrap();
    db.close().unwrap();
}

pub(crate) fn basic_file(path: &Path) -> Store {
    let table = definition(
        "ops",
        "events",
        vec![Column::new("n", ColumnType::Integer, true)],
        &[],
    );
    let mut db = open_file(path, 1);
    db.write(&[row(
        &Arc::new(table),
        1,
        None,
        vec![Some(Value::Integer(42))],
    )])
    .unwrap();
    db
}

#[test]
fn timestamp_int64_limits_are_probed_as_sql_instants() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    let conn = store::connection(&path, AccessMode::ReadWrite).unwrap();
    conn.execute_batch("CREATE TABLE times (original BIGINT, ts TIMESTAMP)")
        .unwrap();
    for micros in [i64::MIN, i64::MIN + 1, i64::MIN + 2, i64::MAX - 1, i64::MAX] {
        let value = SqlValue::Timestamp(TimeUnit::Microsecond, micros);
        conn.execute("INSERT INTO times VALUES (?, ?)", params![micros, value])
            .unwrap();
    }
    conn.execute_batch("CHECKPOINT").unwrap();
    conn.close().unwrap();
    let db = read_only(&path);
    let rows: Vec<(i64, bool, Option<i64>)> = db
        .prepare("SELECT original, isfinite(ts), epoch_us(ts) FROM times ORDER BY original")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<duckdb::Result<_>>()
        .unwrap();
    assert_eq!(
        rows,
        [
            (i64::MIN, true, Some(i64::MIN)),
            (i64::MIN + 1, false, None),
            (i64::MIN + 2, true, Some(i64::MIN + 2)),
            (i64::MAX - 1, true, Some(i64::MAX - 1)),
            (i64::MAX, false, None),
        ]
    );
}

#[test]
fn negative_zero_embedded_nuls_and_null_tenant_survive_checkpoint() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    let table = Arc::new(definition(
        "ops",
        "events",
        vec![
            Column::new("measure", ColumnType::Float, true),
            Column::new("label", ColumnType::Text, true),
        ],
        &["account"],
    ));
    let values = vec![Some(Value::Float(-0.0)), Some(Value::Text("a\0β".into()))];
    let mut store = open_file(&path, 1);
    store
        .write(&[
            row(&table, 1, Some(vec!["β\0z".into()]), values.clone()),
            row(&table, 2, None, values),
        ])
        .unwrap();
    store.close().unwrap();
    let db = read_only(&path);
    let data: (f64, String, String) = db.query_row(
        "SELECT measure, label, _transect_tenant.account FROM ops.events WHERE _transect_position=1", [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).unwrap();
    assert_eq!(data.0.to_bits(), (-0.0_f64).to_bits());
    assert_eq!(data.1.as_bytes(), "a\0β".as_bytes());
    assert_eq!(data.2.as_bytes(), "β\0z".as_bytes());
    let null: bool = db
        .query_row(
            "SELECT _transect_tenant IS NULL FROM ops.events WHERE _transect_position=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(null);
}

#[test]
fn quoted_keywords_in_every_identifier_position() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    let mut store = open_file(&path, 1);
    let words = [
        "select", "order", "group", "table", "user", "memory", "default",
    ];
    for (position, word) in (1..).zip(words) {
        let table = Arc::new(definition(
            word,
            word,
            vec![Column::new(word, ColumnType::Text, true)],
            &[word],
        ));
        store
            .write(&[row(
                &table,
                position,
                Some(vec![word.into()]),
                vec![Some(Value::Text(word.into()))],
            )])
            .unwrap_or_else(|err| panic!("could not store {word}: {err}"));
    }
    store.close().unwrap();
    let db = read_only(&path);
    for word in words {
        let sql = format!(r#"SELECT "{word}", "_transect_tenant"."{word}" FROM "{word}"."{word}""#);
        let data: (String, String) = db
            .query_row(&sql, [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((data.0.as_str(), data.1.as_str()), (word, word));
    }
}

fn digest(path: &Path) -> String {
    // Hash the exact bytes, including dead blocks and padding, independently of their contents.
    Connection::open_in_memory()
        .unwrap()
        .query_row("SELECT sha256(?::BLOB)", [fs::read(path).unwrap()], |r| {
            r.get(0)
        })
        .unwrap()
}

#[test]
fn read_only_row_count_preserves_sha256_and_leaves_no_wal() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    basic_file(&path).close().unwrap();
    assert!(!path.with_added_extension("wal").exists());
    let before = digest(&path);
    assert_eq!(store::count_rows(&path).unwrap(), 1);
    assert_eq!(digest(&path), before);
    assert!(!path.with_added_extension("wal").exists());

    let empty = location.file(2);
    store::connection(&empty, AccessMode::ReadWrite)
        .unwrap()
        .close()
        .unwrap();
    assert_eq!(store::count_rows(&empty).unwrap(), 0);
}

#[test]
fn killed_open_file_replays_committed_rows_under_claim() {
    const CHILD_PATH: &str = "TRANSECT_TEST_CRASH_FILE";
    if let Some(dir) = env::var_os(CHILD_PATH) {
        let dir = PathBuf::from(dir);
        let _claim = claim(&dir);
        let _db = basic_file(&dir.join("00000001.duckdb"));
        // Neither the application nor DuckDB gets to run a destructor after the commit.
        std::process::abort();
    }

    let location = Location::new();
    let child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "checks::killed_open_file_replays_committed_rows_under_claim",
        ])
        .current_dir(&location.0)
        .env(CHILD_PATH, &location.0)
        .output()
        .unwrap();
    assert_eq!(
        child.status.signal(),
        Some(6),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    let _claim = claim(&location.0);
    let path = location.file(1);
    assert!(path.is_file());
    assert!(path.with_added_extension("wal").is_file());
    assert_eq!(store::count_rows(&path).unwrap(), 1);
    assert!(!path.with_added_extension("wal").exists());
    let db = read_only(&path);
    let data: (i64, String) = db
        .query_row(
            "SELECT e.n, p.service FROM ops.events e
        JOIN transect.producers p ON e._transect_run_id=p.run_id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(data, (42, "checks".into()));
}

fn union(left: &Path, right: &Path) -> Connection {
    // The receiver may attach files. Each attachment remains read-only.
    let receiver = Connection::open_in_memory().unwrap();
    for (file, alias) in [(left, "f1"), (right, "f2")] {
        let path = file.to_str().unwrap().replace('\'', "''");
        receiver
            .execute_batch(&format!("ATTACH '{path}' AS {alias} (READ_ONLY)"))
            .unwrap();
    }
    receiver
        .execute_batch(
            "CREATE VIEW combined AS SELECT * FROM f1.ops.events
        UNION ALL BY NAME SELECT * FROM f2.ops.events",
        )
        .unwrap();
    receiver
}

// The files come from two runs that declare the same table differently.
#[test]
fn union_by_name_pads_columns_added_and_optional_columns_omitted() {
    for (left_has_column, right_has_column) in [(false, true), (true, false)] {
        let location = Location::new();
        let _claim = claim(&location.0);
        for (number, with_column) in [(1, left_has_column), (2, right_has_column)] {
            let columns = if with_column {
                vec![Column::new("note", ColumnType::Integer, false)]
            } else {
                vec![]
            };
            let values = if with_column {
                vec![Some(Value::Integer(7))]
            } else {
                vec![]
            };
            store_one(
                &location.file(number),
                number,
                definition("ops", "events", columns, &[]),
                None,
                values,
            );
        }
        let receiver = union(&location.file(1), &location.file(2));
        let notes = receiver
            .prepare("SELECT note FROM combined ORDER BY _transect_position")
            .unwrap()
            .query_map([], |r| r.get::<_, Option<i64>>(0))
            .unwrap()
            .collect::<duckdb::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            notes,
            [left_has_column.then_some(7), right_has_column.then_some(7)]
        );
    }
}

#[test]
fn union_by_name_promotes_disjoint_tenant_structs() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let left = location.file(1);
    let right = location.file(2);
    store_one(
        &left,
        1,
        definition("ops", "events", vec![], &["org"]),
        Some(vec!["old".into()]),
        vec![],
    );
    store_one(
        &right,
        2,
        definition("ops", "events", vec![], &["account"]),
        Some(vec!["new".into()]),
        vec![],
    );
    let receiver = union(&left, &right);
    let rows = receiver
        .prepare(
            "SELECT _transect_tenant.org, _transect_tenant.account
        FROM combined ORDER BY _transect_position",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
            ))
        })
        .unwrap()
        .collect::<duckdb::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(
        rows,
        [(Some("old".into()), None), (None, Some("new".into()))]
    );
    let typ: String = receiver
        .query_row(
            "SELECT typeof(_transect_tenant) FROM combined LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(typ, "STRUCT(org VARCHAR, account VARCHAR)");
}

#[test]
fn replace_by_stored_position_commits_and_rolls_back_as_one_transaction() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    basic_file(&path).close().unwrap();
    let mut db = store::connection(&path, AccessMode::ReadWrite).unwrap();
    let tx = db.transaction().unwrap();
    // Here n is the logical slot. The neighbouring slot must survive either outcome.
    tx.execute_batch(
        "INSERT INTO ops.events (_transect_position,n) VALUES (2, 99);
        DELETE FROM ops.events WHERE _transect_position IN (1);
        INSERT INTO ops.events (_transect_position,n) VALUES (3, 42);",
    )
    .unwrap();
    tx.commit().unwrap();

    let tx = db.transaction().unwrap();
    tx.execute_batch(
        "DELETE FROM ops.events WHERE _transect_position IN (3);
        INSERT INTO ops.events (_transect_position,n) VALUES (4, 42);",
    )
    .unwrap();
    assert!(
        tx.execute_batch(
            "INSERT INTO ops.events (_transect_position,n) VALUES (5, CAST('bad' AS BIGINT))"
        )
        .is_err()
    );
    tx.rollback().unwrap();

    let rows = db
        .prepare("SELECT _transect_position, n FROM ops.events ORDER BY _transect_position")
        .unwrap()
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .unwrap()
        .collect::<duckdb::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(rows, [(2, 99), (3, 42)]);
}

#[test]
fn client_rejects_infinities_and_stores_the_finite_timestamp_limits() {
    use crate::{Config, Confluence, ProducerSettings, Production, WriteOutcome};
    use std::collections::BTreeMap;
    let location = Location::new();
    let confluence = Confluence::new(Config::default()).unwrap();
    let table = confluence
        .declare(definition(
            "ops",
            "times",
            vec![Column::new("instant", ColumnType::Timestamp, true)],
            &[],
        ))
        .unwrap();
    let mut production = Production::new(
        &location.0,
        "http://localhost",
        ProducerSettings::new("checks"),
    );
    production.final_push = Some(false);
    let run = confluence.establish(&production).unwrap();
    let dir = location.0.join(run.id());
    let client = confluence.get_client();
    for (micros, outcome) in [
        (i64::MIN, WriteOutcome::Accepted),
        (i64::MIN + 1, WriteOutcome::RejectedInvalid),
        (i64::MIN + 2, WriteOutcome::Accepted),
        (i64::MAX - 1, WriteOutcome::Accepted),
        (i64::MAX, WriteOutcome::RejectedInvalid),
    ] {
        assert_eq!(
            client.write(
                &table,
                BTreeMap::from([("instant".into(), Value::Timestamp(micros))])
            ),
            outcome
        );
    }
    run.end().unwrap();
    let _claim = claim(&dir);
    let db = read_only(&dir.join("00000001.duckdb"));
    let times: Vec<i64> = db
        .prepare("SELECT epoch_us(instant) FROM ops.times ORDER BY _transect_position")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<duckdb::Result<_>>()
        .unwrap();
    assert_eq!(times, [i64::MIN, i64::MIN + 2, i64::MAX - 1]);
}

fn write_all_types(path: &Path) {
    let columns = [
        ("flag", ColumnType::Boolean),
        ("n", ColumnType::Integer),
        ("f", ColumnType::Float),
        ("s", ColumnType::Text),
        ("bin", ColumnType::Bytes),
        ("ts", ColumnType::Timestamp),
        ("doc", ColumnType::Json),
    ]
    .map(|(name, typ)| Column::new(name, typ, false));
    let values = vec![
        Some(Value::Boolean(true)),
        Some(Value::Integer(i64::MIN)),
        Some(Value::Float(-1.5)),
        None,
        Some(Value::Bytes(vec![0, 255])),
        Some(Value::Timestamp(123_456)),
        Some(Value::Json(
            crate::CompactJson::parse(" [null, true] ").unwrap(),
        )),
    ];
    store_one(
        path,
        1,
        definition("ops", "typed", columns.into(), &[]),
        None,
        values,
    );
}

#[test]
fn all_seven_declared_types_keep_their_layout_and_values() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let path = location.file(1);
    write_all_types(&path);
    let db = read_only(&path);
    let layout: Vec<(String, String)> = db
        .prepare(
            "SELECT column_name, data_type FROM duckdb_columns() WHERE schema_name='ops'
                AND table_name='typed' ORDER BY column_index",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<duckdb::Result<_>>()
        .unwrap();
    let fields = [
        ("_transect_run_id", "VARCHAR"),
        ("_transect_position", "BIGINT"),
        ("_transect_observed_time", "TIMESTAMP"),
        ("_transect_attribution", "VARCHAR"),
        ("flag", "BOOLEAN"),
        ("n", "BIGINT"),
        ("f", "DOUBLE"),
        ("s", "VARCHAR"),
        ("bin", "BLOB"),
        ("ts", "TIMESTAMP"),
        ("doc", "VARCHAR"),
    ]
    .map(|(name, sql_type)| (name.to_owned(), sql_type.to_owned()));
    assert_eq!(layout, fields);
    let valid: bool = db.query_row("SELECT flag AND n = -9223372036854775808 AND f = -1.5 AND
        s IS NULL AND hex(bin) = '00FF' AND epoch_us(ts) = 123456 AND doc = '[null,true]' FROM ops.typed",
        [], |r| r.get(0)).unwrap();
    assert!(valid);
    let constraints: i64 = db
        .query_row(
            "SELECT count(*) FROM duckdb_constraints()
        WHERE schema_name IN ('transect','ops')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(constraints, 0);
}
