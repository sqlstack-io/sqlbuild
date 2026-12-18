import pytest

from scripts.native_stub._helpers.function_ratchet import function_ratchet_errors
from tests.unit.scripts.native_stub._helpers._test_types import FunctionRatchetTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        FunctionRatchetTestCase(
            description="exported count equals the ratchet",
            exported=12,
            ratchet=12,
            expected_errors=(),
        ),
        FunctionRatchetTestCase(
            description="a new binding raises the count above the ratchet",
            exported=13,
            ratchet=12,
            expected_errors=(
                "sqlbuild._native exports 13 functions (python-boundary.toml native_functions: "
                "12). Reach the behaviour through an existing entry point, or raise "
                "native_functions with a stated reason.",
            ),
        ),
        FunctionRatchetTestCase(
            description="deleted bindings require lowering the ratchet",
            exported=9,
            ratchet=12,
            expected_errors=(
                "sqlbuild._native exports 9 functions; "
                "set native_functions = 9 in python-boundary.toml.",
            ),
        ),
        FunctionRatchetTestCase(
            description="a missing ratchet is refused",
            exported=12,
            ratchet=None,
            expected_errors=(
                "python-boundary.toml must set native_functions to a non-negative integer.",
            ),
        ),
        FunctionRatchetTestCase(
            description="a boolean ratchet is refused",
            exported=1,
            ratchet=True,
            expected_errors=(
                "python-boundary.toml must set native_functions to a non-negative integer.",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_exported_function_count_when_checking_ratchet_then_reports_differences(
    test_case: FunctionRatchetTestCase,
) -> None:
    errors: tuple[str, ...] = function_ratchet_errors(
        exported=test_case.exported, ratchet=test_case.ratchet
    )

    assert errors == test_case.expected_errors
