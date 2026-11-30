"""Render a model's bigquery (...) layout block as BigQuery CREATE TABLE clauses."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.main.layout_items import layout_items


def render_table_layout(layout: dict[str, Any]) -> str:
    """Return the PARTITION BY, CLUSTER BY and OPTIONS clauses, each after a space."""

    clauses: list[str] = []
    partition_by: str = str(layout.get("partition_by") or "").strip()
    if partition_by:
        clauses.append(f"PARTITION BY {partition_by}")
    cluster_by: list[str] = layout_items(layout.get("cluster_by"))
    if cluster_by:
        clauses.append(f"CLUSTER BY {', '.join(cluster_by)}")
    options: dict[str, object] = dict(layout.get("options") or {})
    if options:
        rendered: str = ", ".join(
            f"{name} = {_option_value(value)}" for name, value in options.items()
        )
        clauses.append(f"OPTIONS({rendered})")
    return "".join(f" {clause}" for clause in clauses)


def _option_value(value: object) -> str:
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    return str(value)
