from __future__ import annotations

import pytest

from tests.unit.src.sqlbuild.compiler.planner.main.identity._test_types import (
    CursorRoleIdentityTestCase,
    LayoutBlockIdentityTestCase,
    VersionIdentityConfigTestCase,
)
from tests.unit.src.sqlbuild.compiler.planner.main.identity.helpers import (
    build_dialect_version_identity_config,
    build_version_identity_config,
)


@pytest.mark.parametrize(
    "test_case",
    [
        VersionIdentityConfigTestCase(
            description="cursor inputs participate in model version identity",
            config_key="cursor_inputs",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="exclusive cursor end participates in model version identity",
            config_key="cursor_end",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="microbatch strategy participates in model version identity",
            config_key="microbatch_strategy",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="authored batch size participates in model version identity",
            config_key="batch_size",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="maximum start distance participates in model version identity",
            config_key="cursor_start_max_ahead",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="maximum start action participates in model version identity",
            config_key="cursor_start_max_action",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="future cursor distance participates in model version identity",
            config_key="cursor_future_max_distance",
            expected_in_identity=True,
        ),
        VersionIdentityConfigTestCase(
            description="future cursor action participates in model version identity",
            config_key="cursor_future_action",
            expected_in_identity=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_role_config_when_building_identity_then_field_participates(
    test_case: VersionIdentityConfigTestCase,
) -> None:
    identity: dict[str, object] = build_version_identity_config(
        {test_case.config_key: {"orders": "event_time"}}
    )

    assert (test_case.config_key in identity) is test_case.expected_in_identity


@pytest.mark.parametrize(
    "test_case",
    [
        CursorRoleIdentityTestCase(
            description="removed split field is not an alias for cursor inputs",
            original_config={"cursor_inputs": {"orders": "event_time"}},
            changed_config={"cursor_filter_inputs": {"orders": "event_time"}},
            expected_equal=False,
        ),
        CursorRoleIdentityTestCase(
            description="explicit watermark role change updates semantic identity",
            original_config={
                "cursor_inputs": {"orders": {"column": "event_time", "roles": ["filter"]}}
            },
            changed_config={
                "cursor_inputs": {
                    "orders": {
                        "column": "event_time",
                        "roles": ["filter", "watermark"],
                    }
                },
            },
            expected_equal=False,
        ),
        CursorRoleIdentityTestCase(
            description="authored effective batch differs from fixed batch identity",
            original_config={"batch_size": "effective"},
            changed_config={"batch_size": "1d"},
            expected_equal=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_role_migration_when_building_identity_then_compares_semantics(
    test_case: CursorRoleIdentityTestCase,
) -> None:
    original: dict[str, object] = build_version_identity_config(test_case.original_config)
    changed: dict[str, object] = build_version_identity_config(test_case.changed_config)

    assert (original == changed) is test_case.expected_equal


@pytest.mark.parametrize(
    "test_case",
    [
        LayoutBlockIdentityTestCase(
            description="the applied clickhouse block records its fields at the top level",
            config_values={
                "clickhouse": {"engine": "ReplacingMergeTree(version)", "order_by": ["order_id"]},
                "snowflake": {"cluster_by": ["order_id"]},
            },
            dialect="clickhouse",
            expected_layout_entries={
                "engine": "ReplacingMergeTree(version)",
                "order_by": ["order_id"],
            },
        ),
        LayoutBlockIdentityTestCase(
            description="another applied block stays nested under its name",
            config_values={
                "clickhouse": {"engine": "ReplacingMergeTree(version)", "order_by": ["order_id"]},
                "snowflake": {"cluster_by": ["order_id"]},
            },
            dialect="snowflake",
            expected_layout_entries={"snowflake": {"cluster_by": ["order_id"]}},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_layout_blocks_when_building_identity_then_records_only_the_applied_block(
    test_case: LayoutBlockIdentityTestCase,
) -> None:
    identity: dict[str, object] = build_dialect_version_identity_config(
        config_values=test_case.config_values, dialect=test_case.dialect
    )

    assert identity == test_case.expected_layout_entries


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
