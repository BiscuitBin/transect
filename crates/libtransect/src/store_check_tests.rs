//! What decision 0013 says the build must check first, on this layout and through the
//! bundled `DuckDB`.

use super::{
    tests::{OTHER, RUN, producer, row, table_of, text},
    *,
};
use crate::{
    Column, ColumnType, Component, Json, JsonText, TableDefinition, Value,
    counts::{RunCounts, TableCounts},
    support::{Scratch, ask, reader},
};
use std::sync::Arc;

/// Stores rows of one table in a new file, and opens it as a receiver does.
fn stored(path: &Path, rows: &[Row]) -> Connection {
    let mut store = Store::open(path, RUN, 1).unwrap();
    store.store(rows).unwrap();
    store.close().unwrap();
    reader(path)
}

#[test]
fn an_instant_survives_exactly_when_the_client_takes_it() {
    let scratch = Scratch::new();
    let columns = vec![Column::new("moment", ColumnType::Timestamp, true)];
    let table = table_of(RUN, &TableDefinition::time_series("ops", "times", columns));
    // Python's `datetime` holds the years 1 to 9999: these go past both ends of them.
    let instants = [
        i64::MIN,
        i64::MIN + 1,
        i64::MIN + 2,
        -62_135_596_800_000_000,
        -62_135_596_800_000_001,
        -1,
        0,
        253_402_300_800_000_000,
        i64::MAX - 1,
        i64::MAX,
    ];
    let rows: Vec<_> = (1..)
        .zip(instants)
        .map(|(position, at)| row(&table, position, &[], vec![Some(Value::Timestamp(at))]))
        .collect();
    let db = stored(&scratch.file("1.duckdb"), &rows);
    // `i64::MIN` is finite to `isfinite`, and yet sorts below minus infinity.
    let sql = "SELECT isfinite(moment) AND moment > '-infinity' AND moment < 'infinity',
        epoch_us(moment) FROM ops.times ORDER BY _transect_position";
    let mut query = db.prepare(sql).unwrap();
    let found: Vec<(bool, Option<i64>)> = query
        .query_map([], |found| Ok((found.get(0)?, found.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(found.len(), instants.len());
    for (at, found) in instants.into_iter().zip(found) {
        let (ordinary, read) = found;
        let fits = Value::Timestamp(at).fits(ColumnType::Timestamp);
        assert_eq!(ordinary, fits, "{at}");
        assert!(!fits || read == Some(at), "{at}: {read:?}");
    }
}

/// For the maintainer: an instant within half a millisecond of either end keeps its value,
/// but `epoch_ms`, which rounds, then fails on the other rows of its table too.
#[test]
fn an_instant_leaves_its_neighbours_readable_except_at_the_very_ends() {
    let scratch = Scratch::new();
    let columns = vec![Column::new("moment", ColumnType::Timestamp, true)];
    let table = table_of(RUN, &TableDefinition::time_series("ops", "times", columns));
    for (at, readable) in [
        (-9_223_372_036_854_775_500, false),
        (-9_223_372_036_854_775_499, true),
        (253_402_300_800_000_000, true),
        (9_223_372_036_854_775_499, true),
        (9_223_372_036_854_775_500, false),
    ] {
        let rows = [(1, 0), (2, at)]
            .map(|(position, at)| row(&table, position, &[], vec![Some(Value::Timestamp(at))]));
        let path = scratch.file("1.duckdb");
        let db = stored(&path, &rows);
        let sql = "SELECT epoch_ms(moment) FROM ops.times WHERE _transect_position = 1";
        let read = db.query_row(sql, [], |found| found.get::<_, i64>(0));
        assert_eq!(read.is_ok(), readable, "{at}: {read:?}");
        drop(db);
        delete(&path).unwrap();
    }
}

/// `DuckDB` has no date before 290309-12-22 (BC), though it stores such an instant.
#[test]
fn an_instant_before_the_first_date_is_stored_but_has_no_day() {
    let scratch = Scratch::new();
    let columns = vec![Column::new("moment", ColumnType::Timestamp, true)];
    let table = table_of(RUN, &TableDefinition::time_series("ops", "times", columns));
    let first = -9_223_372_022_400_000_000;
    let rows = [(1, first), (2, first - 1)]
        .map(|(position, at)| row(&table, position, &[], vec![Some(Value::Timestamp(at))]));
    let db = stored(&scratch.file("1.duckdb"), &rows);
    for (position, at, has_day) in [(1, first, true), (2, first - 1, false)] {
        let read = |what: &str| {
            let sql =
                format!("SELECT epoch_us({what}) FROM ops.times WHERE _transect_position = ?");
            db.query_row(&sql, [position], |found| found.get::<_, i64>(0))
        };
        assert_eq!(read("moment").unwrap(), at);
        let day = read("date_trunc('day', moment::TIMESTAMP)");
        assert_eq!(day.is_ok(), has_day, "{at}: {day:?}");
    }
}

/// A table with a column of every type, in the order of their names as in the file.
fn every_type() -> TableDefinition {
    let columns = [
        ("a_flag", ColumnType::Boolean),
        ("b_count", ColumnType::Integer),
        ("c_ratio", ColumnType::Float),
        ("d_label", ColumnType::Text),
        ("e_raw", ColumnType::Bytes),
        ("f_at", ColumnType::Timestamp),
        ("g_doc", ColumnType::Json),
    ]
    .map(|(name, column_type)| Column::new(name, column_type, false));
    let mut definition = TableDefinition::time_series("ops", "typed", columns.into());
    definition.tenant_levels = Some(vec!["org".to_owned()]);
    definition
}

#[test]
fn a_file_has_the_columns_of_the_layout_and_no_constraint() {
    let scratch = Scratch::new();
    let absent = row(&table_of(RUN, &every_type()), 1, &[], vec![None; 7]);
    let db = stored(&scratch.file("1.duckdb"), &[absent]);
    for (table, columns) in [
        (
            "transect.file",
            "layout_version INTEGER, run_id UUID, file_number BIGINT",
        ),
        (
            "transect.tables",
            "namespace VARCHAR, name VARCHAR, definition VARCHAR",
        ),
        (
            "transect.producers",
            concat!(
                "run_id UUID, service VARCHAR, host VARCHAR, process VARCHAR, pid BIGINT, ",
                "parent_run_id UUID"
            ),
        ),
        (
            "ops.typed",
            concat!(
                "_transect_run_id UUID, _transect_position BIGINT, ",
                "_transect_observed_time TIMESTAMP WITH TIME ZONE, _transect_attribution VARCHAR, ",
                "_transect_tenant_org VARCHAR, a_flag BOOLEAN, b_count BIGINT, c_ratio DOUBLE, ",
                "d_label VARCHAR, e_raw BLOB, f_at TIMESTAMP WITH TIME ZONE, g_doc VARCHAR"
            ),
        ),
    ] {
        let sql = format!(
            "SELECT string_agg(column_name || ' ' || column_type, ', ') FROM (DESCRIBE {table})"
        );
        assert_eq!(ask(&db, &sql), columns, "{table}");
    }
    let absent = "SELECT concat_ws(' ', _transect_attribution, _transect_tenant_org,
        a_flag, b_count, c_ratio, d_label, e_raw, f_at, g_doc) FROM ops.typed";
    assert_eq!(ask(&db, absent), "unattributed");
    let constraints = "SELECT concat((SELECT count(*) FROM duckdb_constraints()), ' ',
        (SELECT count(*) FROM duckdb_indexes()))";
    assert_eq!(ask(&db, constraints), "0 0");
}

#[test]
fn every_type_keeps_its_value() {
    let scratch = Scratch::new();
    let members = [
        ("z".to_owned(), Json::Integer(1)),
        ("a".to_owned(), Json::Array(vec![Json::Null])),
    ];
    let every_byte: Vec<u8> = (0..=255).collect();
    let values = vec![
        Some(Value::Boolean(true)),
        Some(Value::Integer(i64::MIN)),
        Some(Value::Float(-0.0)),
        Some(text("a\0β")),
        Some(Value::Bytes(every_byte.clone())),
        Some(Value::Timestamp(123_456)),
        Some(Value::Json(
            JsonText::new(&Json::Object(members.into())).unwrap(),
        )),
    ];
    let whole = row(&table_of(RUN, &every_type()), 1, &["β\0z"], values);
    let db = stored(&scratch.file("1.duckdb"), &[whole]);
    let sql = "SELECT _transect_attribution, _transect_tenant_org, a_flag, b_count, c_ratio,
        d_label, e_raw, epoch_us(f_at), g_doc FROM ops.typed";
    db.query_row(sql, [], |found| {
        assert_eq!(found.get::<_, String>(0)?, "attributed");
        assert_eq!(found.get::<_, String>(1)?, "β\0z");
        assert!(found.get::<_, bool>(2)?);
        assert_eq!(found.get::<_, i64>(3)?, i64::MIN);
        assert_eq!(found.get::<_, f64>(4)?.to_bits(), (-0.0_f64).to_bits());
        assert_eq!(found.get::<_, String>(5)?, "a\0β");
        assert_eq!(found.get::<_, Vec<u8>>(6)?, every_byte);
        assert_eq!(found.get::<_, i64>(7)?, 123_456);
        assert_eq!(found.get::<_, String>(8)?, r#"{"a":[null],"z":1}"#);
        Ok(())
    })
    .unwrap();
}

fn words(db: &Connection, category: &str) -> Vec<String> {
    let sql = "SELECT DISTINCT keyword_name FROM duckdb_keywords()
        WHERE keyword_category LIKE ? ORDER BY keyword_name";
    let mut query = db.prepare(sql).unwrap();
    let words = query.query_map([category], |found| found.get(0)).unwrap();
    words.map(Result::unwrap).collect()
}

#[test]
fn a_keyword_can_name_a_namespace_a_table_and_a_level() {
    let scratch = Scratch::new();
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let mut names = words(&store.db, "reserved");
    assert!(names.len() > 50, "{names:?}");
    names.push("memory".to_owned());
    let rows = names.iter().map(|word| {
        let columns = vec![Column::new("value", ColumnType::Text, true)];
        let mut definition = TableDefinition::time_series(word, word, columns);
        definition.tenant_levels = Some(vec![word.clone()]);
        row(
            &table_of(RUN, &definition),
            1,
            &[word],
            vec![Some(text(word))],
        )
    });
    store.store(&rows.collect::<Vec<_>>()).unwrap();
    for word in &names {
        let sql = format!(r#"SELECT value || _transect_tenant_{word} FROM "{word}"."{word}""#);
        assert_eq!(ask(&store.db, &sql), format!("{word}{word}"));
    }
    assert_eq!(store.close().unwrap().rows.len(), names.len());
}

/// Every one is a column of the key, whose names the store uses the most.
#[test]
fn a_keyword_can_name_a_column() {
    let scratch = Scratch::new();
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let names = words(&store.db, "%");
    let key = names
        .iter()
        .map(|word| Column::new(word, ColumnType::Text, true));
    let definition = TableDefinition::keyed_state("ops", "words", key.collect(), vec![]);
    let table = table_of(RUN, &definition);
    let values = || names.iter().map(|word| Some(text(word))).collect();
    let batch = [1, 2].map(|position| row(&table, position, &[], values()));
    store.store(&batch).unwrap();
    let sql = r#"SELECT concat_ws(' ', count(*), any_value("order"), any_value("select"))
        FROM ops.words"#;
    assert_eq!(ask(&store.db, sql), "1 order select");
}

/// Reads of the file of ticket 45's worked example, and what each finds.
const WORKED_EXAMPLE: [(&str, &str); 6] = [
    (
        "FROM transect.file SELECT concat_ws(' ', layout_version, run_id, file_number)",
        "1 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17 1",
    ),
    (
        "FROM transect.producers SELECT concat_ws(' ', run_id, service, host, process, pid, parent_run_id)",
        concat!(
            "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17 billing-worker billing-worker-7c9f8b-xk2pq ",
            "ingest_task 4821 0192f3a0-9100-7a00-8001-2b4c6d8e0f10"
        ),
    ),
    (
        "FROM transect.tables SELECT definition WHERE namespace = 'ops' AND name = 'request_log'",
        concat!(
            r#"{"columns":[{"name":"ms","required":false,"type":"float"},"#,
            r#"{"name":"path","required":true,"type":"text"},"#,
            r#"{"name":"status","required":true,"type":"integer"}],"#,
            r#""component":{"name":"acme_http_client","version":"2.3.1"},"#,
            r#""key":[],"kind":"time_series","tenant_levels":["org","env"],"#,
            r#""tenant_scope":"tenant_scoped"}"#
        ),
    ),
    (
        "FROM transect.tables SELECT definition WHERE namespace = 'ops' AND name = 'job_state'",
        concat!(
            r#"{"columns":[{"name":"job","required":true,"type":"integer"},"#,
            r#"{"name":"status","required":true,"type":"text"}],"#,
            r#""component":null,"key":["job"],"kind":"keyed_state","#,
            r#""tenant_levels":["org"],"tenant_scope":"tenant_scoped"}"#
        ),
    ),
    (
        "FROM ops.request_log SELECT string_agg(concat_ws('|', _transect_position,
                epoch_ms(_transect_observed_time), _transect_attribution,
                coalesce(_transect_tenant_org, 'NULL'), coalesce(_transect_tenant_env, 'NULL'),
                path, status, coalesce(ms::VARCHAR, 'NULL')), ' ' ORDER BY _transect_position)",
        concat!(
            "1|1796724000100|attributed|acme|prod|/a|200|12.5 ",
            "2|1796724000310|unattributed|NULL|NULL|/b|500|NULL"
        ),
    ),
    (
        "FROM ops.job_state SELECT string_agg(concat_ws('|', _transect_run_id, _transect_position,
                epoch_ms(_transect_observed_time), _transect_attribution, _transect_tenant_org,
                job, status), ' ')",
        "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17|5|1796724001020|attributed|acme|7|done",
    ),
];

fn worked_tables() -> [TableDefinition; 2] {
    let columns = vec![
        Column::new("path", ColumnType::Text, true),
        Column::new("status", ColumnType::Integer, true),
        Column::new("ms", ColumnType::Float, false),
    ];
    let mut log = TableDefinition::time_series("ops", "request_log", columns);
    log.component = Some(Component::new(
        "acme_http_client".to_owned(),
        Some("2.3.1".to_owned()),
    ));
    log.tenant_levels = Some(vec!["org".to_owned(), "env".to_owned()]);
    let key = vec![Column::new("job", ColumnType::Integer, true)];
    let values = vec![Column::new("status", ColumnType::Text, true)];
    let mut state = TableDefinition::keyed_state("ops", "job_state", key, values);
    state.tenant_levels = Some(vec!["org".to_owned()]);
    [log, state]
}

/// Ticket 45's worked example. The file has the columns in the order of their names.
#[test]
fn the_worked_example_is_what_the_file_holds() {
    let mut info = producer(RUN);
    info.service = "billing-worker".to_owned();
    info.host = Some("billing-worker-7c9f8b-xk2pq".to_owned());
    info.process = Some("ingest_task".to_owned());
    info.pid = Some(4821);
    info.parent_run_id = Some(OTHER);
    let run = Arc::new(RunCounts::new(info, None));
    let [log, state] = worked_tables().map(|definition| {
        let definition = Arc::new(definition.checked().unwrap());
        Arc::new(TableCounts::new(definition, Arc::clone(&run)))
    });

    let request = |position, tenant, ms, path, status| {
        let values = vec![ms, Some(text(path)), Some(Value::Integer(status))];
        row(&log, position, tenant, values)
    };
    let job = |position, status| {
        let values = vec![Some(Value::Integer(7)), Some(text(status))];
        row(&state, position, &["acme"], values)
    };
    let mut rows = [
        request(1, &["acme", "prod"], Some(Value::Float(12.5)), "/a", 200),
        request(2, &[], None, "/b", 500),
        job(3, "queued"),
        job(4, "running"),
        job(5, "done"),
    ];
    // 2026-12-08 10:00:00 UTC, and the hundredths of a second after it.
    for (row, hundredths) in rows.iter_mut().zip([10, 31, 50, 80, 102]) {
        row.observed_micros = 1_796_724_000_000_000 + hundredths * 10_000;
    }
    let scratch = Scratch::new();
    let db = stored(&scratch.file("1.duckdb"), &rows);

    for (sql, expected) in WORKED_EXAMPLE {
        assert_eq!(ask(&db, sql), expected);
    }
}

/// Ticket 45's union example: a later version of a table in another run's file.
#[test]
fn files_of_two_versions_of_a_table_unite_by_name() {
    let scratch = Scratch::new();
    let version = |run_id, levels: [&str; 2], column: Column| {
        let columns = vec![Column::new("path", ColumnType::Text, true), column];
        let mut table = TableDefinition::time_series("ops", "request_log", columns);
        table.tenant_levels = Some(levels.map(str::to_owned).into());
        table_of(run_id, &table)
    };
    // Sorted by name, `bytes_out` comes before `path` and `ms` does too.
    let first = version(
        RUN,
        ["org", "env"],
        Column::new("ms", ColumnType::Float, false),
    );
    let later = Column::new("bytes_out", ColumnType::Integer, false);
    let second = version(OTHER, ["org", "region"], later);
    let first = row(
        &first,
        1,
        &["acme", "prod"],
        vec![Some(Value::Float(1.5)), Some(text("/a"))],
    );
    let second = row(
        &second,
        1,
        &["acme", "eu"],
        vec![Some(Value::Integer(9)), Some(text("/b"))],
    );
    let [a, b] = ["a.duckdb", "b.duckdb"].map(|name| scratch.file(name));
    drop(stored(&a, &[first]));
    drop(stored(&b, &[second]));

    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(&format!(
        "ATTACH '{}' AS a (READ_ONLY); ATTACH '{}' AS b (READ_ONLY)",
        a.display(),
        b.display()
    ))
    .unwrap();
    let sql = "SELECT string_agg(concat_ws('|', path, _transect_tenant_org,
            coalesce(_transect_tenant_env, '-'), coalesce(_transect_tenant_region, '-'),
            coalesce(ms::VARCHAR, '-'), coalesce(bytes_out::VARCHAR, '-')), ' ' ORDER BY path)
        FROM (SELECT * FROM a.ops.request_log UNION ALL BY NAME SELECT * FROM b.ops.request_log)";
    assert_eq!(ask(&db, sql), "/a|acme|prod|-|1.5|- /b|acme|-|eu|-|9");
}
