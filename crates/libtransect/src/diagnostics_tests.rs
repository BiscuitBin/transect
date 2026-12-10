use super::*;
use crate::{Config, Confluence, LogRecord, LogSink, TableDefinition, TenantScope, WriteOutcome};
use std::sync::{Arc, Mutex};

fn table(name: &str) -> TableDefinition {
    TableDefinition::time_series("jobs", name, Vec::new())
}

#[test]
fn open_counters_for_late_table_preserves_earlier_counts() {
    let mut stats = RunStats::new("a".into(), None);
    let early = table("early");
    stats.open_table(&early);
    assert!(stats.accepted(&early, true, false).is_none());
    stats.open_table(&table("late"));
    stats.open_table(&early);
    assert_eq!(
        stats.snapshot.table("jobs", "early").unwrap().unattributed,
        1
    );
    assert_eq!(
        stats.snapshot.table("jobs", "late"),
        Some(&TableCounters::default())
    );
    assert!(stats.snapshot.production.is_none());
    assert!(stats.snapshot.table("jobs", "unknown").is_none());
}

fn assert_eviction_onset(onset: &LogRecord) {
    assert_eq!(onset.event, "transect.loss.onset");
    assert_eq!(onset.level, crate::LogLevel::Warning);
    assert_eq!(onset.fields["kind"], "evicted");
    assert_eq!(onset.fields["phase"], "onset");
    assert_eq!(onset.fields["count"], 1);
    assert_eq!(onset.fields["namespace"], "jobs");
    assert_eq!(onset.fields["name"], "first");
}

#[test]
fn open_failure_episode_log_onset_count_into_episode_and_log_total() {
    let mut stats = RunStats::new("id".into(), Some(100));
    let first = table("first");
    let second = table("second");
    let onset = stats.failure(&first, FailureKind::Evicted, 4).unwrap();
    assert_eviction_onset(&onset);
    assert!(stats.failure(&first, FailureKind::Evicted, 2).is_none());
    assert!(stats.failure(&second, FailureKind::Evicted, 1).is_some());
    assert!(stats.accepted(&first, true, true).is_some());
    assert!(stats.accepted(&first, false, true).is_none());
    let totals = stats.finish();
    assert_eq!(totals.len(), 3);
    for log in totals {
        assert_eq!(log.level, crate::LogLevel::Warning);
        assert_eq!(log.event, "transect.loss.total");
        assert_eq!(log.fields["phase"], "total");
        let expected = match (log.fields["name"].as_str(), log.fields["kind"].as_str()) {
            (Some("first"), Some("tenant_dropped")) => 2,
            (Some("first"), Some("evicted")) => 6,
            (Some("second"), Some("evicted")) => 1,
            other => panic!("unexpected episode {other:?}"),
        };
        assert_eq!(log.fields["count"], expected);
    }
    assert!(stats.finish().is_empty());
}

#[test]
fn failures_and_confirmations_update_their_own_run() {
    let mut stats = RunStats::new("one".into(), Some(100));
    assert_eq!(
        stats.snapshot.production.as_ref().unwrap().writer_status,
        WriterStatus::Running
    );
    let failed = stats.push_failed().unwrap();
    assert_eq!(failed.fields["count"], 1);
    assert_eq!(failed.fields["phase"], "onset");
    assert!(stats.push_failed().is_none());
    assert_eq!(
        stats.snapshot.production.as_ref().unwrap().push_status,
        PushStatus::Failing
    );
    stats.refused();
    assert_eq!(
        stats.snapshot.production.as_ref().unwrap().push_status,
        PushStatus::Ok
    );
    assert_eq!(
        stats.snapshot.production.as_ref().unwrap().last_push_at,
        None
    );
    stats.confirmed(8, 444);
    stats.confirmed(7, 445);
    assert_eq!(stats.snapshot.confirmed_position, 8);
    assert_eq!(
        stats.snapshot.production.as_ref().unwrap().last_push_at,
        Some(445)
    );
    let totals = stats.finish();
    assert_eq!(totals.len(), 1);
    assert_eq!(totals[0].event, "transect.push.failed");
    assert_eq!(totals[0].fields["count"], 2);
    assert_eq!(totals[0].fields["phase"], "total");
}

#[test]
fn failed_delete_warning_is_one_onset_and_a_total_per_run() {
    let mut stats = RunStats::new("one".into(), Some(100));
    let onset = stats.delete_failed().unwrap();
    assert_eq!(onset.event, "transect.delete.failed");
    assert_eq!(onset.fields["phase"], "onset");
    assert_eq!(onset.fields["count"], 1);
    assert!(stats.delete_failed().is_none());
    let totals = stats.finish();
    assert_eq!(totals.len(), 1);
    assert_eq!(totals[0].event, "transect.delete.failed");
    assert_eq!(totals[0].fields["count"], 2);
    assert_eq!(totals[0].fields["phase"], "total");
    let next = RunStats::new("two".into(), Some(100));
    assert_eq!(next.snapshot.confirmed_position, 0);
    assert_eq!(next.snapshot.production.unwrap().push_failures, 0);
}

#[test]
fn deleting_live_slots_counts_physical_rows_in_their_own_table() {
    let mut stats = RunStats::new("a".into(), Some(100));
    let first = table("first");
    let second = table("second");
    stats.open_table(&first);
    stats.open_table(&second);
    let first_key = (first.namespace.clone(), first.name.clone());
    let second_key = (second.namespace.clone(), second.name.clone());
    assert!(stats.deleted_rows(&first_key, 2, false).is_none());
    assert!(stats.deleted_rows(&second_key, 0, true).is_none());
    let log = stats.deleted_rows(&second_key, 4, true).unwrap();
    assert_eq!(log.fields["kind"], "after_store");
    assert_eq!(log.fields["count"], 1);
    assert!(stats.deleted_rows(&second_key, 3, true).is_none());
    assert!(
        stats
            .deleted_rows(&("other".into(), "absent".into()), 7, true)
            .is_none()
    );
    let first_counts = stats.snapshot.table("jobs", "first").unwrap();
    let second_counts = stats.snapshot.table("jobs", "second").unwrap();
    assert_eq!(first_counts.purged, 2);
    assert_eq!(first_counts.failures.lost_after_store, 0);
    assert_eq!(second_counts.purged, 0);
    assert_eq!(second_counts.failures.lost_after_store, 7);
    assert_eq!(stats.finish().pop().unwrap().fields["count"], 7);
}

#[test]
fn report_episodes_at_end_uses_each_named_counter_and_log_kind() {
    let mut run = RunStats::new("r".into(), Some(10));
    let declared = table("jobs");
    let kinds = [
        (FailureKind::QueueFull, "queue_full"),
        (FailureKind::Oversize, "oversize"),
        (FailureKind::Invalid, "invalid"),
        (FailureKind::StoreFailed, "store_failed"),
        (FailureKind::Shutdown, "shutdown"),
        (FailureKind::Evicted, "evicted"),
        (FailureKind::WriterStopped, "writer_stopped"),
        (FailureKind::AfterStore, "after_store"),
        (FailureKind::TenantDropped, "tenant_dropped"),
    ];
    let mut expected = BTreeMap::new();
    for (count, (kind, name)) in (1_u64..).zip(kinds) {
        let onset = run.failure(&declared, kind, count).unwrap();
        assert_eq!(onset.fields["kind"], name);
        assert_eq!(onset.fields["count"], 1);
        expected.insert(name.to_owned(), count);
    }
    let counters = run.snapshot.table("jobs", "jobs").unwrap();
    assert_eq!(
        counters.failures,
        FailureCounts {
            rejected_queue_full: 1,
            rejected_oversize: 2,
            rejected_invalid: 3,
            lost_store_failed: 4,
            lost_shutdown: 5,
            lost_evicted: 6,
            discarded_writer_stopped: 7,
            lost_after_store: 8,
            tenant_dropped: 9,
        }
    );
    let totals = run
        .finish()
        .into_iter()
        .map(|record| {
            assert_eq!(record.event, "transect.loss.total");
            (
                record.fields["kind"].as_str().unwrap().to_owned(),
                record.fields["count"].as_u64().unwrap(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(totals, expected);
}

#[derive(Default)]
struct Capture(Mutex<Vec<LogRecord>>);
impl LogSink for Capture {
    fn record(&self, record: LogRecord) {
        self.0.lock().unwrap().push(record);
    }
}

#[test]
fn only_named_failures_are_logged_and_confluence_discards_survive_establish() {
    let capture = Arc::new(Capture::default());
    let confluence = Confluence::with_sink(Config::default(), capture.clone()).unwrap();
    let mut declared = table("quiet");
    declared.tenant_scope = TenantScope::TenantScoped;
    declared.tenant_levels = vec!["org".into()];
    let local = confluence.declare(declared).unwrap();
    let foreign = Confluence::new(Config::default())
        .unwrap()
        .declare(table("quiet"))
        .unwrap();
    let mut handle = confluence.get_client();
    assert_eq!(
        handle.write(&local, BTreeMap::new()),
        WriteOutcome::DiscardedNotEstablished
    );
    let run = confluence.establish_fake(None).unwrap();
    assert_eq!(
        handle.write(&local, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    assert_eq!(
        handle.write(&foreign, BTreeMap::new()),
        WriteOutcome::DiscardedForeignTable
    );
    handle.close();
    assert_eq!(
        handle.write(&local, BTreeMap::new()),
        WriteOutcome::DiscardedClientClosed
    );
    run.end().unwrap();
    let finished = confluence.diagnostics();
    let prior = finished
        .run
        .as_ref()
        .unwrap()
        .table("jobs", "quiet")
        .unwrap();
    assert_eq!((prior.accepted, prior.unattributed), (1, 1));
    let next = confluence.establish_fake(None).unwrap();
    let latest = confluence.diagnostics();
    assert_eq!(
        latest.run.unwrap().table("jobs", "quiet").unwrap(),
        &TableCounters::default()
    );
    assert_eq!(latest.discards, finished.discards);
    assert_eq!(
        latest.discards,
        DiscardCounters {
            discarded_not_established: 1,
            discarded_foreign_table: 1,
            discarded_client_closed: 1,
            discarded_closing: 0,
        }
    );
    next.end().unwrap();
    assert_eq!(capture.0.lock().unwrap().len(), 0);
}
