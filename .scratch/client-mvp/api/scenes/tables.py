"""Scene: the application's tables, declared once at import time.

Every process of the application imports this module, so the parent and its tasks
declare the same tables against a confluence of their own.
"""

from datetime import datetime
from typing import NotRequired, TypedDict

from transectpy import Component, Confluence, Json

confluence = Confluence()


class OrgProject(TypedDict):
    """The tenant levels, in the order they are stored."""

    org: str
    project: str


class OrgOnly(TypedDict):
    org: str


class TaskEvent(TypedDict):
    task: str
    event: str
    at: datetime
    attempt: int
    detail: NotRequired[Json]


class JobKey(TypedDict):
    job_id: str


class JobState(TypedDict):
    status: str
    progress: float
    worker: NotRequired[str]


class Heartbeat(TypedDict):
    role: str
    rss_bytes: int


# A time series table: every write adds a row.
task_events = confluence.time_series(TaskEvent, namespace="jobs", name="task_events", tenant=OrgProject)

# A keyed state table: a write replaces the value held for its key.
job_state = confluence.keyed_state(JobKey, JobState, namespace="jobs", name="job_state", tenant=OrgProject)

# A table with fewer levels than the handle binds: it takes `org` and ignores `project`.
org_usage = confluence.time_series(Heartbeat, namespace="jobs", name="org_usage", tenant=OrgOnly)

# A tenant-free table. A library names itself as the component that declared it.
heartbeats = confluence.time_series(
    Heartbeat,
    namespace="ops",
    name="heartbeats",
    tenant=None,
    component=Component("jobs_runtime", version="1.4.0"),
)

# What a handle is opened with. A scope is declared once, like a table, so that a type
# checker can hold the dict given to `get_client` to the tenant's TypedDict.
org_project = confluence.scope(OrgProject)
org_only = confluence.scope(OrgOnly)
