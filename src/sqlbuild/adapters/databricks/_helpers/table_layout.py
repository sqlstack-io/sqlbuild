"""Render a model's databricks (...) layout block as Databricks CREATE TABLE clauses."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.main.layout_items import layout_items


def render_table_layout(layout: dict[str, Any]) -> str:
    """Return the PARTITIONED BY or CLUSTER BY clause and TBLPROPERTIES, each after a space."""

    clauses: list[str] = []
    partition_by: list[str] = layout_items(layout.get("partition_by"))
    if partition_by:
        clauses.append(f"PARTITIONED BY ({', '.join(partition_by)})")
    cluster_by: list[str] = layout_items(layout.get("cluster_by"))
    if cluster_by:
        clauses.append(f"CLUSTER BY ({', '.join(cluster_by)})")
    properties: dict[str, object] = dict(layout.get("table_properties") or {})
    if properties:
        rendered: str = ", ".join(
            f"{_string_literal(name)} = {_property_value(value)}"
            for name, value in properties.items()
        )
        clauses.append(f"TBLPROPERTIES ({rendered})")
    return "".join(f" {clause}" for clause in clauses)


def _property_value(value: object) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    return _string_literal(str(value))


def _string_literal(text: str) -> str:
    return "'" + text.replace("\\", "\\\\").replace("'", "\\'") + "'"
