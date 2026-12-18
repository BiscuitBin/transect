# Variant E: as D, and the handle's tenant is typed too. A handle Client[H] may write to a table
# whose levels H supplies; a tenant-free table takes any handle.
from collections.abc import Mapping
from types import TracebackType
from typing import Any, Generic, TypeVar, overload

RowT = TypeVar("RowT", bound=Mapping[str, object])
KeyT = TypeVar("KeyT", bound=Mapping[str, object])
ValueT = TypeVar("ValueT", bound=Mapping[str, object])
TenantT = TypeVar("TenantT", bound=Mapping[str, object])
HandleT = TypeVar("HandleT", bound=Mapping[str, object] | None, covariant=True)

class Client(Generic[HandleT]):
    def __enter__(self) -> Client[HandleT]: ...
    def __exit__(self, a: type[BaseException] | None, b: BaseException | None, c: TracebackType | None) -> None: ...

class Table(Generic[RowT, TenantT]):
    @overload
    def write(self, client: Client[TenantT], row: RowT, /) -> None: ...
    @overload
    def write(self, client: Client[Any], row: RowT, /, *, tenant: TenantT) -> None: ...

class FreeTable(Generic[RowT]):
    def write(self, client: Client[Any], row: RowT, /) -> None: ...

class KeyedTable(Generic[KeyT, ValueT, TenantT]):
    @overload
    def write(self, client: Client[TenantT], key: KeyT, values: ValueT, /) -> None: ...
    @overload
    def write(self, client: Client[Any], key: KeyT, values: ValueT, /, *, tenant: TenantT) -> None: ...

class Confluence:
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> Table[RowT, TenantT]: ...
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: None) -> FreeTable[RowT]: ...
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> KeyedTable[KeyT, ValueT, TenantT]: ...
    @overload
    def get_client(self) -> Client[None]: ...
    @overload
    def get_client(self, *, tenant: TenantT) -> Client[TenantT]: ...
