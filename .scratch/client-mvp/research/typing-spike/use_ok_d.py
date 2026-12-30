"""Every line here should pass with no error, no cast and no annotation beyond the TypedDicts."""
from typing import NotRequired, TypedDict

from transectpy import Confluence


class RequestLog(TypedDict):
    path: str
    status: int
    note: NotRequired[str]


class SettingKey(TypedDict):
    name: str


class Setting(TypedDict):
    value: str


class Org(TypedDict):
    org: str


class OrgProject(TypedDict):
    org: str
    project: str


confluence = Confluence()
by_project = confluence.time_series(RequestLog, namespace="web", name="request_log", tenant=OrgProject)
by_org = confluence.time_series(RequestLog, namespace="web", name="request_by_org", tenant=Org)
no_tenant = confluence.time_series(RequestLog, namespace="web", name="request_all", tenant=None)
settings = confluence.keyed_state(SettingKey, Setting, namespace="web", name="settings", tenant=OrgProject)

# 1. A bare dict literal on the handle, then tables with two levels, one and none.
with confluence.get_client(tenant={"org": "a", "project": "b"}) as client:
    by_project.write(client, {"path": "/", "status": 200})
    by_project.write(client, {"path": "/", "status": 200, "note": "x"})
    by_org.write(client, {"path": "/", "status": 200})
    no_tenant.write(client, {"path": "/", "status": 200})
    settings.write(client, {"name": "theme"}, {"value": "dark"})
    # 2. A tenant named on the write replaces the handle's.
    by_project.write(client, {"path": "/", "status": 200}, tenant={"org": "c", "project": "d"})

# 3. A handle with no tenant.
with confluence.get_client() as bare:
    no_tenant.write(bare, {"path": "/", "status": 200})
    by_project.write(bare, {"path": "/", "status": 200}, tenant={"org": "c", "project": "d"})

# 4. A row and a tenant held in annotated variables.
row: RequestLog = {"path": "/", "status": 200}
scope: OrgProject = {"org": "a", "project": "b"}
with confluence.get_client(tenant=scope) as typed:
    by_project.write(typed, row)
    by_org.write(typed, row)
    no_tenant.write(typed, row)
