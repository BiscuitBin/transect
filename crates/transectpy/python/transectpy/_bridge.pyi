# Copyright 2026 Steven Cutting
# The private handles that the native module makes for this package.

from os import PathLike
from typing import TypeAlias, final

from ._settings import Config

__all__ = [
    "Client",
    "ClientClosedError",
    "Confluence",
    "DeclarationError",
    "EstablishError",
    "HostLog",
    "Run",
    "Table",
    "after_fork_in_child",
    "before_exit",
    "check_config",
]

_Column: TypeAlias = tuple[str, str, bool]
_Record: TypeAlias = tuple[str, dict[str, object]]

class DeclarationError(Exception): ...
class EstablishError(Exception): ...
class ClientClosedError(RuntimeError): ...

@final
class Confluence:
    def __new__(cls, config: Config) -> Confluence: ...
    def declare(
        self,
        table: tuple[
            tuple[str, str],
            list[_Column] | None,
            list[_Column],
            list[str] | None,
            tuple[str, str | None] | None,
        ],
    ) -> Table: ...
    def get_client(self, tenant: object) -> Client: ...
    def establish_fake(self) -> Run: ...
    def establish_production(
        self,
        place: tuple[str | PathLike[str], str],
        producer: tuple[str, tuple[bool, str | None], str | None, bool, str | None],
        final_push: bool,
    ) -> Run: ...
    def diagnostics(self) -> dict[str, object]: ...
    def host_log(self) -> HostLog: ...

@final
class Table: ...

@final
class Client:
    def write(
        self, table: Table | None, parts: tuple[object, ...], tenant: object
    ) -> tuple[str, tuple[str, int] | None]: ...
    def close(self) -> None: ...

@final
class Run:
    id: str
    def end(self) -> None: ...
    def writes(self) -> list[dict[str, object]]: ...

@final
class HostLog:
    def take(self) -> list[_Record]: ...
    def wait(self) -> list[_Record]: ...
    def wake(self) -> None: ...

def check_config(config: Config) -> None: ...
def after_fork_in_child() -> None: ...
def before_exit() -> None: ...
