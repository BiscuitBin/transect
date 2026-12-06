# PROTOTYPE, KEPT FOR THE RECORD: see README.md for its purpose, scope and
# where its claims end. Not runnable, and FastAPI need not be installed. It
# proposes and adopts nothing; see transectpy_sketch.py for the
# contract and the strawman and divergence indexes.
"""Scene 1: a web service. Declarations in a telemetry module, establish in
the lifespan, one handle per request."""

from __future__ import annotations

# ---------------------------------------------------------------- telemetry.py
from enum import StrEnum

from transectpy_sketch import Confluence, Json, Production  # would be `import transectpy`

confluence = Confluence()  # STRAWMAN (Q16): Config from TRANSECT_* env vars


class Ns(StrEnum):  # STRAWMAN (Q9/Q10): the recommended idiom; .value is stored
    WEB = "web"
    BUILD = "build"


@confluence.time_series(Ns.WEB, tenant_scoped=True)  # table "request_log" (Q20)
class RequestLog:
    route: str
    status: int
    duration_ms: float
    user_agent: str | None = None  # optional column
    extra: Json | None = None


@confluence.time_series(Ns.BUILD, tenant_scoped=False, name="build_info")
class BuildInfo:
    version: str
    git_sha: str


# A write at import time, before any establish: no run is in force, so it is
# discarded and counted in diagnostics().discarded_not_established. Nothing
# raises; nothing is logged (Q22 "until decided": confluence-wide discards are
# counted, not logged).
with confluence.get_client() as c:
    c.write(BuildInfo(version="1.4.2", git_sha="abc123"))


# ---------------------------------------------------------------- app.py
import time
from contextlib import asynccontextmanager
from pathlib import Path

from fastapi import FastAPI, Request

# from telemetry import confluence, RequestLog, BuildInfo


class Settings:  # stand-in for the application's own settings object
    transect_dir = Path("/var/lib/myapp/transect")


settings = Settings()


@asynccontextmanager
async def lifespan(app: FastAPI):
    # Runs once per worker process, and multi-worker servers meet the
    # one-writer rule in one of two ways:
    # * workers forked from a parent that already imported this module (a
    #   preloaded app) hold an inherited confluence: establish raises
    #   InheritedConfluence, for any reporter (DIVERGES D3);
    # * workers forked from a parent that never created a confluence (no
    #   preload) are not forked children in the spec's sense (HostProcess:
    #   forked from a process "in which a confluence existed"). Each imports
    #   the app, creates its own confluence, and all but the first raise
    #   LocationClaimed on a shared location.
    # LocationClaimed comes from Production.start, not establish (D3).
    # One writer process per location is the rule (Q17 asks about containers).
    # DIVERGES (D1): the one establish, given the production reporter.
    with confluence.establish(Production(settings.transect_dir)):
        with confluence.get_client() as c:
            # Accepted, untenanted: build_info is tenant-free.
            c.write(BuildInfo(version="1.4.2", git_sha="abc123"))
        yield
    # Leaving the block: still-queued rows are lost_shutdown and counted, the
    # batch in hand gets at most 5 s (STRAWMAN Q26), totals are logged.


app = FastAPI(lifespan=lifespan)

# A handle kept past its block, to show what happens to it.
_leaked_client = None


@app.middleware("http")
async def telemetry(request: Request, call_next):
    global _leaked_client
    started = time.monotonic()
    # STRAWMAN (Q27): a plain `with` in async code; nothing in it blocks.
    # STRAWMAN (Q2): a tenant_id of "" would count as no tenant.
    with confluence.get_client(tenant=request.state.tenant_id) as client:
        request.state.telemetry = client
        response = await call_next(request)
        elapsed = (time.monotonic() - started) * 1000

        # Normal write: accepted, attributed to the handle's tenant. On a
        # route with no tenant (tenant_id is None, as for /health), the row is
        # still accepted, marked unattributed and counted; it is never
        # attributed to any tenant.
        client.write(RequestLog(route=request.url.path, status=response.status_code,
                                duration_ms=elapsed))

        # The handle's tenant is not applied to a tenant-free table, and that
        # is not a drop: accepted, untenanted, tenant_dropped stays 0.
        client.write(BuildInfo(version="1.4.2", git_sha="abc123"))

        _leaked_client = client
    return response


@app.post("/admin/impersonate/{other}")
async def impersonate(other: str, request: Request):
    client = request.state.telemetry
    # Per-write override: accepted, attributed to `other`, not the handle's
    # tenant (AcceptRow: bound = tenant ?? handle.tenant).
    client.write(RequestLog(route="/admin/impersonate", status=200, duration_ms=0.4),
                 tenant=other)

    # A tenant named on the write for a tenant-free table: still accepted and
    # stored with no tenant, but counted tenant_dropped and logged at WARNING
    # on the first occurrence (STRAWMAN Q33).
    client.write(BuildInfo(version="1.4.2", git_sha="abc123"), tenant=other)
    return {"ok": True}


@app.get("/health")
async def health():
    # The handle from an earlier request outlived its block: this write is
    # silently discarded and counted discarded_client_closed. No error.
    if _leaked_client is not None:
        _leaked_client.write(RequestLog(route="/health", status=200, duration_ms=0.1))
    d = confluence.diagnostics()
    return {
        "discarded_client_closed": d.discarded_client_closed,
        "discarded_not_established": d.discarded_not_established,
        "run": d.run.id if d.run else None,
    }
