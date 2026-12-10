use super::*;
use crate::{Config, ProducerSettings, Production, TableDefinition, logging::Silent};
use std::{fs, sync::Arc, time::Duration};

fn fixture() -> (Writer, Queue, FileRows) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("files"));
    let writer = Writer::new(&settings, Config::default()).unwrap();
    let queue = Queue::new(
        &Config::default(),
        writer.claim.id.clone(),
        false,
        Arc::new(Silent),
    );
    let rows = FileRows {
        tables: BTreeMap::from([
            (("jobs".to_owned(), "first".to_owned()), 1),
            (("jobs".to_owned(), "second".to_owned()), 2),
        ]),
        highest: 5,
    };
    for (ns, t) in rows.tables.keys() {
        queue.open_table(&TableDefinition::time_series(ns, t, vec![]));
    }
    (writer, queue, rows)
}

#[test]
fn purge_file_row_and_lose_stored_row_charge_only_retained_values() {
    for answer in [Answer::Confirmed, Answer::Refused("schema drift".into())] {
        let (writer, queue, rows) = fixture();
        let refused = matches!(answer, Answer::Refused(_));
        writer.account_deleted(&queue, &rows, Some(answer));
        let snapshot = queue.snapshot();
        for (name, n) in [("first", 1), ("second", 2)] {
            let counts = snapshot.table("jobs", name).unwrap();
            assert_eq!(counts.purged, if refused { 0 } else { n });
            assert_eq!(
                counts.failures.lost_after_store,
                if refused { n } else { 0 }
            );
        }
        fs::remove_dir_all(writer.claim.path.parent().unwrap()).unwrap();
    }
}

#[test]
fn mark_closed_file_unreadable_and_fail_delete_file() {
    let (writer, queue, rows) = fixture();
    let file = writer.claim.path.join("00000001.duckdb");
    fs::create_dir(&file).unwrap(); // Cannot be opened as a database or unlinked as a file.
    let result = writer.hand_over(&queue, &file, Shutdown::new(Duration::from_secs(2)), &rows);
    assert_eq!(result, FileState::Closed);
    assert!(file.exists());
    let snapshot = queue.snapshot();
    assert_eq!(
        snapshot.production.as_ref().unwrap().unreadable_databases,
        1
    );
    assert_eq!(
        snapshot
            .table("jobs", "second")
            .unwrap()
            .failures
            .lost_after_store,
        2
    );
    fs::remove_dir_all(writer.claim.path.parent().unwrap()).unwrap();
}
