use super::*;

fn ticket(line: &Arc<Line>) -> Ticket {
    Ticket::on(Arc::clone(line))
}

#[test]
fn begin_push_file_rotates_after_every_attempt_and_idle_claims_keep_their_place() {
    let line = Arc::new(Line::default());
    let idle = ticket(&line);
    let own = ticket(&line);
    let swept = ticket(&line);
    own.ready(true);
    swept.ready(true);
    assert!(swept.try_begin().is_none());
    let first = own.try_begin().unwrap();
    idle.ready(true);
    assert!(idle.try_begin().is_none());
    first.finish(false, &Config::default());
    let oldest = idle.try_begin().unwrap();
    oldest.finish(false, &Config::default());
    assert!(own.try_begin().is_none());
    swept.try_begin().unwrap().finish(false, &Config::default());
    assert!(own.try_begin().is_some());
}

#[test]
fn at_most_one_push_per_process_including_a_push_left_behind_by_an_ended_run() {
    let a = Ticket::join();
    let b = Ticket::join();
    assert!(Arc::ptr_eq(&a.line, &b.line));
    // Other tests may have runs in the process when running under libtest.
    let line = Arc::new(Line::default());
    let a = ticket(&line);
    let b = ticket(&line);
    a.ready(true);
    b.ready(true);
    let flight = a.try_begin().unwrap();
    drop(a);
    assert!(b.try_begin().is_none());
    flight.finish(false, &Config::default());
    let abandoned_reservation = b.try_begin().unwrap();
    assert!(b.try_begin().is_none());
    drop(abandoned_reservation);
    assert!(b.try_begin().is_some());
}

#[test]
fn fail_push_clamps_the_shared_limit_to_the_failing_confluence_and_success_resets_it() {
    let now = Instant::now();
    let seconds = Duration::from_secs;
    let config = Config {
        retry_initial_wait: seconds(2),
        retry_max_wait: seconds(10),
        ..Config::default()
    };
    let other = Config {
        retry_initial_wait: seconds(1),
        retry_max_wait: seconds(3),
        ..config
    };
    let longer = Config {
        retry_initial_wait: seconds(9),
        ..config
    };
    let mut retry = Retry::default();
    for (settings, expected) in [
        (&config, 2),
        (&config, 4),
        (&other, 3),
        (&config, 6),
        (&config, 10),
        (&other, 3),
        (&longer, 9),
    ] {
        retry.fail(settings, now, |cap| cap);
        assert_eq!(retry.limit, Some(seconds(expected)));
        assert_eq!(retry.remaining(now), Some(seconds(expected)));
        assert_eq!(retry.remaining(now + seconds(expected)), None);
    }
    retry.fail(&config, now, |_| Duration::ZERO);
    assert_eq!(retry.remaining(now), None);
    retry = Retry::default();
    retry.fail(&config, now, |cap| cap);
    assert_eq!(retry.limit, Some(seconds(2)));
}

#[test]
fn end_push_wait_for_final_push_preserves_the_bound_for_any_next_failure() {
    let line = Arc::new(Line::default());
    let t = ticket(&line);
    t.ready(true);
    let permit = t.try_begin().unwrap();
    permit.finish_at(Some(&Config::default()), Instant::now(), |cap| cap);
    assert!(t.try_begin().is_none());
    line.end_wait();
    let next = t.try_begin().unwrap();
    next.finish_at(Some(&Config::default()), Instant::now(), |cap| cap);
    assert_eq!(lock(&line.state).retry.limit, Some(Duration::from_secs(2)));
    line.end_wait();
    t.try_begin().unwrap().finish(false, &Config::default());
    assert_eq!(lock(&line.state).retry.limit, None);
}

#[test]
fn jitter_covers_arbitrary_duration_bounds_without_rounding_or_overflow() {
    for d in [
        Duration::ZERO,
        Duration::from_nanos(1),
        Duration::from_micros(999),
        Duration::MAX,
    ] {
        assert!(jitter(d) <= d);
    }
}

#[test]
fn expiry_between_checking_readiness_and_waiting_wakes_the_pushers() {
    let line = Line::default();
    let now = Instant::now();
    {
        let mut state = lock(&line.state);
        state.retry.waiting = Some((now, Duration::ZERO));
    }
    line.wait(0, Duration::from_secs(1));
    assert!(now.elapsed() < Duration::from_millis(500));
    assert_eq!(lock(&line.state).retry.waiting, None);
}

#[test]
fn changing_readiness_wakes_waiters_once_and_stale_generation_never_sleeps() {
    let line = Arc::new(Line::default());
    let t = ticket(&line);
    let observed = lock(&line.state).generation;
    t.ready(true);
    let changed = lock(&line.state).generation;
    assert_ne!(observed, changed);
    t.ready(true);
    assert_eq!(lock(&line.state).generation, changed);
    let now = Instant::now();
    line.wait(observed, Duration::from_secs(1));
    assert!(now.elapsed() < Duration::from_millis(500));
}

#[test]
fn ignore_late_push_failure_changes_the_process_wait_after_a_claim_leaves() {
    let line = Arc::new(Line::default());
    let old = ticket(&line);
    let next = ticket(&line);
    old.ready(true);
    next.ready(true);
    let flight = old.try_begin().unwrap();
    drop(old);
    flight.finish_at(Some(&Config::default()), Instant::now(), |cap| cap);
    assert!(next.try_begin().is_none());
    line.end_wait();
    next.try_begin().unwrap().finish(false, &Config::default());
    assert_eq!(lock(&line.state).retry.limit, None);
}
