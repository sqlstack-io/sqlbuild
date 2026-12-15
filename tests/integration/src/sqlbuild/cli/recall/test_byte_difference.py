"""Describing megabytes of recorded output gives lengths and a matching prefix, never the bytes."""

import pytest

from tests.integration.src.sqlbuild.cli.recall._test_types import ByteDifferenceTestCase
from tests.integration.src.sqlbuild.cli.recall.helpers import MEBIBYTE, byte_difference

OUTPUT: bytes = bytes(range(256)) * (3 * MEBIBYTE // 256)
CHANGED: bytes = OUTPUT[: 2 * MEBIBYTE + 5] + b"\x00" + OUTPUT[2 * MEBIBYTE + 6 :]


@pytest.mark.parametrize(
    "test_case",
    [
        ByteDifferenceTestCase(
            description="equal output that ends partway through a MiB",
            actual=OUTPUT + OUTPUT[:777],
            expected=OUTPUT + OUTPUT[:777],
            expected_difference="lengths 3146505 and 3146505; the first 3146505 bytes match",
        ),
        ByteDifferenceTestCase(
            description="one byte changed past the first two MiB",
            actual=CHANGED,
            expected=OUTPUT,
            expected_difference="lengths 3145728 and 3145728; the first 2097157 bytes match",
        ),
        ByteDifferenceTestCase(
            description="output truncated after two MiB",
            actual=OUTPUT[: 2 * MEBIBYTE],
            expected=OUTPUT,
            expected_difference="lengths 2097152 and 3145728; the first 2097152 bytes match",
        ),
        ByteDifferenceTestCase(
            description="a difference in the first byte",
            actual=b"\x01" + OUTPUT[1:],
            expected=OUTPUT,
            expected_difference="lengths 3145728 and 3145728; the first 0 bytes match",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_recorded_output_when_described_then_lengths_and_matching_prefix_are_named(
    test_case: ByteDifferenceTestCase,
) -> None:
    assert byte_difference(test_case.actual, test_case.expected) == test_case.expected_difference
