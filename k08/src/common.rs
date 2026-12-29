use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

pub const BATCH_LEN: usize = 6; // Ask(0), Tell(1), Ask(2), Tell(3), Ask(4), Tell(5)
pub const INTENTIONAL_PANIC_MSG: &str = "k08_intentional_panic";
pub const MUTATED_STATE: u64 = 42;

pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let is_intentional = info
            .payload()
            .downcast_ref::<&str>()
            .is_some_and(|s| *s == INTENTIONAL_PANIC_MSG)
            || info
                .payload()
                .downcast_ref::<String>()
                .is_some_and(|s| s == INTENTIONAL_PANIC_MSG);
        if !is_intentional {
            prev(info);
        }
    }));
}

#[derive(Debug)]
pub struct BatchTracker {
    pub handled_by: [AtomicU32; BATCH_LEN],
    pub probe_tell_handled_by: AtomicU32,
}

impl BatchTracker {
    pub fn new() -> Self {
        Self {
            handled_by: std::array::from_fn(|_| AtomicU32::new(0)),
            probe_tell_handled_by: AtomicU32::new(0),
        }
    }

    pub fn record_handled(&self, id: usize, instance_id: u32) {
        self.handled_by[id].store(instance_id, Ordering::SeqCst);
    }

    pub fn record_probe_tell(&self, instance_id: u32) {
        self.probe_tell_handled_by
            .store(instance_id, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone)]
pub struct TrialRecord {
    pub old_handled_ask: usize,
    pub old_handled_tell: usize,
    pub new_handled_ask: usize,
    pub new_handled_tell: usize,
    pub sender_err_ask: usize,
    pub sender_err_tell: usize,
    pub vanished_ask: usize,
    pub vanished_tell: usize,
    pub error_variants: Vec<String>,
    pub pre_handle_ask: String,
    pub pre_handle_tell_send: String,
    pub pre_handle_tell_handled_by: u32,
    pub recovery_note: String,
    pub state_after: String,
    pub starts_count: u32,
    pub extra_note: String,
}

impl TrialRecord {
    pub fn old_total(&self) -> usize {
        self.old_handled_ask + self.old_handled_tell
    }
    pub fn new_total(&self) -> usize {
        self.new_handled_ask + self.new_handled_tell
    }
    pub fn err_total(&self) -> usize {
        self.sender_err_ask + self.sender_err_tell
    }
    pub fn vanished_total(&self) -> usize {
        self.vanished_ask + self.vanished_tell
    }

    pub fn assert_conservation(&self, label: &str, trial: usize) {
        let sum = self.old_total() + self.new_total() + self.err_total() + self.vanished_total();
        assert_eq!(
            sum, BATCH_LEN,
            "{label} trial {trial}: conservation failed: sum={sum} != {BATCH_LEN} ({self:?})"
        );
    }
}

pub fn classify_batch(
    tracker: &BatchTracker,
    old_instance_id: u32,
    send_errs: &[Option<String>; BATCH_LEN],
    ask_reply_errs: &[Option<String>; BATCH_LEN],
) -> (
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    Vec<String>,
) {
    let mut old_ask = 0;
    let mut old_tell = 0;
    let mut new_ask = 0;
    let mut new_tell = 0;
    let mut err_ask = 0;
    let mut err_tell = 0;
    let mut van_ask = 0;
    let mut van_tell = 0;
    let mut variants = Vec::new();

    for id in 0..BATCH_LEN {
        let is_ask = id % 2 == 0;
        let h = tracker.handled_by[id].load(Ordering::SeqCst);
        if h == old_instance_id {
            if is_ask {
                old_ask += 1;
            } else {
                old_tell += 1;
            }
        } else if h > old_instance_id {
            if is_ask {
                new_ask += 1;
            } else {
                new_tell += 1;
            }
        } else if let Some(ref e) = send_errs[id] {
            if is_ask {
                err_ask += 1;
            } else {
                err_tell += 1;
            }
            variants.push(format!(
                "{}:send:{}",
                if is_ask { "ask" } else { "tell" },
                e
            ));
        } else if let Some(ref e) = ask_reply_errs[id] {
            if is_ask {
                err_ask += 1;
            } else {
                err_tell += 1;
            }
            variants.push(format!(
                "{}:reply:{}",
                if is_ask { "ask" } else { "tell" },
                e
            ));
        } else if is_ask {
            van_ask += 1;
        } else {
            van_tell += 1;
        }
    }

    (
        old_ask, old_tell, new_ask, new_tell, err_ask, err_tell, van_ask, van_tell, variants,
    )
}

pub fn print_case_summary(label: &str, records: &[TrialRecord]) {
    let n = records.len();
    let mut sum_old_ask = 0usize;
    let mut sum_old_tell = 0usize;
    let mut sum_new_ask = 0usize;
    let mut sum_new_tell = 0usize;
    let mut sum_err_ask = 0usize;
    let mut sum_err_tell = 0usize;
    let mut sum_van_ask = 0usize;
    let mut sum_van_tell = 0usize;

    let mut patterns: BTreeMap<(usize, usize, usize, usize), usize> = BTreeMap::new();
    let mut err_variants: BTreeMap<String, usize> = BTreeMap::new();
    let mut pre_ask_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut pre_tell_send_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut pre_tell_handled_counts: BTreeMap<u32, usize> = BTreeMap::new();
    let mut recovery_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut state_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut starts_counts: BTreeMap<u32, usize> = BTreeMap::new();
    let mut extra_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (idx, r) in records.iter().enumerate() {
        r.assert_conservation(label, idx);
        sum_old_ask += r.old_handled_ask;
        sum_old_tell += r.old_handled_tell;
        sum_new_ask += r.new_handled_ask;
        sum_new_tell += r.new_handled_tell;
        sum_err_ask += r.sender_err_ask;
        sum_err_tell += r.sender_err_tell;
        sum_van_ask += r.vanished_ask;
        sum_van_tell += r.vanished_tell;

        *patterns
            .entry((r.old_total(), r.new_total(), r.err_total(), r.vanished_total()))
            .or_insert(0) += 1;
        for v in &r.error_variants {
            *err_variants.entry(v.clone()).or_insert(0) += 1;
        }
        *pre_ask_counts.entry(r.pre_handle_ask.clone()).or_insert(0) += 1;
        *pre_tell_send_counts
            .entry(r.pre_handle_tell_send.clone())
            .or_insert(0) += 1;
        *pre_tell_handled_counts
            .entry(r.pre_handle_tell_handled_by)
            .or_insert(0) += 1;
        *recovery_counts.entry(r.recovery_note.clone()).or_insert(0) += 1;
        *state_counts.entry(r.state_after.clone()).or_insert(0) += 1;
        *starts_counts.entry(r.starts_count).or_insert(0) += 1;
        if !r.extra_note.is_empty() {
            *extra_counts.entry(r.extra_note.clone()).or_insert(0) += 1;
        }
    }

    let sum_old = sum_old_ask + sum_old_tell;
    let sum_new = sum_new_ask + sum_new_tell;
    let sum_err = sum_err_ask + sum_err_tell;
    let sum_van = sum_van_ask + sum_van_tell;
    let total_msgs = n * BATCH_LEN;

    println!(
        "{label}_MSGS trials={n} batch={BATCH_LEN} total_msgs={total_msgs} old={sum_old} (ask={sum_old_ask},tell={sum_old_tell}) new={sum_new} (ask={sum_new_ask},tell={sum_new_tell}) sender_err={sum_err} (ask={sum_err_ask},tell={sum_err_tell}) vanished={sum_van} (ask={sum_van_ask},tell={sum_van_tell})"
    );
    println!("{label}_PATTERNS (old,new,err,van)={patterns:?}");
    if !err_variants.is_empty() {
        println!("{label}_ERR_VARIANTS {err_variants:?}");
    }
    println!(
        "{label}_HANDLE pre_ask={pre_ask_counts:?} pre_tell_send={pre_tell_send_counts:?} pre_tell_handled_by={pre_tell_handled_counts:?} recovery={recovery_counts:?}"
    );
    println!("{label}_STATE starts={starts_counts:?} state_after={state_counts:?}");
    if !extra_counts.is_empty() {
        println!("{label}_EXTRA {extra_counts:?}");
    }
}

pub fn summarize_us(samples: &mut [u128]) -> String {
    if samples.is_empty() {
        return "n=0".to_string();
    }
    samples.sort_unstable();
    let n = samples.len();
    let min = samples[0];
    let med = if n % 2 == 1 {
        samples[n / 2] as f64
    } else {
        (samples[n / 2 - 1] + samples[n / 2]) as f64 / 2.0
    };
    let idx = |p: f64| -> usize { ((n - 1) as f64 * p).round() as usize };
    let p95 = samples[idx(0.95).min(n - 1)];
    let p99 = samples[idx(0.99).min(n - 1)];
    let max = samples[n - 1];
    format!("n={n} min={min}us median={med:.1}us p95={p95}us p99={p99}us max={max}us")
}
