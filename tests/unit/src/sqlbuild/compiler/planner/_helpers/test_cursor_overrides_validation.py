"""Tests for CursorOverrides CLI flag validation."""

from __future__ import annotations

import re

import pytest

from sqlbuild._native import CursorOverrides
from tests.unit.src.sqlbuild.compiler.planner._helpers._test_types import (
    CursorOverridesValidationTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        CursorOverridesValidationTestCase(
            description="valid ISO date for timestamp",
            start_ts="2024-01-01",
            end_ts="2024-02-01T12:00:00",
            expected_valid=True,
        ),
        CursorOverridesValidationTestCase(
            description="valid integer values",
            start_int="1000",
            end_int="2000",
            expected_valid=True,
        ),
        CursorOverridesValidationTestCase(
            description="all none passes",
            expected_valid=True,
        ),
        CursorOverridesValidationTestCase(
            description="a date end on the start date covers that day",
            start_ts="2026-01-02",
            end_ts="2026-01-02",
        ),
        CursorOverridesValidationTestCase(
            description="an untyped date end on the start's day covers that day",
            start="2026-01-02T00:00:00",
            end="2026-01-02",
        ),
        CursorOverridesValidationTestCase(
            description="an integer end equal to the start covers that value",
            start_int="5",
            end_int="5",
        ),
        CursorOverridesValidationTestCase(
            description="a time end one second after the start is a one-second window",
            start_ts="2026-01-02T00:00:00",
            end_ts="2026-01-02T00:00:01",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_valid_cursor_overrides_when_constructing_then_passes(
    test_case: CursorOverridesValidationTestCase,
) -> None:
    CursorOverrides(
        start_ts=test_case.start_ts,
        end_ts=test_case.end_ts,
        start_int=test_case.start_int,
        end_int=test_case.end_int,
        start=test_case.start,
        end=test_case.end,
    )

    assert test_case.expected_valid


@pytest.mark.parametrize(
    "test_case",
    [
        CursorOverridesValidationTestCase(
            description="invalid timestamp raises",
            start_ts="not-a-date",
            expected_valid=False,
            expected_error_fragment="not a valid ISO timestamp",
        ),
        CursorOverridesValidationTestCase(
            description="non-numeric integer raises",
            start_int="abc",
            expected_valid=False,
            expected_error_fragment="not a valid integer",
        ),
        CursorOverridesValidationTestCase(
            description="float integer raises",
            start_int="3.14",
            expected_valid=False,
            expected_error_fragment="not a whole number",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_cursor_overrides_when_constructing_then_raises(
    test_case: CursorOverridesValidationTestCase,
) -> None:
    with pytest.raises(ValueError, match=test_case.expected_error_fragment or ""):
        CursorOverrides(
            start_ts=test_case.start_ts,
            end_ts=test_case.end_ts,
            start_int=test_case.start_int,
            end_int=test_case.end_int,
        )


@pytest.mark.parametrize(
    "test_case",
    [
        CursorOverridesValidationTestCase(
            description="a time end equal to the start suggests the whole day",
            start_ts="2026-01-02T00:00:00",
            end_ts="2026-01-02T00:00:00",
            expected_valid=False,
            expected_error_fragment=(
                "equals the start, so nothing would build.*--end-cursor 2026-01-02"
            ),
        ),
        CursorOverridesValidationTestCase(
            description="a date end before the start is refused",
            start_ts="2026-01-02",
            end_ts="2026-01-01",
            expected_valid=False,
            expected_error_fragment="comes before the start cursor 2026-01-02",
        ),
        CursorOverridesValidationTestCase(
            description="a time end before a date start is refused",
            start_ts="2026-01-02",
            end_ts="2026-01-01T23:00:00",
            expected_valid=False,
            expected_error_fragment="comes before the start cursor",
        ),
        CursorOverridesValidationTestCase(
            description="an integer end below the start is refused",
            start_int="5",
            end_int="4",
            expected_valid=False,
            expected_error_fragment="the end cursor 4 comes before the start cursor 5",
        ),
        CursorOverridesValidationTestCase(
            description="untyped integers are compared as integers",
            start="10",
            end="9",
            expected_valid=False,
            expected_error_fragment="the end cursor 9 comes before the start cursor 10",
        ),
        CursorOverridesValidationTestCase(
            description="an untyped time end equal to the start is refused",
            start="2026-01-02T06:00:00",
            end="2026-01-02T06:00:00",
            expected_valid=False,
            expected_error_fragment="equals the start",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_window_that_builds_nothing_when_constructing_then_p001_is_raised(
    test_case: CursorOverridesValidationTestCase,
) -> None:
    with pytest.raises(ValueError) as raised:
        CursorOverrides(
            start_ts=test_case.start_ts,
            end_ts=test_case.end_ts,
            start_int=test_case.start_int,
            end_int=test_case.end_int,
            start=test_case.start,
            end=test_case.end,
        )

    shown: str = f"{raised.value} {getattr(raised.value, 'help', '')}"
    assert re.search(test_case.expected_error_fragment or "", shown, re.DOTALL), shown
    assert getattr(raised.value, "code", None) == "P001"
