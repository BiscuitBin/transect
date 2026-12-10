use super::{Claim, Maintenance, Queue, lock};
use crate::{
    Config, file_error,
    files::{FileContext, Next},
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

    fn answer(&self, queue: &Queue, attempt: &PushFile, answer: io::Result<Outcome>) {
        let mut s = lock(&self.state);
        if !s.working() {
            return;
        }
        let id = &attempt.claim.id;
        let swept = id != &self.own;
        let maintain = s.can_maintain(!swept);
        let may_inspect = s.can_maintain(false);
        let Some(loc) = s.locations.get_mut(id) else {
            return;
        };
        let ctx = FileContext {
            claim: &attempt.claim,
            queue,
            swept,
        };
        let n = attempt.number;
        match answer {
            Ok(Outcome::Answered(answer)) => loc.files.answered(n, answer, &ctx),
            Ok(Outcome::Recovered(rows)) if may_inspect => loc.files.recovered(n, rows),
            Ok(Outcome::Recovered(_)) => loc.files.failed(n),
            Err(error) if file_error::unreadable(&error) => {
                if may_inspect {
                    loc.files.unreadable(n, &error, &ctx);
                } else {
                    loc.files.failed(n);
                }
            }
            Err(error) => {
                loc.files.failed(n);
                attempt.report_failure(queue, &error);
            }
        }
        if maintain {
            loc.files.delete_finished(&ctx);
            s.release_empty(id, &self.own);
        }
        self.changed(&s);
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
        let answer = self.next.and_then(|next| match next {
            Next::Push => send(&self.file).map(Outcome::Answered),
            Next::Inspect => store::inspect_file(&self.file.claim.file(self.file.number))
                .map(|rows| Outcome::Recovered(Some(rows))),
            Next::Recover => store::recover_file(&self.file.claim.file(self.file.number))
                .map(|()| Outcome::Recovered(None)),
        });
        match &answer {
            Err(error) if !file_error::unreadable(error) => self.permit.finish(true, config),
            Ok(Outcome::Answered(_)) => self.permit.finish(false, config),
            _ => drop(self.permit),
        }
        maintenance.answer(queue, &self.file, answer);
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
