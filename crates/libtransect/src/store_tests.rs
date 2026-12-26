use super::*;
use crate::{
    Attribution, Column, ColumnType, TableDefinition, Value,
    counts::{RunCounts, TableCounts},
    producer::ProducerInfo,
    support::{Scratch, abort_in_child, ask, child_directory, reader},
};
use std::{fs, sync::Arc, time::Instant};

/// The run of the writer in most tests, and another.
pub(super) const RUN: Uuid = Uuid::from_u128(0x0192_f3a1_7c2e_7b10_9a41_5d2f_8e6c_0b17);
pub(super) const OTHER: Uuid = Uuid::from_u128(0x0192_f3a0_9100_7a00_8001_2b4c_6d8e_0f10);

pub(super) fn producer(run_id: Uuid) -> ProducerInfo {
    ProducerInfo {
        run_id,
        service: "tests".to_owned(),
        host: None,
        process: None,
        pid: None,
        parent_run_id: None,
    }
}

/// A run's hold on a table, as each of its rows has it.
pub(super) fn table_of(run_id: Uuid, definition: &TableDefinition) -> Arc<TableCounts> {
    let run = Arc::new(RunCounts::new(producer(run_id), None));
    let definition = definition.clone().checked().unwrap();
    Arc::new(TableCounts::new(Arc::new(definition), run))
}

/// A row whose tenant is given by all of its levels, or by none.
pub(super) fn row(
    table: &Arc<TableCounts>,
    position: u64,
    tenant: &[&str],
    values: Vec<Option<Value>>,
) -> Row {
    let levels = table.definition.levels();
    let attribution = match (levels.is_empty(), tenant.is_empty()) {
        (true, _) => Attribution::Untenanted,
        (_, false) => Attribution::Attributed,
        (_, true) => Attribution::Unattributed,
    };
    let given = |index: usize| tenant.get(index).map(|level| (*level).to_owned());
    Row {
        table: Arc::clone(table),
        position,
        observed_micros: 1_798_243_200_000_001,
        attribution,
        tenant: (0..levels.len()).map(given).collect(),
        values,
        size: 0,
    }
}

pub(super) fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

/// A tenant-free time series table of one optional integer.
fn events(name: &str) -> TableDefinition {
    let columns = vec![Column::new("n", ColumnType::Integer, false)];
    TableDefinition::time_series("ops", name, columns)
}

fn event(table: &Arc<TableCounts>, position: u64) -> Row {
    row(table, position, &[], vec![Some(Value::Integer(42))])
}

fn digest(path: &Path) -> String {
    let bytes = fs::read(path).unwrap();
    Connection::open_in_memory()
        .unwrap()
        .query_row("SELECT sha256(?::BLOB)", [bytes], |found| found.get(0))
        .unwrap()
}

fn counted<const N: usize>(of: [(Uuid, &str, u64); N]) -> RowCounts {
    of.map(|(run_id, name, rows)| ((run_id, "ops".to_owned(), name.to_owned()), rows))
        .into()
}

/// How many threads this process has, where the system says.
fn threads() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Threads:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

// ------------------------------------------------------------- batches ---

#[test]
fn a_batch_holds_rows_of_several_runs_and_tables() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let mut store = Store::open(&path, RUN, 1).unwrap();
    let [first, second] = [events("first"), events("second")];
    let own = table_of(RUN, &first);
    let own_second = table_of(RUN, &second);
    let other = table_of(OTHER, &first);
    let batch = [
        event(&own, 1),
        event(&other, 7),
        event(&own_second, 2),
        event(&own, 3),
    ];
    let stored = store.store(&batch).unwrap();
    let expected = [(RUN, "first", 2), (RUN, "second", 1), (OTHER, "first", 1)];
    assert_eq!(stored.rows, counted(expected));
    assert_eq!(stored.highest_positions, [(RUN, 3), (OTHER, 7)].into());
    let stored = store.store(&[event(&own, 4)]).unwrap();
    assert_eq!(stored.rows, counted([(RUN, "first", 1)]));
    assert_eq!(stored.highest_positions, [(RUN, 4)].into());
    assert_eq!(store.store(&[]).unwrap(), Stored::default());

    let closed = store.close().unwrap();
    let expected = [(RUN, "first", 3), (RUN, "second", 1), (OTHER, "first", 1)];
    assert_eq!(closed.rows, counted(expected));
    let db = reader(&path);
    // Each table and each run is named once, whichever batch brought it.
    let sql = "SELECT string_agg(namespace || '.' || name, ' ' ORDER BY name) FROM transect.tables";
    assert_eq!(ask(&db, sql), "ops.first ops.second");
    let sql = "SELECT string_agg(run_id, ' ' ORDER BY run_id) FROM transect.producers";
    assert_eq!(ask(&db, sql), format!("{OTHER} {RUN}"));
}

#[test]
fn a_batch_that_fails_leaves_the_earlier_ones_and_the_store() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let mut store = Store::open(&path, RUN, 1).unwrap();
    let kept = table_of(RUN, &events("kept"));
    store.store(&[event(&kept, 1)]).unwrap();

    // `z` comes last, once a new run, a new table and rows of both are in place.
    let new = table_of(OTHER, &events("new"));
    let broken = table_of(RUN, &events("z"));
    let batch = [
        event(&kept, 2),
        event(&new, 1),
        row(&broken, 3, &[], vec![None, None]),
    ];
    let failed = store.store(&batch).unwrap_err();
    assert!(failed.usable, "{}", failed.error);

    // The same run and table are still new to the file.
    store.store(&[event(&new, 2)]).unwrap();
    let closed = store.close().unwrap();
    let expected = counted([(RUN, "kept", 1), (OTHER, "new", 1)]);
    assert_eq!(closed.rows, expected);
    let sql = "SELECT concat((SELECT count(*) FROM transect.tables), ' ',
        (SELECT count(*) FROM transect.producers))";
    assert_eq!(ask(&reader(&path), sql), "2 2");
}

#[test]
fn an_error_that_only_the_flush_finds_fails_the_batch() {
    let scratch = Scratch::new();
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let table = table_of(RUN, &events("first"));
    store.store(&[event(&table, 1)]).unwrap();
    // The layout has no constraint; this one stands for whatever a flush may meet.
    let constrain = "ALTER TABLE ops.first ALTER COLUMN n SET NOT NULL";
    store.db.execute_batch(constrain).unwrap();
    let failed = store.store(&[row(&table, 2, &[], vec![None])]).unwrap_err();
    assert!(
        failed.error.to_string().contains("NOT NULL"),
        "{}",
        failed.error
    );
    assert!(failed.usable);
    assert_eq!(store.close().unwrap().rows, counted([(RUN, "first", 1)]));
}

#[test]
fn a_store_that_no_longer_answers_says_so_and_keeps_its_earlier_batches() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let mut store = Store::open(&path, RUN, 1).unwrap();
    let table = table_of(RUN, &events("first"));
    store.store(&[event(&table, 1)]).unwrap();
    // The next commit brings a checkpoint with it, which fails halfway.
    let break_it =
        "SET checkpoint_threshold = '1KB'; PRAGMA debug_checkpoint_abort = 'before_header'";
    store.db.execute_batch(break_it).unwrap();
    let batch: Vec<_> = (2..=2000).map(|position| event(&table, position)).collect();
    let failed = store.store(&batch).unwrap_err();
    assert!(!failed.usable, "{}", failed.error);

    let error = store.close().unwrap_err();
    assert!(!error.is_damage(), "{error}");
    let closed = recover(&path, RUN, 1).unwrap();
    assert_eq!(closed.rows, counted([(RUN, "first", 1)]));
}

// ------------------------------------------------------------- one file ---

#[test]
fn a_file_grows_with_its_log_and_closes_into_one_file() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let mut store = Store::open(&path, RUN, 1).unwrap();
    let empty = store.size();
    let table = table_of(RUN, &events("first"));
    let batch: Vec<_> = (1..=1000).map(|position| event(&table, position)).collect();
    store.store(&batch).unwrap();
    assert_eq!(scratch.names(), ["1.duckdb", "1.duckdb.wal"]);
    let on_disk =
        ["1.duckdb", "1.duckdb.wal"].map(|name| fs::metadata(scratch.file(name)).unwrap().len());
    assert_eq!(store.size(), on_disk.iter().sum::<u64>());
    assert!(store.size() > empty);

    let closed = store.close().unwrap();
    assert_eq!(scratch.names(), ["1.duckdb"]);
    assert_eq!(closed.size, fs::metadata(&path).unwrap().len());
    delete(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn a_file_without_rows_says_so() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let store = Store::open(&path, RUN, 1).unwrap();
    // The consumer hands the store to another thread for each step.
    let closing = std::thread::spawn(move || store.close());
    let closed = closing.join().unwrap().unwrap();
    assert!(closed.rows.is_empty());
    assert_eq!(recover(&path, RUN, 1).unwrap(), closed);
}

#[test]
fn a_file_that_cannot_be_made_leaves_nothing() {
    let scratch = Scratch::new();
    let error = Store::open(&scratch.file("missing/1.duckdb"), RUN, 1).unwrap_err();
    assert!(!error.is_damage(), "{error}");
    let error = Store::open(&scratch.file("1.duckdb"), RUN, u64::MAX).unwrap_err();
    assert!(scratch.names().is_empty(), "{error}");

    let path = scratch.file("1.duckdb");
    fs::write(&path, b"mine").unwrap();
    let error = Store::open(&path, RUN, 1).unwrap_err();
    assert!(!error.is_damage(), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"mine");
}

#[test]
fn everything_beside_a_file_goes_with_it() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    for name in [
        "1.duckdb",
        "1.duckdb.wal",
        "1.duckdb.wal.checkpoint",
        "1.duckdb.wal.recovery",
        "2.duckdb",
    ] {
        fs::write(scratch.file(name), b"x").unwrap();
    }
    fs::create_dir(scratch.file("1.duckdb.tmp")).unwrap();
    fs::write(scratch.file("1.duckdb.tmp/spill"), b"x").unwrap();
    assert_eq!(size_on_disk(&path), 4);
    delete(&path).unwrap();
    delete(&path).unwrap();
    assert_eq!(scratch.names(), ["2.duckdb"]);
    assert_eq!(size_on_disk(&path), 0);
    fs::create_dir(&path).unwrap();
    delete(&path).unwrap_err();
}

#[test]
fn every_connection_keeps_to_the_limits() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    Store::open(&path, RUN, 1).unwrap().close().unwrap();
    for mode in [AccessMode::ReadWrite, AccessMode::ReadOnly] {
        let db = files::connect(&path, mode).unwrap();
        for (name, expected) in [
            ("threads", "1"),
            ("async_threads", "0"),
            ("memory_limit", "128.0 MiB"),
            ("checkpoint_threshold", "16.0 MiB"),
            ("autoinstall_known_extensions", "false"),
            ("autoload_known_extensions", "false"),
            ("enable_external_access", "false"),
            ("allow_persistent_secrets", "false"),
        ] {
            let sql = format!("SELECT value FROM duckdb_settings() WHERE name = '{name}'");
            assert_eq!(ask(&db, &sql), expected, "{name}");
        }
        let extensions = ask(&db, "SELECT current_setting('extension_directory')");
        assert!(extensions.ends_with("1.duckdb.extensions"), "{extensions}");
    }
    assert_eq!(scratch.names(), ["1.duckdb"]);
}

#[test]
fn a_log_beside_a_closed_file_is_an_error() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let store = Store::open(&path, RUN, 1).unwrap();
    fs::write(scratch.file("1.duckdb.wal.recovery"), b"x").unwrap();
    let error = store.close().unwrap_err();
    assert!(error.to_string().contains("a log is left"), "{error}");
}

// ------------------------------------------------------------- recovery ---

#[test]
fn a_file_whose_writer_was_killed_is_recovered_in_place() {
    if let Some(directory) = child_directory() {
        // In a process where no other test runs, `DuckDB` is seen to add no thread.
        let before = threads();
        let mut store = Store::open(&directory.join("1.duckdb"), RUN, 1).unwrap();
        assert_eq!(threads(), before);
        let table = table_of(OTHER, &events("first"));
        store.store(&[event(&table, 1), event(&table, 2)]).unwrap();
        assert_eq!(threads(), before);
        std::process::abort();
    }
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    abort_in_child(
        "store::tests::a_file_whose_writer_was_killed_is_recovered_in_place",
        scratch.path(),
    );
    assert_eq!(scratch.names(), ["1.duckdb", "1.duckdb.wal"]);

    let closed = recover(&path, RUN, 1).unwrap();
    assert_eq!(closed.rows, counted([(OTHER, "first", 2)]));
    assert_eq!(scratch.names(), ["1.duckdb"]);
    assert_eq!(closed.size, fs::metadata(&path).unwrap().len());

    // Reading it again changes no byte, so a repeated push is the same.
    let before = digest(&path);
    assert_eq!(recover(&path, RUN, 1).unwrap(), closed);
    assert_eq!(
        ask(&reader(&path), "SELECT service FROM transect.producers"),
        "tests"
    );
    assert_eq!(digest(&path), before);
    assert_eq!(scratch.names(), ["1.duckdb"]);
}

/// `DuckDB` locks a file that it opens to write, so only a reader can join a reader.
#[test]
fn a_closed_file_is_counted_while_another_process_reads_it() {
    if let Some(directory) = child_directory() {
        recover(&directory.join("1.duckdb"), RUN, 1).unwrap();
        std::process::abort();
    }
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    Store::open(&path, RUN, 1).unwrap().close().unwrap();
    let _reading = reader(&path);
    abort_in_child(
        "store::tests::a_closed_file_is_counted_while_another_process_reads_it",
        scratch.path(),
    );
}

#[test]
fn a_file_whose_writer_was_killed_while_making_it_has_no_rows() {
    if let Some(directory) = child_directory() {
        let _made = Store::open(&directory.join("1.duckdb"), RUN, 1).unwrap();
        let db = files::connect(&directory.join("2.duckdb"), AccessMode::ReadWrite).unwrap();
        db.execute_batch("BEGIN; CREATE SCHEMA transect; CREATE TABLE transect.file (n BIGINT)")
            .unwrap();
        std::process::abort();
    }
    let scratch = Scratch::new();
    let test = "store::tests::a_file_whose_writer_was_killed_while_making_it_has_no_rows";
    abort_in_child(test, scratch.path());
    assert_eq!(scratch.names(), ["1.duckdb", "1.duckdb.wal", "2.duckdb"]);
    let paths = ["1.duckdb", "2.duckdb"].map(|name| scratch.file(name));
    for path in &paths {
        assert!(recover(path, RUN, 1).unwrap().rows.is_empty());
    }

    // `DuckDB` writes the headers of a new file in three steps.
    let headers = fs::read(&paths[1]).unwrap();
    for length in [0, 4096, 8192, 12_288] {
        fs::write(&paths[1], &headers[..length]).unwrap();
        let closed = recover(&paths[1], RUN, 1).unwrap();
        assert!(closed.rows.is_empty(), "{length} bytes");
    }
}

#[test]
fn a_log_that_was_cut_off_loses_only_its_last_batch() {
    let scratch = Scratch::new();
    let table = table_of(RUN, &events("first"));
    let mut store = Store::open(&scratch.file("open.duckdb"), RUN, 1).unwrap();
    store.store(&[event(&table, 1)]).unwrap();
    store.store(&[event(&table, 2)]).unwrap();
    let log = fs::read(scratch.file("open.duckdb.wal")).unwrap();
    let path = scratch.file("1.duckdb");
    for (cut, rows) in [(log.len() - 10, 1), (100, 0), (1, 0), (0, 0)] {
        fs::copy(scratch.file("open.duckdb"), &path).unwrap();
        fs::write(scratch.file("1.duckdb.wal"), &log[..cut]).unwrap();
        let closed = recover(&path, RUN, 1).unwrap();
        let found: u64 = closed.rows.values().sum();
        assert_eq!(found, rows, "cut to {cut} bytes");
        assert!(!scratch.file("1.duckdb.wal").exists(), "cut to {cut} bytes");
        delete(&path).unwrap();
    }
}

#[test]
fn a_file_whose_close_failed_can_be_recovered() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let mut store = Store::open(&path, RUN, 1).unwrap();
    store
        .store(&[event(&table_of(RUN, &events("first")), 1)])
        .unwrap();
    store
        .db
        .execute_batch("BEGIN; CREATE TABLE pending (n BIGINT)")
        .unwrap();
    let error = store.close().unwrap_err();
    assert!(!error.is_damage(), "{error}");
    // Dropping the connection still wrote what was committed.
    assert_eq!(scratch.names(), ["1.duckdb"]);
    let closed = recover(&path, RUN, 1).unwrap();
    assert_eq!(closed.rows, counted([(RUN, "first", 1)]));
}

#[test]
fn a_file_that_is_not_what_its_name_says_is_damaged() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let make = || Store::open(&path, RUN, 1).unwrap().close().unwrap();
    make();
    for (run_id, number) in [(OTHER, 1), (RUN, 2)] {
        assert!(recover(&path, run_id, number).unwrap_err().is_damage());
    }
    for change in [
        "UPDATE transect.file SET layout_version = 2",
        "UPDATE transect.file SET run_id = NULL",
        "INSERT INTO transect.file SELECT * FROM transect.file",
        "DROP TABLE transect.file",
        "ALTER TABLE transect.file DROP COLUMN file_number",
        "ALTER TABLE transect.file ALTER run_id TYPE VARCHAR; UPDATE transect.file SET run_id = 'x'",
        "INSERT INTO transect.tables VALUES (NULL, NULL, NULL)",
        "CREATE TABLE t AS SELECT 'x' AS _transect_run_id;
            INSERT INTO transect.tables VALUES ('main', 't', '{}')",
    ] {
        delete(&path).unwrap();
        make();
        let db = files::connect(&path, AccessMode::ReadWrite).unwrap();
        db.execute_batch(change).unwrap();
        db.close().unwrap();
        let error = recover(&path, RUN, 1).unwrap_err();
        assert!(error.is_damage(), "{change}: {error}");
    }
}

#[test]
fn a_missing_file_is_not_a_damaged_one() {
    let scratch = Scratch::new();
    let error = recover(&scratch.file("1.duckdb"), RUN, 1).unwrap_err();
    assert!(!error.is_damage(), "{error}");
}

#[test]
fn damage_is_recognised_wherever_it_is() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let table = table_of(RUN, &events("first"));
    let mut store = Store::open(&path, RUN, 1).unwrap();
    store.store(&[event(&table, 1)]).unwrap();
    let log = fs::read(scratch.file("1.duckdb.wal")).unwrap();
    store.close().unwrap();
    let whole = fs::read(&path).unwrap();

    let flipped = |bytes: &[u8], range: std::ops::Range<usize>| {
        let mut bytes = bytes.to_vec();
        bytes[range].iter_mut().for_each(|byte| *byte ^= 0xff);
        bytes
    };
    for (damage, bytes, log) in [
        ("no database", b"not a database".repeat(1000), None),
        ("cut short", whole[..20_000].to_vec(), None),
        ("the magic bytes", flipped(&whole, 8..12), None),
        ("a header's checksum", flipped(&whole, 4296..4297), None),
        ("another file's log", whole.clone(), Some(log.clone())),
        ("a log's entry", whole.clone(), Some(flipped(&log, 8..24))),
    ] {
        fs::write(&path, bytes).unwrap();
        if let Some(log) = log {
            fs::write(scratch.file("1.duckdb.wal"), log).unwrap();
        }
        let error = recover(&path, RUN, 1).unwrap_err();
        assert!(error.is_damage(), "{damage}: {error}");
        delete(&path).unwrap();
    }
}

// ------------------------------------------------------------- measures ---

/// Prints what the hand-back quotes. The times depend on the machine, so none is checked.
#[test]
fn a_file_takes_a_hundred_thousand_rows() {
    let scratch = Scratch::new();
    let columns = vec![
        Column::new("path", ColumnType::Text, true),
        Column::new("ms", ColumnType::Float, false),
        Column::new("status", ColumnType::Integer, true),
    ];
    let definition = TableDefinition::time_series("ops", "request_log", columns);
    let table = table_of(RUN, &definition);
    let rows: Vec<_> = (1..=100_000_u32)
        .map(|n| {
            let path = text(&format!("/items/{}", n.rem_euclid(500)));
            let values = vec![
                Some(Value::Float(f64::from(n) / 7.0)),
                Some(path),
                Some(Value::Integer(200)),
            ];
            row(&table, n.into(), &[], values)
        })
        .collect();
    for (number, (count, batch)) in
        (1..).zip([(1, 1), (1000, 1000), (100_000, 1000), (100_000, 4096)])
    {
        let path = scratch.file("1.duckdb");
        let mut store = Store::open(&path, RUN, number).unwrap();
        let started = Instant::now();
        for batch in rows[..count].chunks(batch) {
            store.store(batch).unwrap();
        }
        let stored = started.elapsed();
        let open = store.size();
        let started = Instant::now();
        let closed = store.close().unwrap();
        println!(
            "{count} rows in batches of {batch}: stored in {stored:?}, closed in {:?}, {open} bytes open, {} closed",
            started.elapsed(),
            closed.size
        );
        assert_eq!(closed.rows.values().sum::<u64>(), count as u64);
        delete(&path).unwrap();
    }
}
