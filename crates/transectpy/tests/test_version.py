# Copyright 2026 Steven Cutting
"""The package imports and reports the workspace version and the declared public surface."""

import importlib.metadata
import tomllib
from pathlib import Path
from typing import assert_type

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


def test_package_exports_the_native_public_api() -> None:
    """The package and extension expose the same objects as the canonical stub."""
    assert transectpy.__all__ == native.__all__
    for module in (native, transectpy):
        public = {name for name in dir(module) if not name.startswith("_")}
        assert public | {"__version__"} == set(transectpy.__all__)
    assert all(getattr(native, name) is getattr(transectpy, name) for name in native.__all__)
