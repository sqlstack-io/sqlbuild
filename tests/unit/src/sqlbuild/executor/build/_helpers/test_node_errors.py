from __future__ import annotations

from collections.abc import Callable
from typing import Any

import pytest

from sqlbuild.executor.build._helpers.node_errors import node_error_reason
from tests.unit.src.sqlbuild.executor.build._helpers._test_types import NodeErrorReasonTestCase


def _key_error_from(module: str) -> KeyError:
    """A `KeyError` whose innermost frame runs in `module`, at its line 2."""

    namespace: dict[str, Any] = {"__name__": module}
    exec(compile("def lookup():\n    return {}['orders']\n", module, "exec"), namespace)
    try:
        lookup: Callable[[], object] = namespace["lookup"]
        lookup()
    except KeyError as error:
        return error
    raise AssertionError("lookup did not raise")


@pytest.mark.parametrize(
    "test_case",
    [
        NodeErrorReasonTestCase(
            description="a bug in the dagnet engine says where it was raised",
            raising_module="dagnet.engine.classes.dag_engine",
            expected_reason="KeyError raised in SQLBuild's own code at dagnet.engine.classes.dag_engine:2",
        ),
        NodeErrorReasonTestCase(
            description="a bug in SQLBuild's executor says where it was raised",
            raising_module="sqlbuild.executor.build.classes.build_scheduler",
            expected_reason=(
                "KeyError raised in SQLBuild's own code at "
                "sqlbuild.executor.build.classes.build_scheduler:2"
            ),
        ),
        NodeErrorReasonTestCase(
            description="a KeyError in a user's module names only its type",
            raising_module="dagnetwork_orders.nodes",
            expected_reason="KeyError",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_error_when_reading_its_reason_then_only_own_code_names_its_place(
    test_case: NodeErrorReasonTestCase,
) -> None:
    assert node_error_reason(_key_error_from(test_case.raising_module)) == test_case.expected_reason
