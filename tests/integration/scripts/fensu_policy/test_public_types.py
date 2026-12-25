"""Exercise the public signature types rule, stubs included, through the real Fensu CLI."""

import subprocess
from pathlib import Path

import pytest

from tests.integration.scripts.fensu_policy._test_types import PublicTypesTestCase
from tests.integration.scripts.fensu_policy.helpers import check_python, write_public_types_project

_ORDERS_SOURCE: str = "__all__ = ('order',)\n\ndef order(line):\n    return line\n"
_ORDERS_STUB: str = (
    "from dagnet.models import OrderDefinition\n"
    "from shop._helpers.lines import LineSpec\n\n"
    "__all__ = ('order',)\n\n"
    "def order(line: LineSpec) -> OrderDefinition | None: ...\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        PublicTypesTestCase(
            description="a stub naming types no public module exports",
            files={"orders.py": _ORDERS_SOURCE, "orders.pyi": _ORDERS_STUB},
            expected_faults=(
                "shop.orders.order names LineSpec",
                "shop.orders.order names OrderDefinition",
            ),
        ),
        PublicTypesTestCase(
            description="a stub whose types another public module exports",
            files={
                "orders.py": _ORDERS_SOURCE,
                "orders.pyi": _ORDERS_STUB,
                "_helpers/__init__.py": "",
                "_helpers/lines.py": "from shop._native import LineSpec\n",
                "catalog.py": (
                    "from dagnet.models import OrderDefinition as OrderDefinition\n"
                    "from shop._native import LineSpec as LineSpec\n\n"
                    "__all__ = ('LineSpec', 'OrderDefinition')\n"
                ),
            },
            expected_faults=(),
        ),
        PublicTypesTestCase(
            description="a stub without the source's __all__",
            files={
                "orders.py": _ORDERS_SOURCE,
                "orders.pyi": "def order(line: str) -> str: ...\n",
            },
            expected_faults=("shop.orders lists different names in __all__",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_public_stubs_when_checking_then_only_unexported_signature_types_fault(
    tmp_path: Path, test_case: PublicTypesTestCase
) -> None:
    write_public_types_project(root=tmp_path, files=test_case.files)

    result: subprocess.CompletedProcess[str] = check_python(root=tmp_path)

    assert result.returncode == int(bool(test_case.expected_faults)), result.stdout + result.stderr
    assert result.stdout.count("XSB086") == len(test_case.expected_faults), result.stdout
    assert all(fault in result.stdout for fault in test_case.expected_faults), result.stdout


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
