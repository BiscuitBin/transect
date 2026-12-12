use super::*;
use crate::{ProducerSettings, TableDefinition, checks::basic_file};
use std::{fs, path::PathBuf};

fn claimed_file() -> (PathBuf, Writer) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("recovery"));
    let writer = Writer::new(&settings, Config::default()).unwrap();
    (root, writer)
}

fn torn_wal(writer: &Writer) -> store::FileRows {
    let file = writer.claim.file(1);
    let store = basic_file(&file);
    let rows = store.inventory();
    store.close().unwrap();
    let source = writer.claim.file(2);
    let live = basic_file(&source);
    let wal = fs::read(source.with_added_extension("wal")).unwrap();
    fs::write(file.with_added_extension("wal"), &wal[..8]).unwrap();
    live.close().unwrap();
    rows
}

#[test]
fn swept_file_with_an_unreplayed_wal_counts_the_rows_really_present() {
    let (root, writer) = claimed_file();
    let rows = torn_wal(&writer);
    let file = writer.claim.file(1);
    let actual = store::inspect_file(&file).unwrap();
    assert_eq!(actual.tables, rows.tables);
    assert_eq!(actual.highest, 1);
    assert!(!file.with_added_extension("wal").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn own_file_with_an_unreplayed_wal_loses_its_stored_rows() {
    let (root, writer) = claimed_file();
    let rows = torn_wal(&writer);
    let file = writer.claim.file(1);
    let maintenance = Maintenance::new(Arc::clone(&writer.claim), false, true, Arc::default());
    let queue = Queue::new(
        &writer.config,
        writer.claim.id.clone(),
        false,
        Arc::new(crate::logging::Silent),
    );
    queue.open_table(&TableDefinition::time_series("ops", "events", vec![]));
    writer.publish(
        &Work {
            queue: &queue,
            maintenance: &maintenance,
        },
        1,
        rows,
        store::recover_file(&file),
    );
    let snapshot = queue.snapshot();
    let table = snapshot.table("ops", "events").unwrap();
    assert_eq!(table.failures.lost_after_store, 1);
    assert_eq!(snapshot.production.unwrap().unreadable_databases, 1);
    assert!(!file.exists());
    assert!(!file.with_added_extension("wal").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_inspection_finishing_after_shutdown_leaves_its_torn_wal_on_disk() {
    let (root, writer) = claimed_file();
    torn_wal(&writer);
    let own = Arc::new(Claim::create(&root).unwrap());
    let maintenance = Maintenance::new(Arc::clone(&own), true, false, Arc::default());
    let session = crate::session::Session::new(
        &writer.config,
        Arc::new(crate::logging::Silent),
        own.id.clone(),
        Some(Arc::clone(&maintenance)),
    );
    assert!(maintenance.register(Arc::clone(&writer.claim)));
    let path = writer.claim.file(1);
    let wal = path.with_added_extension("wal");
    let original = fs::read(&wal).unwrap();
    let result = store::inspect_with(&path, |log| {
        // The read-write open and CHECKPOINT finished with a torn log.
        // End the run before the inspector can unlink it.
        maintenance.writer_finished(own);
        let limit = crate::queue::Shutdown::new(Duration::from_secs(2));
        maintenance.close(&session, limit).unwrap();
        maintenance.remove_unreplayed_log(log)
    });
    assert!(result.is_err());
    assert_eq!(fs::read(wal).unwrap(), original);
    fs::remove_dir_all(root).unwrap();
}
