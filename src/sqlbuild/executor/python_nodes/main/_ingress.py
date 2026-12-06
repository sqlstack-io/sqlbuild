"""Public executor entrypoint for Python ingress loader nodes."""

from __future__ import annotations

from collections.abc import Mapping

from sqlbuild._native import (
    BuildVerdicts,
    DiscoveredLoaderFunction,
    PythonNodeGraph,
    SourceEntry,
)
from sqlbuild.executor.python_nodes._helpers.ingress_execution import (
    execute_ingress_python_loader_nodes,
)
from sqlbuild.executor.python_nodes.models import (
    IngressCallbacks,
    PythonIngressLoaderExecutorResult,
    PythonNodeRuntime,
)


def run_ingress_python_loader_nodes(
    *,
    python_graph: PythonNodeGraph,
    selected_python_names: frozenset[str],
    loader_functions: tuple[DiscoveredLoaderFunction, ...],
    source_map: Mapping[str, SourceEntry],
    sql_stage_sources: tuple[str, ...],
    runtime: PythonNodeRuntime,
    verdicts: BuildVerdicts,
    callbacks: IngressCallbacks | None = None,
) -> PythonIngressLoaderExecutorResult:
    """Execute Python ingress asset and loader nodes in lifecycle order."""

    return execute_ingress_python_loader_nodes(
        python_graph=python_graph,
        selected_python_names=selected_python_names,
        loader_functions=loader_functions,
        source_map=source_map,
        sql_stage_sources=sql_stage_sources,
        runtime=runtime,
        verdicts=verdicts,
        callbacks=callbacks,
    )
