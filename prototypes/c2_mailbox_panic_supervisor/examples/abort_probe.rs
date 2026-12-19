//! Probe binary exercising `Supervisor` under `panic = "unwind"` vs `panic = "abort"`.
//!
//! Run with:
//! - `cargo run --locked --example abort_probe`
//! - `cargo run --locked --example abort_probe --config 'profile.dev.panic="abort"'`

use c2_mailbox_panic_supervisor::{Command, RestartPolicy, Supervisor};
use tokio::sync::oneshot;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (tx, handle) = Supervisor::spawn(16, RestartPolicy::max_restarts(3));

    tx.send(Command::TriggerPanic)
        .await
        .expect("send TriggerPanic");

    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(Command::IncrementAndGet { reply: reply_tx })
        .await
        .expect("send IncrementAndGet after TriggerPanic");

    let reply = reply_rx
        .await
        .expect("receive IncrementAndGet reply after recovery");
    println!("reply after TriggerPanic: {reply}");

    tx.send(Command::Shutdown).await.expect("send Shutdown");
    let exit = handle.await.expect("join supervisor");
    println!("supervisor exit: {exit:?}");
}
