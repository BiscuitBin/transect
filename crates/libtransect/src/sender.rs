//! A run that is not the writer: it sends its rows to the writer, and learns from it what
//! became of them.

#[path = "sender_in_flight.rs"]
mod in_flight;

use crate::{
    run::Work,
    wire::{PROTOCOL, ToSender, ToWriter, read_frame, write_frame},
};
use in_flight::InFlight;
use std::{io, path::Path};
use tokio::net::{
    UnixStream,
    unix::{OwnedReadHalf, OwnedWriteHalf},
};

/// Connects to the writer, if there is one that takes this run's rows.
pub(crate) async fn connect(socket: &Path, work: &Work) -> Option<UnixStream> {
    let mut writer = UnixStream::connect(socket).await.ok()?;
    let hello = ToWriter::Hello {
        protocol: PROTOCOL,
        producer: work.state.run.producer.clone(),
    };
    write_frame(&mut writer, &hello).await.ok()?;
    match read_frame(&mut writer).await {
        Ok(Some(ToSender::Welcome)) => return Some(writer),
        Ok(Some(ToSender::Refuse { reason })) => {
            let state = &work.state;
            state.connection_broken(format!("the writer refused this run: {reason}"));
        }
        _ => {}
    }
    None
}

/// Sends the run's rows until the connection ends, or until the run is ending and the writer
/// has acknowledged every one. No row is ever sent twice, so one that was sent and not
/// acknowledged is lost.
#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
pub(crate) async fn send_rows(writer: UnixStream, work: &mut Work) {
    let (from, to) = writer.into_split();
    let in_flight = InFlight::new(&work.state);
    tokio::select! {
        // The end of the connection comes before more rows, which would be lost with it.
        biased;
        () = hear(from, &in_flight) => {}
        () = forward(to, work, &in_flight) => {}
    }
}

/// Ends once the run is ending and all of it is settled, or never if a row was not sent.
async fn forward(mut to: OwnedWriteHalf, work: &mut Work, in_flight: &InFlight) {
    if send(&mut to, work, in_flight).await.is_err() {
        // The writer sees the end of the connection, if it has not made it. What it says
        // until then still counts, so `hear` decides when it is over.
        drop(to);
    }
    in_flight.settled().await;
}

async fn send(to: &mut OwnedWriteHalf, work: &mut Work, in_flight: &InFlight) -> io::Result<()> {
    loop {
        let rows = work.next_rows().await;
        if rows.is_empty() {
            // The writer need not wait for others to share the last transaction.
            return write_frame(to, &ToWriter::Flush).await;
        }
        for message in in_flight.add(rows) {
            write_frame(to, &message).await?;
        }
    }
}

/// Ends with the connection.
async fn hear(mut from: OwnedReadHalf, in_flight: &InFlight) {
    while let Ok(Some(ToSender::Ack(ack))) = read_frame(&mut from).await {
        in_flight.acknowledge(&ack);
    }
}

#[cfg(test)]
#[path = "sender_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
