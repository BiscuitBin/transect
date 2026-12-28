use super::*;
use crate::{
    Producer,
    support::{OTHER, RUN, Receiver, Request, Scratch, answer, confirm},
};
use std::{env, fs, process::Command, sync::mpsc};

fn destination(endpoint: &str, limit: Duration) -> Destination {
    let settings = Production::new("unused", endpoint, Producer::new("tests"));
    let config = Config {
        push_timeout: limit,
        ..Config::default()
    };
    Destination::new(&settings, &config).unwrap()
}

/// Pushes a small file to a receiver with this answer.
async fn answered(with: impl Fn(&Request) -> String + Send + Sync + 'static) -> Answer {
    let scratch = Scratch::new();
    let path = scratch.file("closed");
    fs::write(&path, b"file").unwrap();
    let receiver = Receiver::new(with);
    let limit = Duration::from_secs(20);
    let answer = destination(&receiver.endpoint, limit).push(RUN, 7, &path);
    let answer = answer.await;
    assert_eq!(receiver.requests().len(), 1);
    answer
}

#[tokio::test]
async fn a_push_is_one_whole_put_below_the_endpoints_path() {
    let scratch = Scratch::new();
    let path = scratch.file("closed");
    let content: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    fs::write(&path, &content).unwrap();
    let receiver = Receiver::new(confirm);
    for base in ["", "/", "/a/b", "/a/b/"] {
        let endpoint = format!("{}{base}", receiver.endpoint);
        let pushed = destination(&endpoint, Duration::MAX).push(RUN, 7, &path);
        assert_eq!(pushed.await, Answer::Confirmed);
    }
    // The other endpoints have an address: this one has a name to look up.
    let named = receiver.endpoint.replace("127.0.0.1", "localhost");
    let pushed = destination(&named, Duration::MAX).push(RUN, 7, &path);
    assert_eq!(pushed.await, Answer::Confirmed);
    let requests = receiver.requests();
    assert_eq!(requests[4].header("host"), named.strip_prefix("http://"));
    let paths: Vec<_> = requests.iter().map(|push| push.path.as_str()).collect();
    let below = |base| format!("{base}/v1/runs/{RUN}/files/7");
    assert_eq!(paths, ["", "", "/a/b", "/a/b", ""].map(below));
    let first = &requests[0];
    assert_eq!(first.method, "PUT");
    assert_eq!(
        first.header("content-type"),
        Some("application/vnd.transect.duckdb; version=1")
    );
    assert_eq!(first.header("content-length"), Some("300000"));
    assert_eq!(first.header("transfer-encoding"), None);
    assert!(requests.iter().all(|push| push.body == content));
}

#[test]
fn only_an_answer_that_names_the_file_just_sent_settles_it() {
    let body = |key: &str, run: &str, file: &str| {
        format!(r#"{{"{key}": true, "run_id": "{run}", "file": {file}, "reason": "why"}}"#)
    };
    let run = RUN.to_string();
    let confirmed = body("confirmed", &run, "7");
    let refused = body("refused", &run, "7");
    let read = |status, body: &str| classify(status, body.as_bytes(), RUN, 7);
    assert_eq!(read(200, &confirmed), Answer::Confirmed);
    assert_eq!(read(201, &confirmed), Answer::Confirmed);
    assert_eq!(read(422, &refused), Answer::Refused("why".to_owned()));

    for (status, body) in [
        (202, confirmed.clone()),
        (422, confirmed.clone()),
        (500, confirmed.clone()),
        (200, refused.clone()),
        (400, refused.clone()),
        (500, refused.clone()),
        (201, body("confirmed", &OTHER.to_string(), "7")),
        (201, body("confirmed", &run.to_uppercase(), "7")),
        (201, body("confirmed", &run, "8")),
        (201, body("confirmed", &run, "\"7\"")),
        (201, confirmed.replace("true", "false")),
        (201, confirmed.replace("true", "\"true\"")),
        (422, body("refused", &OTHER.to_string(), "7")),
        (422, body("refused", &run, "8")),
        (422, refused.replace("true", "1")),
        // A web framework's own answer to a request that it does not like.
        (422, r#"{"detail": [{"msg": "field required"}]}"#.to_owned()),
        (422, "[]".to_owned()),
        (201, String::new()),
        (201, format!("{confirmed}x")),
    ] {
        assert_eq!(read(status, &body), Answer::Failed, "{status} {body}");
    }
}

#[test]
fn a_reason_is_cut_and_may_be_missing() {
    let refusal = |reason: &str| {
        let body = format!(r#"{{"refused": true, "run_id": "{RUN}", "file": 7{reason}}}"#);
        classify(422, body.as_bytes(), RUN, 7)
    };
    let long = format!(r#", "reason": "{}""#, "ß".repeat(300));
    assert_eq!(refusal(&long), Answer::Refused("ß".repeat(200)));
    // The host's log shows it, and a receiver must not write lines of its own there.
    let forged = refusal(r#", "reason": "no\n12:00 CRITICAL \u001b[2J""#);
    assert_eq!(forged, Answer::Refused("no 12:00 CRITICAL  [2J".to_owned()));
    let none = Answer::Refused("it gave no reason".to_owned());
    assert_eq!(refusal(""), none);
}

#[tokio::test]
async fn an_answer_is_read_to_its_limit_and_a_redirect_is_not_followed() {
    // The last bracket is this far into the answer.
    let ending_at = |length: usize| {
        move |push: &Request| {
            assert_eq!(push.body, b"file");
            let start = format!(r#"{{"confirmed": true, "run_id": "{RUN}", "file": 7"#);
            let spaces = " ".repeat(length - start.len() - 1);
            answer(200, &format!("{start}{spaces}}}"))
        }
    };
    let whole = answered(ending_at(ANSWER_LIMIT)).await;
    assert_eq!(whole, Answer::Confirmed);
    let long = answered(ending_at(ANSWER_LIMIT + 1)).await;
    assert_eq!(long, Answer::Failed);
    let moved = answered(|push| {
        let to = push.path.replace("/files/7", "/files/8");
        format!("HTTP/1.1 307 Moved\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n")
    });
    assert_eq!(moved.await, Answer::Failed);
}

#[tokio::test]
async fn an_answer_that_is_cut_off_is_a_failure() {
    assert_eq!(answered(|_| String::new()).await, Answer::Failed);
    let short = answered(|push| confirm(push).replace("Content-Length: ", "Content-Length: 9"));
    assert_eq!(short.await, Answer::Failed);
}

#[tokio::test]
async fn one_limit_covers_a_whole_attempt() {
    let scratch = Scratch::new();
    let path = scratch.file("closed");
    fs::write(&path, b"file").unwrap();
    let start = Instant::now();
    // The head arrives at once, and the body it promises never does.
    let head = "HTTP/1.1 201 Created\r\nContent-Length: 900\r\n\r\n{";
    let receiver = Receiver::slow_after(head);
    let short = Duration::from_millis(100);
    let pushed = destination(&receiver.endpoint, short).push(RUN, 7, &path);
    assert_eq!(pushed.await, Answer::Failed);
    assert!((short..Duration::from_secs(5)).contains(&start.elapsed()));
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_told_from_a_failed_push() {
    let scratch = Scratch::new();
    let nobody = "http://127.0.0.1:1";
    let limit = Duration::from_secs(20);
    let missing = scratch.file("missing");
    let pushed = destination(nobody, limit).push(RUN, 7, &missing);
    assert_eq!(pushed.await, Answer::Unread);
    fs::write(&missing, "").unwrap();
    let pushed = destination(nobody, limit).push(RUN, 7, &missing);
    assert_eq!(pushed.await, Answer::Failed);
}

#[test]
fn the_wait_is_random_below_a_bound_that_doubles_to_its_limit() {
    let config = Config {
        retry_initial_wait: Duration::from_secs(1),
        retry_max_wait: Duration::from_secs(5),
        ..Config::default()
    };
    let now = Instant::now();
    let mut longest = [Duration::ZERO; 5];
    for _ in 0..200 {
        let mut backoff = Backoff::default();
        for longest in &mut longest {
            backoff.ended(true, &config, now);
            *longest = backoff.until.unwrap().duration_since(now).max(*longest);
        }
    }
    for (longest, bound) in longest.into_iter().zip([1, 2, 4, 5, 5]) {
        let bound = Duration::from_secs(bound);
        assert!((bound * 4 / 5..=bound).contains(&longest), "{longest:?}");
    }

    let forever = Config {
        retry_initial_wait: Duration::MAX,
        retry_max_wait: Duration::MAX,
        ..Config::default()
    };
    let mut backoff = Backoff::default();
    backoff.ended(true, &forever, now);
    assert!(backoff.until > Some(now));
    // An answer that settles a file starts afresh.
    backoff.ended(false, &forever, now);
    assert_eq!(backoff.until, None);
    for _ in 0..50 {
        backoff.ended(true, &config, now);
        assert!(backoff.until <= Some(now + config.retry_initial_wait));
        backoff.ended(false, &config, now);
    }
}

#[test]
fn a_lookup_that_its_attempt_gave_up_holds_up_the_next() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    // While the only thread is busy, no lookup gets anywhere.
    let (go, gone) = mpsc::channel::<()>();
    runtime.spawn_blocking(move || gone.recv().ok());
    let lookups = OneLookup::default();
    let look_up = || lookups.resolve("localhost".parse().unwrap());
    runtime.block_on(async {
        let abandoned = timeout(Duration::from_millis(50), look_up()).await;
        assert!(abandoned.is_err());
        assert!(lookups.0.try_lock().is_err());
        let next = look_up();
        drop(go);
        let found = next.await.unwrap_or_else(|error| panic!("{error}"));
        assert!(found.into_iter().all(|address| address.ip().is_loopback()));
        assert!(lookups.0.try_lock().is_ok());
    });
}

#[test]
fn a_lookup_keeps_its_turn_while_it_runs() {
    let lookups = OneLookup::default();
    let turn = Arc::clone(&lookups.0).try_lock_owned().unwrap();
    let is_free = || lookups.0.try_lock().is_ok();
    assert!(!in_turn(turn, is_free));
    assert!(is_free());
}

#[test]
fn a_proxy_in_the_environment_is_not_used() {
    // A process of its own, because a test may not change this one's environment.
    let test = "push::tests::a_push_is_one_whole_put_below_the_endpoints_path";
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", test]);
    child.env_remove("no_proxy").env_remove("NO_PROXY");
    for name in ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"] {
        child.env(name, "http://127.0.0.1:1");
    }
    let output = child.output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("1 passed"), "{said}");
}
