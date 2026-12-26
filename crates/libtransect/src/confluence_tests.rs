use super::*;
use crate::{
    Attribution, Column, ColumnType, Component, FailureKind, LogPhase, LogRecord, Producer,
    PushStatus, RecordedWrite, Role, RowValues, TenantValue, Value, WriteValues, WriterStatus,
    support::in_time,
};
use std::{
    path::Path,
    sync::{Barrier, mpsc},
    thread,
    time::{Duration, Instant},
};

fn confluence() -> Confluence {
    Confluence::new(Config::default()).unwrap()
}

/// Limits small enough to reach: two rows, 20 bytes, 10 bytes in a row. An end waits
/// for as long as the test needs.
fn small() -> Confluence {
    Confluence::new(Config {
        queue_capacity: 2,
        queue_byte_limit: 20,
        max_row_size: 10,
        shutdown_timeout: Duration::from_mins(1),
        ..Config::default()
    })
    .unwrap()
}

/// A confluence as a child forked from its process sees it.
fn inherited() -> Confluence {
    let process = std::process::id() + 1;
    Confluence(Arc::new(Shared::new(Config::default(), process)))
}

fn definition(name: &str) -> TableDefinition {
    TableDefinition::time_series("ops", name, vec![Column::new("v", ColumnType::Text, true)])
}

fn scoped(name: &str) -> TableDefinition {
    let mut definition = definition(name);
    definition.tenant_levels = Some(vec!["org".to_owned()]);
    definition
}

fn row(value: &str) -> WriteValues {
    let value = Value::Text(value.to_owned());
    WriteValues::Row([("v".to_owned(), value)].into())
}

fn org(value: &str) -> Tenant {
    let value = TenantValue::Text(value.to_owned());
    Tenant::Levels([("org".to_owned(), value)].into())
}

fn settings() -> Production {
    Production::new("unused", "http://unused", Producer::new("tests"))
}

/// A production run whose background thread is the test itself.
fn produce(confluence: &Confluence) -> (Run, Work) {
    let mut given = None;
    let start = |work| {
        given = Some(work);
        Ok(())
    };
    let run = confluence.establish_production(&settings(), start).unwrap();
    (run, given.unwrap())
}

fn latest(confluence: &Confluence) -> RunDiagnostics {
    confluence.diagnostics().run.unwrap()
}

fn failed(confluence: &Confluence, table: &str, kind: FailureKind) -> u64 {
    let name = ("ops".to_owned(), table.to_owned());
    latest(confluence).tables[&name].failed(kind)
}

fn discards(confluence: &Confluence) -> [u64; 4] {
    let discards = confluence.diagnostics().discards;
    [
        discards.not_established,
        discards.closing,
        discards.client_closed,
        discards.foreign_table,
    ]
}

/// The kind, phase and count of every waiting record, and the table's name.
fn logged(confluence: &Confluence) -> Vec<(String, FailureKind, LogPhase, u64)> {
    let records = confluence.host_log().take().into_iter();
    records
        .map(|record| match record {
            LogRecord::TableFailure {
                table,
                kind,
                phase,
                count,
                ..
            } => (table, kind, phase, count),
            other => panic!("{other}"),
        })
        .collect()
}

// ------------------------------------------------------------- declaring ---

#[test]
fn a_declaration_repeated_in_another_order_gives_the_same_table() {
    let confluence = confluence();
    let column = |name| Column::new(name, ColumnType::Integer, true);
    let declare = |key, values| {
        let columns = |names: [&'static str; 2]| names.map(column).into();
        let state = TableDefinition::keyed_state("ops", "state", columns(key), columns(values));
        confluence.declare(state).unwrap()
    };
    let first = declare(["a", "b"], ["c", "d"]);
    let again = declare(["b", "a"], ["d", "c"]);
    assert!(Arc::ptr_eq(&first.definition, &again.definition));
    assert_eq!(first.definition().key, ["a", "b"]);
}

#[test]
fn a_declaration_that_differs_is_refused_during_a_run_too() {
    let confluence = confluence();
    confluence.declare(scoped("events")).unwrap();
    let _run = confluence.establish_fake().unwrap();
    let mut other_columns = scoped("events");
    other_columns.columns[0].required = false;
    let mut other_component = scoped("events");
    other_component.component = Some(Component::new("lib".to_owned(), None));
    for different in [definition("events"), other_columns, other_component] {
        let refused = confluence.declare(different);
        assert!(matches!(refused, Err(Error::Declaration(_))));
    }
    let refused = confluence.declare(definition("Events"));
    assert!(matches!(refused, Err(Error::Declaration(_))));
    assert_eq!(latest(&confluence).tables.len(), 1);
}

#[test]
fn a_table_declared_during_a_run_has_its_own_counters_in_it() {
    let confluence = confluence();
    // Not in the order of their names, which must not matter.
    let first = confluence.declare(definition("z")).unwrap();
    let second = confluence.declare(definition("m")).unwrap();
    let _run = confluence.establish_fake().unwrap();
    let late = confluence.declare(definition("a")).unwrap();
    let client = confluence.get_client(None);
    for (table, writes) in [(&first, 1), (&second, 2), (&late, 3)] {
        for _ in 0..writes {
            let outcome = client.write(table, row("x"), None);
            assert_eq!(outcome, WriteOutcome::Accepted);
        }
    }
    let accepted: Vec<_> = latest(&confluence)
        .tables
        .into_iter()
        .map(|((_, name), counts)| (name, counts.accepted))
        .collect();
    let expected = [("a", 3), ("m", 2), ("z", 1)];
    assert_eq!(accepted, expected.map(|(name, n)| (name.to_owned(), n)));
}

// ------------------------------------------------------------- establishing ---

#[test]
fn one_run_is_in_force_at_a_time() {
    let confluence = confluence();
    let barrier = Barrier::new(4);
    let runs: Vec<_> = thread::scope(|scope| {
        let establish = || {
            barrier.wait();
            confluence.establish_fake()
        };
        let attempts = [(); 4].map(|()| scope.spawn(establish));
        attempts.map(|attempt| attempt.join().unwrap()).into()
    });
    let refused = |run: &&Result<Run, Error>| matches!(run, Err(Error::AlreadyEstablished));
    assert_eq!(runs.iter().filter(refused).count(), 3);
    let nested = confluence.establish_production(&settings(), |_| Ok(()));
    assert!(matches!(nested, Err(Error::AlreadyEstablished)));
    drop(runs);

    let next = confluence.establish_fake().unwrap();
    assert_eq!(next.id().get_version_num(), 7);
    assert_eq!(latest(&confluence).id, next.id());
}

#[test]
fn an_establish_that_fails_leaves_the_confluence_as_it_was() {
    let confluence = confluence();
    let mut malformed = settings();
    malformed.producer.service.clear();
    let refused = confluence.establish_production(&malformed, |_| Ok(()));
    assert!(matches!(refused, Err(Error::Producer("service"))));
    let failing = |_| Err(io::Error::other("no thread"));
    let refused = confluence.establish_production(&settings(), failing);
    assert!(matches!(refused, Err(Error::Io(_))));
    assert_eq!(confluence.diagnostics().run, None);
    assert!(confluence.establish_fake().is_ok());
}

#[test]
fn a_new_production_run_reports_its_limits_and_no_files_as_a_sender() {
    let confluence = confluence();
    confluence.declare(definition("events")).unwrap();
    let (run, work) = produce(&confluence);
    assert!(run.fake_records().is_none());
    let production = latest(&confluence).production.unwrap();
    assert_eq!(production.role, Role::Electing);
    assert_eq!(production.writer_status, WriterStatus::Running);
    assert_eq!(
        (production.queue_capacity, production.queue_byte_limit),
        (10_000, 64 * 1024 * 1024)
    );
    let files = production.files.unwrap();
    assert_eq!(
        (files.push_status, files.push_failures),
        (PushStatus::Ok, 0)
    );

    work.state.store_answered(false);
    work.state.set_role(Role::Sender);
    let production = latest(&confluence).production.unwrap();
    assert_eq!(production.writer_status, WriterStatus::Failing);
    assert_eq!((production.role, production.files), (Role::Sender, None));
}

// ------------------------------------------------------------- writing ---

#[test]
fn each_write_has_the_first_outcome_that_applies_and_is_counted_once() {
    let confluence = small();
    let table = confluence.declare(definition("events")).unwrap();
    let foreign = small().declare(definition("events")).unwrap();
    let client = confluence.get_client(None);
    let mut closed = confluence.get_client(None);
    closed.close();
    let invalid = || WriteValues::Invalid;

    let outcome = closed.write(&foreign, invalid(), None);
    assert_eq!(outcome, WriteOutcome::DiscardedClientClosed);
    let outcome = client.write(&foreign, invalid(), None);
    assert_eq!(outcome, WriteOutcome::DiscardedNotEstablished);
    let (run, work) = produce(&confluence);
    let long = "x".repeat(11);
    for (writer, table, values, expected) in [
        (
            &closed,
            &foreign,
            invalid(),
            WriteOutcome::DiscardedClientClosed,
        ),
        (
            &client,
            &foreign,
            invalid(),
            WriteOutcome::DiscardedForeignTable,
        ),
        (&client, &table, invalid(), WriteOutcome::RejectedInvalid),
        (&client, &table, row(&long), WriteOutcome::RejectedOversize),
        (&client, &table, row("1"), WriteOutcome::Accepted),
        (&client, &table, row("2"), WriteOutcome::Accepted),
        (&client, &table, row(&long), WriteOutcome::RejectedOversize),
        (&client, &table, row("3"), WriteOutcome::RejectedQueueFull),
    ] {
        assert_eq!(writer.write(table, values, None), expected);
    }
    // The task that takes the rows dies: that comes before the full queue.
    drop(work.queue);
    let outcome = client.write(&table, row("4"), None);
    assert_eq!(outcome, WriteOutcome::DiscardedWriterStopped);
    let production = latest(&confluence).production.unwrap();
    assert_eq!(production.writer_status, WriterStatus::Stopped);
    assert_eq!((production.queued_now, production.queued_bytes), (0, 0));
    let ending = thread::spawn(move || run.end());
    while work.stopping.borrow().is_none() {
        thread::yield_now();
    }
    let outcome = client.write(&foreign, invalid(), None);
    assert_eq!(outcome, WriteOutcome::DiscardedClosing);
    let outcome = closed.write(&foreign, invalid(), None);
    assert_eq!(outcome, WriteOutcome::DiscardedClientClosed);
    work.finished.send(()).unwrap();
    ending.join().unwrap();
    let outcome = client.write(&table, row("5"), None);
    assert_eq!(outcome, WriteOutcome::DiscardedNotEstablished);

    assert_eq!(discards(&confluence), [2, 1, 3, 1]);
    assert_eq!(latest(&confluence).last_position, 2);
    // One queue_full, two oversize, one invalid, two store_failed, one writer_stopped.
    let counts = FailureKind::ALL.map(|kind| failed(&confluence, "events", kind));
    assert_eq!(counts, [1, 2, 1, 2, 0, 1, 0, 0]);
}

#[test]
fn an_accepted_row_reaches_the_queue_whole() {
    let confluence = confluence();
    let table = confluence.declare(scoped("events")).unwrap();
    let (run, mut work) = produce(&confluence);
    let client = confluence.get_client(Some(org("acme")));
    let _ = client.write(&table, row("one"), None);
    let _ = client.write(&table, row("two"), Some(&Tenant::Levels([].into())));
    let live = latest(&confluence);
    let production = live.production.unwrap();
    assert_eq!((production.queued_now, production.queued_bytes), (2, 10));
    assert!(live.oldest_queued_age.is_some());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut batch = Vec::new();
    runtime.block_on(work.queue.take(&mut batch, 10));
    let [first, second] = &batch[..] else {
        panic!("{batch:?}")
    };
    assert_eq!((first.position, second.position), (1, 2));
    assert!(first.observed_micros <= second.observed_micros);
    assert_eq!(first.attribution, Attribution::Attributed);
    assert_eq!(first.tenant, [Some("acme".to_owned())]);
    assert_eq!(first.values, [Some(Value::Text("one".to_owned()))]);
    assert_eq!(first.table.run.producer.run_id, run.id());
    assert_eq!(first.table.run.producer.service, "tests");
    assert_eq!(first.table.definition, table.definition);
    assert_eq!(second.attribution, Attribution::Unattributed);
    assert_eq!(second.tenant, [None]);
    let production = latest(&confluence).production.unwrap();
    assert_eq!((production.queued_now, production.queued_bytes), (0, 0));
}

#[test]
fn a_dropped_tenant_level_is_counted_with_the_row() {
    let confluence = confluence();
    let table = confluence.declare(definition("events")).unwrap();
    let (_run, _work) = produce(&confluence);
    let client = confluence.get_client(None);
    let outcome = client.write(&table, row("x"), Some(&org("acme")));
    assert_eq!(outcome, WriteOutcome::Accepted);
    assert_eq!(failed(&confluence, "events", FailureKind::TenantDropped), 1);
}

// ------------------------------------------------------------- the end of a run ---

#[test]
fn what_is_not_settled_at_the_limit_is_lost_and_nothing_changes_after() {
    let confluence = Confluence::new(Config {
        shutdown_timeout: Duration::from_millis(80),
        ..Config::default()
    })
    .unwrap();
    let table = confluence.declare(definition("events")).unwrap();
    confluence.declare(definition("quiet")).unwrap();
    let (run, work) = produce(&confluence);
    let client = confluence.get_client(None);
    for _ in 0..3 {
        let _ = client.write(&table, row("1"), None);
    }
    let live = confluence.0.latest();
    let counts = live.in_force().unwrap().table(0).unwrap();
    counts.store(1);
    counts.fail(FailureKind::StoreFailed, 1);
    counts.run.settle_through(2);

    let start = Instant::now();
    run.end();
    assert!(start.elapsed() >= Duration::from_millis(80));
    assert!(start.elapsed() < Duration::from_secs(20));
    let last = latest(&confluence);
    assert_eq!((last.last_position, last.stored_position), (3, 3));
    assert_eq!(last.oldest_queued_age, None);
    let production = last.production.unwrap();
    assert_eq!(production.writer_status, WriterStatus::Stopped);
    assert_eq!((production.queued_now, production.queued_bytes), (0, 0));
    // Each of the three rows had one ending.
    let events = last.tables.values().next().unwrap();
    assert_eq!((events.accepted, events.stored), (3, 1));
    assert_eq!(events.failed(FailureKind::StoreFailed), 1);
    assert_eq!(events.failed(FailureKind::Shutdown), 1);
    let one = |kind, phase| ("events".to_owned(), kind, phase, 1);
    assert_eq!(
        logged(&confluence),
        [
            one(FailureKind::StoreFailed, LogPhase::Onset),
            one(FailureKind::Shutdown, LogPhase::Onset),
            one(FailureKind::StoreFailed, LogPhase::Total),
            one(FailureKind::Shutdown, LogPhase::Total)
        ]
    );

    // The abandoned store answers late.
    counts.store(1);
    counts.fail(FailureKind::StoreFailed, 1);
    work.state.push_failed();
    assert_eq!(latest(&confluence), last);
    assert_eq!(logged(&confluence), []);
}

#[test]
fn the_end_waits_for_the_background_thread_and_no_longer() {
    let confluence = confluence();
    let table = confluence.declare(definition("events")).unwrap();
    let (run, mut work) = produce(&confluence);
    let _ = confluence.get_client(None).write(&table, row("1"), None);
    let (closed, told) = mpsc::channel();
    let (look, looked) = mpsc::channel();
    let background = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let limit =
            runtime.block_on(async { *work.stopping.wait_for(Option::is_some).await.unwrap() });
        // Closed, but not yet empty: the rows on it are still being stored.
        work.queue.close();
        closed.send(()).unwrap();
        looked.recv().unwrap();
        let mut batch = Vec::new();
        while runtime.block_on(work.queue.take(&mut batch, 10)) > 0 {}
        for row in &batch {
            row.table.store(1);
            work.run.settle_through(row.position);
        }
        work.run.stored_at(5);
        work.state.push_failed();
        work.finished.send(()).unwrap();
        limit.unwrap()
    });
    let start = Instant::now();
    let ending = thread::spawn(move || run.end());
    told.recv().unwrap();
    let production = latest(&confluence).production.unwrap();
    assert_eq!(production.writer_status, WriterStatus::Running);
    assert_eq!(production.queued_now, 1);
    look.send(()).unwrap();
    ending.join().unwrap();
    assert!(start.elapsed() < Duration::from_millis(1500));
    // Its own limit is a little before the host's.
    let limit = background.join().unwrap().into_std();
    assert!(limit < start + Duration::from_secs(2));
    let last = latest(&confluence);
    assert_eq!((last.stored_position, last.last_store_at), (1, Some(5)));
    let counts = last.tables.values().next().unwrap();
    assert_eq!((counts.accepted, counts.stored), (1, 1));
    assert_eq!(counts.failed(FailureKind::Shutdown), 0);
    let messages: Vec<_> = confluence
        .host_log()
        .take()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        messages,
        [
            "transect: failed pushes (onset: 1)",
            "transect: failed pushes (total: 1)"
        ]
    );
}

#[test]
fn a_background_thread_that_died_is_not_waited_for() {
    let confluence = confluence();
    let (run, work) = produce(&confluence);
    drop(work);
    let start = Instant::now();
    drop(run);
    assert!(start.elapsed() < Duration::from_millis(1500));
    assert!(confluence.establish_fake().is_ok());
}

#[test]
fn the_first_failure_of_each_kind_is_logged_at_once_and_the_totals_at_the_end() {
    let confluence = confluence();
    let one = confluence.declare(definition("one")).unwrap();
    let two = confluence.declare(definition("two")).unwrap();
    let run = confluence.establish_fake().unwrap();
    let client = confluence.get_client(None);
    let mut closed = confluence.get_client(None);
    closed.close();
    for table in [&one, &two, &one, &one] {
        let _ = client.write(table, WriteValues::Invalid, None);
        let _ = closed.write(table, WriteValues::Invalid, None);
    }
    let _ = client.write(&one, row("x"), Some(&org("acme")));
    let invalid = |table: &str, phase, n| (table.to_owned(), FailureKind::Invalid, phase, n);
    let dropped = |phase| ("one".to_owned(), FailureKind::TenantDropped, phase, 1);
    assert_eq!(
        logged(&confluence),
        [
            invalid("one", LogPhase::Onset, 1),
            invalid("two", LogPhase::Onset, 1),
            dropped(LogPhase::Onset)
        ]
    );
    run.end();
    assert_eq!(
        logged(&confluence),
        [
            invalid("one", LogPhase::Total, 3),
            dropped(LogPhase::Total),
            invalid("two", LogPhase::Total, 1)
        ]
    );
}

// ------------------------------------------------------------- the fake reporter ---

fn summary(write: &RecordedWrite) -> (WriteOutcome, Option<Attribution>, usize, bool) {
    let levels = write.tenant.len();
    (
        write.outcome,
        write.attribution,
        levels,
        write.tenant_dropped,
    )
}

#[test]
fn a_fake_run_keeps_every_write_to_a_table() {
    let confluence = small();
    let table = confluence.declare(scoped("events")).unwrap();
    let foreign = small().declare(definition("other")).unwrap();
    let run = confluence.establish_fake().unwrap();
    let records = run.fake_records().unwrap().clone();
    let mut client = confluence.get_client(Some(org("a")));
    let extra = Tenant::Levels([("x".to_owned(), TenantValue::Invalid)].into());
    let id = run.id();
    for (index, (table, values, tenant)) in [
        (&table, row("1"), None),
        (&table, row("2"), Some(&extra)),
        (&table, row(&"x".repeat(11)), None),
        (&table, WriteValues::Row(RowValues::new()), Some(&extra)),
        (&foreign, row("3"), None),
    ]
    .into_iter()
    .enumerate()
    {
        let (_, place) = client.write_recorded(Some(table), values, tenant);
        assert_eq!(place, Some((id, index)));
    }
    let nothing = client.write_recorded(None, row("4"), None);
    assert_eq!(nothing, (WriteOutcome::DiscardedForeignTable, None));
    client.close();
    let _ = client.write(&table, row("5"), None);
    run.end();
    let _ = client.write(&table, row("6"), None);

    let writes = records.writes();
    let refused = |outcome| (outcome, None, 0, false);
    assert_eq!(
        writes.iter().map(summary).collect::<Vec<_>>(),
        [
            (
                WriteOutcome::Accepted,
                Some(Attribution::Attributed),
                1,
                false
            ),
            (
                WriteOutcome::Accepted,
                Some(Attribution::Unattributed),
                0,
                true
            ),
            refused(WriteOutcome::RejectedOversize),
            refused(WriteOutcome::RejectedInvalid),
            refused(WriteOutcome::DiscardedForeignTable),
            refused(WriteOutcome::DiscardedClientClosed),
        ]
    );
    assert_eq!(writes[0].tenant, [("org".to_owned(), "a".to_owned())]);
    assert_eq!(writes[0].values, row("1"));
    assert_eq!(writes[4].table.name, "other");
    assert_eq!(discards(&confluence), [0, 0, 2, 2]);
}

#[test]
fn a_fake_run_has_no_queue_and_no_positions() {
    let confluence = small();
    let table = confluence.declare(definition("events")).unwrap();
    let run = confluence.establish_fake().unwrap();
    let client = confluence.get_client(None);
    for _ in 0..50 {
        let outcome = client.write(&table, row("0123456789"), None);
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
    run.end();
    let last = latest(&confluence);
    assert_eq!(last.production, None);
    assert_eq!((last.last_position, last.stored_position), (0, 0));
    let counts = last.tables.values().next().unwrap();
    assert_eq!((counts.accepted, counts.stored), (50, 0));
    assert_eq!(counts.failed(FailureKind::Shutdown), 0);

    let next = confluence.establish_fake().unwrap();
    assert_eq!(next.fake_records().unwrap().writes(), []);
    let counts = latest(&confluence).tables.into_values().next().unwrap();
    assert_eq!(counts.accepted, 0);
}

/// Ends a run while three threads write, and checks that each of their writes is in one
/// counter. The threads write until they meet no run.
fn end_among_writes(confluence: &Confluence, table: &Table, run: Run) {
    let accepted = || {
        latest(confluence)
            .tables
            .into_values()
            .next()
            .unwrap()
            .accepted
    };
    let before = discards(confluence);
    let write = |values: WriteValues| {
        let client = confluence.get_client(None);
        let mut outcomes = BTreeMap::new();
        while !outcomes.contains_key("discarded_not_established") {
            let outcome = client.write(table, values.clone(), None).name();
            *outcomes.entry(outcome).or_insert(0_u64) += 1;
        }
        outcomes
    };
    let mut made = BTreeMap::new();
    thread::scope(|scope| {
        let write = &write;
        let threads = [row("x"), row("y"), WriteValues::Invalid]
            .map(|values| scope.spawn(move || write(values)));
        while accepted() < 50 {
            thread::yield_now();
        }
        run.end();
        for (outcome, writes) in threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
        {
            *made.entry(outcome).or_insert(0) += writes;
        }
    });
    let made = |outcome: WriteOutcome| made.get(outcome.name()).copied().unwrap_or_default();
    let failed = |kind| failed(confluence, "events", kind);
    let after = discards(confluence);
    assert_eq!(accepted(), made(WriteOutcome::Accepted));
    assert_eq!(
        failed(FailureKind::Invalid),
        made(WriteOutcome::RejectedInvalid)
    );
    assert_eq!(
        failed(FailureKind::QueueFull),
        made(WriteOutcome::RejectedQueueFull)
    );
    assert_eq!(after[1] - before[1], made(WriteOutcome::DiscardedClosing));
    assert_eq!(after[0] - before[0], 3);
}

#[test]
fn a_fake_run_that_ends_among_writes_counts_each_once() {
    let confluence = confluence();
    let table = confluence.declare(definition("events")).unwrap();
    for _ in 0..50 {
        let run = confluence.establish_fake().unwrap();
        let records = run.fake_records().unwrap().clone();
        end_among_writes(&confluence, &table, run);
        let kept = records.writes();
        let kept = kept
            .iter()
            .filter(|write| write.outcome == WriteOutcome::Accepted);
        let counts = latest(&confluence).tables.into_values().next().unwrap();
        assert_eq!(u64::try_from(kept.count()).unwrap(), counts.accepted);
    }
}

#[test]
fn a_fake_run_tells_each_thread_where_its_writes_are() {
    let confluence = confluence();
    let table = confluence.declare(definition("events")).unwrap();
    let run = confluence.establish_fake().unwrap();
    let write = &|value: &str| {
        let client = confluence.get_client(None);
        let write = || client.write_recorded(Some(&table), row(value), None);
        let places = [(); 200].map(|()| write().1.unwrap().1);
        let writes = run.fake_records().unwrap().writes();
        assert!(
            places
                .iter()
                .all(|place| writes[*place].values == row(value))
        );
    };
    thread::scope(|scope| {
        for value in ["a", "b", "c"] {
            scope.spawn(move || write(value));
        }
    });
}

#[test]
fn a_production_run_that_ends_among_writes_counts_each_once() {
    let confluence = confluence();
    let table = confluence.declare(definition("events")).unwrap();
    for _ in 0..200 {
        // The queue stays, but nobody is waited for: the end comes as soon as it can.
        let (run, work) = produce(&confluence);
        drop(work.finished);
        end_among_writes(&confluence, &table, run);
        let last = latest(&confluence);
        let counts = last.tables.values().next().unwrap();
        assert_eq!(counts.failed(FailureKind::Shutdown), counts.accepted);
        assert_eq!(last.last_position, counts.accepted);
    }
}

// ------------------------------------------------------------- a forked child ---

#[test]
fn an_inherited_confluence_has_no_run_and_counts_its_own_discards() {
    let confluence = inherited();
    // What the parent left behind: a count, a run in force, and locks that threads the
    // child does not have were holding.
    confluence.0.discards.count(WriteOutcome::DiscardedClosing);
    let producer = settings().producer.resolve(Uuid::nil()).unwrap();
    let mut latest = confluence.0.latest.write().unwrap();
    *latest = Latest::InForce(Arc::new(InForce::fake(producer, HostLog::new())));
    let child = confluence.clone();
    let table = in_time(move || child.declare(definition("events")).unwrap());
    let held = lock(&confluence.0.tables);
    let child = confluence.clone();
    in_time(move || {
        let confluence = child;
        let refused = confluence.declare(definition("other"));
        assert!(matches!(refused, Err(Error::Declaration(_))));
        let mut client = confluence.get_client(None);
        let outcome = client.write(&table, row("x"), None);
        assert_eq!(outcome, WriteOutcome::DiscardedNotEstablished);
        client.close();
        let outcome = client.write(&table, row("x"), None);
        assert_eq!(outcome, WriteOutcome::DiscardedClientClosed);
        assert!(matches!(confluence.establish_fake(), Err(Error::Forked)));
        assert_eq!(discards(&confluence), [1, 0, 1, 0]);
        assert_eq!(confluence.diagnostics().run, None);
    });
    drop((held, latest));
}

#[test]
fn a_child_declares_although_a_declaration_panicked_before_the_fork() {
    let confluence = inherited();
    let parent = confluence.clone();
    let panicked = thread::spawn(move || {
        let _held = lock(&parent.0.tables);
        panic!("on purpose");
    });
    assert!(panicked.join().is_err());
    assert!(confluence.declare(definition("events")).is_ok());
}

#[test]
fn a_marked_child_establishes_a_fake_run_and_no_production_run() {
    const CHILD: &str = "TRANSECT_TEST_FORKED_CHILD";
    if std::env::var_os(CHILD).is_none() {
        // The mark is for a whole process, so it is made in one of its own.
        let name = "a_marked_child_establishes_a_fake_run_and_no_production_run";
        let program = std::env::current_exe().unwrap();
        assert!(program.is_absolute() && Path::new(&program).exists());
        let output = std::process::Command::new(program)
            .args(["--exact", &format!("confluence::tests::{name}")])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{text}"
        );
        return;
    }
    after_fork_in_child();
    let confluence = confluence();
    let refused = confluence.establish_production(&settings(), |_| Ok(()));
    assert!(matches!(refused, Err(Error::Forked)));
    assert!(confluence.establish_fake().is_ok());
}
