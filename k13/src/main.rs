use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use std::time::{Duration, Instant};

use futures_concurrency::prelude::*;
use tokio::runtime::Builder;

// === Custom global allocator for Part C allocation counts ===
struct CountingAlloc;

static COUNTING_ENABLED: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING_ENABLED.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING_ENABLED.load(Ordering::Relaxed) {
            DEALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING_ENABLED.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[derive(Debug, Clone, Copy)]
struct AllocStats {
    allocs: usize,
    reallocs: usize,
    deallocs: usize,
    bytes: usize,
}

impl std::fmt::Display for AllocStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "allocs={} reallocs={} deallocs={} bytes={}",
            self.allocs, self.reallocs, self.deallocs, self.bytes
        )
    }
}

fn measure_allocs<R>(f: impl FnOnce() -> R) -> (R, AllocStats) {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    DEALLOC_CALLS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    COUNTING_ENABLED.store(true, Ordering::SeqCst);
    let out = f();
    COUNTING_ENABLED.store(false, Ordering::SeqCst);
    let stats = AllocStats {
        allocs: ALLOC_CALLS.load(Ordering::SeqCst),
        reallocs: REALLOC_CALLS.load(Ordering::SeqCst),
        deallocs: DEALLOC_CALLS.load(Ordering::SeqCst),
        bytes: ALLOC_BYTES.load(Ordering::SeqCst),
    };
    (out, stats)
}

// === Zero-allocation RawWaker single-thread executor for pure futures-concurrency tests ===
fn flag_waker(flag: &AtomicBool) -> Waker {
    unsafe fn clone_fn(ptr: *const ()) -> RawWaker {
        RawWaker::new(ptr, &VTABLE)
    }
    unsafe fn wake_fn(ptr: *const ()) {
        let f = unsafe { &*(ptr as *const AtomicBool) };
        f.store(true, Ordering::SeqCst);
    }
    unsafe fn wake_by_ref_fn(ptr: *const ()) {
        let f = unsafe { &*(ptr as *const AtomicBool) };
        f.store(true, Ordering::SeqCst);
    }
    unsafe fn drop_fn(_ptr: *const ()) {}

    static VTABLE: RawWakerVTable =
        RawWakerVTable::new(clone_fn, wake_fn, wake_by_ref_fn, drop_fn);
    let raw = RawWaker::new((flag as *const AtomicBool).cast(), &VTABLE);
    unsafe { Waker::from_raw(raw) }
}

fn poll_to_completion_no_alloc<F: Future>(fut: F) -> F::Output {
    let woken = AtomicBool::new(true);
    let waker = flag_waker(&woken);
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        woken.store(false, Ordering::SeqCst);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => {
                assert!(
                    woken.load(Ordering::SeqCst),
                    "non-tokio future returned Pending without waking"
                );
            }
        }
    }
}

fn stats_f64(mut vals: Vec<f64>) -> (f64, f64, f64) {
    assert!(!vals.is_empty());
    vals.sort_by(|a, b| a.total_cmp(b));
    let min = vals[0];
    let max = vals[vals.len() - 1];
    let mid = vals.len() / 2;
    let median = if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        (vals[mid - 1] + vals[mid]) / 2.0
    };
    (min, median, max)
}

// === Part A ===
async fn worker_a(
    idx: usize,
    shared: &u64,
    slot: &mut u64,
    t0_cell: &Cell<Option<Instant>>,
    active: &Cell<usize>,
    max_active: &Cell<usize>,
    spans: &RefCell<Vec<(usize, f64, f64)>>,
) -> Result<(), &'static str> {
    let t0 = t0_cell.get().expect("t0 set before poll");
    let start_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let cur = active.get() + 1;
    active.set(cur);
    if cur > max_active.get() {
        max_active.set(cur);
    }
    tokio::time::sleep(Duration::from_millis(40)).await;
    *slot = *shared + idx as u64;
    let end_ms = t0.elapsed().as_secs_f64() * 1000.0;
    active.set(active.get() - 1);
    spans.borrow_mut().push((idx, start_ms, end_ms));
    Ok(())
}

async fn run_part_a_once() -> (f64, usize, f64, f64) {
    let shared: u64 = 1000;
    let mut slots: Vec<u64> = vec![0; 10];
    let t0_cell = Cell::new(None);
    let active = Cell::new(0usize);
    let max_active = Cell::new(0usize);
    let spans = RefCell::new(Vec::with_capacity(10));

    let futures: Vec<_> = slots
        .iter_mut()
        .enumerate()
        .map(|(idx, slot)| worker_a(idx, &shared, slot, &t0_cell, &active, &max_active, &spans))
        .collect();

    let t0 = Instant::now();
    t0_cell.set(Some(t0));
    let res: Result<Vec<()>, &'static str> = futures.try_join().await;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(res.is_ok());

    for (idx, &val) in slots.iter().enumerate() {
        assert_eq!(val, shared + idx as u64, "slot {idx} value mismatch");
    }
    let sp = spans.borrow();
    let max_start_ms = sp.iter().map(|x| x.1).fold(0.0f64, f64::max);
    let min_end_ms = sp.iter().map(|x| x.2).fold(f64::INFINITY, f64::min);
    (elapsed_ms, max_active.get(), max_start_ms, min_end_ms)
}

async fn run_control_a_sequential() -> (f64, usize) {
    let shared: u64 = 1000;
    let mut slots: Vec<u64> = vec![0; 10];
    let t0_cell = Cell::new(None);
    let active = Cell::new(0usize);
    let max_active = Cell::new(0usize);
    let spans = RefCell::new(Vec::with_capacity(10));

    let futures: Vec<_> = slots
        .iter_mut()
        .enumerate()
        .map(|(idx, slot)| worker_a(idx, &shared, slot, &t0_cell, &active, &max_active, &spans))
        .collect();

    let t0 = Instant::now();
    t0_cell.set(Some(t0));
    for fut in futures {
        fut.await.expect("seq ok");
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    for (idx, &val) in slots.iter().enumerate() {
        assert_eq!(val, shared + idx as u64);
    }
    (elapsed_ms, max_active.get())
}

async fn run_control_a_concurrent_pair() -> (f64, usize) {
    let shared: u64 = 1000;
    let mut slots: Vec<u64> = vec![0; 2];
    let t0_cell = Cell::new(None);
    let active = Cell::new(0usize);
    let max_active = Cell::new(0usize);
    let spans = RefCell::new(Vec::with_capacity(2));

    let (s0, s1) = slots.split_at_mut(1);
    let f0 = worker_a(0, &shared, &mut s0[0], &t0_cell, &active, &max_active, &spans);
    let f1 = worker_a(1, &shared, &mut s1[0], &t0_cell, &active, &max_active, &spans);

    let t0 = Instant::now();
    t0_cell.set(Some(t0));
    let (r0, r1) = tokio::join!(f0, f1);
    r0.unwrap();
    r1.unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(slots, vec![1000, 1001]);
    (elapsed_ms, max_active.get())
}

// === Part B ===
struct DropGuard<'a> {
    idx: usize,
    drop_count: &'a Cell<usize>,
    dropped_indices: &'a RefCell<Vec<usize>>,
}

impl Drop for DropGuard<'_> {
    fn drop(&mut self) {
        self.drop_count.set(self.drop_count.get() + 1);
        self.dropped_indices.borrow_mut().push(self.idx);
    }
}

async fn worker_b(idx: usize, fail_idx: usize, guard: DropGuard<'_>) -> Result<(), &'static str> {
    let _guard = guard;
    if idx == fail_idx {
        tokio::time::sleep(Duration::from_millis(10)).await;
        Err("boom")
    } else {
        tokio::time::sleep(Duration::from_millis(300)).await;
        Ok(())
    }
}

async fn run_part_b_pinned(fail_idx: usize) -> (usize, Vec<usize>, usize, Vec<usize>, f64) {
    let drop_count = Cell::new(0usize);
    let dropped_indices = RefCell::new(Vec::with_capacity(10));

    let futures: Vec<_> = (0..10)
        .map(|idx| {
            let guard = DropGuard {
                idx,
                drop_count: &drop_count,
                dropped_indices: &dropped_indices,
            };
            worker_b(idx, fail_idx, guard)
        })
        .collect();
    assert_eq!(drop_count.get(), 0, "no guards dropped before join");

    let t0 = Instant::now();
    let drops_on_error;
    let indices_on_error;
    {
        let mut join = std::pin::pin!(futures.try_join());
        let res = (&mut join).await;
        assert_eq!(res, Err("boom"));
        drops_on_error = drop_count.get();
        indices_on_error = dropped_indices.borrow().clone();
    } // join itself is destroyed here
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let drops_after_destroy = drop_count.get();
    let indices_after_destroy = dropped_indices.borrow().clone();

    (
        drops_on_error,
        indices_on_error,
        drops_after_destroy,
        indices_after_destroy,
        elapsed_ms,
    )
}

async fn run_part_b_plain(fail_idx: usize) -> (usize, usize, usize, f64) {
    // Subcase 1: read inside same statement before semicolon AND after semicolon
    let drop_count = Cell::new(0usize);
    let dropped_indices = RefCell::new(Vec::with_capacity(10));
    let futures: Vec<_> = (0..10)
        .map(|idx| {
            let guard = DropGuard {
                idx,
                drop_count: &drop_count,
                dropped_indices: &dropped_indices,
            };
            worker_b(idx, fail_idx, guard)
        })
        .collect();
    let t0 = Instant::now();
    let (res, drops_before_semi) = (futures.try_join().await, drop_count.get());
    let drops_after_semi = drop_count.get();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(res, Err("boom"));

    // Subcase 2: plain `let res = futures.try_join().await; let c = drop_count.get();`
    let drop_count2 = Cell::new(0usize);
    let dropped_indices2 = RefCell::new(Vec::with_capacity(10));
    let futures2: Vec<_> = (0..10)
        .map(|idx| {
            let guard = DropGuard {
                idx,
                drop_count: &drop_count2,
                dropped_indices: &dropped_indices2,
            };
            worker_b(idx, fail_idx, guard)
        })
        .collect();
    let res2 = futures2.try_join().await;
    let drops_after_plain_stmt = drop_count2.get();
    assert_eq!(res2, Err("boom"));

    (
        drops_before_semi,
        drops_after_semi,
        drops_after_plain_stmt,
        elapsed_ms,
    )
}

// === Part C helpers ===
struct YieldNTimes {
    remaining: usize,
    val: usize,
}

impl Future for YieldNTimes {
    type Output = Result<usize, ()>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.remaining > 0 {
            self.remaining -= 1;
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(Ok(self.val))
        }
    }
}

// === Part D ===
struct PollCounter<'a, F> {
    idx: usize,
    inner: Pin<Box<F>>,
    polls: &'a RefCell<Vec<usize>>,
    ready_ms: &'a RefCell<Vec<f64>>,
    t0: Instant,
}

impl<F: Future> Future for PollCounter<'_, F> {
    type Output = Result<usize, ()>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.polls.borrow_mut()[self.idx] += 1;
        match self.inner.as_mut().poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(_) => {
                self.ready_ms.borrow_mut()[self.idx] = self.t0.elapsed().as_secs_f64() * 1000.0;
                Poll::Ready(Ok(self.idx))
            }
        }
    }
}

async fn run_part_d_timed(step_ms: u64) -> (Vec<usize>, Vec<f64>) {
    let polls = RefCell::new(vec![0usize; 10]);
    let ready_ms = RefCell::new(vec![0.0f64; 10]);
    let t0 = Instant::now();
    let futures: Vec<_> = (0..10usize)
        .map(|idx| PollCounter {
            idx,
            inner: Box::pin(tokio::time::sleep(Duration::from_millis(
                (idx as u64 + 1) * step_ms,
            ))),
            polls: &polls,
            ready_ms: &ready_ms,
            t0,
        })
        .collect();
    let res = futures.try_join().await.expect("try_join ok");
    assert_eq!(res, (0..10).collect::<Vec<_>>());
    let p = polls.borrow().clone();
    let r = ready_ms.borrow().clone();
    (p, r)
}

struct ControlledFuture {
    idx: usize,
    polls: Rc<RefCell<Vec<usize>>>,
    ready: Rc<RefCell<Vec<bool>>>,
    wakers: Rc<RefCell<Vec<Option<Waker>>>>,
}

impl Future for ControlledFuture {
    type Output = Result<usize, ()>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.polls.borrow_mut()[self.idx] += 1;
        if self.ready.borrow()[self.idx] {
            Poll::Ready(Ok(self.idx))
        } else {
            self.wakers.borrow_mut()[self.idx] = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

fn run_part_d_deterministic() -> Vec<usize> {
    let polls = Rc::new(RefCell::new(vec![0usize; 10]));
    let ready = Rc::new(RefCell::new(vec![false; 10]));
    let wakers: Rc<RefCell<Vec<Option<Waker>>>> = Rc::new(RefCell::new(vec![None; 10]));

    let futures: Vec<_> = (0..10usize)
        .map(|idx| ControlledFuture {
            idx,
            polls: Rc::clone(&polls),
            ready: Rc::clone(&ready),
            wakers: Rc::clone(&wakers),
        })
        .collect();

    let outer_woken = AtomicBool::new(false);
    let outer_waker = flag_waker(&outer_woken);
    let mut cx = Context::from_waker(&outer_waker);

    let mut join = std::pin::pin!(futures.try_join());
    assert!(matches!(join.as_mut().poll(&mut cx), Poll::Pending));

    for k in 0..10usize {
        ready.borrow_mut()[k] = true;
        let w = wakers.borrow_mut()[k]
            .take()
            .expect("future k registered waker");
        outer_woken.store(false, Ordering::SeqCst);
        w.wake();
        assert!(
            outer_woken.load(Ordering::SeqCst),
            "waking future {k} should wake outer join"
        );
        let p = join.as_mut().poll(&mut cx);
        if k < 9 {
            assert!(matches!(p, Poll::Pending));
        } else {
            assert_eq!(p, Poll::Ready(Ok((0..10).collect::<Vec<_>>())));
        }
    }
    let out = polls.borrow().clone();
    out
}

fn main() {
    let mode = if cfg!(feature = "fc-default") {
        "default"
    } else {
        "alloc_only"
    };
    println!("k13_fc_mode: {mode}");
    println!(
        "k13_build_profile: debug_assertions={}",
        cfg!(debug_assertions)
    );
    println!("k13_runtime: current_thread (no tokio::spawn)");

    let rt = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build current_thread runtime");

    // === CONTROLS ===
    println!("\n=== SECTION 1: CONTROLS ===");
    // Control C1 (allocator absent) & C2 (allocator present)
    let (_, alloc_zero) = measure_allocs(|| {
        let mut s = 0u64;
        for i in 0..100u64 {
            s = s.wrapping_add(std::hint::black_box(i));
        }
        std::hint::black_box(s)
    });
    println!("control_c_alloc_absent: {alloc_zero}");
    let (_, alloc_one) = measure_allocs(|| {
        let b = std::hint::black_box(Box::new([0u8; 64]));
        drop(b);
    });
    println!("control_c_alloc_present_64b: {alloc_one}");

    // Control B (absent: unpolled vec = 0; present: drop unpolled vec = 10; single guard = 1)
    {
        let drop_count = Cell::new(0usize);
        let dropped_indices = RefCell::new(Vec::new());
        let futures: Vec<_> = (0..10)
            .map(|idx| {
                let g = DropGuard {
                    idx,
                    drop_count: &drop_count,
                    dropped_indices: &dropped_indices,
                };
                worker_b(idx, 3, g)
            })
            .collect();
        let before_drop = drop_count.get();
        drop(futures);
        let after_drop = drop_count.get();
        let single = DropGuard {
            idx: 99,
            drop_count: &drop_count,
            dropped_indices: &dropped_indices,
        };
        drop(single);
        let after_single = drop_count.get();
        println!(
            "control_b_guards: before_drop={before_drop} after_vec_drop={after_drop} after_single_drop={after_single}"
        );
    }

    // Control D (minimum: 10 ready futures => [1;10]; multi-poll: 3 pendings + 1 ready => 4)
    {
        let polls = RefCell::new(vec![0usize; 10]);
        let ready_ms = RefCell::new(vec![0.0f64; 10]);
        let t0 = Instant::now();
        let futures: Vec<_> = (0..10usize)
            .map(|idx| PollCounter {
                idx,
                inner: Box::pin(std::future::ready(())),
                polls: &polls,
                ready_ms: &ready_ms,
                t0,
            })
            .collect();
        let _ = poll_to_completion_no_alloc(futures.try_join()).unwrap();
        println!("control_d_ready_10: {:?}", polls.borrow());

        let polls1 = RefCell::new(vec![0usize; 1]);
        let ready_ms1 = RefCell::new(vec![0.0f64; 1]);
        let single_fut = PollCounter {
            idx: 0,
            inner: Box::pin(YieldNTimes {
                remaining: 3,
                val: 0,
            }),
            polls: &polls1,
            ready_ms: &ready_ms1,
            t0,
        };
        let _ = poll_to_completion_no_alloc(single_fut).unwrap();
        println!("control_d_yield3_single: {:?}", polls1.borrow());
    }

    rt.block_on(async {
        // Control A negative (sequential) & positive (concurrent pair)
        for r in 1..=3 {
            let (ms, max_a) = run_control_a_sequential().await;
            println!("control_a_sequential run={r} elapsed_ms={ms:.3} max_active={max_a}");
        }
        for r in 1..=3 {
            let (ms, max_a) = run_control_a_concurrent_pair().await;
            println!("control_a_concurrent_pair run={r} elapsed_ms={ms:.3} max_active={max_a}");
        }

        // === PART A ===
        println!("\n=== SECTION 2: PART A (10 stack-borrowing futures, 40 ms sleep, 20 runs) ===");
        let mut a_times = Vec::with_capacity(20);
        let mut all_overlapped = true;
        let mut min_max_active = usize::MAX;
        for r in 1..=20 {
            let (ms, max_a, max_start, min_end) = run_part_a_once().await;
            a_times.push(ms);
            min_max_active = min_max_active.min(max_a);
            let overlapped = max_a == 10 && max_start < min_end;
            if !overlapped {
                all_overlapped = false;
            }
            println!(
                "part_a run={r:02} elapsed_ms={ms:.3} max_active={max_a} max_start_ms={max_start:.3} min_end_ms={min_end:.3} overlap={overlapped}"
            );
        }
        let (amin, amed, amax) = stats_f64(a_times);
        println!(
            "summary_part_a mode={mode} runs=20 min_ms={amin:.3} median_ms={amed:.3} max_ms={amax:.3} min_max_active={min_max_active} all_overlapped={all_overlapped}"
        );

        // === PART B ===
        println!("\n=== SECTION 3: PART B (early error drop counts, 10 runs + idx=2 doubt check) ===");
        for r in 1..=10 {
            let (d_err, idx_err, d_after, idx_after, ms) = run_part_b_pinned(3).await;
            println!(
                "part_b_pinned fail_idx=3 run={r:02} elapsed_ms={ms:.3} drops_on_error={d_err} dropped_on_error={idx_err:?} drops_after_destroy={d_after} dropped_after_destroy={idx_after:?}"
            );
        }
        for r in 1..=10 {
            let (d_before_semi, d_after_semi, d_after_plain, ms) = run_part_b_plain(3).await;
            println!(
                "part_b_plain fail_idx=3 run={r:02} elapsed_ms={ms:.3} drops_before_semi={d_before_semi} drops_after_semi={d_after_semi} drops_after_plain_stmt={d_after_plain}"
            );
        }
        // Doubt check: fail_idx=2 (1-based 3rd)
        {
            let (d_err, idx_err, d_after, idx_after, ms) = run_part_b_pinned(2).await;
            println!(
                "doubt_b_pinned fail_idx=2 elapsed_ms={ms:.3} drops_on_error={d_err} dropped_on_error={idx_err:?} drops_after_destroy={d_after} dropped_after_destroy={idx_after:?}"
            );
            let (d_before_semi, d_after_semi, d_after_plain, ms2) = run_part_b_plain(2).await;
            println!(
                "doubt_b_plain fail_idx=2 elapsed_ms={ms2:.3} drops_before_semi={d_before_semi} drops_after_semi={d_after_semi} drops_after_plain_stmt={d_after_plain}"
            );
        }

        // === PART C (allocation counts) ===
        println!("\n=== SECTION 4: PART C (heap allocation counts per join) ===");
        // Regime 1: 10 immediately-ready non-tokio futures (Vec pre-built outside counting)
        for r in 0..=5 {
            let futures: Vec<_> = (0..10usize)
                .map(|i| std::future::ready(Ok::<usize, ()>(i)))
                .collect();
            let (res, st) = measure_allocs(|| poll_to_completion_no_alloc(futures.try_join()));
            assert_eq!(res.unwrap(), (0..10).collect::<Vec<_>>());
            let label = if r == 0 { "cold" } else { "warm" };
            println!("part_c_alloc_ready10 mode={mode} {label}_run={r} {st}");
        }
        // Regime 2: 10 yielding non-tokio futures (each yields Pending once, then Ready)
        for r in 0..=5 {
            let futures: Vec<_> = (0..10usize)
                .map(|val| YieldNTimes { remaining: 1, val })
                .collect();
            let (res, st) = measure_allocs(|| poll_to_completion_no_alloc(futures.try_join()));
            assert_eq!(res.unwrap(), (0..10).collect::<Vec<_>>());
            let label = if r == 0 { "cold" } else { "warm" };
            println!("part_c_alloc_yield10 mode={mode} {label}_run={r} {st}");
        }
        // Regime 2b: Same yielding join, but separate Vec build vs try_join().await (building Vec inside)
        {
            let (res, st) = measure_allocs(|| {
                let futures: Vec<_> = (0..10usize)
                    .map(|val| YieldNTimes { remaining: 1, val })
                    .collect();
                poll_to_completion_no_alloc(futures.try_join())
            });
            assert_eq!(res.unwrap(), (0..10).collect::<Vec<_>>());
            println!("part_c_alloc_yield10_including_input_vec mode={mode} {st}");
        }
        // Regime 3: 10 tokio::time::sleep(5ms) futures on current-thread runtime
        // Note: cannot await inside synchronous closure, so toggle counters explicitly across .await
        for r in 0..=5 {
            let futures: Vec<_> = (0..10usize)
                .map(|idx| async move {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    Ok::<usize, ()>(idx)
                })
                .collect();
            ALLOC_CALLS.store(0, Ordering::SeqCst);
            REALLOC_CALLS.store(0, Ordering::SeqCst);
            DEALLOC_CALLS.store(0, Ordering::SeqCst);
            ALLOC_BYTES.store(0, Ordering::SeqCst);
            COUNTING_ENABLED.store(true, Ordering::SeqCst);
            let res = futures.try_join().await;
            COUNTING_ENABLED.store(false, Ordering::SeqCst);
            let st = AllocStats {
                allocs: ALLOC_CALLS.load(Ordering::SeqCst),
                reallocs: REALLOC_CALLS.load(Ordering::SeqCst),
                deallocs: DEALLOC_CALLS.load(Ordering::SeqCst),
                bytes: ALLOC_BYTES.load(Ordering::SeqCst),
            };
            assert_eq!(res.unwrap(), (0..10).collect::<Vec<_>>());
            let label = if r == 0 { "cold" } else { "warm" };
            println!("part_c_alloc_tokio_sleep10 mode={mode} {label}_run={r} {st}");
        }

        // === PART D ===
        println!("\n=== SECTION 5: PART D (10 futures ready 5 ms apart, poll counts) ===");
        for r in 1..=10 {
            let (polls, ready_ms) = run_part_d_timed(5).await;
            let total: usize = polls.iter().sum();
            let ready_fmt: Vec<String> = ready_ms.iter().map(|v| format!("{v:.1}")).collect();
            println!(
                "part_d_5ms mode={mode} run={r:02} polls={polls:?} total_polls={total} ready_ms=[{}]",
                ready_fmt.join(", ")
            );
        }
        println!("\n=== SECTION 6: PART D DOUBT CHECKS (20 ms spacing + deterministic driver) ===");
        for r in 1..=3 {
            let (polls, ready_ms) = run_part_d_timed(20).await;
            let total: usize = polls.iter().sum();
            let ready_fmt: Vec<String> = ready_ms.iter().map(|v| format!("{v:.1}")).collect();
            println!(
                "doubt_d_20ms mode={mode} run={r:02} polls={polls:?} total_polls={total} ready_ms=[{}]",
                ready_fmt.join(", ")
            );
        }
        for r in 1..=3 {
            let polls = run_part_d_deterministic();
            let total: usize = polls.iter().sum();
            println!("doubt_d_deterministic mode={mode} run={r:02} polls={polls:?} total_polls={total}");
        }
    });
}
