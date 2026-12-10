use super::{Claim, Maintenance, Queue, lock};
use crate::{
    Config,
    files::FileContext,
    push::{self, Answer, Endpoint},
    push_line::{self, Permit},
};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

struct Attempt {
    file: PushFile,
    permit: Permit,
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
                Work::Send(attempt) => attempt.run(self, queue, endpoint, config),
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
                && loc.files.begin(number)
            {
                loc.ticket.ready(false);
                return Work::Send(Attempt {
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

    fn answer(&self, queue: &Queue, attempt: &PushFile, answer: io::Result<Answer>) {
        let mut s = lock(&self.state);
        if !s.working() {
            return;
        }
        let id = &attempt.claim.id;
        let swept = id != &self.own;
        let maintain = s.can_maintain(!swept);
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
            Ok(answer) => loc.files.answered(n, answer, &ctx),
            Err(error) if push::unreadable(&error) => loc.files.unreadable(n, &error, &ctx),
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
    fn run(self, maintenance: &Maintenance, queue: &Queue, endpoint: &Endpoint, config: &Config) {
        let answer = self.file.send(endpoint, config.push_timeout);
        let local_error = answer.as_ref().is_err_and(push::unreadable);
        let failed = answer.is_err();
        if local_error {
            drop(self.permit);
        } else {
            self.permit.finish(failed, config);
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
