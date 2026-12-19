"""Integration coverage for a loader's `${ENV:...}` connection settings, read when compile knows them and when the load connects."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

import pytest

from sqlbuild._native import (
    CompilePipelineOptions,
    CompilePipelineResult,
    DiscoveredProjectInputs,
    discover_project_inputs,
    loader_projects,
    run_compile_pipeline,
)
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.compiler.pipeline._test_types import (
    LoaderConnectionTemplateCase,
)

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "lake_loads"\nadapter = "duckdb"\n\n[connection]\ndatabase = ":memory:"\n\n'
        '[connections.lake]\nkind = "databricks"\nserver_hostname = "dbc-1.cloud.databricks.com"\n'
        'client_id = "reader"\nclient_secret = "secret"\ncatalog = "main"\n'
        'http_path = "/sql/1.0/warehouses/abc123"\nvolume = "${ENV:LAKE_VOLUME}"\n'
    ),
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n    managed: true\n"
        "    columns:\n      - name: order_id\n        type: BIGINT\n"
    ),
    "python/nodes/loaders/raw_orders/loader.py": (
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(connection='lake', write_strategy='replace')\n"
        "def raw_orders(ctx):\n    '''Test loader raw_orders.'''\n    return [{'order_id': 1}]\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderConnectionTemplateCase(
            description="a volume read from a set variable compiles and connects",
            compile_environment={"LAKE_VOLUME": "main.landing.files"},
            connect_environment={"LAKE_VOLUME": "main.landing.files"},
            expected_error_fragment="",
        ),
        LoaderConnectionTemplateCase(
            description="a variable unset at compile and at connect fails naming the setting",
            compile_environment={},
            connect_environment={},
            expected_error_fragment=(
                "connections.lake.volume references missing ENV variable 'LAKE_VOLUME'"
            ),
        ),
        LoaderConnectionTemplateCase(
            description="an invalid value at connect fails naming the setting and its template",
            compile_environment={"LAKE_VOLUME": "main.landing.files"},
            connect_environment={"LAKE_VOLUME": "landing"},
            expected_error_fragment=(
                '[connections.lake] volume "landing" must be CATALOG.SCHEMA.VOLUME, an existing '
                "Unity Catalog volume (read from ${ENV:LAKE_VOLUME})"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaders_templated_connection_when_compiling_and_connecting_then_each_reads_the_variable(
    test_case: LoaderConnectionTemplateCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, _PROJECT_FILES)
    monkeypatch.delenv("LAKE_VOLUME", raising=False)
    for name, value in test_case.compile_environment.items():
        monkeypatch.setenv(name, value)
    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)
    result: CompilePipelineResult = run_compile_pipeline(
        discovered_inputs=discovered,
        adapter=DuckDbAdapter(),
        options=CompilePipelineOptions(no_sql_validation=True),
    )
    monkeypatch.delenv("LAKE_VOLUME", raising=False)
    for name, value in test_case.connect_environment.items():
        monkeypatch.setenv(name, value)

    try:
        loader_projects(discovered_inputs=discovered, project=result.project, schema="main")
        error_text = ""
    except ValueError as error:
        error_text = str(error)

    assert (error_text == "") == (test_case.expected_error_fragment == ""), error_text
    assert test_case.expected_error_fragment in error_text, error_text
