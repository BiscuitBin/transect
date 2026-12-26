use super::{FRAME_LIMIT, Message, Producer, Row, read_frame, write_frame};
use std::io;
use tokio::net::UnixStream;
use uuid::Uuid;

const RUN: Uuid = Uuid::from_u128(0x0192_0000_0000_7000_8000_0000_0000_0001);

fn row(position: i64) -> Row {
    Row {
        run_id: RUN,
        position,
        observed_micros: 1_798_243_200_000_001,
        label: Some("ß".to_owned()),
        payload: vec![0, 255],
        score: 0.5,
        done: true,
    }
}

// ------------------------------------------------------------- the frames ---

#[tokio::test]
async fn frames_cross_a_unix_socket() {
    let (mut sender, mut writer) = UnixStream::pair().unwrap();
    let producer = Producer {
        run_id: row(1).run_id,
        host: "tests".to_owned(),
        pid: 1,
    };

    let hello = Message::Hello {
        protocol: 1,
        producer,
    };
    let rows = Message::Rows((1..=512).map(row).collect());
    let (sent, received) = tokio::join!(
        async {
            write_frame(&mut sender, &hello).await?;
            write_frame(&mut sender, &rows).await
        },
        async {
            let first: Message = read_frame(&mut writer).await?;
            let second: Message = read_frame(&mut writer).await?;
            io::Result::Ok((first, second))
        }
    );
    sent.unwrap();
    assert_eq!(received.unwrap(), (hello, rows));

    drop(sender);
    let ended = read_frame::<_, Message>(&mut writer).await.unwrap_err();
    assert_eq!(ended.kind(), io::ErrorKind::UnexpectedEof);
}

#[tokio::test]
async fn a_bad_frame_is_an_error() {
    for (bytes, expected) in [
        (
            (FRAME_LIMIT + 1).to_le_bytes().to_vec(),
            io::ErrorKind::InvalidData,
        ),
        (vec![3, 0, 0, 0, 1], io::ErrorKind::UnexpectedEof),
        (vec![1, 0, 0, 0, 9], io::ErrorKind::InvalidData),
    ] {
        let error = read_frame::<_, Message>(&mut bytes.as_slice())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), expected);
    }
    let long = "x".repeat(usize::try_from(FRAME_LIMIT).unwrap());
    let error = write_frame(&mut Vec::new(), &long).await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}
