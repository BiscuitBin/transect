# PROTOTYPE, KEPT FOR THE RECORD: see README.md for its purpose, scope and
# where its claims end. Not runnable. It proposes and adopts nothing; see
# transectpy_sketch.py for the contract and the strawman and divergence
# indexes.
"""Scene 2: a worker. establish wraps main(); one handle per job; a keyed
state table; a burst that fills one table's queue and not another's."""

from __future__ import annotations

import logging
from datetime import UTC, datetime
from enum import StrEnum
from pathlib import Path

from transectpy_sketch import Config, Confluence, Reporter, Production

# The host configures logging; the client only emits to "transectpy".
logging.basicConfig(level=logging.INFO)

confluence = Confluence(Config(queue_capacity=1_000))  # STRAWMAN (Q16) override


class Ns(StrEnum):
    JOBS = "jobs"


@confluence.keyed_state(Ns.JOBS, key="job_id", tenant_scoped=True)
class JobState:
    job_id: str
    phase: str          # queued | running | done | failed
    progress: float
    updated_by: str


@confluence.time_series(Ns.JOBS, tenant_scoped=True)
class ItemProcessed:
    job_id: str
    item: int
    ok: bool


@confluence.time_series(Ns.JOBS, tenant_scoped=False)
class Heartbeat:
    worker: str
    at: datetime        # the application's own time is a declared column


def run_job(job) -> None:
    # One handle per job, bound to the job's tenant.
    with confluence.get_client(tenant=job.tenant_id) as client:
        # Written several times. Each write is queued (STRAWMAN Q3: no
        # coalescing); the store keeps one value per (tenant, job_id), and
        # only the latest not-yet-confirmed value is handed over
        # (LatestValuePerKey). The earlier ones become "replaced".
        client.write(JobState(job_id=job.id, phase="running", progress=0.0, updated_by="w1"))

        for i, item in enumerate(job.items):
            # A burst: 50 000 items against a queue of 1 000. If the data
            # writer falls behind, item_processed fills and further rows are
            # rejected_queue_full: counted, and one WARNING (the onset) goes to
            # the "transectpy" logger now, e.g.
            #   WARNING transectpy: rows lost: jobs.item_processed queue_full (onset)
            # Nothing more is logged for that kind and table until establish
            # ends, when one record gives the total.
            client.write(ItemProcessed(job_id=job.id, item=i, ok=process(item)))

            # job_state and heartbeat have queues of their own, so the burst
            # does not refuse these (RefuseRowWhenQueueFull: other tables are
            # unaffected).
            if i % 1_000 == 0:
                client.write(JobState(job_id=job.id, phase="running",
                                      progress=i / len(job.items), updated_by="w1"))
                client.write(Heartbeat(worker="w1", at=datetime.now(UTC)))

        client.write(JobState(job_id=job.id, phase="done", progress=1.0, updated_by="w1"))


def main(reporter: Reporter) -> None:
    # main does not know which reporter it was given, and nothing below names
    # Production or Fake (DIVERGES D1, D2). A test can call main(Fake()) and
    # read fake.writes afterwards; that is the point of passing the reporter in.
    with confluence.establish(reporter):
        for job in poll_jobs():
            run_job(job)
    # Here, after the block: still-queued rows were counted lost_shutdown
    # (the reporter reported them through report_loss as closing began, so the
    # confluence logged an onset record for that kind then), and each open
    # episode logged its total, e.g.
    #   WARNING transectpy: rows lost: jobs.item_processed queue_full total=48120
    #   WARNING transectpy: rows lost: jobs.item_processed shutdown total=212
    # Diagnostics still describe this run (STRAWMAN Q29: latest run only).
    d = confluence.diagnostics()
    for t in d.run.tables:
        if t.rejected_queue_full or t.lost_shutdown:
            print(t.namespace, t.name, t.accepted, t.rejected_queue_full, t.lost_shutdown)


def process(item) -> bool: ...
def poll_jobs(): ...


if __name__ == "__main__":
    main(Production(Path("/var/lib/worker/transect")))
