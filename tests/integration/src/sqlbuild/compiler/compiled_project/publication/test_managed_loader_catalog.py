"""A managed loader reaches the server's catalog and selections through the source it fills."""

import os
import sys
from pathlib import Path
from typing import Any
from urllib.parse import urlencode

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ManagedLoaderCatalogTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_process,
    snapshot_api,
    wait_for_generation,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_read,
    provision_person,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        ManagedLoaderCatalogTestCase(
            description="a managed source depends on its loader and loader selectors select it",
            expected_nodes={
                "loader:raw_regions": ("loader", []),
                "source:raw_regions": ("source", ["loader:raw_regions"]),
                "model:orders": ("model", ["source:raw_regions"]),
            },
            expected_selections={
                "kind:loader": (["source:raw_regions"], None),
                "path:python/nodes/loaders/regions": (["source:raw_regions"], None),
                "python/nodes/loaders": (["source:raw_regions"], None),
                "loader:raw_regions": ([], "S007"),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_managed_loader_when_a_person_reads_the_catalog_then_its_source_depends_on_it(
    test_case: ManagedLoaderCatalogTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
            ),
            "sql/sources/regions.yml": (
                "sources:\n  - name: raw_regions\n    description: Region codes.\n"
                "    managed: true\n    columns:\n      - name: code\n        type: BIGINT\n"
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\n"
                'SELECT code AS amount FROM __source("raw_regions")\n'
            ),
            "python/nodes/loaders/regions/loader.py": (
                "from sqlbuild.loaders import loader\n\n\n"
                "@loader(write_strategy='replace')\n"
                "def raw_regions(ctx):\n"
                '    """Load region codes."""\n'
                "    return [{'code': 1}]\n"
            ),
        },
    )
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(
            tmp_path / "control",
            server_arguments=("--password-origin", "https://control.example.com"),
        ) as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location-worker",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        wait_for_generation(api, "development", 1, location, log)
        person: dict[str, Any] = provision_person(tmp_path / "control", "create-user", "orders")
        session: tuple[str, str] = person_login(api, person["name"])
        target: str = f"/api/control/locations/{api.location_id}/targets/development"
        nodes: list[dict[str, Any]] = person_read(api, f"{target}/nodes", session=session)
        selections: dict[str, dict[str, Any]] = {
            selector: person_read(
                api, f"{target}/selection?{urlencode({'select': selector})}", session=session
            )
            for selector in test_case.expected_selections
        }

    assert {
        node["node_key"]: (node["kind"], node["dependencies"]) for node in nodes
    } == test_case.expected_nodes, log.read_text()
    assert {
        selector: (evaluation["keys"], (evaluation["error"] or {}).get("code"))
        for selector, evaluation in selections.items()
    } == test_case.expected_selections
