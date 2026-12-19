#![forbid(unsafe_code)]

//! Probe binary for M4: verifies whether `PoolSupervisor` can trap a `CacheWorker`
//! panic under default `panic = "unwind"` vs `--config 'profile.dev.panic="abort"'`.

use std::time::Duration;

use c4_ractor_registry::{
    CacheWorkerMsg, PRIMARY_CACHE_NAME, PoolSupervisor, PoolSupervisorArgs, PoolSupervisorMsg,
};
use ractor::{Actor, ActorRef};

#[tokio::main]
async fn main() {
    let (supervisor, supervisor_handle) =
        Actor::spawn(None, PoolSupervisor, PoolSupervisorArgs::default())
            .await
            .expect("PoolSupervisor should start");

    let worker: ActorRef<CacheWorkerMsg> = ractor::registry::where_is(PRIMARY_CACHE_NAME)
        .expect("primary_cache should be registered")
        .into();

    worker
        .cast(CacheWorkerMsg::SimulateCrash)
        .expect("SimulateCrash cast should succeed");

    let deadline = Duration::from_secs(2);
    let recovered = tokio::time::timeout(deadline, async {
        loop {
            let count = supervisor
                .call(PoolSupervisorMsg::GetRestartCount, Some(Duration::from_secs(1)))
                .await
                .expect("GetRestartCount send should succeed")
                .expect("GetRestartCount should reply");
            if count >= 1 {
                return count;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("timed out waiting for PoolSupervisor restart");

    println!("RECOVERED restart_count={recovered}");

    supervisor
        .stop_and_wait(Some("probe done".to_string()), Some(Duration::from_secs(2)))
        .await
        .expect("supervisor stop_and_wait should complete");
    supervisor_handle
        .await
        .expect("supervisor handle should complete");
}
