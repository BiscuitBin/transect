"""Scene: mistakes a type checker reports before the code runs.

At run time none of these writes raises: each is dropped and counted. The checker is what
tells the developer first.

Every numbered line carries one comment for each checker: `type: ignore` for mypy,
`pyright: ignore` for pyright and `ty: ignore` for ty. Each checker reads only its own,
and fails this file if one of its own is no longer needed. So the file proves, line by
line, that each checker reports the line.

What it does not prove for mypy is which argument is wrong. A write has two signatures, one
for a handle that supplies the tenant and one for a write that names it, and mypy words a
mistake in either as `call-overload`. pyright and ty still name the argument or the key.
"""

from datetime import UTC, datetime

from scenes.tables import Heartbeat, JobKey, TaskEvent, confluence, heartbeats, job_state, org_only, org_project, task_events
from transectpy import Producer, Production

beat: Heartbeat = {"role": "task", "rss_bytes": 1}
key: JobKey = {"job_id": "job-7"}
event: TaskEvent = {"task": "t", "event": "start", "at": datetime.now(UTC), "attempt": 1}

with confluence.get_client(org_project, {"org": "acme", "project": "billing"}) as client:
    # 1. A value of the wrong type.
    client.write(heartbeats, {"role": "task", "rss_bytes": "many"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[invalid-argument-type, no-matching-overload]

    # 2. A required column left out.
    client.write(heartbeats, {"role": "task"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[missing-typed-dict-key, no-matching-overload]

    # 3. A column the table does not have.
    client.write(heartbeats, {"role": "task", "rss_bytes": 1, "cpu": 0.5})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload, unknown-typed-dict-constructor-key]

    # 4. A keyed state table given one dict.
    client.write(job_state, key)  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

    # 5. A time series table given two.
    client.write(heartbeats, beat, key)  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

    # 6. The key and the values the wrong way round.
    client.write(job_state, {"status": "done", "progress": 1.0}, {"job_id": "job-7"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]

    # 7. A level on the write that the table does not declare.
    client.write(task_events, event, tenant={"org": "acme", "team": "core"})  # type: ignore[typeddict-item, typeddict-unknown-key]  # pyright: ignore[reportCallIssue]  # ty: ignore[missing-typed-dict-key, no-matching-overload, unknown-typed-dict-constructor-key]

    # 8. A tenant named for a tenant-free table.
    client.write(heartbeats, beat, tenant={"org": "acme"})  # type: ignore[arg-type]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

    # 9. A dict built without its TypedDict. Annotated, as `beat` is above, it passes.
    loose = {"role": "task", "rss_bytes": 1}
    client.write(heartbeats, loose)  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]

    # 10. Something that is not a table.
    client.write("ops.heartbeats", beat)  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]

# 11. A level misspelt where the handle is opened.
with confluence.get_client(org_project, {"ogr": "acme", "project": "billing"}):  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType]  # ty: ignore[invalid-argument-type, missing-typed-dict-key, unknown-typed-dict-constructor-key]
    pass

# 12. A handle whose tenant lacks a level the table declares.
with confluence.get_client(org_only, {"org": "acme"}) as partial:
    partial.write(task_events, event)  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

# 13. No tenant on the handle or on the write, for a table that declares one.
with confluence.get_client() as bare:
    bare.write(task_events, event)  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

# 14. A declaration with no tenant. It has no default, so that leaving it out is a choice.
confluence.time_series(Heartbeat, namespace="ops", name="untyped")  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

# 15. A setting of the wrong type.
Producer("jobs", host=7)  # type: ignore[arg-type]  # pyright: ignore[reportArgumentType]  # ty: ignore[invalid-argument-type]

# 16. A production reporter with no producer.
Production(root="/var/lib/jobs/transect", endpoint="http://collector.internal:8080")  # type: ignore[call-arg]  # pyright: ignore[reportCallIssue]  # ty: ignore[missing-argument]
