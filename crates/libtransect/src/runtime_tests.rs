//! Whole production runs, on real files.

#[path = "runtime_failover_tests.rs"]
mod failover;
#[path = "runtime_push_tests.rs"]
mod push;
#[path = "runtime_sender_tests.rs"]
mod senders;

use super::{BLOCKING_THREADS, make_runtime, start_in};
use crate::{
    Attribution, Client, Column, ColumnType, Config, Confluence, FailureKind, FileDiagnostics,
    HostLog, LogRecord, Producer, Production, Role, Run, RunDiagnostics, Table, TableDefinition,
    TableDiagnostics, TableKind, Tenant, TenantValue, Value, WriteOutcome, WriteValues,
    WriterStatus,
    counts::TableCounts,
    files::{Faults, Root, Step},
    row::Prepared,
    run::{InForce, Reporter},
    store::Store,
    support::{
        RUN, Receiver, Request, Scratch, abort_in_child, ask, child_directory, confirm, reader,
        row as stored_row, run_in_child, table_of, text,
    },
    wait_for_disk,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const LONG: Duration = Duration::from_secs(30);

fn patient() -> Config {
    Config {
        shutdown_timeout: LONG,
        ..Config::default()
    }
}

fn definition(name: &str) -> TableDefinition {
    let columns = vec![
        Column::new("thread", ColumnType::Integer, true),
        Column::new("note", ColumnType::Text, false),
    ];
    TableDefinition::time_series("ops", name, columns)
}

fn row(thread: i64, note: &str) -> WriteValues {
    let thread = ("thread".to_owned(), Value::Integer(thread));
    WriteValues::Row([thread, ("note".to_owned(), text(note))].into())
}

/// One confluence with one table, on a root folder that others may name too.
struct Host {
    root: PathBuf,
    config: Config,
    /// Where to push. Without one no push can succeed.
    receiver: Option<String>,
    final_push: bool,
    confluence: Confluence,
    events: Table,
    client: Client,
}

impl Host {
    fn pushing_to(root: &Path, config: Config, receiver: &Receiver) -> Self {
        Self {
            receiver: Some(receiver.endpoint.clone()),
            ..Self::new(root, config)
        }
    }

    fn new(root: &Path, config: Config) -> Self {
        Self::declaring(definition("events"), root, config)
    }

    fn declaring(events: TableDefinition, root: &Path, config: Config) -> Self {
        let confluence = Confluence::new(config).unwrap();
        Self {
            root: root.to_owned(),
            config,
            receiver: None,
            final_push: true,
            events: confluence.declare(events).unwrap(),
            client: confluence.get_client(None),
            confluence,
        }
    }

    fn settings(&self) -> Production {
        let nobody = "http://127.0.0.1:9".to_owned();
        let endpoint = self.receiver.clone().unwrap_or(nobody);
        let mut settings = Production::new(&self.root, endpoint, Producer::new("tests"));
        settings.final_push = self.final_push && self.receiver.is_some();
        settings
    }

    fn establish(&self) -> Run {
        self.confluence
            .establish_production(&self.settings())
            .unwrap()
    }

    /// The same, with something to do before each step.
    fn establish_with(&self, fault: impl FnMut(Step) -> Result<(), bool> + Send + 'static) -> Run {
        let start = |work| {
            let mut root = Root::prepare(&self.root)?;
            root.faults = Faults::new(fault);
            Ok(start_in(root, work, self.config)?)
        };
        self.confluence
            .establish_with(&self.settings(), start)
            .unwrap()
    }

    fn write(&self) -> WriteOutcome {
        self.client.write(&self.events, row(0, "x"), None)
    }

    fn latest(&self) -> RunDiagnostics {
        self.confluence.diagnostics().run.unwrap()
    }

    fn files(&self) -> FileDiagnostics {
        self.latest().production.unwrap().files.unwrap()
    }

    fn events(&self) -> TableDiagnostics {
        self.latest().tables[&("ops".to_owned(), "events".to_owned())].clone()
    }

    fn failed(&self, kind: FailureKind) -> u64 {
        self.events().failed(kind)
    }

    fn status(&self) -> WriterStatus {
        self.latest().production.unwrap().writer_status
    }

    fn role(&self) -> Role {
        self.latest().production.unwrap().role
    }

    /// Writes one row and waits until it is stored.
    fn write_and_store(&self) {
        let before = self.events().stored;
        assert_eq!(self.write(), WriteOutcome::Accepted);
        eventually(|| self.events().stored > before);
    }

    fn messages(&self) -> Vec<String> {
        let records = self.confluence.host_log().take();
        records.iter().map(ToString::to_string).collect()
    }
}

fn eventually(mut holds: impl FnMut() -> bool) {
    for _ in 0..3000 {
        if holds() {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("it did not come true");
}

/// What a writer without files leaves in the folder.
const LEFT: [&str; 2] = ["writer.lock", "writer.sock"];

/// The database files in the folder, in the order of their names.
fn files(scratch: &Scratch) -> Vec<PathBuf> {
    let names = scratch.names().into_iter();
    names
        .filter(|name| !LEFT.contains(&name.as_str()))
        .map(|name| scratch.file(&name))
        .collect()
}

/// How many rows of `ops.events` there are in all the files.
fn rows_on_disk(scratch: &Scratch) -> u64 {
    let count = |path: &PathBuf| ask(&reader(path), COUNT).parse::<u64>().unwrap();
    files(scratch).iter().map(count).sum()
}

const COUNT: &str = "SELECT count(*)::VARCHAR FROM ops.events";

/// Asks the file that a request brought.
fn ask_pushed(request: &Request, sql: &str) -> String {
    let scratch = Scratch::new();
    let path = scratch.file("pushed.duckdb");
    fs::write(&path, &request.body).unwrap();
    ask(&reader(&path), sql)
}

// ------------------------------------------------------------- storing ---

#[test]
fn large_values_cost_no_row_however_well_they_compress() {
    let key = vec![Column::new("thread", ColumnType::Integer, true)];
    let note = vec![Column::new("note", ColumnType::Text, false)];
    let keyed = TableDefinition::keyed_state("ops", "events", key, note);
    // Few texts compress best, and many in one batch take the most memory.
    for (definition, size, texts, keys, rows) in [
        (definition("events"), 240 * 1024, 7_i64, 1_i64, 1000_i64),
        (keyed.clone(), 240 * 1024, 7, 700, 1000),
        (keyed, 1024 * 1024, 180, 60, 180),
    ] {
        let scratch = Scratch::new();
        let config = Config {
            max_row_size: size + 1024,
            ..patient()
        };
        let host = Host::declaring(definition, scratch.path(), config);
        let run = host.establish();
        for number in 0..rows {
            let part = format!("{}: value; ", number.rem_euclid(texts));
            let thread = Value::Integer(number.rem_euclid(keys));
            let note = text(&part.chars().cycle().take(size).collect::<String>());
            let (key, note) = ([("thread".to_owned(), thread)], [("note".to_owned(), note)]);
            let values = || match host.events.definition.kind {
                TableKind::KeyedState => WriteValues::Keyed {
                    key: key.clone().into(),
                    values: note.clone().into(),
                },
                _ => WriteValues::Row(key.iter().chain(&note).cloned().collect()),
            };
            while host.client.write(&host.events, values(), None) != WriteOutcome::Accepted {
                thread::sleep(Duration::from_millis(5));
            }
        }
        run.end();
        let written = u64::try_from(rows).unwrap();
        assert_eq!(host.events().stored, written, "{:?}", host.events());
        assert!(files(&scratch).len() > 1);
    }
}

#[test]
fn rows_of_every_thread_are_stored_with_their_tables_and_their_run() {
    const THREADS: i64 = 4;
    const ROWS: usize = 1500;
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let mut other = definition("audits");
    other.tenant_levels = Some(vec!["org".to_owned()]);
    let audits = host.confluence.declare(other).unwrap();
    let run = host.establish();
    let acme = TenantValue::Text("acme".to_owned());
    let acme = Tenant::Levels([("org".to_owned(), acme)].into());
    let write = |thread| {
        let tables = [&audits, &host.events, &host.events].into_iter().cycle();
        let writes = tables.take(ROWS).map(|table| {
            let tenant = table.definition().tenant_levels.as_ref().map(|_| &acme);
            host.client.write(table, row(thread, "ß"), tenant)
        });
        let accepted = writes.filter(|outcome| *outcome == WriteOutcome::Accepted);
        assert_eq!(accepted.count(), ROWS);
    };
    thread::scope(|scope| {
        for thread in 0..THREADS {
            let write = &write;
            scope.spawn(move || write(thread));
        }
    });
    let id = run.id();
    run.end();

    let last = host.latest();
    assert_eq!((last.last_position, last.stored_position), (6000, 6000));
    assert!(last.last_store_at.is_some());
    let counts: Vec<_> = last
        .tables
        .values()
        .map(|table| (table.accepted, table.stored))
        .collect();
    assert_eq!(counts, [(2000, 2000), (4000, 4000)]);
    assert_eq!(host.messages(), Vec::<String>::new());

    let [path] = &files(&scratch)[..] else {
        panic!("{:?}", scratch.names())
    };
    assert_eq!(*path, scratch.file(&format!("{id}.00000001.duckdb")));
    let size = fs::metadata(path).unwrap().len();
    let production = last.production.unwrap();
    assert_eq!(production.files.unwrap().local_database_size, size);
    let tables = [&audits, &host.events].map(Table::definition);
    check_what_a_receiver_reads(&reader(path), id, tables);
}

/// For 1,000 events and 500 audits of each of four threads, all of one run.
fn check_what_a_receiver_reads(db: &duckdb::Connection, id: Uuid, tables: [&TableDefinition; 2]) {
    let both = "(FROM ops.events UNION ALL BY NAME FROM ops.audits)";
    let positions = format!(
        "SELECT concat_ws(' ', count(DISTINCT _transect_position), min(_transect_position),
        max(_transect_position), count(DISTINCT _transect_run_id)) FROM {both}"
    );
    assert_eq!(ask(db, &positions), "6000 1 6000 1");
    let rows = "SELECT string_agg(concat(thread, note, n), ' ' ORDER BY thread)
        FROM (SELECT thread, note, count(*) AS n FROM ops.events GROUP BY ALL)";
    assert_eq!(ask(db, rows), "0ß1000 1ß1000 2ß1000 3ß1000");
    let producers = "SELECT string_agg(concat(run_id, service, pid), ' ') FROM transect.producers";
    assert_eq!(
        ask(db, producers),
        format!("{id}tests{}", std::process::id())
    );
    let listed = "SELECT string_agg(name || definition, ' ' ORDER BY name) FROM transect.tables";
    let expected = tables.map(|table| format!("{}{}", table.name, table.to_json_text()));
    assert_eq!(ask(db, listed), expected.join(" "));
}

#[test]
fn rows_written_one_after_another_share_few_transactions() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let (tell, told) = mpsc::channel();
    let run = host.establish_with(move |step| {
        tell.send(step).unwrap();
        Ok(())
    });
    for _ in 0..9000 {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    run.end();
    let steps: Vec<_> = told.iter().collect();
    let sizes: Vec<_> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Store(rows) => Some(*rows),
            _ => None,
        })
        .collect();
    assert_eq!(sizes.iter().sum::<usize>(), 9000);
    assert!(sizes.iter().all(|rows| *rows <= 4096));
    // Three are the fewest, and a slow machine makes a few more.
    assert!(sizes.len() <= 9, "{sizes:?}");
    assert_eq!(steps.last(), Some(&Step::Close));
}

#[test]
fn a_file_closes_at_its_size_and_the_next_one_goes_on() {
    let scratch = Scratch::new();
    let host = Host::new(
        scratch.path(),
        Config {
            // Any file is larger.
            file_max_size: 1,
            ..patient()
        },
    );
    let run = host.establish();
    for _ in 0..3 {
        host.write_and_store();
    }
    let id = run.id();
    run.end();
    let expected = [1, 2, 3].map(|n| scratch.file(&format!("{id}.{n:08}.duckdb")));
    assert_eq!(files(&scratch), expected);
    assert_eq!(rows_on_disk(&scratch), 3);
    let sizes = expected.map(|path| fs::metadata(path).unwrap().len());
    let production = host.latest().production.unwrap();
    let size = production.files.unwrap().local_database_size;
    assert_eq!(size, sizes.iter().sum::<u64>());
}

#[test]
fn a_file_closes_at_its_age_without_another_row() {
    let scratch = Scratch::new();
    let host = Host::new(
        scratch.path(),
        Config {
            file_max_age: Duration::from_millis(50),
            ..patient()
        },
    );
    let (tell, told) = mpsc::channel();
    let run = host.establish_with(move |step| {
        if step != Step::Take {
            tell.send(step).unwrap();
        }
        Ok(())
    });
    for _ in 0..2 {
        assert_eq!(host.write(), WriteOutcome::Accepted);
        let steps = [(); 2].map(|()| told.recv_timeout(LONG).unwrap());
        assert_eq!(steps, [Step::Store(1), Step::Close]);
    }
    run.end();
    assert_eq!((files(&scratch).len(), rows_on_disk(&scratch)), (2, 2));
}

#[test]
fn a_run_without_rows_makes_no_file() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let run = host.establish();
    eventually(|| host.role() == Role::Writer);
    run.end();
    assert_eq!(scratch.names(), LEFT);
}

// ------------------------------------------------------------- failures ---

#[test]
fn a_failed_batch_is_counted_and_the_next_is_stored() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let mut batches = 0;
    let run = host.establish_with(move |step| {
        batches += i32::from(matches!(step, Step::Store(_)));
        match (step, batches) {
            (Step::Store(_), 1 | 2 | 4) => Err(true),
            _ => Ok(()),
        }
    });
    let fail = |lost| {
        assert_eq!(host.write(), WriteOutcome::Accepted);
        eventually(|| host.failed(FailureKind::StoreFailed) == lost);
        eventually(|| host.status() == WriterStatus::Failing);
    };
    for lost in 1..=2 {
        fail(lost);
        eventually(|| host.latest().stored_position == lost);
    }
    host.write_and_store();
    eventually(|| host.status() == WriterStatus::Running);
    // The store still answers, so the file stays open and takes the next batch too.
    fail(3);
    host.write_and_store();
    run.end();
    let counts = host.events();
    assert_eq!((counts.accepted, counts.stored), (5, 2));
    assert_eq!(counts.failed(FailureKind::StoreFailed), 3);
    assert_eq!(counts.failed(FailureKind::Shutdown), 0);
    assert_eq!((files(&scratch).len(), rows_on_disk(&scratch)), (1, 2));
    let expected = [
        "transect: ops.events: store_failed (onset: 1)",
        "transect: ops.events: store_failed (total: 3)",
    ];
    assert_eq!(host.messages(), expected);
}

#[test]
fn a_store_that_does_not_answer_is_closed_and_a_new_file_goes_on() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let mut batches = 0;
    let run = host.establish_with(move |step| {
        batches += i32::from(matches!(step, Step::Store(_)));
        // The first batch finds no usable file, and the third loses the one it has.
        match (step, batches) {
            (Step::Store(_), 1 | 3) => Err(false),
            _ => Ok(()),
        }
    });
    assert_eq!(host.write(), WriteOutcome::Accepted);
    eventually(|| host.failed(FailureKind::StoreFailed) == 1);
    host.write_and_store();
    assert_eq!(host.write(), WriteOutcome::Accepted);
    eventually(|| host.failed(FailureKind::StoreFailed) == 2);
    host.write_and_store();
    let id = run.id();
    run.end();
    let expected = [2, 3].map(|n| scratch.file(&format!("{id}.{n:08}.duckdb")));
    assert_eq!(files(&scratch), expected);
    assert_eq!(rows_on_disk(&scratch), 2);
    assert_eq!(host.latest().stored_position, 4);
}

#[test]
fn a_file_whose_close_failed_is_recovered_at_once() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let run = host.establish_with(|step| match step {
        Step::Close => Err(true),
        _ => Ok(()),
    });
    host.write_and_store();
    run.end();
    // One file, and no log beside it.
    assert_eq!((files(&scratch).len(), rows_on_disk(&scratch)), (1, 1));
    let production = host.latest().production.unwrap();
    assert!(production.files.unwrap().local_database_size > 0);
}

#[test]
fn a_store_step_that_panics_stops_the_writer() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let mut batches = 0;
    let run = host.establish_with(move |step| {
        batches += i32::from(matches!(step, Step::Store(_)));
        assert!(batches < 2, "on purpose");
        Ok(())
    });
    host.write_and_store();
    assert_eq!(host.write(), WriteOutcome::Accepted);
    eventually(|| host.status() == WriterStatus::Stopped);
    assert_eq!(host.failed(FailureKind::StoreFailed), 1);
    assert_eq!(host.latest().stored_position, 2);
    assert_eq!(host.write(), WriteOutcome::DiscardedWriterStopped);

    // What was stored stays for the next writer, which need not wait for the run to end.
    let next = Host::new(scratch.path(), patient());
    let next_run = next.establish();
    eventually(|| next.role() == Role::Writer);
    next_run.end();
    let start = Instant::now();
    run.end();
    assert!(start.elapsed() < Duration::from_secs(10));
    let counts = host.events();
    assert_eq!((counts.accepted, counts.stored), (2, 1));
    assert_eq!(counts.failed(FailureKind::Shutdown), 0);
    assert_eq!(rows_on_disk(&scratch), 1);
}

#[test]
fn a_close_that_panics_loses_no_stored_row() {
    let scratch = Scratch::new();
    let config = Config {
        file_max_age: Duration::from_millis(1),
        ..patient()
    };
    let host = Host::new(scratch.path(), config);
    let run = host.establish_with(|step| {
        assert_ne!(step, Step::Close, "on purpose");
        Ok(())
    });
    host.write_and_store();
    // The file normally closes before this row has waited for its batch.
    host.write();
    eventually(|| host.status() == WriterStatus::Stopped);
    run.end();
    let counts = host.events();
    let lost = counts.failed(FailureKind::StoreFailed);
    assert_eq!(counts.stored + lost, counts.accepted);
    let next = Host::new(scratch.path(), config);
    next.establish().end();
    assert_eq!(rows_on_disk(&scratch), counts.stored);
}

#[test]
fn a_panic_between_two_steps_stops_the_writer_and_counts_its_rows() {
    let scratch = Scratch::new();
    let host = Host::new(scratch.path(), patient());
    let mut stored = false;
    let run = host.establish_with(move |step| {
        assert!(!stored || step != Step::Take, "on purpose");
        stored |= matches!(step, Step::Store(_));
        Ok(())
    });
    host.write_and_store();
    assert_eq!(host.write(), WriteOutcome::Accepted);
    eventually(|| host.status() == WriterStatus::Stopped);
    assert_eq!(host.failed(FailureKind::StoreFailed), 1);
    assert_eq!(host.latest().stored_position, 2);
    assert_eq!(host.write(), WriteOutcome::DiscardedWriterStopped);
    let start = Instant::now();
    run.end();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(host.failed(FailureKind::Shutdown), 0);
    assert_eq!(rows_on_disk(&scratch), 1);
}

#[test]
fn a_table_with_another_definition_is_counted_and_not_stored() {
    let scratch = Scratch::new();
    let settings = Host::new(scratch.path(), patient()).settings();
    let (run, work) = InForce::production(&settings, HostLog::new(), &patient()).unwrap();
    let state = Arc::clone(&work.state);
    let (tell, told) = mpsc::channel();
    let mut root = Root::prepare(scratch.path()).unwrap();
    root.faults = Faults::new(move |step| {
        tell.send(step).unwrap();
        Ok(())
    });
    start_in(root, work, patient()).unwrap();
    let Reporter::Production(production) = &*run.reporter else {
        panic!("a fake run")
    };
    let mut other = definition("events");
    for column in &mut other.columns {
        column.required = true;
    }
    let [first, second] = [definition("events"), other].map(|definition| {
        let definition = Arc::new(definition.checked().unwrap());
        let table = Arc::new(TableCounts::new(definition, Arc::clone(&state.run)));
        let row = Prepared {
            attribution: Attribution::Untenanted,
            tenant: Vec::new(),
            values: vec![Some(text("x")), Some(Value::Integer(7))],
            size: 1,
            tenant_dropped: false,
        };
        let outcome = production.queue.offer(&table, row);
        assert_eq!(outcome, WriteOutcome::Accepted);
        // Each row has a batch of its own.
        eventually(|| {
            let positions = state.run.positions();
            positions.stored == positions.last
        });
        table
    });
    run.close(LONG);
    let counted = [&first, &second].map(|table| {
        let counts = table.snapshot();
        (counts.stored, counts.failed(FailureKind::StoreFailed))
    });
    assert_eq!(counted, [(1, 0), (0, 1)]);
    assert_eq!(state.run.positions().stored, 2);
    assert_eq!(rows_on_disk(&scratch), 1);
    // A batch that is refused whole takes no step on the disk.
    let steps = told.iter().filter(|step| *step != Step::Take);
    assert_eq!(steps.collect::<Vec<_>>(), [Step::Store(1), Step::Close]);
}

// ------------------------------------------------------------- leftovers ---

/// Leaves two files as a killed writer does, each with its log and one row of `ops.events`.
#[test]
fn leave_files_behind() {
    // Only in the child of the test below.
    let Some(folder) = child_directory() else {
        return;
    };
    let events = table_of(RUN, &definition("events"));
    for number in [1, 2] {
        let path = folder.join(format!("{RUN}.{number:08}.duckdb"));
        let mut store = Store::open(&path, RUN, number).unwrap();
        let values = vec![Some(text("left")), Some(Value::Integer(7))];
        store
            .store(&[stored_row(&events, number, &[], values)])
            .unwrap();
        std::mem::forget(store);
    }
    std::process::abort();
}

#[test]
fn what_a_killed_writer_left_is_recovered_in_place_and_pushed() {
    let scratch = Scratch::new();
    abort_in_child("runtime::tests::leave_files_behind", scratch.path());
    let [first, second] = [1, 2].map(|n| scratch.file(&format!("{RUN}.{n:08}.duckdb")));
    assert!(first.with_added_extension("wal").exists());
    // The second can never be opened, a third was never finished, and one is not ours.
    fs::write(&second, vec![7; 20_000]).unwrap();
    fs::write(scratch.file(&format!("{RUN}.00000003.duckdb")), "").unwrap();
    fs::write(scratch.file("mine.duckdb"), "mine").unwrap();

    let receiver = Receiver::new(confirm);
    let mut host = Host::pushing_to(scratch.path(), patient(), &receiver);
    host.final_push = false;
    let run = host.establish();
    let id = run.id();
    host.write_and_store();
    eventually(|| !first.exists());
    assert_eq!(host.files().unreadable_databases, 1);
    // The open file counts too.
    eventually(|| host.files().local_database_size > 0);
    run.end();

    let own = format!("{id}.00000001.duckdb");
    let mut expected = vec![
        own.clone(),
        "mine.duckdb".to_owned(),
        "writer.lock".to_owned(),
        "writer.sock".to_owned(),
    ];
    expected.sort();
    assert_eq!(scratch.names(), expected);
    assert_eq!(fs::read(scratch.file("mine.duckdb")).unwrap(), b"mine");
    // One request brought the whole file, with what was in its log.
    let [pushed] = &receiver.requests()[..] else {
        panic!("not one request")
    };
    assert_eq!(pushed.file(), (RUN, 1));
    let left = "SELECT note || thread FROM ops.events";
    assert_eq!(ask_pushed(pushed, left), "left7");
    // Its bytes are not this run's own.
    let size = fs::metadata(scratch.file(&own)).unwrap().len();
    assert_eq!(host.files().local_database_size, size);

    let records = host.confluence.host_log().take();
    let [
        LogRecord::UnreadableFile {
            run_id,
            source_run_id,
            file_number,
            reason,
        },
    ] = &records[..]
    else {
        panic!("{records:?}")
    };
    assert_eq!((*run_id, *source_run_id, *file_number), (id, RUN, 2));
    assert!(
        reason.contains("not a valid DuckDB database file"),
        "{reason}"
    );
}

// ------------------------------------------------------------- the end of a run ---

#[test]
fn a_stalled_store_holds_up_neither_the_end_nor_a_new_writer_for_ever() {
    let scratch = Scratch::new();
    let limit = Duration::from_millis(600);
    let host = Host::new(
        scratch.path(),
        Config {
            shutdown_timeout: limit,
            ..Config::default()
        },
    );
    let (go, gone) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel();
    let mut batches = 0;
    let run = host.establish_with(move |step| {
        batches += i32::from(matches!(step, Step::Store(_)));
        if batches == 2 {
            tell.send(()).unwrap();
            gone.recv().unwrap();
        }
        Ok(())
    });
    host.write_and_store();
    // One row waits in the stalled batch and two behind it. None of them is lost yet.
    assert_eq!(host.write(), WriteOutcome::Accepted);
    told.recv_timeout(LONG).unwrap();
    for _ in 0..2 {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    assert_eq!(host.events().queued_now, 2);
    let start = Instant::now();
    run.end();
    let took = start.elapsed();
    assert!(took < limit + Duration::from_secs(1), "{took:?}");
    let last = host.events();
    assert_eq!((last.accepted, last.stored), (4, 1));
    assert_eq!(last.failed(FailureKind::Shutdown), 3);
    assert_eq!(last.failed(FailureKind::StoreFailed), 0);

    // The file is still being written, so nobody may open it.
    assert!(!Root::prepare(scratch.path()).unwrap().try_lock());
    let next = Host::new(scratch.path(), patient());
    let next_run = next.establish();
    assert_eq!(next.write(), WriteOutcome::Accepted);
    assert_eq!((next.role(), next.events().queued_now), (Role::Electing, 1));
    go.send(()).unwrap();
    eventually(|| next.role() == Role::Writer);
    next_run.end();
    assert_eq!(next.events().stored, 1);
    // The late batch was stored although it had been counted as lost.
    assert_eq!((files(&scratch).len(), rows_on_disk(&scratch)), (2, 3));
    assert_eq!(host.events(), last);
}

#[test]
fn a_process_can_wait_for_the_one_file_that_was_in_hand_at_the_limit() {
    // In a process of its own, because the runs of other tests are at work too.
    let Some(folder) = child_directory() else {
        let scratch = Scratch::new();
        let test =
            "runtime::tests::a_process_can_wait_for_the_one_file_that_was_in_hand_at_the_limit";
        let child = run_in_child(test, scratch.path());
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(said.contains("1 passed"), "{said}");
        return;
    };
    // A new writer deletes each of these.
    let left = [1, 2, 3].map(|number| folder.join(format!("{RUN}.{number:08}.duckdb")));
    for file in &left {
        fs::write(file, "none").unwrap();
    }
    let short = Config {
        shutdown_timeout: Duration::from_millis(100),
        ..Config::default()
    };
    let (go, gone) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel();
    let run = Host::new(&folder, short).establish_with(move |step| {
        if step == Step::Delete {
            tell.send(()).ok();
            gone.recv().ok();
        }
        Ok(())
    });
    told.recv_timeout(LONG).unwrap();
    run.end();
    assert!(!wait_for_disk(Duration::from_millis(20)));
    drop(go);
    assert!(wait_for_disk(LONG));
    assert_eq!(left.iter().filter(|file| file.exists()).count(), 2);
}

#[test]
fn a_run_that_ends_while_there_is_no_writer_still_tries_for_its_rows() {
    let scratch = Scratch::new();
    let blocker = Root::prepare(scratch.path()).unwrap();
    assert!(blocker.try_lock());

    // One with nothing to store does not wait for the root.
    let idle = Host::new(scratch.path(), patient());
    let idle_run = idle.establish();
    let start = Instant::now();
    idle_run.end();
    assert!(start.elapsed() < Duration::from_secs(10));

    // One that never gets the root counts its row at the limit.
    let short = Config {
        shutdown_timeout: Duration::from_millis(100),
        ..Config::default()
    };
    let lost = Host::new(scratch.path(), short);
    let lost_run = lost.establish();
    assert_eq!(lost.write(), WriteOutcome::Accepted);
    lost_run.end();
    assert_eq!(lost.failed(FailureKind::Shutdown), 1);
    assert_eq!(lost.role(), Role::Electing);

    // One with a row stores it if the root is free in time.
    let late = Host::new(scratch.path(), patient());
    let late_run = late.establish();
    assert_eq!(late.write(), WriteOutcome::Accepted);
    let ending = thread::spawn(move || late_run.end());
    thread::sleep(Duration::from_millis(50));
    drop(blocker);
    ending.join().unwrap();
    assert_eq!(late.events().stored, 1);
    assert_eq!(late.role(), Role::Writer);
}

#[test]
fn an_establish_with_settings_that_cannot_work_is_refused() {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.file("root"), patient());
    let mut settings = host.settings();
    settings.endpoint = "https://localhost".to_owned();
    let refused = host.confluence.establish_production(&settings);
    assert!(matches!(refused, Err(crate::Error::Endpoint(_))));
    let mut settings = host.settings();
    settings.producer.service.clear();
    let refused = host.confluence.establish_production(&settings);
    assert!(matches!(refused, Err(crate::Error::Producer("service"))));
    // Neither touched the disk, and a second run beside another does not either.
    assert_eq!(scratch.names(), Vec::<String>::new());
    let run = host.establish();
    let mut settings = host.settings();
    settings.root = scratch.file("other");
    let refused = host.confluence.establish_production(&settings);
    assert!(matches!(refused, Err(crate::Error::AlreadyEstablished)));
    run.end();
    assert_eq!(scratch.names(), ["root"]);
    settings.root = scratch.file("root/writer.lock");
    let refused = host.confluence.establish_production(&settings);
    assert!(matches!(refused, Err(crate::Error::Io(_))));
}

/// The names of this process's threads that the client started, where the system says.
fn client_threads() -> Option<BTreeMap<String, usize>> {
    let mut threads = BTreeMap::new();
    for task in fs::read_dir("/proc/self/task").ok()? {
        let name = fs::read_to_string(task.unwrap().path().join("comm")).unwrap_or_default();
        if name.starts_with("transect") {
            *threads.entry(name.trim().to_owned()).or_default() += 1;
        }
    }
    Some(threads)
}

#[test]
fn a_run_has_one_thread_of_its_own() {
    // In a process of its own, because the runs of other tests have threads too.
    let Some(folder) = child_directory() else {
        let scratch = Scratch::new();
        let test = "runtime::tests::a_run_has_one_thread_of_its_own";
        let child = run_in_child(test, scratch.path());
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(said.contains("1 passed"), "{said}");
        return;
    };
    let receiver = Receiver::new(confirm);
    let config = Config {
        file_max_size: 1,
        ..patient()
    };
    let host = Host::pushing_to(&folder, config, &receiver);
    assert!(client_threads().is_none_or(|threads| threads.is_empty()));
    let run = host.establish();
    for _ in 0..5 {
        host.write_and_store();
    }
    // A thread has the name of the one that started it until it takes its own.
    let has_one = |threads: BTreeMap<_, _>| threads.get("transect") == Some(&1);
    eventually(|| client_threads().is_none_or(has_one));
    run.end();
}

#[test]
fn only_so_many_steps_block_at_once() {
    let runtime = make_runtime().unwrap();
    let (tell, told) = mpsc::channel();
    let steps: Vec<_> = (0..=BLOCKING_THREADS)
        .map(|_| {
            let (go, gone) = mpsc::channel::<()>();
            let tell = tell.clone();
            runtime.spawn_blocking(move || {
                tell.send(()).unwrap();
                gone.recv().ok();
            });
            go
        })
        .collect();
    for _ in 0..BLOCKING_THREADS {
        told.recv_timeout(LONG).unwrap();
    }
    assert!(told.recv_timeout(Duration::from_millis(100)).is_err());
    // The last begins once another has ended.
    drop(steps);
    told.recv_timeout(LONG).unwrap();
}
