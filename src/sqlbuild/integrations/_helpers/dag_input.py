"""The SQLBuild DAG artifact an orchestrator decorator reads."""

from __future__ import annotations

from collections.abc import Mapping
from pathlib import Path
from typing import Any

from sqlbuild._native import load_sqlbuild_dag
from sqlbuild.integrations.models import SqlBuildDagProject


def resolve_dag(
    *,
    dag: Mapping[str, Any] | str | Path | None,
    project: SqlBuildDagProject | None,
    caller: str,
    error_class: type[Exception],
) -> Mapping[str, Any]:
    """Load `dag`, else `project`'s artifact, else the default artifact path; never both inputs."""

    if dag is not None and project is not None:
        raise error_class(f"{caller} received both 'dag' and 'project'; pass only one")
    dag_input: Mapping[str, Any] | str | Path = (
        dag
        if dag is not None
        else project.dag_path
        if project is not None
        else Path("target/sqlbuild_dag.json")
    )
    return load_sqlbuild_dag(dag_input, error_class=error_class)
