"""Tests for staged-relation promotion shared by full refresh and model migrations."""

from __future__ import annotations

import contextlib
import functools

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.materializations.full_refresh import (
    promote_full_refresh_rebuild,
    resolve_full_refresh_relations,
)
from sqlbuild.executor.run.main.promote_staged_relation import promote_staged_relation
from sqlbuild.executor.run.models import FullRefreshRelations
from tests.unit.src.sqlbuild.adapters.databricks.helpers import described_table
from tests.unit.src.sqlbuild.executor.run._helpers._test_types import (
    FullRefreshInterruptionTestCase,
    FullRefreshPromotionTestCase,
    KeptAccessPromotionTestCase,
    RefusedSwapTestCase,
    StagedPromotionTestCase,
)
from tests.unit.src.sqlbuild.executor.run._helpers.helpers import (
    AnsweringConnection,
    InterruptibleSwapAdapter,
    PromotionStoppedError,
    RecordingConnection,
    SwapRefusedError,
    SwapRefusingAdapter,
    build_recording_adapter,
    refused,
    rows,
    writes,
)

_DATABRICKS: tuple[str, str, str] = (
    "`main`.`mart`.`orders`",
    "`main`.`mart`.`orders_stage`",
    "`main`.`mart`.`orders_previous`",
)
_POSTGRES_OWNER_READ: str = (
    "SELECT pg_get_userbyid(relation.relowner), current_user FROM pg_class AS relation "
    "JOIN pg_namespace AS namespace ON namespace.oid = relation.relnamespace "
    "WHERE relation.relkind IN ('r', 'p') AND namespace.nspname = 'main' "
    "AND relation.relname = 'orders'"
)
_POSTGRES_GRANTS_READ: str = (
    "SELECT acl.privilege_type, CASE WHEN acl.grantee = 0 THEN NULL ELSE "
    "pg_get_userbyid(acl.grantee) END, acl.is_grantable FROM pg_class AS relation "
    "JOIN pg_namespace AS namespace ON namespace.oid = relation.relnamespace "
    "CROSS JOIN LATERAL aclexplode(relation.relacl) AS acl WHERE namespace.nspname = 'main' "
    "AND relation.relname = 'orders' AND acl.grantee <> relation.relowner "
    "ORDER BY 2 NULLS FIRST, 1"
)
_SQLSERVER_OWNER_READ: str = (
    "SELECT USER_NAME(principal_id) FROM sys.objects "
    "WHERE object_id = OBJECT_ID(N'[dbo].[orders]', N'U')"
)
_SQLSERVER_GRANTS_READ: str = (
    "SELECT permission.state_desc, permission.permission_name, grantee.name, "
    "COL_NAME(permission.major_id, NULLIF(permission.minor_id, 0)) "
    "FROM sys.database_permissions AS permission JOIN sys.database_principals AS grantee "
    "ON grantee.principal_id = permission.grantee_principal_id WHERE permission.class = 1 "
    "AND permission.major_id = OBJECT_ID(N'[dbo].[orders]') "
    "ORDER BY permission.minor_id, grantee.name, permission.permission_name"
)


_POSTGRES_BOUND_VIEWS_READ: str = (
    "SELECT DISTINCT dependent_namespace.nspname, dependent.relname, "
    "pg_get_viewdef(dependent.oid), array_to_string(dependent.reloptions, chr(31)) "
    "FROM pg_depend AS dependency JOIN pg_rewrite AS rewrite ON rewrite.oid = dependency.objid "
    "JOIN pg_class AS dependent ON dependent.oid = rewrite.ev_class "
    "JOIN pg_namespace AS dependent_namespace ON dependent_namespace.oid = dependent.relnamespace "
    "JOIN pg_class AS referenced ON referenced.oid = dependency.refobjid "
    "JOIN pg_namespace AS referenced_namespace "
    "ON referenced_namespace.oid = referenced.relnamespace "
    "WHERE dependency.classid = 'pg_rewrite'::regclass "
    "AND dependency.refclassid = 'pg_class'::regclass AND dependent.relkind = 'v' "
    "AND dependent.oid <> referenced.oid AND referenced_namespace.nspname = 'main' "
    "AND referenced.relname = 'orders' ORDER BY 1, 2"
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
                "rename adapters read the live target's access and bound views, then move it aside before "
                "renaming the stage"
            ),
            adapter_name="postgres",
            target_exists=True,
            expected_statements=(
                "SELECT pg_get_userbyid(relation.relowner), current_user FROM pg_class AS relation "
                "JOIN pg_namespace AS namespace ON namespace.oid = relation.relnamespace "
                "WHERE relation.relkind IN ('r', 'p') AND namespace.nspname = 'main' "
                "AND relation.relname = 'orders'",
                _POSTGRES_BOUND_VIEWS_READ,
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
                "WHERE 1=1 AND table_schema IN ('main') AND table_name IN (SELECT unnest(['orders'])) "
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


@pytest.mark.parametrize(
    "test_case",
    [
        KeptAccessPromotionTestCase(
            description=(
                "databricks grants on the stage, renames, then hands the promoted table to the "
                "live owner, so a refused rename never leaves a stage the build no longer owns"
            ),
            adapter_name="databricks",
            target=("main", "mart", "orders"),
            qualified=_DATABRICKS,
            answers={
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[0]}": (
                    rows(*described_table("account users")),
                    rows(*described_table("builder@example.com")),
                ),
                f"SHOW GRANTS ON TABLE {_DATABRICKS[0]}": (
                    rows(("analysts", "SELECT", "TABLE", "main.mart.orders")),
                ),
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[1]}": (
                    rows(*described_table("builder@example.com")),
                ),
                "SELECT current_user()": (rows(("builder@example.com",)),),
            },
            expected_writes=(
                f"GRANT SELECT ON TABLE {_DATABRICKS[1]} TO `analysts`",
                f"ALTER TABLE {_DATABRICKS[0]} RENAME TO {_DATABRICKS[2]}",
                f"ALTER TABLE {_DATABRICKS[1]} RENAME TO {_DATABRICKS[0]}",
                f"ALTER TABLE {_DATABRICKS[0]} OWNER TO `account users`",
            ),
        ),
        KeptAccessPromotionTestCase(
            description=(
                "postgres still grants on the stage, then hands it over, before the renames"
            ),
            adapter_name="postgres",
            target=(None, "main", "orders"),
            qualified=("main.orders", "main.orders_stage", "main.orders_previous"),
            answers={
                _POSTGRES_OWNER_READ: (rows(("app_owner", "builder")),),
                _POSTGRES_GRANTS_READ: (rows(("SELECT", "analysts", False)),),
            },
            expected_writes=(
                'GRANT SELECT ON main.orders_stage TO "analysts"',
                'ALTER TABLE main.orders_stage OWNER TO "app_owner"',
                "ALTER TABLE main.orders RENAME TO orders_previous",
                "ALTER TABLE main.orders_stage RENAME TO orders",
            ),
        ),
        KeptAccessPromotionTestCase(
            description=(
                "sql server still hands the stage over, then grants, before the renames, "
                "because a new owner drops the stage's permissions"
            ),
            adapter_name="sqlserver",
            target=(None, "dbo", "orders"),
            qualified=("[dbo].[orders]", "[dbo].[orders_stage]", "[dbo].[orders_previous]"),
            answers={
                _SQLSERVER_OWNER_READ: (rows(("app_owner",)),),
                _SQLSERVER_GRANTS_READ: (rows(("GRANT", "SELECT", "analysts", None)),),
            },
            expected_writes=(
                "ALTER AUTHORIZATION ON OBJECT::[dbo].[orders_stage] TO [app_owner]",
                "GRANT SELECT ON OBJECT::[dbo].[orders_stage] TO [analysts]",
                "EXEC sp_rename '[dbo].[orders]', 'orders_previous'",
                "EXEC sp_rename '[dbo].[orders_stage]', 'orders'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_live_table_another_principal_owns_when_promoting_a_stage_then_it_keeps_its_owner_and_grants(
    test_case: KeptAccessPromotionTestCase,
) -> None:
    connection: AnsweringConnection = AnsweringConnection(answers=test_case.answers)

    promote_staged_relation(
        adapter=build_recording_adapter(test_case.adapter_name),
        connection=connection,
        target=test_case.target,
        target_qualified=test_case.qualified[0],
        staged_qualified=test_case.qualified[1],
        displaced_qualified=test_case.qualified[2],
        target_exists=True,
        statement_recorder=StatementRecorder(),
    )

    assert writes(connection.executed) == test_case.expected_writes


@pytest.mark.parametrize(
    "test_case",
    [
        KeptAccessPromotionTestCase(
            description="the rebuild gets the grants, the renames run, then the owner changes",
            adapter_name="databricks",
            target=("main", "mart", "orders"),
            qualified=(
                "`main`.`mart`.`orders`",
                "`main`.`mart`.`__sqb_rebuild__orders`",
                "`main`.`mart`.`__sqb_prev__orders`",
            ),
            answers={
                "DESCRIBE TABLE EXTENDED `main`.`mart`.`orders`": (
                    rows(*described_table("account users")),
                    rows(*described_table("builder@example.com")),
                ),
                "SHOW GRANTS ON TABLE `main`.`mart`.`orders`": (
                    rows(("analysts", "SELECT", "TABLE", "main.mart.orders")),
                ),
                "DESCRIBE TABLE EXTENDED `main`.`mart`.`__sqb_rebuild__orders`": (
                    rows(*described_table("builder@example.com")),
                ),
                "SELECT current_user()": (rows(("builder@example.com",)),),
            },
            expected_writes=(
                "GRANT SELECT ON TABLE `main`.`mart`.`__sqb_rebuild__orders` TO `analysts`",
                "DROP TABLE IF EXISTS `main`.`mart`.`__sqb_prev__orders`",
                "DROP VIEW IF EXISTS `main`.`mart`.`__sqb_prev__orders`",
                "ALTER TABLE `main`.`mart`.`orders` RENAME TO `main`.`mart`.`__sqb_prev__orders`",
                "ALTER TABLE `main`.`mart`.`__sqb_rebuild__orders` RENAME TO `main`.`mart`.`orders`",
                "ALTER TABLE `main`.`mart`.`orders` OWNER TO `account users`",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_full_refresh_over_a_table_another_principal_owns_when_promoting_then_the_owner_changes_last(
    test_case: KeptAccessPromotionTestCase,
) -> None:
    adapter: BaseAdapter = build_recording_adapter(test_case.adapter_name)
    connection: AnsweringConnection = AnsweringConnection(answers=test_case.answers)

    promote_full_refresh_rebuild(
        adapter=adapter,
        connection=connection,
        relations=resolve_full_refresh_relations(
            adapter=adapter, database="main", schema="mart", target_name="orders"
        ),
        target_exists=True,
        statement_recorder=StatementRecorder(),
    )

    assert writes(connection.executed) == test_case.expected_writes


@pytest.mark.parametrize(
    "test_case",
    [
        KeptAccessPromotionTestCase(
            description="the refused build leaves the stage the build's own, and the retry lands",
            adapter_name="databricks",
            target=("main", "mart", "orders"),
            qualified=_DATABRICKS,
            answers={
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[0]}": (
                    rows(*described_table("account users")),
                    rows(*described_table("account users")),
                    rows(*described_table("builder@example.com")),
                ),
                f"SHOW GRANTS ON TABLE {_DATABRICKS[0]}": (
                    rows(("analysts", "SELECT", "TABLE", "main.mart.orders")),
                    rows(("analysts", "SELECT", "TABLE", "main.mart.orders")),
                ),
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[1]}": (
                    rows(*described_table("builder@example.com")),
                    rows(*described_table("builder@example.com")),
                ),
                f"SHOW GRANTS ON TABLE {_DATABRICKS[1]}": (
                    rows(),
                    rows(("analysts", "SELECT", "TABLE", "main.mart.orders_stage")),
                ),
                "SELECT current_user()": (
                    rows(("builder@example.com",)),
                    rows(("builder@example.com",)),
                ),
                f"ALTER TABLE {_DATABRICKS[0]} RENAME TO {_DATABRICKS[2]}": (
                    refused("[PERMISSION_DENIED] User does not have MANAGE on Table"),
                    rows(),
                ),
            },
            expected_writes=(
                f"GRANT SELECT ON TABLE {_DATABRICKS[1]} TO `analysts`",
                f"ALTER TABLE {_DATABRICKS[0]} RENAME TO {_DATABRICKS[2]}",
                f"ALTER TABLE {_DATABRICKS[0]} RENAME TO {_DATABRICKS[2]}",
                f"ALTER TABLE {_DATABRICKS[1]} RENAME TO {_DATABRICKS[0]}",
                f"ALTER TABLE {_DATABRICKS[0]} OWNER TO `account users`",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_rename_refused_for_lack_of_manage_when_the_build_is_retried_then_the_stage_was_never_handed_away(
    test_case: KeptAccessPromotionTestCase,
) -> None:
    """Only the retry's last statement changes the owner; the refused build changed no owner."""

    connection: AnsweringConnection = AnsweringConnection(answers=test_case.answers)
    promote: functools.partial[None] = functools.partial(
        promote_staged_relation,
        adapter=build_recording_adapter(test_case.adapter_name),
        connection=connection,
        target=test_case.target,
        target_qualified=test_case.qualified[0],
        staged_qualified=test_case.qualified[1],
        displaced_qualified=test_case.qualified[2],
        target_exists=True,
        statement_recorder=StatementRecorder(),
    )

    with pytest.raises(PermissionError):
        promote()
    promote()

    assert writes(connection.executed) == test_case.expected_writes


@pytest.mark.parametrize(
    "test_case",
    [
        KeptAccessPromotionTestCase(
            description="the owner change is refused after the stage went live",
            adapter_name="databricks",
            target=("main", "mart", "orders"),
            qualified=_DATABRICKS,
            answers={
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[0]}": (
                    rows(*described_table("account users")),
                    rows(*described_table("builder@example.com")),
                ),
                f"DESCRIBE TABLE EXTENDED {_DATABRICKS[1]}": (
                    rows(*described_table("builder@example.com")),
                ),
                "SELECT current_user()": (rows(("builder@example.com",)),),
                f"ALTER TABLE {_DATABRICKS[0]} OWNER TO `account users`": (
                    refused("[PERMISSION_DENIED] User is not a member of `account users`"),
                ),
            },
            expected_writes=(
                f"ALTER TABLE {_DATABRICKS[0]} RENAME TO {_DATABRICKS[2]}",
                f"ALTER TABLE {_DATABRICKS[1]} RENAME TO {_DATABRICKS[0]}",
                f"ALTER TABLE {_DATABRICKS[0]} OWNER TO `account users`",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_owner_change_refused_after_the_renames_when_promoting_then_the_build_fails_saying_the_table_was_replaced(
    test_case: KeptAccessPromotionTestCase,
) -> None:
    connection: AnsweringConnection = AnsweringConnection(answers=test_case.answers)

    with pytest.raises(ExecutorInputError, match="The table was replaced"):
        promote_staged_relation(
            adapter=build_recording_adapter(test_case.adapter_name),
            connection=connection,
            target=test_case.target,
            target_qualified=test_case.qualified[0],
            staged_qualified=test_case.qualified[1],
            displaced_qualified=test_case.qualified[2],
            target_exists=True,
            statement_recorder=StatementRecorder(),
        )

    assert writes(connection.executed) == test_case.expected_writes
