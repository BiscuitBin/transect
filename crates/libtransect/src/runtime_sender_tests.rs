//! Several runs on one root folder. They are in one process here: the lock and the socket
//! keep them apart as they do processes.

use super::{
    push::{first, held, one_batch_a_file},
    *,
};
use crate::{
    producer::ProducerInfo,
    support::{in_time, producer, refuse},
    wire::{Ack, PROTOCOL, ToSender, ToWriter, WireRow},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    io::{self, Read as _, Write as _},
    os::unix::net::{UnixListener, UnixStream},
};

/// Waits until the run has the role.
pub(super) fn has_role(host: &Host, role: Role) {
    eventually(|| host.role() == role);
}

/// Establishes a writer and then the others, which become its senders.
pub(super) fn establish_all(writer: &Host, senders: &[Host]) -> (Run, Vec<Run>) {
    let run = writer.establish();
    has_role(writer, Role::Writer);
    let runs = senders.iter().map(Host::establish).collect();
    for sender in senders {
        has_role(sender, Role::Sender);
    }
    (run, runs)
}

/// Checks that each accepted row of a sender that has ended is stored, and none is lost.
fn has_stored_all(sender: &Host) {
    let latest = sender.latest();
    for table in latest.tables.values() {
        assert_eq!(table.stored, table.accepted);
        let failed = [FailureKind::StoreFailed, FailureKind::Shutdown];
        assert_eq!(failed.map(|kind| table.failed(kind)), [0, 0]);
    }
    assert_eq!(latest.stored_position, latest.last_position);
    let production = latest.production.unwrap();
    assert_eq!((production.role, production.files), (Role::Sender, None));
}

// ------------------------------------------------------------- many runs ---

/// A keyed table with a tenant.
fn states() -> TableDefinition {
    let key = vec![Column::new("name", ColumnType::Text, true)];
    let values = vec![Column::new("n", ColumnType::Integer, true)];
    let mut table = TableDefinition::keyed_state("ops", "states", key, values);
    table.tenant_levels = Some(vec!["org".to_owned()]);
    table
}

fn state(name: &str, n: i64) -> WriteValues {
    WriteValues::Keyed {
        key: [("name".to_owned(), text(name))].into(),
        values: [("n".to_owned(), Value::Integer(n))].into(),
    }
}

fn acme() -> Tenant {
    let acme = TenantValue::Text("acme".to_owned());
    Tenant::Levels([("org".to_owned(), acme)].into())
}

/// Writes 300 events and 100 states, each state with a key of its own.
fn write_events_and_states(host: &Host, thread: i64) {
    let states = host.confluence.declare(states()).unwrap();
    for n in 0..400 {
        let outcome = if n < 100 {
            let name = format!("{thread} {n}");
            host.client.write(&states, state(&name, n), Some(&acme()))
        } else {
            host.client.write(&host.events, row(thread, "x"), None)
        };
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
}

#[test]
fn every_row_of_every_run_arrives_once_in_the_writers_files() {
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let writer = host();
    let senders = [host(), host(), host()];
    let (run, runs) = establish_all(&writer, &senders);
    thread::scope(|scope| {
        for (number, host) in (0..).step_by(2).zip(senders.iter().chain([&writer])) {
            for thread in [number, number + 1] {
                scope.spawn(move || write_events_and_states(host, thread));
            }
        }
    });
    let mut ids: BTreeSet<_> = runs.iter().map(|run| run.id().to_string()).collect();
    ids.insert(run.id().to_string());
    runs.into_iter().for_each(Run::end);
    for sender in &senders {
        has_stored_all(sender);
        assert_eq!(sender.latest().last_position, 800);
        assert_eq!(sender.messages(), Vec::<String>::new());
    }
    let id = run.id();
    run.end();
    assert_eq!(writer.events().purged, 600);
    assert_eq!(writer.messages(), Vec::<String>::new());

    let mut rows = Vec::new();
    for request in receiver.requests() {
        assert_eq!(request.file().0, id);
        // A file has only the tables that it has rows of, and its rows' runs.
        let tables = "SELECT string_agg(name, ' ' ORDER BY name) FROM transect.tables";
        let mut runs = BTreeSet::new();
        for table in ask_pushed(&request, tables).split(' ') {
            let listed = format!(
                "SELECT string_agg(_transect_run_id || ' ' || _transect_position, ',') FROM ops.{table}"
            );
            for listed in ask_pushed(&request, &listed).split(',') {
                runs.insert(listed.split(' ').next().unwrap().to_owned());
                rows.push(listed.to_owned());
            }
        }
        let producers = "SELECT string_agg(run_id, ' ') FROM transect.producers";
        let producers = ask_pushed(&request, producers);
        let producers: Vec<_> = producers.split(' ').collect();
        assert_eq!(producers.len(), runs.len());
        assert!(producers.iter().all(|run| runs.contains(*run)));
    }
    let expected = ids
        .iter()
        .flat_map(|id| (1..=800).map(move |position| format!("{id} {position}")));
    rows.sort();
    let mut expected: Vec<_> = expected.collect();
    expected.sort();
    assert_eq!(rows, expected);
}

#[test]
fn a_keyed_slot_that_two_runs_write_has_one_row() {
    let scratch = Scratch::new();
    let host = || Host::new(scratch.path(), patient());
    let (writer, senders) = (host(), [host(), host()]);
    let (run, runs) = establish_all(&writer, &senders);
    for n in 1..=3 {
        for sender in &senders {
            let states = sender.confluence.declare(states()).unwrap();
            let outcome = sender
                .client
                .write(&states, state("same", n), Some(&acme()));
            assert_eq!(outcome, WriteOutcome::Accepted);
            // So that the second run's last row is the last of all.
            eventually(|| sender.latest().stored_position == n.unsigned_abs());
        }
    }
    let id = runs[1].id();
    runs.into_iter().for_each(Run::end);
    senders.iter().for_each(has_stored_all);
    run.end();
    let [path] = &files(&scratch)[..] else {
        panic!("{:?}", scratch.names())
    };
    let rows = "SELECT string_agg(name || n || _transect_run_id, ' ') FROM ops.states";
    assert_eq!(ask(&reader(path), rows), format!("same3{id}"));
}

#[test]
fn a_table_declared_differently_by_a_sender_costs_only_its_own_rows() {
    let scratch = Scratch::new();
    let writer = Host::new(scratch.path(), patient());
    let mut other = definition("events");
    for column in &mut other.columns {
        column.required = true;
    }
    let senders = [Host::declaring(other, scratch.path(), patient())];
    let (run, runs) = establish_all(&writer, &senders);
    // The first definition that is stored is the table's.
    writer.write_and_store();
    let [sender] = &senders;
    let audits = sender.confluence.declare(definition("audits")).unwrap();
    for _ in 0..3 {
        assert_eq!(sender.write(), WriteOutcome::Accepted);
        let outcome = sender.client.write(&audits, row(1, "x"), None);
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
    runs.into_iter().for_each(Run::end);
    let counts = sender.events();
    assert_eq!((counts.accepted, counts.stored), (3, 0));
    assert_eq!(counts.failed(FailureKind::StoreFailed), 3);
    let latest = sender.latest();
    let audits = &latest.tables[&("ops".to_owned(), "audits".to_owned())];
    assert_eq!((audits.accepted, audits.stored), (3, 3));
    assert_eq!(latest.stored_position, 6);
    let expected = [
        "transect: ops.events: store_failed (onset: 1)",
        "transect: ops.events: store_failed (total: 3)",
    ];
    assert_eq!(sender.messages(), expected);
    run.end();
    assert_eq!(writer.messages(), Vec::<String>::new());
    assert_eq!((writer.events().stored, rows_on_disk(&scratch)), (1, 1));
}

#[test]
fn a_slow_writer_fills_the_senders_queues_and_loses_nothing_in_between() {
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 50,
        queue_byte_limit: 100_000,
        max_row_size: 50_000,
        ..patient()
    };
    let host = || Host::new(scratch.path(), config);
    let (writer, senders) = (host(), [host(), host()]);
    let (go, gone) = mpsc::channel::<()>();
    let run = writer.establish_with(move |step| {
        if matches!(step, Step::Store(_)) {
            gone.recv().ok();
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let runs: Vec<_> = senders.iter().map(Host::establish).collect();
    let note = "x".repeat(5_000);
    let mut refused = [0; 2];
    for (sender, refused) in senders.iter().zip(&mut refused) {
        has_role(sender, Role::Sender);
        // Full, and not only faster than its own thread.
        for _ in 0..10_000 {
            if *refused == 20 {
                break;
            }
            let outcome = sender.client.write(&sender.events, row(0, &note), None);
            if outcome == WriteOutcome::RejectedQueueFull {
                *refused += 1;
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(*refused, 20);
    }
    // The rows of the senders keep to the writer's limits too.
    let queued_bytes = || writer.latest().production.unwrap().queued_bytes;
    eventually(|| queued_bytes() > 90_000);
    assert!(queued_bytes() <= 100_000);
    // It wrote none of them itself, and they fill its queue all the same.
    assert!(writer.latest().production.unwrap().queued_now > 10);
    assert_eq!(writer.events().queued_now, 0);
    drop(go);
    runs.into_iter().for_each(Run::end);
    let mut stored = 0;
    for (sender, refused) in senders.iter().zip(refused) {
        has_stored_all(sender);
        assert_eq!(sender.failed(FailureKind::QueueFull), refused);
        stored += sender.events().stored;
    }
    run.end();
    assert_eq!(rows_on_disk(&scratch), stored);
}

// ------------------------------------------------------------- after the store ---

#[test]
fn a_sender_learns_what_became_of_its_files() {
    let receiver = first([refuse]);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let (writer, senders) = (host(), [host()]);
    let (run, runs) = establish_all(&writer, &senders);
    let [sender] = &senders;
    sender.write_and_store();
    eventually(|| sender.failed(FailureKind::AfterStore) == 1);
    assert_eq!(sender.latest().confirmed_position, 0);
    sender.write_and_store();
    eventually(|| sender.events().purged == 1);
    eventually(|| sender.latest().confirmed_position == 2);
    assert_eq!(writer.files().swept_rows_lost, 0);
    runs.into_iter().for_each(Run::end);
    run.end();
    assert_eq!(writer.files().swept_rows_lost, 0);
}

#[test]
fn the_stored_rows_of_a_sender_that_has_gone_are_the_writers_to_count() {
    let receiver = Receiver::new(refuse);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), patient(), &receiver);
    let (writer, senders) = (host(), [host()]);
    let (run, runs) = establish_all(&writer, &senders);
    writer.write_and_store();
    for _ in 0..2 {
        senders[0].write_and_store();
    }
    runs.into_iter().for_each(Run::end);
    run.end();
    has_stored_all(&senders[0]);
    assert_eq!(senders[0].failed(FailureKind::AfterStore), 0);
    assert_eq!(writer.failed(FailureKind::AfterStore), 1);
    assert_eq!(writer.files().swept_rows_lost, 2);
}

#[test]
fn a_writer_lets_its_senders_go_before_its_last_push() {
    let (permit, receiver) = held();
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), patient(), &receiver);
    let (writer, senders) = (host(), [host()]);
    let (run, runs) = establish_all(&writer, &senders);
    let [sender] = &senders;
    sender.write_and_store();
    let ending = thread::spawn(move || run.end());
    has_role(sender, Role::Electing);
    eventually(|| receiver.requests().len() == 1);
    // The root is still taken, so the row waits here and is not lost.
    assert_eq!(sender.write(), WriteOutcome::Accepted);
    assert_eq!(sender.role(), Role::Electing);
    permit.send(()).unwrap();
    ending.join().unwrap();
    has_role(sender, Role::Writer);
    eventually(|| sender.events().stored == 2);
    permit.send(()).unwrap();
    runs.into_iter().for_each(Run::end);
    assert_eq!(sender.failed(FailureKind::StoreFailed), 0);
}

/// A writer with a peer that has sent three rows, and whose end was asked. The peer has heard
/// of that, and of this many rows stored. Each store takes longer than a silent peer is given,
/// so that a peer which is given up still has news to come.
fn ending_with_a_peer(
    scratch: &Scratch,
    config: Config,
) -> (Host, thread::JoinHandle<()>, Peer, u64) {
    let writer = Host::new(scratch.path(), config);
    let run = writer.establish_with(|step| {
        if matches!(step, Step::Store(_)) {
            thread::sleep(Duration::from_secs(1));
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let mut peer = Peer::welcomed(scratch);
    peer.declare();
    peer.say(&rows(1..=3));
    let end = thread::spawn(move || run.end());
    let mut stored = 0;
    loop {
        match peer.hear().unwrap() {
            ToSender::Ack(ack) => stored += ack.tables[0].stored,
            ToSender::Closing => return (writer, end, peer, stored),
            other => panic!("{other:?}"),
        }
    }
}

/// How many rows the writer still says are stored before it ends the connection.
fn stored_to_the_end(peer: &mut Peer) -> u64 {
    let mut stored = 0;
    while let Some(message) = peer.hear() {
        let ToSender::Ack(ack) = message else {
            panic!("{message:?}")
        };
        stored += ack.tables[0].stored;
    }
    stored
}

#[test]
fn a_writer_that_ends_reads_its_senders_to_their_end() {
    let scratch = Scratch::new();
    let (writer, end, mut peer, stored) = ending_with_a_peer(&scratch, patient());
    assert_eq!(writer.write(), WriteOutcome::DiscardedClosing);
    // A sender may take a moment to hear of the end.
    thread::sleep(Duration::from_millis(100));
    peer.say(&rows(4..=50));
    // It takes nobody else.
    eventually(|| UnixStream::connect(scratch.file("writer.sock")).is_err());
    peer.say(&rows([51]));
    peer.0.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(stored + stored_to_the_end(&mut peer), 51);
    end.join().unwrap();
    assert_eq!(rows_on_disk(&scratch), 51);
    assert_eq!(writer.files().swept_rows_lost, 0);
    assert_eq!(writer.messages(), Vec::<String>::new());
}

#[test]
fn the_time_that_a_store_takes_is_not_held_against_a_sender() {
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 10,
        ..patient()
    };
    let (writer, end, mut peer, stored) = ending_with_a_peer(&scratch, config);
    // This fills the batch and the queue, so the writer reads no more while it stores.
    peer.say(&rows(4..=4_200));
    // The socket does not hold all of this, so it is still being sent when the store is over.
    let large = |position| {
        let mut row = wire_row(position);
        row.values[0] = Some(text(&"x".repeat(100_000)));
        row
    };
    peer.say(&ToWriter::Rows {
        rows: (4_201..=4_208).map(large).collect(),
    });
    peer.0.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(stored + stored_to_the_end(&mut peer), 4_208);
    end.join().unwrap();
    assert_eq!(rows_on_disk(&scratch), 4_208);
    assert_eq!(writer.messages(), Vec::<String>::new());
}

#[test]
fn a_peer_that_never_says_who_it_is_does_not_hold_up_the_end_of_the_writer() {
    let scratch = Scratch::new();
    let writer = Host::new(scratch.path(), patient());
    let run = writer.establish();
    has_role(&writer, Role::Writer);
    let _nobody = Peer::connect(&scratch);
    // Connections are accepted in their order.
    let _somebody = Peer::welcomed(&scratch);
    in_time(move || run.end());
    assert_eq!(writer.messages(), Vec::<String>::new());
}

#[test]
fn a_frozen_sender_does_not_hold_up_the_end_of_the_writer() {
    let next = frame(&rows([4]));
    // Between two frames, and in the middle of one.
    for sent in [0, next.len() - 1] {
        let scratch = Scratch::new();
        let (writer, end, mut peer, stored) = ending_with_a_peer(&scratch, patient());
        peer.0.write_all(&next[..sent]).unwrap();
        // The run's own limit is three times as long as this waits.
        in_time(move || end.join().unwrap());
        // It is told of its rows all the same.
        assert_eq!(stored + stored_to_the_end(&mut peer), 3);
        assert_eq!(rows_on_disk(&scratch), 3);
        assert_eq!(writer.files().swept_rows_lost, 0);
        assert_eq!(writer.messages(), Vec::<String>::new());
    }
}

#[test]
fn a_sender_that_goes_on_sending_does_not_hold_up_the_end_of_the_writer() {
    for message in [ToWriter::Flush, rows([4])] {
        let scratch = Scratch::new();
        let (writer, end, mut peer, stored) = ending_with_a_peer(&scratch, patient());
        let mut talking = Peer(peer.0.try_clone().unwrap());
        let message = frame(&message);
        let talking = thread::spawn(move || {
            while talking.0.write_all(&message).is_ok() {
                thread::sleep(Duration::from_millis(100));
            }
        });
        in_time(move || end.join().unwrap());
        talking.join().unwrap();
        let stored = stored + stored_to_the_end(&mut peer);
        assert!(stored >= 3);
        // The file is closed, and has what the peer was told.
        assert_eq!(rows_on_disk(&scratch), stored);
        assert_eq!(writer.messages(), Vec::<String>::new());
    }
}

// ------------------------------------------------------------- the end of a sender ---

#[test]
fn the_end_of_a_sender_has_its_rows_stored_at_once() {
    let scratch = Scratch::new();
    let writer = Host::new(scratch.path(), patient());
    let (tell, told) = mpsc::channel();
    let run = writer.establish_with(move |step| {
        tell.send(step).unwrap();
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let sender = Host::new(scratch.path(), patient());
    let sender_run = sender.establish();
    has_role(&sender, Role::Sender);
    assert_eq!(sender.write(), WriteOutcome::Accepted);
    sender_run.end();
    has_stored_all(&sender);
    run.end();
    assert!(told.try_iter().any(|step| step == Step::Flush));
}

#[test]
fn a_flush_does_not_wait_for_the_batch() {
    let scratch = Scratch::new();
    let writer = Host::new(scratch.path(), patient());
    let (tell, told) = mpsc::channel();
    let (go, gone) = mpsc::channel::<()>();
    let run = writer.establish_with(move |step| {
        tell.send(step).unwrap();
        if step == Step::Flush {
            gone.recv().ok();
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    peer.say(&rows([1]));
    peer.say(&ToWriter::Flush);
    while told.recv_timeout(LONG).unwrap() != Step::Flush {}
    // This row is there long before the first has waited as long as a batch does. If the
    // flush did not end that wait, they would share a transaction.
    peer.say(&rows([2]));
    drop(go);
    let Some(ToSender::Ack(Ack { tables, .. })) = peer.hear() else {
        panic!("no answer")
    };
    assert_eq!((tables[0].table, tables[0].stored), (7, 1));
    run.end();
    assert_eq!(rows_on_disk(&scratch), 2);
}

// ------------------------------------------------------------- strange peers ---

/// What connects to a writer by hand.
struct Peer(UnixStream);

impl Peer {
    fn connect(scratch: &Scratch) -> Self {
        let peer = UnixStream::connect(scratch.file("writer.sock")).unwrap();
        peer.set_read_timeout(Some(LONG)).unwrap();
        Self(peer)
    }

    fn welcomed(scratch: &Scratch) -> Self {
        Self::welcomed_as(RUN, scratch).unwrap()
    }

    /// `None` if the writer ends the connection instead.
    fn welcomed_as(run: Uuid, scratch: &Scratch) -> Option<Self> {
        let mut peer = Self::connect(scratch);
        peer.say(&ToWriter::Hello {
            protocol: PROTOCOL,
            producer: producer(run),
        });
        assert_eq!(peer.hear()?, ToSender::Welcome);
        Some(peer)
    }

    fn say(&mut self, message: &ToWriter) {
        self.0.write_all(&frame(message)).unwrap();
    }

    fn declare(&mut self) {
        self.say(&declaration(&events_text()));
    }

    /// The next message, or `None` once the writer has ended the connection.
    fn hear(&mut self) -> Option<ToSender> {
        let mut length = [0; 4];
        match self.0.read_exact(&mut length) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => panic!("no answer"),
            Err(_) => return None,
        }
        let mut body = vec![0; u32::from_le_bytes(length).try_into().unwrap()];
        self.0.read_exact(&mut body).unwrap();
        Some(postcard::from_bytes(&body).unwrap())
    }
}

fn frame(message: &impl Serialize) -> Vec<u8> {
    let body = postcard::to_allocvec(message).unwrap();
    let length = u32::try_from(body.len()).unwrap();
    [&length.to_le_bytes()[..], &body].concat()
}

fn declaration(definition: &str) -> ToWriter {
    ToWriter::Declare {
        table: 7,
        namespace: "ops".to_owned(),
        name: "events".to_owned(),
        definition: definition.to_owned(),
    }
}

fn wire_row(position: u64) -> WireRow {
    WireRow {
        table: 7,
        position,
        observed_micros: 1,
        attribution: Attribution::Untenanted,
        tenant: vec![],
        values: vec![None, Some(Value::Integer(7))],
    }
}

fn rows(positions: impl IntoIterator<Item = u64>) -> ToWriter {
    let rows = positions.into_iter().map(wire_row).collect();
    ToWriter::Rows { rows }
}

fn events_text() -> String {
    definition("events").checked().unwrap().to_json_text()
}

/// Every way to break the protocol after a good start, with what the writer says of it.
fn violations() -> Vec<(ToWriter, &'static str)> {
    let rows = |change: fn(&mut WireRow)| {
        let mut rows = vec![wire_row(1), wire_row(2)];
        // The good row before it is not stored either.
        change(&mut rows[1]);
        ToWriter::Rows { rows }
    };
    let declared = declaration(&events_text());
    vec![
        (
            ToWriter::Hello {
                protocol: PROTOCOL,
                producer: producer(RUN),
            },
            "it says twice who it is",
        ),
        (declared, "it declares a table twice"),
        (
            declaration("{}"),
            "the table was refused: its text is not one that a definition is written as",
        ),
        (
            rows(|row| row.table = 8),
            "it sends a row of no declared table",
        ),
        (
            rows(|row| row.values[1] = Some(text("7"))),
            "a row does not fit its table",
        ),
        (
            rows(|row| row.values[0] = Some(text(&"x".repeat(300_000)))),
            "a row is too large",
        ),
    ]
}

/// Has a new writer, with a sender, meet a peer. It must end that peer's connection and go on
/// with the sender's. Returns what it told its host.
fn meet(meeting: impl FnOnce(&Scratch) -> Peer) -> Vec<String> {
    let scratch = Scratch::new();
    let host = || Host::new(scratch.path(), patient());
    let (writer, senders) = (host(), [host()]);
    let (run, runs) = establish_all(&writer, &senders);
    let mut peer = meeting(&scratch);
    while peer.hear().is_some() {}
    senders[0].write_and_store();
    assert_eq!(senders[0].role(), Role::Sender);
    runs.into_iter().for_each(Run::end);
    has_stored_all(&senders[0]);
    run.end();
    assert_eq!(rows_on_disk(&scratch), 1);
    writer.messages()
}

fn broken_off(reason: &str) -> Vec<String> {
    vec![format!(
        "transect: a connection to another run failed: {reason}"
    )]
}

#[test]
fn a_peer_that_breaks_the_protocol_ends_only_its_own_connection() {
    for (violation, reason) in violations() {
        let messages = meet(|scratch| {
            let mut peer = Peer::welcomed(scratch);
            peer.declare();
            peer.say(&violation);
            peer
        });
        assert_eq!(messages, broken_off(reason));
    }
}

#[test]
fn a_peer_that_never_says_who_it_is_is_turned_away() {
    let misnamed = |change: fn(&mut ProducerInfo)| {
        let mut producer = producer(RUN);
        change(&mut producer);
        let protocol = PROTOCOL;
        frame(&ToWriter::Hello { protocol, producer })
    };
    let nameless = misnamed(|producer| producer.service.clear());
    let on_no_host = misnamed(|producer| producer.host = Some("a\nb".to_owned()));
    let too_long = misnamed(|producer| producer.process = Some("x".repeat(256)));
    for (bytes, reason) in [
        (nameless, "it does not say who it is"),
        (on_no_host, "it does not say who it is"),
        (too_long, "it does not say who it is"),
        (frame(&ToWriter::Flush), "it does not say who it is"),
        (vec![1, 0, 0, 0, 77], "a frame does not decode"),
        (vec![0xff; 4], "a frame is over the limit"),
    ] {
        let messages = meet(|scratch| {
            let mut peer = Peer::connect(scratch);
            peer.0.write_all(&bytes).unwrap();
            peer
        });
        assert_eq!(messages, broken_off(reason));
    }
}

#[test]
fn nobody_can_pass_for_a_run_that_is_here() {
    let scratch = Scratch::new();
    let writer = Host::new(scratch.path(), patient());
    let run = writer.establish();
    has_role(&writer, Role::Writer);
    let first = Peer::welcomed(&scratch);
    for id in [run.id(), RUN] {
        assert!(Peer::welcomed_as(id, &scratch).is_none());
    }
    // A run whose connection has ended may come back.
    drop(first);
    eventually(|| Peer::welcomed_as(RUN, &scratch).is_some());
    run.end();
    assert_eq!(writer.messages(), broken_off("another run has its id"));
}

#[test]
fn a_peer_that_does_not_listen_is_let_go_and_holds_up_nothing() {
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let writer = Host::pushing_to(scratch.path(), patient(), &receiver);
    let (tell, told) = mpsc::channel();
    let run = writer.establish_with(move |step| {
        tell.send(step).ok();
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    // Most rows are a transaction with an answer, until the socket holds no more of those.
    let is_let_go = (1..=5000).any(|position| {
        let row = [frame(&rows([position])), frame(&ToWriter::Flush)].concat();
        let sent = peer.0.write_all(&row).is_ok();
        while told
            .recv_timeout(Duration::from_millis(50))
            .is_ok_and(|step| !matches!(step, Step::Store(_)))
        {}
        !sent
    });
    assert!(is_let_go);
    in_time(move || run.end());
    assert_eq!(receiver.requests().len(), 1);
    assert_eq!(scratch.names(), LEFT);
    let expected = broken_off("it does not read what it is told");
    assert_eq!(writer.messages()[0], expected[0]);
}

#[test]
fn what_a_sender_sent_before_it_went_is_still_read() {
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 1,
        ..patient()
    };
    let writer = Host::new(scratch.path(), config);
    let (tell, told) = mpsc::channel();
    let (go, gone) = mpsc::channel::<()>();
    let run = writer.establish_with(move |step| {
        if matches!(step, Step::Store(_)) {
            tell.send(()).ok();
            gone.recv().ok();
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    peer.say(&rows([1]));
    peer.say(&ToWriter::Flush);
    told.recv_timeout(LONG).unwrap();
    // The writer finds nobody to tell of the first row before it has read these.
    peer.say(&rows(2..=50));
    peer.say(&rows(51..=100));
    drop(peer);
    drop(go);
    eventually(|| Peer::welcomed_as(RUN, &scratch).is_some());
    run.end();
    assert_eq!(rows_on_disk(&scratch), 100);
}

/// Establishes a writer that cannot store anything. It says when it tries, and waits for a
/// permit before it fails.
fn failing(scratch: &Scratch, config: Config) -> (Host, Run, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let writer = Host::new(scratch.path(), config);
    let (tell, told) = mpsc::channel();
    let (permit, permitted) = mpsc::channel();
    let run = writer.establish_with(move |step| {
        if matches!(step, Step::Store(_)) {
            tell.send(()).ok();
            permitted.recv().ok();
            return Err(true);
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    (writer, run, told, permit)
}

#[test]
fn the_unstored_rows_of_a_sender_that_has_gone_are_the_writers_to_count() {
    let scratch = Scratch::new();
    let (writer, run, told, permit) = failing(&scratch, patient());
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    peer.say(&rows(1..=3));
    told.recv_timeout(LONG).unwrap();
    drop(peer);
    // The writer knows that it has gone once it could come back.
    eventually(|| Peer::welcomed_as(RUN, &scratch).is_some());
    assert_eq!(writer.files().swept_rows_lost, 0);
    drop(permit);
    eventually(|| writer.files().swept_rows_lost == 3);
    run.end();
    assert_eq!(writer.files().swept_rows_lost, 3);
}

#[test]
fn a_sender_that_goes_leaves_the_writer_every_loss_it_was_not_told_of() {
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 1,
        ..patient()
    };
    let (writer, run, told, permit) = failing(&scratch, config);
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    let send = |peer: &mut Peer, position| {
        peer.say(&rows([position]));
        peer.say(&ToWriter::Flush);
    };
    send(&mut peer, 1);
    permit.send(()).unwrap();
    let Some(ToSender::Ack(Ack { tables, .. })) = peer.hear() else {
        panic!("no answer")
    };
    assert_eq!(tables[0].lost_store_failed, 1);
    told.recv_timeout(LONG).unwrap();
    // The writer still has most of these to read when it loses the first of them.
    send(&mut peer, 2);
    told.recv_timeout(LONG).unwrap();
    (3..=20).for_each(|position| send(&mut peer, position));
    drop(peer);
    drop(permit);
    eventually(|| Peer::welcomed_as(RUN, &scratch).is_some());
    run.end();
    assert_eq!(writer.files().swept_rows_lost, 19);
}

#[test]
fn a_writer_that_ends_counts_what_it_had_of_a_sender_that_has_gone() {
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 1,
        ..patient()
    };
    let (writer, run, told, permit) = failing(&scratch, config);
    let mut peer = Peer::welcomed(&scratch);
    peer.declare();
    peer.say(&rows([1]));
    peer.say(&ToWriter::Flush);
    told.recv_timeout(LONG).unwrap();
    // The writer has room for the first of these, and reads the others while it ends.
    peer.say(&rows(2..=20));
    drop(peer);
    eventually(|| writer.latest().production.unwrap().queued_bytes > 0);
    let end = thread::spawn(move || run.end());
    eventually(|| writer.write() == WriteOutcome::DiscardedClosing);
    drop(permit);
    end.join().unwrap();
    assert_eq!(writer.files().swept_rows_lost, 20);
}

#[test]
fn another_protocol_is_refused_with_the_reason_and_logged_once() {
    let messages = meet(|scratch| {
        let refused = || {
            let mut peer = Peer::connect(scratch);
            peer.say(&ToWriter::Hello {
                protocol: 2,
                producer: producer(RUN),
            });
            let reason = "it speaks protocol 2, and the writer 1".to_owned();
            assert_eq!(peer.hear(), Some(ToSender::Refuse { reason }));
            peer
        };
        refused();
        refused()
    });
    assert_eq!(
        messages,
        broken_off("it speaks protocol 2, and the writer 1")
    );
}

#[test]
fn a_peer_that_goes_in_the_middle_of_a_frame_is_nothing_to_log() {
    let messages = meet(|scratch| {
        let mut peer = Peer::welcomed(scratch);
        peer.declare();
        let frame = frame(&rows(1..=9));
        peer.0.write_all(&frame[..frame.len() - 1]).unwrap();
        peer.0.shutdown(std::net::Shutdown::Write).unwrap();
        peer
    });
    assert_eq!(messages, Vec::<String>::new());
}

// ------------------------------------------------------------- the shutdown limit ---

#[test]
fn rows_that_a_writer_gives_up_at_its_limit_are_counted_by_their_sender() {
    let scratch = Scratch::new();
    let short = Config {
        shutdown_timeout: Duration::from_millis(200),
        ..Config::default()
    };
    let (writer, run, told, go) = failing(&scratch, short);
    let sender = Host::new(scratch.path(), patient());
    let sender_run = sender.establish();
    has_role(&sender, Role::Sender);
    assert_eq!(writer.write(), WriteOutcome::Accepted);
    for _ in 0..3 {
        assert_eq!(sender.write(), WriteOutcome::Accepted);
    }
    told.recv_timeout(LONG).unwrap();
    eventually(|| sender.events().queued_now == 0);
    run.end();
    // Each row is lost once, in the counts of its own run.
    let lost = [FailureKind::StoreFailed, FailureKind::Shutdown];
    assert_eq!(lost.map(|kind| writer.failed(kind)), [0, 1]);
    assert_eq!(writer.files().swept_rows_lost, 0);
    eventually(|| sender.failed(FailureKind::StoreFailed) == 3);
    eventually(|| sender.latest().stored_position == 3);

    drop(go);
    has_role(&sender, Role::Writer);
    sender.write_and_store();
    sender_run.end();
    assert_eq!(lost.map(|kind| sender.failed(kind)), [3, 0]);
    assert_eq!((sender.events().stored, rows_on_disk(&scratch)), (1, 1));
}

/// Takes the place of a writer in the folder, as one that is frozen: other runs can connect
/// to it, and that is all.
fn freeze(scratch: &Scratch) -> (Root, UnixListener) {
    let root = Root::prepare(scratch.path()).unwrap();
    assert!(root.try_lock());
    (
        root,
        UnixListener::bind(scratch.file("writer.sock")).unwrap(),
    )
}

#[test]
fn the_end_of_a_sender_does_not_wait_for_ever_for_a_writer_that_stalls() {
    let short = Config {
        shutdown_timeout: Duration::from_millis(300),
        ..Config::default()
    };
    // The second time, more than the socket holds.
    for (rows, size) in [(10, 1), (500, 10_000)] {
        let scratch = Scratch::new();
        let (_root, listener) = freeze(&scratch);
        let host = Host::new(scratch.path(), short);
        let run = host.establish();
        let mut stalled = listener.accept().unwrap().0;
        stalled.write_all(&frame(&ToSender::Welcome)).unwrap();
        has_role(&host, Role::Sender);
        let note = "x".repeat(size);
        for _ in 0..rows {
            let outcome = host.client.write(&host.events, row(0, &note), None);
            assert_eq!(outcome, WriteOutcome::Accepted);
        }
        in_time(move || run.end());
        let lost = [FailureKind::StoreFailed, FailureKind::Shutdown];
        assert_eq!(lost.map(|kind| host.failed(kind)), [0, rows]);
    }
}

#[test]
fn a_run_without_rows_does_not_wait_for_a_frozen_writer_to_welcome_it() {
    let scratch = Scratch::new();
    let (_root, listener) = freeze(&scratch);
    let host = Host::new(scratch.path(), patient());
    let run = host.establish();
    let _connected = listener.accept().unwrap();
    in_time(move || run.end());
}

// ------------------------------------------------------------- no writer ---

#[test]
fn a_run_that_is_ending_when_it_gets_the_lock_takes_no_rows_of_others() {
    let scratch = Scratch::new();
    // A new writer looks at this file, and deletes it, before anything else.
    fs::write(scratch.file(&format!("{RUN}.00000001.duckdb")), "none").unwrap();
    let blocker = Root::prepare(scratch.path()).unwrap();
    assert!(blocker.try_lock());
    let ending = Host::new(scratch.path(), patient());
    let (tell, told) = mpsc::channel();
    let (go, gone) = mpsc::channel::<()>();
    let run = ending.establish_with(move |step| {
        if step == Step::Delete {
            tell.send(()).unwrap();
            gone.recv().ok();
        }
        Ok(())
    });
    assert_eq!(ending.write(), WriteOutcome::Accepted);
    let end = thread::spawn(move || run.end());
    eventually(|| ending.write() == WriteOutcome::DiscardedClosing);
    drop(blocker);
    told.recv_timeout(LONG).unwrap();

    let living = Host::new(scratch.path(), patient());
    let living_run = living.establish();
    let accepted = (0..100).filter(|_| living.write() == WriteOutcome::Accepted);
    assert_eq!(accepted.count(), 100);
    // Long enough to send them, if there were anybody: it looks at least every half second.
    thread::sleep(Duration::from_secs(1));
    assert_eq!(
        (living.role(), living.events().queued_now),
        (Role::Electing, 100)
    );
    drop(go);
    end.join().unwrap();
    has_role(&living, Role::Writer);
    living_run.end();
    assert_eq!(living.events().stored, 100);
    assert_eq!(living.failed(FailureKind::StoreFailed), 0);
}

#[test]
fn rows_wait_while_nobody_can_be_reached_and_then_flow() {
    let scratch = Scratch::new();
    // What a killed writer leaves.
    drop(UnixListener::bind(scratch.file("writer.sock")).unwrap());
    let blocker = Root::prepare(scratch.path()).unwrap();
    assert!(blocker.try_lock());
    let hosts = [(); 3].map(|()| Host::new(scratch.path(), patient()));
    let runs = hosts.each_ref().map(Host::establish);
    for host in &hosts {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    // Each looks for a writer at least every half second.
    thread::sleep(Duration::from_secs(1));
    for host in &hosts {
        assert_eq!((host.role(), host.events().queued_now), (Role::Electing, 1));
    }
    drop(blocker);
    for host in &hosts {
        eventually(|| host.events().stored == 1);
    }
    let writers = hosts.iter().filter(|host| host.role() == Role::Writer);
    assert_eq!(writers.count(), 1);
    let senders = hosts.iter().filter(|host| host.role() == Role::Sender);
    assert_eq!(senders.count(), 2);
    runs.into_iter().for_each(Run::end);
    let failed = |host: &Host| host.failed(FailureKind::StoreFailed);
    assert!(hosts.iter().all(|host| failed(host) == 0));
    assert_eq!(rows_on_disk(&scratch), 3);
}

#[test]
fn a_writer_without_a_socket_still_stores_its_own_rows() {
    let scratch = Scratch::new();
    // A folder in its place is not removed.
    fs::create_dir_all(scratch.file("writer.sock/kept")).unwrap();
    let host = Host::new(scratch.path(), patient());
    let run = host.establish();
    host.write_and_store();
    run.end();
    let [message] = &host.messages()[..] else {
        panic!("not one message")
    };
    let expected = &broken_off("no socket for other runs: ")[0];
    assert!(message.starts_with(expected), "{message}");
}

// ------------------------------------------------------------- how fast ---

#[test]
#[ignore = "it measures and proves nothing: run it by name, with --nocapture"]
fn eight_senders_fill_one_writer() {
    const SENDERS: usize = 8;
    const ROWS: u64 = 100_000;
    let scratch = Scratch::new();
    let host = || Host::new(scratch.path(), patient());
    let writer = host();
    let senders: Vec<_> = std::iter::repeat_with(host).take(SENDERS).collect();
    let (run, runs) = establish_all(&writer, &senders);
    let start = Instant::now();
    let write = |host: &Host| {
        for _ in 0..ROWS {
            // A full queue is tried again.
            while host.write() != WriteOutcome::Accepted {
                thread::sleep(Duration::from_millis(1));
            }
        }
        while host.events().stored < ROWS {
            thread::sleep(Duration::from_millis(1));
        }
    };
    thread::scope(|scope| {
        for host in &senders {
            scope.spawn(|| write(host));
        }
    });
    let took = start.elapsed();
    runs.into_iter().for_each(Run::end);
    senders.iter().for_each(has_stored_all);
    run.end();
    let sizes = files(&scratch)
        .into_iter()
        .map(|path| fs::metadata(path).unwrap().len());
    println!(
        "{SENDERS} senders of {ROWS} rows each: all stored after {took:?}, in files of {:?} bytes",
        sizes.collect::<Vec<_>>()
    );
}
