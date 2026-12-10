use super::*;
use crate::{Config, TableDefinition, logging::Silent};
use std::{fs, sync::Arc};

fn fixture() -> (Claim, Queue) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let claim = Claim::create(&root).unwrap();
    let queue = Queue::new(
        &Config::default(),
        claim.id.clone(),
        false,
        Arc::new(Silent),
    );
    queue.open_table(&TableDefinition::time_series("jobs", "first", vec![]));
    (claim, queue)
}

fn rows(n: u64, highest: i64) -> FileRows {
    FileRows {
        tables: BTreeMap::from([(("jobs".to_owned(), "first".to_owned()), n)]),
        highest,
    }
}

#[test]
fn oldest_file_blocks_later_push_until_confirmed_or_refused() {
    let (claim, queue) = fixture();
    let ctx = FileContext {
        claim: &claim,
        queue: &queue,
        swept: false,
    };
    let mut files = Files::default();
    files.open(1);
    files.seal(2, rows(3, 9));
    assert_eq!(files.ready(), None);
    files.seal(1, rows(2, 4));
    assert!(files.begin(2).is_none());
    assert!(files.begin(1).is_some());
    assert_eq!(files.ready(), None);
    files.failed(1);
    assert_eq!(files.ready(), Some(1));
    assert!(files.begin(1).is_some());
    files.answered(1, Answer::Confirmed, &ctx);
    assert_eq!(files.ready(), Some(2));
    assert_eq!(queue.snapshot().confirmed_position, 4);
    assert_eq!(queue.snapshot().table("jobs", "first").unwrap().purged, 0);
    assert!(files.begin(2).is_some());
    files.answered(2, Answer::Refused("schema drift".into()), &ctx);
    assert!(files.delete_finished(&ctx));
    assert!(files.empty());
    let snapshot = queue.snapshot();
    let counts = snapshot.table("jobs", "first").unwrap();
    assert_eq!((counts.purged, counts.failures.lost_after_store), (2, 3));
    fs::remove_dir_all(claim.path.parent().unwrap()).unwrap();
}

#[test]
fn mark_closed_file_unreadable_counts_once_and_passes_over_failed_delete() {
    let (claim, queue) = fixture();
    let ctx = FileContext {
        claim: &claim,
        queue: &queue,
        swept: false,
    };
    let mut files = Files::default();
    fs::create_dir(claim.file(1)).unwrap(); // Unlinking a directory as a file fails.
    files.seal(1, rows(2, 2));
    files.seal(2, rows(3, 5));
    files.seal(3, rows(1, 6));
    let reason = io::Error::other("damaged");
    files.unreadable(1, &reason, &ctx);
    files.unreadable(1, &reason, &ctx);
    assert!(files.begin(2).is_some());
    assert!(files.evict(&ctx)); // 1 cannot be deleted, 2 is busy, so 3 goes.
    assert!(!files.evict(&ctx));
    assert_eq!(queue.snapshot().production.unwrap().unreadable_databases, 1);
    assert_eq!(
        queue
            .snapshot()
            .table("jobs", "first")
            .unwrap()
            .failures
            .lost_after_store,
        3
    );
    files.answered(2, Answer::Confirmed, &ctx);
    assert!(files.delete_finished(&ctx));
    assert!(!files.pending());
    assert!(!files.empty());
    fs::remove_dir(claim.file(1)).unwrap();
    files.retry_deletes();
    assert!(files.pending());
    assert!(files.delete_finished(&ctx));
    assert!(files.empty());
    assert_eq!(
        queue
            .snapshot()
            .table("jobs", "first")
            .unwrap()
            .failures
            .lost_after_store,
        3
    );
    fs::remove_dir_all(claim.path.parent().unwrap()).unwrap();
}

#[test]
fn swept_rows_are_counted_only_when_refused_or_at_root_limit() {
    let (claim, queue) = fixture();
    let ctx = FileContext {
        claim: &claim,
        queue: &queue,
        swept: true,
    };
    let mut files = Files::default();
    files.seal(1, rows(2, 2));
    files.seal(2, rows(5, 7));
    files.seal(3, rows(1, 8));
    assert!(files.begin(1).is_some());
    files.answered(1, Answer::Confirmed, &ctx);
    assert_eq!(queue.snapshot().confirmed_position, 0);
    assert!(files.begin(2).is_some());
    files.answered(2, Answer::Refused("refused".into()), &ctx);
    fs::create_dir(claim.file(2)).unwrap();
    assert!(files.delete_finished(&ctx));
    assert_eq!(queue.snapshot().production.unwrap().swept_rows_lost, 0);
    assert!(files.evict(&ctx));
    assert_eq!(queue.snapshot().production.unwrap().swept_rows_lost, 1);
    fs::remove_dir(claim.file(2)).unwrap();
    files.retry_deletes();
    assert!(files.delete_finished(&ctx));
    assert_eq!(queue.snapshot().production.unwrap().swept_rows_lost, 6);
    assert_eq!(
        queue
            .snapshot()
            .table("jobs", "first")
            .unwrap()
            .failures
            .lost_after_store,
        0
    );
    fs::remove_dir_all(claim.path.parent().unwrap()).unwrap();
}
