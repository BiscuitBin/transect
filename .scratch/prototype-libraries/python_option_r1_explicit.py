# PROTOTYPE, KEPT FOR THE RECORD: see README.md beside it for its purpose,
# scope, strawman index and where its claims end. Not runnable, not imported
# by anything, and not collected by pytest. It proposes and adopts nothing;
# where it disagrees with docs/specs/transect-client.allium, the spec wins.
"""Python sketch of Option R1 (explicit hand-off) with optional host namespace
override (Option N2).

Shows:
1. A third-party library (`acme_http_pool`) declaring its tables against a
   host-supplied `Confluence`, with no global state.
2. A host application wiring the library before `establish(Production(...))`.
3. Isolated library unit tests and host tests using `Fake()`.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

# Hypothetical public surface of transectpy (illustrative only).
# STRAWMAN (Q16, Q20, Q35): concrete names, constructor shapes, and placeholder
# error type (`DeclarationError`).
from transectpy import (  # type: ignore[import-not-found]
    Attribution,
    ClientHandle,
    Config,
    Confluence,
    DeclarationError,
    Fake,
    Production,
    Table,
    TableKind,
    TenantScope,
    WriteOutcome,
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


@dataclass(frozen=True)
class PoolTables:
    """Handles to the library's tables registered on one Confluence."""

    acquire: Table[PoolAcquire]
    health: Table[PoolHealth]


# Option R1 (+ Option N2): the library never creates or looks up a global
# Confluence. The host passes its Confluence once during start-up, and may
# optionally override the namespace to avoid collisions or match downstream
# publishing boundaries (Q9).
#
# COST 1 (Host wiring): every host must explicitly call `register_tables(...)`
# for each instrumented library; transitive dependencies stay invisible unless
# intermediate libraries thread `Confluence` or re-export a binder.
def register_tables(
    confluence: Confluence,
    *,
    namespace: str = "acme_http_pool",  # STRAWMAN (Q9, Q20): ASCII [A-Za-z0-9_]
) -> PoolTables:
    """Declare acme_http_pool's tables against `confluence`.

    Redeclaring with the same definition returns the existing Table
    (RedeclareIdenticalTable). Any conflicting definition or invalid name
    raises DeclarationError loudly (LoudFailure; Q36 interim).
    """
    acquire = confluence.declare_table(
        namespace=namespace,
        name="pool_acquire",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_SCOPED,  # required; omitting raises
        row_type=PoolAcquire,
    )
    health = confluence.declare_table(
        namespace=namespace,
        name="pool_health",
        kind=TableKind.KEYED_STATE,
        tenant_scope=TenantScope.TENANT_FREE,
        row_type=PoolHealth,
        key=frozenset({"pool"}),  # key is a set (Q20 settled)
    )
    return PoolTables(acquire=acquire, health=health)


class HttpPool:
    """Library object that writes rows through a host-supplied `ClientHandle`.
    Never calls `establish`, never fails or blocks on a write."""

    def __init__(self, name: str, *, tables: PoolTables | None = None) -> None:
        self._name = name
        self._tables = tables

    def request(
        self,
        url: str,
        *,
        # COST 2 (Signature plumbing): library methods that emit telemetry must
        # accept a `ClientHandle` (or store handles), changing public
        # signatures — in exchange for carrying the host's tenant binding
        # without owning handle lifetime (OneThreadOrTaskPerHandle, Q27).
        telemetry: ClientHandle | None = None,
    ) -> int:
        # ... perform HTTP call ...
        wait_ms = 1.4
        if telemetry is not None and self._tables is not None:
            # Never fails, never blocks, returns nothing (NeverFailsNeverBlocks;
            # Q37 settles that Python raises if `telemetry` is already closed).
            telemetry.write(
                self._tables.acquire,
                PoolAcquire(pool=self._name, wait_ms=wait_ms, reused=True),
            )
            # Tenant-free table: handle's tenant is NOT applied and NOT dropped.
            telemetry.write(
                self._tables.health,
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
    # Host owns Config (Q16) and creates the Confluence BEFORE any library
    # declares tables, so every table receives the host's Config cleanly.
    confluence = Confluence(
        Config(queue_capacity=10_000, max_row_size=65_536)  # STRAWMAN (Q16)
    )

    host_orders = confluence.declare_table(
        namespace="billing",
        name="orders",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_SCOPED,
        row_type=HostOrder,
    )

    # Host explicitly registers each instrumented library before establish.
    # Assigning a distinct namespace up front avoids colliding with other
    # libraries (see COST 3 in the refusal test below on why catch-and-retry
    # after a partial multi-table registration leaves orphans).
    pool_tables = register_tables(confluence, namespace="billing_http_pool")
    pool = HttpPool("payments", tables=pool_tables)

    # STRAWMAN (Q35): Production takes a required location; Fake takes none.
    with confluence.establish(Production(data_dir)):
        with confluence.get_client(tenant="acme") as client:
            status = pool.request("https://payments.example/charge", telemetry=client)
            client.write(host_orders, HostOrder(order_id="ord_1", status=status))


# =============================================================================
# 3. Tests with the Fake reporter (library tests and host tests)
# =============================================================================


def test_library_in_isolation() -> None:
    """Library unit test: private Confluence + Fake, completely parallel-safe."""
    confluence = Confluence(Config(queue_capacity=128, max_row_size=4_096))
    tables = register_tables(confluence)
    pool = HttpPool("unit", tables=tables)

    fake = Fake()
    with confluence.establish(fake):
        with confluence.get_client(tenant="tenant_a") as client:
            pool.request("https://example.test", telemetry=client)

    [acq, health] = fake.writes
    assert acq.namespace == "acme_http_pool"
    assert acq.name == "pool_acquire"
    assert acq.outcome is WriteOutcome.ACCEPTED
    assert acq.attribution is Attribution.ATTRIBUTED
    assert acq.tenant == "tenant_a"
    assert acq.tenant_dropped is False

    assert health.namespace == "acme_http_pool"
    assert health.name == "pool_health"
    assert health.outcome is WriteOutcome.ACCEPTED
    assert health.attribution is Attribution.UNTENANTED
    assert health.tenant is None
    assert health.tenant_dropped is False


def test_host_filters_writes_when_library_shares_confluence() -> None:
    """Host test: library writes appear in the same Fake; host tests filter by
    table namespace and name so adding library tables does not break assertions."""
    confluence = Confluence(Config(queue_capacity=128, max_row_size=4_096))
    host_orders = confluence.declare_table(
        namespace="billing",
        name="orders",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_SCOPED,
        row_type=HostOrder,
    )
    pool_tables = register_tables(confluence)
    pool = HttpPool("payments", tables=pool_tables)

    fake = Fake()
    with confluence.establish(fake):
        with confluence.get_client(tenant="acme") as client:
            status = pool.request("https://payments.example", telemetry=client)
            client.write(host_orders, HostOrder(order_id="ord_1", status=status))

    # Filtering by (namespace, name) matches surface FakeReporterRecords and
    # isolates host assertions from third-party library writes.
    order_writes = [
        w for w in fake.writes if w.namespace == "billing" and w.name == "orders"
    ]
    assert len(order_writes) == 1
    assert order_writes[0].tenant == "acme"
    assert any(
        w.namespace == "acme_http_pool" and w.name == "pool_acquire"
        for w in fake.writes
    )


def test_library_refusal_surfaces_at_host_startup() -> None:
    """Conflicting declaration raises loudly at registration time (LoudFailure)."""
    confluence = Confluence(Config(queue_capacity=128, max_row_size=4_096))
    # Suppose another library already took ("acme_http_pool", "pool_acquire")
    # with a different tenant_scope.
    confluence.declare_table(
        namespace="acme_http_pool",
        name="pool_acquire",
        kind=TableKind.TIME_SERIES,
        tenant_scope=TenantScope.TENANT_FREE,
        row_type=PoolAcquire,
    )
    try:
        register_tables(confluence)
    except DeclarationError:
        # COST 3 (Non-atomic multi-table registration): catching and retrying on
        # the *same* Confluence works cleanly here only because the *first*
        # table (`pool_acquire`) collided. If `pool_health` collided after
        # `pool_acquire` succeeded, `("acme_http_pool", "pool_acquire")` would
        # stay permanently orphaned on `confluence` (entity Confluence: nothing
        # removes a declared table), receiving TableCounters, HandOver
        # definitions, and RunDiagnostics entries on every run.
        register_tables(confluence, namespace="acme_http_pool_v2")
