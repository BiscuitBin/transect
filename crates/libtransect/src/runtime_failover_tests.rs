//! What happens when a run goes while others share its root: the writer ends, dies or is
//! killed, or a sender is killed.

use super::{
    senders::{establish_all, has_role},
    *,
};
use crate::support::{outlive_the_parent, start_in_child};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

/// The run and the position of every event that a receiver got, in order. None came twice.
fn received(receiver: &Receiver) -> Vec<(Uuid, u64)> {
    let list = "SELECT string_agg(_transect_run_id || ' ' || _transect_position, ',')
        FROM ops.events";
    let mut rows = Vec::new();
    for request in receiver.requests() {
        for row in ask_pushed(&request, list).split(',') {
            let (run, position) = row.split_once(' ').unwrap();
            rows.push((run.parse().unwrap(), position.parse().unwrap()));
        }
    }
    let distinct: BTreeSet<_> = rows.iter().copied().collect();
    assert_eq!(distinct.len(), rows.len());
    distinct.into_iter().collect()
}

/// Checks that of a run the receiver got as many rows as its host saw stored.
fn as_many_as_stored(rows: &[(Uuid, u64)], id: Uuid, host: &Host) {
    let of_run = rows.iter().filter(|(run, _)| *run == id).count();
    assert_eq!(u64::try_from(of_run).unwrap(), host.events().stored);
}

/// The rows at these positions of one run.
fn rows_of(run: Uuid, positions: impl IntoIterator<Item = u64>) -> Vec<(Uuid, u64)> {
    let positions = positions.into_iter();
    positions.map(|position| (run, position)).collect()
}

/// Writes rows for as many milliseconds.
fn write_slowly(host: &Host, rows: u64) {
    for _ in 0..rows {
        assert_eq!(host.write(), WriteOutcome::Accepted);
        thread::sleep(Duration::from_millis(1));
    }
}

/// Writes rows, and waits until each is stored.
fn store(host: &Host, rows: usize) {
    for _ in 0..rows {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    eventually(|| host.latest().stored_position == host.latest().last_position);
}

/// Checks that each row a run accepted is stored or counted as lost with a writer, and
/// returns how many were lost.
fn lost_with_a_writer(host: &Host) -> u64 {
    let events = host.events();
    let lost = host.failed(FailureKind::StoreFailed);
    assert_eq!(events.accepted, events.stored + lost);
    assert_eq!(host.failed(FailureKind::Shutdown), 0);
    lost
}

/// One of the runs is the writer, sooner or later.
fn one_takes_over(hosts: &[Host]) {
    eventually(|| hosts.iter().any(|host| host.role() == Role::Writer));
}

// ------------------------------------------------------------- the writer goes ---

#[test]
fn a_writer_that_ends_leaves_its_files_and_its_senders_to_the_next() {
    const ROWS: u64 = 600;
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), patient(), &receiver);
    let mut writer = host();
    writer.final_push = false;
    let senders = [host(), host(), host()];
    let (run, runs) = establish_all(&writer, &senders);
    let id = run.id();
    thread::scope(|scope| {
        for host in &senders {
            scope.spawn(move || write_slowly(host, ROWS));
        }
        store(&writer, 5);
        for host in &senders {
            eventually(|| host.events().stored > 0);
        }
        run.end();
        // It has stored rows and pushed none.
        assert_eq!(receiver.requests().len(), 0);
        one_takes_over(&senders);
    });
    for host in &senders {
        store(host, 1);
    }
    let ids: Vec<_> = runs.iter().map(Run::id).collect();
    runs.into_iter().for_each(Run::end);

    assert_eq!(lost_with_a_writer(&writer), 0);
    let rows = received(&receiver);
    as_many_as_stored(&rows, id, &writer);
    for (host, id) in senders.iter().zip(ids) {
        assert_eq!(lost_with_a_writer(host), 0);
        assert_eq!(host.latest().last_position, ROWS + 1);
        // The writer said what it had stored before it went.
        as_many_as_stored(&rows, id, host);
    }
    let first = receiver.requests()[0].file();
    assert_eq!(first, (id, 1));
    assert_eq!(scratch.names(), LEFT);
}

/// Writes so many rows and waits a millisecond, again and again until it is told to stop. A
/// full queue ends a turn too.
fn write_until(host: &Host, stop: &AtomicBool, at_once: u64) {
    while !stop.load(Relaxed) {
        let accepted = |_: &u64| host.write() == WriteOutcome::Accepted;
        (0..at_once).take_while(accepted).for_each(drop);
        thread::sleep(Duration::from_millis(1));
    }
}

/// As fast as the queue takes them.
const NO_WAIT: u64 = 1000;

#[test]
fn an_ordinary_change_of_writer_costs_busy_senders_no_row() {
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), patient(), &receiver);
    let writer = host();
    let senders = [host(), host(), host()];
    let (run, runs) = establish_all(&writer, &senders);
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        for host in senders.iter().chain(&senders) {
            scope.spawn(|| write_until(host, &stop, NO_WAIT));
        }
        for host in &senders {
            eventually(|| host.events().stored > 1000);
        }
        run.end();
        one_takes_over(&senders);
        let before = senders.each_ref().map(|host| host.events().stored);
        for (host, before) in senders.iter().zip(before) {
            eventually(|| host.events().stored > before);
        }
        stop.store(true, Relaxed);
    });
    let mut expected = Vec::new();
    // Each end but the last is one more change of writer, or the end of a sender.
    for (host, run) in senders.iter().zip(runs) {
        let id = run.id();
        run.end();
        assert_eq!(lost_with_a_writer(host), 0);
        assert_eq!(host.failed(FailureKind::AfterStore), 0);
        expected.extend(rows_of(id, 1..=host.events().accepted));
    }
    expected.sort_unstable();
    let rows = received(&receiver);
    assert_eq!(rows.len(), expected.len());
    let differs = rows.iter().zip(&expected).find(|(row, other)| row != other);
    assert_eq!(differs, None);
}

#[test]
#[ignore = "it measures and proves nothing: run it by name, with --nocapture"]
fn rows_lost_in_ordinary_changes_of_writer() {
    for at_once in [NO_WAIT, 5] {
        let (mut written, mut lost) = (0, Vec::new());
        for _ in 0..10 {
            let scratch = Scratch::new();
            // The writer ends within the default limit.
            let writer = Host::new(scratch.path(), Config::default());
            let senders = [Host::new(scratch.path(), patient())];
            let (run, runs) = establish_all(&writer, &senders);
            let [sender] = &senders;
            let stop = AtomicBool::new(false);
            thread::scope(|scope| {
                scope.spawn(|| write_until(sender, &stop, at_once));
                thread::sleep(Duration::from_millis(500));
                run.end();
                has_role(sender, Role::Writer);
                stop.store(true, Relaxed);
            });
            runs.into_iter().for_each(Run::end);
            lost.push(lost_with_a_writer(sender));
            written += sender.events().accepted;
        }
        println!("{at_once} rows a millisecond at most: lost {lost:?} of {written}");
    }
}

#[test]
fn a_writer_whose_thread_dies_costs_its_senders_only_what_it_had_not_stored() {
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let host = || Host::pushing_to(scratch.path(), patient(), &receiver);
    let writer = host();
    let (doom, doomed) = mpsc::channel::<()>();
    let run = writer.establish_with(move |step| {
        let storing = matches!(step, Step::Store(_));
        assert!(!storing || doomed.try_recv().is_err(), "on purpose");
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let senders = [host(), host()];
    let runs = senders.each_ref().map(Host::establish);
    for sender in &senders {
        has_role(sender, Role::Sender);
        store(sender, 20);
    }
    store(&writer, 1);
    doom.send(()).unwrap();
    assert_eq!(senders[0].write(), WriteOutcome::Accepted);
    one_takes_over(&senders);
    assert_eq!(writer.write(), WriteOutcome::DiscardedWriterStopped);
    for sender in &senders {
        store(sender, 10);
    }
    let ids = runs.each_ref().map(Run::id);
    let id = run.id();
    runs.into_iter().for_each(Run::end);
    run.end();
    let rows = received(&receiver);
    // How many more went to the dead one depends on when each of them noticed.
    assert!(lost_with_a_writer(&senders[0]) >= 1);
    assert!(!rows.contains(&(ids[0], 21)));
    lost_with_a_writer(&senders[1]);
    assert_eq!(lost_with_a_writer(&writer), 0);
    for (host, id) in senders.iter().chain([&writer]).zip([ids[0], ids[1], id]) {
        assert!(host.events().stored > 0);
        as_many_as_stored(&rows, id, host);
    }
    assert_eq!(scratch.names(), LEFT);
}

/// The writer of the next test. Its store hangs once there is a file named `stall`.
fn be_the_writer(folder: &Path) {
    let host = Host::new(&folder.join("root"), patient());
    let stall = folder.join("stall");
    let _run = host.establish_with(move |step| {
        if matches!(step, Step::Store(_)) && stall.exists() {
            outlive_the_parent();
        }
        Ok(())
    });
    host.write_and_store();
    outlive_the_parent();
}

#[test]
fn what_senders_saw_stored_by_a_killed_writer_arrives() {
    if let Some(folder) = child_directory() {
        return be_the_writer(&folder);
    }
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let root = scratch.file("root");
    let test = "runtime::tests::failover::what_senders_saw_stored_by_a_killed_writer_arrives";
    let writer = start_in_child(test, scratch.path());
    // Once it stores its row it has the lock.
    let is_file = |path: &Path| path.extension().is_some_and(|end| end == "duckdb");
    let any_file =
        |mut found: fs::ReadDir| found.any(|entry| entry.is_ok_and(|entry| is_file(&entry.path())));
    eventually(|| fs::read_dir(&root).is_ok_and(any_file));
    let senders = [(); 2].map(|()| Host::pushing_to(&root, patient(), &receiver));
    let runs = senders.each_ref().map(Host::establish);
    for sender in &senders {
        has_role(sender, Role::Sender);
        store(sender, 50);
    }
    fs::write(scratch.file("stall"), "").unwrap();
    for sender in &senders {
        for _ in 0..10 {
            assert_eq!(sender.write(), WriteOutcome::Accepted);
        }
        eventually(|| sender.events().queued_now == 0);
        assert_eq!(sender.latest().stored_position, 50);
    }
    drop(writer);
    one_takes_over(&senders);
    for sender in &senders {
        store(sender, 5);
    }
    let ids = runs.each_ref().map(Run::id);
    runs.into_iter().for_each(Run::end);
    assert_eq!(senders.each_ref().map(lost_with_a_writer), [10, 10]);
    // The one other row is the killed writer's own.
    let killed = receiver.requests()[0].file().0;
    let mut expected = rows_of(killed, [1]);
    for id in ids {
        expected.extend(rows_of(id, (1..=50).chain(61..=65)));
    }
    expected.sort_unstable();
    assert_eq!(received(&receiver), expected);
}

// ------------------------------------------------------------- a sender goes ---

/// The rows of the next test's sender, and the bytes of each. A writer that has stalled
/// takes in fewer than half of them: a batch, a full queue and one frame.
const SENT: u64 = 200;
const LARGE: usize = 250_000;

/// The sender of the next test.
fn be_a_sender(folder: &Path) {
    let host = Host::new(&folder.join("root"), patient());
    let _run = host.establish();
    has_role(&host, Role::Sender);
    let note = "x".repeat(LARGE);
    for _ in 0..SENT {
        let outcome = host.client.write(&host.events, row(0, &note), None);
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
    outlive_the_parent();
}

#[test]
fn a_sender_killed_in_the_middle_of_a_frame_costs_only_that_frame() {
    if let Some(folder) = child_directory() {
        return be_a_sender(&folder);
    }
    let receiver = Receiver::new(confirm);
    let scratch = Scratch::new();
    let config = Config {
        queue_capacity: 10,
        ..patient()
    };
    let host = || Host::pushing_to(&scratch.file("root"), config, &receiver);
    let (writer, other) = (host(), host());
    let (go, gone) = mpsc::channel::<()>();
    let run = writer.establish_with(move |step| {
        if matches!(step, Step::Store(_)) {
            gone.recv().ok();
        }
        Ok(())
    });
    has_role(&writer, Role::Writer);
    let other_run = other.establish();
    has_role(&other, Role::Sender);
    let test =
        "runtime::tests::failover::a_sender_killed_in_the_middle_of_a_frame_costs_only_that_frame";
    let sender = start_in_child(test, scratch.path());
    // The queue is full of its rows, and more of them wait in the socket.
    eventually(|| writer.latest().production.unwrap().queued_bytes >= 10 * LARGE);
    for _ in 0..5 {
        assert_eq!(other.write(), WriteOutcome::Accepted);
    }
    drop(sender);
    drop(go);
    store(&other, 5);
    let id = other_run.id();
    other_run.end();
    run.end();
    assert_eq!(lost_with_a_writer(&other), 0);
    let (others, killed): (Vec<_>, Vec<_>) = received(&receiver)
        .into_iter()
        .partition(|(run, _)| *run == id);
    assert_eq!(others, rows_of(id, 1..=10));
    // Every whole frame is stored, and nothing of the last.
    let (id, stored) = *killed.last().unwrap();
    assert!(stored < SENT, "{stored}");
    assert_eq!(killed, rows_of(id, 1..=stored));
    assert_eq!(writer.messages(), Vec::<String>::new());
}
