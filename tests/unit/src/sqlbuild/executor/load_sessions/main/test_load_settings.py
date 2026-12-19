from __future__ import annotations

import pytest

from sqlbuild._native import resolve_adapter
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.executor.load_sessions._helpers.load_settings import with_load_settings
from sqlbuild.executor.load_sessions.main.refuse_load_setting_clash import (
    refuse_load_setting_clash,
)
from tests.unit.src.sqlbuild.executor.load_sessions.main._test_types import (
    LoadSettingClashTestCase,
    LoadSettingsTestCase,
)

_LOAD_SETTINGS: dict[str, object] = {
    "mutations_sync": "2",
    "insert_null_as_default": "0",
    "input_format_null_as_default": "0",
    "session_timezone": "UTC",
    "date_time_input_format": "best_effort",
    "max_partitions_per_insert_block": "0",
    "cast_keep_nullable": "1",
    "join_use_nulls": "1",
    "wait_end_of_query": "1",
    "async_insert": "0",
}


@pytest.mark.parametrize(
    "test_case",
    [
        LoadSettingClashTestCase(
            description="a boolean async_insert on a named connection is refused",
            adapter_name="clickhouse",
            settings={"async_insert": True, "max_threads": 4},
            connection="loader",
            target="dev",
            expected_message=(
                "[connections.loader] settings set async_insert = 1, "
                "but SQLLoad loads with async_insert = 0"
            ),
            expected_code="A723",
        ),
        LoadSettingClashTestCase(
            description="every clash on an inline connection is named, in order",
            adapter_name="clickhouse",
            settings={"wait_end_of_query": 0, "session_timezone": "Europe/Berlin"},
            connection=None,
            target="dev",
            expected_message=(
                "the connection settings of target 'dev' set session_timezone = Europe/Berlin, "
                "but SQLLoad loads with session_timezone = UTC; wait_end_of_query = 0, "
                "but SQLLoad loads with wait_end_of_query = 1"
            ),
            expected_code="A723",
        ),
        LoadSettingClashTestCase(
            description="a project without named targets names its connection settings",
            adapter_name="clickhouse",
            settings={"input_format_null_as_default": 1},
            connection=None,
            target=None,
            expected_message=(
                "the project's connection settings set input_format_null_as_default = 1, "
                "but SQLLoad loads with input_format_null_as_default = 0"
            ),
            expected_code="A723",
        ),
        LoadSettingClashTestCase(
            description="SQLLoad's own values in another case pass",
            adapter_name="clickhouse",
            settings={"session_timezone": " utc ", "wait_end_of_query": True, "max_threads": 4},
            connection="loader",
            target="dev",
            expected_message=None,
            expected_code=None,
        ),
        LoadSettingClashTestCase(
            description="another warehouse's settings are not ClickHouse's",
            adapter_name="postgres",
            settings={"async_insert": 1},
            connection="loader",
            target="dev",
            expected_message=None,
            expected_code=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_load_connection_settings_when_checked_then_only_clashes_with_sqlload_are_refused(
    test_case: LoadSettingClashTestCase,
) -> None:
    message: str | None = None
    code: str | None = None
    try:
        refuse_load_setting_clash(
            adapter=resolve_adapter(adapter_name=test_case.adapter_name),
            config={"settings": test_case.settings},
            connection=test_case.connection,
            target=test_case.target,
        )
    except AdapterUserError as error:
        message, code = error.message, error.code

    assert message == test_case.expected_message
    assert code == test_case.expected_code


@pytest.mark.parametrize(
    "test_case",
    [
        LoadSettingsTestCase(
            description="a ClickHouse load keeps its own settings under SQLLoad's",
            adapter_name="clickhouse",
            settings={"max_threads": 4, "async_insert": 1},
            expected_settings={"max_threads": 4, **_LOAD_SETTINGS},
        ),
        LoadSettingsTestCase(
            description="another warehouse's load is unchanged",
            adapter_name="postgres",
            settings={"application_name": "loads"},
            expected_settings={"application_name": "loads"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_config_when_adding_load_settings_then_sqlloads_win_on_clickhouse(
    test_case: LoadSettingsTestCase,
) -> None:
    config: dict[str, object] = with_load_settings(
        adapter=resolve_adapter(adapter_name=test_case.adapter_name),
        config={"host": "warehouse", "settings": test_case.settings},
    )

    assert config == {"host": "warehouse", "settings": test_case.expected_settings}
