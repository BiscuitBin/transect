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


confluence = Confluence()
by_project = confluence.time_series(RequestLog, namespace="web", name="request_log", tenant=OrgProject)
no_tenant = confluence.time_series(RequestLog, namespace="web", name="request_all", tenant=None)
settings = confluence.keyed_state(SettingKey, Setting, namespace="web", name="settings", tenant=OrgProject)

with confluence.get_client(tenant={"org": "a", "project": "b"}) as client:
    client.to(by_project).write({"path": "/", "status": "200"})  # B1 wrong value type
    client.to(by_project).write({"path": "/"})  # B2 missing required key
    client.to(by_project).write({"path": "/", "status": 200, "extra": 1})  # B3 unknown key
    client.to(settings).write({"name": "theme"})  # B4 keyed table with one dict
    client.to(by_project).write({"path": "/", "status": 200}, {"value": "x"})  # B5 time series with two dicts
    client.to(settings).write({"value": "dark"}, {"name": "theme"})  # B6 key and values swapped
    client.to(by_project).write({"path": "/", "status": 200}, tenant={"org": "c", "team": "d"})  # B7 wrong level on the write
    client.to(no_tenant).write({"path": "/", "status": 200}, tenant={"org": "c"})  # B8 tenant named for a tenant-free table

with confluence.get_client(tenant={"ogr": "a", "project": "b"}) as typo:  # B9 misspelt level on the handle
    typo.to(by_project).write({"path": "/", "status": 200})

with confluence.get_client(tenant={"org": "a"}) as partial:  # B10 handle lacks a level the table declares
    partial.to(by_project).write({"path": "/", "status": 200})

loose = {"path": "/", "status": 200}
with confluence.get_client() as bare:
    bare.to(no_tenant).write(loose)  # B11 a dict built without the TypedDict annotation (not a mistake at run time)
