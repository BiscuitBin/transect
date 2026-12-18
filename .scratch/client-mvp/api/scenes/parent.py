"""Scene: the parent process of the first application.

It starts up to eight tasks at once as subprocesses, writes rows of its own, and sweeps:
it pushes what finished and killed tasks left under the shared root.
"""

import logging
import os
import signal
import subprocess
import sys
from datetime import timedelta
from types import FrameType

from scenes.tables import confluence, heartbeats
from transectpy import Producer, Production

ROOT = "/var/lib/jobs/transect"
ENDPOINT = "http://collector.internal:8080"

log = logging.getLogger("jobs.parent")


def exit_normally(signum: int, frame: FrameType | None) -> None:
    """Transect installs no signal handler. The host turns SIGTERM into a normal exit, so
    that the establish block ends and what is queued is stored."""
    raise SystemExit(0)


def main(jobs: list[str]) -> None:
    signal.signal(signal.SIGTERM, exit_normally)

    reporter = Production(
        root=ROOT,
        endpoint=ENDPOINT,
        producer=Producer("jobs", process="parent"),  # host name and pid are detected
        sweep=True,  # also push what tasks leave behind; a final push at the end follows from it
    )

    # The top-level block of the process. The block is the run.
    with confluence.establish(reporter) as run:
        log.info("started", extra={"transect_run_id": run.id})

        tasks = [
            subprocess.Popen(
                [sys.executable, "-m", "scenes.task", job],
                # Transect reads no environment variable. The host passes the parent's run
                # id, and the task hands it to its own producer settings.
                env={**os.environ, "JOBS_PARENT_RUN_ID": run.id},
            )
            for job in jobs[:8]
        ]

        with confluence.get_client() as client:
            client.write(heartbeats, {"role": "parent", "rss_bytes": 48_000_000})

        # Wait for the tasks before this block ends, so that the last sweep sees their files.
        for task in tasks:
            task.wait(timeout=timedelta(minutes=10).total_seconds())

        # What the client says about itself: a snapshot, and the host's logs. Nothing else.
        snapshot = confluence.diagnostics()
        if snapshot.run is not None and snapshot.run.push_status == "failing":
            log.warning("the receiver is not taking files", extra={"failures": snapshot.run.push_failures})


if __name__ == "__main__":
    main(sys.argv[1:])
