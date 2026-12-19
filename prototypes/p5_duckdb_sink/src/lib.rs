#![forbid(unsafe_code)]

use duckdb::arrow::record_batch::RecordBatch;

/// An in-memory Arrow `RecordBatch` paired with upstream envelope metadata.
#[derive(Debug, Clone)]
pub struct EnvelopeBatch {
    pub producer_id: String,
    pub ingested_at_us: i64,
    pub batch: RecordBatch,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use duckdb::{
        Connection,
        arrow::{
            array::{ArrayRef, Int64Array, StringArray},
            datatypes::{DataType, Field, Schema},
            ipc::{reader::FileReader, writer::FileWriter},
            record_batch::RecordBatch,
        },
        vtab::arrow::{ArrowBatchRegistration, ArrowVTab},
    };
    use tempfile::tempdir;

    #[test]
    fn smoke_duckdb_appender_arrow_vtab_and_ipc() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("smoke.duckdb");
        let conn = Connection::open(&db_path).expect("open on-disk duckdb");
        conn.register_table_function::<ArrowVTab>("arrow")
            .expect("register arrow vtab");
        conn.execute_batch(
            "CREATE TABLE events (id BIGINT, val BIGINT, producer_id VARCHAR, ingested_at_us BIGINT);",
        )
        .expect("create table");

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("val", DataType::Int64, false),
            Field::new("producer_id", DataType::Utf8, false),
            Field::new("ingested_at_us", DataType::Int64, false),
        ]));
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef,
                Arc::new(Int64Array::from(vec![10, 20])) as ArrayRef,
                Arc::new(StringArray::from(vec!["p1", "p1"])) as ArrayRef,
                Arc::new(Int64Array::from(vec![1000, 1000])) as ArrayRef,
            ],
        )
        .expect("record batch");

        {
            let mut appender = conn.appender("events").expect("appender");
            appender
                .append_record_batch(batch.clone())
                .expect("append_record_batch");
            appender.flush().expect("flush");
        }

        // Verify ArrowVTab BY NAME with shuffled column order + injected metadata
        let shuffled_schema = Arc::new(Schema::new(vec![
            Field::new("val", DataType::Int64, false),
            Field::new("id", DataType::Int64, false),
        ]));
        let shuffled = RecordBatch::try_new(
            shuffled_schema,
            vec![
                Arc::new(Int64Array::from(vec![30, 40])) as ArrayRef,
                Arc::new(Int64Array::from(vec![3, 4])) as ArrayRef,
            ],
        )
        .expect("shuffled batch");
        let reg = ArrowBatchRegistration::new(shuffled);
        conn.execute(
            "INSERT INTO events BY NAME SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)",
            duckdb::params!["p2", 2000_i64, &reg],
        )
        .expect("arrow sql by name");

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .expect("count");
        assert_eq!(count, 4);

        // Verify Arrow IPC file write + read via duckdb::arrow::ipc
        let ipc_path = dir.path().join("dead_letter.arrow");
        {
            let file = std::fs::File::create(&ipc_path).expect("create ipc");
            let mut writer = FileWriter::try_new(file, &schema).expect("ipc writer");
            writer.write(&batch).expect("ipc write");
            writer.finish().expect("ipc finish");
        }
        {
            let file = std::fs::File::open(&ipc_path).expect("open ipc");
            let mut reader = FileReader::try_new(file, None).expect("ipc reader");
            let read_batch = reader.next().expect("one batch").expect("valid batch");
            assert_eq!(read_batch, batch);
        }
    }
}
