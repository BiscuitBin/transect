# Copyright 2026 Steven Cutting
"""Canonical Python API of the Transect extension."""

from collections.abc import Mapping
from contextlib import AbstractContextManager
from dataclasses import dataclass
from types import TracebackType
from typing import Generic, Self, TypeVar, overload

from ._api import _Declaration
from ._bridge import _CoreClient
from ._fake import Capture as _Capture
from ._schema import Json as Json
from ._settings import (
    Component as Component,
)
from ._settings import (
    Config as Config,
)
from ._settings import (
    Producer as Producer,
)
from ._settings import (
    Production as Production,
)
from ._types import Diagnostics as Diagnostics
from ._types import RecordedWrite as RecordedWrite

__all__ = [
    "Client",
    "ClientClosedError",
    "Component",
    "Config",
    "Confluence",
    "DeclarationError",
    "Diagnostics",
    "Fake",
    "Json",
    "KeyedTable",
    "Producer",
    "Production",
    "RecordedWrite",
    "Run",
    "Table",
    "__version__",
]

__version__: str
_Row = TypeVar("_Row")
_Key = TypeVar("_Key")
_Values = TypeVar("_Values")

class DeclarationError(ValueError): ...
class ClientClosedError(RuntimeError): ...

class Table(Generic[_Row]):
    """Append-only table returned by a time series declaration."""

    def __init__(self, _decl: _Declaration) -> None: ...

class KeyedTable(Generic[_Key, _Values]):
    """A state table with distinct key and value dictionaries."""

    def __init__(self, _decl: _Declaration) -> None: ...

class Fake:
    @property
    def records(self) -> list[RecordedWrite]: ...

@dataclass(frozen=True, slots=True)
class Run:
    id: str

class Client:
    """Use this handle on its opening thread or task."""

    def __init__(self, handle: _CoreClient, capture: _Capture) -> None: ...
    def __enter__(self) -> Self: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_value: BaseException | None,
        traceback: TracebackType | None,
    ) -> None: ...
    @overload
    def write(
        self, table: Table[_Row], row: _Row, /, *, tenant: Mapping[str, object] | None = ...
    ) -> None: ...
    @overload
    def write(
        self,
        table: KeyedTable[_Key, _Values],
        key: _Key,
        values: _Values,
        /,
        *,
        tenant: Mapping[str, object] | None = ...,
    ) -> None: ...

class Confluence:
    def __init__(self, config: Config | None = None) -> None: ...
    def time_series(
        self,
        row: type[_Row],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[object] | None,
        component: Component | None = None,
    ) -> Table[_Row]: ...
    def keyed_state(
        self,
        key: type[_Key],
        values: type[_Values],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[object] | None,
        component: Component | None = None,
    ) -> KeyedTable[_Key, _Values]: ...
    def establish(self, reporter: Production | Fake) -> AbstractContextManager[Run]: ...
    def get_client(self, tenant: Mapping[str, object] | None = None) -> Client: ...
    def diagnostics(self) -> Diagnostics: ...
