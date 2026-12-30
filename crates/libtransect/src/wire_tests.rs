use super::*;
use crate::{
    Column, ColumnType, Json, JsonText,
    support::{RUN, producer, table_of, text},
};
use std::io::ErrorKind::UnexpectedEof;
use tokio::net::UnixStream;

/// A table with a column of each type, all but one optional, and two tenant levels.
fn table() -> Arc<TableCounts> {
    let columns = [
        ("a", ColumnType::Boolean),
        ("b", ColumnType::Integer),
        ("c", ColumnType::Float),
        ("d", ColumnType::Text),
        ("e", ColumnType::Bytes),
        ("f", ColumnType::Timestamp),
        ("g", ColumnType::Json),
    ];
    let columns = columns.map(|(name, kind)| Column::new(name, kind, name == "b"));
    let mut definition = TableDefinition::time_series("ops", "events", columns.into());
    definition.tenant_levels = Some(vec!["org".to_owned(), "team".to_owned()]);
    table_of(RUN, &definition)
}

fn row() -> WireRow {
    let json = Json::Array(vec![Json::Float(0.5), Json::Null]);
    WireRow {
        table: 3,
        position: 1,
        observed_micros: 1_798_243_200_000_001,
        attribution: Attribution::Attributed,
        tenant: vec![Some("acme".to_owned()), Some("ß".to_owned())],
        values: vec![
            Some(Value::Boolean(true)),
            Some(Value::Integer(i64::MIN)),
            Some(Value::Float(-0.5)),
            None,
            Some(Value::Bytes(vec![0, 255])),
            Some(Value::Timestamp(-1)),
            JsonText::new(&json).map(Value::Json),
        ],
    }
}

/// Encodes a message and reads it back.
async fn over_the_wire<T: Serialize + DeserializeOwned>(message: &T) -> io::Result<Option<T>> {
    let mut frame = Vec::new();
    write_frame(&mut frame, message).await?;
    read_frame(&mut frame.as_slice()).await
}

#[tokio::test]
async fn messages_cross_a_socket_until_it_is_closed() {
    let (mut sender, mut writer) = UnixStream::pair().unwrap();
    let messages = [
        ToWriter::Hello {
            protocol: PROTOCOL,
            producer: producer(RUN),
        },
        ToWriter::Declare {
            table: 3,
            namespace: "ops".to_owned(),
            name: "events".to_owned(),
            definition: "{}".to_owned(),
        },
        ToWriter::Rows {
            rows: std::iter::repeat_with(row).take(512).collect(),
        },
        ToWriter::Flush,
    ];
    let write = async {
        for message in &messages {
            write_frame(&mut sender, message).await.unwrap();
        }
        drop(sender);
    };
    let read = async {
        let mut read = Vec::new();
        while let Some(message) = read_frame::<ToWriter>(&mut writer).await.unwrap() {
            read.push(message);
        }
        read
    };
    let ((), read) = tokio::join!(write, read);
    assert_eq!(read, messages);
}

#[tokio::test]
async fn a_frame_that_is_cut_is_told_from_one_that_is_wrong() {
    let over = (u32::try_from(FRAME_LIMIT).unwrap() + 1).to_le_bytes();
    for (bytes, kind) in [
        (&[1][..], UnexpectedEof),
        (&[3, 0, 0, 0], UnexpectedEof),
        (&[3, 0, 0, 0, 1, 1], UnexpectedEof),
        (&[1, 0, 0, 0, 9], InvalidData),
        (&[0, 0, 0, 0], InvalidData),
        (&over, InvalidData),
    ] {
        let mut bytes = bytes;
        let refused = read_frame::<ToWriter>(&mut bytes).await.unwrap_err();
        assert_eq!(refused.kind(), kind, "{bytes:?}");
    }
    assert!(
        read_frame::<ToWriter>(&mut &[][..])
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn the_longest_frame_is_written_and_read_and_no_longer_one() {
    // The length of the text itself takes four bytes.
    let longest = FRAME_LIMIT - 4;
    let read = over_the_wire(&"x".repeat(longest)).await.unwrap().unwrap();
    assert_eq!(read.len(), longest);
    let refused = over_the_wire(&"x".repeat(longest + 1)).await.unwrap_err();
    assert_eq!(refused.kind(), InvalidData);
}

#[tokio::test]
async fn a_row_arrives_as_it_was_queued() {
    let table = table();
    let sent = row();
    // By hand: 1, 8, 8, 2 and 8 bytes, the text `[0.5,null]`, `acme` and `ß`.
    let size = 27 + 10 + 4 + 2;
    let queued = row().into_row(&table, size).unwrap();
    assert_eq!(queued.size, size);
    assert!(Arc::ptr_eq(&queued.table, &table));
    let received = over_the_wire(&WireRow::new(3, queued)).await.unwrap();
    assert_eq!(received, Some(sent));
}

#[test]
fn a_row_never_takes_more_than_it_is_reckoned_at() {
    let long = "x".repeat(1 << 21);
    let bytes = Value::Bytes(vec![0; 1 << 21]);
    let short = [Value::Boolean(true), Value::Integer(i64::MIN), text("")];
    let filled = |value: &Value| std::iter::repeat_n(Some(value.clone()), 20_000).collect();
    let mut rows: Vec<Vec<_>> = short.iter().map(filled).collect();
    rows.push(vec![None; 20_000]);
    rows.push(vec![
        Some(Value::Timestamp(i64::MIN)),
        Some(Value::Float(1.5)),
    ]);
    rows.push(vec![Some(bytes), Some(text(&long))]);
    for values in rows {
        let table = table();
        let tenant = vec![Some(long.clone()), Some(String::new())];
        let row = Row {
            position: u64::MAX,
            observed_micros: i64::MIN,
            attribution: Attribution::Attributed,
            size: size_of(&values, &tenant),
            table,
            tenant,
            values,
        };
        let reckoned = encoded_size(&row);
        let rows = vec![WireRow::new(u32::MAX, row)];
        let body = postcard::to_allocvec(&ToWriter::Rows { rows }).unwrap();
        assert!(body.len() <= reckoned, "{} of {reckoned}", body.len());
    }
}

#[test]
fn a_row_that_does_not_fit_its_table_is_refused() {
    let table = table();
    let long = usize::MAX;
    let changes: [fn(&mut WireRow); 18] = [
        |row| row.position = 0,
        |row| row.position = i64::MAX.unsigned_abs() + 1,
        |row| row.observed_micros = i64::MAX,
        |row| row.values.truncate(6),
        |row| row.values.push(None),
        |row| row.values.clear(),
        // The one column that needs a value.
        |row| row.values[1] = None,
        |row| row.values[0] = Some(Value::Integer(1)),
        |row| row.values[2] = Some(Value::Float(f64::NAN)),
        |row| row.values[5] = Some(Value::Timestamp(i64::MIN)),
        |row| row.values[6] = JsonText::new(&Json::Null).map(Value::Json),
        |row| row.values[6] = Some(text("{}")),
        |row| row.tenant[1] = None,
        |row| row.tenant[1] = Some(String::new()),
        |row| row.tenant.truncate(1),
        |row| row.tenant.push(Some("more".to_owned())),
        |row| row.attribution = Attribution::Unattributed,
        |row| {
            row.attribution = Attribution::Untenanted;
            row.tenant.clear();
        },
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut given = row();
        change(&mut given);
        let refused = given.into_row(&table, long).unwrap_err();
        assert_eq!(refused.kind(), InvalidData, "{index}");
        assert_eq!(refused.to_string(), "a row does not fit its table");
    }
    let refused = row().into_row(&table, 42).unwrap_err();
    assert_eq!(refused.to_string(), "a row is too large");
}

#[test]
fn a_row_can_be_without_a_tenant_in_two_ways() {
    let mut unattributed = row();
    unattributed.attribution = Attribution::Unattributed;
    unattributed.tenant = vec![None, None];
    assert!(unattributed.into_row(&table(), usize::MAX).is_ok());

    let free = table_of(RUN, &TableDefinition::time_series("ops", "free", vec![]));
    for (attribution, tenant, fits) in [
        (Attribution::Untenanted, vec![], true),
        (Attribution::Unattributed, vec![], false),
        (Attribution::Attributed, vec![], false),
        (Attribution::Untenanted, vec![None], false),
    ] {
        let row = WireRow {
            attribution,
            tenant,
            values: vec![],
            ..row()
        };
        assert_eq!(row.into_row(&free, 0).is_ok(), fits, "{attribution:?}");
    }
}

#[tokio::test]
async fn only_json_is_taken_for_json() {
    // As a text of the same bytes, because no such value can be made here.
    let read = async |text: String| {
        let mut frame = Vec::new();
        write_frame(&mut frame, &text).await.unwrap();
        read_frame::<JsonText>(&mut frame.as_slice()).await
    };
    let deepest = "[".repeat(crate::MAX_JSON_DEPTH) + &"]".repeat(crate::MAX_JSON_DEPTH);
    for json in ["1", r#"{"a":[null,-7]}"#, &deepest] {
        let taken = read(json.to_owned()).await.unwrap().unwrap();
        assert_eq!(taken.as_str(), json);
    }
    // Space around a null would hide it from the check of a required column.
    for other in ["", "{", "NaN", "1 2", "'a'", " null", "null\n"] {
        let refused = read(other.to_owned()).await.unwrap_err();
        assert_eq!(refused.kind(), InvalidData, "{other}");
    }
}
