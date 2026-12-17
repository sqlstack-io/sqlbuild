"""Native stub check command entrypoint."""

from __future__ import annotations

import importlib
import tomllib
import types
from pathlib import Path

from scripts.native_stub._helpers.declarations import stub_drift
from scripts.native_stub._helpers.function_ratchet import function_ratchet_errors
from scripts.native_stub.constants import NATIVE_MODULE, POLICY_FILE, RATCHET_KEY, STUB_PATH
from scripts.root_check.main.run_root_check import run_root_check


def run_native_stub_check(argv: list[str] | None = None) -> int:
    """Fail when the stub declares a runtime name the built native extension does not register,
    or when the extension's function count differs from the committed ratchet."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=_native_module_errors,
        messages=(
            f"{NATIVE_MODULE} does not match {STUB_PATH} or {POLICY_FILE}:",
            f"{STUB_PATH} declares only registered names, and {NATIVE_MODULE} exports the "
            f"{RATCHET_KEY} count in {POLICY_FILE}.",
        ),
    )


def _native_module_errors(root: Path) -> tuple[str, ...]:
    module: types.ModuleType = importlib.import_module(NATIVE_MODULE)
    stub_text: str = (root / STUB_PATH).read_text(encoding="utf-8")
    drift: tuple[str, ...] = tuple(
        f"{STUB_PATH} declares {name}, which {NATIVE_MODULE} does not register."
        for name in stub_drift(stub_text=stub_text, registered=frozenset(dir(module)))
    )
    exported: int = sum(
        isinstance(getattr(module, name), types.BuiltinFunctionType) for name in dir(module)
    )
    with (root / POLICY_FILE).open("rb") as handle:
        ratchet: object = tomllib.load(handle).get(RATCHET_KEY)
    return drift + function_ratchet_errors(exported=exported, ratchet=ratchet)
