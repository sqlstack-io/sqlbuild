"""An exception keeps its own failure code only when it names one; otherwise the node gets N001."""

from __future__ import annotations

import pytest

from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from tests.unit.src.sqlbuild.executor.scheduling.main._test_types import NodeErrorCodeTestCase


class _CodedError(RuntimeError):
    def __init__(self, code: object) -> None:
        super().__init__("warehouse refused the write")
        self.code: object = code


@pytest.mark.parametrize(
    "test_case",
    [
        NodeErrorCodeTestCase("an error naming its code keeps it", "X000", "X000"),
        NodeErrorCodeTestCase("a numeric code is kept as text", 404, "404"),
        NodeErrorCodeTestCase("a blank code falls back", "", "N001"),
        NodeErrorCodeTestCase("a whitespace code falls back", "  ", "N001"),
        NodeErrorCodeTestCase("a None code falls back", None, "N001"),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exception_code_when_classifying_a_node_error_then_it_is_recorded_or_falls_back(
    test_case: NodeErrorCodeTestCase,
) -> None:
    assert node_error_code(_CodedError(test_case.code)) == test_case.expected_code
