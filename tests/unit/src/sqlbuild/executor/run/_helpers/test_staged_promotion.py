"""Tests for staged-relation promotion shared by full refresh and model migrations."""

from __future__ import annotations

import contextlib

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.run._helpers.materializations.full_refresh import (
    promote_full_refresh_rebuild,
    resolve_full_refresh_relations,
)
from sqlbuild.executor.run.main.promote_staged_relation import promote_staged_relation
from sqlbuild.executor.run.models import FullRefreshRelations
from tests.unit.src.sqlbuild.executor.run._helpers._test_types import (
    FullRefreshInterruptionTestCase,
    FullRefreshPromotionTestCase,
    RefusedSwapTestCase,
    StagedPromotionTestCase,
)
from tests.unit.src.sqlbuild.executor.run._helpers.helpers import (
    InterruptibleSwapAdapter,
    PromotionStoppedError,
    RecordingConnection,
    SwapRefusedError,
    SwapRefusingAdapter,
    build_recording_adapter,
)


@pytest.mark.parametrize(
    "test_case",
    [
        StagedPromotionTestCase(
            description="missing target is promoted by renaming the stage",
            adapter_name="duckdb",
            target_exists=False,
            expected_statements=("ALTER TABLE main.orders_stage RENAME TO orders",),
        ),
        StagedPromotionTestCase(
            description=(
                "rename adapters read the live target's access, then move it aside before "
                "renaming the stage"
            ),
            adapter_name="postgres",
            target_exists=True,
            expected_statements=(
                "SELECT pg_get_userbyid(relation.relowner), current_user FROM pg_class AS relation "
                "JOIN pg_namespace AS namespace ON namespace.oid = relation.relnamespace "
                "WHERE relation.relkind IN ('r', 'p') AND namespace.nspname = 'main' "
                "AND relation.relname = 'orders'",
                "ALTER TABLE main.orders RENAME TO orders_previous",
                "ALTER TABLE main.orders_stage RENAME TO orders",
            ),
        ),
        StagedPromotionTestCase(
            description=(
                "snowflake reads the live target's grants, swaps, then keeps the displaced "
                "target under the displaced name"
            ),
            adapter_name="snowflake",
            target_exists=True,
            expected_statements=(
                "SHOW GRANTS ON TABLE main.orders",
                "ALTER TABLE main.orders SWAP WITH main.orders_stage",
                "ALTER TABLE main.orders_stage RENAME TO main.orders_previous",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_staged_relation_when_promoting_then_nothing_is_dropped(
    test_case: StagedPromotionTestCase,
) -> None:
    """Promotion never drops the live target or the stage."""

    adapter: BaseAdapter = build_recording_adapter(test_case.adapter_name)
    connection: RecordingConnection = RecordingConnection()

    promote_staged_relation(
        adapter=adapter,
        connection=connection,
        target=(None, "main", "orders"),
        target_qualified="main.orders",
        staged_qualified="main.orders_stage",
        displaced_qualified="main.orders_previous",
        target_exists=test_case.target_exists,
        statement_recorder=StatementRecorder(),
    )

    assert tuple(connection.executed) == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        FullRefreshPromotionTestCase(
            description="first full refresh renames the rebuild into place",
            adapter_name="duckdb",
            target_exists=False,
            expected_statements=("ALTER TABLE main.__sqb_rebuild__orders RENAME TO orders",),
        ),
        FullRefreshPromotionTestCase(
            description="duckdb drops the previous copy, checks the live type, then renames twice",
            adapter_name="duckdb",
            target_exists=True,
            expected_statements=(
                "DROP TABLE IF EXISTS main.__sqb_prev__orders",
                "SELECT table_name, table_schema, table_type FROM information_schema.tables "
                "WHERE 1=1 AND table_schema IN ('main') AND table_name IN ('orders') "
                "AND table_catalog = current_database()",
                "ALTER TABLE main.orders RENAME TO __sqb_prev__orders",
                "ALTER TABLE main.__sqb_rebuild__orders RENAME TO orders",
            ),
        ),
        FullRefreshPromotionTestCase(
            description=(
                "snowflake reads the live grants, drops the previous copy, names the rebuild "
                "prev, then swaps"
            ),
            adapter_name="snowflake",
            target_exists=True,
            expected_statements=(
                "SHOW GRANTS ON TABLE main.orders",
                "DROP TABLE IF EXISTS main.__sqb_prev__orders",
                "DROP VIEW IF EXISTS main.__sqb_prev__orders",
                "ALTER TABLE main.__sqb_rebuild__orders RENAME TO main.__sqb_prev__orders",
                "ALTER TABLE main.orders SWAP WITH main.__sqb_prev__orders",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_full_refresh_rebuild_when_promoting_then_statements_are_unchanged(
    test_case: FullRefreshPromotionTestCase,
) -> None:
    """Full refresh keeps its drop-previous-then-promote sequence."""

    adapter: BaseAdapter = build_recording_adapter(test_case.adapter_name)
    connection: RecordingConnection = RecordingConnection()
    relations: FullRefreshRelations = resolve_full_refresh_relations(
        adapter=adapter, database=None, schema="main", target_name="orders"
    )

    promote_full_refresh_rebuild(
        adapter=adapter,
        connection=connection,
        relations=relations,
        target_exists=test_case.target_exists,
        statement_recorder=StatementRecorder(),
    )

    assert tuple(connection.executed) == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        FullRefreshInterruptionTestCase(
            description="stopped before dropping the previous copy",
            stop_at=0,
            expected_live="old",
            expected_previous="older",
        ),
        FullRefreshInterruptionTestCase(
            description="stopped after dropping the previous copy",
            stop_at=1,
            expected_live="old",
            expected_previous="",
        ),
        FullRefreshInterruptionTestCase(
            description="stopped after naming the rebuild prev, which the next promotion drops",
            stop_at=2,
            expected_live="old",
            expected_previous="new",
        ),
        FullRefreshInterruptionTestCase(
            description="completed", stop_at=3, expected_live="new", expected_previous="old"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_swap_promotion_stopped_at_any_step_when_the_next_full_refresh_drops_its_leftover_rebuild_then_no_published_generation_is_lost(
    test_case: FullRefreshInterruptionTestCase,
) -> None:
    """The live generation stays live, and once swapped out it is kept as prev, never as rebuild."""

    adapter: InterruptibleSwapAdapter = InterruptibleSwapAdapter(
        generations={
            "main.orders": "old",
            "main.__sqb_rebuild__orders": "new",
            "main.__sqb_prev__orders": "older",
        },
        stop_at=test_case.stop_at,
    )
    relations: FullRefreshRelations = resolve_full_refresh_relations(
        adapter=adapter, database=None, schema="main", target_name="orders"
    )

    with contextlib.suppress(PromotionStoppedError):
        promote_full_refresh_rebuild(
            adapter=adapter,
            connection=RecordingConnection(),
            relations=relations,
            target_exists=True,
            statement_recorder=StatementRecorder(),
        )
    adapter.generations.pop(relations.rebuild_qualified, None)

    assert (
        adapter.generations[relations.target_qualified],
        adapter.generations.get(relations.previous_qualified, ""),
    ) == (test_case.expected_live, test_case.expected_previous)


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedSwapTestCase(
            description="the old prev is dropped and the rebuild is named back",
            generations={
                "main.orders": "old",
                "main.__sqb_rebuild__orders": "new",
                "main.__sqb_prev__orders": "older",
            },
            expected_generations={"main.orders": "old", "main.__sqb_rebuild__orders": "new"},
        )
    ],
    ids=lambda case: case.description,
)
def test_given_refused_swap_when_promoting_then_the_rebuild_keeps_its_name_and_live_is_unchanged(
    test_case: RefusedSwapTestCase,
) -> None:
    """The failure names the rebuild as the relation kept for inspection, so it must be there."""

    adapter: SwapRefusingAdapter = SwapRefusingAdapter(
        generations=dict(test_case.generations), stop_at=10
    )
    relations: FullRefreshRelations = resolve_full_refresh_relations(
        adapter=adapter, database=None, schema="main", target_name="orders"
    )

    with pytest.raises(SwapRefusedError):
        promote_full_refresh_rebuild(
            adapter=adapter,
            connection=RecordingConnection(),
            relations=relations,
            target_exists=True,
            statement_recorder=StatementRecorder(),
        )

    assert adapter.generations == test_case.expected_generations
