//! Runs that push to a receiver on this machine.

use super::*;
use crate::{
    PushStatus,
    support::{answer, refuse},
    sync::lock,
};
use std::sync::Mutex;

/// Every file has one batch in it.
pub(super) fn one_batch_a_file() -> Config {
    Config {
        file_max_size: 1,
        ..patient()
    }
}

/// The same, with next to no wait after a failed push.
fn eager() -> Config {
    Config {
        retry_initial_wait: Duration::from_millis(5),
        retry_max_wait: Duration::from_millis(20),
        ..one_batch_a_file()
    }
}

impl Host {
    fn purged(&self, rows: u64) {
        eventually(|| self.events().purged == rows);
    }

    fn lost_after_store(&self) -> u64 {
        self.failed(FailureKind::AfterStore)
    }
}

/// The numbers of the files in some requests, in order.
fn numbers(requests: &[Request]) -> Vec<u64> {
    requests.iter().map(|request| request.file().1).collect()
}

/// How many rows of `ops.events` a request brought.
fn rows_in(request: &Request) -> u64 {
    ask_pushed(request, COUNT).parse().unwrap()
}

/// A receiver that waits for a permission before each answer, and then confirms. Without
/// anybody to permit it, it cuts the connection.
pub(super) fn held() -> (mpsc::Sender<()>, Receiver) {
    let (permit, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    let receiver = Receiver::new(move |request| {
        let permitted = lock(&permits).recv();
        permitted.map_or_else(|_| String::new(), |()| confirm(request))
    });
    (permit, receiver)
}

/// A receiver that gives these answers, and then confirms everything.
pub(super) fn first<const N: usize>(answers: [fn(&Request) -> String; N]) -> Receiver {
    let answers = Mutex::new(answers.into_iter());
    Receiver::new(move |request| {
        let next = lock(&answers).next();
        next.unwrap_or(confirm)(request)
    })
}

// ------------------------------------------------------------- answers ---

#[test]
fn a_confirmed_file_is_deleted_and_its_rows_are_purged() {
    // The second answer is that of a repeat.
    let receiver = first([confirm, |request| {
        confirm(request).replace(" 201 ", " 200 ")
    }]);
    let scratch = Scratch::new();
    let host = Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let run = host.establish();
    for row in 1..=2 {
        host.write_and_store();
        host.purged(row);
        assert_eq!(host.latest().confirmed_position, row);
        assert_eq!(scratch.names(), LEFT);
    }
    eventually(|| host.files().local_database_size == 0);
    assert!(host.files().last_push_at.is_some());
    assert_eq!(host.files().push_status, PushStatus::Ok);
    let id = run.id();
    run.end();

    let requests = receiver.requests();
    let files: Vec<_> = requests.iter().map(Request::file).collect();
    assert_eq!(files, [(id, 1), (id, 2)]);
    assert!(requests.iter().all(|request| rows_in(request) == 1));
    let counts = host.events();
    assert_eq!((counts.stored, counts.purged), (2, 2));
    assert_eq!(host.lost_after_store(), 0);
    assert_eq!(host.files().push_failures, 0);
    assert_eq!(host.messages(), Vec::<String>::new());
}

#[test]
fn a_refused_file_is_deleted_counted_and_logged_once_and_the_next_one_goes() {
    let receiver = first([refuse]);
    let scratch = Scratch::new();
    let host = Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| host.lost_after_store() == 1);
    eventually(|| scratch.names() == LEFT);
    assert_eq!(host.files().last_push_at, None);
    assert_eq!(host.latest().confirmed_position, 0);
    host.write_and_store();
    host.purged(1);
    assert_eq!(host.latest().confirmed_position, 2);
    let id = run.id();
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 2]);
    assert_eq!(host.lost_after_store(), 1);
    assert_eq!(host.files().push_failures, 0);
    assert_eq!(host.files().swept_rows_lost, 0);
    let expected = [
        format!("transect: the receiver refused file 1 of run {id}: on purpose"),
        "transect: ops.events: after_store (onset: 1)".to_owned(),
        "transect: ops.events: after_store (total: 1)".to_owned(),
    ];
    assert_eq!(host.messages(), expected);
}

#[test]
fn a_failed_push_is_tried_again_with_the_same_bytes_until_it_is_confirmed() {
    let count = Mutex::new(0);
    let (permit, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    let receiver = Receiver::new(move |request| {
        *lock(&count) += 1;
        let nth = *lock(&count);
        match nth {
            1 => answer(503, ""),
            // The receiver stores the file and its answer is lost.
            2 => String::new(),
            // It answers for another file.
            3 => confirm(request).replace("\"file\": 1", "\"file\": 2"),
            // A web framework's own refusal.
            4 => answer(422, r#"{"detail": []}"#),
            _ => {
                lock(&permits).recv().unwrap();
                confirm(request)
            }
        }
    });
    let scratch = Scratch::new();
    let host = Host::pushing_to(scratch.path(), eager(), &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| host.files().push_failures == 4);
    assert_eq!(host.files().push_status, PushStatus::Failing);
    assert_eq!((host.events().purged, files(&scratch).len()), (0, 1));
    permit.send(()).unwrap();
    host.purged(1);
    assert_eq!(host.files().push_status, PushStatus::Ok);
    run.end();

    let requests = receiver.requests();
    assert_eq!(numbers(&requests), [1; 5]);
    let [first, repeats @ ..] = &requests[..] else {
        panic!("no request")
    };
    assert!(repeats.iter().all(|repeat| repeat.body == first.body));
    assert_eq!(rows_in(first), 1);
    let expected = [
        "transect: failed pushes (onset: 1)",
        "transect: failed pushes (total: 4)",
    ];
    assert_eq!(host.messages(), expected);
}

#[test]
fn a_failed_push_waits_and_a_confirmation_ends_the_waiting() {
    let receiver = first([|_| String::new()]);
    let scratch = Scratch::new();
    let config = Config {
        // The random part of it is over an hour, but for one time in ten thousand.
        retry_initial_wait: Duration::from_hours(10_000),
        retry_max_wait: Duration::from_hours(10_000),
        ..one_batch_a_file()
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| host.files().push_failures == 1);
    for _ in 0..3 {
        host.write_and_store();
    }
    assert_eq!(receiver.requests().len(), 1);
    // The end does not wait it out.
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 1, 2, 3, 4]);
    assert_eq!(host.events().purged, 4);
}

#[test]
fn a_slow_receiver_holds_up_one_push_and_no_row() {
    let scratch = Scratch::new();
    let (permit, receiver) = held();
    let host = Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| receiver.requests().len() == 1);
    for _ in 0..4 {
        host.write_and_store();
    }
    assert_eq!(receiver.requests().len(), 1);
    assert_eq!((host.events().stored, host.events().purged), (5, 0));
    for _ in 0..5 {
        permit.send(()).unwrap();
    }
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 2, 3, 4, 5]);
    assert_eq!(receiver.most_at_once(), 1);
    assert_eq!(host.events().purged, 5);
}

// ------------------------------------------------------------- files ---

#[test]
fn a_file_that_cannot_be_deleted_is_not_pushed_again_and_goes_later() {
    let scratch = Scratch::new();
    let folder = scratch.path().to_owned();
    // While the first file is answered, a folder takes its place.
    let receiver = Receiver::new(move |request| {
        let (run, number) = request.file();
        if number == 1 {
            let file = folder.join(format!("{run}.00000001.duckdb"));
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
        }
        confirm(request)
    });
    let host = Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    let run = host.establish();
    host.write_and_store();
    let logged = Mutex::new(Vec::new());
    eventually(|| {
        lock(&logged).extend(host.messages());
        !lock(&logged).is_empty()
    });
    // It is confirmed, and still there.
    assert_eq!(host.latest().confirmed_position, 1);
    assert_eq!(host.events().purged, 0);
    assert!(host.files().local_database_size > 0);
    fs::remove_dir(&files(&scratch)[0]).unwrap();
    host.write_and_store();
    host.purged(2);
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 2]);
    assert_eq!(scratch.names(), LEFT);
    let onset = "transect: failed deletes (onset: 1)";
    assert_eq!(logged.into_inner().unwrap(), [onset]);
    assert_eq!(host.messages(), ["transect: failed deletes (total: 1)"]);
}

#[test]
fn a_file_that_vanished_holds_up_no_other() {
    let scratch = Scratch::new();
    let (permit, receiver) = held();
    let host = Host::pushing_to(scratch.path(), eager(), &receiver);
    let run = host.establish();
    for _ in 0..3 {
        host.write_and_store();
    }
    // The first is in flight.
    eventually(|| receiver.requests().len() == 1 && files(&scratch).len() == 3);
    let [_, second, _] = &files(&scratch)[..] else {
        panic!("{:?}", scratch.names())
    };
    fs::remove_file(second).unwrap();
    for _ in 0..2 {
        permit.send(()).unwrap();
    }
    host.purged(2);
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 3]);
    assert_eq!(host.lost_after_store(), 1);
    assert_eq!(host.files().push_failures, 1);
}

// ------------------------------------------------------------- disk limits ---

#[test]
fn the_runs_limit_costs_the_oldest_files_but_not_the_one_in_flight() {
    let scratch = Scratch::new();
    let (permit, receiver) = held();
    let config = Config {
        // Room for two files and a half. An empty one has 1,060,864 bytes.
        run_disk_limit: 2_600_000,
        ..one_batch_a_file()
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| receiver.requests().len() == 1);
    for _ in 0..4 {
        host.write_and_store();
    }
    eventually(|| host.lost_after_store() == 3);
    eventually(|| files(&scratch).len() == 2);
    eventually(|| host.files().local_database_size <= config.run_disk_limit);
    for _ in 0..2 {
        permit.send(()).unwrap();
    }
    run.end();
    assert_eq!(numbers(&receiver.requests()), [1, 5]);
    let counts = host.events();
    assert_eq!((counts.stored, counts.purged), (5, 2));
    assert_eq!(host.lost_after_store(), 3);
    assert_eq!(host.files().swept_rows_lost, 0);
    let expected = [
        "transect: ops.events: after_store (onset: 1)",
        "transect: ops.events: after_store (total: 3)",
    ];
    assert_eq!(host.messages(), expected);
}

#[test]
fn a_file_closed_for_a_limit_goes_only_after_one_push() {
    let scratch = Scratch::new();
    let (permit, receiver) = held();
    let config = Config {
        run_disk_limit: 1,
        retry_initial_wait: Duration::from_hours(10_000),
        retry_max_wait: Duration::from_hours(10_000),
        ..patient()
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    let run = host.establish();
    host.write_and_store();
    eventually(|| receiver.requests().len() == 1);
    // It is over the limit by itself, and no more files are closed while it waits.
    for _ in 0..2 {
        host.write_and_store();
    }
    let on_disk = || {
        let names = scratch.names().into_iter();
        names.filter(|name| name.ends_with(".duckdb")).count()
    };
    assert_eq!((on_disk(), host.lost_after_store()), (2, 0));
    // The push fails. So the first file goes, and then the second closes and waits.
    drop(permit);
    eventually(|| host.lost_after_store() == 1);
    eventually(|| {
        let names = scratch.names();
        names.len() == 3 && names[0].ends_with("2.duckdb")
    });
    assert_eq!(receiver.requests().len(), 1);
    run.end();
    // At the end the second had its push too.
    assert_eq!(numbers(&receiver.requests()), [1, 2]);
    assert_eq!((host.events().stored, host.lost_after_store()), (3, 3));
    assert_eq!(scratch.names(), LEFT);
}

// ------------------------------------------------------------- leftovers ---

/// Leaves this many closed files of one row each, and returns the run that wrote them.
fn leave_closed_files(scratch: &Scratch, count: usize) -> Uuid {
    let host = Host::new(scratch.path(), one_batch_a_file());
    let run = host.establish();
    for _ in 0..count {
        host.write_and_store();
    }
    let id = run.id();
    run.end();
    assert_eq!(files(scratch).len(), count);
    id
}

#[test]
fn leftovers_are_pushed_first_under_the_run_in_their_name() {
    let scratch = Scratch::new();
    let left = leave_closed_files(&scratch, 2);
    let content = fs::read(&files(&scratch)[0]).unwrap();
    // The second is refused: its row belongs to no run that is still here.
    let receiver = first([confirm, refuse]);
    let host = Host::pushing_to(scratch.path(), patient(), &receiver);
    let run = host.establish();
    host.write_and_store();
    let id = run.id();
    run.end();
    let requests = receiver.requests();
    let files: Vec<_> = requests.iter().map(Request::file).collect();
    assert_eq!(files, [(left, 1), (left, 2), (id, 1)]);
    assert_eq!(requests[0].body, content);
    assert_eq!(scratch.names(), LEFT);
    // Only its own row is in this run's counters.
    let last = host.latest();
    assert_eq!((last.confirmed_position, host.events().purged), (1, 1));
    assert_eq!(
        (host.lost_after_store(), host.files().swept_rows_lost),
        (0, 1)
    );
    let expected = [
        format!("transect: the receiver refused file 2 of run {left}: on purpose"),
        format!("transect: a file of run {left} was deleted before it was confirmed: 1 rows lost"),
    ];
    assert_eq!(host.messages(), expected);
}

#[test]
fn the_roots_limit_costs_the_oldest_leftovers() {
    let scratch = Scratch::new();
    let left = leave_closed_files(&scratch, 3);
    let receiver = Receiver::new(confirm);
    let config = Config {
        root_disk_limit: 1_600_000,
        // Leftovers do not count here.
        run_disk_limit: 1_600_000,
        ..patient()
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    let run = host.establish();
    let id = run.id();
    run.end();
    assert_eq!(numbers(&receiver.requests()), [3]);
    assert_eq!(host.files().swept_rows_lost, 2);
    let lost = LogRecord::SweptFileLost {
        run_id: id,
        source_run_id: left,
        tables: vec!["ops.events".to_owned()],
        rows_lost: 1,
    };
    assert_eq!(host.confluence.host_log().take(), [lost.clone(), lost]);

    // The run's own limit does not touch them.
    leave_closed_files(&scratch, 2);
    let config = Config {
        root_disk_limit: u64::MAX,
        ..config
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    host.establish().end();
    assert_eq!(numbers(&receiver.requests()), [3, 1, 2]);
    assert_eq!(host.files().swept_rows_lost, 0);
}

// ------------------------------------------------------------- the end of a run ---

#[test]
fn the_end_stores_and_pushes_everything_that_was_written() {
    let scratch = Scratch::new();
    let receiver = Receiver::new(confirm);
    let host = Host::pushing_to(scratch.path(), patient(), &receiver);
    let run = host.establish();
    for _ in 0..500 {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    run.end();
    let counts = host.events();
    assert_eq!((counts.stored, counts.purged), (500, 500));
    let last = host.latest();
    assert_eq!((last.stored_position, last.confirmed_position), (500, 500));
    assert_eq!(receiver.requests().iter().map(rows_in).sum::<u64>(), 500);
    // A run whose end is asked before it has the lock makes no socket.
    assert_eq!(files(&scratch), Vec::<PathBuf>::new());
}

#[test]
fn a_run_without_a_final_push_leaves_its_files() {
    let scratch = Scratch::new();
    let receiver = Receiver::new(confirm);
    let mut host = Host::pushing_to(scratch.path(), patient(), &receiver);
    host.final_push = false;
    let run = host.establish();
    host.write_and_store();
    run.end();
    assert_eq!(receiver.requests().len(), 0);
    assert_eq!((files(&scratch).len(), rows_on_disk(&scratch)), (1, 1));
}

#[test]
fn no_push_begins_in_the_end_of_a_run_without_a_final_push() {
    let scratch = Scratch::new();
    let (permit, receiver) = held();
    let mut host = Host::pushing_to(scratch.path(), one_batch_a_file(), &receiver);
    host.final_push = false;
    let (go, gone) = mpsc::channel::<()>();
    let mut batches = 0;
    let run = host.establish_with(move |step| {
        batches += i32::from(matches!(step, Step::Store(_)));
        if batches == 3 {
            gone.recv().ok();
        }
        Ok(())
    });
    for _ in 0..2 {
        host.write_and_store();
    }
    eventually(|| receiver.requests().len() == 1);
    // Enough rows for two more stores after the end has begun.
    for _ in 0..6000 {
        assert_eq!(host.write(), WriteOutcome::Accepted);
    }
    let ending = thread::spawn(move || run.end());
    eventually(|| host.write() == WriteOutcome::DiscardedClosing);
    for _ in 0..5 {
        permit.send(()).unwrap();
    }
    drop(go);
    ending.join().unwrap();
    // The second file stays. The answer to the first may come too late to be read.
    assert_eq!(numbers(&receiver.requests()), [1]);
    let counts = host.events();
    assert_eq!(counts.stored, counts.accepted);
    assert!(counts.purged <= 1);
    assert!(files(&scratch).len() >= 2);
}

#[test]
fn a_receiver_that_never_answers_does_not_hold_up_the_end_and_the_next_run_pushes() {
    let scratch = Scratch::new();
    let (_permit, silent) = held();
    let limit = Duration::from_millis(2500);
    let config = Config {
        shutdown_timeout: limit,
        ..one_batch_a_file()
    };
    let host = Host::pushing_to(scratch.path(), config, &silent);
    let run = host.establish();
    host.write_and_store();
    eventually(|| silent.requests().len() == 1);
    host.write_and_store();
    let start = Instant::now();
    let id = run.id();
    run.end();
    let took = start.elapsed();
    let latest = limit + Duration::from_secs(1);
    assert!((limit / 2..latest).contains(&took), "{took:?}");
    let counts = host.events();
    assert_eq!((counts.stored, counts.purged), (2, 0));
    assert_eq!(counts.failed(FailureKind::Shutdown), 0);
    assert_eq!(files(&scratch).len(), 2);

    let receiver = Receiver::new(confirm);
    let next = Host::pushing_to(scratch.path(), patient(), &receiver);
    next.establish().end();
    let requests = receiver.requests();
    let pushed: Vec<_> = requests.iter().map(Request::file).collect();
    assert_eq!(pushed, [(id, 1), (id, 2)]);
    // What the silent one was sent is what a repeat brings.
    assert_eq!(requests[0].body, silent.requests()[0].body);
    assert_eq!(scratch.names(), LEFT);
    // An ended run's counters do not change.
    assert_eq!(host.events(), counts);
}

#[test]
fn a_refused_file_whose_delete_hangs_is_counted_before_the_end_returns() {
    let scratch = Scratch::new();
    let receiver = first([refuse]);
    let config = Config {
        shutdown_timeout: Duration::from_millis(200),
        ..one_batch_a_file()
    };
    let host = Host::pushing_to(scratch.path(), config, &receiver);
    let (go, gone) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel();
    let run = host.establish_with(move |step| {
        if step == Step::Delete {
            tell.send(()).unwrap();
            gone.recv().ok();
        }
        Ok(())
    });
    host.write_and_store();
    told.recv_timeout(LONG).unwrap();
    run.end();
    let last = host.events();
    assert_eq!((last.stored, host.lost_after_store()), (1, 1));
    assert_eq!(files(&scratch).len(), 1);
    // The delete goes through after all.
    drop(go);
    eventually(|| files(&scratch).is_empty());
    assert_eq!(host.events(), last);
}

#[test]
fn the_files_of_a_writer_that_died_are_pushed_by_the_next() {
    let scratch = Scratch::new();
    let (_permit, silent) = held();
    let host = Host::pushing_to(scratch.path(), one_batch_a_file(), &silent);
    let batches = Arc::new(Mutex::new(0));
    let run = host.establish_with(move |step| {
        if matches!(step, Step::Store(_)) {
            let mut batches = lock(&batches);
            *batches += 1;
            assert!(*batches < 3, "on purpose");
        }
        Ok(())
    });
    for _ in 0..2 {
        host.write_and_store();
    }
    eventually(|| files(&scratch).len() == 2);
    assert_eq!(host.write(), WriteOutcome::Accepted);
    eventually(|| host.status() == WriterStatus::Stopped);
    assert_eq!(host.write(), WriteOutcome::DiscardedWriterStopped);
    let start = Instant::now();
    run.end();
    assert!(start.elapsed() < Duration::from_secs(10));

    let receiver = Receiver::new(confirm);
    let next = Host::pushing_to(scratch.path(), patient(), &receiver);
    next.establish().end();
    let requests = receiver.requests();
    assert_eq!(numbers(&requests), [1, 2]);
    assert_eq!(requests.iter().map(rows_in).sum::<u64>(), 2);
}
