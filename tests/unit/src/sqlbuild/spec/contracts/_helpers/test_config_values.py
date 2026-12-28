from __future__ import annotations

from datetime import datetime, timedelta, timezone

import pytest

from sqlbuild._native import (
    ConfigValueTypeError,
    get_config_bool,
    get_config_cursor_bound,
    get_config_int,
    get_config_str,
    get_config_string_tuple,
)
from tests.unit.src.sqlbuild.spec.contracts._helpers._test_types import (
    ConfigValueErrorTestCase,
    ConfigValueSuccessTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ConfigValueSuccessTestCase("absent string", get_config_str, {}, "cursor", None),
        ConfigValueSuccessTestCase(
            "present null string is absent", get_config_str, {"cursor": None}, "cursor", None
        ),
        ConfigValueSuccessTestCase("absent boolean", get_config_bool, {}, "enabled", None),
        ConfigValueSuccessTestCase(
            "absent string tuple", get_config_string_tuple, {}, "columns", None
        ),
        ConfigValueSuccessTestCase("absent integer", get_config_int, {}, "batch_concurrency", None),
        ConfigValueSuccessTestCase(
            "present empty string", get_config_str, {"cursor": ""}, "cursor", ""
        ),
        ConfigValueSuccessTestCase(
            "present string", get_config_str, {"cursor": "event_at"}, "cursor", "event_at"
        ),
        ConfigValueSuccessTestCase(
            "present false boolean", get_config_bool, {"enabled": False}, "enabled", False
        ),
        ConfigValueSuccessTestCase(
            "present string list",
            get_config_string_tuple,
            {"columns": ["id", "event_at"]},
            "columns",
            ("id", "event_at"),
        ),
        ConfigValueSuccessTestCase(
            "present integer",
            get_config_int,
            {"batch_concurrency": 2},
            "batch_concurrency",
            2,
        ),
        ConfigValueSuccessTestCase(
            "integer cursor bound normalization",
            get_config_cursor_bound,
            {"cursor_start": 30},
            "cursor_start",
            "30",
        ),
        ConfigValueSuccessTestCase(
            "timestamp text bound with an offset reads as its UTC instant",
            get_config_cursor_bound,
            {"cursor_start": "2026-12-24 03:00:00-05:00"},
            "cursor_start",
            "2026-12-24T08:00:00+00:00",
        ),
        ConfigValueSuccessTestCase(
            "datetime bound with an offset reads as its UTC instant",
            get_config_cursor_bound,
            {"cursor_end": datetime(2026, 12, 24, 12, tzinfo=timezone(timedelta(hours=5)))},
            "cursor_end",
            "2026-12-24T07:00:00+00:00",
        ),
        ConfigValueSuccessTestCase(
            "timestamp text bound with an offset reads as its UTC instant in the next year",
            get_config_cursor_bound,
            {"cursor_start": "2026-12-31 22:30:00.25-05:00"},
            "cursor_start",
            "2027-01-01T03:30:00.250000+00:00",
        ),
        ConfigValueSuccessTestCase(
            "timestamp text bound at UTC stays as written",
            get_config_cursor_bound,
            {"cursor_start": "2026-12-24 08:00:00+00:00"},
            "cursor_start",
            "2026-12-24 08:00:00+00:00",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_supported_config_when_extracting_then_returns_typed_value(
    test_case: ConfigValueSuccessTestCase,
) -> None:
    assert test_case.getter(values=test_case.values, key=test_case.key) == test_case.expected_value


@pytest.mark.parametrize(
    "test_case",
    [
        ConfigValueErrorTestCase("integer string", get_config_str, "cursor", "a string", 7),
        ConfigValueErrorTestCase(
            "string boolean", get_config_bool, "enabled", "a boolean", "false"
        ),
        ConfigValueErrorTestCase(
            "mixed string list",
            get_config_string_tuple,
            "columns",
            "a list or tuple of strings",
            ["id", 7],
        ),
        ConfigValueErrorTestCase(
            "boolean integer", get_config_int, "batch_concurrency", "an integer", True
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_wrong_typed_present_value_when_extracting_then_raises_structured_error(
    test_case: ConfigValueErrorTestCase,
) -> None:
    with pytest.raises(ConfigValueTypeError) as error_info:
        test_case.getter(values={test_case.key: test_case.value}, key=test_case.key)

    assert error_info.value.key == test_case.key
    assert error_info.value.expected == test_case.expected_type
    assert error_info.value.actual_type is type(test_case.value)
    assert str(error_info.value) == (
        f"config key '{test_case.key}' expected {test_case.expected_type}, "
        f"got {type(test_case.value).__name__}"
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
