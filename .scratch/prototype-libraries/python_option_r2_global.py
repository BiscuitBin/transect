# PROTOTYPE, KEPT FOR THE RECORD: see README.md beside it for its purpose,
# scope, strawman index and where its claims end. Not runnable, not imported
# by anything, and not collected by pytest. It proposes and adopts nothing;
# where it disagrees with docs/specs/transect-client.allium, the spec wins.
"""Python sketch of Option R2 (process-global default confluence, with optional
explicit override for tests).

Shows:
1. A third-party library (`acme_http_pool`) declaring its tables at module
   import time against `default_confluence()`, with zero host wiring required.
2. A host application calling `default_confluence().establish(Production(...))`
   and automatically receiving the library's tables and writes.
3. Both what R2 avoids (host registration wiring, transitive-library plumbing)
   and its concrete trade-offs: Config ordering (Q16), parallel test races on
   the default confluence (`OneRunInForcePerConfluence`), and cross-confluence
   writes (Q24) when mixing explicit and default confluences.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

# Hypothetical public surface of transectpy (illustrative only).
# STRAWMAN (Q16, Q20, Q35): concrete names, constructor shapes, and placeholder
# error types (`DeclarationError`, `AlreadyEstablished`).
from transectpy import (  # type: ignore[import-not-found]
    AlreadyEstablished,
    Attribution,
    ClientHandle,
    Config,
    Confluence,
    Fake,
    Production,
    Table,
    TableKind,
    TenantScope,
    WriteOutcome,
    default_confluence,
)


# =============================================================================
# 1. Third-party library: acme_http_pool
# =============================================================================


# STRAWMAN (Q20): row shape as a dataclass stand-in; names use ASCII
# [A-Za-z0-9_] (lowercase here by convention; case folding is open in Q20).
@dataclass(frozen=True)
class PoolAcquire:
    pool: str
    wait_ms: float
    reused: bool


@dataclass(frozen=True)
class PoolHealth:
    pool: str
    open_conns: int
    idle_conns: int


def _declare_on(confluence: Confluence) -> tuple[Table[PoolAcquire], Table[PoolHealth]]:
    """Declare acme_http_pool's tables against `confluence`.

    Convention-based namespace (Option N1): uses the library's package name in
    ASCII letters, digits, and underscores (Q20 settled; case folding open).
    """
    acquire = confluence.declare_table(
        namespace="acme_http_pool",  # STRAWMAN (Q9, Q20)
        name="pool_acquire",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_SCOPED,
        row_type=PoolAcquire,
    )
    health = confluence.declare_table(
        namespace="acme_http_pool",
        name="pool_health",
        kind=TableKind.KEYED_STATE,
        tenant_scope=TenantScope.TENANT_FREE,
        row_type=PoolHealth,
        key=frozenset({"pool"}),  # key is a set (Q20 settled)
    )
    return acquire, health


# Import-time declaration against the process-global default confluence.
#
# WHAT R2 AVOIDS: host applications need no per-library `register_tables(...)`
# wiring call, transitive libraries register automatically when imported, and
# library functions need no `Confluence` plumbing just to emit telemetry.
#
# COST 1 (Q16 Config ordering): This line runs at `import acme_http_pool`,
# BEFORE the host's `main()` can configure `Config(queue_capacity, max_row_size)`.
# In today's spec, `DeclareTable` attaches `config.queue_capacity` and
# `config.max_row_size` when the table is first declared. Option R2 therefore
# requires either defaults/env configuration, a `configure()` phase before
# `establish`, or deferring capacity/max_row_size binding until `establish`.
#
# COST 2 (Q36 late refusal): If the host imports this module lazily inside a
# request handler while a run is in force and another library already took
# ("acme_http_pool", "pool_acquire") with a different schema, an unhandled
# DeclarationError aborts that import during the request (under Q36's interim).
_DEFAULT_ACQUIRE, _DEFAULT_HEALTH = _declare_on(default_confluence())


class HttpPool:
    """Library object that needs zero host wiring for the default confluence,
    yet still accepts an explicit `confluence=` so unit tests can isolate."""

    def __init__(
        self,
        name: str,
        *,
        confluence: Confluence | None = None,
    ) -> None:
        self._name = name
        if confluence is None:
            self._confluence = default_confluence()
            self._acquire = _DEFAULT_ACQUIRE
            self._health = _DEFAULT_HEALTH
        else:
            self._confluence = confluence
            self._acquire, self._health = _declare_on(confluence)

    def request(
        self,
        url: str,
        *,
        telemetry: ClientHandle | None = None,
    ) -> int:
        # ... perform HTTP call ...
        wait_ms = 1.4
        if telemetry is not None:
            # COST 3 (Q24 cross-confluence write): If the host created its own
            # `Confluence(...)` instead of using `default_confluence()`, and
            # passed a handle from that confluence into an `HttpPool` built with
            # `confluence=None`, `self._acquire` belongs to `default_confluence()`
            # while `telemetry` belongs to the host's confluence -> discarded
            # and counted on the handle's confluence (Q24 settled; counter name
            # open).
            # Never fails, never blocks, returns nothing (NeverFailsNeverBlocks;
            # Q37 settles that Python raises if `telemetry` is already closed).
            telemetry.write(
                self._acquire,
                PoolAcquire(pool=self._name, wait_ms=wait_ms, reused=True),
            )
            telemetry.write(
                self._health,
                PoolHealth(pool=self._name, open_conns=4, idle_conns=2),
            )
        else:
            # Without a host handle, the library can still open a short-lived
            # untenanted handle on its confluence (OneThreadOrTaskPerHandle,
            # Q27; tenant-scoped rows are marked `unattributed`; before
            # `establish`, writes count as `discarded_not_established`).
            with self._confluence.get_client() as client:
                client.write(
                    self._acquire,
                    PoolAcquire(pool=self._name, wait_ms=wait_ms, reused=True),
                )
                client.write(
                    self._health,
                    PoolHealth(pool=self._name, open_conns=4, idle_conns=2),
                )
        return 200


# =============================================================================
# 2. Host application
# =============================================================================


@dataclass(frozen=True)
class HostOrder:
    order_id: str
    status: int


def run_host_app(data_dir: Path) -> None:
    # Host uses the same process-global default confluence. No manual library
    # registration call is needed: `acme_http_pool` already declared on import,
    # and `AttachRun` opens TableCounters for every declared table.
    confluence = default_confluence()
    host_orders = confluence.declare_table(
        namespace="billing",
        name="orders",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_SCOPED,
        row_type=HostOrder,
    )

    pool = HttpPool("payments")  # zero telemetry wiring required

    # STRAWMAN (Q35): Production takes a required location; Fake takes none.
    with confluence.establish(Production(data_dir)):
        with confluence.get_client(tenant="acme") as client:
            status = pool.request("https://payments.example/charge", telemetry=client)
            client.write(host_orders, HostOrder(order_id="ord_1", status=status))


# =============================================================================
# 3. Tests with the Fake reporter (parallelism & isolation trade-offs)
# =============================================================================


def test_library_with_explicit_confluence_override() -> None:
    """Safe for parallel test runners ONLY because HttpPool accepts an explicit
    `confluence=` parameter (hybrid R2 + R1)."""
    # STRAWMAN (Q16): Config validates values up front; Confluence() stays infallible.
    private = Confluence(Config(queue_capacity=128, max_row_size=4_096))
    pool = HttpPool("unit", confluence=private)

    fake = Fake()
    with private.establish(fake):
        with private.get_client(tenant="tenant_a") as client:
            pool.request("https://example.test", telemetry=client)

    [acq, _health] = fake.writes
    assert acq.namespace == "acme_http_pool"
    assert acq.name == "pool_acquire"
    assert acq.outcome is WriteOutcome.ACCEPTED
    assert acq.attribution is Attribution.ATTRIBUTED
    assert acq.tenant == "tenant_a"


def test_default_confluence_forbids_overlapping_establishes() -> None:
    """Demonstrates the parallel-test hazard of a pure global confluence:
    `OneRunInForcePerConfluence` refuses any nested or concurrent `establish`
    loudly (placeholder `AlreadyEstablished`), so parallel tests sharing
    `default_confluence()` must be serialised."""
    fake_a = Fake()
    fake_b = Fake()
    with default_confluence().establish(fake_a):
        try:
            with default_confluence().establish(fake_b):
                pass
        except AlreadyEstablished:
            # Expected by `OneRunInForcePerConfluence`; fake_a's run continues.
            pass
