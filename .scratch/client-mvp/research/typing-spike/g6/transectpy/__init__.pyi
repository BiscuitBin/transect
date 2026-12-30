# Variant G6: as G2, with one Table class for tenant-free tables too (Table[Row, None]), told apart
# by the type of self. The proposal's stub has this.
# Variant G2 text follows: C's write, a typed handle, and the handle opened through a declared scope that carries
# the call's signature, as a table carries the write's:
#   org_project = confluence.scope(OrgProject);  confluence.get_client(org_project, {...})
from collections.abc import Mapping
from types import TracebackType
from typing import Any, Never, Generic, ParamSpec, Protocol, TypeVar, overload

RowT = TypeVar("RowT", bound=Mapping[str, object])
KeyT = TypeVar("KeyT", bound=Mapping[str, object])
ValueT = TypeVar("ValueT", bound=Mapping[str, object])
TenantT = TypeVar("TenantT", bound=Mapping[str, object])
HandleT = TypeVar("HandleT", bound=Mapping[str, object] | None, covariant=True)
H_contra = TypeVar("H_contra", contravariant=True)
P = ParamSpec("P")

class _Writable(Protocol[P]):
    """A table as a write that names its own tenant sees it."""
    def _accepts(self, *args: P.args, **kwargs: P.kwargs) -> None: ...

class _WritableBy(Protocol[H_contra, P]):
    """A table as a write through a handle whose tenant is H sees it."""
    def _accepts_by(self, handle: H_contra, /, *args: P.args, **kwargs: P.kwargs) -> None: ...

TenantN = TypeVar("TenantN", bound=Mapping[str, object] | None)

class Table(Generic[RowT, TenantN]):
    @overload
    def _accepts(self: Table[RowT, None], row: RowT, /, *, tenant: Never) -> None: ...
    @overload
    def _accepts(self: Table[RowT, TenantT], row: RowT, /, *, tenant: TenantT) -> None: ...
    @overload
    def _accepts_by(self: Table[RowT, None], handle: object, row: RowT, /) -> None: ...
    @overload
    def _accepts_by(self: Table[RowT, TenantT], handle: TenantT, row: RowT, /) -> None: ...

class KeyedTable(Generic[KeyT, ValueT, TenantN]):
    @overload
    def _accepts(self: KeyedTable[KeyT, ValueT, None], key: KeyT, values: ValueT, /, *, tenant: Never) -> None: ...
    @overload
    def _accepts(self: KeyedTable[KeyT, ValueT, TenantT], key: KeyT, values: ValueT, /, *, tenant: TenantT) -> None: ...
    @overload
    def _accepts_by(self: KeyedTable[KeyT, ValueT, None], handle: object, key: KeyT, values: ValueT, /) -> None: ...
    @overload
    def _accepts_by(self: KeyedTable[KeyT, ValueT, TenantT], handle: TenantT, key: KeyT, values: ValueT, /) -> None: ...

class Client(Generic[HandleT]):
    def __enter__(self) -> Client[HandleT]: ...
    def __exit__(self, a: type[BaseException] | None, b: BaseException | None, c: TracebackType | None) -> None: ...
    # The overload that names a tenant comes first: pyright then words a wrong row as a wrong row (measured).
    @overload
    def write(self, table: _Writable[P], /, *args: P.args, **kwargs: P.kwargs) -> None: ...
    @overload
    def write(self, table: _WritableBy[HandleT, P], /, *args: P.args, **kwargs: P.kwargs) -> None: ...

R_co = TypeVar("R_co", covariant=True)

class _Opens(Protocol[P, R_co]):
    def _opens(self, *args: P.args, **kwargs: P.kwargs) -> R_co: ...

class Scope(Generic[TenantT]):
    def _opens(self, tenant: TenantT, /) -> Client[TenantT]: ...

class Confluence:
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> Table[RowT, TenantT]: ...
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: None) -> Table[RowT, None]: ...
    @overload
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> KeyedTable[KeyT, ValueT, TenantT]: ...
    @overload
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: None) -> KeyedTable[KeyT, ValueT, None]: ...
    def scope(self, tenant: type[TenantT], /) -> Scope[TenantT]: ...
    @overload
    def get_client(self) -> Client[None]: ...
    @overload
    def get_client(self, scope: _Opens[P, R_co], /, *args: P.args, **kwargs: P.kwargs) -> R_co: ...
