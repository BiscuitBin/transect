//! The one consumer of the writer: it takes rows off the queue, stores them in batches,
//! opens and closes the database files, and has them pushed and deleted. All that it knows
//! is its own, so there is no lock.

#[path = "consumer_batch.rs"]
mod batch;
#[path = "consumer_push.rs"]
mod push;

use crate::{
    Config,
    connections::Connections,
    files::{DataFile, Files, Root, blocking, find_files},
    queue::Row,
    run::Work,
};
use batch::{Batch, Definitions};
use push::{Answer, Pusher};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use tokio::{
    task::JoinError,
    time::{Instant, sleep_until},
};

/// How far the queue has been emptied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Intake {
    /// The run is in force.
    Open,
    /// The run is ending. The rows that senders had sent by then still come.
    Closing,
    /// The queue takes no more rows.
    Closed,
    /// Every row has been taken.
    Drained,
}

/// What the consumer woke for.
#[derive(Debug)]
enum Event {
    /// The run is to end.
    Stop,
    /// No sender has another row for this writer.
    AllRead,
    /// The batch, the open file or the next push is due.
    Due,
    /// The push has ended.
    Pushed(Answer),
    /// A sender wants its rows stored now.
    Flush,
    /// This many rows were added to the batch, before others that are there already: none only
    /// from a closed and empty queue.
    Taken(usize),
}

#[derive(Debug)]
pub(crate) struct Consumer {
    work: Work,
    root: Root,
    config: Config,
    files: Files,
    open: Option<DataFile>,
    batch: Batch,
    definitions: Definitions,
    intake: Intake,
    pusher: Pusher,
    connections: Connections,
    /// Whether a sender still waits for rows that may be on the queue.
    flushing: bool,
}

/// Stores rows until the run ends. Nothing here looks at the run's limit: whoever runs
/// this gives up on it then, and every wait in it can be dropped.
pub(crate) async fn consume(mut consumer: Consumer) {
    // A step that panicked ends the writer. The file it was working on is left for the
    // next one, and dropping the queue refuses every later write.
    consumer.work_through().await.ok();
}

/// Counts the rows that it still had, also after a panic of its own.
impl Drop for Consumer {
    fn drop(&mut self) {
        self.batch.rows.iter().for_each(Row::abandon);
    }
}

impl Consumer {
    /// For a run that has the root's lock. From here on other runs can connect, unless this
    /// one is ending already: they keep their rows for the writer after it.
    pub(crate) fn new(work: Work, root: Root, config: Config) -> Self {
        let mut connections = Connections::default();
        if !work.stopping.is_asked() {
            let (remote, state) = (work.remote.clone(), Arc::clone(&work.state));
            connections.listen(&root.socket(), remote, state, config.max_row_size);
        }
        Self {
            connections,
            flushing: false,
            files: Files::new(work.state.run.producer.run_id),
            work,
            root,
            config,
            open: None,
            batch: Batch::default(),
            definitions: Definitions::default(),
            intake: Intake::Open,
            pusher: Pusher::default(),
        }
    }

    async fn work_through(&mut self) -> Result<(), JoinError> {
        self.recover().await?;
        loop {
            while self.do_what_is_due().await? {
                self.connections.acknowledge();
            }
            if self.intake == Intake::Drained {
                // The senders look for the next writer while this one still pushes.
                self.connections.end().await;
            }
            self.push_if_due();
            if self.is_done() {
                return Ok(());
            }
            match self.next_event().await {
                Event::Pushed(answer) => {
                    self.end_push(answer).await?;
                    self.connections.acknowledge();
                }
                event => self.note(&event),
            }
        }
    }

    /// Does the first step on the disk that is due, and returns whether there was one.
    async fn do_what_is_due(&mut self) -> Result<bool, JoinError> {
        Ok(self.store_if_due().await?
            || self.close_if_due().await?
            || self.delete_over_limit().await?)
    }

    /// Whether every row is stored and, if the run is to wait for that, every file pushed.
    fn is_done(&self) -> bool {
        let pushed = !self.work.final_push || self.files.all_pushed();
        self.intake == Intake::Drained && pushed
    }

    /// Settles what earlier writers left: they are gone, because this run has the lock.
    async fn recover(&mut self) -> Result<(), JoinError> {
        let find = |root: &Root| find_files(&root.folder);
        // A folder that cannot be read now is left to the next writer.
        let found = blocking(&self.root, find).await?.unwrap_or_default();
        self.settle(found.into_iter().map(DataFile::new).collect())
            .await
    }

    /// Waits for one event. This is the only place where the consumer waits for anything
    /// but its own step, and every branch can be dropped without a loss.
    #[expect(
        clippy::integer_division_remainder_used,
        reason = "tokio::select! expands to a `%` by its constant count of branches"
    )]
    async fn next_event(&mut self) -> Event {
        let file_due = self.open.as_ref().and_then(|file| file.due);
        let dues = [self.batch.due, file_due, self.push_due()];
        let due = dues.into_iter().flatten().min();
        let flush = self.connections.flush_asked();
        tokio::select! {
            biased;
            _ = self.work.stopping.asked(), if self.intake == Intake::Open => Event::Stop,
            () = self.connections.read_to_the_end(), if self.intake == Intake::Closing => {
                Event::AllRead
            }
            () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => Event::Due,
            answer = self.pusher.ended() => Event::Pushed(answer),
            () = flush => Event::Flush,
            taken = self.work.queue.take(&mut self.batch.rows, 1),
                if self.intake != Intake::Drained =>
            {
                Event::Taken(taken)
            }
        }
    }

    fn note(&mut self, event: &Event) {
        #[cfg(test)]
        {
            let step = match event {
                Event::Taken(1..) => Some(crate::files::Step::Take),
                Event::Flush => Some(crate::files::Step::Flush),
                _ => None,
            };
            step.map(|step| self.root.faults.before(step));
        }
        match event {
            Event::Stop => {
                self.connections.close();
                self.intake = Intake::Closing;
                // What is left gets its chance at once.
                self.pusher.backoff.until = None;
            }
            Event::AllRead => {
                self.work.queue.close();
                self.intake = Intake::Closed;
            }
            Event::Due | Event::Pushed(_) => {}
            // Its rows are on the queue or in the batch by now.
            Event::Flush => self.flushing = true,
            Event::Taken(0) => self.intake = Intake::Drained,
            Event::Taken(taken) => self.batch.fill(*taken, &mut self.work.queue),
        }
    }

    async fn store_if_due(&mut self) -> Result<bool, JoinError> {
        let flushed = self.flushing && self.work.queue.is_empty();
        self.flushing = self.flushing && !flushed;
        let last = self.intake == Intake::Drained || flushed;
        let due = self.batch.is_due(Instant::now(), last);
        if due {
            let batch = std::mem::take(&mut self.batch);
            let rows = self.definitions.admit(batch.rows, &self.work.state);
            if !rows.is_empty() {
                self.store(Arc::new(rows)).await?;
            }
        }
        Ok(due)
    }

    async fn store(&mut self, rows: Arc<Vec<Row>>) -> Result<(), JoinError> {
        let mut file = self.open.take().unwrap_or_else(|| self.files.next());
        let batch = Arc::clone(&rows);
        let step = move |root: &Root| {
            let stored = file.store(root, &batch);
            (file, stored)
        };
        let answer = blocking(&self.root, step).await;
        // The rows outlive a panic, so that they can be counted.
        let state = &self.work.state;
        let lose = || rows.iter().for_each(|row| row.lose(state));
        let (mut file, stored) = answer.inspect_err(|_| lose())?;
        state.store_answered(stored.is_ok());
        match stored {
            Ok(()) => file.record(&rows, self.config.file_max_age),
            Err(_) => lose(),
        }
        self.open = Some(file);
        self.measure();
        Ok(())
    }

    async fn close_if_due(&mut self) -> Result<bool, JoinError> {
        let last = self.intake == Intake::Drained;
        let now = Instant::now();
        let max_size = self.config.file_max_size;
        let at_limit = self.files.must_close_open(self.open_size(), &self.config);
        let is_due = |file: &mut DataFile| {
            last || at_limit || file.size >= max_size || file.due.is_some_and(|due| due <= now)
        };
        let Some(mut file) = self.open.take_if(is_due) else {
            return Ok(false);
        };
        file.awaits_push = at_limit;
        self.settle(vec![file]).await?;
        Ok(true)
    }

    /// Deletes the oldest closed files while the disk limits are passed.
    async fn delete_over_limit(&mut self) -> Result<bool, JoinError> {
        let open = self.open_size();
        let mut files = self.files.take_over_limit(open, &self.config);
        if files.is_empty() {
            return Ok(false);
        }
        for file in &mut files {
            file.give_up(&self.work.state);
        }
        self.settle(files).await?;
        Ok(true)
    }

    fn open_size(&self) -> u64 {
        self.open.as_ref().map_or(0, |file| file.size)
    }

    /// Closes, recovers or deletes files, and tries again those that failed before. Past the
    /// run's limit it begins with no other file: the rest are the next writer's.
    async fn settle(&mut self, mut files: Vec<DataFile>) -> Result<(), JoinError> {
        files.extend(self.files.take_unsettled());
        let state = Arc::clone(&self.work.state);
        let stopping = self.work.stopping.clone();
        let step = move |root: &Root| {
            let settle = |mut file: DataFile| {
                let settled = file.settle(root, &state);
                (file, settled)
            };
            let files = files.into_iter().take_while(|_| !stopping.is_over());
            files.map(settle).collect::<Vec<_>>()
        };
        for (file, settled) in blocking(&self.root, step).await? {
            self.files.take_in(file, settled, &self.work.state);
        }
        self.measure();
        Ok(())
    }

    fn measure(&self) {
        let size = self.files.own_size().saturating_add(self.open_size());
        self.work.state.local_database_size.store(size, Relaxed);
    }
}
