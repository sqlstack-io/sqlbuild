"""Describing megabytes of recorded output gives lengths, a matching prefix, and only the bytes
around the first difference."""

import pytest

from tests.integration.src.sqlbuild.cli.recall._test_types import ByteDifferenceTestCase
from tests.integration.src.sqlbuild.cli.recall.helpers import MEBIBYTE, byte_difference

OUTPUT: bytes = bytes(range(256)) * (3 * MEBIBYTE // 256)
CHANGED_AT: int = 2 * MEBIBYTE + 5
CHANGED: bytes = OUTPUT[:CHANGED_AT] + b"\x00" + OUTPUT[CHANGED_AT + 1 :]


@pytest.mark.parametrize(
    "test_case",
    [
        ByteDifferenceTestCase(
            description="equal output that ends partway through a MiB",
            actual=OUTPUT + OUTPUT[:777],
            expected=OUTPUT + OUTPUT[:777],
            expected_difference="lengths 3146505 and 3146505; the first 3146505 bytes match",
            expected_actual_context=OUTPUT[697:777],
            expected_expected_context=OUTPUT[697:777],
        ),
        ByteDifferenceTestCase(
            description="one byte changed past the first two MiB",
            actual=CHANGED,
            expected=OUTPUT,
            expected_difference="lengths 3145728 and 3145728; the first 2097157 bytes match",
            expected_actual_context=OUTPUT[CHANGED_AT - 80 : CHANGED_AT]
            + b"\x00"
            + OUTPUT[CHANGED_AT + 1 : CHANGED_AT + 80],
            expected_expected_context=OUTPUT[CHANGED_AT - 80 : CHANGED_AT + 80],
        ),
        ByteDifferenceTestCase(
            description="output truncated after two MiB",
            actual=OUTPUT[: 2 * MEBIBYTE],
            expected=OUTPUT,
            expected_difference="lengths 2097152 and 3145728; the first 2097152 bytes match",
            expected_actual_context=OUTPUT[2 * MEBIBYTE - 80 : 2 * MEBIBYTE],
            expected_expected_context=OUTPUT[2 * MEBIBYTE - 80 : 2 * MEBIBYTE + 80],
        ),
        ByteDifferenceTestCase(
            description="a difference in the first byte",
            actual=b"\x01" + OUTPUT[1:],
            expected=OUTPUT,
            expected_difference="lengths 3145728 and 3145728; the first 0 bytes match",
            expected_actual_context=b"\x01" + OUTPUT[1:80],
            expected_expected_context=OUTPUT[:80],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_recorded_output_when_described_then_lengths_prefix_and_context_are_named(
    test_case: ByteDifferenceTestCase,
) -> None:
    assert byte_difference(test_case.actual, test_case.expected).splitlines() == [
        test_case.expected_difference,
        f"actual:   {test_case.expected_actual_context!r}",
        f"expected: {test_case.expected_expected_context!r}",
    ]
