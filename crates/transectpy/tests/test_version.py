# Copyright 2026 Steven Cutting
"""The package imports, reports the workspace version and has the stub's names."""

import ast
import importlib.metadata
import tomllib
from pathlib import Path
from typing import assert_type, get_args

import transectpy
import transectpy._transectpy as native

ROOT = Path(__file__).resolve().parents[3]


def workspace_version() -> str:
    """The version Cargo.toml declares once for every crate."""
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version: str = manifest["workspace"]["package"]["version"]
    return version


def test_the_package_reports_the_workspace_version() -> None:
    """`transectpy.__version__` is the workspace version, read independently."""
    assert transectpy.__version__ == workspace_version()


def test_the_version_comes_from_the_native_module() -> None:
    """The package re-exports the Rust client's version, not a Python literal."""
    assert transectpy.__version__ is native.__version__


def test_the_stub_declares_the_runtime_type_of_the_version() -> None:
    """The stub types `__version__` as str, which stubtest skips; the module agrees."""
    assert_type(native.__version__, str)
    assert isinstance(native.__version__, str)


def test_the_distribution_metadata_agrees() -> None:
    """The installed distribution's metadata says the same version."""
    assert importlib.metadata.version("transectpy") == workspace_version()


def test_the_package_gives_on_every_name_of_the_native_module() -> None:
    """Both modules have the same public names, and no others."""
    assert sorted(transectpy.__all__) == sorted(native.__all__)
    assert all(getattr(transectpy, name) is getattr(native, name) for name in native.__all__)
    for module in (transectpy, native):
        public = {name for name in dir(module) if not name.startswith("_")}
        assert public == set(module.__all__) - {"__version__"}


def test_the_literal_aliases_are_the_stubs() -> None:
    """Stubtest cannot compare these names with the stub, so this does."""
    stub = ast.parse(Path(native.__file__).with_name("_transectpy.pyi").read_text(encoding="utf-8"))
    declared = {
        ast.unparse(alias.target): ast.literal_eval(alias.value.slice)
        for alias in stub.body
        if isinstance(alias, ast.AnnAssign) and isinstance(alias.value, ast.Subscript)
    }
    assert sorted(declared) == [
        "Attribution",
        "FailureKind",
        "LogPhase",
        "PushStatus",
        "WriteOutcome",
        "WriterStatus",
    ]
    assert declared == {name: get_args(getattr(native, name)) for name in declared}
