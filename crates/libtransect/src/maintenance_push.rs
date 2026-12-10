use super::{Claim, Maintenance, Queue, State, lock};
use crate::{
    Config, file_error,
    files::{FileContext, Files, Next, OpenCheck},
    push::{Answer, Endpoint},
    push_line::{self, Permit},
    store::{self, FileRows},
};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

struct Attempt {
    file: PushFile,
    permit: Permit,
    next: io::Result<Next>,
}

enum Outcome {
    Recovered(Option<FileRows>),
    Answered(Answer),
}

enum Failure {
    Open(io::Error, OpenCheck),
    Push(io::Error),
}

impl Failure {
    fn opening(error: io::Error) -> Self {
        Self::Open(error, OpenCheck::now())
    }

    const fn error(&self) -> &io::Error {
        match self {
            Self::Open(error, _) | Self::Push(error) => error,
        }
    }

    fn unreadable(&self, files: &mut Files, number: i64) -> bool {
        file_error::unreadable(self.error())
            || matches!(self, Self::Open(error, check) if files.exhausted(number, error, *check))
    }

    fn settle(
        &self,
        file: &PushFile,
        files: &mut Files,
        ctx: &FileContext<'_>,
        may_mark_push: bool,
    ) -> LineAction {
        if !self.unreadable(files, file.number) {
            files.failed(file.number);
            file.report_failure(ctx.queue, self.error());
            return LineAction::Backoff;
        }
        if may_mark_push || matches!(self, Self::Open(..)) {
            files.unreadable(file.number, self.error(), ctx);
        } else {
            files.failed(file.number);
        }
        LineAction::Release
    }
}

/// Only a completed request or an ordinary failure changes the process retry wait.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LineAction {
    Release,
    Backoff,
    Reset,
}

impl LineAction {
    fn finish(self, permit: Permit, config: &Config) {
        match self {
            Self::Release => drop(permit),
            Self::Backoff => permit.finish(true, config),
            Self::Reset => permit.finish(false, config),
        }
    }

    fn late(answer: &Result<Outcome, Failure>) -> Self {
        match answer {
            Err(failure) if !file_error::unreadable(failure.error()) => Self::Backoff,
            Ok(Outcome::Answered(_)) => Self::Reset,
            _ => Self::Release,
        }
    }
}

struct PushFile {
    claim: Arc<Claim>,
    number: i64,
}

impl Maintenance {
    pub(crate) fn push_files(&self, queue: &Queue, endpoint: &Endpoint, config: &Config) {
        let mut last_retry = Instant::now();
        loop {
            let change = push_line::generation();
            if last_retry.elapsed() >= config.sweep_interval {
                self.retry_finished(queue);
                last_retry = Instant::now();
            }
            match self.next_push() {
                Work::Stop => return,
                Work::Wait => push_line::wait(
                    change,
                    config.sweep_interval.saturating_sub(last_retry.elapsed()),
                ),
                Work::Send(attempt) => attempt.run(self, queue, config, |file| {
                    file.send(endpoint, config.push_timeout)
                }),
            }
        }
    }

    fn next_push(&self) -> Work {
        let mut s = lock(&self.state);
        if !s.working() || (s.shutdown.get().is_some() && !s.final_push.enabled()) {
            return Work::Stop;
        }
        if !s.can_push() {
            return Work::Wait;
        }
        for loc in s.locations.values_mut() {
            if let Some(number) = loc.files.ready()
                && let Some(permit) = loc.ticket.try_begin()
                && let Some(next) = loc.files.begin(number)
            {
                loc.ticket.ready(false);
                return Work::Send(Attempt {
                    next,
                    file: PushFile {
                        claim: Arc::clone(&loc.claim),
                        number,
                    },
                    permit,
                });
            }
        }
        Work::Wait
    }

    fn answer(
        &self,
        s: &mut State,
        queue: &Queue,
        attempt: &PushFile,
        answer: Result<Outcome, Failure>,
    ) -> LineAction {
        if !s.working() {
            return LineAction::late(&answer);
        }
        let id = &attempt.claim.id;
        let swept = id != &self.own;
        let maintain = s.can_maintain(!swept);
        let may_mark_push = s.can_maintain(false);
        let Some(loc) = s.locations.get_mut(id) else {
            return LineAction::late(&answer);
        };
        let ctx = FileContext {
            claim: &attempt.claim,
            queue,
            swept,
        };
        let n = attempt.number;
        let action = match answer {
            Ok(Outcome::Answered(answer)) => {
                loc.files.answered(n, answer, &ctx);
                LineAction::Reset
            }
            Ok(Outcome::Recovered(rows)) => {
                loc.files.recovered(n, rows);
                LineAction::Release
            }
            Err(failure) => failure.settle(attempt, &mut loc.files, &ctx, may_mark_push),
        };
        if maintain {
            loc.files.delete_finished(&ctx);
            s.release_empty(id, &self.own);
        }
        self.changed(s);
        action
    }

    fn retry_finished(&self, queue: &Queue) {
        let mut s = lock(&self.state);
        if !s.working() {
            return;
        }
        let closing_without_final = s.shutdown.get().is_some() && !s.final_push.enabled();
        for (id, loc) in &mut s.locations {
            let swept = *id != self.own;
            if !(closing_without_final && swept) {
                loc.files.retry_deletes();
                loc.files.delete_finished(&FileContext {
                    claim: &loc.claim,
                    queue,
                    swept,
                });
            }
        }
        let empty: Vec<_> = s
            .locations
            .iter()
            .filter(|(_, v)| v.files.empty())
            .map(|(id, _)| id.clone())
            .collect();
        for id in empty {
            s.release_empty(&id, &self.own);
        }
        self.changed(&s);
    }
}

enum Work {
    Stop,
    Wait,
    Send(Attempt),
}

impl Attempt {
    fn run(
        self,
        maintenance: &Maintenance,
        queue: &Queue,
        config: &Config,
        send: impl FnOnce(&PushFile) -> io::Result<Answer>,
    ) {
        let answer = self
            .next
            .map_err(Failure::opening)
            .and_then(|next| match next {
                Next::Push => send(&self.file)
                    .map(Outcome::Answered)
                    .map_err(Failure::Push),
                Next::Inspect => maintenance
                    .inspect_file(&self.file.claim.file(self.file.number))
                    .map(|rows| Outcome::Recovered(Some(rows)))
                    .map_err(Failure::opening),
                Next::Recover => store::recover_file(&self.file.claim.file(self.file.number))
                    .map(|()| Outcome::Recovered(None))
                    .map_err(Failure::opening),
            });
        let mut state = lock(&maintenance.state);
        maintenance
            .answer(&mut state, queue, &self.file, answer)
            .finish(self.permit, config);
    }
}

impl PushFile {
    fn report_failure(&self, queue: &Queue, error: &io::Error) {
        queue.account(|stats| {
            stats
                .push_failed()
                .into_iter()
                .map(|mut record| {
                    record
                        .fields
                        .insert("source_run_id".into(), self.claim.id.clone().into());
                    record
                        .fields
                        .insert("file_number".into(), self.number.into());
                    record
                        .fields
                        .insert("reason".into(), error.to_string().into());
                    record
                })
                .collect()
        });
    }

    fn send(&self, endpoint: &Endpoint, timeout: Duration) -> io::Result<Answer> {
        let number = u64::try_from(self.number).map_err(io::Error::other)?;
        // A push has its own deadline. The run may finish first and leave this
        // attempt holding the claim and the process slot until its answer arrives.
        endpoint.push(
            &self.claim.file(self.number),
            (&self.claim.id, number),
            timeout,
            None,
        )
    }
}

#[cfg(test)]
#[path = "maintenance_push_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
