use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering, compiler_fence};

use duckdb::types::{TimeUnit, ToSqlOutput, ValueRef};
use duckdb::{Connection, Result as DuckResult, ToSql, appender_params_from_iter};
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use rkyv::{Archive, Serialize};

const WARMUP_ROWS: usize = 300;
const COUNTED_ROWS: usize = 3000;
const DOUBT_SHORT_ROWS: usize = 1002;
const HIST_SLOTS: usize = 32;

struct HistSlot {
    kind: AtomicU8, // 0=empty, 1=alloc, 2=alloc_zeroed, 3=realloc_new
    size: AtomicUsize,
    count: AtomicU64,
}

impl HistSlot {
    const fn new() -> Self {
        Self {
            kind: AtomicU8::new(0),
            size: AtomicUsize::new(0),
            count: AtomicU64::new(0),
        }
    }
}

struct CountingAlloc;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static ALLOC_ZEROED_CALLS: AtomicU64 = AtomicU64::new(0);
static ALLOC_ZEROED_BYTES: AtomicU64 = AtomicU64::new(0);
static REALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static REALLOC_OLD_BYTES: AtomicU64 = AtomicU64::new(0);
static REALLOC_NEW_BYTES: AtomicU64 = AtomicU64::new(0);
static DEALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static DEALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static HIST_OVERFLOW: AtomicU64 = AtomicU64::new(0);
static HIST: [HistSlot; HIST_SLOTS] = [const { HistSlot::new() }; HIST_SLOTS];

#[inline]
fn record_hist(kind: u8, size: usize) {
    for slot in &HIST {
        let k = slot.kind.load(Ordering::Relaxed);
        if k == kind && slot.size.load(Ordering::Relaxed) == size {
            slot.count.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if k == 0 {
            if slot
                .kind
                .compare_exchange(0, 255, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                slot.size.store(size, Ordering::Relaxed);
                slot.count.store(1, Ordering::Relaxed);
                slot.kind.store(kind, Ordering::Release);
                return;
            }
        }
    }
    HIST_OVERFLOW.fetch_add(1, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            record_hist(1, layout.size());
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_ZEROED_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_ZEROED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            record_hist(2, layout.size());
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            REALLOC_OLD_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            REALLOC_NEW_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
            record_hist(3, new_size);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING.load(Ordering::Relaxed) {
            DEALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            DEALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[derive(Clone, Debug)]
struct AllocSnapshot {
    alloc_calls: u64,
    alloc_bytes: u64,
    alloc_zeroed_calls: u64,
    alloc_zeroed_bytes: u64,
    realloc_calls: u64,
    realloc_old_bytes: u64,
    realloc_new_bytes: u64,
    dealloc_calls: u64,
    dealloc_bytes: u64,
    hist: Vec<(u8, usize, u64)>,
    hist_overflow: u64,
}

impl AllocSnapshot {
    fn total_alloc_calls(&self) -> u64 {
        self.alloc_calls + self.alloc_zeroed_calls
    }

    fn total_alloc_bytes(&self) -> u64 {
        self.alloc_bytes + self.alloc_zeroed_bytes
    }

    fn hist_summary(&self) -> String {
        let mut items: Vec<String> = self
            .hist
            .iter()
            .map(|&(k, sz, cnt)| {
                let tag = match k {
                    1 => "a",
                    2 => "z",
                    3 => "r",
                    _ => "?",
                };
                format!("{tag}:{sz}x{cnt}")
            })
            .collect();
        if self.hist_overflow > 0 {
            items.push(format!("overflow:{}", self.hist_overflow));
        }
        items.join(",")
    }
}

fn reset_counters() {
    COUNTING.store(false, Ordering::SeqCst);
    compiler_fence(Ordering::SeqCst);
    ALLOC_CALLS.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    ALLOC_ZEROED_CALLS.store(0, Ordering::Relaxed);
    ALLOC_ZEROED_BYTES.store(0, Ordering::Relaxed);
    REALLOC_CALLS.store(0, Ordering::Relaxed);
    REALLOC_OLD_BYTES.store(0, Ordering::Relaxed);
    REALLOC_NEW_BYTES.store(0, Ordering::Relaxed);
    DEALLOC_CALLS.store(0, Ordering::Relaxed);
    DEALLOC_BYTES.store(0, Ordering::Relaxed);
    HIST_OVERFLOW.store(0, Ordering::Relaxed);
    for slot in &HIST {
        slot.kind.store(0, Ordering::Relaxed);
        slot.size.store(0, Ordering::Relaxed);
        slot.count.store(0, Ordering::Relaxed);
    }
    compiler_fence(Ordering::SeqCst);
}

#[inline(never)]
fn enable_counting() {
    compiler_fence(Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    compiler_fence(Ordering::SeqCst);
}

#[inline(never)]
fn disable_counting() {
    compiler_fence(Ordering::SeqCst);
    COUNTING.store(false, Ordering::SeqCst);
    compiler_fence(Ordering::SeqCst);
}

fn take_snapshot() -> AllocSnapshot {
    disable_counting();
    let mut hist = Vec::new();
    for slot in &HIST {
        let k = slot.kind.load(Ordering::Acquire);
        if k == 1 || k == 2 || k == 3 {
            hist.push((
                k,
                slot.size.load(Ordering::Relaxed),
                slot.count.load(Ordering::Relaxed),
            ));
        }
    }
    hist.sort_by_key(|&(k, sz, _)| (k, sz));
    AllocSnapshot {
        alloc_calls: ALLOC_CALLS.load(Ordering::Relaxed),
        alloc_bytes: ALLOC_BYTES.load(Ordering::Relaxed),
        alloc_zeroed_calls: ALLOC_ZEROED_CALLS.load(Ordering::Relaxed),
        alloc_zeroed_bytes: ALLOC_ZEROED_BYTES.load(Ordering::Relaxed),
        realloc_calls: REALLOC_CALLS.load(Ordering::Relaxed),
        realloc_old_bytes: REALLOC_OLD_BYTES.load(Ordering::Relaxed),
        realloc_new_bytes: REALLOC_NEW_BYTES.load(Ordering::Relaxed),
        dealloc_calls: DEALLOC_CALLS.load(Ordering::Relaxed),
        dealloc_bytes: DEALLOC_BYTES.load(Ordering::Relaxed),
        hist,
        hist_overflow: HIST_OVERFLOW.load(Ordering::Relaxed),
    }
}

fn print_alloc_line(prefix: &str, rows: usize, snap: &AllocSnapshot) {
    let r = rows as f64;
    let tot_allocs = snap.total_alloc_calls();
    let tot_alloc_bytes = snap.total_alloc_bytes();
    let realloc_delta = snap.realloc_new_bytes as i64 - snap.realloc_old_bytes as i64;
    println!(
        "{prefix} rows={rows} alloc_per_row={:.6} alloc_zeroed_per_row={:.6} realloc_per_row={:.6} alloc_bytes_per_row={:.3} realloc_new_bytes_per_row={:.3} realloc_delta_bytes_per_row={:.3} tot_allocs={tot_allocs} tot_reallocs={} tot_deallocs={} tot_alloc_bytes={tot_alloc_bytes} tot_realloc_new_bytes={} tot_realloc_old_bytes={} tot_dealloc_bytes={} hist=[{}]",
        tot_allocs as f64 / r,
        snap.alloc_zeroed_calls as f64 / r,
        snap.realloc_calls as f64 / r,
        tot_alloc_bytes as f64 / r,
        snap.realloc_new_bytes as f64 / r,
        realloc_delta as f64 / r,
        snap.realloc_calls,
        snap.dealloc_calls,
        snap.realloc_new_bytes,
        snap.realloc_old_bytes,
        snap.dealloc_bytes,
        snap.hist_summary()
    );
}

#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
#[rkyv(derive(Debug))]
enum RowValue {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    Str(String),
    Bytes(Vec<u8>),
    Timestamp(i64),
}

#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
#[rkyv(derive(Debug))]
struct Message {
    producer_id: u32,
    schema_id: u32,
    timestamp: i64,
    tags: Vec<(String, String)>,
    values: Vec<RowValue>,
}

fn build_values(ncols: usize, row_idx: usize) -> Vec<RowValue> {
    let c0 = RowValue::I64(1_000_000 + row_idx as i64);
    let c1 = RowValue::Bool(row_idx % 2 == 0);
    let c2 = RowValue::F64(123.5 + (row_idx as f64) * 0.25);
    let c3 = RowValue::Timestamp(1_700_000_000_000_000 + (row_idx as i64) * 1000);
    let s19 = format!("alpha_{row_idx:013}");
    debug_assert_eq!(s19.len(), 19);
    let c4 = RowValue::Str(s19);
    let c5 = RowValue::Bytes(vec![
        (row_idx & 0xff) as u8,
        ((row_idx >> 8) & 0xff) as u8,
        0xA1,
        0xB2,
        0xC3,
        0xD4,
    ]);
    let c6 = if row_idx % 3 == 0 {
        RowValue::Null
    } else {
        let s13 = format!("beta_{row_idx:08}");
        debug_assert_eq!(s13.len(), 13);
        RowValue::Str(s13)
    };

    match ncols {
        4 => vec![c0, c1, c2, c4],
        7 => vec![c0, c1, c2, c3, c4, c5, c6],
        8 => vec![c0, c1, c2, c3, c4, c5, c6, RowValue::I64(row_idx as i64 * 7)],
        10 => {
            let extra_s19 = format!("gamma_{row_idx:013}");
            debug_assert_eq!(extra_s19.len(), 19);
            vec![
                c0,
                c1,
                c2,
                c3,
                c4,
                c5,
                c6,
                RowValue::I64(row_idx as i64 * 7),
                RowValue::Str(extra_s19),
                RowValue::F64(-42.125 + (row_idx as f64) * 0.5),
            ]
        }
        _ => panic!("unsupported column count {ncols}"),
    }
}

fn create_table_sql(ncols: usize) -> &'static str {
    match ncols {
        4 => "CREATE TABLE t (c0 BIGINT, c1 BOOLEAN, c2 DOUBLE, c3 VARCHAR)",
        7 => "CREATE TABLE t (c0 BIGINT, c1 BOOLEAN, c2 DOUBLE, c3 TIMESTAMP, c4 VARCHAR, c5 BLOB, c6 VARCHAR)",
        8 => "CREATE TABLE t (c0 BIGINT, c1 BOOLEAN, c2 DOUBLE, c3 TIMESTAMP, c4 VARCHAR, c5 BLOB, c6 VARCHAR, c7 BIGINT)",
        10 => "CREATE TABLE t (c0 BIGINT, c1 BOOLEAN, c2 DOUBLE, c3 TIMESTAMP, c4 VARCHAR, c5 BLOB, c6 VARCHAR, c7 BIGINT, c8 VARCHAR, c9 DOUBLE)",
        _ => panic!("unsupported column count {ncols}"),
    }
}

fn build_message(ncols: usize, row_idx: usize) -> Message {
    Message {
        producer_id: 0x1234_5678u32.wrapping_add(row_idx as u32),
        schema_id: ncols as u32,
        timestamp: 1_700_000_000_000_000 + row_idx as i64,
        tags: vec![
            ("env".to_string(), "prod".to_string()),
            ("region".to_string(), "us-east-1".to_string()),
        ],
        values: build_values(ncols, row_idx),
    }
}

fn build_archived_rows(ncols: usize, count: usize) -> Vec<AlignedVec<16>> {
    (0..count)
        .map(|i| {
            let msg = build_message(ncols, i);
            rkyv::to_bytes::<RkyvError>(&msg).expect("rkyv serialize failed")
        })
        .collect()
}

#[inline]
fn archived_to_sql_output(v: &ArchivedRowValue) -> ToSqlOutput<'_> {
    match v {
        ArchivedRowValue::Null => ToSqlOutput::Borrowed(ValueRef::Null),
        ArchivedRowValue::Bool(b) => ToSqlOutput::Borrowed(ValueRef::Boolean(*b)),
        ArchivedRowValue::I64(i) => ToSqlOutput::Borrowed(ValueRef::BigInt(i.to_native())),
        ArchivedRowValue::F64(f) => ToSqlOutput::Borrowed(ValueRef::Double(f.to_native())),
        ArchivedRowValue::Str(s) => ToSqlOutput::Borrowed(ValueRef::Text(s.as_bytes())),
        ArchivedRowValue::Bytes(b) => ToSqlOutput::Borrowed(ValueRef::Blob(b.as_slice())),
        ArchivedRowValue::Timestamp(ts) => {
            ToSqlOutput::Borrowed(ValueRef::Timestamp(TimeUnit::Microsecond, ts.to_native()))
        }
    }
}

#[derive(Copy, Clone)]
struct BorrowedVal<'a>(&'a ArchivedRowValue);

impl ToSql for BorrowedVal<'_> {
    #[inline]
    fn to_sql(&self) -> DuckResult<ToSqlOutput<'_>> {
        Ok(archived_to_sql_output(self.0))
    }
}

fn assert_exact_size<I: ExactSizeIterator>(_: &I) {}

fn read_and_borrow_all(buf: &[u8]) {
    let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf).expect("valid archived message");
    black_box(archived.producer_id.to_native());
    black_box(archived.schema_id.to_native());
    black_box(archived.timestamp.to_native());
    for pair in archived.tags.iter() {
        black_box(pair.0.as_str());
        black_box(pair.1.as_str());
    }
    for val in archived.values.iter() {
        match val {
            ArchivedRowValue::Null => {
                black_box(0u8);
            }
            ArchivedRowValue::Bool(b) => {
                black_box(*b);
            }
            ArchivedRowValue::I64(i) => {
                black_box(i.to_native());
            }
            ArchivedRowValue::F64(f) => {
                black_box(f.to_native());
            }
            ArchivedRowValue::Str(s) => {
                black_box(s.as_str());
            }
            ArchivedRowValue::Bytes(b) => {
                black_box(b.as_slice());
            }
            ArchivedRowValue::Timestamp(ts) => {
                black_box(ts.to_native());
            }
        }
    }
}

fn run_controls(run: usize) {
    // Negative control: pure stack/slice read
    let plain_data: Vec<(u64, bool, f64, [u8; 6])> = (0..COUNTED_ROWS)
        .map(|i| (i as u64, i % 2 == 0, i as f64 * 0.5, [1, 2, 3, 4, 5, 6]))
        .collect();
    reset_counters();
    enable_counting();
    for item in &plain_data {
        black_box(item.0);
        black_box(item.1);
        black_box(item.2);
        black_box(&item.3[..]);
    }
    let snap = take_snapshot();
    print_alloc_line(&format!("CONTROL run={run} case=neg_stack_read"), COUNTED_ROWS, &snap);
    assert_eq!(snap.total_alloc_calls(), 0, "neg control must make 0 allocs");
    assert_eq!(snap.realloc_calls, 0, "neg control must make 0 reallocs");

    // Positive control 1: 1 alloc of 64 bytes per iter
    reset_counters();
    enable_counting();
    for i in 0..COUNTED_ROWS {
        let mut v = Vec::<u8>::with_capacity(64);
        v.push((i & 0xff) as u8);
        black_box(&v);
        drop(v);
    }
    let snap = take_snapshot();
    print_alloc_line(&format!("CONTROL run={run} case=pos_alloc_64b"), COUNTED_ROWS, &snap);
    assert_eq!(snap.total_alloc_calls(), COUNTED_ROWS as u64);
    assert_eq!(snap.realloc_calls, 0);
    assert_eq!(snap.total_alloc_bytes(), (COUNTED_ROWS * 64) as u64);

    // Positive control 2: 1 alloc of 16 bytes + 1 realloc to 64 bytes per iter
    reset_counters();
    enable_counting();
    for i in 0..COUNTED_ROWS {
        let mut v = Vec::<u8>::with_capacity(16);
        v.push((i & 0xff) as u8);
        black_box(&v);
        v.reserve_exact(63); // len=1 + 63 => capacity 64
        v.push(0x42);
        black_box(&v);
        drop(v);
    }
    let snap = take_snapshot();
    print_alloc_line(
        &format!("CONTROL run={run} case=pos_realloc_16_to_64b"),
        COUNTED_ROWS,
        &snap,
    );
    assert_eq!(snap.total_alloc_calls(), COUNTED_ROWS as u64);
    assert_eq!(snap.realloc_calls, COUNTED_ROWS as u64);
    assert_eq!(snap.total_alloc_bytes(), (COUNTED_ROWS * 16) as u64);
    assert_eq!(snap.realloc_new_bytes, (COUNTED_ROWS * 64) as u64);
}

fn run_part_a(run: usize, ncols: usize, rows: &[AlignedVec<16>], counted: usize) {
    // Warmup
    for buf in &rows[..WARMUP_ROWS] {
        read_and_borrow_all(buf.as_slice());
    }
    reset_counters();
    enable_counting();
    for buf in &rows[WARMUP_ROWS..WARMUP_ROWS + counted] {
        read_and_borrow_all(buf.as_slice());
    }
    let snap = take_snapshot();
    print_alloc_line(
        &format!("PART_A run={run} ncols={ncols} stage=read_borrow"),
        counted,
        &snap,
    );
}

fn open_db(db_path: Option<&std::path::Path>, ncols: usize) -> Connection {
    let conn = match db_path {
        Some(p) => {
            let _ = std::fs::remove_file(p);
            Connection::open(p).expect("open file db")
        }
        None => Connection::open_in_memory().expect("open in-memory db"),
    };
    conn.execute_batch(create_table_sql(ncols))
        .expect("create table");
    conn
}

fn verify_row_count(conn: &Connection, expected: usize) {
    let cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
        .expect("count query");
    assert_eq!(cnt as usize, expected, "row count mismatch in DuckDB");
}

fn run_part_b_for_ncols<const K: usize>(
    run: usize,
    rows: &[AlignedVec<16>],
    counted: usize,
    label_prefix: &str,
    db_path: Option<&std::path::Path>,
) where
    for<'a> [ToSqlOutput<'a>; K]: duckdb::AppenderParams,
    for<'a> [BorrowedVal<'a>; K]: duckdb::AppenderParams,
{
    let warmup = &rows[..WARMUP_ROWS];
    let target = &rows[WARMUP_ROWS..WARMUP_ROWS + counted];

    // ------------------------------------------------------------------
    // Variant 1: appender_params_from_iter with ToSqlOutput<'_>
    // ------------------------------------------------------------------
    {
        // prep_only
        for buf in warmup {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let iter = archived.values.iter().map(archived_to_sql_output);
            assert_exact_size(&iter);
            black_box(appender_params_from_iter(iter));
        }
        reset_counters();
        enable_counting();
        for buf in target {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let iter = archived.values.iter().map(archived_to_sql_output);
            black_box(appender_params_from_iter(iter));
        }
        let prep_snap = take_snapshot();
        print_alloc_line(
            &format!("{label_prefix} run={run} ncols={K} style=iter_tosqloutput stage=prep_only"),
            counted,
            &prep_snap,
        );

        // append_only
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let iter = archived.values.iter().map(archived_to_sql_output);
                app.append_row(appender_params_from_iter(iter)).unwrap();
            }
            reset_counters();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let params = appender_params_from_iter(archived.values.iter().map(archived_to_sql_output));
                enable_counting();
                app.append_row(params).unwrap();
                disable_counting();
            }
            let append_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=iter_tosqloutput stage=append_only"),
                counted,
                &append_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);

        // combined
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let iter = archived.values.iter().map(archived_to_sql_output);
                app.append_row(appender_params_from_iter(iter)).unwrap();
            }
            reset_counters();
            enable_counting();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let params = appender_params_from_iter(archived.values.iter().map(archived_to_sql_output));
                app.append_row(params).unwrap();
            }
            let comb_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=iter_tosqloutput stage=combined"),
                counted,
                &comb_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);
    }

    // ------------------------------------------------------------------
    // Variant 2: fixed-size array [ToSqlOutput<'_>; K]
    // ------------------------------------------------------------------
    {
        // prep_only
        for buf in warmup {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let arr: [ToSqlOutput<'_>; K] =
                std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
            black_box(arr);
        }
        reset_counters();
        enable_counting();
        for buf in target {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let arr: [ToSqlOutput<'_>; K] =
                std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
            black_box(arr);
        }
        let prep_snap = take_snapshot();
        print_alloc_line(
            &format!("{label_prefix} run={run} ncols={K} style=array_tosqloutput stage=prep_only"),
            counted,
            &prep_snap,
        );

        // append_only
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [ToSqlOutput<'_>; K] =
                    std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            reset_counters();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [ToSqlOutput<'_>; K] =
                    std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
                enable_counting();
                app.append_row(arr).unwrap();
                disable_counting();
            }
            let append_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=array_tosqloutput stage=append_only"),
                counted,
                &append_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);

        // combined
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [ToSqlOutput<'_>; K] =
                    std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            reset_counters();
            enable_counting();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [ToSqlOutput<'_>; K] =
                    std::array::from_fn(|i| archived_to_sql_output(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            let comb_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=array_tosqloutput stage=combined"),
                counted,
                &comb_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);
    }

    // ------------------------------------------------------------------
    // Variant 3: appender_params_from_iter with 8-byte BorrowedVal<'_>
    // ------------------------------------------------------------------
    {
        // prep_only
        reset_counters();
        enable_counting();
        for buf in target {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let iter = archived.values.iter().map(BorrowedVal);
            assert_exact_size(&iter);
            black_box(appender_params_from_iter(iter));
        }
        let prep_snap = take_snapshot();
        print_alloc_line(
            &format!("{label_prefix} run={run} ncols={K} style=iter_borrowedref stage=prep_only"),
            counted,
            &prep_snap,
        );

        // append_only
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                app.append_row(appender_params_from_iter(archived.values.iter().map(BorrowedVal)))
                    .unwrap();
            }
            reset_counters();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let params = appender_params_from_iter(archived.values.iter().map(BorrowedVal));
                enable_counting();
                app.append_row(params).unwrap();
                disable_counting();
            }
            let append_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=iter_borrowedref stage=append_only"),
                counted,
                &append_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);

        // combined
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                app.append_row(appender_params_from_iter(archived.values.iter().map(BorrowedVal)))
                    .unwrap();
            }
            reset_counters();
            enable_counting();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let params = appender_params_from_iter(archived.values.iter().map(BorrowedVal));
                app.append_row(params).unwrap();
            }
            let comb_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=iter_borrowedref stage=combined"),
                counted,
                &comb_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);
    }

    // ------------------------------------------------------------------
    // Variant 4: fixed-size array [BorrowedVal<'_>; K]
    // ------------------------------------------------------------------
    {
        // prep_only
        reset_counters();
        enable_counting();
        for buf in target {
            let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
            let arr: [BorrowedVal<'_>; K] = std::array::from_fn(|i| BorrowedVal(&archived.values[i]));
            black_box(arr);
        }
        let prep_snap = take_snapshot();
        print_alloc_line(
            &format!("{label_prefix} run={run} ncols={K} style=array_borrowedref stage=prep_only"),
            counted,
            &prep_snap,
        );

        // append_only
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [BorrowedVal<'_>; K] =
                    std::array::from_fn(|i| BorrowedVal(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            reset_counters();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [BorrowedVal<'_>; K] =
                    std::array::from_fn(|i| BorrowedVal(&archived.values[i]));
                enable_counting();
                app.append_row(arr).unwrap();
                disable_counting();
            }
            let append_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=array_borrowedref stage=append_only"),
                counted,
                &append_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);

        // combined
        let conn = open_db(db_path, K);
        {
            let mut app = conn.appender("t").expect("appender");
            for buf in warmup {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [BorrowedVal<'_>; K] =
                    std::array::from_fn(|i| BorrowedVal(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            reset_counters();
            enable_counting();
            for buf in target {
                let archived = rkyv::access::<ArchivedMessage, RkyvError>(buf.as_slice()).unwrap();
                let arr: [BorrowedVal<'_>; K] =
                    std::array::from_fn(|i| BorrowedVal(&archived.values[i]));
                app.append_row(arr).unwrap();
            }
            let comb_snap = take_snapshot();
            app.flush().unwrap();
            print_alloc_line(
                &format!("{label_prefix} run={run} ncols={K} style=array_borrowedref stage=combined"),
                counted,
                &comb_snap,
            );
        }
        verify_row_count(&conn, WARMUP_ROWS + counted);
        drop(conn);
    }

    if let Some(p) = db_path {
        let _ = std::fs::remove_file(p);
        let wal = p.with_extension("duckdb.wal");
        let _ = std::fs::remove_file(wal);
    }
}

fn value_differs(orig: &RowValue, arch: &ArchivedRowValue) -> (bool, bool) {
    // Returns (bit_differs, eq_differs)
    match (orig, arch) {
        (RowValue::Null, ArchivedRowValue::Null) => (false, false),
        (RowValue::Bool(a), ArchivedRowValue::Bool(b)) => (a != b, a != b),
        (RowValue::I64(a), ArchivedRowValue::I64(b)) => {
            let d = *a != b.to_native();
            (d, d)
        }
        (RowValue::F64(a), ArchivedRowValue::F64(b)) => {
            let bn = b.to_native();
            (a.to_bits() != bn.to_bits(), *a != bn)
        }
        (RowValue::Str(a), ArchivedRowValue::Str(b)) => {
            let d = a.as_str() != b.as_str();
            (d, d)
        }
        (RowValue::Bytes(a), ArchivedRowValue::Bytes(b)) => {
            let d = a.as_slice() != b.as_slice();
            (d, d)
        }
        (RowValue::Timestamp(a), ArchivedRowValue::Timestamp(b)) => {
            let d = *a != b.to_native();
            (d, d)
        }
        _ => (true, true),
    }
}

fn message_differs(orig: &Message, arch: &ArchivedMessage) -> (bool, bool) {
    if orig.producer_id != arch.producer_id.to_native()
        || orig.schema_id != arch.schema_id.to_native()
        || orig.timestamp != arch.timestamp.to_native()
        || orig.tags.len() != arch.tags.len()
        || orig.values.len() != arch.values.len()
    {
        return (true, true);
    }
    for (o, a) in orig.tags.iter().zip(arch.tags.iter()) {
        if o.0.as_str() != a.0.as_str() || o.1.as_str() != a.1.as_str() {
            return (true, true);
        }
    }
    let mut bit_diff = false;
    let mut eq_diff = false;
    for (o, a) in orig.values.iter().zip(arch.values.iter()) {
        let (bd, ed) = value_differs(o, a);
        bit_diff |= bd;
        eq_diff |= ed;
    }
    (bit_diff, eq_diff)
}

fn run_part_c(run: usize, label: &str, row_idx: usize) {
    let orig = build_message(7, row_idx);
    let orig_bytes = rkyv::to_bytes::<RkyvError>(&orig).expect("serialize");
    let len = orig_bytes.len();
    let total_bits = len * 8;

    // Control C1 (negative): unmodified message must be accepted with 0 diffs
    let arch0 = rkyv::access::<ArchivedMessage, RkyvError>(orig_bytes.as_slice())
        .expect("unmodified message must pass");
    let (bd0, ed0) = message_differs(&orig, arch0);
    assert!(!bd0 && !ed0, "unmodified message must match original");

    // Control C2 (positive reject): overwrite first byte of "prod" with invalid UTF-8 0x80
    // (Note: rkyv 0.8 uses 0xFF as the inline-string terminator sentinel, so 0xFF at byte 0
    // would turn an inline string into valid ""; 0x80 is a lone UTF-8 continuation byte.)
    let mut bad_utf8 = AlignedVec::<16>::new();
    bad_utf8.extend_from_slice(orig_bytes.as_slice());
    let prod_pos = bad_utf8
        .as_slice()
        .windows(4)
        .position(|w| w == b"prod")
        .expect("find 'prod' bytes");
    bad_utf8[prod_pos] = 0x80;
    let bad_utf8_res = rkyv::access::<ArchivedMessage, RkyvError>(bad_utf8.as_slice());
    assert!(bad_utf8_res.is_err(), "0x80 in UTF-8 string must be rejected");

    // Control C3 (positive silent change): flip LSB of producer_id in buffer
    let pid_le = orig.producer_id.to_le_bytes();
    let mut mut_pid = AlignedVec::<16>::new();
    mut_pid.extend_from_slice(orig_bytes.as_slice());
    let pid_pos = mut_pid
        .as_slice()
        .windows(4)
        .position(|w| w == pid_le)
        .expect("find producer_id bytes");
    mut_pid[pid_pos] ^= 1;
    let pid_arch = rkyv::access::<ArchivedMessage, RkyvError>(mut_pid.as_slice())
        .expect("flipped producer_id must be accepted");
    let (pid_bd, _) = message_differs(&orig, pid_arch);
    assert!(pid_bd, "flipped producer_id must read back differently");

    if run == 1 && label == "nonnull_row1" {
        println!(
            "CONTROL_PART_C run={run} unmodified_accepted=true bad_utf8_rejected=true flipped_producer_id_accepted_and_diff=true"
        );
    }

    let mut rejected = 0usize;
    let mut accepted = 0usize;
    let mut accepted_diff_bits = 0usize;
    let mut accepted_diff_eq = 0usize;
    let mut accepted_same = 0usize;

    let mut work = AlignedVec::<16>::with_capacity(len);
    for byte_idx in 0..len {
        for bit_idx in 0..8 {
            work.clear();
            work.extend_from_slice(orig_bytes.as_slice());
            work[byte_idx] ^= 1u8 << bit_idx;
            match rkyv::access::<ArchivedMessage, RkyvError>(work.as_slice()) {
                Err(_) => rejected += 1,
                Ok(arch) => {
                    accepted += 1;
                    let (bd, ed) = message_differs(&orig, arch);
                    if bd {
                        accepted_diff_bits += 1;
                    } else {
                        accepted_same += 1;
                    }
                    if ed {
                        accepted_diff_eq += 1;
                    }
                }
            }
        }
    }

    assert_eq!(rejected + accepted, total_bits);
    assert_eq!(accepted_diff_bits + accepted_same, accepted);
    println!(
        "PART_C run={run} case={label} msg_bytes={len} total_flips={total_bits} rejected={rejected} accepted={accepted} accepted_different_value_bits={accepted_diff_bits} accepted_different_value_eq={accepted_diff_eq} accepted_same_value={accepted_same}"
    );
}

fn main() {
    let runs: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().expect("invalid runs"))
        .unwrap_or(5);

    println!(
        "CONFIG runs={runs} warmup_rows={WARMUP_ROWS} counted_rows={COUNTED_ROWS} doubt_short_rows={DOUBT_SHORT_ROWS} size_ToSqlOutput={} size_ValueRef={} size_BorrowedVal={} size_ArchivedRowValue={} size_ArchivedMessage={}",
        size_of::<ToSqlOutput<'_>>(),
        size_of::<ValueRef<'_>>(),
        size_of::<BorrowedVal<'_>>(),
        size_of::<ArchivedRowValue>(),
        size_of::<ArchivedMessage>()
    );
    println!(
        "NOTE Rust global_allocator counts only Rust heap allocations/reallocations; DuckDB internal C++ malloc/new allocations are not visible here."
    );

    let total_needed = WARMUP_ROWS + COUNTED_ROWS;
    let rows_4 = build_archived_rows(4, total_needed);
    let rows_7 = build_archived_rows(7, total_needed);
    let rows_8 = build_archived_rows(8, total_needed);
    let rows_10 = build_archived_rows(10, total_needed);

    let tmp_db = std::env::temp_dir().join(format!("k04_doubt_{}.duckdb", std::process::id()));

    for run in 1..=runs {
        println!("=== RUN {run} ===");
        run_controls(run);
        run_part_a(run, 7, &rows_7, COUNTED_ROWS);
        run_part_a(run, 4, &rows_4, COUNTED_ROWS);
        run_part_a(run, 8, &rows_8, COUNTED_ROWS);
        run_part_a(run, 10, &rows_10, COUNTED_ROWS);

        run_part_b_for_ncols::<7>(run, &rows_7, COUNTED_ROWS, "PART_B", None);
        run_part_b_for_ncols::<4>(run, &rows_4, COUNTED_ROWS, "PART_B", None);
        run_part_b_for_ncols::<8>(run, &rows_8, COUNTED_ROWS, "PART_B", None);
        run_part_b_for_ncols::<10>(run, &rows_10, COUNTED_ROWS, "PART_B", None);

        run_part_c(run, "nonnull_row1", 1);
        run_part_c(run, "null_row0", 0);

        if run == 1 {
            println!("=== DOUBT CHECKS (run 1) ===");
            // Doubt 1: N=1002 (< 2048 vector size) vs N=3000 (> 2048)
            run_part_b_for_ncols::<7>(run, &rows_7, DOUBT_SHORT_ROWS, "DOUBT_N1002", None);
            // Doubt 2: On-disk database file vs in-memory
            run_part_b_for_ncols::<7>(run, &rows_7, COUNTED_ROWS, "DOUBT_ONDISK", Some(&tmp_db));
        }
    }

    let _ = std::fs::remove_file(&tmp_db);
    let _ = std::fs::remove_file(tmp_db.with_extension("duckdb.wal"));
}
