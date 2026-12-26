//! One row for each keyed slot, on disk.

use super::{
    tests::{OTHER, RUN, row, table_of, text},
    *,
};
use crate::{
    Column, ColumnType, TableDefinition, Value,
    counts::TableCounts,
    support::{Scratch, ask, reader},
};
use std::{sync::Arc, time::Instant};

/// A table of one value, `n`, for each key within its tenant, if it has tenants.
fn settings(key: Vec<Column>, levels: &[&str]) -> TableDefinition {
    let values = vec![Column::new("n", ColumnType::Integer, true)];
    let mut table = TableDefinition::keyed_state("ops", "settings", key, values);
    let levels: Vec<_> = levels.iter().map(|level| (*level).to_owned()).collect();
    table.tenant_levels = Some(levels).filter(|levels| !levels.is_empty());
    table
}

fn text_key() -> Vec<Column> {
    vec![Column::new("key", ColumnType::Text, true)]
}

/// A row for a text key whose value is its position, to tell the rows apart.
fn set(table: &Arc<TableCounts>, position: u64, tenant: &[&str], key: &str) -> Row {
    let n = Value::Integer(position.try_into().unwrap());
    row(table, position, tenant, vec![Some(text(key)), Some(n)])
}

/// What the table holds, as `run/position`, where the run is `own` or `other`.
fn held(db: &Connection) -> String {
    let sql = format!(
        "SELECT coalesce(string_agg(if(_transect_run_id = '{RUN}', 'own', 'other') || '/' || n, ' '
            ORDER BY n), '') FROM ops.settings WHERE n = _transect_position"
    );
    ask(db, &sql)
}

#[test]
fn the_highest_position_of_a_run_stays_in_its_slot() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let table = table_of(RUN, &settings(text_key(), &["org", "region"]));
    let mut store = Store::open(&path, RUN, 1).unwrap();
    let [a, swapped, none]: [&[&str]; 3] = [&["a", "b"], &["b", "a"], &[]];
    // Five slots: the tenant, its absence and the key each tell one from another.
    let batch = [
        set(&table, 8, a, "k"),
        set(&table, 1, a, "k"),
        set(&table, 2, none, "k"),
        set(&table, 3, swapped, "k"),
        set(&table, 4, a, "other"),
        set(&table, 6, none, "K"),
    ];
    let stored = store.store(&batch).unwrap();
    assert_eq!(held(&store.db), "own/2 own/3 own/4 own/6 own/8");
    // A row that another has replaced is stored all the same.
    assert_eq!(stored.rows.values().sum::<u64>(), 6);
    assert_eq!(stored.highest_positions, [(RUN, 8)].into());

    // In a later batch, a lower position changes nothing and a higher one replaces.
    let batch = [set(&table, 5, a, "k"), set(&table, 9, none, "k")];
    let stored = store.store(&batch).unwrap();
    assert_eq!(held(&store.db), "own/3 own/4 own/6 own/8 own/9");
    assert_eq!(stored.rows.values().sum::<u64>(), 2);

    // The closed file counts what it holds.
    let closed = store.close().unwrap();
    assert_eq!(closed.rows.values().sum::<u64>(), 5);
    assert_eq!(held(&reader(&path)), "own/3 own/4 own/6 own/8 own/9");
}

#[test]
fn between_runs_the_row_that_arrives_last_stays() {
    let scratch = Scratch::new();
    let definition = settings(text_key(), &[]);
    let own = table_of(RUN, &definition);
    let other = table_of(OTHER, &definition);
    let own = |position| set(&own, position, &[], "k");
    let other = |position| set(&other, position, &[], "k");
    // Each is stored in one batch, in two at every place, and in a batch for each row:
    // where a batch ends depends on time, and must not show in the file.
    for (arrivals, expected) in [
        (vec![own(9), other(1)], "other/1"),
        (vec![other(9), own(1)], "own/1"),
        (vec![own(9), own(8)], "own/9"),
        (vec![own(9), other(1), own(10)], "own/10"),
        // Nothing remembers a row that another run's row has replaced.
        (vec![own(9), other(1), own(8)], "own/8"),
        (vec![own(9), other(1), own(8), own(7)], "own/8"),
    ] {
        let two = (0..arrivals.len()).map(|at| vec![&arrivals[..at], &arrivals[at..]]);
        for batches in two.chain([arrivals.chunks(1).collect()]) {
            let path = scratch.file("1.duckdb");
            let mut store = Store::open(&path, RUN, 1).unwrap();
            for batch in &batches {
                store.store(batch).unwrap();
            }
            let shape: Vec<_> = batches.iter().map(|batch| batch.len()).collect();
            assert_eq!(held(&store.db), expected, "batches of {shape:?}");
            store.close().unwrap();
            delete(&path).unwrap();
        }
    }
}

#[test]
fn a_run_whose_rows_were_all_replaced_is_still_a_producer() {
    let scratch = Scratch::new();
    let path = scratch.file("1.duckdb");
    let definition = settings(text_key(), &[]);
    let mut store = Store::open(&path, RUN, 1).unwrap();
    for (run_id, position) in [(RUN, 9), (OTHER, 1)] {
        let table = table_of(run_id, &definition);
        let stored = store.store(&[set(&table, position, &[], "k")]).unwrap();
        assert_eq!(stored.highest_positions, [(run_id, position)].into());
    }
    let closed = store.close().unwrap();
    let key = (OTHER, "ops".to_owned(), "settings".to_owned());
    assert_eq!(closed.rows, [(key, 1)].into());
    let producers = "SELECT count(*)::VARCHAR FROM transect.producers";
    assert_eq!(ask(&reader(&path), producers), "2");
}

#[test]
fn a_replacement_that_fails_changes_nothing() {
    let scratch = Scratch::new();
    let table = table_of(RUN, &settings(text_key(), &["org"]));
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    store.store(&[set(&table, 1, &[], "k")]).unwrap();

    let mut broken = set(&table, 3, &[], "k");
    broken.values.push(None);
    let failed = store
        .store(&[set(&table, 2, &[], "k"), broken])
        .unwrap_err();
    assert!(failed.usable, "{}", failed.error);
    assert_eq!(held(&store.db), "own/1");

    store.store(&[set(&table, 4, &[], "k")]).unwrap();
    assert_eq!(held(&store.db), "own/4");
}

#[test]
fn every_type_of_key_tells_its_slots_apart() {
    let boolean = Value::Boolean;
    let integer = Value::Integer;
    let timestamp = Value::Timestamp;
    let bytes = |bytes: &[u8]| Value::Bytes(bytes.to_vec());
    let long = "k".repeat(300);
    for (column_type, keys) in [
        (ColumnType::Boolean, vec![boolean(false), boolean(true)]),
        (
            ColumnType::Integer,
            [i64::MIN, -1, 0, i64::MAX].map(integer).to_vec(),
        ),
        (
            ColumnType::Timestamp,
            [i64::MIN + 2, -1, 0, i64::MAX - 1].map(timestamp).to_vec(),
        ),
        (
            ColumnType::Bytes,
            vec![bytes(b""), bytes(b"\0"), bytes(b"\0\xff"), bytes(b"\xff\0")],
        ),
        (
            ColumnType::Text,
            ["", "\0", "a", "a\0", "a\0b", "A", "é", "e\u{301}", &long]
                .map(text)
                .to_vec(),
        ),
    ] {
        for levels in [&[][..], &["org"]] {
            let key = vec![Column::new("key", column_type, true)];
            one_row_stays_for_each_key(&settings(key, levels), levels, &keys);
        }
    }
}

/// Writes every key three times: twice in one batch, and then once more in another.
fn one_row_stays_for_each_key(definition: &TableDefinition, tenant: &[&str], keys: &[Value]) {
    let scratch = Scratch::new();
    let table = table_of(RUN, definition);
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let mut positions = 1..;
    let mut round = || -> Vec<Row> {
        let rows = keys.iter().zip(&mut positions).map(|(key, position)| {
            let n = Value::Integer(position);
            let values = vec![Some(key.clone()), Some(n)];
            row(&table, position.try_into().unwrap(), tenant, values)
        });
        rows.collect()
    };
    let mut twice = round();
    twice.extend(round());
    store.store(&twice).unwrap();
    let last = round();
    store.store(&last).unwrap();
    let expected: Vec<_> = last
        .iter()
        .map(|row| format!("own/{}", row.position))
        .collect();
    assert_eq!(held(&store.db), expected.join(" "), "{definition:?}");
}

#[test]
fn a_slot_is_all_the_columns_of_the_key() {
    let scratch = Scratch::new();
    let key = vec![
        Column::new("a", ColumnType::Text, true),
        Column::new("b", ColumnType::Text, true),
    ];
    let table = table_of(RUN, &settings(key, &[]));
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let set = |position: u64, a, b| {
        let n = Value::Integer(position.try_into().unwrap());
        row(
            &table,
            position,
            &[],
            vec![Some(text(a)), Some(text(b)), Some(n)],
        )
    };
    store
        .store(&[
            set(1, "x", "y"),
            set(2, "y", "x"),
            set(3, "x", "x"),
            set(4, "x", "y"),
        ])
        .unwrap();
    assert_eq!(held(&store.db), "own/2 own/3 own/4");
}

/// Prints what the hand-back quotes, like the measure of a time series table.
#[test]
fn a_full_batch_of_keyed_rows_replaces_another() {
    let scratch = Scratch::new();
    let table = table_of(RUN, &settings(text_key(), &["org"]));
    let mut store = Store::open(&scratch.file("1.duckdb"), RUN, 1).unwrap();
    let rows: Vec<_> = (1..=40_960_u64)
        .map(|n| {
            set(
                &table,
                n,
                &["acme"],
                &format!("job-{}", n.rem_euclid(10_240)),
            )
        })
        .collect();
    let started = Instant::now();
    for batch in rows.chunks(4096) {
        store.store(batch).unwrap();
    }
    println!(
        "40,960 rows for 10,240 keys in batches of 4,096: stored in {:?}",
        started.elapsed()
    );
    let closed = store.close().unwrap();
    assert_eq!(closed.rows.values().sum::<u64>(), 10_240);
}
