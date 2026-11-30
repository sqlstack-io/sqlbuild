"""Render a model's snowflake (...) layout block as Snowflake CREATE TABLE clauses."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.main.layout_items import layout_items


def render_table_layout(layout: dict[str, Any]) -> str:
    """Return the CLUSTER BY clause and table options, each after a space."""

    clauses: list[str] = []
    cluster_by: list[str] = layout_items(layout.get("cluster_by"))
    if cluster_by:
        clauses.append(f"CLUSTER BY ({', '.join(cluster_by)})")
    options: dict[str, object] = dict(layout.get("options") or {})
    clauses.extend(f"{name.upper()} = {int(str(value))}" for name, value in options.items())
    return "".join(f" {clause}" for clause in clauses)
