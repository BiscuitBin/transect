//! The one push at a time: when it begins, and what its answer does to the file.

use super::{Consumer, Intake};
pub(super) use crate::push::Answer;
use crate::push::Backoff;
use std::future::pending;
use tokio::{
    task::{JoinError, JoinSet},
    time::Instant,
};

/// The push in flight, in a task of its own so that storing does not hold it up. It is
/// given up with the consumer.
#[derive(Debug, Default)]
pub(super) struct Pusher {
    /// One at most.
    in_flight: JoinSet<Answer>,
    pub(super) backoff: Backoff,
}

impl Pusher {
    /// Waits for the push in flight to end, or for ever without one.
    pub(super) async fn ended(&mut self) -> Answer {
        match self.in_flight.join_next().await {
            Some(answer) => answer.unwrap_or(Answer::Failed),
            None => pending().await,
        }
    }
}

impl Consumer {
    /// Whether the oldest file could be pushed now, but for a wait. A run that is ending
    /// begins no push unless its settings ask for that.
    fn has_push(&self) -> bool {
        let wanted = self.intake == Intake::Open || self.work.final_push;
        wanted && self.files.can_push()
    }

    /// When the wait after a failed push ends, if a push begins then.
    pub(super) fn push_due(&self) -> Option<Instant> {
        self.pusher.backoff.until.filter(|_| self.has_push())
    }

    pub(super) fn push_if_due(&mut self) {
        let waits = self.push_due().is_some_and(|due| due > Instant::now());
        if self.has_push()
            && !waits
            && let Some(name) = self.files.begin_push()
        {
            let destination = self.work.destination.clone();
            let path = name.path(&self.root);
            let push = destination.push(name.run_id, name.number, path);
            self.pusher.in_flight.spawn(push);
        }
    }

    pub(super) async fn end_push(&mut self, answer: Answer) -> Result<(), JoinError> {
        let state = &self.work.state;
        let failed = matches!(answer, Answer::Failed | Answer::Unread);
        if failed {
            state.push_failed();
        } else {
            state.push_answered(answer == Answer::Confirmed);
        }
        let backoff = &mut self.pusher.backoff;
        backoff.ended(failed, &self.config, Instant::now());
        let Some(mut file) = self.files.end_push() else {
            return Ok(());
        };
        match answer {
            Answer::Failed => {
                self.files.add_closed(file);
                return Ok(());
            }
            Answer::Confirmed => file.confirm(),
            Answer::Refused(reason) => file.refuse(reason, state),
            // It is gone or damaged, or it can be read again: settling it tells.
            Answer::Unread => {}
        }
        self.settle(vec![file]).await
    }
}
