"""Helpers for public SQLBuild decorator tests."""

from __future__ import annotations

from sqlbuild.assets import (
    AssetContext,
    AssetDefinition,
    ColumnLineageRefSpec,
    PythonNodeColumnSpec,
    asset,
    get_asset_definition,
)
from sqlbuild.audits import AuditCase, audit_factory
from sqlbuild.checks import (
    CheckContext,
    CheckDefinition,
    PythonCheckResult,
    PythonCheckSeverity,
    check,
    get_check_definition,
)
from sqlbuild.discovery import Discovered, discover
from sqlbuild.factories import factory
from sqlbuild.refs import job, model
from sqlbuild.retries import RetryPolicy


def upstream_asset(_ctx: object) -> dict[str, object]:
    return {"uri": "s3://exports/upstream.parquet"}


_COLUMNS: tuple[PythonNodeColumnSpec, ...] = ({"name": "order_id", "type": "BIGINT"},)
_LINEAGE: dict[str, tuple[ColumnLineageRefSpec, ...]] = {
    "order_id": ({"node": "orders", "column": "order_id"},)
}


@asset(
    depends_on=model("orders"),
    columns=_COLUMNS,
    column_lineage=_LINEAGE,
    retry=RetryPolicy(max_attempts=2),
)
def order_totals(ctx: AssetContext) -> None:
    del ctx


@check(depends_on=job("nightly_orders"), severity=PythonCheckSeverity.WARN)
def orders_present(ctx: CheckContext) -> PythonCheckResult:
    del ctx
    return PythonCheckResult(passed=True)


@discover
def order_regions() -> Discovered:
    return Discovered(items=())


@factory
def order_assets() -> list[object]:
    return []


@audit_factory
def order_audits() -> list[AuditCase]:
    return []


def order_totals_definition() -> AssetDefinition:
    definition: AssetDefinition | None = get_asset_definition(order_totals)
    assert definition is not None
    return definition


def orders_present_definition() -> CheckDefinition:
    definition: CheckDefinition | None = get_check_definition(orders_present)
    assert definition is not None
    return definition
