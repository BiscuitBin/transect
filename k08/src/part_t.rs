use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures::FutureExt;
use tokio::sync::{Notify, mpsc, oneshot};

use crate::common::{
    BATCH_LEN, BatchTracker, INTENTIONAL_PANIC_MSG, MUTATED_STATE, TrialRecord, classify_batch,
    print_case_summary,
};

const MAILBOX_CAP: usize = 64;
pub const MAX_PANICS_N: usize = 3;

enum TMsg {
    SetState(u64, oneshot::Sender<u32>),
    GetState(oneshot::Sender<(u32, u64)>),
    Ping(oneshot::Sender<u32>),
    Hold {
        entered: Arc<Notify>,
        release: Arc<Notify>,
    },
    NoOp,
    Panic,
    WorkAsk(usize, oneshot::Sender<u32>),
    WorkTell(usize),
    ProbeAsk(oneshot::Sender<u32>),
    ProbeTell,
}

struct PlainWorker {
    instance_id: u32,
    state: u64,
    tracker: Arc<BatchTracker>,
}

impl PlainWorker {
    fn new(instance_id: u32, tracker: Arc<BatchTracker>) -> Self {
        Self {
            instance_id,
            state: 0,
            tracker,
        }
    }

    async fn run(&mut self, rx: &mut mpsc::Receiver<TMsg>) {
        while let Some(msg) = rx.recv().await {
            match msg {
                TMsg::SetState(v, reply) => {
                    self.state = v;
                    let _ = reply.send(self.instance_id);
                }
                TMsg::GetState(reply) => {
                    let _ = reply.send((self.instance_id, self.state));
                }
                TMsg::Ping(reply) => {
                    let _ = reply.send(self.instance_id);
                }
                TMsg::Hold { entered, release } => {
                    entered.notify_one();
                    release.notified().await;
                }
                TMsg::NoOp => {}
                TMsg::Panic => {
                    panic!("{INTENTIONAL_PANIC_MSG}");
                }
                TMsg::WorkAsk(id, reply) => {
                    self.tracker.record_handled(id, self.instance_id);
                    let _ = reply.send(self.instance_id);
                }
                TMsg::WorkTell(id) => {
                    self.tracker.record_handled(id, self.instance_id);
                }
                TMsg::ProbeAsk(reply) => {
                    let _ = reply.send(self.instance_id);
                }
                TMsg::ProbeTell => {
                    self.tracker.record_probe_tell(self.instance_id);
                }
            }
        }
    }
}

struct SupervisorResult {
    panics_caught: usize,
    stopped_due_to_limit: bool,
}

fn spawn_tokio_supervisor(
    mut rx: mpsc::Receiver<TMsg>,
    max_panics: usize,
    starts: Arc<AtomicU32>,
    tracker_slot: Arc<std::sync::Mutex<Arc<BatchTracker>>>,
) -> tokio::task::JoinHandle<SupervisorResult> {
    tokio::spawn(async move {
        let mut panics_caught = 0usize;
        let mut stopped_due_to_limit = false;
        loop {
            let inst_id = starts.fetch_add(1, Ordering::SeqCst) + 1;
            let tracker = tracker_slot.lock().unwrap().clone();
            let mut worker = PlainWorker::new(inst_id, tracker);
            let res = AssertUnwindSafe(worker.run(&mut rx)).catch_unwind().await;
            match res {
                Ok(()) => break,
                Err(_) => {
                    panics_caught += 1;
                    if panics_caught > max_panics {
                        stopped_due_to_limit = true;
                        drop(rx);
                        break;
                    }
                    // Otherwise build a fresh worker and keep using the same `rx`.
                }
            }
        }
        SupervisorResult {
            panics_caught,
            stopped_due_to_limit,
        }
    })
}


async fn execute_batch_on_channel(
    tx: &mpsc::Sender<TMsg>,
    starts: &AtomicU32,
    tracker: &BatchTracker,
    old_instance_id: u32,
    send_panic: bool,
    expect_terminal_stop: bool,
) -> TrialRecord {
    // Mutate state to 42 on old_instance_id
    let (st_tx, st_rx) = oneshot::channel();
    tx.send(TMsg::SetState(MUTATED_STATE, st_tx)).await.unwrap();
    let inst = st_rx.await.unwrap();
    assert_eq!(inst, old_instance_id);

    // Hold old_instance_id
    let hold_entered = Arc::new(Notify::new());
    let hold_release = Arc::new(Notify::new());
    tx.send(TMsg::Hold {
        entered: hold_entered.clone(),
        release: hold_release.clone(),
    })
    .await
    .unwrap();
    hold_entered.notified().await;
    assert_eq!(tx.max_capacity() - tx.capacity(), 0);

    // Enqueue Panic or NoOp
    if send_panic {
        tx.send(TMsg::Panic).await.unwrap();
    } else {
        tx.send(TMsg::NoOp).await.unwrap();
    }

    // Enqueue 6 waiting messages
    let mut send_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    let mut ask_rxs: Vec<(usize, oneshot::Receiver<u32>)> = Vec::new();
    for id in 0..BATCH_LEN {
        if id % 2 == 0 {
            let (rtx, rrx) = oneshot::channel();
            match tx.send(TMsg::WorkAsk(id, rtx)).await {
                Ok(()) => ask_rxs.push((id, rrx)),
                Err(_) => send_errs[id] = Some("mpsc::SendError".to_string()),
            }
        } else if tx.send(TMsg::WorkTell(id)).await.is_err() {
            send_errs[id] = Some("mpsc::SendError".to_string());
        }
    }
    assert_eq!(tx.max_capacity() - tx.capacity(), 1 + BATCH_LEN);

    // Release hold
    hold_release.notify_one();

    // Wait for settlement
    if expect_terminal_stop {
        // Wait until channel closes (supervisor drops rx)
        let _ = tokio::time::timeout(Duration::from_secs(2), tx.closed()).await;
    } else {
        // Send fence Ping; will be answered by instance old_instance_id (if no panic) or old_instance_id + 1 (if restarted)
        let (ptx, prx) = oneshot::channel();
        let _ = tx.send(TMsg::Ping(ptx)).await;
        let _ = tokio::time::timeout(Duration::from_secs(2), prx).await;
    }

    // Collect ask outcomes
    let mut ask_reply_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    for (id, rx) in ask_rxs {
        match tokio::time::timeout(Duration::from_millis(300), rx).await {
            Ok(Ok(_inst)) => {}
            Ok(Err(_)) => ask_reply_errs[id] = Some("oneshot::RecvError".to_string()),
            Err(_) => ask_reply_errs[id] = Some("HarnessReplyTimeout".to_string()),
        }
    }

    // Test pre-panic Sender handle (with reply and without reply)
    let pre_handle_ask = {
        let (ptx, prx) = oneshot::channel();
        match tx.send(TMsg::ProbeAsk(ptx)).await {
            Err(_) => "SendErr(ChannelClosed)".to_string(),
            Ok(()) => match tokio::time::timeout(Duration::from_millis(300), prx).await {
                Ok(Ok(inst)) => format!("Ok(inst={inst})"),
                Ok(Err(_)) => "RecvErr(SenderDropped)".to_string(),
                Err(_) => "HarnessReplyTimeout".to_string(),
            },
        }
    };

    let pre_handle_tell_send = match tx.send(TMsg::ProbeTell).await {
        Ok(()) => "Ok".to_string(),
        Err(_) => "SendErr(ChannelClosed)".to_string(),
    };

    let state_after = {
        let (gtx, grx) = oneshot::channel();
        match tx.send(TMsg::GetState(gtx)).await {
            Err(_) => "SendErr(ChannelClosed)".to_string(),
            Ok(()) => match tokio::time::timeout(Duration::from_millis(300), grx).await {
                Ok(Ok((inst, val))) => format!("Ok(inst={inst},val={val})"),
                Ok(Err(_)) => "RecvErr(SenderDropped)".to_string(),
                Err(_) => "HarnessReplyTimeout".to_string(),
            },
        }
    };

    let pre_handle_tell_handled_by = tracker.probe_tell_handled_by.load(Ordering::SeqCst);

    let (
        old_handled_ask,
        old_handled_tell,
        new_handled_ask,
        new_handled_tell,
        sender_err_ask,
        sender_err_tell,
        vanished_ask,
        vanished_tell,
        error_variants,
    ) = classify_batch(tracker, old_instance_id, &send_errs, &ask_reply_errs);

    let starts_count = starts.load(Ordering::SeqCst);
    let recovery_note = if expect_terminal_stop {
        format!("supervisor_stopped(channel_closed={})", tx.is_closed())
    } else if send_panic {
        "same_mpsc_Sender_reaches_new_instance".to_string()
    } else {
        "no_restart_needed".to_string()
    };

    TrialRecord {
        old_handled_ask,
        old_handled_tell,
        new_handled_ask,
        new_handled_tell,
        sender_err_ask,
        sender_err_tell,
        vanished_ask,
        vanished_tell,
        error_variants,
        pre_handle_ask,
        pre_handle_tell_send,
        pre_handle_tell_handled_by,
        recovery_note,
        state_after,
        starts_count,
        extra_note: format!("channel_closed={}", tx.is_closed()),
    }
}

async fn run_t_single_trial(max_panics: usize, send_panic: bool) -> TrialRecord {
    let (tx, rx) = mpsc::channel(MAILBOX_CAP);
    let starts = Arc::new(AtomicU32::new(0));
    let tracker = Arc::new(BatchTracker::new());
    let tracker_slot = Arc::new(std::sync::Mutex::new(tracker.clone()));

    let jh = spawn_tokio_supervisor(rx, max_panics, starts.clone(), tracker_slot);
    let expect_stop = send_panic && max_panics == 0;
    let rec = execute_batch_on_channel(&tx, &starts, &tracker, 1, send_panic, expect_stop).await;

    drop(tx);
    let sup_res = tokio::time::timeout(Duration::from_secs(2), jh)
        .await
        .expect("supervisor join timeout")
        .expect("supervisor task panicked");
    assert_eq!(sup_res.stopped_due_to_limit, expect_stop);
    rec
}

async fn run_t_threshold_trial() -> (TrialRecord, TrialRecord) {
    // N = 3: panics 1, 2, 3 restart; panic 4 stops supervisor for good.
    let (tx, rx) = mpsc::channel(MAILBOX_CAP);
    let starts = Arc::new(AtomicU32::new(0));
    let tracker_nth = Arc::new(BatchTracker::new());
    let tracker_slot = Arc::new(std::sync::Mutex::new(tracker_nth.clone()));

    let jh = spawn_tokio_supervisor(rx, MAX_PANICS_N, starts.clone(), tracker_slot.clone());

    // Drive panics 1 and 2 (instances 1 -> 2 -> 3)
    for expected_after in [2u32, 3u32] {
        tx.send(TMsg::Panic).await.unwrap();
        let (ptx, prx) = oneshot::channel();
        tx.send(TMsg::Ping(ptx)).await.unwrap();
        let inst = prx.await.unwrap();
        assert_eq!(inst, expected_after);
    }

    // N-th panic (panic 3, on instance 3 -> must restart to instance 4)
    // Reset tracker_nth just in case (nothing wrote to it during panics 1 and 2)
    let rec_nth = execute_batch_on_channel(&tx, &starts, &tracker_nth, 3, true, false).await;

    // Now instance 4 is running with tracker_nth; install a fresh tracker by... wait:
    // instance 4 ALREADY holds a clone of tracker_nth! So clear tracker_nth atomics before (N+1)-th panic!
    for slot in &tracker_nth.handled_by {
        slot.store(0, Ordering::SeqCst);
    }
    tracker_nth.probe_tell_handled_by.store(0, Ordering::SeqCst);

    // (N+1)-th panic (panic 4, on instance 4 -> must stop for good!)
    let mut rec_next = execute_batch_on_channel(&tx, &starts, &tracker_nth, 4, true, true).await;

    let sup_res = tokio::time::timeout(Duration::from_secs(2), jh)
        .await
        .expect("supervisor did not exit after (N+1)-th panic")
        .expect("supervisor task panicked");
    assert!(sup_res.stopped_due_to_limit);
    assert_eq!(sup_res.panics_caught, MAX_PANICS_N + 1);
    rec_next.extra_note = format!(
        "panics_caught={},stopped_due_to_limit={},channel_closed={}",
        sup_res.panics_caught,
        sup_res.stopped_due_to_limit,
        tx.is_closed()
    );

    (rec_nth, rec_next)
}

pub async fn run_t_controls(trials: usize) {
    println!("=== K08 PART T CONTROLS (trials={trials}) ===");
    let mut absent = Vec::with_capacity(trials);
    for _ in 0..trials {
        absent.push(run_t_single_trial(MAX_PANICS_N, false).await);
    }
    print_case_summary("CONTROL_T_ABSENT", &absent);

    let mut present = Vec::with_capacity(trials);
    for _ in 0..trials {
        present.push(run_t_single_trial(0, true).await);
    }
    print_case_summary("CONTROL_T_PRESENT_N0", &present);
}

pub async fn run_part_t(trials: usize) {
    println!("=== K08 PART T: PLAIN TOKIO (N={MAX_PANICS_N}, trials={trials}) ===");
    let mut t1 = Vec::with_capacity(trials);
    for _ in 0..trials {
        t1.push(run_t_single_trial(MAX_PANICS_N, true).await);
    }
    print_case_summary("T_FIRST_PANIC", &t1);

    let mut t_nth = Vec::with_capacity(trials);
    let mut t_next = Vec::with_capacity(trials);
    for _ in 0..trials {
        let (r_nth, r_next) = run_t_threshold_trial().await;
        t_nth.push(r_nth);
        t_next.push(r_next);
    }
    print_case_summary("T_NTH_PANIC_3", &t_nth);
    print_case_summary("T_NEXT_PANIC_4", &t_next);
}
