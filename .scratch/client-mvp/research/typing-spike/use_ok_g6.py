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


confluence = Confluence(); org_project = confluence.scope(OrgProject); org_only = confluence.scope(Org)
by_project = confluence.time_series(RequestLog, namespace="web", name="request_log", tenant=OrgProject)
by_org = confluence.time_series(RequestLog, namespace="web", name="request_by_org", tenant=Org)
no_tenant = confluence.time_series(RequestLog, namespace="web", name="request_all", tenant=None)
settings = confluence.keyed_state(SettingKey, Setting, namespace="web", name="settings", tenant=OrgProject)

# 1. A bare dict literal on the handle, then tables with two levels, one and none.
with confluence.get_client(org_project, {"org": "a", "project": "b"}) as client:
    client.write(by_project, {"path": "/", "status": 200})
    client.write(by_project, {"path": "/", "status": 200, "note": "x"})
    client.write(by_org, {"path": "/", "status": 200})
    client.write(no_tenant, {"path": "/", "status": 200})
    client.write(settings, {"name": "theme"}, {"value": "dark"})
    # 2. A tenant named on the write replaces the handle's.
    client.write(by_project, {"path": "/", "status": 200}, tenant={"org": "c", "project": "d"})

# 3. A handle with no tenant.
with confluence.get_client() as bare:
    bare.write(no_tenant, {"path": "/", "status": 200})
    bare.write(by_project, {"path": "/", "status": 200}, tenant={"org": "c", "project": "d"})

# 4. A row and a tenant held in annotated variables.
row: RequestLog = {"path": "/", "status": 200}
scope: OrgProject = {"org": "a", "project": "b"}
with confluence.get_client(org_project, scope) as typed:
    typed.write(by_project, row)
    typed.write(by_org, row)
    typed.write(no_tenant, row)

# 5. A handle with one level, and the write names both: the write's tenant replaces the handle's.
with confluence.get_client(org_only, {"org": "a"}) as partial:
    partial.write(by_org, {"path": "/", "status": 200})
    partial.write(by_project, {"path": "/", "status": 200}, tenant={"org": "a", "project": "b"})

# 6. A tenant-free keyed table takes any handle.
flags = confluence.keyed_state(SettingKey, Setting, namespace="web", name="flags", tenant=None)
with confluence.get_client(org_project, {"org": "a", "project": "b"}) as client:
    client.write(flags, {"name": "beta"}, {"value": "on"})
with confluence.get_client() as bare:
    bare.write(flags, {"name": "beta"}, {"value": "on"})
