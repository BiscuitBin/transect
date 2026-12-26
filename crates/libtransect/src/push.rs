//! Pushing closed files: one attempt, what the receiver's answer means, and the wait after
//! a failure.

use crate::{
    Config, Error, Production,
    producer::parse_endpoint,
    wait::{LONGEST, random_share},
};
use reqwest::{
    Client, Response,
    dns::{Addrs, Name, Resolve, Resolving},
    header::CONTENT_TYPE,
    redirect::Policy,
};
use serde_json::Value;
use std::{io, net::ToSocketAddrs as _, path::Path, sync::Arc, time::Duration};
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
    task::spawn_blocking,
    time::{Instant, timeout},
};
use uuid::Uuid;

/// What a file is, and the version of the layout inside it.
const FILE_TYPE: &str = "application/vnd.transect.duckdb; version=1";
/// The most of an answer that is read. A longer one is cut, so it is no answer at all.
const ANSWER_LIMIT: usize = 64 * 1024;
/// The characters kept of the receiver's reason for a refusal.
const REASON_LENGTH: usize = 200;

/// Where files go. A clone is another hold on the same client.
#[derive(Clone, Debug)]
pub(crate) struct Destination {
    client: Client,
    /// The address of the runs, without a slash at its end.
    runs: String,
    /// The limit of one attempt, from the first byte read to the last.
    limit: Duration,
}

/// Looks up the receiver's name, one lookup at a time. One that hangs outlives its attempt,
/// and those of several attempts would take every thread that the store may use.
#[derive(Default)]
struct OneLookup(Arc<Mutex<()>>);

impl Resolve for OneLookup {
    fn resolve(&self, name: Name) -> Resolving {
        let turn = Arc::clone(&self.0).lock_owned();
        Box::pin(async move {
            let turn = turn.await;
            let look_up = move || in_turn(turn, || (name.as_str(), 0).to_socket_addrs());
            let found: Addrs = Box::new(spawn_blocking(look_up).await??);
            Ok(found)
        })
    }
}

/// Keeps the turn until the lookup has ended, also if nobody waits for it any more.
fn in_turn<T>(turn: OwnedMutexGuard<()>, look_up: impl FnOnce() -> T) -> T {
    let found = look_up();
    drop(turn);
    found
}

/// How an attempt ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The receiver has the file.
    Confirmed,
    /// It will never take the file, for this reason.
    Refused(String),
    /// Anything else, which another attempt may change.
    Failed,
    /// The file itself could not be read, so nothing was sent.
    Unread,
}

impl Destination {
    /// # Errors
    ///
    /// [`Error::Endpoint`] for a malformed address, and [`Error::Io`] if no client can be
    /// made.
    pub(crate) fn new(settings: &Production, config: &Config) -> Result<Self, Error> {
        let endpoint = parse_endpoint(&settings.endpoint)?;
        let client = Client::builder()
            .no_proxy()
            .dns_resolver(OneLookup::default())
            .redirect(Policy::none())
            // Minutes may pass between two files.
            .pool_max_idle_per_host(0)
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            client,
            runs: format!("{}/v1/runs", endpoint.as_str().trim_end_matches('/')),
            limit: config.push_timeout,
        })
    }

    /// Makes one attempt to push a file: one of that run, with that number.
    pub(crate) async fn push(self, run_id: Uuid, file: u64, path: impl AsRef<Path>) -> Answer {
        let attempt = async {
            let Ok(content) = tokio::fs::read(path).await else {
                return Answer::Unread;
            };
            let answer = self.send(run_id, file, content).await;
            answer.map_or(Answer::Failed, |(status, body)| {
                classify(status, &body, run_id, file)
            })
        };
        timeout(self.limit, attempt).await.unwrap_or(Answer::Failed)
    }

    async fn send(
        &self,
        run_id: Uuid,
        file: u64,
        content: Vec<u8>,
    ) -> reqwest::Result<(u16, Vec<u8>)> {
        let url = format!("{}/{run_id}/files/{file}", self.runs);
        let request = self.client.put(url).header(CONTENT_TYPE, FILE_TYPE);
        let answer = request.body(content).send().await?;
        Ok((answer.status().as_u16(), read_body(answer).await?))
    }
}

async fn read_body(mut answer: Response) -> reqwest::Result<Vec<u8>> {
    let mut body = Vec::new();
    while body.len() <= ANSWER_LIMIT
        && let Some(chunk) = answer.chunk().await?
    {
        body.extend_from_slice(&chunk);
    }
    body.truncate(ANSWER_LIMIT);
    Ok(body)
}

/// Reads an answer. Only one that names the file just sent ends its pushing.
fn classify(status: u16, body: &[u8], run_id: Uuid, file: u64) -> Answer {
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let is_true = |key| body.get(key).and_then(Value::as_bool) == Some(true);
    let names_it = body.get("run_id").and_then(Value::as_str) == Some(&run_id.to_string())
        && body.get("file").and_then(Value::as_u64) == Some(file);
    match status {
        200 | 201 if names_it && is_true("confirmed") => Answer::Confirmed,
        422 if names_it && is_true("refused") => {
            let reason = body.get("reason").and_then(Value::as_str);
            let reason = reason.unwrap_or("it gave no reason");
            Answer::Refused(reason.chars().take(REASON_LENGTH).collect())
        }
        _ => Answer::Failed,
    }
}

/// The random wait after a failed push, whose bound doubles with each failure in a row.
#[derive(Debug, Default)]
pub(crate) struct Backoff {
    bound: Option<Duration>,
    /// Before this no push begins.
    pub(crate) until: Option<Instant>,
}

impl Backoff {
    /// Notes how a push ended.
    pub(crate) fn ended(&mut self, failed: bool, config: &Config, now: Instant) {
        if !failed {
            *self = Self::default();
            return;
        }
        let bound = self
            .bound
            .map_or(config.retry_initial_wait, |last| last.saturating_mul(2))
            .min(config.retry_max_wait)
            .min(LONGEST);
        self.bound = Some(bound);
        self.until = Some(now + random_share(bound, 0.0..1.0));
    }
}

#[cfg(test)]
#[path = "push_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
