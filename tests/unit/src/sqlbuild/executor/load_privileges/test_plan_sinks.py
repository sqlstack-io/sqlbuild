from __future__ import annotations

import dataclasses

import pytest

from sqlbuild._native import CompiledObjectKey, CompiledResourceType, PlanOutput, SinkPlanEntry
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.adapter.contract.types import LoadPrivilege
from sqlbuild.adapters.snowflake._helpers.grants import load_privilege_verdict
from sqlbuild.adapters.snowflake.models import SnowflakeLoadCatalog
from sqlbuild.executor.load_privileges._helpers.plan_sinks import (
    checking_adapter,
    sink_destinations,
    sink_needs,
)
from sqlbuild.executor.load_privileges.types import SinkWrites
from tests.unit.src.sqlbuild.cli.output.main.plan.helpers import build_plan_output
from tests.unit.src.sqlbuild.executor.load_privileges._test_types import (
    CheckingAdapterTestCase,
    SinkDestinationsTestCase,
    SinkNeedsTestCase,
    SnowflakeSinkVerdictTestCase,
)

_INSERT: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.INSERT})
_SELECT: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.SELECT})
_DELETE: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.DELETE})
_OWNERSHIP: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.OWNERSHIP})
_ENTRY: SinkPlanEntry = SinkPlanEntry(
    key=CompiledObjectKey(resource_type=CompiledResourceType.SINK, name="orders.serving"),
    name="orders.serving",
    model="orders",
    sink="serving",
    action="deliver",
)


@pytest.mark.parametrize(
    "test_case",
    [
        SinkNeedsTestCase(
            description="a Postgres append only inserts",
            kind="postgres",
            write_strategy="append",
            reload=False,
            cursor=False,
            expected_needs=_INSERT,
        ),
        SinkNeedsTestCase(
            description="a Postgres append with a cursor reads the table's maximum",
            kind="postgres",
            write_strategy="append",
            reload=False,
            cursor=True,
            expected_needs=_INSERT | _SELECT,
        ),
        SinkNeedsTestCase(
            description="a Postgres replace empties the table and inserts",
            kind="postgres",
            write_strategy="replace",
            reload=False,
            cursor=False,
            expected_needs=_INSERT | _DELETE,
        ),
        SinkNeedsTestCase(
            description="a Postgres merge reads the keys it updates",
            kind="postgres",
            write_strategy="merge",
            reload=False,
            cursor=False,
            expected_needs=_INSERT | _SELECT | {LoadPrivilege.UPDATE},
        ),
        SinkNeedsTestCase(
            description="a Postgres delete_insert reads the keys it deletes",
            kind="postgres",
            write_strategy="delete_insert",
            reload=False,
            cursor=False,
            expected_needs=_INSERT | _SELECT | _DELETE,
        ),
        SinkNeedsTestCase(
            description="a Postgres reload of a merge empties and refills the table",
            kind="postgres",
            write_strategy="merge",
            reload=True,
            cursor=False,
            expected_needs=_INSERT | _DELETE,
        ),
        SinkNeedsTestCase(
            description="a Postgres reload of a delete_insert empties and refills the table",
            kind="postgres",
            write_strategy="delete_insert",
            reload=True,
            cursor=True,
            expected_needs=_INSERT | _DELETE,
        ),
        SinkNeedsTestCase(
            description="a Postgres sink without a write strategy is left unchecked",
            kind="postgres",
            write_strategy=None,
            reload=False,
            cursor=False,
            expected_needs=None,
        ),
        SinkNeedsTestCase(
            description="a Postgres reload without a write strategy empties and refills the table",
            kind="postgres",
            write_strategy=None,
            reload=True,
            cursor=False,
            expected_needs=_INSERT | _DELETE,
        ),
        SinkNeedsTestCase(
            description="a Snowflake append only inserts",
            kind="snowflake",
            write_strategy="append",
            reload=False,
            cursor=False,
            expected_needs=_INSERT,
        ),
        SinkNeedsTestCase(
            description="a Snowflake replace swaps in a copy, which needs ownership",
            kind="snowflake",
            write_strategy="replace",
            reload=False,
            cursor=False,
            expected_needs=_OWNERSHIP,
        ),
        SinkNeedsTestCase(
            description="a Snowflake reload recreates the table, which needs ownership",
            kind="snowflake",
            write_strategy="merge",
            reload=True,
            cursor=False,
            expected_needs=_OWNERSHIP,
        ),
        SinkNeedsTestCase(
            description="a Snowflake merge is left unchecked",
            kind="snowflake",
            write_strategy="merge",
            reload=False,
            cursor=False,
            expected_needs=None,
        ),
        SinkNeedsTestCase(
            description="a Snowflake delete_insert is left unchecked",
            kind="snowflake",
            write_strategy="delete_insert",
            reload=False,
            cursor=False,
            expected_needs=None,
        ),
        SinkNeedsTestCase(
            description="another warehouse is left unchecked",
            kind="bigquery",
            write_strategy="append",
            reload=False,
            cursor=False,
            expected_needs=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sink_write_when_its_needs_are_read_then_they_match_sqlloads_statements(
    test_case: SinkNeedsTestCase,
) -> None:
    assert (
        sink_needs(
            kind=test_case.kind,
            strategy=test_case.write_strategy,
            reload=test_case.reload,
            cursor=test_case.cursor,
        )
        == test_case.expected_needs
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SinkDestinationsTestCase(
            description="a reloaded merge is checked as a reload; unplanned and unsettled sinks "
            "are left out",
            reload=True,
            expected_destinations={
                "serving": {
                    "orders.serving": (
                        LoadDestination(
                            database=None,
                            schema="s",
                            table="orders",
                            needs=_INSERT | _DELETE,
                            reload=True,
                        ),
                    )
                }
            },
        ),
        SinkDestinationsTestCase(
            description="a merge outside a reload needs what its upsert uses",
            reload=False,
            expected_destinations={
                "serving": {
                    "orders.serving": (
                        LoadDestination(
                            database=None,
                            schema="s",
                            table="orders",
                            needs=_INSERT | _SELECT | {LoadPrivilege.UPDATE},
                        ),
                    )
                }
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_planned_sinks_when_destinations_resolved_then_only_checked_planned_ones_remain(
    test_case: SinkDestinationsTestCase,
) -> None:
    sinks: dict[str, SinkWrites] = {
        "orders.serving": ("serving", "postgres", {}, ((None, "s", "orders"),), "merge", False),
        "events.serving": ("serving", "snowflake", {}, ((None, "s", "events"),), "merge", False),
        "customers.serving": ("serving", "postgres", {}, ((None, "s", "c"),), "append", False),
    }
    plan: PlanOutput = dataclasses.replace(
        build_plan_output(),
        sink_entries=(
            dataclasses.replace(_ENTRY, reload=test_case.reload),
            dataclasses.replace(_ENTRY, name="events.serving", model="events"),
        ),
    )

    destinations: dict[str, dict[str, tuple[LoadDestination, ...]]] = sink_destinations(
        plan=plan, sinks=sinks
    )

    assert destinations == test_case.expected_destinations


@pytest.mark.parametrize(
    "test_case",
    [
        CheckingAdapterTestCase(
            description="a Postgres connection is checked",
            kind="postgres",
            expected_checks=True,
        ),
        CheckingAdapterTestCase(
            description="a DuckDB connection is never checked",
            kind="duckdb",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="an adapter without a privilege check leaves the sink unchecked",
            kind="bigquery",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="a kind no adapter has leaves the sink unchecked",
            kind="not_an_adapter",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="a connection without a kind leaves the sink unchecked",
            kind=None,
            expected_checks=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sink_connection_kind_when_resolving_its_checker_then_only_checking_adapters_check(
    test_case: CheckingAdapterTestCase,
) -> None:
    assert (checking_adapter(kind=test_case.kind) is not None) == test_case.expected_checks


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSinkVerdictTestCase(
            description="an append, INSERT INTO or COPY INTO (write.rs:42, _copy_staged.rs:43), "
            "with INSERT passes",
            write_strategy="append",
            reload=False,
            cursor=False,
            grants=("INSERT",),
            owner="ADMIN",
            expected_missing=(),
        ),
        SnowflakeSinkVerdictTestCase(
            description="an append without INSERT is refused for INSERT",
            write_strategy="append",
            reload=False,
            cursor=False,
            grants=(),
            owner="ADMIN",
            expected_missing=(LoadPrivilege.INSERT,),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a cursor append, reading MAX(cursor) (table_plan.rs:1499-1519), "
            "with INSERT and SELECT passes",
            write_strategy="append",
            reload=False,
            cursor=True,
            grants=("INSERT", "SELECT"),
            owner="ADMIN",
            expected_missing=(),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a cursor append without SELECT is refused for SELECT",
            write_strategy="append",
            reload=False,
            cursor=True,
            grants=("INSERT",),
            owner="ADMIN",
            expected_missing=(LoadPrivilege.SELECT,),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a replace, CREATE OR REPLACE ... COPY GRANTS and SWAP WITH "
            "(promote.rs:110-123), by the table's owner passes",
            write_strategy="replace",
            reload=False,
            cursor=False,
            grants=(),
            owner="SINKER",
            expected_missing=(),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a replace by a role holding every grant but ownership is refused",
            write_strategy="replace",
            reload=False,
            cursor=False,
            grants=("SELECT", "INSERT", "UPDATE", "DELETE"),
            owner="ADMIN",
            expected_missing=(LoadPrivilege.OWNERSHIP,),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a reload, Recreate (table_plan.rs:1265) as CREATE OR REPLACE ... COPY "
            "GRANTS (snowflake sql_adapter.rs:211-233), by the table's owner passes",
            write_strategy="merge",
            reload=True,
            cursor=False,
            grants=(),
            owner="SINKER",
            expected_missing=(),
        ),
        SnowflakeSinkVerdictTestCase(
            description="a reload by a role holding every grant but ownership is refused",
            write_strategy="merge",
            reload=True,
            cursor=False,
            grants=("SELECT", "INSERT", "UPDATE", "DELETE"),
            owner="ADMIN",
            expected_missing=(LoadPrivilege.OWNERSHIP,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_sink_grants_when_checked_then_only_a_missing_need_is_refused(
    test_case: SnowflakeSinkVerdictTestCase,
) -> None:
    needs: frozenset[LoadPrivilege] | None = sink_needs(
        kind="snowflake",
        strategy=test_case.write_strategy,
        reload=test_case.reload,
        cursor=test_case.cursor,
    )
    assert needs is not None
    catalog: SnowflakeLoadCatalog = SnowflakeLoadCatalog(
        roles=frozenset({"SINKER"}),
        schemas={"SERVING": "ADMIN"},
        tables={("SERVING", "ORDERS"): test_case.owner},
        grants={
            ("SERVING", "ORDERS"): tuple(("SINKER", "ROLE", grant) for grant in test_case.grants)
        },
        load_id_tables=frozenset({("SERVING", "ORDERS")}),
    )

    verdict: LoadPrivilegeVerdict = load_privilege_verdict(
        destination=LoadDestination(
            database=None, schema="serving", table="orders", needs=needs, reload=test_case.reload
        ),
        catalog=catalog,
    )

    assert tuple(privilege for privilege, _ in verdict.missing) == test_case.expected_missing
