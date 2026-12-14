"""Dagster asset definition decorator for SQLBuild projects."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from typing import Any

from sqlbuild.integrations._helpers.dag_input import resolve_dag
from sqlbuild.integrations.dagster._helpers.assets import build_asset_specs, build_check_specs
from sqlbuild.integrations.dagster._helpers.imports import load_dagster
from sqlbuild.integrations.dagster.classes.sqlbuild_dagster_translator import (
    SqlBuildDagsterTranslator,
)
from sqlbuild.integrations.dagster.exceptions import DagsterDagInputError
from sqlbuild.integrations.dagster.models import SqlBuildProject
from sqlbuild.integrations.dagster.types import SqlBuildDagInput


def sqlbuild_assets(
    *,
    dag: SqlBuildDagInput | None = None,
    project: SqlBuildProject | None = None,
    translator: SqlBuildDagsterTranslator | None = None,
    name: str | None = None,
    required_resource_keys: set[str] | None = None,
    include_scenario_checks: bool = True,
) -> Callable[[Callable[..., Any]], Any]:
    """Create a Dagster multi-asset definition from a SQLBuild DAG artifact."""

    dg: Any = load_dagster()
    resolved_dag: Mapping[str, Any] = resolve_dag(
        dag=dag, project=project, caller="sqlbuild_assets", error_class=DagsterDagInputError
    )
    resolved_translator: SqlBuildDagsterTranslator = translator or SqlBuildDagsterTranslator()
    specs: tuple[Any, ...] = build_asset_specs(
        dag=resolved_dag,
        translator=resolved_translator,
    )
    check_specs: tuple[Any, ...] = build_check_specs(
        dag=resolved_dag,
        translator=resolved_translator,
        include_scenarios=include_scenario_checks,
    )

    def decorator(fn: Callable[..., Any]) -> Any:
        return dg.multi_asset(
            name=name,
            specs=specs,
            check_specs=check_specs,
            can_subset=True,
            required_resource_keys=required_resource_keys,
        )(fn)

    return decorator
