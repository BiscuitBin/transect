use super::*;
use crate::{
    Column, ColumnType, HostLog, LogPhase, TableDefinition,
    counts::RunCounts,
    support::{OTHER, RUN, Scratch, in_time, producer, row, table_of},
};

fn name(run_id: Uuid, number: u64) -> FileName {
    FileName { run_id, number }
}

fn events(run_id: Uuid) -> Arc<TableCounts> {
    let columns = vec![Column::new("n", ColumnType::Integer, false)];
    table_of(
        run_id,
        &TableDefinition::time_series("ops", "events", columns),
    )
}

#[test]
fn a_name_reads_back_and_any_other_file_is_left_alone() {
    let long = 123_456_789;
    for (name, text) in [
        (name(RUN, 1), format!("{RUN}.00000001.duckdb")),
        (name(OTHER, long), format!("{OTHER}.123456789.duckdb")),
    ] {
        assert_eq!(name.to_string(), text);
        assert_eq!(FileName::parse(&text), Some(name));
    }
    for other in [
        "writer.lock".to_owned(),
        "mine.duckdb".to_owned(),
        format!("{RUN}.1.duckdb"),
        format!("{RUN}.+0000001.duckdb"),
        format!("{RUN}.00000001.duckdb.wal"),
        format!("{}.00000001.duckdb", RUN.simple()),
    ] {
        assert_eq!(FileName::parse(&other), None, "{other}");
    }
}

#[test]
fn the_files_of_earlier_writers_come_before_this_writers_own() {
    // This writer's run was established before that of the writer it follows.
    let mut files = Files::new(OTHER);
    let state = WriterState::new(Arc::clone(&events(OTHER).run));
    let closed = |size| {
        Settled::Closed(ClosedFile {
            size,
            rows: RowCounts::new(),
        })
    };
    let own = [files.next(), files.next()];
    for (file, size) in own.into_iter().zip([1, 2]) {
        files.take_in(file, closed(size), &state);
    }
    for number in [10, 9] {
        files.take_in(DataFile::new(name(RUN, number)), closed(100), &state);
    }
    assert_eq!(files.own_size(), 3);
    let order: Vec<_> = std::iter::from_fn(|| {
        let next = files.begin_push();
        files.end_push();
        next
    })
    .collect();
    let expected = [name(RUN, 9), name(RUN, 10), name(OTHER, 1), name(OTHER, 2)];
    assert_eq!(order, expected);
}

/// Stores one batch in a new file, as the consumer does.
fn stored(root: &Root, files: &mut Files, rows: &[Row]) -> DataFile {
    let mut file = files.next();
    if file.store(root, rows).is_ok() {
        file.record(rows, Duration::MAX);
        // No age that this clock can hold.
        assert_eq!(file.due, None);
    }
    file
}

#[test]
fn the_lock_outlives_the_open_file_however_that_goes() {
    let scratch = Scratch::new();
    let next = Root::prepare(scratch.path()).unwrap();
    let root = Root::prepare(scratch.path()).unwrap();
    assert!(root.try_lock());
    let table = events(RUN);
    let rows = [1, 2].map(|position| row(&table, position, &[], vec![None]));
    let file = stored(&root, &mut Files::new(RUN), &rows);
    let log = file.name.path(&root).with_added_extension("wal");
    assert!(log.exists());
    drop(root);
    assert!(!next.try_lock());
    // Whoever gets the lock finds the file closed, and its log gone.
    let waiting = std::thread::spawn(move || {
        while !next.try_lock() {}
        log.exists()
    });
    drop(file);
    assert!(!in_time(|| waiting.join().unwrap()));
}

#[test]
fn the_age_of_a_file_runs_from_its_first_rows_and_is_spread() {
    let scratch = Scratch::new();
    let root = Root::prepare(scratch.path()).unwrap();
    let table = events(RUN);
    let age = Duration::from_secs(1000);
    let mut dues = Vec::new();
    for _ in 0..100 {
        let mut file = Files::new(RUN).next();
        let before = Instant::now();
        file.record(&[], age);
        let due = file.due.unwrap();
        assert!((before + age * 4 / 5..=Instant::now() + age * 6 / 5).contains(&due));
        dues.push(due - before);
        // A later batch changes nothing, whatever it draws.
        file.record(&[], age);
        assert_eq!(file.due, Some(due));
    }
    // One draw in five or so is this far out on each side.
    assert!(dues.iter().any(|due| *due < age * 9 / 10));
    assert!(dues.iter().any(|due| *due > age * 11 / 10));

    // A store that cannot be made is due at once.
    let mut files = Files::new(RUN);
    let mut file = files.next();
    fs::create_dir(file.name.path(&root)).unwrap();
    let failed = file.store(&root, &[row(&table, 1, &[], vec![None])]);
    assert!(failed.is_err());
    assert!(file.due.is_some_and(|due| due <= Instant::now()));
}

#[test]
fn a_file_counts_the_rows_that_were_stored_in_it() {
    let own = events(RUN);
    let key = vec![Column::new("key", ColumnType::Text, true)];
    let definition = TableDefinition::keyed_state("ops", "settings", key, vec![]);
    let [keyed, other] = [RUN, OTHER].map(|run_id| table_of(run_id, &definition));
    let rows = |of: &[(&Arc<TableCounts>, u64)]| -> Vec<_> {
        let rows = of.iter();
        rows.map(|(table, position)| row(table, *position, &[], vec![None]))
            .collect()
    };
    let mut file = Files::new(RUN).next();
    // One slot has one row in the file, and each row that was stored in it counts.
    file.record(
        &rows(&[(&own, 1), (&own, 4), (&other, 7), (&keyed, 2), (&keyed, 3)]),
        Duration::MAX,
    );
    file.record(&rows(&[(&other, 6), (&own, 5)]), Duration::MAX);
    let key = |run_id, name: &str| (run_id, "ops".to_owned(), name.to_owned());
    let expected = [
        (key(RUN, "events"), 3),
        (key(RUN, "settings"), 2),
        (key(OTHER, "settings"), 2),
    ];
    assert_eq!(file.rows, expected.into());
    assert_eq!(file.highest_positions, [(RUN, 5), (OTHER, 7)].into());
    let stored = [&own, &keyed, &other].map(|table| table.snapshot().stored);
    assert_eq!(stored, [3, 2, 2]);
}

#[test]
fn a_file_is_due_once_it_holds_much_in_large_rows() {
    let table = events(RUN);
    let rows = |size: usize, count: usize| -> Vec<_> {
        let mut rows: Vec<_> = (1..)
            .take(count)
            .map(|position| row(&table, position, &[], vec![None]))
            .collect();
        for row in &mut rows {
            row.size = size;
        }
        rows
    };
    let mib = 1024 * 1024;
    let mut file = Files::new(RUN).next();
    // A checkpoint copes with any number of small ones.
    file.record(&rows(8 * 1024, 20_000), Duration::MAX);
    file.record(&rows(mib, 63), Duration::MAX);
    assert_eq!(file.due, None);
    file.record(&rows(mib, 1), Duration::MAX);
    assert!(file.due.is_some_and(|due| due <= Instant::now()));
}

#[test]
fn a_file_that_cannot_be_looked_at_now_is_kept() {
    let scratch = Scratch::new();
    let root = Root::prepare(scratch.path()).unwrap();
    let log = HostLog::new();
    let run = RunCounts::new(producer(RUN), Some(log.clone()));
    let state = WriterState::new(Arc::new(run));
    let mut files = Files::new(RUN);
    let mut left = DataFile::new(name(OTHER, 1));
    let path = left.name.path(&root);
    // A link to itself: the system refuses to follow it, which proves nothing of a file.
    std::os::unix::fs::symlink(&path, &path).unwrap();
    let settled = left.settle(&root, &state);
    assert!(matches!(settled, Settled::Kept), "{settled:?}");
    files.take_in(left, settled, &state);
    assert!(path.is_symlink());
    assert_eq!(state.files().unreadable_databases, 0);
    assert_eq!(log.take(), []);
    assert_eq!(files.take_unsettled().len(), 1);
}

#[test]
fn a_file_that_holds_no_row_is_deleted_and_costs_nothing() {
    let scratch = Scratch::new();
    let root = Root::prepare(scratch.path()).unwrap();
    let mut files = Files::new(RUN);
    let table = events(RUN);
    let state = WriterState::new(Arc::clone(&table.run));
    // One value too many: the file is made, and its only batch is rolled back.
    let mut file = stored(&root, &mut files, &[row(&table, 1, &[], vec![None, None])]);
    assert_eq!(scratch.names().len(), 3, "{:?}", scratch.names());
    let settled = file.settle(&root, &state);
    assert!(matches!(settled, Settled::Gone), "{settled:?}");
    assert_eq!(scratch.names(), ["writer.lock"]);
}

#[test]
fn the_rows_of_an_own_file_that_goes_are_counted_once_and_before_its_delete() {
    let scratch = Scratch::new();
    let mut root = Root::prepare(scratch.path()).unwrap();
    let mut files = Files::new(RUN);
    let state = Arc::new(WriterState::new(Arc::clone(&events(RUN).run)));
    let table = events(OTHER);
    let counted = {
        let (state, table) = (Arc::clone(&state), Arc::clone(&table));
        move || {
            let lost = table.snapshot().failed(FailureKind::AfterStore);
            (lost, state.files().unreadable_databases)
        }
    };
    // What is counted when a delete begins, which may never end.
    let (tell, told) = std::sync::mpsc::channel();
    let count = counted.clone();
    root.faults = Faults::new(move |step| {
        if step == Step::Delete {
            tell.send(count()).unwrap();
        }
        Ok(())
    });
    let rows = [1, 2].map(|position| row(&table, position, &[], vec![None]));
    let remains = |file: &mut DataFile| {
        // The store goes without a close, and something else happens to its file.
        file.store = None;
        root.folder.join(file.name.to_string())
    };

    let mut damaged = stored(&root, &mut files, &rows);
    let path = remains(&mut damaged);
    fs::write(&path, vec![7; 20_000]).unwrap();
    // A file where only a folder can be deleted.
    let obstacle = path.with_added_extension("tmp");
    fs::write(&obstacle, "").unwrap();
    let settled = damaged.settle(&root, &state);
    assert!(matches!(settled, Settled::Undeleted), "{settled:?}");
    assert_eq!(told.try_recv(), Ok((2, 1)));
    fs::remove_file(obstacle).unwrap();
    let settled = damaged.settle(&root, &state);
    assert!(matches!(settled, Settled::Gone), "{settled:?}");
    files.take_in(damaged, settled, &state);
    assert_eq!((told.try_recv(), counted()), (Ok((2, 1)), (2, 1)));

    let mut missing = stored(&root, &mut files, &rows);
    delete(&remains(&mut missing)).unwrap();
    let settled = missing.settle(&root, &state);
    assert!(matches!(settled, Settled::Gone), "{settled:?}");
    files.take_in(missing, settled, &state);
    assert_eq!((told.try_recv(), counted()), (Ok((4, 1)), (4, 1)));
    assert_eq!(scratch.names(), ["writer.lock"]);
}

#[test]
fn a_file_that_cannot_be_settled_is_tried_again_with_the_next() {
    let scratch = Scratch::new();
    let root = Root::prepare(scratch.path()).unwrap();
    let mut files = Files::new(RUN);
    let table = events(RUN);
    let state = WriterState::new(Arc::clone(&table.run));
    let mut file = stored(&root, &mut files, &[row(&table, 1, &[], vec![None])]);
    file.store = None;
    let size = file.size;
    files.take_in(file, Settled::Kept, &state);
    assert_eq!(files.own_size(), size);
    assert!(files.all_pushed());

    // A folder in the place of a file has no rows, and is not deleted as one.
    let next = files.next();
    let path = root.folder.join(next.name.to_string());
    fs::create_dir(&path).unwrap();
    for undeleted in 1..=2 {
        let mut retried = files.take_unsettled();
        if undeleted == 1 {
            retried.push(DataFile::new(next.name));
        }
        for mut file in retried {
            let settled = file.settle(&root, &state);
            files.take_in(file, settled, &state);
        }
        // The first file is closed now, and only the folder is left.
        assert!(!files.all_pushed());
        let total = LogRecord::FailedDelete {
            run_id: RUN,
            phase: LogPhase::Total,
            count: undeleted,
        };
        assert_eq!(state.totals().collect::<Vec<_>>(), [total]);
    }
    assert!(path.exists());
    assert_eq!(files.take_unsettled().len(), 1);
    assert_eq!(table.snapshot().failed(FailureKind::AfterStore), 0);
}

#[test]
fn a_lost_row_counts_for_its_own_run_until_that_has_ended() {
    let scratch = Scratch::new();
    let root = Root::prepare(scratch.path()).unwrap();
    let log = HostLog::new();
    let writer = Arc::new(RunCounts::new(producer(RUN), Some(log.clone())));
    let state = WriterState::new(writer);
    let mut files = Files::new(RUN);
    let [here, gone] = [RUN, OTHER].map(events);
    let rows = [
        row(&here, 3, &[], vec![None]),
        row(&gone, 1, &[], vec![None]),
        row(&gone, 2, &[], vec![None]),
    ];
    let mut file = stored(&root, &mut files, &rows);
    assert!(matches!(file.settle(&root, &state), Settled::Closed(_)));
    gone.run.end();
    file.refuse("why".to_owned(), &state);
    // They count from now on, and not once more when the file is gone.
    let lost = |table: &TableCounts| table.snapshot().failed(FailureKind::AfterStore);
    assert_eq!((lost(&here), state.files().swept_rows_lost), (1, 2));
    assert!(matches!(file.settle(&root, &state), Settled::Gone));
    files.take_in(file, Settled::Gone, &state);
    assert_eq!(scratch.names(), ["writer.lock"]);

    assert_eq!((lost(&here), lost(&gone)), (1, 0));
    assert_eq!(state.files().swept_rows_lost, 2);
    let refused = LogRecord::RefusedFile {
        run_id: RUN,
        source_run_id: RUN,
        file_number: 1,
        reason: "why".to_owned(),
    };
    let swept = LogRecord::SweptFileLost {
        run_id: RUN,
        source_run_id: RUN,
        tables: vec!["ops.events".to_owned()],
        rows_lost: 2,
    };
    assert_eq!(log.take(), [refused, swept]);
}

/// This writer's files, with closed ones of these sizes: two of an earlier writer, and
/// then its own.
fn closed_files(left: [u64; 2], own: [u64; 2]) -> Files {
    let mut files = Files::new(RUN);
    let names = [name(OTHER, 1), name(OTHER, 2), name(RUN, 1), name(RUN, 2)];
    for (name, size) in names.into_iter().zip(left.into_iter().chain(own)) {
        let mut file = DataFile::new(name);
        file.size = size;
        files.add_closed(file);
    }
    files
}

fn limits(run_disk_limit: u64, root_disk_limit: u64) -> Config {
    Config {
        run_disk_limit,
        root_disk_limit,
        ..Config::default()
    }
}

#[test]
fn a_limit_takes_the_oldest_files_that_help_and_no_more() {
    let taken = |open, run, root| {
        let mut files = closed_files([10, 10], [10, 10]);
        let taken = files.take_over_limit(open, &limits(run, root));
        let names = taken.iter().map(|file| file.name);
        names.collect::<Vec<_>>()
    };
    let left = [name(OTHER, 1), name(OTHER, 2)];
    let own = [name(RUN, 1), name(RUN, 2)];
    assert_eq!(taken(0, 20, 40), []);
    assert_eq!(taken(5, 25, 45), []);
    assert_eq!(taken(1, 20, 1000), [own[0]]);
    assert_eq!(taken(1, 1000, 40), [left[0]]);
    // Those that go for the root's limit do not help this run's.
    assert_eq!(taken(5, 20, 30), [left[0], left[1], own[0]]);
    assert_eq!(taken(5, 1, 1), [left, own].concat());
}

#[test]
fn a_limit_passes_over_the_file_in_flight() {
    let mut files = closed_files([10, 10], [10, 10]);
    assert_eq!(files.begin_push(), Some(name(OTHER, 1)));
    assert!(!files.can_push());
    assert_eq!(files.begin_push(), None);
    let everything = limits(1, 1);
    assert_eq!(files.take_over_limit(1, &everything).len(), 3);
    // No other can go, so the open file closes.
    assert!(files.must_close_open(1, &everything));
    let pushed = files.end_push().unwrap();
    assert!(files.all_pushed());
    files.add_closed(pushed);
    assert!(files.can_push());
    assert!(!files.must_close_open(1, &everything));
}

#[test]
fn a_file_closed_for_a_limit_waits_for_its_push() {
    let mut files = Files::new(RUN);
    let limit = limits(1000, 5);
    assert!(files.must_close_open(6, &limit));
    assert!(!files.must_close_open(5, &limit));
    let mut file = files.next();
    file.size = 6;
    file.awaits_push = true;
    files.add_closed(file);
    // Neither this file nor the next open one goes before that, in flight or not.
    for _ in 0..2 {
        assert!(files.take_over_limit(1, &limit).is_empty());
        assert!(!files.must_close_open(1, &limit));
        files.begin_push();
    }
    let pushed = files.end_push().unwrap();
    files.add_closed(pushed);
    assert!(!files.must_close_open(1, &limit));
    assert_eq!(files.take_over_limit(1, &limit).len(), 1);
}

#[test]
fn a_file_that_cannot_be_deleted_costs_no_other_file() {
    let mut files = closed_files([10, 10], [10, 10]);
    let config = limits(1000, 35);
    let state = WriterState::new(Arc::clone(&events(RUN).run));
    let taken = files.take_over_limit(0, &config);
    assert_eq!(taken.len(), 1);
    for mut file in taken {
        file.give_up(&state);
        files.take_in(file, Settled::Undeleted, &state);
    }
    assert!(files.take_over_limit(5, &config).is_empty());
    assert_eq!(files.take_over_limit(6, &config).len(), 1);
    assert_eq!(files.take_unsettled().len(), 1);
}
