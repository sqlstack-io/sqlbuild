"""A stored relation name is written bare only when an unquoted name stores as it."""

import pytest

from sqlbuild.adapters.snowflake._helpers.show_metadata import written_name_part
from tests.unit.src.sqlbuild.adapters.snowflake.inspection._test_types import (
    WrittenNamePartTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        WrittenNamePartTestCase(
            description="snowflake upper case is an unquoted name",
            dialect="snowflake",
            stored="ORDERS",
            expected_written="orders",
        ),
        WrittenNamePartTestCase(
            description="snowflake lower case was quoted",
            dialect="snowflake",
            stored="orders",
            expected_written='"orders"',
        ),
        WrittenNamePartTestCase(
            description="snowflake mixed case was quoted",
            dialect="snowflake",
            stored="Orders",
            expected_written='"Orders"',
        ),
        WrittenNamePartTestCase(
            description="snowflake upper case with a space was quoted",
            dialect="snowflake",
            stored="LARGE ORDERS",
            expected_written='"LARGE ORDERS"',
        ),
        WrittenNamePartTestCase(
            description="postgres lower case is an unquoted name",
            dialect="postgres",
            stored="orders",
            expected_written="orders",
        ),
        WrittenNamePartTestCase(
            description="postgres upper case was quoted",
            dialect="postgres",
            stored="ORDERS",
            expected_written='"ORDERS"',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_stored_name_when_writing_it_then_quotes_only_names_an_unquoted_name_misses(
    test_case: WrittenNamePartTestCase,
) -> None:
    assert (
        written_name_part(dialect=test_case.dialect, stored=test_case.stored)
        == test_case.expected_written
    )


if __name__ == "__main__":
    raise SystemExit(pytest.main([__file__, "-n", "auto", "--dist", "loadfile"]))
