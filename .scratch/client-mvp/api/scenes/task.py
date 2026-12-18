"""Scene: one task of the first application.

A subprocess that runs for less than a second or for minutes, and may write 100,000 rows.
It has its own run, queue and files, and pushes its own files while it runs. What it has
not pushed when it exits, or is killed, the parent sweeps.
"""

import os
import sys
from datetime import UTC, datetime

from scenes.tables import OrgProject, confluence, heartbeats, org_project, org_usage, task_events
from transectpy import Producer, Production


def run_task(job: str, tenant: OrgProject) -> None:
    reporter = Production(
        root="/var/lib/jobs/transect",  # the same root as the parent; each run gets its own folder
        endpoint="http://collector.internal:8080",
        producer=Producer(
            "jobs",
            process="task",
            parent_run_id=os.environ.get("JOBS_PARENT_RUN_ID"),
        ),
        # sweep is off, so the block ends without waiting for a push: a task exits at once.
    )

    with confluence.establish(reporter):
        # One handle for one unit of work. It binds the tenant for every write through it.
        with confluence.get_client(org_project, tenant) as client:
            for attempt in range(1, 4):
                client.write(
                    task_events,
                    {
                        "task": job,
                        "event": "attempt",
                        "at": datetime.now(UTC),
                        "attempt": attempt,
                        "detail": {"queue": "default", "retries": [1, 2]},
                    },
                )

            # This table declares `org` only. It takes that level and ignores `project`.
            client.write(org_usage, {"role": "task", "rss_bytes": 31_000_000})

            # A tenant-free table stores no tenant, whatever the handle binds.
            client.write(heartbeats, {"role": "task", "rss_bytes": 31_000_000})

            # A write never raises and never blocks. A row that does not fit is dropped and
            # counted as rejected_invalid; a full queue counts rejected_queue_full or evicts.


if __name__ == "__main__":
    run_task(sys.argv[1], {"org": "acme", "project": "billing"})
