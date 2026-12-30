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
use tokio::{
    io::AsyncWriteExt,
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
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
            state.connection_broken(&format!("the writer refused this run: {reason}"));
        }
        _ => {}
    }
    None
}

/// Sends the run's rows until the connection ends, or until the run is ending and the writer
/// has acknowledged every one that was sent. A writer that is ending says so, and the rows
/// that were not under way by then stay on the queue for the next one. No row is ever sent
/// twice, so one that was sent and not acknowledged is lost.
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

/// Ends once the run is ending and all that was sent is settled.
async fn forward(mut to: OwnedWriteHalf, work: &mut Work, in_flight: &InFlight) {
    // When it fails, what the writer still says counts, and `hear` decides when it is over.
    send(&mut to, work, in_flight).await.ok();
    // A run that goes on hears its writer out, until that ends the connection.
    work.stopping.asked().await;
    in_flight.settled().await;
}

/// Ends when nothing more is to be sent on this connection.
#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn send(to: &mut OwnedWriteHalf, work: &mut Work, in_flight: &InFlight) -> io::Result<()> {
    loop {
        let rows = tokio::select! {
            biased;
            () = in_flight.closing.notified() => return to.shutdown().await,
            rows = work.next_rows() => rows,
        };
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
    loop {
        match read_frame(&mut from).await {
            Ok(Some(ToSender::Ack(ack))) => in_flight.acknowledge(&ack),
            Ok(Some(ToSender::Closing)) => in_flight.closing.notify_one(),
            _ => return,
        }
    }
}

#[cfg(test)]
#[path = "sender_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
