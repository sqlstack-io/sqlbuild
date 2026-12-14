"""Rivers asset definitions for SQLBuild projects."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from typing import Any

from sqlbuild.integrations._helpers.dag_input import resolve_dag
from sqlbuild.integrations.rivers._helpers.assets import build_asset_defs
from sqlbuild.integrations.rivers._helpers.imports import load_rivers
from sqlbuild.integrations.rivers.classes.sqlbuild_rivers_translator import (
    SqlBuildRiversTranslator,
)
from sqlbuild.integrations.rivers.exceptions import RiversDagInputError
from sqlbuild.integrations.rivers.models import SqlBuildProject
from sqlbuild.integrations.rivers.types import SqlBuildDagInput


def sqlbuild_assets(
    *,
    dag: SqlBuildDagInput | None = None,
    project: SqlBuildProject | None = None,
    translator: SqlBuildRiversTranslator | None = None,
    name: str | None = None,
) -> Callable[[Callable[..., Any]], Any]:
    """Create a Rivers multi-asset definition from a SQLBuild DAG artifact."""

    rs: Any = load_rivers()
    resolved_dag: Mapping[str, Any] = resolve_dag(
        dag=dag, project=project, caller="sqlbuild_assets", error_class=RiversDagInputError
    )
    resolved_translator: SqlBuildRiversTranslator = translator or SqlBuildRiversTranslator()
    output_defs: tuple[Any, ...] = build_asset_defs(
        dag=resolved_dag,
        translator=resolved_translator,
    )

    def decorator(fn: Callable[..., Any]) -> Any:
        return rs.Asset.from_multi(
            name=name,
            output_defs=list(output_defs),
        )(fn)

    return decorator
