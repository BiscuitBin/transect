# Variant D: the write is a method of the table, so its row type is already fixed when the dict is checked.
#   request_log.write(client, {...})   in place of   client.write(request_log, {...})
from collections.abc import Mapping
from types import TracebackType
from typing import Generic, TypeVar, overload

RowT = TypeVar("RowT", bound=Mapping[str, object])
KeyT = TypeVar("KeyT", bound=Mapping[str, object])
ValueT = TypeVar("ValueT", bound=Mapping[str, object])
TenantT = TypeVar("TenantT", bound=Mapping[str, object] | None)

class Client:
    def __enter__(self) -> Client: ...
    def __exit__(self, a: type[BaseException] | None, b: BaseException | None, c: TracebackType | None) -> None: ...

class Table(Generic[RowT, TenantT]):
    def write(self, client: Client, row: RowT, /, *, tenant: TenantT | None = None) -> None: ...

class KeyedTable(Generic[KeyT, ValueT, TenantT]):
    def write(self, client: Client, key: KeyT, values: ValueT, /, *, tenant: TenantT | None = None) -> None: ...

class Confluence:
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> Table[RowT, TenantT]: ...
    @overload
    def time_series(self, row: type[RowT], /, *, namespace: str, name: str, tenant: None) -> Table[RowT, None]: ...
    @overload
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: type[TenantT]) -> KeyedTable[KeyT, ValueT, TenantT]: ...
    @overload
    def keyed_state(self, key: type[KeyT], values: type[ValueT], /, *, namespace: str, name: str, tenant: None) -> KeyedTable[KeyT, ValueT, None]: ...
    def get_client(self, *, tenant: Mapping[str, object] | None = None) -> Client: ...
