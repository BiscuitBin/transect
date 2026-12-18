"""Scene: a keyed state table, and a tenant named on one write."""

from scenes.tables import JobKey, JobState, Scope, confluence, job_state


def record_progress(job_id: str, done: int, total: int) -> None:
    with confluence.get_client(tenant={"org": "acme", "project": "billing"}) as client:
        # The key, then the values. Each write replaces what the key held: the receiver
        # keeps the latest value for each key within each tenant.
        client.write(job_state, {"job_id": job_id}, {"status": "running", "progress": done / total})

        # Held in variables, each dict takes its TypedDict as its annotation.
        key: JobKey = {"job_id": job_id}
        values: JobState = {"status": "done", "progress": 1.0, "worker": "w-3"}
        client.write(job_state, key, values)


def record_for_another_tenant(job_id: str, other: Scope) -> None:
    with confluence.get_client(tenant={"org": "acme", "project": "billing"}) as client:
        # A tenant named on the write replaces the handle's whole tenant for that write.
        client.write(job_state, {"job_id": job_id}, {"status": "queued", "progress": 0.0}, tenant=other)

    # There is no delete. Application code cannot remove an entry, only replace it.
