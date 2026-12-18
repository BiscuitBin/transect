# Variant G4: as G2, but write keeps ONE signature (no overload), so a checker's message still names
# the wrong key. A handle with no tenant may write to any table; a tenant on the write stays optional.
# Variant G2 text follows: C's write, a typed handle, and the handle opened through a declared scope that carries
# the call's signature, as a table carries the write's:
#   org_project = confluence.scope(OrgProject);  confluence.get_client(org_project, {...})
from collections.abc import Mapping
from types import TracebackType
from typing import Any, Generic, ParamSpec, Protocol, TypeVar, overload

RowT = TypeVar("RowT", bound=Mapping[str, object])
KeyT = TypeVar("KeyT", bound=Mapping[str, object])
ValueT = TypeVar("ValueT", bound=Mapping[str, object])
TenantT = TypeVar("TenantT", bound=Mapping[str, object])
HandleT = TypeVar("HandleT", bound=Mapping[str, object] | None, covariant=True)
H_contra = TypeVar("H_contra", contravariant=True)
P = ParamSpec("P")

class _WritableBy(Protocol[H_contra, P]):
    """A table as a write through a handle whose tenant is H sees it."""
    def _accepts_by(self, handle: H_contra, /, *args: P.args, **kwargs: P.kwargs) -> None: ...

class Table(Generic[RowT, TenantT]):
    def _accepts_by(self, handle: TenantT | None, row: RowT, /, *, tenant: TenantT | None = None) -> None: ...

class FreeTable(Generic[RowT]):
    def _accepts_by(self, handle: object, row: RowT, /) -> None: ...

class KeyedTable(Generic[KeyT, ValueT, TenantT]):
    def _accepts_by(self, handle: TenantT | None, key: KeyT, values: ValueT, /, *, tenant: TenantT | None = None) -> None: ...

class Client(Generic[HandleT]):
    def __enter__(self) -> Client[HandleT]: ...
    def __exit__(self, a: type[BaseException] | None, b: BaseException | None, c: TracebackType | None) -> None: ...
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
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: None) -> FreeTable[RowT]: ...
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> KeyedTable[KeyT, ValueT, TenantT]: ...
    def scope(self, tenant: type[TenantT], /) -> Scope[TenantT]: ...
    @overload
    def get_client(self) -> Client[None]: ...
    @overload
    def get_client(self, scope: _Opens[P, R_co], /, *args: P.args, **kwargs: P.kwargs) -> R_co: ...
