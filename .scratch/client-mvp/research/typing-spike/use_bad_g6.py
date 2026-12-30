"""Every numbered line here is a mistake the checker should report."""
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
no_tenant = confluence.time_series(RequestLog, namespace="web", name="request_all", tenant=None)
settings = confluence.keyed_state(SettingKey, Setting, namespace="web", name="settings", tenant=OrgProject)

with confluence.get_client(org_project, {"org": "a", "project": "b"}) as client:
    client.write(by_project, {"path": "/", "status": "200"})  # B1 wrong value type
    client.write(by_project, {"path": "/"})  # B2 missing required key
    client.write(by_project, {"path": "/", "status": 200, "extra": 1})  # B3 unknown key
    client.write(settings, {"name": "theme"})  # B4 keyed table with one dict
    client.write(by_project, {"path": "/", "status": 200}, {"value": "x"})  # B5 time series with two dicts
    client.write(settings, {"value": "dark"}, {"name": "theme"})  # B6 key and values swapped
    client.write(by_project, {"path": "/", "status": 200}, tenant={"org": "c", "team": "d"})  # B7 wrong level on the write
    client.write(no_tenant, {"path": "/", "status": 200}, tenant={"org": "c"})  # B8 tenant named for a tenant-free table

with confluence.get_client(org_project, {"ogr": "a", "project": "b"}) as typo:  # B9 misspelt level on the handle
    typo.write(by_project, {"path": "/", "status": 200})

with confluence.get_client(org_only, {"org": "a"}) as partial:  # B10 handle lacks a level the table declares
    partial.write(by_project, {"path": "/", "status": 200})

loose = {"path": "/", "status": 200}
with confluence.get_client() as bare:
    bare.write(no_tenant, loose)  # B11 a dict built without the TypedDict annotation (not a mistake at run time)
    bare.write(by_project, {"path": "/", "status": 200})  # B12 no tenant on the handle or the write, for a table that declares one

flags = confluence.keyed_state(SettingKey, Setting, namespace="web", name="flags", tenant=None)
with confluence.get_client() as bare:
    bare.write(flags, {"name": "beta"}, {"value": "on"}, tenant={"org": "c"})  # B13 tenant named for a tenant-free keyed table


def handle(tenant: dict[str, str]) -> None:
    with confluence.get_client(org_project, tenant):  # B14 a tenant held as a plain dict[str, str] (not a mistake at run time)
        pass
