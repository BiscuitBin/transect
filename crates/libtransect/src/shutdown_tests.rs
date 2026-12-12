//! A blocked storage operation retains its exclusive claim until it returns.
use super::*;
use crate::{ProducerSettings, TableDefinition, queue::Shutdown};
use std::{
    fs::{self, File, TryLockError},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn wait_for_release(claim: &File) {
    let limit = Instant::now() + Duration::from_secs(2);
    loop {
        match claim.try_lock() {
            Ok(()) => return,
            Err(TryLockError::WouldBlock) if Instant::now() < limit => {
                thread::park_timeout(Duration::from_millis(1));
            }
            other => panic!("worker retained claim or claim IO failed: {other:?}"),
        }
    }
}

#[test]
fn end_times_out_but_the_worker_keeps_its_claim_until_it_stops() {
    let (entered, in_store) = mpsc::channel();
    let (unblock, release) = mpsc::channel();
    let config = Config {
        shutdown_timeout: Duration::from_millis(20),
        ..Config::default()
    };
    let c = Confluence::new(config).unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("deadline"));
    let table = c
        .declare(TableDefinition::time_series("ops", "tests", vec![]))
        .unwrap();
    let run = c.establish(&settings).unwrap();
    let claim = File::open(root.join(run.id()).join("claim")).unwrap();
    run.faults.inject(move || {
        entered.send(()).unwrap();
        release.recv_timeout(Duration::from_secs(2)).unwrap();
        Ok(())
    });
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    in_store.recv_timeout(Duration::from_secs(2)).unwrap();
    let (finished, ended) = mpsc::channel();
    let closer = thread::spawn(move || finished.send(run.end()).unwrap());
    assert!(matches!(
        ended.recv_timeout(Duration::from_secs(1)).unwrap(),
        Err(Error::ShutdownTimeout)
    ));
    closer.join().unwrap();
    assert!(matches!(claim.try_lock(), Err(TryLockError::WouldBlock)));
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::DiscardedNotEstablished
    );
    unblock.send(()).unwrap();
    wait_for_release(&claim);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn fake_reporter_records_write_for_discard_write_while_closing_and_discard_write_to_foreign_table()
{
    let c = Confluence::new(Config::default()).unwrap();
    let other = Confluence::new(Config::default()).unwrap();
    let t = other
        .declare(TableDefinition::time_series("jobs", "events", vec![]))
        .unwrap();
    let mut client = c.get_client();
    let run = c.establish_fake(None).unwrap();
    assert_eq!(
        client.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedForeignTable
    );
    let archive = run.fake_records().unwrap();
    run.session
        .queue
        .close(Shutdown::new(Duration::from_secs(2)));
    assert_eq!(
        client.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedClosing
    );
    client.close();
    assert_eq!(
        client.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedClientClosed
    );
    run.end().unwrap();
    assert_eq!(
        client.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedClientClosed
    );
    let diag = c.diagnostics();
    assert_eq!(
        (
            diag.discards.discarded_foreign_table,
            diag.discards.discarded_closing,
            diag.discards.discarded_client_closed
        ),
        (1, 1, 2)
    );
    let records = archive.snapshot();
    assert_eq!(records.len(), 3);
    assert_eq!(records[1].outcome, WriteOutcome::DiscardedClosing);
    assert!(
        records
            .iter()
            .all(|r| r.attribution.is_none() && r.tenant.is_empty() && !r.tenant_dropped)
    );
}

#[test]
fn inherited_confluences_stay_inert_without_acquiring_parent_locks() {
    let mut c = Confluence::new(Config::default()).unwrap();
    let run = c.establish_fake(None).unwrap();
    Arc::get_mut(&mut c.0).unwrap().origin = 0;
    let parent_state = lock(&c.0.registry);
    assert!(c.diagnostics().run.is_none());
    assert!(matches!(c.establish_fake(None), Err(Error::Inherited)));
    let p = Production::new("unused", "http://unused", ProducerSettings::new("child"));
    assert!(matches!(c.establish(&p), Err(Error::Inherited)));
    let t = Confluence::new(Config::default())
        .unwrap()
        .declare(TableDefinition::time_series("a", "b", vec![]))
        .unwrap();
    let mut h = c.get_client();
    assert_eq!(
        h.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedNotEstablished
    );
    h.close();
    assert_eq!(
        h.write(&t, BTreeMap::new()),
        WriteOutcome::DiscardedClientClosed
    );
    assert_eq!(c.diagnostics().discards.discarded_not_established, 1);
    assert_eq!(c.diagnostics().discards.discarded_client_closed, 1);
    drop(parent_state);
    run.end().unwrap();
}

#[test]
fn no_production_run_in_a_forked_child_but_new_confluence_can_establish_fake() {
    // Exercise the binding callback in its own process so the process-wide mark
    // cannot affect tests using a shared Rust test binary.
    const PROBE: &str = "TRANSECT_CORE_FORK_CALLBACK_TEST";
    if std::env::var_os(PROBE).is_some() {
        after_fork_in_child();
        let child = Confluence::new(Config::default()).unwrap();
        let settings = Production::new("unused", "http://unused", ProducerSettings::new("child"));
        assert!(matches!(child.establish(&settings), Err(Error::Inherited)));
        child.establish_fake(None).unwrap().end().unwrap();
        return;
    }
    let output=std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact","client::shutdown_tests::no_production_run_in_a_forked_child_but_new_confluence_can_establish_fake"])
        .env(PROBE,"1").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[test]
fn fork_copies_confluence_with_fresh_discard_counters_on_each_fork() {
    let counters = Discards::default();
    counters
        .in_process(10)
        .count(WriteOutcome::DiscardedNotEstablished);
    counters
        .in_process(10)
        .count(WriteOutcome::DiscardedClientClosed);
    assert_eq!(
        counters.in_process(10).snapshot().discarded_not_established,
        1
    );
    assert_eq!(
        counters.in_process(11).snapshot(),
        DiscardCounters::default()
    );
    counters
        .in_process(11)
        .count(WriteOutcome::DiscardedClientClosed);
    assert_eq!(
        counters.in_process(12).snapshot(),
        DiscardCounters::default()
    );
}

#[test]
fn detached_store_does_not_keep_a_host_process_alive() {
    const PROBE: &str = "TRANSECT_TEST_DETACHED_STORE_ROOT";
    if let Some(root) = std::env::var_os(PROBE) {
        let c = Confluence::new(Config {
            shutdown_timeout: Duration::from_millis(10),
            ..Config::default()
        })
        .unwrap();
        let table = c
            .declare(TableDefinition::time_series("jobs", "ticks", vec![]))
            .unwrap();
        let run = c
            .establish(&Production::new(
                root,
                "http://localhost",
                ProducerSettings::new("detach"),
            ))
            .unwrap();
        let (entered, blocked) = mpsc::channel();
        run.faults.inject(move || {
            entered.send(()).unwrap();
            loop {
                thread::park();
            }
        });
        assert_eq!(
            c.get_client().write(&table, BTreeMap::new()),
            WriteOutcome::Accepted
        );
        blocked.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(run.end(), Err(Error::ShutdownTimeout)));
        return;
    }
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "client::shutdown_tests::detached_store_does_not_keep_a_host_process_alive",
        ])
        .env(PROBE, &root)
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= end {
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        thread::park_timeout(Duration::from_millis(1));
    };
    assert!(
        status.success() && root.read_dir().unwrap().count() > 0,
        "{status}"
    );
    fs::remove_dir_all(root).unwrap();
}
