use crate::*;
use std::collections::BTreeMap;

fn keyed() -> TableDefinition {
    TableDefinition::keyed_state(
        "jobs",
        "state",
        vec![
            Column::new("k", ColumnType::Integer, true),
            Column::new("v", ColumnType::Text, false),
        ],
        vec!["k".into()],
    )
}

fn scoped() -> TableDefinition {
    let mut d = keyed();
    d.tenant_scope = TenantScope::TenantScoped;
    d.tenant_levels = vec!["org".into(), "account".into()];
    d.component = Some(Component::new("worker", Some("2".into())));
    d
}

fn path(parts: &[(&str, &str)]) -> TenantPath {
    TenantPath::Levels(
        parts
            .iter()
            .map(|(name, v)| ((*name).into(), TenantValue::Text((*v).into())))
            .collect(),
    )
}

fn values() -> WriteValues {
    WriteValues::Keyed {
        key: BTreeMap::from([("k".into(), Value::Integer(12))]),
        values: BTreeMap::new(),
    }
}

#[test]
fn redeclare_identical_table_ignores_column_and_key_order_but_checks_component_and_tenant_order() {
    let c = Confluence::new(Config::default()).unwrap();
    let mut d = scoped();
    d.columns.push(Column::new("j", ColumnType::Boolean, true));
    d.key.push("j".into());
    let first = c.declare(d.clone()).unwrap();
    d.columns.reverse();
    d.key.reverse();
    let again = c.declare(d.clone()).unwrap();
    assert!(std::ptr::eq(first.definition(), again.definition()));
    let run = c.establish_fake(None).unwrap();
    let mut different = d.clone();
    different.component = None;
    assert!(matches!(c.declare(different), Err(Error::Declaration(_))));
    d.tenant_levels.reverse();
    assert!(matches!(c.declare(d), Err(Error::Declaration(_))));
    run.end().unwrap();
}

#[test]
fn refuse_invalid_declarations_at_start_and_during_a_run() {
    let c = Confluence::new(Config::default()).unwrap();
    for active in [false, true] {
        let _run = active.then(|| c.establish_fake(None).unwrap());
        let mut invalid = Vec::new();
        for names in [vec![], vec!["k", "k"], vec!["unknown"], vec!["v"]] {
            let mut d = keyed();
            d.key = names.into_iter().map(String::from).collect();
            invalid.push(d);
        }
        for ty in [ColumnType::Float, ColumnType::Json] {
            let mut d = keyed();
            d.columns[0].column_type = ty;
            invalid.push(d);
        }
        for levels in [vec![""], vec!["v"], vec!["org", "org"], vec!["rowid"]] {
            let mut d = scoped();
            d.tenant_levels = levels.into_iter().map(String::from).collect();
            invalid.push(d);
        }
        let mut d = keyed();
        d.kind = TableKind::SnapshotState;
        invalid.push(d);
        let mut d = keyed();
        d.columns.push(d.columns[0].clone());
        invalid.push(d);
        let mut d = scoped();
        d.component = Some(Component::new("bad\n", None));
        invalid.push(d);
        assert!(
            invalid
                .into_iter()
                .all(|d| matches!(c.declare(d), Err(Error::Declaration(_))))
        );
    }
}

#[test]
fn establish_fake_reporter_and_open_counters_for_late_table() {
    let c = Confluence::new(Config::default()).unwrap();
    let settings = Production::new("unused", "http://unused", ProducerSettings::new("jobs"));
    assert!(c.establish_fake(Some(&settings)).is_err());
    let run = c.establish_fake(None).unwrap();
    assert_eq!(
        uuid::Uuid::parse_str(run.id()).unwrap().get_version_num(),
        7
    );
    assert!(matches!(
        c.establish(&settings),
        Err(Error::AlreadyEstablished)
    ));
    let table = c.declare(scoped()).unwrap();
    let snap = c.diagnostics().run.unwrap();
    assert_eq!(snap.table("jobs", "state").unwrap().accepted, 0);
    assert!(snap.production.is_none());
    let archive = run.fake_records().unwrap();
    write_fake_candidates(&c, &table);
    run.end().unwrap();
    let records = archive.snapshot();
    assert_recorded_tenants(&records);
    let snapshot = c.diagnostics();
    assert_eq!(snapshot.discards.discarded_client_closed, 1);
    let latest = snapshot.run.unwrap();
    assert_eq!(latest.last_position, 0);
    let totals = latest.table("jobs", "state").unwrap();
    assert_eq!(
        (
            totals.accepted,
            totals.unattributed,
            totals.failures.tenant_dropped
        ),
        (3, 2, 1)
    );
    let next = c.establish_fake(None).unwrap();
    assert_ne!(next.id(), latest.run_id);
    assert_eq!(
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "state")
            .unwrap()
            .accepted,
        0
    );
    assert_eq!(next.fake_records().unwrap().snapshot(), []);
    assert_eq!(archive.snapshot(), records);
}

fn write_fake_candidates(c: &Confluence, table: &Table) {
    let mut client = c.get_client_with_tenant(path(&[
        ("org", " A "),
        ("account", "B"),
        ("extra", "ignored"),
    ]));
    assert_eq!(
        client.write_with(table, values(), None),
        WriteOutcome::Accepted
    );
    let override_path = path(&[("account", "override"), ("extra", "x"), ("extra2", "y")]);
    assert_eq!(
        client.write_with(table, values(), Some(&override_path)),
        WriteOutcome::Accepted
    );
    let empty_extra = path(&[("extra", "")]);
    assert_eq!(
        client.write_with(table, values(), Some(&empty_extra)),
        WriteOutcome::Accepted
    );
    assert_eq!(
        client.write(table, BTreeMap::new()),
        WriteOutcome::RejectedInvalid
    );
    client.close();
    assert_eq!(
        client.write_with(table, values(), None),
        WriteOutcome::DiscardedClientClosed
    );
}

fn assert_recorded_tenants(records: &[RecordedWrite]) {
    assert_eq!(records.len(), 5);
    assert_eq!(
        records[0].table.as_ref().unwrap().component,
        scoped().component
    );
    assert_eq!(
        records[0].tenant,
        [("org".into(), " A ".into()), ("account".into(), "B".into())]
    );
    assert_eq!(records[0].attribution, Some(Attribution::Attributed));
    assert!(!records[0].tenant_dropped);
    assert_eq!(records[1].tenant, []);
    assert_eq!(records[1].attribution, Some(Attribution::Unattributed));
    assert!(records[1].tenant_dropped);
    assert!(!records[2].tenant_dropped);
    assert_eq!(records[3].attribution, None);
    assert_eq!(records[4].outcome, WriteOutcome::DiscardedClientClosed);
}

#[test]
fn refuse_oversize_row_counts_only_stored_tenant_and_key_values() {
    let config = Config {
        max_row_size: 10,
        ..Config::default()
    };
    let c = Confluence::new(config).unwrap();
    let t = c.declare(scoped()).unwrap();
    let _run = c.establish_fake(None).unwrap();
    let h = c.get_client();
    let write = |levels| h.write_with(&t, values(), Some(&levels));
    assert_eq!(
        write(path(&[("org", "x"), ("account", "y")])),
        WriteOutcome::Accepted
    );
    assert_eq!(
        write(path(&[("org", "é"), ("account", "y")])),
        WriteOutcome::RejectedOversize
    );
    assert_eq!(
        write(path(&[("org", "way too long")])),
        WriteOutcome::Accepted
    );
    let wrong = WriteValues::Keyed {
        key: BTreeMap::new(),
        values: BTreeMap::from([("k".into(), Value::Integer(12))]),
    };
    assert_eq!(h.write_with(&t, wrong, None), WriteOutcome::RejectedInvalid);
    assert_eq!(
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "state")
            .unwrap()
            .failures
            .rejected_oversize,
        1
    );
}

#[test]
fn resolve_tenant_validates_used_levels_and_counts_only_nonempty_extras_on_the_write() {
    let c = Confluence::new(Config::default()).unwrap();
    let scoped = c.declare(scoped()).unwrap();
    let free = c
        .declare(TableDefinition::time_series("jobs", "ticks", vec![]))
        .unwrap();
    let run = c.establish_fake(None).unwrap();
    let client = c.get_client_with_tenant(TenantPath::Invalid);
    assert_eq!(
        client.write_with(&scoped, values(), None),
        WriteOutcome::RejectedInvalid
    );
    let tenant = TenantPath::Levels(BTreeMap::from([("account".into(), TenantValue::Invalid)]));
    assert_eq!(
        client.write_with(&scoped, values(), Some(&tenant)),
        WriteOutcome::RejectedInvalid
    );
    let omitted = TenantPath::Levels(BTreeMap::from([
        ("account".into(), TenantValue::Missing),
        ("extra".into(), TenantValue::Missing),
    ]));
    assert_eq!(
        client.write_with(&scoped, values(), Some(&omitted)),
        WriteOutcome::Accepted
    );
    let unused = TenantPath::Levels(BTreeMap::from([("other".into(), TenantValue::Invalid)]));
    assert_eq!(
        client.write_with(&scoped, values(), Some(&unused)),
        WriteOutcome::Accepted
    );
    for override_path in [None, Some(&TenantPath::Invalid), Some(&omitted)] {
        let input = WriteValues::TimeSeries(BTreeMap::new());
        assert_eq!(
            client.write_with(&free, input, override_path),
            WriteOutcome::Accepted
        );
    }
    let records = run.fake_records().unwrap().snapshot();
    assert_eq!(
        records
            .iter()
            .skip(2)
            .map(|r| (r.attribution, r.tenant_dropped))
            .collect::<Vec<_>>(),
        [
            (Some(Attribution::Unattributed), false),
            (Some(Attribution::Unattributed), true),
            (Some(Attribution::Untenanted), false),
            (Some(Attribution::Untenanted), true),
            (Some(Attribution::Untenanted), false)
        ]
    );
}

#[test]
fn one_run_in_force_per_confluence_with_simultaneous_establishes() {
    use std::sync::{Arc, Barrier};
    let c = Confluence::new(Config::default()).unwrap();
    let barrier = Arc::new(Barrier::new(5));
    std::thread::scope(|scope| {
        let attempts: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    c.establish_fake(None)
                })
            })
            .collect();
        barrier.wait();
        let results: Vec<_> = attempts.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter(|r| matches!(r, Err(Error::AlreadyEstablished)))
                .count(),
            3
        );
    });
    c.establish_fake(None).unwrap().end().unwrap();
}

#[test]
fn refuse_invalid_row_for_missing_required_unknown_or_nonfinite_values() {
    let c = Confluence::new(Config::default()).unwrap();
    let t = c
        .declare(TableDefinition::time_series(
            "ops",
            "readings",
            vec![Column::new("v", ColumnType::Float, true)],
        ))
        .unwrap();
    let _run = c.establish_fake(None).unwrap();
    let h = c.get_client();
    for value in [
        Value::Float(f64::INFINITY),
        Value::Float(f64::NEG_INFINITY),
        Value::Float(f64::NAN),
        Value::Integer(10),
    ] {
        assert_eq!(
            h.write(&t, BTreeMap::from([("v".into(), value)])),
            WriteOutcome::RejectedInvalid
        );
    }
    assert_eq!(h.write(&t, BTreeMap::new()), WriteOutcome::RejectedInvalid);
    assert_eq!(
        h.write(&t, BTreeMap::from([("other".into(), Value::Float(1.0))])),
        WriteOutcome::RejectedInvalid
    );
    assert_eq!(
        h.write_with(&t, WriteValues::Invalid, None),
        WriteOutcome::RejectedInvalid
    );
}

#[test]
fn accept_row_on_fake_reporter_ignores_shared_queue_limits() {
    let config = Config {
        queue_capacity: 1,
        queue_byte_limit: 16,
        max_row_size: 8,
        ..Config::default()
    };
    let confluence = Confluence::new(config).unwrap();
    let table = confluence.declare(keyed()).unwrap();
    let run = confluence.establish_fake(None).unwrap();
    let handle = confluence.get_client();
    for _ in 0..5 {
        assert_eq!(
            handle.write_with(&table, values(), None),
            WriteOutcome::Accepted
        );
    }
    let snapshot = confluence.diagnostics().run.unwrap();
    let counters = snapshot.table("jobs", "state").unwrap();
    assert_eq!(
        (
            counters.accepted,
            counters.stored,
            counters.queued_now,
            counters.failures.rejected_queue_full
        ),
        (5, 0, 0, 0)
    );
    assert_eq!(run.fake_records().unwrap().snapshot().len(), 5);
}

#[test]
fn declare_table_refuses_scope_disagreement_keys_on_series_and_invalid_component_versions() {
    let c = Confluence::new(Config::default()).unwrap();
    let mut d = scoped();
    d.kind = TableKind::TimeSeries;
    assert!(c.declare(d).is_err());
    let mut d = scoped();
    d.tenant_scope = TenantScope::TenantFree;
    assert!(c.declare(d).is_err());
    let mut d = scoped();
    d.tenant_levels.clear();
    assert!(c.declare(d).is_err());
    for text in [String::new(), "bad\u{007f}".to_owned(), "é".repeat(129)] {
        let mut d = scoped();
        d.component = Some(Component::new("tool", Some(text)));
        assert!(c.declare(d).is_err());
    }
}

#[test]
fn refuse_invalid_row_checks_key_and_value_argument_domains() {
    let confluence = Confluence::new(Config::default()).unwrap();
    let table = confluence.declare(keyed()).unwrap();
    let series = confluence
        .declare(TableDefinition::time_series("jobs", "events", vec![]))
        .unwrap();
    let run = confluence.establish_fake(None).unwrap();
    let handle = confluence.get_client();
    let key = BTreeMap::from([("k".into(), Value::Integer(1))]);
    let extra = BTreeMap::from([("v".into(), Value::Text("old".into()))]);
    for (keys, vals) in [(key.clone(), key), (extra, BTreeMap::new())] {
        let outcome = handle.write_with(
            &table,
            WriteValues::Keyed {
                key: keys,
                values: vals,
            },
            None,
        );
        assert_eq!(outcome, WriteOutcome::RejectedInvalid);
    }
    assert_eq!(
        handle.write_with(&series, values(), None),
        WriteOutcome::RejectedInvalid
    );
    let archive = run.fake_records().unwrap();
    assert!(
        archive
            .snapshot()
            .iter()
            .all(|r| r.outcome == WriteOutcome::RejectedInvalid)
    );
}

#[test]
fn one_stored_value_per_slot_uses_the_resolved_tenant_then_the_declared_key() {
    let confluence = Confluence::new(Config::default()).unwrap();
    let table = confluence.declare(scoped()).unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("test"));
    let run = confluence.establish(&settings).unwrap();
    let file = root.join(run.id()).join("00000001.duckdb");
    let handle = confluence.get_client_with_tenant(path(&[("account", "a"), ("org", "x")]));
    let missing = path(&[("account", "a")]);
    let other = path(&[("org", "y"), ("account", "a")]);
    for tenant in [None, Some(&missing), Some(&other), None, Some(&missing)] {
        assert_eq!(
            handle.write_with(&table, values(), tenant),
            WriteOutcome::Accepted
        );
    }
    run.end().unwrap();
    let snapshot = confluence.diagnostics().run.unwrap();
    let count = snapshot.table("jobs", "state").unwrap();
    assert_eq!(
        (count.accepted, count.stored, count.unattributed),
        (5, 5, 2)
    );
    let db = store::connection(&file, duckdb::AccessMode::ReadOnly).unwrap();
    let actual=db.prepare("SELECT _transect_position, _transect_tenant.org FROM jobs.state ORDER BY _transect_position")
        .unwrap().query_map([],|r| Ok((r.get::<_,i64>(0)?,r.get::<_,Option<String>>(1)?))).unwrap().collect::<duckdb::Result<Vec<_>>>().unwrap();
    assert_eq!(
        actual,
        [(3, Some("y".into())), (4, Some("x".into())), (5, None)]
    );
    drop(db);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn measured_oversize_json_checks_the_tenant_before_refusing_the_row() {
    let confluence = Confluence::new(Config::default()).unwrap();
    let mut definition = TableDefinition::time_series(
        "ops",
        "events",
        vec![Column::new("data", ColumnType::Json, true)],
    );
    definition.tenant_scope = TenantScope::TenantScoped;
    definition.tenant_levels = vec!["org".into()];
    let table = confluence.declare(definition).unwrap();
    let run = confluence.establish_fake(None).unwrap();
    let client = confluence.get_client();
    for (tenant, expected) in [
        (TenantPath::Invalid, WriteOutcome::RejectedInvalid),
        (path(&[("org", "west")]), WriteOutcome::RejectedOversize),
    ] {
        let values = WriteValues::TimeSeries([("data".into(), Value::OversizeJson)].into());
        assert_eq!(client.write_with(&table, values, Some(&tenant)), expected);
    }
    run.end().unwrap();
}

#[test]
fn top_level_json_null_omits_an_optional_column_and_refuses_a_required_one() {
    let c = Confluence::new(Config {
        max_row_size: 1,
        ..Config::default()
    })
    .unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("test"));
    let run = c.establish(&settings).unwrap();
    let file = root.join(run.id()).join("00000001.duckdb");
    for (name, required, outcome) in [
        ("optional", false, WriteOutcome::Accepted),
        ("required", true, WriteOutcome::RejectedInvalid),
    ] {
        let table = c
            .declare(TableDefinition::time_series(
                "ops",
                name,
                vec![Column::new("data", ColumnType::Json, required)],
            ))
            .unwrap();
        let json = Value::Json(CompactJson::parse(" null ").unwrap());
        assert_eq!(
            c.get_client()
                .write(&table, RowValues::from([("data".into(), json)])),
            outcome
        );
    }
    run.end().unwrap();
    let db = store::connection(&file, duckdb::AccessMode::ReadOnly).unwrap();
    let missing: bool = db
        .query_row("SELECT data IS NULL FROM ops.optional", [], |r| r.get(0))
        .unwrap();
    assert!(missing);
    drop(db);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn non_table_writes_follow_discard_precedence_and_have_no_table_in_fake_records() {
    let c = Confluence::new(Config::default()).unwrap();
    let mut client = c.get_client();
    assert_eq!(
        client.write_without_table(),
        WriteOutcome::DiscardedNotEstablished
    );
    let run = c.establish_fake(None).unwrap();
    let archive = run.fake_records().unwrap();
    assert_eq!(
        client.write_without_table(),
        WriteOutcome::DiscardedForeignTable
    );
    run.session
        .queue
        .close(queue::Shutdown::new(std::time::Duration::from_secs(1)));
    assert_eq!(client.write_without_table(), WriteOutcome::DiscardedClosing);
    client.close();
    assert_eq!(
        client.write_without_table(),
        WriteOutcome::DiscardedClientClosed
    );
    run.end().unwrap();
    let records = archive.snapshot();
    assert_eq!(records.len(), 3);
    assert!(records.iter().all(|record| record.table.is_none()));
    assert_eq!(records[0].outcome, WriteOutcome::DiscardedForeignTable);
    assert_eq!(records[1].outcome, WriteOutcome::DiscardedClosing);
    assert_eq!(records[2].outcome, WriteOutcome::DiscardedClientClosed);
    assert_eq!(c.diagnostics().discards.discarded_foreign_table, 1);
}

#[test]
fn fake_write_receipt_identifies_the_captured_run_and_index() {
    let c = Confluence::new(Config::default()).unwrap();
    let table = c
        .declare(TableDefinition::time_series("ops", "events", vec![]))
        .unwrap();
    let client = c.get_client();
    assert_eq!(
        client.write_for_host(Some(&table), WriteValues::Invalid, None),
        (WriteOutcome::DiscardedNotEstablished, None)
    );
    for _ in 0..2 {
        let run = c.establish_fake(None).unwrap();
        let records = run.fake_records().unwrap();
        assert_eq!(
            client.write(&table, RowValues::new()),
            WriteOutcome::Accepted
        );
        let (outcome, receipt) = client.write_for_host(Some(&table), WriteValues::Invalid, None);
        assert_eq!(outcome, WriteOutcome::RejectedInvalid);
        assert_eq!(receipt, Some((run.id().to_owned(), 1)));
        assert_eq!(records.snapshot()[1].outcome, outcome);
        let (outcome, receipt) = client.write_for_host(None, WriteValues::Invalid, None);
        assert_eq!(outcome, WriteOutcome::DiscardedForeignTable);
        assert_eq!(receipt, Some((run.id().to_owned(), 2)));
        run.end().unwrap();
    }
}
