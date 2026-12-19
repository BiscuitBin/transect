use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use arrow_array::{RecordBatch, RecordBatchReader};
use arrow_ipc::reader::StreamReader;
use arrow_ipc::writer::StreamWriter;
use arrow_schema::SchemaRef;
use pyo3::exceptions::{PyIOError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList};
use pyo3_arrow::{PyRecordBatch, PyRecordBatchReader, PySchema};

const FRAME_MAGIC: [u8; 4] = *b"TRN3";
const HEADER_LEN: usize = 20; // 4 (magic) + 4 (pid) + 4 (meta_len) + 8 (ipc_len)
const MAX_METADATA_LEN: usize = 16 * 1024 * 1024; // 16 MiB
const MAX_IPC_LEN: usize = 512 * 1024 * 1024; // 512 MiB
const IO_POLL_TIMEOUT: Duration = Duration::from_millis(50);
const FRAME_READ_DEADLINE: Duration = Duration::from_secs(30);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// Zero-copy extraction & buffer address inspection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ColumnBufferSnapshot {
    name: String,
    data_type: String,
    nullable: bool,
    len: usize,
    offset: usize,
    null_buffer_addr: Option<usize>,
    null_buffer_offset: Option<usize>,
    data_buffer_addrs: Vec<usize>,
}

#[derive(Clone, Debug)]
struct BatchBufferSnapshot {
    num_rows: usize,
    columns: Vec<ColumnBufferSnapshot>,
}

#[derive(Clone, Debug)]
struct ExtractionMetadata {
    has_arrow_c_array: bool,
    has_arrow_c_stream: bool,
    used_protocol: &'static str,
    extract_ns: u64,
    num_batches: usize,
    num_rows: usize,
    schema_fields: Vec<(String, String, bool)>,
    schema_metadata: HashMap<String, String>,
    batches: Vec<BatchBufferSnapshot>,
}

struct ExtractedArrow {
    schema: SchemaRef,
    batches: Vec<RecordBatch>,
    meta: ExtractionMetadata,
}

fn snapshot_batches(schema: &SchemaRef, batches: &[RecordBatch]) -> Vec<BatchBufferSnapshot> {
    batches
        .iter()
        .map(|batch| {
            let columns = schema
                .fields()
                .iter()
                .zip(batch.columns().iter())
                .map(|(field, array)| {
                    let data = array.to_data();
                    let null_buffer_addr = data.nulls().map(|n| n.buffer().as_ptr() as usize);
                    let null_buffer_offset = data.nulls().map(|n| n.offset());
                    let data_buffer_addrs = data
                        .buffers()
                        .iter()
                        .map(|buf| buf.as_ptr() as usize)
                        .collect();
                    ColumnBufferSnapshot {
                        name: field.name().clone(),
                        data_type: format!("{:?}", field.data_type()),
                        nullable: field.is_nullable(),
                        len: data.len(),
                        offset: data.offset(),
                        null_buffer_addr,
                        null_buffer_offset,
                        data_buffer_addrs,
                    }
                })
                .collect();
            BatchBufferSnapshot {
                num_rows: batch.num_rows(),
                columns,
            }
        })
        .collect()
}

fn schema_fields_summary(schema: &SchemaRef) -> Vec<(String, String, bool)> {
    schema
        .fields()
        .iter()
        .map(|f| (f.name().clone(), format!("{:?}", f.data_type()), f.is_nullable()))
        .collect()
}

fn extract_arrow_batches(obj: &Bound<'_, PyAny>) -> PyResult<ExtractedArrow> {
    let has_arrow_c_array = obj.hasattr("__arrow_c_array__")?;
    let has_arrow_c_stream = obj.hasattr("__arrow_c_stream__")?;

    let t0 = Instant::now();
    let (used_protocol, schema, batches) = if has_arrow_c_array {
        let py_rb: PyRecordBatch = obj.extract()?;
        let rb = py_rb.into_inner();
        let schema = rb.schema();
        ("__arrow_c_array__", schema, vec![rb])
    } else if has_arrow_c_stream {
        let py_reader: PyRecordBatchReader = obj.extract()?;
        let reader = py_reader.into_reader()?;
        let schema = reader.schema();
        let batches: Vec<RecordBatch> = reader
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| PyValueError::new_err(format!("Arrow C stream read error: {err}")))?;
        ("__arrow_c_stream__", schema, batches)
    } else {
        return Err(PyTypeError::new_err(
            "Expected an Arrow object implementing __arrow_c_array__ or __arrow_c_stream__",
        ));
    };
    let extract_ns = t0.elapsed().as_nanos() as u64;

    let num_rows = batches.iter().map(RecordBatch::num_rows).sum();
    let num_batches = batches.len();
    let batch_snapshots = snapshot_batches(&schema, &batches);
    let schema_fields = schema_fields_summary(&schema);
    let schema_metadata: HashMap<String, String> = schema.metadata().clone().into();

    Ok(ExtractedArrow {
        schema,
        batches,
        meta: ExtractionMetadata {
            has_arrow_c_array,
            has_arrow_c_stream,
            used_protocol,
            extract_ns,
            num_batches,
            num_rows,
            schema_fields,
            schema_metadata,
            batches: batch_snapshots,
        },
    })
}

fn extraction_meta_to_pydict<'py>(
    py: Python<'py>,
    meta: &ExtractionMetadata,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("has_arrow_c_array", meta.has_arrow_c_array)?;
    d.set_item("has_arrow_c_stream", meta.has_arrow_c_stream)?;
    d.set_item("used_protocol", meta.used_protocol)?;
    d.set_item("extract_ns", meta.extract_ns)?;
    d.set_item("num_batches", meta.num_batches)?;
    d.set_item("num_rows", meta.num_rows)?;
    d.set_item("schema_fields", meta.schema_fields.clone())?;
    d.set_item("schema_metadata", meta.schema_metadata.clone())?;

    let py_batches = PyList::empty(py);
    for b in &meta.batches {
        let bd = PyDict::new(py);
        bd.set_item("num_rows", b.num_rows)?;
        let py_cols = PyList::empty(py);
        for col in &b.columns {
            let cd = PyDict::new(py);
            cd.set_item("name", &col.name)?;
            cd.set_item("data_type", &col.data_type)?;
            cd.set_item("nullable", col.nullable)?;
            cd.set_item("len", col.len)?;
            cd.set_item("offset", col.offset)?;
            cd.set_item("null_buffer_addr", col.null_buffer_addr)?;
            cd.set_item("null_buffer_offset", col.null_buffer_offset)?;
            cd.set_item("data_buffer_addrs", col.data_buffer_addrs.clone())?;
            let mut all_addrs: Vec<Option<usize>> = Vec::with_capacity(1 + col.data_buffer_addrs.len());
            all_addrs.push(col.null_buffer_addr);
            for addr in &col.data_buffer_addrs {
                all_addrs.push(Some(*addr));
            }
            cd.set_item("all_buffer_addrs", all_addrs)?;
            py_cols.append(cd)?;
        }
        bd.set_item("columns", py_cols)?;
        py_batches.append(bd)?;
    }
    d.set_item("batches", py_batches)?;
    Ok(d)
}

/// Test-only helper: extract an Arrow object via `__arrow_c_array__` (preferred) or
/// `__arrow_c_stream__`, returning protocol used, pure extraction time (ns), and
/// Rust-observed raw buffer addresses while the extracted RecordBatch(es) are live.
#[pyfunction]
fn inspect_arrow_input<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let extracted = extract_arrow_batches(obj)?;
    let out = extraction_meta_to_pydict(py, &extracted.meta)?;
    drop(extracted);
    Ok(out)
}

/// Test-only helper: strictly extract via `pyo3_arrow::PyRecordBatch` (`__arrow_c_array__` ONLY).
/// Used to verify which Python types satisfy `__arrow_c_array__` directly vs require `__arrow_c_stream__`.
#[pyfunction]
fn extract_py_record_batch_strict<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let has_arrow_c_array = obj.hasattr("__arrow_c_array__")?;
    let has_arrow_c_stream = obj.hasattr("__arrow_c_stream__")?;

    let t0 = Instant::now();
    let py_rb: PyRecordBatch = obj.extract()?;
    let rb = py_rb.into_inner();
    let extract_ns = t0.elapsed().as_nanos() as u64;

    let schema = rb.schema();
    let batches = vec![rb];
    let meta = ExtractionMetadata {
        has_arrow_c_array,
        has_arrow_c_stream,
        used_protocol: "__arrow_c_array__",
        extract_ns,
        num_batches: 1,
        num_rows: batches[0].num_rows(),
        schema_fields: schema_fields_summary(&schema),
        schema_metadata: schema.metadata().clone().into(),
        batches: snapshot_batches(&schema, &batches),
    };
    let out = extraction_meta_to_pydict(py, &meta)?;
    drop(batches);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Wire framing (shared by MockCollectorServer and RustPublisher)
// ---------------------------------------------------------------------------

fn encode_framed_message(
    pid: u32,
    metadata: &[u8],
    schema: &SchemaRef,
    batches: &[RecordBatch],
) -> Result<(Vec<u8>, usize), String> {
    if metadata.len() > MAX_METADATA_LEN {
        return Err(format!(
            "metadata length {} exceeds max {}",
            metadata.len(),
            MAX_METADATA_LEN
        ));
    }

    let mut ipc_buf = Vec::new();
    {
        let mut writer = StreamWriter::try_new(&mut ipc_buf, schema.as_ref())
            .map_err(|e| format!("Arrow IPC StreamWriter init failed: {e}"))?;
        for batch in batches {
            writer
                .write(batch)
                .map_err(|e| format!("Arrow IPC StreamWriter write failed: {e}"))?;
        }
        writer
            .finish()
            .map_err(|e| format!("Arrow IPC StreamWriter finish failed: {e}"))?;
    }

    if ipc_buf.len() > MAX_IPC_LEN {
        return Err(format!(
            "Arrow IPC payload length {} exceeds max {}",
            ipc_buf.len(),
            MAX_IPC_LEN
        ));
    }

    let ipc_len = ipc_buf.len();
    let mut frame = Vec::with_capacity(HEADER_LEN + metadata.len() + ipc_len);
    frame.extend_from_slice(&FRAME_MAGIC);
    frame.extend_from_slice(&pid.to_le_bytes());
    frame.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    frame.extend_from_slice(&(ipc_len as u64).to_le_bytes());
    frame.extend_from_slice(metadata);
    frame.extend_from_slice(&ipc_buf);
    Ok((frame, ipc_len))
}

enum ReadExactStatus {
    Ok,
    CleanEof,
    Shutdown,
    Error(String),
}

fn read_exact_pollable(
    stream: &mut UnixStream,
    buf: &mut [u8],
    shutdown: &AtomicBool,
    allow_clean_eof_at_zero: bool,
) -> ReadExactStatus {
    let mut filled = 0usize;
    let mut frame_deadline: Option<Instant> = None;

    while filled < buf.len() {
        match stream.read(&mut buf[filled..]) {
            Ok(0) => {
                if filled == 0 && allow_clean_eof_at_zero {
                    return ReadExactStatus::CleanEof;
                }
                return ReadExactStatus::Error(format!(
                    "unexpected EOF after {filled}/{} bytes",
                    buf.len()
                ));
            }
            Ok(n) => {
                if filled == 0 {
                    frame_deadline = Some(Instant::now() + FRAME_READ_DEADLINE);
                }
                filled += n;
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                if shutdown.load(Ordering::Acquire) {
                    return ReadExactStatus::Shutdown;
                }
                if let Some(deadline) = frame_deadline {
                    if Instant::now() >= deadline {
                        return ReadExactStatus::Error(format!(
                            "timed out mid-frame after {filled}/{} bytes",
                            buf.len()
                        ));
                    }
                }
                continue;
            }
            Err(err) => {
                return ReadExactStatus::Error(format!("socket read error: {err}"));
            }
        }
    }

    ReadExactStatus::Ok
}

// ---------------------------------------------------------------------------
// MockCollectorServer
// ---------------------------------------------------------------------------

#[pyclass]
#[derive(Clone, Debug)]
pub struct ReceivedRecord {
    #[pyo3(get)]
    pub connection_id: u64,
    #[pyo3(get)]
    pub pid: u32,
    metadata_bytes: Vec<u8>,
    #[pyo3(get)]
    pub num_rows: usize,
    #[pyo3(get)]
    pub num_batches: usize,
    #[pyo3(get)]
    pub wire_bytes: usize,
    #[pyo3(get)]
    pub ipc_bytes: usize,
    schema_ref: SchemaRef,
    #[pyo3(get)]
    pub schema_fields: Vec<(String, String, bool)>,
    #[pyo3(get)]
    pub schema_metadata: HashMap<String, String>,
}

#[pymethods]
impl ReceivedRecord {
    #[getter]
    fn metadata<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.metadata_bytes)
    }

    #[getter]
    fn schema(&self) -> PySchema {
        PySchema::new(Arc::clone(&self.schema_ref))
    }

    fn __repr__(&self) -> String {
        format!(
            "ReceivedRecord(connection_id={}, pid={}, num_rows={}, num_batches={}, wire_bytes={}, metadata_len={})",
            self.connection_id,
            self.pid,
            self.num_rows,
            self.num_batches,
            self.wire_bytes,
            self.metadata_bytes.len()
        )
    }
}

#[pyclass]
#[derive(Clone, Debug)]
pub struct ConnectionInfo {
    #[pyo3(get)]
    pub connection_id: u64,
    #[pyo3(get)]
    pub frame_count: usize,
    #[pyo3(get)]
    pub pids: Vec<u32>,
    #[pyo3(get)]
    pub saw_eof: bool,
    #[pyo3(get)]
    pub closed: bool,
    #[pyo3(get)]
    pub error: Option<String>,
}

#[pymethods]
impl ConnectionInfo {
    fn __repr__(&self) -> String {
        format!(
            "ConnectionInfo(connection_id={}, frame_count={}, pids={:?}, saw_eof={}, closed={}, error={:?})",
            self.connection_id,
            self.frame_count,
            self.pids,
            self.saw_eof,
            self.closed,
            self.error
        )
    }
}

struct ConnectionTracker {
    connection_id: u64,
    frame_count: usize,
    pids: BTreeSet<u32>,
    saw_eof: bool,
    closed: bool,
    error: Option<String>,
}

struct ServerSharedState {
    records: Mutex<Vec<ReceivedRecord>>,
    connections: Mutex<BTreeMap<u64, ConnectionTracker>>,
    errors: Mutex<Vec<String>>,
    accepted_connections: AtomicU64,
    total_records_received: AtomicU64,
    total_wire_bytes: AtomicU64,
    total_ipc_bytes: AtomicU64,
    shutdown: AtomicBool,
}

fn handle_client_connection(
    mut stream: UnixStream,
    connection_id: u64,
    shared: Arc<ServerSharedState>,
) {
    let _ = stream.set_read_timeout(Some(IO_POLL_TIMEOUT));

    let record_error = |stream: &UnixStream, msg: String| {
        let _ = stream.shutdown(Shutdown::Both);
        if let Ok(mut errs) = shared.errors.lock() {
            errs.push(msg.clone());
        }
        if let Ok(mut conns) = shared.connections.lock() {
            if let Some(c) = conns.get_mut(&connection_id) {
                c.error = Some(msg);
                c.closed = true;
            }
        }
    };

    loop {
        if shared.shutdown.load(Ordering::Acquire) {
            if let Ok(mut conns) = shared.connections.lock() {
                if let Some(c) = conns.get_mut(&connection_id) {
                    c.closed = true;
                }
            }
            break;
        }

        let mut header = [0u8; HEADER_LEN];
        match read_exact_pollable(&mut stream, &mut header, &shared.shutdown, true) {
            ReadExactStatus::Ok => {}
            ReadExactStatus::CleanEof => {
                if let Ok(mut conns) = shared.connections.lock() {
                    if let Some(c) = conns.get_mut(&connection_id) {
                        c.saw_eof = true;
                        c.closed = true;
                    }
                }
                break;
            }
            ReadExactStatus::Shutdown => {
                if let Ok(mut conns) = shared.connections.lock() {
                    if let Some(c) = conns.get_mut(&connection_id) {
                        c.closed = true;
                    }
                }
                break;
            }
            ReadExactStatus::Error(msg) => {
                record_error(&stream, format!("conn {connection_id}: header read failed: {msg}"));
                break;
            }
        }

        if header[0..4] != FRAME_MAGIC {
            record_error(
                &stream,
                format!(
                    "conn {connection_id}: invalid frame magic {:?} (possible concurrent socket corruption)",
                    &header[0..4]
                ),
            );
            break;
        }

        let pid = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let meta_len = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
        let ipc_len = u64::from_le_bytes([
            header[12], header[13], header[14], header[15], header[16], header[17], header[18],
            header[19],
        ]) as usize;

        if meta_len > MAX_METADATA_LEN {
            record_error(
                &stream,
                format!(
                    "conn {connection_id}: metadata_len {meta_len} exceeds max {MAX_METADATA_LEN}"
                ),
            );
            break;
        }
        if ipc_len > MAX_IPC_LEN {
            record_error(
                &stream,
                format!("conn {connection_id}: ipc_len {ipc_len} exceeds max {MAX_IPC_LEN}"),
            );
            break;
        }

        let mut metadata_bytes = vec![0u8; meta_len];
        if meta_len > 0 {
            match read_exact_pollable(&mut stream, &mut metadata_bytes, &shared.shutdown, false) {
                ReadExactStatus::Ok => {}
                ReadExactStatus::Shutdown => {
                    if let Ok(mut conns) = shared.connections.lock() {
                        if let Some(c) = conns.get_mut(&connection_id) {
                            c.closed = true;
                        }
                    }
                    break;
                }
                ReadExactStatus::CleanEof => {
                    record_error(
                        &stream,
                        format!("conn {connection_id}: unexpected EOF reading metadata"),
                    );
                    break;
                }
                ReadExactStatus::Error(msg) => {
                    record_error(
                        &stream,
                        format!("conn {connection_id}: metadata read failed: {msg}"),
                    );
                    break;
                }
            }
        }

        let mut ipc_bytes = vec![0u8; ipc_len];
        if ipc_len > 0 {
            match read_exact_pollable(&mut stream, &mut ipc_bytes, &shared.shutdown, false) {
                ReadExactStatus::Ok => {}
                ReadExactStatus::Shutdown => {
                    if let Ok(mut conns) = shared.connections.lock() {
                        if let Some(c) = conns.get_mut(&connection_id) {
                            c.closed = true;
                        }
                    }
                    break;
                }
                ReadExactStatus::CleanEof => {
                    record_error(
                        &stream,
                        format!("conn {connection_id}: unexpected EOF reading Arrow IPC"),
                    );
                    break;
                }
                ReadExactStatus::Error(msg) => {
                    record_error(
                        &stream,
                        format!("conn {connection_id}: Arrow IPC read failed: {msg}"),
                    );
                    break;
                }
            }
        }

        // Validate full Arrow IPC decoding.
        let reader = match StreamReader::try_new(Cursor::new(&ipc_bytes), None) {
            Ok(r) => r,
            Err(err) => {
                record_error(
                    &stream,
                    format!("conn {connection_id}: Arrow IPC StreamReader init failed: {err}"),
                );
                break;
            }
        };

        let schema_ref = reader.schema();
        let mut num_rows = 0usize;
        let mut num_batches = 0usize;
        let mut decode_err: Option<String> = None;

        for batch_res in reader {
            match batch_res {
                Ok(batch) => {
                    num_rows += batch.num_rows();
                    num_batches += 1;
                }
                Err(err) => {
                    decode_err = Some(format!(
                        "conn {connection_id}: Arrow IPC batch decode failed: {err}"
                    ));
                    break;
                }
            }
        }

        if let Some(err_msg) = decode_err {
            record_error(&stream, err_msg);
            break;
        }

        let wire_bytes = HEADER_LEN + meta_len + ipc_len;
        let schema_fields = schema_fields_summary(&schema_ref);
        let schema_metadata: HashMap<String, String> = schema_ref.metadata().clone().into();

        let rec = ReceivedRecord {
            connection_id,
            pid,
            metadata_bytes,
            num_rows,
            num_batches,
            wire_bytes,
            ipc_bytes: ipc_len,
            schema_ref,
            schema_fields,
            schema_metadata,
        };

        if let Ok(mut conns) = shared.connections.lock() {
            if let Some(c) = conns.get_mut(&connection_id) {
                c.frame_count += 1;
                c.pids.insert(pid);
            }
        }
        if let Ok(mut recs) = shared.records.lock() {
            recs.push(rec);
        }
        shared.total_wire_bytes.fetch_add(wire_bytes as u64, Ordering::Relaxed);
        shared.total_ipc_bytes.fetch_add(ipc_len as u64, Ordering::Relaxed);
        shared.total_records_received.fetch_add(1, Ordering::Release);
    }
}

#[pyclass]
pub struct MockCollectorServer {
    socket_path: PathBuf,
    owner_pid: u32,
    shared: Arc<ServerSharedState>,
    listener_handle: Mutex<Option<JoinHandle<()>>>,
    worker_handles: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl MockCollectorServer {
    fn shutdown_internal(&self) {
        // Critical fork() safety guard: a forked child inherits references to this
        // server object, but the server's threads and socket path belong exclusively
        // to the parent process. Never unlink the socket file or join non-existent
        // threads from a forked child!
        if std::process::id() != self.owner_pid {
            return;
        }

        self.shared.shutdown.store(true, Ordering::Release);

        if let Ok(mut guard) = self.listener_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }

        if let Ok(mut handles) = self.worker_handles.lock() {
            for handle in handles.drain(..) {
                let _ = handle.join();
            }
        }

        let _ = std::fs::remove_file(&self.socket_path);
    }
}

impl Drop for MockCollectorServer {
    fn drop(&mut self) {
        self.shutdown_internal();
    }
}

#[pymethods]
impl MockCollectorServer {
    #[new]
    fn new(socket_path: String) -> PyResult<Self> {
        let path = PathBuf::from(&socket_path);
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }

        let listener = UnixListener::bind(&path)
            .map_err(|e| PyIOError::new_err(format!("Failed to bind UnixListener at {socket_path}: {e}")))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| PyIOError::new_err(format!("Failed to set nonblocking listener: {e}")))?;

        let shared = Arc::new(ServerSharedState {
            records: Mutex::new(Vec::new()),
            connections: Mutex::new(BTreeMap::new()),
            errors: Mutex::new(Vec::new()),
            accepted_connections: AtomicU64::new(0),
            total_records_received: AtomicU64::new(0),
            total_wire_bytes: AtomicU64::new(0),
            total_ipc_bytes: AtomicU64::new(0),
            shutdown: AtomicBool::new(false),
        });

        let worker_handles: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let shared_for_listener = Arc::clone(&shared);
        let workers_for_listener = Arc::clone(&worker_handles);

        let listener_handle = thread::Builder::new()
            .name("mock-collector-listener".to_string())
            .spawn(move || {
                while !shared_for_listener.shutdown.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let conn_id = shared_for_listener
                                .accepted_connections
                                .fetch_add(1, Ordering::AcqRel)
                                + 1;
                            if let Ok(mut conns) = shared_for_listener.connections.lock() {
                                conns.insert(
                                    conn_id,
                                    ConnectionTracker {
                                        connection_id: conn_id,
                                        frame_count: 0,
                                        pids: BTreeSet::new(),
                                        saw_eof: false,
                                        closed: false,
                                        error: None,
                                    },
                                );
                            }
                            let shared_for_conn = Arc::clone(&shared_for_listener);
                            if let Ok(handle) = thread::Builder::new()
                                .name(format!("mock-collector-conn-{conn_id}"))
                                .spawn(move || {
                                    handle_client_connection(stream, conn_id, shared_for_conn);
                                })
                            {
                                if let Ok(mut guard) = workers_for_listener.lock() {
                                    guard.push(handle);
                                }
                            }
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Err(err) => {
                            if let Ok(mut errs) = shared_for_listener.errors.lock() {
                                errs.push(format!("accept error: {err}"));
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to spawn listener thread: {e}")))?;

        Ok(Self {
            socket_path: path,
            owner_pid: std::process::id(),
            shared,
            listener_handle: Mutex::new(Some(listener_handle)),
            worker_handles,
        })
    }

    fn drain_records(&self) -> PyResult<Vec<ReceivedRecord>> {
        let mut recs = self
            .shared
            .records
            .lock()
            .map_err(|_| PyRuntimeError::new_err("server records mutex poisoned"))?;
        Ok(std::mem::take(&mut *recs))
    }

    fn record_count(&self) -> PyResult<usize> {
        let recs = self
            .shared
            .records
            .lock()
            .map_err(|_| PyRuntimeError::new_err("server records mutex poisoned"))?;
        Ok(recs.len())
    }

    fn total_records_received(&self) -> u64 {
        self.shared.total_records_received.load(Ordering::Acquire)
    }

    fn accepted_connections(&self) -> u64 {
        self.shared.accepted_connections.load(Ordering::Acquire)
    }

    fn connection_stats(&self) -> PyResult<Vec<ConnectionInfo>> {
        let conns = self
            .shared
            .connections
            .lock()
            .map_err(|_| PyRuntimeError::new_err("server connections mutex poisoned"))?;
        Ok(conns
            .values()
            .map(|c| ConnectionInfo {
                connection_id: c.connection_id,
                frame_count: c.frame_count,
                pids: c.pids.iter().copied().collect(),
                saw_eof: c.saw_eof,
                closed: c.closed,
                error: c.error.clone(),
            })
            .collect())
    }

    fn errors(&self) -> PyResult<Vec<String>> {
        let errs = self
            .shared
            .errors
            .lock()
            .map_err(|_| PyRuntimeError::new_err("server errors mutex poisoned"))?;
        Ok(errs.clone())
    }

    fn total_wire_bytes(&self) -> u64 {
        self.shared.total_wire_bytes.load(Ordering::Relaxed)
    }

    fn total_ipc_bytes(&self) -> u64 {
        self.shared.total_ipc_bytes.load(Ordering::Relaxed)
    }

    #[pyo3(signature = (expected_total, timeout_secs=10.0))]
    fn wait_for_records(&self, py: Python<'_>, expected_total: u64, timeout_secs: f64) -> bool {
        let shared = Arc::clone(&self.shared);
        let deadline = Instant::now() + Duration::from_secs_f64(timeout_secs.max(0.0));
        py.detach(move || {
            loop {
                if shared.total_records_received.load(Ordering::Acquire) >= expected_total {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                thread::sleep(Duration::from_millis(2));
            }
        })
    }

    fn close(&self, py: Python<'_>) {
        py.detach(|| {
            self.shutdown_internal();
        });
    }

    fn __enter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __exit__(
        &self,
        py: Python<'_>,
        _exc_type: Option<&Bound<'_, PyAny>>,
        _exc_val: Option<&Bound<'_, PyAny>>,
        _exc_tb: Option<&Bound<'_, PyAny>>,
    ) {
        self.close(py);
    }
}

// ---------------------------------------------------------------------------
// RustPublisher
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct LastPublishTiming {
    encode_ns: u64,
    write_ns: u64,
    wire_bytes: usize,
    ipc_bytes: usize,
}

struct PublisherConnState {
    stream: Option<UnixStream>,
    connected_pid: u32,
    connect_count: u64,
    reconnect_count: u64,
    bytes_written: u64,
    ipc_bytes_written: u64,
    last_extraction: Option<ExtractionMetadata>,
    last_timing: Option<LastPublishTiming>,
}

struct InFlightGuard<'a>(&'a AtomicBool);

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[pyclass]
pub struct RustPublisher {
    socket_path: PathBuf,
    check_pid: bool,
    release_gil: bool,
    simulated_delay_ms: u64,
    write_timeout: Duration,
    in_flight: AtomicBool,
    state: Mutex<PublisherConnState>,
}

impl RustPublisher {
    fn encode_and_send(
        &self,
        metadata: &[u8],
        schema: &SchemaRef,
        batches: &[RecordBatch],
    ) -> Result<(usize, usize), String> {
        let current_pid = std::process::id();

        let t_encode = Instant::now();
        let (frame, ipc_len) = encode_framed_message(current_pid, metadata, schema, batches)?;
        let encode_ns = t_encode.elapsed().as_nanos() as u64;

        let mut guard = self
            .state
            .lock()
            .map_err(|_| "publisher state mutex poisoned".to_string())?;

        let need_connect = match (&guard.stream, self.check_pid) {
            (None, _) => true,
            (Some(_), true) if guard.connected_pid != current_pid => {
                // Fork detected! Drop the inherited parent UnixStream WITHOUT calling
                // shutdown(2). Dropping only calls close(fd) on this child's descriptor
                // table entry, leaving the parent's open file description intact with
                // zero EOF/FIN sent on the parent's live server session.
                guard.stream = None;
                guard.reconnect_count += 1;
                true
            }
            (Some(_), _) => false,
        };

        if need_connect {
            let stream = UnixStream::connect(&self.socket_path).map_err(|e| {
                format!(
                    "Failed to connect to Unix socket {}: {e}",
                    self.socket_path.display()
                )
            })?;
            let _ = stream.set_write_timeout(Some(self.write_timeout));
            guard.stream = Some(stream);
            guard.connected_pid = current_pid;
            guard.connect_count += 1;
        }

        let t_write = Instant::now();
        if self.simulated_delay_ms > 0 {
            thread::sleep(Duration::from_millis(self.simulated_delay_ms));
        }

        let stream = guard
            .stream
            .as_mut()
            .ok_or_else(|| "publisher stream unexpectedly missing".to_string())?;
        stream
            .write_all(&frame)
            .map_err(|e| format!("Failed to write frame ({} bytes): {e}", frame.len()))?;
        let write_ns = t_write.elapsed().as_nanos() as u64;

        let wire_len = frame.len();
        guard.bytes_written += wire_len as u64;
        guard.ipc_bytes_written += ipc_len as u64;
        guard.last_timing = Some(LastPublishTiming {
            encode_ns,
            write_ns,
            wire_bytes: wire_len,
            ipc_bytes: ipc_len,
        });
        Ok((wire_len, ipc_len))
    }
}

#[pymethods]
impl RustPublisher {
    #[new]
    #[pyo3(signature = (socket_path, *, check_pid=true, release_gil=true, simulated_delay_ms=0, write_timeout_secs=30.0))]
    fn new(
        socket_path: String,
        check_pid: bool,
        release_gil: bool,
        simulated_delay_ms: u64,
        write_timeout_secs: f64,
    ) -> Self {
        let timeout_secs = if write_timeout_secs.is_finite() && write_timeout_secs > 0.05 {
            write_timeout_secs
        } else {
            CLIENT_WRITE_TIMEOUT.as_secs_f64()
        };
        Self {
            socket_path: PathBuf::from(socket_path),
            check_pid,
            release_gil,
            simulated_delay_ms,
            write_timeout: Duration::from_secs_f64(timeout_secs),
            in_flight: AtomicBool::new(false),
            state: Mutex::new(PublisherConnState {
                stream: None,
                connected_pid: 0,
                connect_count: 0,
                reconnect_count: 0,
                bytes_written: 0,
                ipc_bytes_written: 0,
                last_extraction: None,
                last_timing: None,
            }),
        }
    }

    fn publish(&self, py: Python<'_>, metadata: &[u8], batch: &Bound<'_, PyAny>) -> PyResult<usize> {
        let extracted = extract_arrow_batches(batch)?;

        {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
            guard.last_extraction = Some(extracted.meta.clone());
            guard.last_timing = None;
        }

        // Mark in_flight = true right before entering the encode+write work, and clear it
        // via RAII as soon as encode_and_send() finishes—BEFORE py.detach() waits to
        // re-acquire the GIL. With release_gil=false, the GIL is held across the entire
        // in_flight window so no other Python thread can ever observe is_in_flight() == True.
        self.in_flight.store(true, Ordering::Release);

        let result = if self.release_gil {
            py.detach(|| {
                let _guard = InFlightGuard(&self.in_flight);
                self.encode_and_send(metadata, &extracted.schema, &extracted.batches)
            })
        } else {
            let _guard = InFlightGuard(&self.in_flight);
            self.encode_and_send(metadata, &extracted.schema, &extracted.batches)
        };

        // Drop extracted batches while GIL is held.
        drop(extracted);

        let (wire_len, _ipc_len) = result.map_err(PyIOError::new_err)?;
        Ok(wire_len)
    }

    /// Lock-free indicator used by GIL release concurrency tests.
    fn is_in_flight(&self) -> bool {
        self.in_flight.load(Ordering::Acquire)
    }

    /// Baseline counterpart to `is_in_flight()` for apples-to-apples rate calibration.
    fn always_true(&self) -> bool {
        true
    }

    fn connected_pid(&self) -> PyResult<u32> {
        let guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        Ok(guard.connected_pid)
    }

    fn connect_count(&self) -> PyResult<u64> {
        let guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        Ok(guard.connect_count)
    }

    fn reconnect_count(&self) -> PyResult<u64> {
        let guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        Ok(guard.reconnect_count)
    }

    fn bytes_written(&self) -> PyResult<u64> {
        let guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        Ok(guard.bytes_written)
    }

    fn ipc_bytes_written(&self) -> PyResult<u64> {
        let guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        Ok(guard.ipc_bytes_written)
    }

    fn last_publish_info<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDict>>> {
        let (meta, timing) = {
            let guard = self
                .state
                .lock()
                .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
            (guard.last_extraction.clone(), guard.last_timing.clone())
        };
        match meta {
            Some(m) => {
                let d = extraction_meta_to_pydict(py, &m)?;
                if let Some(t) = timing {
                    d.set_item("encode_ns", t.encode_ns)?;
                    d.set_item("write_ns", t.write_ns)?;
                    d.set_item("wire_bytes", t.wire_bytes)?;
                    d.set_item("ipc_bytes", t.ipc_bytes)?;
                } else {
                    d.set_item("encode_ns", py.None())?;
                    d.set_item("write_ns", py.None())?;
                    d.set_item("wire_bytes", py.None())?;
                    d.set_item("ipc_bytes", py.None())?;
                }
                Ok(Some(d))
            }
            None => Ok(None),
        }
    }

    fn close(&self) -> PyResult<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| PyRuntimeError::new_err("publisher state mutex poisoned"))?;
        if let Some(stream) = guard.stream.take() {
            if std::process::id() == guard.connected_pid {
                let _ = stream.shutdown(Shutdown::Both);
            }
            // If forked (pid != connected_pid), simply drop `stream` (close child's fd only)
            // without calling shutdown(2) on the parent's socket.
        }
        Ok(())
    }
}

#[pymodule]
fn p3_python_ffi(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<MockCollectorServer>()?;
    m.add_class::<ReceivedRecord>()?;
    m.add_class::<ConnectionInfo>()?;
    m.add_class::<RustPublisher>()?;
    m.add_function(wrap_pyfunction!(inspect_arrow_input, m)?)?;
    m.add_function(wrap_pyfunction!(extract_py_record_batch_strict, m)?)?;
    Ok(())
}
